/**
 * The start block: cyber's required context, added to the system prompt of
 * every model request of a top-level session. `cyber hook session-start`
 * decides whether the session gets one. OpenCode builds the system prompt
 * again for each request and never stores it, so the block survives a
 * compaction without help and never enters the session's messages.
 *
 * A chip is added the same way. A message whose first line is
 * `chip: <name>` makes the plugin ask `cyber hook prompt --agent opencode`,
 * which answers with the chip, or a line saying why not (docs/designs/chips.md,
 * "OpenCode"). A session continued in a new OpenCode process gets its chip
 * back with its start block, from the same start call.
 */

import { realpath } from 'node:fs/promises'
import { homedir } from 'node:os'
import { sep } from 'node:path'
import type { Config } from './config.ts'
import { CyberError, runCyber } from './cyber.ts'
import type { Context, SessionContext, SessionPrompt } from './opencode.ts'

/**
 * The block cyber gives a session in `cwd`, or `undefined` when there is
 * none. `cyber hook session-start --agent opencode` decides: it reads the
 * session's `session_id` and `cwd` (sent as they are, so a folder that is
 * gone still reaches it) on standard input, and prints the block or nothing.
 * A cyber too old to know `--agent opencode` is asked the old way, through
 * `config show` and `context`; `onOld` is told once per run of that.
 */
export async function startBlock(cwd: string, sessionID: string, config: Config, onOld?: () => void): Promise<string | undefined> {
  try {
    const block = await runCyber(['hook', 'session-start', '--agent', 'opencode'], {
      command: config.command,
      cwd: homedir(),
      timeoutMs: config.timeoutMs,
      input: JSON.stringify({ session_id: sessionID, cwd }),
    })
    return block.trim() === '' ? undefined : block
  } catch (error) {
    if (!(error instanceof CyberError) || !OLD_CYBER.test(error.message.replace(ANSI, ''))) throw error
    onOld?.()
    return oldStartBlock(cwd, config)
  }
}

/**
 * Clap's refusal of `--agent opencode` by a cyber that does not know it:
 * `invalid value 'opencode'` from 0.4.0 on, where `--agent` is a value list,
 * and `unexpected argument '--agent'` before, where the hook had none.
 * Colour codes, which clap writes when colour is forced, are removed first.
 */
const OLD_CYBER = /invalid value 'opencode'|unexpected argument '--agent'/
const ANSI = /\x1b\[[0-9;]*m/g

/** The block as an older cyber gives it: the workspace's required context for a folder inside it. */
async function oldStartBlock(cwd: string, config: Config): Promise<string | undefined> {
  const run = (args: string[], dir: string) => runCyber(args, { command: config.command, cwd: dir, timeoutMs: config.timeoutMs })
  const shown = JSON.parse(await run(['config', 'show', '--json'], homedir())) as { workspace?: unknown }
  if (typeof shown.workspace !== 'string' || shown.workspace === '') return undefined
  const [dir, workspace] = await Promise.all([realpath(cwd).catch(() => undefined), realpath(shown.workspace).catch(() => undefined)])
  if (dir === undefined || workspace === undefined || !inside(dir, workspace)) return undefined
  const block = await run(['context', '--parts', 'required'], workspace)
  return block.trim() === '' ? undefined : block
}

/** Whether `dir` is `root` or a folder under it; both already resolved. */
export function inside(dir: string, root: string): boolean {
  return dir === root || dir.startsWith(root.endsWith(sep) ? root : root + sep)
}

/** The system part that carries `text`, closed against a `</system-reminder>` inside it. */
function reminder(text: string, label = ''): string {
  const safe = text.replaceAll('</system-reminder>', '<\\/system-reminder>')
  return `<system-reminder>\n${label}${safe.trimEnd()}\n</system-reminder>`
}

/** The system part's text that carries `block`. */
export function startText(block: string): string {
  return reminder(block, "cyber's start block:\n\n")
}

/** The system part's text that carries a chip, or a line about one; both say they are cyber's. */
export function chipText(text: string): string {
  return reminder(text)
}

/**
 * Whether a message names a chip: its first non-empty line (a line of only
 * spaces and tabs is empty) starts `chip:`, in either case. cyber decides
 * whether the name is one; this only keeps every other message from
 * starting a process.
 */
export function isChipMessage(text: string): boolean {
  const first = text.split('\n').find(line => /[^ \t\r]/.test(line))
  return first !== undefined && /^[ \t]*chip:/i.test(first)
}

/** The most of a message sent to cyber: its first line is all it reads, and a chip line is short. */
const MAX_PROMPT = 8192

/** What `cyber hook prompt --agent opencode` answers. */
export interface ChipAnswer {
  chip?: string
  notice?: string
}

/**
 * Ask cyber for the chip a message names. `undefined` for empty output (an
 * older cyber, chips off, a name that is no chip name, or a session that
 * already has this chip); otherwise the chip's bytes and a line for a miss
 * or a refusal, either of which may be missing.
 */
export async function chipAnswer(cwd: string, sessionID: string, message: string, config: Config): Promise<ChipAnswer | undefined> {
  const out = await runCyber(['hook', 'prompt', '--agent', 'opencode'], {
    command: config.command,
    cwd: homedir(),
    timeoutMs: config.timeoutMs,
    input: JSON.stringify({ session_id: sessionID, cwd, prompt: message.slice(0, MAX_PROMPT) }),
  })
  if (out.trim() === '') return undefined
  let answer: unknown
  try {
    answer = JSON.parse(out)
  } catch {
    throw new Error('cyber answered a chip line with something that is not JSON')
  }
  if (answer === null || typeof answer !== 'object' || Array.isArray(answer)) throw new Error('cyber answered a chip line with an unexpected shape')
  const { chip, notice } = answer as { chip?: unknown; notice?: unknown }
  const text = (value: unknown, key: string): string | undefined => {
    if (value === undefined || value === null) return undefined
    if (typeof value !== 'string') throw new Error(`cyber's answer to a chip line has a ${key} that is not text`)
    return value.trim() === '' ? undefined : value
  }
  const result: ChipAnswer = {}
  const c = text(chip, 'chip')
  const n = text(notice, 'notice')
  if (c !== undefined) result.chip = c
  if (n !== undefined) result.notice = n
  return result
}

/** How a warning reaches OpenCode's log: the plugin's console goes there. */
export type Warn = (message: string) => void

/** What the start decision of a session came to. */
interface Decision {
  /** The start block's text, or none. */
  text: string | null
  /** A top-level session: a sub-agent's has no block and no chip. */
  top: boolean
  cwd: string
}

/**
 * Join the `context` hook, and the `prompt` hook for chips. Each session is
 * decided once per plugin instance, at its first request (or its first chip
 * line, whichever comes first): its start text, or `null` for none.
 * Requests that arrive while cyber runs wait for the same answer.
 *
 * A session's chip is kept, once a chip line has named one, and added after
 * the start block to every later request; a line about a miss or a refusal
 * is added to the next request only.
 */
export async function addStartBlock(ctx: Context, config: Config, warn: Warn): Promise<void> {
  const decided = new Map<string, Promise<Decision>>()
  const chips = new Map<string, string>()
  const notices = new Map<string, string[]>()
  // One chip line at a time per session, so two quick messages settle in order.
  const chipping = new Map<string, Promise<void>>()
  let warnedMissing = false
  let warnedOld = false
  const onOld = () => {
    if (warnedOld) return
    warnedOld = true
    warn('cyber: this cyber is older than the plugin and does not know `hook session-start --agent opencode`; the plugin asks it the old way. Update cyber.')
  }
  const decide = async (sessionID: string): Promise<Decision> => {
    const none: Decision = { text: null, top: false, cwd: ctx.location.directory }
    try {
      const info = await ctx.session.get({ sessionID })
      // A sub-agent gets none, as a Claude Code sub-agent gets no SessionStart hook.
      if (info.parentID !== undefined && info.parentID !== null) return none
      const cwd = info.location?.directory ?? ctx.location.directory
      try {
        const block = await startBlock(cwd, sessionID, config, onOld)
        return { text: block === undefined ? null : startText(block), top: true, cwd }
      } catch (error) {
        warnStart(error)
        return { text: null, top: true, cwd }
      }
    } catch (error) {
      warnStart(error)
      return none
    }
  }
  const warnStart = (error: unknown) => {
    const missing = error instanceof CyberError && error.reason === 'missing'
    if (!missing || !warnedMissing) {
      const why = error instanceof Error ? error.message : String(error)
      warn(`cyber: no start block for this session: ${why}`)
    }
    warnedMissing ||= missing
  }
  const decision = (sessionID: string): Promise<Decision> => {
    let d = decided.get(sessionID)
    if (d === undefined) {
      d = decide(sessionID)
      decided.set(sessionID, d)
    }
    return d
  }
  const name = async (event: SessionPrompt) => {
    const { sessionID } = event
    // The start runs first, so a first message `chip: craft` is not also restored.
    const start = await decision(sessionID)
    if (!start.top) return
    const answer = await chipAnswer(start.cwd, sessionID, event.prompt.text, config)
    if (answer === undefined) return
    if (answer.chip !== undefined) chips.set(sessionID, chipText(answer.chip))
    if (answer.notice !== undefined) notices.set(sessionID, [...(notices.get(sessionID) ?? []), chipText(answer.notice)])
  }
  await ctx.session.hook('context', async (event: SessionContext) => {
    // A hook that throws can stop the model step: never throw.
    try {
      const { sessionID } = event
      const { text: block } = await decision(sessionID)
      const add = (text: string) => {
        if (!event.system.some(part => part.text === text)) event.system.push({ type: 'text', text })
      }
      if (block !== null) add(block)
      // Read after the start decision, so a chip line waiting on it is in before this request is built.
      await chipping.get(sessionID)
      const chip = chips.get(sessionID)
      if (chip !== undefined) add(chip)
      // A line about a miss reaches the next request only.
      for (const line of notices.get(sessionID) ?? []) add(line)
      notices.delete(sessionID)
    } catch (error) {
      warn(`cyber: no start block for this request: ${error instanceof Error ? error.message : String(error)}`)
    }
  })
  try {
    await ctx.session.hook('prompt', async (event: SessionPrompt) => {
      // A hook that throws can stop the message: never throw.
      try {
        if (!isChipMessage(event.prompt.text)) return
        const { sessionID } = event
        const turn = (chipping.get(sessionID) ?? Promise.resolve()).then(() => name(event))
        // The queue holds the turn whether it works or not; the error is reported below, once.
        chipping.set(sessionID, turn.catch(() => {}))
        await turn
      } catch (error) {
        warn(`cyber: no chip for this message: ${error instanceof Error ? error.message : String(error)}`)
      }
    })
  } catch (error) {
    // An OpenCode without the `prompt` hook: the start block still works, and a chip comes by asking or by restore.
    warn(`cyber: this OpenCode has no \`prompt\` hook, so a chip line in a message names no chip (${error instanceof Error ? error.message : String(error)})`)
  }
}
