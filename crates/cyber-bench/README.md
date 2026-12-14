# cyber-bench

Synthetic transcript history for cyber's benchmarks and guards, and a timer for cyber's hooks. Not published and not part of the `cyber` program.

```sh
cargo run -p cyber-bench --release -- gen --scale S --seed 7 /path/to/empty-dir
cargo run -p cyber-bench --release -- digest /path/to/empty-dir
```

`gen` writes into a missing or empty directory:

| Path | What is in it |
|---|---|
| `claude-code/<project>/<session>.jsonl` | Claude Code transcripts, with `<session>/subagents/agent-*.jsonl` sub-agent transcripts, and for a few files a background-task notice |
| `codex/YYYY/MM/DD/rollout-*.jsonl` | Codex rollouts |
| `opencode/opencode.db` | One OpenCode database, on the schema in `fixtures/opencode/schema.sql` |
| `synthetic.json` | The generator version, scale and seed |

Point a cyber home's `transcript_roots` at `claude-code`, `codex` and `opencode` under the directory, in a home made for the purpose, never a real one.

## Scales

The numbers are rounded and generic; none is taken from anyone's history. The turn counts are targets; `gen` prints what it wrote (S writes 4,037 turns, M 300,552).

| Scale | Files | OpenCode sessions | Turns, about | Bytes, about | For |
|---|---|---|---|---|---|
| S | 60 | 8 | 4,000 | 4 MB | `cargo test`, valgrind |
| M | 1,000 | 100 | 300,000 | 340 MB | local timing on an SSD |
| L | 4,000 | 400 | 2,000,000 (target, not generated yet) | several GB | a large bench home; build it once on a big disk |

## What is in it

- File sizes have a heavy tail: most files are small and a few hold a large share of the turns. No file is capped. At M the largest transcript is about 16 MB and none is over 20 MB, so the very large files of a long-lived real history (tens of MB) are not reproduced; a larger `tail` for M would add them.
- A session is mostly tool calls and results, with some assistant text and fewer user prompts. About two follow-up prompts in five are corrections.
- Prose and code words follow a Zipfian curve with some common English words on top. Paths, hex ids and UUIDs are drawn from wide spaces, so the full-text index grows a new term where real tool output would.
- About one Bash call in eight, and about one tool call in fifteen overall, fails, with `Exit code` or `<tool_use_error>` in the result.
- Secret-shaped strings come from `fixtures/redaction/leaks.txt` (every one invented), so redaction has work to do. Each one is already in the repository's gitleaks allow-list; the generator composes nothing new.
- Every transcript begins with `{"synthetic": true}`, and the database has a `synthetic` row in `kv`.

## Determinism

The output is a pure function of `GENERATOR_VERSION`, the scale and the seed: the generator has its own splitmix64 and reads no clock or environment. The bytes also depend on two shared fixtures, `fixtures/redaction/leaks.txt` and `fixtures/opencode/schema.sql`, and on the bundled SQLite and `serde_json` versions in `Cargo.lock`. `cyber-bench digest <dir>` prints a SHA-256 over every file's path, length and bytes; a test checks that two runs agree and another pins the digest of S with seed 7, so a change to the generator, a fixture or a dependency that moves the bytes fails CI (on Linux and macOS) until `GENERATOR_VERSION` is bumped and the constant updated. A bench result records the version.

## Hook timing

```sh
cargo build --release -p cyber -p cyber-bench
target/release/cyber-bench hooks --cyber target/release/cyber
target/release/cyber-bench hooks --cyber new/cyber --against old/cyber
```

`hooks` makes a scratch home and workspace in a temporary folder, with `HOME`, `CYBER_HOME`, `CODEX_HOME` and the XDG folders inside it and every agent's marker variable removed, so it never reads or writes a real home. It then starts each case as a new process, as an agent does, and times it from spawn to exit:

| Case | What runs |
|---|---|
| `spawn` | `cyber --version`: the cost of starting the process, the floor for every other case |
| `guard_bash` | `guard check --agent claude-code` on a Bash `ls -la`, which is allowed |
| `guard_bash_paths` | `guard check --agent claude-code` on a Bash call with a dozen path arguments, which is allowed: self-protection resolves the ones that could name a protected place |
| `guard_read` | the same on a Read of the entry note, which is allowed |
| `guard_blocked` | the same on a Write into the Cyber home, which self-protection blocks |
| `session_start` | `hook session-start --agent claude-code` for a new session, which prints the start block |
| `prompt` | `hook prompt` on that session's first prompt |
| `session_end` | `hook session-end` on that session |

Each case runs `--warmup` times untimed (10 by default), so the guard's rules are compiled and the files are cached, then `--runs` times timed (200 by default). The cases take turns, one run of each per round, so a slow moment on the machine lands on all of them. It checks every answer (an allowed call is not denied, the blocked one is, the start block is printed) and stops if one is wrong, because a fast wrong answer would not time the real path. It prints min, p50 (nearest rank), p99, max and mean in milliseconds, or with `--json` one object in microseconds.

`--against <older cyber>` runs both binaries in the same loop, each with its own scratch home, one call each in turn, and prints both tables and the new binary's p50 and p99 minus the old one's. That is how a release is compared with the last one: the same machine, the same minutes.

### What a run on a busy machine can show

On a 10-core Apple silicon Mac (macOS, aarch64) shared with other jobs (load average 7 to 8), a release build of `main` at `d17928f7` timed against a copy of itself gave:

| Case | p50, ms | p99, ms | Copy minus original, p50 | p99 |
|---|---|---|---|---|
| `spawn` | 3.06 | 6.62 | +0.19 | -0.59 |
| `guard_bash` | 4.11 | 13.44 | -0.00 | -0.53 |
| `guard_read` | 3.54 | 11.30 | +0.05 | -2.00 |
| `guard_blocked` | 6.66 | 24.98 | -0.19 | +4.40 |
| `session_start` | 5.53 | 57.70 | +0.14 | +8.51 |
| `prompt` | 4.74 | 60.93 | +0.15 | -2.90 |
| `session_end` | 13.77 | 36.46 | +0.84 | -14.52 |

The two binaries are identical, so every difference is noise. On a busy machine the p50 agrees to within 1 ms, but the p99 moves by up to 15 ms, more than fleet.md's 5 ms limit. A p99 comparison against that limit therefore needs a quiet machine and more runs, and a run like this one only bounds the p50.

## Not here yet

Churn (appending to files and re-ingesting), and a mode that deletes transcripts the index still holds, are not generated. `hooks` times only Claude Code's payloads, and only a home with no fleet: fleet.md's later pull requests add a case with a fleet copy. The S, M and L shapes have not been checked against any real index.
