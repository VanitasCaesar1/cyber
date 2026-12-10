/**
 * Running the `cyber` binary: arguments as an array (never a shell), a
 * timeout, and only its standard output and exit status read back.
 */

import { execFile } from 'node:child_process'
import { existsSync, readFileSync, statSync } from 'node:fs'
import { homedir } from 'node:os'
import { delimiter, isAbsolute, join } from 'node:path'

export interface RunOptions {
  /** The binary: a name looked up on PATH, or a path. */
  command: string
  /** The directory cyber runs in. */
  cwd: string
  timeoutMs: number
  signal?: AbortSignal
  /** Written to the child's standard input, which is then closed. */
  input?: string
}

/** Why a cyber command did not give its output. */
export class CyberError extends Error {
  readonly reason: 'missing' | 'not-set-up' | 'failed' | 'timeout'

  constructor(message: string, reason: CyberError['reason']) {
    super(message)
    this.name = 'CyberError'
    this.reason = reason
  }
}

/**
 * PATH with the folders cyber's installer and `cargo install` use added
 * after it, as the Claude Code plugin's hook does.
 */
export function searchPath(path = process.env.PATH ?? '', home = homedir()): string {
  const extra = [join(home, '.local', 'bin'), join(home, '.cargo', 'bin')]
  return [...path.split(delimiter).filter(Boolean), ...extra].join(delimiter)
}

/** Why the home is the folder it is. */
export type HomeRule = 'cyber-home' | 'default'

/**
 * The home, by the same rule as the engine, the hook and `install.sh`
 * (`fixtures/home-rule.json` is the table every one of them runs):
 *
 * 1. `CYBER_HOME`, if set and not empty.
 * 2. Otherwise `~/.cyber`.
 *
 * Nothing is read or written.
 */
export function resolveHome(env: NodeJS.ProcessEnv = process.env, home = homedir()): { path: string; rule: HomeRule } {
  if (env.CYBER_HOME) return { path: env.CYBER_HOME, rule: 'cyber-home' }
  return { path: join(home, '.cyber'), rule: 'default' }
}

/**
 * Whether chips are on: the home (`resolveHome`) has a `chips` folder, as
 * the engine checks it (`chips::on`). One `stat`.
 */
export function chipsOn(env: NodeJS.ProcessEnv = process.env, home = homedir()): boolean {
  try {
    return statSync(join(resolveHome(env, home).path, 'chips')).isDirectory()
  } catch {
    return false
  }
}

/**
 * The binary to run for `command`. For the default name `cyber`, the
 * absolute path `cyber init` and the installer wrote to `bin-path` in the
 * home (`resolveHome`), so a `cyber` placed earlier on PATH is not the one
 * that runs. Without a usable `bin-path` (the file is missing or names no
 * executable file; `cyber doctor` says so), the name is looked up on PATH.
 * A command the person configured is used as given.
 */
export function resolveCommand(command: string, env: NodeJS.ProcessEnv = process.env, home = homedir()): string {
  if (command !== 'cyber') return command
  try {
    const path = readFileSync(join(resolveHome(env, home).path, 'bin-path'), 'utf8').split('\n')[0]?.trim() ?? ''
    if (isAbsolute(path) && statSync(path).isFile()) return path
  } catch {
    // No bin-path: PATH.
  }
  return command
}

/** Run `cyber <args>` and return its standard output. */
export function runCyber(args: readonly string[], options: RunOptions): Promise<string> {
  const shown = `cyber ${args.join(' ')}`
  return new Promise((resolve, reject) => {
    const child = execFile(
      resolveCommand(options.command),
      [...args],
      {
        cwd: options.cwd,
        env: { ...process.env, PATH: searchPath() },
        timeout: options.timeoutMs,
        killSignal: 'SIGKILL',
        maxBuffer: 16 * 1024 * 1024,
        encoding: 'utf8',
        signal: options.signal,
        windowsHide: true,
      },
      (error, stdout, stderr) => {
        if (error === null) {
          resolve(stdout)
          return
        }
        if (error.name === 'AbortError') {
          reject(error)
          return
        }
        const code = (error as NodeJS.ErrnoException).code
        if (code === 'ENOENT' && !existsSync(options.cwd)) {
          reject(new CyberError(`${shown} could not start: its directory ${options.cwd} does not exist`, 'failed'))
          return
        }
        if (code === 'ENOENT') {
          reject(new CyberError(
            `cyber is not installed: ${JSON.stringify(options.command)} is not on PATH, in ~/.local/bin or in ~/.cargo/bin. `
              + 'Install it with: curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/cyber/main/install.sh | sh, then run cyber start.',
            'missing',
          ))
          return
        }
        if ((error as { killed?: boolean }).killed === true) {
          reject(new CyberError(`${shown} did not finish in ${options.timeoutMs} ms`, 'timeout'))
          return
        }
        const said = firstLines(stderr || stdout)
        if (/not set up/.test(said)) {
          reject(new CyberError(said, 'not-set-up'))
          return
        }
        const status = typeof code === 'number' ? `exit ${code}` : String(code ?? error.message)
        reject(new CyberError(`${shown} failed (${status})${said ? `: ${said}` : ''}`, 'failed'))
      },
    )
    if (options.input !== undefined) {
      child.stdin?.on('error', () => {})
      child.stdin?.end(options.input)
    }
  })
}

function firstLines(text: string, count = 5): string {
  return text.trim().split('\n').slice(0, count).join('\n')
}
