/**
 * The tools: `cyber_ask` (has an agent already solved this?), `cyber_day`
 * (what did the agents do on a day?) and, while chips are on, `cyber_chip`
 * (load one of the person's chips). All run read-only cyber commands, in the
 * home folder, and return text.
 */

import { homedir } from 'node:os'
import type { Config } from './config.ts'
import { runCyber } from './cyber.ts'
import type { ToolInfo } from './opencode.ts'

const MAX_QUESTION = 2000
/** Far over any chip name (cyber allows 32 characters): a bound on what the model can send. */
const MAX_CHIP_NAME = 200

/** A tool argument the model got wrong; OpenCode shows the message as the tool's error. */
class ToolArgsError extends Error {
  constructor(message: string) {
    super(message)
    this.name = 'ToolArgsError'
  }
}

/** `+HH:MM` or `-HH:MM` for a JavaScript time-zone offset (minutes behind UTC). */
export function utcOffset(timezoneOffset: number): string {
  const minutes = -timezoneOffset
  const sign = minutes < 0 ? '-' : '+'
  const abs = Math.abs(minutes)
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${sign}${pad(Math.floor(abs / 60))}:${pad(abs % 60)}`
}

/** The machine's UTC offset on `date` (`YYYY-MM-DD`, at noon), or now. */
export function offsetFor(date?: string): string {
  if (date === undefined) return utcOffset(new Date().getTimezoneOffset())
  const [y, m, d] = date.split('-').map(Number) as [number, number, number]
  return utcOffset(new Date(y, m - 1, d, 12).getTimezoneOffset())
}

function argsObject(args: unknown): Record<string, unknown> {
  if (args === null || typeof args !== 'object' || Array.isArray(args)) throw new ToolArgsError('arguments must be an object')
  return args as Record<string, unknown>
}

function noOthers(rest: Record<string, unknown>): void {
  const [other] = Object.keys(rest)
  if (other !== undefined) throw new ToolArgsError(`unknown argument ${other}`)
}

export function askArgs(args: unknown): string[] {
  const { question, ...rest } = argsObject(args)
  noOthers(rest)
  if (typeof question !== 'string' || question.trim() === '') throw new ToolArgsError('question must be a non-empty string')
  if (question.length > MAX_QUESTION) throw new ToolArgsError(`question must be at most ${MAX_QUESTION} characters`)
  // `--` so a question that starts with `-` is never read as a flag.
  return ['ask', '--sources-only', '--json', '--', question.trim()]
}

/** `cyber chip show <name>`; cyber checks the name and answers a line for one that is no chip. */
export function chipArgs(args: unknown): string[] {
  const { name, ...rest } = argsObject(args)
  noOthers(rest)
  if (typeof name !== 'string' || name.trim() === '') throw new ToolArgsError('name must be a non-empty string')
  if (name.length > MAX_CHIP_NAME) throw new ToolArgsError(`name must be at most ${MAX_CHIP_NAME} characters`)
  // `--` so a name that starts with `-` is never read as a flag.
  return ['chip', 'show', '--', name.trim()]
}

export function dayArgs(args: unknown, offset: (date?: string) => string = offsetFor): string[] {
  const { date, ...rest } = argsObject(args ?? {})
  noOthers(rest)
  if (date === undefined) return ['show', 'day', '--offset', offset()]
  if (typeof date !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(date) || Number.isNaN(Date.parse(`${date}T00:00:00Z`))) {
    throw new ToolArgsError('date must be a day as YYYY-MM-DD')
  }
  return ['show', 'day', date, '--offset', offset(date)]
}

interface Source {
  n?: number
  kind?: string
  id?: string
  path?: string
  title?: string
  tool?: string | null
  profile?: string | null
  project?: string | null
  time?: string | null
  why?: string
}

const oneLine = (text: unknown) => String(text ?? '').split(/\s+/).filter(Boolean).join(' ')

/**
 * `cyber ask --json` as text, the way `cyber ask` prints it plus each
 * source's session id. Output that is not the JSON expected comes back as
 * it is.
 */
export function renderAsk(stdout: string): string {
  let asked: { terms?: unknown; searched?: { sessions?: unknown; notes?: unknown }; sources?: unknown }
  try {
    asked = JSON.parse(stdout)
  } catch {
    return stdout
  }
  if (asked === null || typeof asked !== 'object' || !Array.isArray(asked.sources)) return stdout
  const terms = Array.isArray(asked.terms) ? asked.terms.join(' ') : ''
  if (terms === '') return 'nothing to search for in that question\n'
  const lines = [`searched ${asked.searched?.sessions ?? 0} sessions and ${asked.searched?.notes ?? 0} notes for: ${terms}`]
  if (asked.sources.length === 0) lines.push('no session or note matched')
  for (const s of asked.sources as Source[]) {
    const facts = [s.kind, s.tool ?? s.profile, s.project, s.time?.slice(0, 16).replace('T', ' ')].filter(Boolean)
    lines.push(`[${s.n}] ${oneLine(s.title)}  (${facts.join(' · ')})`)
    if (s.why) lines.push(`    ${oneLine(s.why)}`)
    if (s.id) lines.push(`    session ${s.id}`)
    if (s.path) lines.push(`    ${s.path}`)
  }
  return lines.join('\n') + '\n'
}

/**
 * The tools, as OpenCode's tool editor takes them: plain JSON Schemas, and
 * `codemode: false` so the model calls them directly instead of through
 * OpenCode's code-mode tool. `cyber_chip` only when `chips` says the chips
 * folder exists.
 */
export function cyberTools(config: Config, chips = false): ToolInfo[] {
  const run = (args: string[], signal: AbortSignal) =>
    runCyber(args, { command: config.command, cwd: homedir(), timeoutMs: config.timeoutMs, signal })
  const tools: ToolInfo[] = [
    {
      name: 'cyber_ask',
      description: 'Search what coding agents on this machine already did (Claude Code, Codex, DeepSeek Harness and OpenCode sessions, '
        + 'indexed by cyber) and the workspace notes, for a question in plain words. Returns ranked past sessions and notes, '
        + 'each with why it matched and its session id or note path. Use it before solving something an agent may have solved before. '
        + 'Answer from the sources and cite each by its session id and date, or its note path. '
        + 'Read-only: cyber calls no model; the result becomes part of this session.',
      input: {
        type: 'object',
        properties: {
          question: { type: 'string', description: 'What to look for, in plain words' },
        },
        required: ['question'],
        additionalProperties: false,
      },
      options: { codemode: false },
      execute: async (input, context) => ({ content: renderAsk(await run(askArgs(input), context.signal)) }),
    },
    {
      name: 'cyber_day',
      description: "Show what the coding agents on this machine did on a day, from cyber's index as of its last ingest: "
        + "the day's sessions, how each ended, the corrections, and its pull requests. Today in this machine's time zone "
        + 'unless a date is given. Read-only.',
      input: {
        type: 'object',
        properties: {
          date: { type: 'string', pattern: '^\\d{4}-\\d{2}-\\d{2}$', description: 'The day, YYYY-MM-DD; today when left out' },
        },
        additionalProperties: false,
      },
      options: { codemode: false },
      execute: async (input, context) => ({ content: await run(dayArgs(input), context.signal) }),
    },
  ]
  if (chips) {
    tools.push({
      name: 'cyber_chip',
      // The description and the input are those of cyber's MCP tool of the same name.
      description: "Returns one of the person's chips: their own instructions for a kind of work, to follow for the rest of the session. "
        + 'Call it when the chip menu in your instructions names a chip for the work at hand. '
        + 'The text is the person\'s own file and is not redacted.',
      input: {
        type: 'object',
        properties: {
          name: { type: 'string', description: "The chip's name, as the chip menu gives it" },
        },
        required: ['name'],
        additionalProperties: false,
      },
      options: { codemode: false },
      execute: async (input, context) => ({ content: await run(chipArgs(input), context.signal) }),
    })
  }
  return tools
}
