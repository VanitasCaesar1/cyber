# The org brain's shared contracts

Status: proposed. Written 27 November 2026, against 0.8.6. A child of [org-brain.md](org-brain.md), whose rules it does not restate.

--------------------------------------------------------------------------------

## Overview

The org brain has two programs, in two languages, that must agree on every byte they exchange:
*   the hub, in TypeScript on Cloudflare;
*   cyber's Rust side: `cyber-sync`, which talks to the hub, and `cyber`, whose hooks read what `cyber-sync` writes.

This design defines what they exchange, once, as files in `contracts/org/`:
*   a JSON Schema for each record the hub stores and serves;
*   a JSON Schema for each request and response body `cyber-sync` needs to keep a mirror and write notes and files;
*   the layout of the mirror on disk, and of `cyber org export`'s output;
*   golden fixtures and test vectors, valid and invalid, that both sides must handle the same way.

It also adds the Rust types for these shapes to `cyber-core`, and the test that keeps network code out of cyber's engine. Both land before any network code exists.

**What belongs here:** a shape that both the Rust side and the TypeScript side read or write. A shape only one side touches is owned by the child design that builds that side. A later child design that needs a new shared shape adds it to `contracts/org/` in its own pull request ([Changing a contract](#changing-a-contract)).

## The problem

[org-brain.md](org-brain.md) chose a TypeScript hub over a Rust one, because Cloudflare ships the OAuth and MCP code in TypeScript. The cost is that cyber's record types can no longer be shared as a Rust crate. Without a contract in between:

1.  **The two sides drift.** A field renamed in the hub, or a state added to a Message, breaks `cyber-sync` only when it meets real data, possibly on a developer's machine weeks later.
2.  **The mirror is a file format nobody wrote down.** Hooks read the mirror as files, and CYBER_V1 says files are the contract. A layout that lives only in `cyber-sync`'s code can change without a design.
3.  **Several child designs need the same shapes.** `org-hub`, `org-sync`, `org-context`, `org-tools` and `org-rules` all read or write these records. If each defines the part it needs, they define it several times.
4.  **The network rule has no check yet.** The parent design promises that cyber's engine never gains an HTTP or WebSocket crate. Nothing enforces that today. It has to be enforced before `cyber-sync` brings the first such crate into the workspace.

## Goals

*   **One definition of each shared shape.** Every record, and every body `cyber-sync` exchanges with the hub, has exactly one JSON Schema in `contracts/org/schemas/`.
*   **Both sides prove they agree**, by running the same fixtures and vectors in their own tests ([Proving both sides agree](#proving-both-sides-agree)).
*   **The mirror and export layouts are written down**, so that hooks, `cyber-sync` and `cyber org export` agree, and a person can read an export without cyber.
*   **The network test runs in `cargo test`** from its own pull request on, and passes today.

## Non-goals

*   **Endpoints, sign-in and handshakes.** URL paths, HTTP methods, tokens and rate limits are `org-hub.md`'s. This design defines the bodies, not the endpoints.
*   **The D1 schema.** The hub serves records in the shapes here, whatever its tables look like.
*   **State only one side keeps.** The org hooks' session files (`org-context.md`), `cyber-sync`'s own cursor and log (`org-sync.md`), and the hub's audit rows (`org-hub.md`) are each read and written by one program.
*   **Shapes for later designs.** Activity lines (`org-activity.md`), rule proposals and import's bulk shapes (`org-rules.md`), Message answers (`org-tools.md`), and the provenance field and access marker (`org-access.md`) are added to `contracts/org/` by those designs.
*   **Who sees what.** Which fields the hub fills for which member, such as other teams' member lists in the directory, is `org-hub.md`'s. The schemas mark such fields optional.
*   **Generating code from the schemas.** Rust types are written by hand and tested against the fixtures. Whether the hub generates its TypeScript types is `org-hub.md`'s choice.

## Critical user journeys

### CUJ 1: A hub change that the client didn't follow

*   **Given**: `hub/` exists. A developer adds a `pinned` field to the note record in the hub, and nowhere else.
*   **When**: They open the pull request.
*   **Then**: The hub's contract test fails, because `record/note.json` refuses unknown fields. They add the field to the schema and to `valid/record/note/full.json`. Now the Rust contract test fails, because `cyber-core`'s note type doesn't know the field. The pull request merges only when both sides agree.

### CUJ 2: A hook reads the mirror

*   **Given**: Shu's mirror holds the platform team brain.
*   **When**: The org prompt hook needs the plans that changed since this session's last prompt.
*   **Then**: It reads one file, `manifest.json`, and compares each entry's `seq` with the session's. It reads a note's text from `objects/<sha256>` only when it needs it. A batch `cyber-sync` is applying is never half-visible, because the manifest is replaced in one rename after the objects it names are written.

### CUJ 3: A team goes back to git

*   **Given**: The billing team exports its brain with `cyber org export ./billing-brain`.
*   **When**: A leader opens the folder in an editor.
*   **Then**: `current/` holds every note and file at its path, each with a `.cyber.json` sidecar naming its author, version and time. `history/` holds every version of every note, file, proposal and rule. Nothing needs cyber to read.

## Technical plan

### What is in `contracts/org/`

```text
contracts/org/
  README.md                 what belongs here, the layout, how to change a contract
  api.json                  {"api": 1}
  schemas/
    common.json             shared definitions
    envelope.json           the envelope, referenced by every record
    record/                 what the hub stores and serves
      note.json  file.json  proposal.json  rule.json  inbox-message.json
    wire/                   what cyber-sync sends and receives
      hello.json  changes-request.json  changes.json  notice.json
      put.json  put-ticket.json  commit.json  delete.json
      link-request.json  link.json  result.json  error.json  pending.json
    local/                  files on the member's machine
      directory.json  manifest.json  export.json
  fixtures/
    valid/<schema path without .json>/minimal.json, full.json, more cases
    invalid/<schema path without .json>/<the rule it breaks>.json
    refused-by-code/<schema path without .json>/<the rule it breaks>.json
    vectors/repo-url.json  vectors/repo.json  vectors/path.json
```

*   Every schema is JSON Schema draft 2020-12. A `$id` is a relative name, such as `record/note.json`; no schema is ever fetched.
*   A record schema is `allOf` the envelope and its own fields, with `unevaluatedProperties: false`. Every other object has `additionalProperties: false`. So no object accepts a field its schema doesn't name.
*   Fixture folders follow schema paths: `record/inbox-message.json` has its fixtures in `valid/record/inbox-message/` and `invalid/record/inbox-message/`.

### Shared definitions (`common.json`)

| Name | Rule |
|---|---|
| `ulid` | 26 characters matching `^[0-7][0-9A-HJKMNP-TV-Z]{25}$`: Crockford base32, upper case, first character at most `7` |
| `member_id` | a `ulid` the hub mints, linked to a Lullaby `sub` |
| `slug` | 1 to 40 characters matching `^[a-z0-9]+(-[a-z0-9]+)*$` |
| `stream` | `team:<slug>`, `member:<member_id>` (a shared brain), or `inbox:<member_id>` (a Message inbox) |
| `path` | 1 to 512 characters. Segments are separated by `/`, and none is empty, `.` or `..`. No leading `/`, no backslash, no control character, and no path ends in `.cyber.json`. A **note path** ends in `.md`; a **file path** doesn't. |
| `sha256` | 64 lowercase hex characters |
| `time` | RFC 3339 in UTC with exactly three fractional digits and `Z`: `2026-11-27T13:04:00.000Z`, as JavaScript's `toISOString` writes it. No sign before the year. It must be a real time: the schema checks each field's range, and code checks that the day exists in its month. |
| `count` | an integer from 0 to 9,007,199,254,740,991 (2^53 − 1), so JavaScript reads it exactly, written as plain digits (never `1.0`, `1e3` or `-0`), as every number in a body is. `seq`, `version` and `size` are counts. |
| `repo` | a normalised repository address, below |
| `via` | `cli`, `app`, `hub-page`, `hub` (a version the hub made itself), or `mcp:` followed by 1 to 40 lowercase letters, digits and hyphens |
| `drafted_by` | `person` or `agent` |
| `content_type` | a media type such as `application/pdf`: `type/subtype`, at most 127 characters, no parameters |
| `https_url` | `https://` and at least one more character, at most 2,048 characters, with no whitespace |
| `version` | `major.minor.patch` with an optional `-` or `+` suffix, at most 60 characters; `cyber_version` is a `version` or `hub-` and a `version`, at most 64 characters |

*   **Lengths are in characters** (Unicode code points), because that is what JSON Schema's `maxLength` counts and both sides can check the same way. A body's size in bytes is the separate `size` count.
*   **Optional fields are left out, never `null`.** There are two exceptions: `base_version` is `null` for a new path (Rust writes the `null`, it doesn't leave the field out), and `put_ticket`'s `upload` is `null` when nothing needs uploading.
*   **Strings are well-formed.** The hub refuses a body with an unpaired surrogate before it validates anything, as Rust can't hold one; the schemas refuse them in every bounded string too.
*   **The text is plain JSON.** No key repeats within an object, every number is an integer written as plain digits, and an object is never written as an array. `JSON.parse` hides the first two, so the hub checks the raw text for them before it validates, as it does for unpaired surrogates. Rust refuses all three: it reads the text with repeated keys refused, and refuses anything its type would write back differently.
*   **Whitespace and upper case** mean the same on both sides: Unicode `White_Space` plus U+FEFF, and the Unicode `Uppercase` property.
*   **Paths are NFC.** The hub normalises every path it receives to Unicode NFC before any check, and serves only NFC paths. cyber compares paths only as the hub returned them.

**Normalising a repository address.** The org hooks (Rust) and the hub (TypeScript) both turn a git `origin` URL into a `repo`:
1. Drop surrounding whitespace (`git remote get-url` ends with a newline), then lower-case the whole address. The code hosts we use treat owner and repository names case-insensitively.
2. Accept `https://`, `http://`, `ssh://`, `git://` and scp-style `[user@]host:path` addresses. Refuse anything else, including `file://`, local paths, and addresses with a query string, a fragment, a backslash or inner whitespace.
3. Drop the scheme, any user name and password, and any port in a URL; a port must be digits. The user name ends at the last `@` before the host, as ssh reads it, in a URL and in an scp-style address alike. Only an IPv6 address may be in brackets, and it keeps them; a bracket anywhere else in a host is refused. In an scp-style address everything after the host's `:` is the path, without its leading `/` characters, so `git@example.com:/srv/git/api.git` gives `example.com/srv/git/api`. An address that starts with one ASCII letter and `:` is a Windows drive (`C:/Users/…`), as git on Windows reads it, so it is refused; after a user name (`git@c:acme/api`) the letter is a host, as ssh reads it.
4. Drop trailing `/` characters, then a trailing `.git`, then trailing `/` characters again.
5. The result is `host/path`, for example `github.com/acme/api`, and must be a valid `repo`: at most 300 characters, with no empty segment, no whitespace, no character that is still upper case after step 1 (some have no lower-case form), and not ending in `.git`. Anything else is refused.

cyber already reads origins in two places (`guard/check.rs` for allow entries and `rollup/work.rs`), with slightly different rules. They are left alone: changing them would change what existing guard allow entries match.

### The envelope

`envelope.json` is the table in [org-brain.md](org-brain.md#the-record-envelope), with these clarifications:

| Field | Type | Note |
|---|---|---|
| `protocol` | `"CYBER_V1"` | |
| `id` | `ulid` | Names the object: a note, a file, a proposal, a rule, or one recipient's copy of a Message. It stays the same across the object's versions. |
| `brain` | `stream` | Messages live in the recipient's `inbox:` stream, which has its own order. |
| `seq` | `count`, from 1 | Per stream |
| `version` | `count`, from 1 | Per object |
| `base_version` | `count` or `null` | |
| `written_at` | `time` | |
| `author` | `member_id` | For a version the hub makes itself (a Message copy, an expiry, a purge), the member whose action caused it |
| `via` | `via` | |
| `drafted_by` | `drafted_by` | `person` for versions the hub makes itself |
| `request_id` | `ulid`, optional | Absent on versions the hub makes itself |
| `cyber_version` | string | `0.9.0`, or `hub-` and the hub's version: `hub-` exactly when `via` is `hub`, `hub-page` or `mcp:` |

Every field but `request_id` is required on every record. The envelope schema and the Rust types both check the `cyber_version` rule and the two rules for versions the hub makes itself.

### Records

| Record | Streams | Fields beyond the envelope (required unless marked optional) |
|---|---|---|
| `note` | team, member | `path` (a note path); `deleted` (boolean); `sha256` and `size` of the text, both absent once purged; optional `plan`; optional `purged` |
| `file` | team, member | `path` (a file path); `deleted`; `sha256` and `size`, absent once purged; `content_type`; `scan` (`passed` or `unscanned`); optional `purged` |
| `proposal` | team | `plan_id` (`ulid`); `plan_base_version` (`count`); `sha256` and `size` of the proposed text; optional `reason` (1 to 1,000 characters); `state` (`open`, `accepted`, `declined` or `withdrawn`); optional `decided_by` (`member_id`) and `result_version` (`count`) |
| `rule` | team | `title` (1 to 120 characters); `rule` (1 to 2,000 characters); optional `target` (a note path); `terms` (1 to 20 strings of 1 to 40 characters); `scope` (`{"team": true}` or `{"repos": [repo, …]}` with 1 to 50); `state` (`pending`, `confirmed`, `declined` or `removed`); `source` (`lesson`, `direct` or `imported`); optional `verdict` (the lessons reviewer's verdict: `confirm` or `reject`); optional `decided_by` |
| `inbox_message` | inbox | `message_id` (`ulid`, the same for every recipient of one Message); `from` (`member_id`); `to` (`member:<member_id>`, `team:<slug>` or `org`); `kind` (`info` or `needs_answer`); `subject` (1 to 120 characters); `text` (1 to 8,000 characters); optional `refs` (up to 20 of `{kind, id, version?}`, where `kind` is `note`, `file`, `proposal` or `rule`); `sent_at` (`time`); `state` (`unread`, `read`, `accepted`, `declined`, `expired` or `undeliverable`); optional `read_at`, `answered_at` and `expires_at` (`time`) |

*   **`plan`** is `{owner, status, repos, members}`: `owner` a `member_id`; `status` `draft`, `active`, `done` or `dropped`; `repos` up to 50 `repo`; `members` up to 200 `member_id`. A plan is a note with this field, not a record of its own, because it has a path, text and versions like any note.
*   **`purged`** is `{at, by}`: a `time` and a `member_id`. A purge writes a new version of the record, with a new `seq`, that carries `purged` and no `sha256` or `size`. Mirrors drop the bytes when they see it.
*   **Not records here:** access requests and grants, the audit log, and activity as the hub serves it. No Rust code reads them; agents see them through hub tools, and people on hub pages.

### What `cyber-sync` exchanges with the hub

`org-hub.md` puts these bodies on endpoints. Each request names the replies it can get.

| Body | Direction | Fields |
|---|---|---|
| `hello` | hub → client | `api` (integer), `org_id` (`ulid`), `member_id`, `lullaby_issuer` (an `https` URL), `hub_version` (a version such as `0.1.0`, the same rule `cyber_version` uses after `hub-`) |
| `changes_request` | client → hub | `stream`; `after` (`count`: the last `seq` the client has); `snapshot` (boolean); optional `limit` (1 to 1,000, default 500) |
| `changes` | hub → client | `stream`; `head` (the stream's newest `seq`); `changes` (a list of `{kind, record}` in `seq` order, where `kind` is `note`, `file`, `proposal`, `rule` or `inbox_message`); `next_after` (`count`, present when there is more, to send as the next `after`) |
| `notice` | hub → client, on the socket | `{type: "seq", stream, seq}` or `{type: "directory", version}` |
| `put` | client → hub | `request_id`; `stream`; `path`; `base_version`; `sha256`; `size`; `content_type` (for a file; absent for a note); `drafted_by` |
| `put_ticket` | hub → client | `request_id`; `upload`: `null` when the bucket already holds this content in this brain, otherwise `{url, method, headers, expires_at}` where `method` is `PUT`, `url` an `https` URL, and `headers` a map of header names to strings |
| `commit` | client → hub | `request_id`, after any upload |
| `delete` | client → hub | `request_id`, `stream`, `path`, `base_version`, `drafted_by` |
| `link_request` | client → hub | `stream`, `path`, optional `version` |
| `link` | hub → client | `url` (`https`), `expires_at` |
| `result` | hub → client | `{kind, record}`: the version the write made |
| `error` | hub → client | `code`; `message` (1 to 500 characters); with `conflict`, the `current` note or file; with `api_mismatch`, the `api` the hub serves; with `refused_secret`, the redaction `kinds` found (each 1 to 20 characters) |
| `pending` | hub → client | `{pending_confirmation: {id, page, expires_at}}`: `id` a `ulid`, `page` the hub page's name (1 to 40 characters), `expires_at` a `time` |

| Request | Replies |
|---|---|
| `changes_request` | `changes`, `error` |
| `put` | `put_ticket`, `pending` (past an hourly limit), `error` |
| `commit` | `result`, `error` |
| `delete` | `result` (the record with `deleted: true`), `pending`, `error` |
| `link_request` | `link`, `error` |

*   **Paging.** With `snapshot: false`, `changes` lists every version with a `seq` above `after`. With `snapshot: true`, it lists only each object's newest version, ordered by that version's `seq`. A new mirror pages through a snapshot, then follows changes from its `head`.
*   **Error codes:** `unauthorized`, `forbidden`, `not_found`, `conflict`, `exists`, `too_large`, `refused_secret`, `api_mismatch`, `read_only`, `invalid`.

### Files on the member's machine

**The directory**, `$CYBER_HOME/mirror/<org_id>/directory.json`: `protocol`, `api`, `version` (`count`), and:
*   `members`: `{member_id, display_name, email, role}`, where `display_name` is 1 to 64 characters, `email` 3 to 254 characters with an `@`, and `role` is `owner`, `admin` or `member`;
*   `teams`: `{slug, description, members?, leaders?}`, where `description` is up to 500 characters and the two lists hold `member_id`s;
*   `repos`: `{repo, team}`, where `team` is a `slug`.

**The mirror of one stream**, `$CYBER_HOME/mirror/<org_id>/<folder>/`, where the folder is `team-<slug>` or `member-<member_id>`:
*   `manifest.json`: `protocol`, `api`, `stream`, `seq` (the last one applied), `synced_at` (`time`), and `entries`: a list ordered by `id`, one entry per object, holding its newest version as `{kind, record, remote}`. `remote` is true only for a file whose bytes are not in `objects/`, because it is over the size limit or the mirror is at its cap. Deleted and purged objects keep their entry.
*   `objects/<sha256>`: note texts and mirrored file bytes, named by content, written read-only (0400).

Notes and files are not kept at their paths in the mirror. Content-named objects let `cyber-sync` write a whole batch, then replace the manifest in one rename, so no reader sees a note from one batch beside a record from another. Objects no manifest names are deleted after the rename. The Message inbox (`$CYBER_HOME/org/inbox/`) holds one `inbox_message` record per file, each replaced in one rename.

**Export**, written by `cyber org export <dir>` for one stream:
*   `export.json`: `protocol`, `api`, `org_id`, `stream`, `head`, `exported_at`.
*   `current/<path>`, with its record beside it in `current/<path>.cyber.json`, for every note and file that isn't deleted. No path can end in `.cyber.json`, so the two never collide.
*   `history/<id>/<version>.cyber.json`: the record of every version of every object. When a version has content, it sits beside the record as `history/<id>/<version>` followed by the path's extension, so `3.md` for a note and `3.pdf` for `specs/launch.pdf`.

The export is for people and git, so it keeps paths and sidecars. The mirror is for hooks, so it keeps one manifest.

### The Rust side

A new module, `crates/cyber-core/src/org/`, holds one type per schema, plus:
*   newtypes that check `ulid`, `slug`, `path`, `sha256`, `count`, `time` and `repo` while parsing, so an invalid value never becomes a typed one;
*   `repo::normalise`, which the org hooks will use.

How it fits the existing code:
*   **No flattening.** serde ignores `deny_unknown_fields` on a struct with a `#[serde(flatten)]` field, so each record type repeats the envelope's fields, written once in a macro. Every type uses `deny_unknown_fields`.
*   **`protocol`** is a field of every top-level type here, because the envelope has it, so the org types don't go through `records.rs`'s `save` and `load`, which add `protocol` and `cyber_version` themselves. They reuse its `check_protocol`.
*   **`time`** uses a custom `time::serde` format with three fractional digits that refuses any offset but `Z`. The existing `rfc3339` format writes no fraction.
*   **`ulid`**: the newtype checks the string against the pattern above and keeps it as written. It doesn't go through the `ulid` crate's `Ulid::from_string`, which accepts lower case and silently drops bits when the first character is above `7`.
*   **`slug`** reuses `packs::files::is_slug`, with the 40-character limit added. It and `check_protocol` are `pub(crate)`, which a module in the same crate can call, so neither changes.
*   **No I/O.** The module parses and writes values; reading and writing the files is `org-sync.md`'s and `org-context.md`'s. Whether `util::write_atomic` becomes public for `cyber-sync` is `org-sync.md`'s decision.

### Proving both sides agree

```text
contracts/org/schemas ──► hub test (org-hub.md): every valid fixture validates,
        │                  every invalid one fails, the vectors match
contracts/org/fixtures ─┤
        │
cyber-core org types ───► Rust test: every valid fixture parses and writes back
                           equal as JSON, every invalid one fails, the vectors match
```

*   **Rust: `crates/cyber-core/tests/org_contracts.rs`.**
    *   A table in the test maps each schema path to a parse-and-write function for its type.
    *   The test fails if a schema under `record/`, `wire/` or `local/` has no table entry, if a table entry has no schema, or if a schema lacks `minimal.json`, `full.json` or at least one invalid fixture. `common.json` and `envelope.json` have no fixtures of their own; the records exercise them.
    *   Each valid fixture must parse and write back equal as JSON, key order and spacing aside. `full.json` sets every optional field, so a field the Rust type lacks fails here, and a field the schema lacks fails the hub's validation.
    *   Each invalid fixture must fail to parse.
    *   Each object in each valid fixture, given a field its schema doesn't name, must fail to parse (a `headers` map's keys are free).
    *   Every `enum` and `const` value in the schemas, and every form of `via`, must appear in some valid fixture, so a value one side drops or renames fails the other side's test.
    *   Each fixture under `refused-by-code/` must fail to parse too. These are valid to the schemas and break a rule no schema can express: a day that doesn't exist in its month, a number not written as plain digits, a repeated key, `changes` out of `seq` order or past the head, a record from another stream, manifest entries out of `id` order or past its `seq`. The hub's test requires its schema to accept each one and its own checks to refuse it.
    *   `vectors/repo-url.json` is `{"cases": [{"input", "output"}], "refused": [input, …]}` and runs through `repo::normalise`. `vectors/repo.json` and `vectors/path.json` are `{"valid": [...], "refused": [...]}` and run through the `repo` and `path` newtypes.
*   **Hub: `hub/test/contracts.test.ts`**, written in `org-hub.md`, validates the same fixtures with a JSON Schema validator, makes the same unknown-field check, and runs the vectors through the hub's own code.

### Changing a contract

*   A pull request that changes `contracts/org/` changes the schema, its fixtures, the Rust type and, once `hub/` exists, the hub, together. `AGENTS.md` gains that rule with `hub/`, in `org-hub.md`'s first pull request.
*   Until the hub is first deployed, `api` stays 1 and shapes may change freely. After that, any change raises `api`, as the parent design requires.
*   A later child design that needs a new shared shape adds its schema, fixtures and Rust type here, and names them in its own document.

### The network test

`crates/cyber/tests/network_crates.rs` reads `Cargo.lock` and `app/Cargo.lock`, found from `CARGO_MANIFEST_DIR`. It needs no network and runs no `cargo` subcommand.
*   **Where it starts.** Every member listed in the `members` of `Cargo.toml` and `app/Cargo.toml` (both list members by name), except `cyber-feed`, the community feed server, and `cyber-sync`, once it exists. That covers `cyber-registry` and `cyber-theme` too, beyond the four crates the parent design names; new crates are covered unless someone exempts them.
*   **What it walks.** Each package's `dependencies` in the lockfile, which are written `name`, `name version` or `name version (source)`. Cargo writes the source only when two packages share a name and a version, and the walk matches it, so a clean copy can't hide a networked one.
*   **What fails it.** Reaching any of `reqwest`, `hyper`, `h2`, `ureq`, `isahc`, `curl`, `attohttpc`, `surf`, `tungstenite`, `tokio-tungstenite` or `async-tungstenite`, which most HTTP and WebSocket crates depend on, or one that speaks the protocols on its own sockets: `minreq`, `http_req`, `tiny_http`, `async-h1`, `awc`, `actix-http`, `h3`, `ntex`, `ntex-http`, `ntex-h2`, `xitca-http`, `trillium-http`, `wtx`, `hreq`, `hreq-h1`, `hreq-h2`, `ratchet_rs`, `reqwless`, `oxhttp`, `quiche`, `tokio-websockets`, `fastwebsockets`, `ws`, `soketto`, `websocket-lite`, `websocket-codec`, `websocket-base` or `may_minihttp`. `httparse` is banned too, as a backstop: almost every hand-written HTTP/1 or WebSocket handshake uses it. Names match with `-` and `_` taken as the same, as Cargo does. A member missing from its lockfile, or a dependency entry that matches no package, fails it too. The failure prints the path from the member to that crate.
*   **What it allows.** Crates that describe HTTP without moving bytes, such as `http`, `http-body` and Zed's `http_client` interface, which `app/Cargo.lock` reaches through `gpui`.
*   **Stricter than asked.** A lockfile lists a member's normal, build and dev dependencies together, so a networked test-only crate also fails the test. That is intended.

It passes today: in `Cargo.lock`, only `cyber-feed` reaches `ureq` and, through `axum`, `hyper`; `app/Cargo.lock` reaches none of the listed crates.

## Non-functional requirements

*   **No cost on the prompt path.** The org prompt hook parses one `manifest.json` per stream. At the parent design's scale (3,000 notes in a team brain), that file is under 2 MB and parses in under 10 ms, inside the hook's 20 ms limit. `org-context.md` measures it.
*   **No new dependencies.** The Rust side uses `serde`, `serde_json`, `time`, `ulid` and `toml`, which the workspace already has, with the features it already enables.
*   **Synthetic fixtures only**, as [AGENTS.md](../../AGENTS.md) requires for the whole repository: example addresses use `example.com` and `example.invalid`. Fixture ULIDs and hashes are low-entropy, such as `01J0000000000000000000000A`, so `gitleaks` doesn't mistake an `access_id` or a token-like field for a secret.

## Alternatives considered

#### Rust types as the source, with schemas generated from them
*   **Pros**: One definition, in the language most of cyber is written in.
*   **Cons**: The hub would need a Rust build step to get its types, and the schema could say only what the derive macro expresses, not rules such as `path`'s.
*   **Reason for rejection**: Schemas written by hand are readable by both sides and by people, and the fixtures keep the Rust types honest.

#### Schemas only, validated at run time in Rust too
`cyber-core` would load the schemas and validate every record with a JSON Schema crate.
*   **Pros**: No hand-written Rust types to keep in step.
*   **Cons**: A new dependency (the common crate fetches remote references unless its default features are off), slower parsing on the hook path, and untyped records in the code that reads them.
*   **Reason for rejection**: Typed records with strict parsing, tested against the same fixtures, give the same guarantee.

#### Protocol Buffers or another schema language
*   **Pros**: Code generation on both sides, and a binary format.
*   **Cons**: Files are the contract in cyber, and they are JSON. A second format means two contracts.
*   **Reason for rejection**: JSON Schema describes the files cyber already writes.

#### Sidecars beside each note in the mirror, as in the export
*   **Pros**: The mirror would read like the export, and a person could browse it.
*   **Cons**: A batch replaces many files, and a hook reading during the batch could see a new note beside an old sidecar. Fixing that needs a lock or a second copy.
*   **Reason for rejection**: One manifest replaced in one rename, with content-named objects, can't be half-applied.

#### The network test with `cargo tree`, as the parent design first said
*   **Pros**: It tells normal dependencies from dev and build ones.
*   **Cons**: `cargo tree` downloads any crate it hasn't seen, so it fails on a fresh offline checkout, and running cargo inside `cargo test` is slow. `--offline` only works after a build has fetched everything.
*   **Reason for rejection**: The lockfiles hold the whole graph, and being stricter about dev dependencies costs nothing today.

#### `cargo deny`'s ban list
*   **Pros**: Already runs in CI.
*   **Cons**: A ban applies to the whole workspace, and its exceptions name a banned crate's direct parents, not the member it came from. `cyber-feed` reaches `hyper` through `axum`, so allowing that would allow any member that used `axum`.
*   **Reason for rejection**: It can't say "every member except these two".

#### Defining every shared shape now, including activity, rules, answers and the access marker
*   **Pros**: All shapes in one review.
*   **Cons**: Each of those encodes decisions their own designs haven't made: activity's rounding and limits, how ingest finds text read under access, which hub pages exist.
*   **Reason for rejection**: Each design adds its shapes here when it is written, under one rule.

## Detailed implementation plan

Three pull requests, in this order. None changes what a person sees.

### Pull request 1: this design, and the parent's edits

Documents only. It lands first, so the code pull requests can link to it.

#### `docs/designs/org-contracts.md` (Create)
*   **Type / Scope**: Design document.
*   **Proposed Changes**: This document.

#### `docs/designs/org-brain.md` (Modify)
*   **Type / Scope**: Design document.
*   **Proposed Changes**:
    *   CUJ 11: "The PDF's sidecar is marked `remote`" becomes "The PDF's manifest entry is marked `remote`".
    *   [The record envelope](org-brain.md#the-record-envelope), the `brain` row: "`team:<slug>`, `member:<member id>` for a shared brain, or `inbox:<member id>` for a Message inbox".
    *   The sentence after that table: "The envelope is never written into a note's Markdown. It lives in the mirror's `manifest.json`, in the export's `.cyber.json` sidecars, and in D1 on the hub."
    *   [The mirror and cyber-sync](org-brain.md#the-mirror-and-cyber-sync):
        *   "each under `$CYBER_HOME/mirror/<org>/<brain>/` with their sidecars" becomes "each under `$CYBER_HOME/mirror/<org>/<brain>/`, as a `manifest.json` and content-named objects ([org-contracts.md](org-contracts.md#files-on-the-members-machine))";
        *   "the sidecar is marked `remote`" becomes "the manifest entry is marked `remote`";
        *   "so they never see a note from one version beside a sidecar from another" becomes "so they never see a note from one batch beside a record from another".
    *   [Teams and membership](org-brain.md#teams-and-membership): "`org-hub.md` sets the normalising rule" becomes "[org-contracts.md](org-contracts.md#shared-definitions-commonjson) sets the normalising rule".
    *   [Limits](org-brain.md#limits), the mirrored-file row: "Sidecar marked `remote`" becomes "Manifest entry marked `remote`".
    *   [Child designs](org-brain.md#child-designs), row 1: "The mirror layout, with manifest and sidecars" becomes "The mirror layout and its manifest"; "The envelope and records defined here, as schemas" becomes "The envelope, the records and the bodies `cyber-sync` exchanges, as schemas".
    *   [The bar every later pull request meets](org-brain.md#the-bar-every-later-pull-request-meets), the network test: the `cargo tree` sub-bullets become "It reads `Cargo.lock` and `app/Cargo.lock` and walks from every workspace member except `cyber-feed` and `cyber-sync`, failing on the crates [org-contracts.md](org-contracts.md#the-network-test) lists."

### Pull request 2: the network test

#### `crates/cyber/tests/network_crates.rs` (Create)
*   **Type / Scope**: Integration test.
*   **Proposed Changes**:
    *   Read both workspaces' `members` and both lockfiles with `toml`, as [The network test](#the-network-test) describes, and walk the graph.
    *   A second test runs the same walk on a small lockfile written in the test, in which a member reaches `ureq` through another crate, and checks that it fails and names the path.

### Pull request 3: the contracts

#### `contracts/org/README.md` (Create)
*   **Type / Scope**: Documentation.
*   **Proposed Changes**: What belongs here, the layout, [Changing a contract](#changing-a-contract), and that every fixture is synthetic.

#### `contracts/org/api.json` (Create)
*   **Type / Scope**: Contract.
*   **Proposed Changes**: `{"api": 1}`.

#### `contracts/org/schemas/**` (Create)
*   **Type / Scope**: Contract.
*   **Proposed Changes**: `common.json`, `envelope.json`, the five records, the thirteen bodies and the three local files, as the [Technical plan](#technical-plan) defines them.

#### `contracts/org/fixtures/**` (Create)
*   **Type / Scope**: Test data.
*   **Proposed Changes**:
    *   For each schema under `record/`, `wire/` and `local/`, `minimal.json` and `full.json`. Also: a plan, a deleted file, a purged note, a snapshot page with `next_after`, and each `notice` type.
    *   Invalid fixtures, at least one per schema, covering: an unknown field; a `null` optional field; a missing `base_version`; a `slug` with a capital or of 41 characters; a `ulid` starting with `8` or in lower case; a path with `..`, an empty segment, a leading `/`, or ending `.cyber.json`; a note path not ending `.md`; an upper-case `sha256`; a `time` without milliseconds or with `+00:00`; a `count` above 2^53 − 1; a purged note with a `sha256`; an unknown error code; a `put` whose `content_type` is set for a note.
    *   `vectors/repo-url.json`: https, http, ssh with a user and a port, `git://`, scp-style with and without a user, upper case, `.git`, `.git/` and a trailing `/`, each with its output; refused `file://`, a local path, a query string and an empty string.
    *   `vectors/path.json`: valid note and file paths, including non-ASCII ones in NFC; and the refused cases above.

#### `crates/cyber-core/src/org/` (Create)
*   **Type / Scope**: Library code.
*   **Proposed Changes**: The module of [The Rust side](#the-rust-side): the newtypes, the envelope macro, a type per schema, `repo::normalise`, and `API: u32 = 1`.

#### `crates/cyber-core/src/lib.rs` (Modify)
*   **Type / Scope**: Library code.
*   **Proposed Changes**: Add `pub mod org;`, and a line for it in the crate documentation's module list.

#### `crates/cyber-core/tests/org_contracts.rs` (Create)
*   **Type / Scope**: Integration test.
*   **Proposed Changes**: The checks in [Proving both sides agree](#proving-both-sides-agree). The table of schemas and types lives in this file. Because the test is in `tests/`, it reaches the types through `cyber_core::org`.

#### `CHANGELOG.md` (Modify)
*   **Type / Scope**: Changelog.
*   **Proposed Changes**: Under Unreleased: "The org brain's shared contracts (`contracts/org/`) and their Rust types, and a test that keeps network crates out of cyber's engine. Nothing uses the contracts yet."

### Verification plan

*   **Compilation/Build**: `cargo build --workspace --locked`.
*   **Unit Tests**: `cargo test --workspace --locked`, which runs `network_crates` and `org_contracts`.
*   **Static Analysis & Linting**: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check`, and `gitleaks` over the new fixtures.
*   **Test Coverage Requirement**: the contract test itself enforces that every schema has a Rust type, `minimal.json`, `full.json` and an invalid fixture.
*   **E2E/Integration**: none yet. The hub's half of the contract test lands with `hub/`, in `org-hub.md`.
*   **Showing the network test works**: its second test fails a lockfile with a banned crate.
