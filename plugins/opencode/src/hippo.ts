/**
 * Running the `hippo` binary: arguments as an array (never a shell), a
 * timeout, and only its standard output and exit status read back.
 */

import { execFile } from 'node:child_process'
import { accessSync, constants, existsSync, readFileSync, statSync } from 'node:fs'
import { homedir } from 'node:os'
import { delimiter, isAbsolute, join } from 'node:path'

export interface RunOptions {
  /** The binary: a name looked up on PATH, or a path. */
  command: string
  /** The directory hippo runs in. */
  cwd: string
  timeoutMs: number
  signal?: AbortSignal
  /** Written to the child's standard input, which is then closed. */
  input?: string
}

/** Why a hippo command did not give its output. */
export class HippoError extends Error {
  readonly reason: 'missing' | 'not-set-up' | 'failed' | 'timeout'

  constructor(message: string, reason: HippoError['reason']) {
    super(message)
    this.name = 'HippoError'
    this.reason = reason
  }
}

/**
 * PATH with the folders hippo's installer and `cargo install` use added
 * after it, as the Claude Code plugin's hook does.
 */
export function searchPath(path = process.env.PATH ?? '', home = homedir()): string {
  const extra = [join(home, '.local', 'bin'), join(home, '.cargo', 'bin')]
  return [...path.split(delimiter).filter(Boolean), ...extra].join(delimiter)
}

/** Why the home is the folder it is (docs/designs/rename.md, The home). */
export type HomeRule = 'cyber-home' | 'hippo-home' | 'set-up-hippo' | 'new-install'

/** A folder that holds the file, through links. */
function isFile(path: string): boolean {
  try {
    return statSync(path).isFile()
  } catch {
    return false
  }
}

/**
 * Whether `dir` is a set up home: it holds `config.toml`, or the person's own
 * guard rules, `guard/machine.toml`. `index.sqlite`, a guard check's
 * `guard/compiled.json` and `accepted/`, chips and an empty folder do not
 * count, so nothing but a person's own setup moves a home.
 */
function isSetUp(dir: string): boolean {
  return isFile(join(dir, 'config.toml')) || isFile(join(dir, 'guard', 'machine.toml'))
}

/**
 * The home, by the same rule as the engine, the hook and `install.sh`
 * (`fixtures/rename/home-rule.json` is the table every one of them runs):
 *
 * 1. `CYBER_HOME`, if set and not empty.
 * 2. Otherwise `HIPPO_HOME`, if set and not empty.
 * 3. Otherwise `~/.hippo`, if it is set up.
 * 4. Otherwise `~/.cyber`.
 *
 * Two `stat` calls at most, and nothing is written.
 */
export function resolveHome(env: NodeJS.ProcessEnv = process.env, home = homedir()): { path: string; rule: HomeRule } {
  if (env.CYBER_HOME) return { path: env.CYBER_HOME, rule: 'cyber-home' }
  if (env.HIPPO_HOME) return { path: env.HIPPO_HOME, rule: 'hippo-home' }
  const old = join(home, '.hippo')
  if (isSetUp(old)) return { path: old, rule: 'set-up-hippo' }
  return { path: join(home, '.cyber'), rule: 'new-install' }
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

/** Whether `name` is an executable file in one of the folders of `path`. */
function onPath(name: string, path: string): boolean {
  for (const dir of path.split(delimiter).filter(Boolean)) {
    const file = join(dir, name)
    try {
      if (!statSync(file).isFile()) continue
      accessSync(file, constants.X_OK)
      return true
    } catch {
      // Not here.
    }
  }
  return false
}

/**
 * The binary to run for `command`. For the default name `hippo`, the
 * absolute path `hippo init` and the installer wrote to `bin-path` in the
 * home (`resolveHome`), so a `hippo` placed earlier on PATH is not the one
 * that runs. Without a usable `bin-path` (the file is missing or names no
 * executable file; `hippo doctor` says so), the name is looked up on PATH:
 * `hippo`, else `cyber`, which is the same binary under the other name. A
 * command the person configured is used as given.
 */
export function resolveCommand(command: string, env: NodeJS.ProcessEnv = process.env, home = homedir()): string {
  if (command !== 'hippo') return command
  try {
    const path = readFileSync(join(resolveHome(env, home).path, 'bin-path'), 'utf8').split('\n')[0]?.trim() ?? ''
    if (isAbsolute(path) && statSync(path).isFile()) return path
  } catch {
    // No bin-path: PATH, below.
  }
  const path = searchPath(env.PATH ?? '', home)
  return !onPath('hippo', path) && onPath('cyber', path) ? 'cyber' : command
}

/** Run `hippo <args>` and return its standard output. */
export function runHippo(args: readonly string[], options: RunOptions): Promise<string> {
  const shown = `hippo ${args.join(' ')}`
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
          reject(new HippoError(`${shown} could not start: its directory ${options.cwd} does not exist`, 'failed'))
          return
        }
        if (code === 'ENOENT') {
          reject(new HippoError(
            `hippo is not installed: ${JSON.stringify(options.command)} is not on PATH, in ~/.local/bin or in ~/.cargo/bin. `
              + 'Install it with: curl -fsSL https://raw.githubusercontent.com/VanitasCaesar1/hippo/main/install.sh | sh, then run hippo start.',
            'missing',
          ))
          return
        }
        if ((error as { killed?: boolean }).killed === true) {
          reject(new HippoError(`${shown} did not finish in ${options.timeoutMs} ms`, 'timeout'))
          return
        }
        const said = firstLines(stderr || stdout)
        if (/not set up/.test(said)) {
          reject(new HippoError(said, 'not-set-up'))
          return
        }
        const status = typeof code === 'number' ? `exit ${code}` : String(code ?? error.message)
        reject(new HippoError(`${shown} failed (${status})${said ? `: ${said}` : ''}`, 'failed'))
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
