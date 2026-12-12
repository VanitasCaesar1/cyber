# The org brain's contracts

The shapes that both the org hub (TypeScript) and cyber's Rust side read or write, defined once, for the org brain and the fleet. The design is [docs/designs/org-contracts.md](../../docs/designs/org-contracts.md); the rules it serves are in [docs/designs/org-brain.md](../../docs/designs/org-brain.md).

**What belongs here:** a shape that both sides read or write. A shape only one side touches belongs to the design that builds that side.

## Layout

| Path | What it is |
|---|---|
| `api.json` | The hub API version these shapes describe |
| `schemas/common.json` | Shared definitions: ids, slugs, streams, paths, times, counts, repository addresses |
| `schemas/envelope.json` | The envelope every org brain record carries |
| `schemas/fleet-envelope.json` | The envelope every fleet record carries, with its body under `body` ([docs/designs/fleet.md](../../docs/designs/fleet.md#records)) |
| `schemas/record/` | What the hub stores and serves: note, file, proposal, rule, a Message inbox entry, and the fleet's rule, lesson, stop, settings and key set |
| `schemas/wire/` | The bodies `cyber-sync` exchanges with the hub |
| `schemas/local/` | Files on a member's machine: the directory, a stream's mirror manifest, an export's `export.json` |
| `fixtures/valid/<schema>/` | `minimal.json`, `full.json` (every optional field set), and more cases |
| `fixtures/invalid/<schema>/` | One file per rule it breaks |
| `fixtures/refused-by-code/<schema>/` | Valid to the schema, but breaking a rule only code can check: a day that doesn't exist, a number written as `1.0`, `1e3` or `-0`, a repeated key, `seq` order, a record from another stream |
| `fixtures/vectors/` | Inputs and expected outputs for the repository-address rule, and valid and refused repository values and paths |

Every schema is JSON Schema draft 2020-12, and no object accepts a field its schema doesn't name. A `$id` is a relative name; nothing is fetched.

## Who checks what

- **Rust:** `crates/cyber-core/tests/org_contracts.rs` parses every valid fixture into its `cyber_core::org` type and writes it back equal as JSON, refuses every invalid and every refused-by-code one, refuses each valid fixture with an unknown field added to any of its objects, checks that every `enum` and `const` value and every form of `via` appears in a valid fixture, and runs the vectors. It fails if a schema has no type or lacks `minimal.json`, `full.json` or an invalid fixture.
- **The hub:** its contract test (added with `hub/`) validates the same fixtures against the schemas, refuses the refused-by-code ones with its own checks, makes the same unknown-field check, and runs the vectors through its own code. Before validating, it refuses a body with an unpaired surrogate, a number not written as plain digits or a repeated key; none of them shows after `JSON.parse`.

## Changing a contract

1. Change the schema, its fixtures and the Rust type in one pull request, and, once `hub/` exists, the hub too.
2. Until the hub is first deployed, `api` stays 1. After that, any change raises it.
3. A design that needs a new shared shape adds its schema, fixtures and Rust type here.

Every fixture is invented, as [AGENTS.md](../../AGENTS.md) requires. Ids and hashes are low-entropy (`01J00000000000000000000N01`, `aaaa…`) so secret scanners don't mistake them for keys.
