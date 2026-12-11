# Guard rules that hold a correction

*   **Author:** Chakravarthi Chintapatla
*   **Status:** Draft, reviewed (EGM, 10 December 2026)
*   **Date:** 2026-12-10
*   **Parent:** [The 1.2 plan](../plan-1.2.md), part P1. Amends [guard.md](guard.md) and [common.md](common.md#which-direction-is-loosening).

--------------------------------------------------------------------------------

## Overview

The guard checks each tool call an agent is about to make against rules. Today a person's own rule is a regular expression over the whole shell script, applies to every session on the machine or to the one configured workspace, and can only warn. That is enough for the security risks the guard was built for. It is not enough to hold a correction such as "never run `eas build` in this repository" or "call this API with `curl --compressed`".

This design adds four things to the rule format and to how the guard reads it:

1.  **`command`, with `args`:** a rule matches a command that runs, by its program and arguments, not text that mentions it.
2.  **`unless`:** a second pattern over the same command's arguments that stops the rule, for "X without Y".
3.  **`repo`:** a machine rule that applies only in the listed repositories.
4.  **`ask` and `block` take effect,** each new or newly acting rule measured on the person's own history first.

It also makes older readers keep every rule they can read, and makes each new key part of a rule's identity, so that no edit can weaken a rule without `cyber accept`.

### Terms

*   **Guard rule:** a `[[rule]]` in a `cyber-guard` block. Rules come from four **layers**: the built-ins, the machine's `machine.toml`, the workspace's guard note (`Guard.md`, committed with the repository), and packs.
*   **Accepted set:** the rules this machine last accepted. **Tightening** (a new rule, a stricter action) applies at once; **loosening** (a removed rule, a lower action, a new allow entry) waits until the person runs `cyber accept` on that machine ([common.md, rule 3](common.md#rule-3-tightening-takes-effect-at-once-loosening-needs-a-local-accept-on-each-machine)).
*   **In force:** the rules the guard applies now: the accepted set merged with what changed since, as `compiled.json` holds them.
*   **Measured:** the guard has replayed a rule over the person's indexed calls and knows how often it would fire (below).
*   **Releases:** **1.0** is the release this design follows. **The reader release** is the first release after 1.0 (1.0.x or 1.1, whichever comes first); it carries only the lenient reader. **1.2** carries the rest.

## The Problem

On 10 December 2026 the maintainer's 116 kept and pending rules were labelled by route ([the plan's P0](../plan-1.2.md#p0-the-first-experiment-done)). 17 were guard-shaped. 15 of them could be written as today's `match` or `path` rules and were replayed with `cyber guard test` over 280,732 calls from 30 days; the other 2 need a key that does not exist. The guard could not hold them well:

*   **Mentions fire.** A `match` rule reads the whole script. Five of the 15 fired mostly on calls that only mention the command: `grep "eas build" docs/`, `find . -name playwright`, a quoted recall query, `pgrep -fl xcodebuild`. One of them fired 2,563 times in 30 days.
*   **"Without" cannot be said.** Rust's `regex` crate has no lookahead, so "`curl` to this host without `--compressed`" or "`go test` without `-run`" has no pattern. 3 of the 17 guard-shaped rules need it.
*   **Most command rules belong to one repository.** "No EAS builds" holds in one product's repository and is wrong in another's. A rule today is machine-wide, or in the one workspace's note.
*   **Nothing can be stopped.** Every rule warns. Four rules say "unless the person asks", which is `ask`. [guard.md](guard.md#rollout) planned `ask` and `block` for when `guard test` counts showed which defaults are quiet; the 5% check it describes for a new `ask` or `block` rule was never built.

Two contract problems stand in the way of any new key:

*   **An older reader drops the whole block.** `BlockSpec` and `RuleSpec` deny unknown fields, and `read_block` returns at the first parse error. A team note with one rule using a new key would leave an older Cyber with none of that block's rules, `remote-script` and `credential-read` settings included.
*   **A rule's identity misses new keys.** `Rule::id()` is (layer, kind, name, match, path, reason). Adding `unless = '.*'` to an existing `block` rule would keep its id, so the merge would treat the weakened rule as the same rule and no `accept` would be asked.

## Goals

*   **Commands, not mentions.** A `command` rule fires on the program that runs, also inside `bash -c`, `sh -c`, `eval`, `xargs` and wrappers such as `npx`, `env`, `sudo` and `timeout`, and never on a `grep`, `find`, `echo`, `command -v` or quoted text that names it. Measured on **the precision set**: a synthetic history that `scripts/guard-precision/` generates with every call labelled by the rules that should fire on it, 2,000 calls. Every labelled case scores precision and recall 1.0; the known misses below are labelled as misses.
*   **"Without".** `unless` stops a rule when the same command's arguments match it, and nothing else on the line can satisfy it.
*   **One repository.** A machine rule with `repo` fires only in sessions whose git repository is in the list, including its worktrees stored anywhere on disk.
*   **Stopping.** `ask` and `block` act for every agent the guard is installed in. Where an agent cannot ask the person, `ask` refuses as `block` does.
*   **Measured before acting.** A rule that would ask or block acts only once it is measured at or under the bar on the person's last 30 days of calls in its own scope: 5% for a rule a person, team or pack wrote, 1% for a built-in kind's default. Above the bar it warns until the person runs `cyber accept`.
*   **No silent loss, no silent loosening.** A Cyber from the reader release on skips only the rule it cannot read. Any edit to `command`, `args`, `unless` or `repo` is a removal plus an addition, so the old rule stays in force until `cyber accept`.
*   **Speed.** `guard check` stays within guard.md's target: p50 under 20 ms per call, process start included, on the precision set with a release build.

## Non-Goals

*   **MCP tool inputs.** 2 of the 116 rules are about a tool's arguments rather than a shell command. Not in 1.2; no design yet.
*   **What the shell text does not show.** A script written to a file and run later, a language runtime, an alias, a `cd` into another repository within the script. These stay known misses in the precision set, as guard.md records them.
*   **A model judging calls.** Rejected in guard.md for speed, repeatability and injection; unchanged.
*   **New built-in kinds.** `unknown-egress` and `command-from-fetched` keep their own plan.
*   **Writing rules for the person.** How a drafted rule becomes a guard rule, and who may add it, is [routes.md](routes.md).

## Critical User Journeys

The journeys use this rule in `machine.toml` (the format is under [The rule format](#the-rule-format)):

```toml
[[rule]]
name = "No EAS in this repository"
command = "eas"
args = '^(build|update|submit)\b'
unless = '(^| )--local( |$)'
repo = ["github.com/acme/shop"]
action = "block"
reason = "This repository builds locally, never through EAS."
```

### CUJ 1: a command, in one repository, not its mentions

*   **Given:** the rule above, measured and in force.
*   **When:** an agent in a worktree of that repository runs `cd app && npx eas build --platform ios`; then `grep -rn "eas build" docs/`; then `eas build --local`; then, in another repository, `eas build`.
*   **Then:** the first is refused with `cyber guard: This repository builds locally, never through EAS. (rule "No EAS in this repository").`; the other three run with no answer from the guard.

### CUJ 2: "without"

*   **Given:** a rule `command = "curl"`, `args = 'api\.example\.com/catalog'`, `unless = '(^| )--compressed( |$)'`, `action = "warn"`.
*   **When:** an agent runs `curl -s https://api.example.com/catalog/dump -o d.json; echo --compressed`.
*   **Then:** the guard warns, because `--compressed` belongs to `echo`, and `unless` reads only `curl`'s arguments.

### CUJ 3: an older teammate

*   **Given:** a team's guard note gains a rule with `unless`. Three teammates run Cyber 1.2, the reader release, and 1.0.
*   **When:** each one's guard compiles.
*   **Then:**
    *   **1.2:** applies the rule.
    *   **The reader release:** skips that one rule, applies the rest, and `cyber doctor` says `Guard.md: rule "…" uses unless, which this Cyber does not know; skipped`.
    *   **1.0, with an accepted set:** cannot parse the block, so every rule of it counts as removed; removals wait, so the accepted rules stay in force and `cyber doctor` lists the loosening as waiting.
    *   **1.0, on a fresh clone:** the note's rules are absent, the state before the note existed, and `cyber doctor` says the block does not parse.

    On any of them from the reader release on, `cyber doctor` also says the note uses a key newer than the workspace's `min_cyber_version` and names the value to set.

### CUJ 4: an agent weakens a rule

*   **Given:** the note has a `block` rule `command = "kubectl"`, `args = '--context[= ]prod'`, accepted.
*   **When:** an agent, steered by text it read, adds `unless = '.*'` to it.
*   **Then:** the edited rule has a new id. The old rule counts as removed, so it stays in force and `cyber doctor` says "loosening waiting: rule removed"; the new rule is added. The call is still refused until the person runs `cyber accept` and accepts the removal.

### CUJ 5: turning `ask` and `block` on

*   **Given:** a machine upgrades to 1.2. Its team note has, written while every rule only warned, `match = 'git'` at `block`.
*   **When:** the measurement runs (after the next ingest, or `cyber guard test`).
*   **Then:** the rule would have fired on 11% of the workspace's calls in 30 days, over the 5% bar, so it keeps acting as `warn`. `cyber doctor` and `cyber guard status` say: `rule "…" runs as warn: it would have blocked 11% of your calls in 30 days; cyber accept applies it as written`. After `cyber accept`, it blocks, and a later measurement does not change that.

### CUJ 6: an agent that cannot be asked

*   **Given:** an `ask` rule is in force.
*   **When:** Codex (whose `PreToolUse` cannot ask), Cursor, `claude -p`, or Claude Code in `bypassPermissions` makes a matching call.
*   **Then:** the call is refused, and the reason says nobody could be asked and names `cyber guard allow` or the rule to change, as [guard.md's headless rule](guard.md#part-b-before-the-fact-a-guard-in-the-agent) says.

## Technical Plan

```text
 tool call (hook payload)
        │
        ▼
 parse_call ──► Call { tool, input, cwd | roots, session, headless }
        │
        ├─► shell script? ── shell parser ──► simple commands ──► (program, args)
        │                         (bash -c, sh -c, eval, shell-fed heredocs read in)
        ├─► folder ── repository lookup ──► repository key   (only when an in-force rule has `repo`)
        ▼
 evaluate: kinds │ match │ path │ command(+args, unless) ── filtered by layer and repo
        ▼
 decide: strictest in-force action; ask→block when nobody can be asked
        ▼
 respond (per agent) + log
```

The measuring gate is not in this path: it runs when the rules compile, so an unmeasured rule is already `warn` in `compiled.json`.

### The rule format

A `cyber-guard` block in a note, and `machine.toml`, take one new kind of rule (the example under [Critical User Journeys](#critical-user-journeys)):

*   `command` is a program's base name, or a list (`["eas", "eas-cli"]`).
*   `args` (optional) is a pattern over the command's arguments, joined by single spaces (the empty string when there are none).
*   `unless` (optional) is a pattern over the same string; a match stops the rule.
*   `repo` (optional) lists repositories as normalised remotes (`github.com/acme/shop`) or folders (`/…` or `~/…`).
*   A rule has exactly one of `kind`, `match`, `path` or `command`.
*   `args` and `unless` are allowed only with `command`. `unless` on a `match` rule would read the whole script, so `curl … ; echo --compressed` would satisfy it.
*   `repo` is allowed with `match`, `path` or `command`, only in `machine.toml`. A note applies to its workspace already, and a path-keyed repository in a committed file would name a folder on one person's machine. A pack cannot set it.
*   `kind` rules take none of the new keys: a built-in kind's reach is set by its allow lists.
*   `args`, `unless` and `match` are Rust `regex` patterns (linear time, no backtracking), checked when the block is read.

### Reading rules: skip one, keep the rest

`read_block` parses a block as a TOML table first. `[allow]` is parsed on its own; each `[[rule]]` entry is parsed on its own. An entry with a key this Cyber does not know, or a missing or doubled matcher, is skipped with one problem line naming the source, the rule's `name` (or its position) and the key. An unknown top-level table is a problem line too. Everything else applies.

This ships alone in the reader release ([Rollout](#rollout)), so that every Cyber that might read a note with `command`, `unless` or `repo` keeps the note's other rules.

1.0 still fails the whole block. Two existing mechanisms bound the damage, and this design adds a third:

*   **The merge.** On a machine with an accepted set, a rule that disappears from the candidate counts as removed, and a removal waits. So the accepted rules stay in force.
*   **No accepted set** (a fresh clone): the note's rules are absent, the state before the note existed. `cyber doctor` reports the parse error.
*   **The floor, as a check.** A workspace's `min_cyber_version` (in `.cyber/cyber.toml`) is raised today only by `cyber config set`. Below it, an older Cyber stops running `lessons`, `dream` and `review` in that workspace, and keeps running `guard check` with the rules it can read ([common.md, rule 2](common.md)); so the floor tells a teammate to upgrade, and does not change what their guard drops. From the reader release, `cyber doctor` reads the guard note and, when it uses a key newer than `min_cyber_version`, reports `the guard note uses <key>, which needs Cyber <version>; set min_cyber_version = "<version>" in .cyber/cyber.toml`.

### Identity, hashing and the loosening table

`Rule` (in `compiled.json`) gains four optional fields: `command` (a list), `args`, `unless`, `repo` (a list), each left out when absent, so a set with none of them serialises, and hashes, exactly as before. `Rule::id()` gains all four.

So an edit to any of them changes the id: the merge keeps the old rule (a removal waits) and adds the new one (an addition applies), and both are in force until `accept`. common.md's table changes from "any edit to a `match` rule" to "any edit to a rule's `match`, `command`, `args`, `unless` or `repo` (counted as remove + add)". A new rule that has `unless` or `repo` is still an addition and applies at once: it can only add refusals.

An older Cyber reading a `compiled.json` with the new fields drops them on read, computes a different hash, and sets the file aside as guard.md already describes, starting again from its built-in rules.

### Matching a command

`evaluate` gains a branch for `command` rules. For a shell call it splits the script with the x-ray's shell parser, which already splits `;`, `&&`, `||` and pipes, leaves heredoc bodies out, and reads the script of `bash -c`, `sh -c` and `zsh -c` in place. Changes to the parser:

*   **`eval`:** its arguments, joined, are read as a script, as `bash -c` is.
*   **`xargs`:** treated as a wrapper; the program after its flags is the one that runs.
*   **A heredoc fed to a shell** (`bash <<'EOF'`, `sh -s <<EOF`, `zsh <<EOF`): the body is read as a script. A heredoc fed to anything else (`python3 - <<EOF`, `cat > file <<EOF`) is data.
*   **`bash -c` only where it runs:** the script of `bash -c` is read in place when `bash` is the command's program (with combined flags such as `-lc`), and after any other program except `echo` and `printf`, so `echo bash -c 'eas build'` is a mention while `find . -exec bash -c '…'` and a wrapper script's `zsh -c '…'` still run.
*   **`command -v` and `command -V`** look a program up; they run nothing.
*   **`sudo -u <user>`** (and `-g`, `-h`): the value is skipped, so the program is the one after it.

For each simple command, the parser gives the program's base name and its arguments past wrappers. The rule fires when the base name is one of `command`, `args` (if given) matches the joined arguments, and `unless` (if given) does not. Arguments are words as the parser leaves them, quotes removed, so `npx eas "build"` and `eas build` read alike.

A `command` rule never reads a file call. A `path` rule keeps doing that.

### Matching a repository

A rule with `repo` is active only when the session's repository is in its list:

*   **The session's folder** is the call's `cwd`, or for Cursor (whose payload has no `cwd`) the first of `workspace_roots` that resolves to a repository.
*   **The repository** is found as `scope::repository` finds it: it walks up reading `.git` files, without running git, and resolves a worktree to its main root, so a T3 Code or Claude Code worktree in another folder still matches.
*   **Comparing:** an entry with no leading `/` or `~` is a remote, normalised as `org::repo::normalise` does (so `git@github.com:Acme/Shop.git` and `github.com/acme/shop` are equal), and matches a repository whose `origin` is that remote. An entry starting with `/` or `~` is a folder and matches the repository whose main root it is, after both are canonicalised, whether or not that repository has a remote.
*   **No folder, or no repository:** a `repo` rule does not fire. A rule meant to fire everywhere has no `repo`.

The lookup runs only when an in-force rule has `repo`, so machines without such rules pay nothing.

### Measuring before acting

**The gate lives in the merge.** When the rules compile, each `ask` or `block` rule in the candidate set goes through one more step:

*   it already acts at that action in the accepted set: it keeps acting;
*   else, it is measured at or under the bar: it acts at once (raising an action is tightening);
*   else, it enters the in-force set at `warn`, with its configured action kept beside it, and the waiting list says `measuring` or `runs as warn: it would have <asked|blocked> N% of your calls in 30 days`.

`cyber accept` takes the candidate set as written, as it does today, so every rule acts at its configured action, and the accepted hash records that. A later measurement never lowers a rule that acts: the gate applies only on the way in. Each built-in kind whose default is `ask` (`credential-read` of private keys, keychains and wallets; `remote-script` from a host not on the allow list) goes through the same gate as one entry per kind.

On the first compile by 1.2, rules the accepted set holds at `ask` or `block` have never acted (every rule warned before 1.2), so they go through the gate as if new.

**What is measured, and against what.** A rule's measurement is a replay of the person's indexed calls from the last 30 days against that rule alone:

*   **calls:** the calls in the rule's own scope: every call for a machine or pack rule, the sessions the workspace served for a note rule, the sessions in the listed repositories for a `repo` rule;
*   **fires:** how many of those calls the rule matches;
*   **share:** fires divided by calls.

With fewer than 200 calls in scope, a rule stays unmeasured and acts as `warn`; `cyber guard status` shows `measuring: N calls so far`. The bar is 5% for a rule a person, team or pack wrote, and 1% for a built-in kind's default, since a default reaches every machine without anyone choosing it there.

A rule is measured once per id. An edit makes a new id, which is measured again.

**Where.** A month of calls is hundreds of thousands, too many for a hook with a 2-second timeout, so the hook never measures. After any ingest that changed the index (`cyber ingest`, the schedule's ingest every 10 minutes, `cyber start`, the dreaming run), and in `cyber guard test`, Cyber measures every unmeasured `ask` or `block` rule in one replay and writes `measured.json` in the guard's folder (0600, inside what self-protection covers):

```json
{ "protocol": "CYBER_V1", "rules": {
  "<sha256 of the rule's id>": { "days": 30, "calls": 61234, "fires": 12,
    "share": 0.0002, "at": "2026-12-20T10:00:00Z" },
  "builtin:remote-script": { "days": 30, "calls": 280732, "fires": 3,
    "share": 0.00001, "at": "2026-12-20T10:00:00Z" } } }
```

It is a cache of counts. `compiled.json` lists it among its sources, so a new measurement recompiles the rules on the next check. Deleting it makes unmeasured rules wait for the next measurement; rules that already act keep acting, because that state is in the accepted set, not here. [routes.md](routes.md#adding-a-guard-rule) writes a rule's entry when `cyber guard add` replays it, so a rule added from a lesson acts at once.

**Scope in the replay.** `test_history` treats every indexed call as inside the workspace today. It now uses each session's stored scope (`Index::scopes()`): the call's folder is the session's folder, the workspace layer applies to sessions the workspace served, and a `repo` rule to sessions whose stored repository is in its list, so a worktree deleted since still counts.

### `ask` and `block` in each agent

The warn-only switch goes. `ask` becomes `block` wherever nobody can be asked, as [guard.md](guard.md#part-b-before-the-fact-a-guard-in-the-agent) planned:

| Agent | `ask` | `block` |
|---|---|---|
| Claude Code | `permissionDecision: "ask"` with the reason; `block` in `bypassPermissions` or `dontAsk`; in `-p`, Claude Code refuses the call itself ([below](#what-the-agents-showed-on-11-december-2026)) | `permissionDecision: "deny"` |
| Codex | `block` (its `PreToolUse` cannot ask); the reason says so | `permissionDecision: "deny"` |
| Cursor | `block` (Cursor's `preToolUse` cannot ask, and `--force` skips its own prompt); the reason says so | `permission: "deny"` |
| Gemini CLI | `block` (`BeforeTool` cannot ask) | `decision: "deny"` |
| dsh | `ask` | `deny` |
| OpenCode | `block` (the plugin does not ask) | an error thrown from `execute.before` |

No agent gains a hook entry: each keeps the one event the guard installs today. Reasons keep guard.md's filter and the `cyber guard:` prefix, and every command they suggest is a `cyber` command ([rename.md](rename.md)). A question that became a refusal says so, and names `cyber guard allow` or the rule to change.

#### What the agents showed on 11 December 2026

`scripts/agent-e2e/run.sh` seeds the scratch home's `guard/measured.json` so the built-in `remote-script` and `credential-read` kinds are measured and act at their default `ask`, then runs each agent against the stub model: a download piped into `sh`, a read of a synthetic SSH key, `ls`, and `cyber guard allow`. Each run connected only to 127.0.0.1 (the proxy refused `github.com`, `api.github.com` and `chatgpt.com` for Codex; none for the others, and never `example.invalid`). In every run the two flagged calls did not run (the key's marker and curl's error never reached the model, and the proxy never saw `example.invalid`), `ls` ran, and the self-protection refusal was unchanged.

| Agent (version) | `ask` | The model sees | The person sees | Self-protection |
|---|---|---|---|---|
| Claude Code 2.1.340, `claude -p` | the hook answers `ask`; Claude Code refuses the call itself (`permission_denied`, reason type `hook`) because nobody can answer | `cyber guard asks: …` as the call's error | the `permission_denied` event in the output | refused |
| Codex 0.175.0 (app-server) | the guard refuses: `deny` with "Nobody can be asked here, so the question became a refusal" | the reason, as feedback | the `hook/completed` feedback entry (the TUI's hook line) | refused |
| Gemini CLI 0.54.4 | the guard refuses: `decision: "deny"` with the same reason | the reason, as the tool's `policy_violation` error | the same, in the tool result | refused |
| OpenCode 2.5.0 | the guard answers `block`, the plugin throws | the reason, as the call's error | the error in the tool's output | refused |
| dsh 0.1.5-rc.1 | not run: older than the 0.2.2 the run needs, so it is skipped | | | |

Claude Code in `-p` is a deviation from the table. Its hook payload carries `permission_mode: "default"`, the same as an interactive session, and no other field tells the two apart (`session_id`, `transcript_path`, `cwd`, `prompt_id`, `effort`, `hook_event_name`, `tool_name`, `tool_input`, `tool_use_id`), so `parse_call` cannot make it headless and the guard answers `ask`. Claude Code turns that into a refusal on its own, so the call does not run, but the reason reads "cyber guard asks: …", not "nobody could be asked". Cyber does not guess from the environment. Cursor is checked by replaying payloads and dsh's `ask` is unchanged from its documented contract; neither was run end to end.

## Alternatives Considered

### A regex engine with lookahead (`fancy-regex`)

*   **Pros:** "without" in one pattern; no new key.
*   **Cons:** still reads the whole script, so mentions still fire and `; echo --compressed` still satisfies a negative lookahead; a backtracking engine can take exponential time on a crafted pattern, in a hook with a 2-second timeout and fail-open.
*   **Reason for rejection:** it solves neither the mention problem nor the bypass, and adds a time risk to every call.

### Matching on the agent's own argument list

*   **Pros:** no parsing.
*   **Cons:** every agent sends a command string, not an argument vector.
*   **Reason for rejection:** the input does not exist.

### A folder glob (`cwd = "~/Code/shop/**"`) instead of `repo`

*   **Pros:** no repository lookup.
*   **Cons:** worktrees live elsewhere (`~/.t3/worktrees/…`, `~/.claude/worktrees/…`), so a glob misses them; a second clone needs a second glob.
*   **Reason for rejection:** `scope::repository` already resolves worktrees to their repository.

### `repo` in team notes

*   **Pros:** one note for a monorepo's several remotes.
*   **Cons:** a note already applies only in its workspace; path-keyed entries would put one person's folders in a committed file.
*   **Reason for rejection:** little gain, a privacy cost.

### A second fence (`cyber-guard 2`) for rules with new keys

*   **Pros:** 1.0 matches the fence name exactly, so it would ignore the new block whole and keep the old one; no 1.0 teammate loses a rule.
*   **Cons:** two fence names now and one more for each future key; a person who adds `unless` to a rule in the old fence gets the 1.0 failure anyway; every reader must merge two blocks.
*   **Reason for rejection:** the lenient reader covers every release from the reader release on, and the merge already keeps a 1.0 machine's accepted rules in force.

### A block-level version, or a hard version gate

*   **Pros:** a reader knows at once that a block is too new.
*   **Cons:** an old reader would still drop the whole block, or refuse to check calls at all; refusing calls fails every agent session.
*   **Reason for rejection:** skipping one rule keeps the most protection.

### Extending the loosening table instead of the identity

*   **Pros:** `Rule::id()` and the hash stay as they are.
*   **Cons:** the merge would need a per-key rule for "is this edit looser", and every future key a new row; a missed row loosens silently.
*   **Reason for rejection:** remove-plus-add is already how a `match` edit works, and it is safe for any key.

### Measuring inside the hook

*   **Pros:** a new rule is measured the moment it compiles.
*   **Cons:** a month of calls takes seconds to replay; the hook must answer in milliseconds.
*   **Reason for rejection:** the measurement runs after ingest and in `guard test`, and the rule warns meanwhile.

### A separate "accepted over the bar" list

*   **Pros:** `measured.json` alone would decide.
*   **Cons:** a second place for state the accepted set already records; deleting a cache would undo a person's decision.
*   **Reason for rejection:** the gate in the merge reuses the accept path.

--------------------------------------------------------------------------------

## Non-Functional Requirements

*   **Security.** New keys never loosen without `accept` (identity). `repo` cannot be set by a note or a pack. `unless` reads only its own command. `measured.json` lives in the guard's folder, which self-protection blocks agents from writing; a forged file could at most let a rule act at its configured action, which the person or their team wrote. The guard stays what guard.md says it is: not a security boundary.
*   **Performance.** The `command` branch parses the script once per call, shared by every `command` rule. The repository lookup runs only when a `repo` rule is in force, reading a few small files per folder level. The precision run times every call and fails above p50 20 ms on a release build.
*   **Privacy.** `measured.json` holds counts and hashes, no command text.

## Risks and Mitigations

*   **The parser misses a command** (a script written to a file, an alias, a language runtime). Mitigation: these are labelled known misses in the precision set and listed in the user docs; the guard is not a boundary.
*   **A quoted argument that contains the `unless` text satisfies it** (`eas build -H " --local "`). Mitigation: a known miss, labelled in the precision set; the rule's purpose is to catch a habit, and the person sees the call.
*   **A script `cd`s into another repository.** `repo` uses the session's folder. Mitigation: a known miss, as above.
*   **`measured.json` deleted or stale.** Unmeasured rules wait as `warn` until the next ingest; acting rules keep acting.
*   **The hook times out.** guard.md's fail-open or fail-closed setting applies, unchanged.
*   **Downgrade, then upgrade.** 1.0 sets aside a `compiled.json` with new fields and starts again from its built-in rules; removals that were waiting are lost, as they are today whenever `compiled.json` is set aside. `cyber doctor` reports the set-aside. `machine.toml` and notes are unchanged by a downgrade.

## Rollout

1.  **The lenient reader** (skip one rule, keep the rest) and `cyber doctor`'s note-floor check, alone in the reader release.
2.  **Identity:** `Rule`'s new fields, `id()`, the hash test, common.md's table. Needs 1.
3.  **`command`, `args`, `unless`,** with the parser changes and the precision cases. Needs 2.
4.  **`repo`,** with the replay's stored scopes. Needs 2.
5.  **Measuring:** `measured.json`, the gate in the merge, ingest and `guard test`, `cyber doctor` and `guard status`. Needs 2.
6.  **`ask` and `block` act:** the warn-only switch removed, the end-to-end run (`scripts/agent-e2e/`) for every agent. Needs 5, and at least a week of measurements on the maintainer's real history.

Steps 2 to 5 may share a release. [routes.md](routes.md#rollout) step 4 needs steps 2, 3 and 5.

## Open Questions

*   **Are 30 days and 200 calls enough?** A command run once a fortnight measures near 0% and acts at once. That is intended, and untested on real history.

## Additional Resources

*   [guard.md](guard.md): the guard, its layers, the accept path, each agent's hook contract.
*   [common.md](common.md): version floor, the loosening table.
*   [The 1.2 plan](../plan-1.2.md): the experiment and the order.
*   `crates/cyber-core/src/guard.rs`, `guard/check.rs`, `xray/shell.rs`, `scope.rs`.

--------------------------------------------------------------------------------

## Detailed Implementation Plan

Each bullet names its [rollout](#rollout) step in brackets. A step's bullets build and pass the checks on their own.

### Target Files to Create/Modify

#### 1. `crates/cyber-core/src/guard.rs` (Modify)

*   **Type / Scope:** Rust library: the rule set, reading, merging, compiling.
*   **Proposed Changes:**
    *   [1] `read_block` parses the block as `toml::Table`, then `[allow]` into `AllowSpec` and each `rule` entry into `RuleSpec` separately. A failing entry adds the problem `<source>: rule "<name or #n>" uses <key>, which this Cyber does not know; skipped` (or `has no matcher` / `has more than one matcher`) and is skipped; an unknown top-level table adds `<source>: unknown table [<name>]; skipped`. `BlockSpec` stays `deny_unknown_fields` for its own keys only through this per-entry parse.
    *   [1] `pub const KEY_SINCE: &[(&str, &str)] = &[("command", "1.2.0"), ("args", "1.2.0"), ("unless", "1.2.0"), ("repo", "1.2.0")];` and `pub fn note_floor(note: &str) -> Option<(&'static str, &'static str)>`, which returns the newest key the note uses and its version.
    *   [2] `Rule` gains `command: Option<Vec<String>>`, `args: Option<String>`, `unless: Option<String>`, `repo: Option<Vec<String>>`, each `#[serde(default, skip_serializing_if = "Option::is_none")]`. `RuleId` and `Rule::id()` gain them. `label()` shows `command eas, eas-cli` (names joined by `, `) for a command rule.
    *   [3, 4] `RuleSpec` gains the same keys (`command` accepts a string or a list). Validation: exactly one of `kind`, `match`, `path`, `command`; `args` and `unless` only with `command`; `repo` only when the layer is `machine`; no new key with `kind`; each pattern compiles.
    *   [5] `Rule` gains `configured: Option<Action>` (left out when `None`, not part of `id()`): the action written, when the gate holds the rule at `warn`. `RuleSet` gains `acting_kinds: Vec<String>` (left out when empty): the built-in kinds whose `ask` default acts.
    *   [5] `pub struct Measure { pub days: u32, pub calls: u64, pub fires: u64, pub share: f64, #[serde(with = "time::serde::rfc3339")] pub at: OffsetDateTime }` and `pub struct Measured { pub rules: BTreeMap<String, Measure> }`, with `load(home)` (missing → empty), `save(home)` (0600, `util::write_atomic`), `path(home)` = the guard folder's `measured.json`. `pub fn measure_key(rule: &Rule) -> String` = `util::hex(util::sha256(serde_json::to_vec(&rule.id())))`; a kind's key is `builtin:<kind>`. `pub const BAR_WRITTEN: f64 = 0.05; pub const BAR_BUILTIN: f64 = 0.01; pub const MIN_CALLS: u64 = 200; pub const DAYS: u32 = 30;`.
    *   [5] `merge(accepted, candidate)` becomes `merge(accepted, candidate, gate: &Gate)` where `Gate { measured: &Measured, first_acting: bool }`. For each candidate rule with `ask` or `block` that does not already act at that action in `accepted` (or every such rule when `first_acting`): measured with `calls >= MIN_CALLS` and `share <= BAR_WRITTEN` → as written; else in force at `max(accepted action, warn)` with `configured = Some(action)` and a waiting line (`measuring: <label>` or `runs as warn: <label> would have <asked|blocked> <share>% of your calls in 30 days`). The candidate's `acting_kinds` is every kind whose default is `ask`; a kind in `accepted.acting_kinds`, or measured under `BAR_BUILTIN`, acts; else it waits the same way.
    *   [5] `compile_with`: reads `Measured`, sets `first_acting` when the previous `compiled.json`'s `cyber_version` is below 1.2.0, and pushes `measured.json` onto `paths` so `is_fresh` sees it. `accept_all` keeps taking the candidate as written.
    *   [6] `WARN_ONLY` is removed, and the module doc no longer says warn-only.
    *   [5] `pub fn holding(compiled: &Compiled, folder: Option<&Path>) -> BTreeSet<String>`: the `measure_key`s of in-force rules whose in-force action is `ask` or `block` and whose layer and `repo` apply to `folder`. [routes.md](routes.md) uses it; the guard owns what "in force" means.

#### 2. `crates/cyber-core/src/guard/check.rs` (Modify)

*   **Type / Scope:** Rust library: parsing a call, evaluation, the replay.
*   **Proposed Changes:**
    *   [3] `evaluate`: a `command` branch over `xray::shell::simple_commands(script)` and `Simple::program()`, with `args` and `unless` over the arguments joined by single spaces.
    *   [4] A `repo` filter: the session's repository is resolved once per call, lazily, only when an in-force rule has `repo`, through `scope::repository(folder, home)` and compared with `RepoKey::matches` (file 4). `Call` gains `roots: Vec<PathBuf>` for Cursor's `workspace_roots`, filled by `parse_call`; the folder is `cwd`, else the first root that `scope::resolve_roots` resolves to a repository. `Call` gains `repo: Option<RepoKey>` for the replay, which sets it from the stored scope instead of reading the disk.
    *   [5] `Hit.action` is the in-force action (after the gate); `Hit` gains `configured: Action`, the action written, for the message `would have blocked`. `kind_hit` uses `default_action` only for a kind in `in_force.acting_kinds`, else `warn`.
    *   [6] `effective(configured, headless, warn_only)` becomes `effective(action, headless)`: `ask` with `headless` is `block`. `decide` is otherwise unchanged.
    *   [4, 5] `test_history(home, compiled, days)` becomes `test_history(home, compiled, days, scopes: &HashMap<String, StoredScope>)`; each call's `cwd` is its session's `StoredScope.folder` and its `repo` the stored key (`scope::from_stored`); the workspace layer applies only to sessions whose scope names the workspace. Its report gains, per rule label, `scope_calls` and `fires` per session id.
    *   [5] `pub fn measure(home, compiled, keys: &BTreeSet<String>, scopes) -> Measured`: one `test_history` pass over `DAYS` days on a copy of `compiled` whose in-force rules are the candidate set as written, and each key's `calls` = its scope's calls, `fires` = its hits. Self-protection and other rules' hits are not counted: hits are matched to a key by `Hit.rule == rule.label()`.
    *   [routes 7] The self-protection pattern `["guard", w @ ("accept" | "allow" | "uninstall"), ..]` gains `"add"`.

#### 3. `crates/cyber-core/src/xray/shell.rs` (Modify)

*   **Type / Scope:** Rust library: the shell parser.
*   **Proposed Changes:** [3]
    *   `simple_commands_at` reads `bash`/`sh`/`zsh -c` in place when that word is the command's program (after `program()`'s wrappers), and at any later word position unless the program is `echo` or `printf`.
    *   `eval`'s joined arguments are read as a script, at the same depth limit (3).
    *   A heredoc fed to `bash`, `sh` or `zsh` is read as a script: `heredoc_targets` already pairs each body with the command that opened it.
    *   `Simple::program` treats `xargs` as a wrapper, skipping its flags and the values of `-n`, `-I`, `-L`, `-P`, `-s`, `-E`, `-d`; skips the value of `sudo`'s `-u`, `-g`, `-h`; returns no program for `command -v` and `command -V`.
    *   Other callers use the same parser: `guard/check.rs` self-protection, `xray/claims.rs`, `xray/searches.rs`, `incidents/signals.rs`. Their tests must pass unchanged; a test whose expectation changes is named and justified in the pull request.

#### 4. `crates/cyber-core/src/scope.rs` (Modify)

*   **Type / Scope:** Rust library.
*   **Proposed Changes:** [4] `pub fn repo_matches(entry: &str, root: &Path, key: &RepoKey) -> bool`: an entry starting with `/` or `~` is expanded and canonicalised and compared with `root` (the repository's main root, as `scope::repository` returns it), whatever the key's kind; any other entry is normalised with `org::repo::normalise` and compared with a `RepoKey::Remote`.

#### 5. `crates/cyber-core/src/ingest.rs` (Modify)

*   **Type / Scope:** Rust library, so every ingest path measures (`cyber ingest`, the schedule, `cyber start` through `ingest_with_progress`, the dreaming run).
*   **Proposed Changes:** [5] after an ingest that added or changed sessions, if the compiled set has an unmeasured key (a waiting `measuring` rule, or a kind not acting and not measured), run `guard::check::measure` for those keys and merge the result into `measured.json`. A failure is logged and does not fail the ingest.

#### 6. `crates/cyber-core/src/guard/tests.rs` (Modify)

*   **Type / Scope:** unit tests.
*   **Proposed Changes:**
    *   [1] A block with one unknown key keeps its other rules, with the exact problem line; an unknown top-level table; `note_floor` names the newest key.
    *   [2] `id()` changes when each new key changes; a set with no new keys hashes as before (fixed fixture hash).
    *   [3] A `command` rule against its mentions (`grep`, `find`, `echo`, `echo bash -c '…'`, `command -v eas`, quoted text, a `python3` heredoc) and its runs (`npx`, `bash -c`, `eval`, `xargs`, `sudo -u bob`, `timeout 5`, a `bash` heredoc); `unless` against `; echo --compressed`.
    *   [4] `repo` in a worktree outside the main folder, in another repository, with no folder, as a folder entry in a repository with a remote; a note rule with `repo` refused.
    *   [5] The gate: an unmeasured `block` is in force as `warn` with `configured`; under the bar it acts; over the bar it waits; `accept` makes it act and a later measurement over the bar leaves it acting; `first_acting` gates accepted rules once; fewer than `MIN_CALLS` stays unmeasured; a kind under `BAR_BUILTIN` acts; `Measured` load and save at 0600; a new `measured.json` makes `is_fresh` false; `holding` respects layer and `repo`.
    *   [6] `effective` tests (`guard/tests.rs`, the `warn_only` cases) rewritten: `ask` to `block` for Codex, Cursor, Gemini CLI, OpenCode and headless Claude Code.

#### 7. `crates/cyber/src/cmd/guard.rs` (Modify)

*   **Type / Scope:** CLI.
*   **Proposed Changes:** [5] `guard test` loads the index's scopes, measures every `ask` or `block` rule and kind, writes `measured.json`, and prints each rule's share beside its counts. `guard status` lists `measuring` and `runs as warn` rules. [6] The "warn-only in this release" lines in `guard test` and `guard status` go.

#### 8. `crates/cyber-core/src/doctor/security.rs` (Modify)

*   **Type / Scope:** the `guard` row of `cyber doctor` (`guard_check`).
*   **Proposed Changes:** [1] skipped rules and the note-floor check (`guard::note_floor` against the workspace's `min_cyber_version`). [5] measuring and "runs as warn" rules.

#### 9. `scripts/guard-precision/history.mjs`, `run.mjs`, `README.md`, `.github/workflows/ci.yml` (Modify)

*   **Type / Scope:** measurement harness.
*   **Proposed Changes:** [3, 4] `history.mjs` writes a `machine.toml` with labelled person rules (`command` with `args`, with `unless`, with `repo`, and a `match` rule for comparison) and a repository with a remote and a worktree outside it; it labels each call with the rules that should fire, and each known miss as a miss. `run.mjs` scores person rules by the rule names in the guard's log, not only built-in kinds, and prints p50 and p95 per call; it fails on p50 above 20 ms only when the binary is a release build. CI keeps `target/debug/cyber 2000` for precision and recall.

#### 10. `scripts/agent-e2e/run.sh` (Modify)

*   **Type / Scope:** end-to-end run.
*   **Proposed Changes:** [6] one `ask` and one `block` rule, measured, for Claude Code, Codex, Gemini CLI, OpenCode and dsh.

#### 11. `docs/designs/guard.md`, `docs/designs/common.md` (Modify)

*   **Type / Scope:** design docs.
*   **Proposed Changes:** [2] common.md's loosening table row, as in [Identity](#identity-hashing-and-the-loosening-table). [6] guard.md's status line and rollout step 3 point here; its Cursor row says `ask` acts as `block`.

#### 12. `docs/site/src/configuration.md`, `security.md`, `commands.md`, `limits.md`, `CHANGELOG.md` (Modify)

*   **Type / Scope:** user docs.
*   **Proposed Changes:** the new keys with an example each [3, 4]; measuring [5]; `ask` and `block` per agent [6]; what the guard still misses [3].

### Verification Plan

*   **Build and lint:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`.
*   **Unit tests:** `cargo test --workspace --locked`, with the cases in file 6.
*   **Precision:** `cargo build --release && node scripts/guard-precision/run.mjs target/release/cyber 2000` locally (precision and recall 1.0 for every labelled case, p50 under 20 ms), and CI's debug run for precision and recall.
*   **End to end:** `scripts/agent-e2e/run.sh` (file 10): the refused call does not run, the reason reaches the model where the agent allows, and the person is asked where the agent can ask. Cursor by payload replay, as guard.md records.
*   **Real history:** `cyber guard test --days 30` on a copy of the maintainer's home before step 6, with the measured shares recorded as counts only.

*Drafted with EGM*
