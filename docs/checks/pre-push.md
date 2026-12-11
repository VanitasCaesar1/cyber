# pre-push

Runs one of the project's own test or lint commands before every push, with [pre-commit](https://pre-commit.com/). Proposed when you corrected agents more than once for pushing without running it.

**Parameter:** `run`, one of `cargo test`, `cargo clippy`, `npm test`, `npm run lint`, `pnpm test`, `go test ./...`, `go vet ./...`, `pytest` or `ruff check`. Nothing else is accepted, so a model cannot write a command into your hooks.

## Any language

In `.pre-commit-config.yaml`, under `repos:`:

```yaml
- repo: local
  hooks:
    - id: pre-push-check
      name: {run}
      entry: {run}
      language: system
      pass_filenames: false
      stages: [pre-push]
```

Then install the hook once per clone: `pre-commit install --hook-type pre-push`.

## Example

You corrected agents twice for pushing Rust changes without running the tests:

```yaml
- repo: local
  hooks:
    - id: pre-push-check
      name: cargo test
      entry: cargo test
      language: system
      pass_filenames: false
      stages: [pre-push]
```
