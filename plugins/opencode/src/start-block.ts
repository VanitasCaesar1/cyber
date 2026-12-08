/**
 * The start block: hippo's required context, added to the system prompt of
 * every model request of a top-level session. `hippo hook session-start`
 * decides whether the session gets one. OpenCode builds the system prompt
 * again for each request and never stores it, so the block survives a
 * compaction without help and never enters the session's messages.
 */

import { realpath } from 'node:fs/promises'
import { homedir } from 'node:os'
import { sep } from 'node:path'
import type { Config } from './config.ts'
import { HippoError, runHippo } from './hippo.ts'
import type { Context, SessionContext } from './opencode.ts'

/**
 * The block hippo gives a session in `cwd`, or `undefined` when there is
 * none. `hippo hook session-start --agent opencode` decides: it reads the
 * session's `session_id` and `cwd` (sent as they are, so a folder that is
 * gone still reaches it) on standard input, and prints the block or nothing.
 * A hippo too old to know `--agent opencode` is asked the old way, through
 * `config show` and `context`; `onOld` is told once per run of that.
 */
export async function startBlock(cwd: string, sessionID: string, config: Config, onOld?: () => void): Promise<string | undefined> {
  try {
    const block = await runHippo(['hook', 'session-start', '--agent', 'opencode'], {
      command: config.command,
      cwd: homedir(),
      timeoutMs: config.timeoutMs,
      input: JSON.stringify({ session_id: sessionID, cwd }),
    })
    return block.trim() === '' ? undefined : block
  } catch (error) {
    if (!(error instanceof HippoError) || !OLD_HIPPO.test(error.message.replace(ANSI, ''))) throw error
    onOld?.()
    return oldStartBlock(cwd, config)
  }
}

/**
 * Clap's refusal of `--agent opencode` by a hippo that does not know it:
 * `invalid value 'opencode'` from 0.4.0 on, where `--agent` is a value list,
 * and `unexpected argument '--agent'` before, where the hook had none.
 * Colour codes, which clap writes when colour is forced, are removed first.
 */
const OLD_HIPPO = /invalid value 'opencode'|unexpected argument '--agent'/
const ANSI = /\x1b\[[0-9;]*m/g

/** The block as an older hippo gives it: the workspace's required context for a folder inside it. */
async function oldStartBlock(cwd: string, config: Config): Promise<string | undefined> {
  const run = (args: string[], dir: string) => runHippo(args, { command: config.command, cwd: dir, timeoutMs: config.timeoutMs })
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

/** The system part's text that carries `block`. */
export function startText(block: string): string {
  const safe = block.replaceAll('</system-reminder>', '<\\/system-reminder>')
  return '<system-reminder>\n'
    + "hippo's start block:\n\n"
    + `${safe.trimEnd()}\n`
    + '</system-reminder>'
}

/** How a warning reaches OpenCode's log: the plugin's console goes there. */
export type Warn = (message: string) => void

/**
 * Join the `context` hook. Each session is decided once per plugin
 * instance, at its first request: its text, or `null` for none. Requests
 * that arrive while hippo runs wait for the same answer.
 */
export async function addStartBlock(ctx: Context, config: Config, warn: Warn): Promise<void> {
  const decided = new Map<string, Promise<string | null>>()
  let warnedMissing = false
  let warnedOld = false
  const onOld = () => {
    if (warnedOld) return
    warnedOld = true
    warn('hippo: this hippo is older than the plugin and does not know `hook session-start --agent opencode`; the plugin asks it the old way. Update hippo.')
  }
  const decide = async (sessionID: string): Promise<string | null> => {
    try {
      const info = await ctx.session.get({ sessionID })
      // A sub-agent gets none, as a Claude Code sub-agent gets no SessionStart hook.
      if (info.parentID !== undefined && info.parentID !== null) return null
      const cwd = info.location?.directory ?? ctx.location.directory
      const block = await startBlock(cwd, sessionID, config, onOld)
      return block === undefined ? null : startText(block)
    } catch (error) {
      const missing = error instanceof HippoError && error.reason === 'missing'
      if (!missing || !warnedMissing) {
        const why = error instanceof Error ? error.message : String(error)
        warn(`hippo: no start block for this session: ${why}`)
      }
      warnedMissing ||= missing
      return null
    }
  }
  await ctx.session.hook('context', async (event: SessionContext) => {
    // A hook that throws can stop the model step: never throw.
    try {
      let text = decided.get(event.sessionID)
      if (text === undefined) {
        text = decide(event.sessionID)
        decided.set(event.sessionID, text)
      }
      const block = await text
      if (block !== null && !event.system.some(part => part.text === block)) {
        event.system.push({ type: 'text', text: block })
      }
    } catch (error) {
      warn(`hippo: no start block for this request: ${error instanceof Error ? error.message : String(error)}`)
    }
  })
}
