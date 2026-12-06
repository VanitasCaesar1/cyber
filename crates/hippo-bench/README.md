# hippo-bench

Synthetic transcript history for hippo's benchmarks and guards. Not published and not part of the `hippo` program.

```sh
cargo run -p hippo-bench --release -- gen --scale S --seed 7 /path/to/empty-dir
cargo run -p hippo-bench --release -- digest /path/to/empty-dir
```

`gen` writes into a missing or empty directory:

| Path | What is in it |
|---|---|
| `claude-code/<project>/<session>.jsonl` | Claude Code transcripts, with `<session>/subagents/agent-*.jsonl` sub-agent transcripts, and for a few files a background-task notice |
| `codex/YYYY/MM/DD/rollout-*.jsonl` | Codex rollouts |
| `opencode/opencode.db` | One OpenCode database, on the schema in `fixtures/opencode/schema.sql` |
| `synthetic.json` | The generator version, scale and seed |

Point a hippo home's `transcript_roots` at `claude-code`, `codex` and `opencode` under the directory, in a home made for the purpose, never a real one.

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

The output is a pure function of `GENERATOR_VERSION`, the scale and the seed: the generator has its own splitmix64 and reads no clock or environment. The bytes also depend on two shared fixtures, `fixtures/redaction/leaks.txt` and `fixtures/opencode/schema.sql`, and on the bundled SQLite and `serde_json` versions in `Cargo.lock`. `hippo-bench digest <dir>` prints a SHA-256 over every file's path, length and bytes; a test checks that two runs agree and another pins the digest of S with seed 7, so a change to the generator, a fixture or a dependency that moves the bytes fails CI (on Linux and macOS) until `GENERATOR_VERSION` is bumped and the constant updated. A bench result records the version.

## Not here yet

Churn (appending to files and re-ingesting), and a mode that deletes transcripts the index still holds, are not generated. The S, M and L shapes have not been checked against any real index.
