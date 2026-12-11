# ban-import

Catches an import of a package or module the project no longer uses, before it is merged. Proposed when you corrected agents more than once for importing it.

**Parameter:** `module`, a package or module name (letters, digits, `.`, `_`, `-`, `/`, and a leading `@`).

## TypeScript and JavaScript

In `eslint.config.js`, under the `rules` of the config object that covers your sources:

```js
"no-restricted-imports": ["error", { paths: [{ name: "{module}", message: "Do not import {module}." }] }],
```

## Python

In `pyproject.toml`, with Ruff's `TID251` rule enabled:

```toml
[tool.ruff.lint.flake8-tidy-imports.banned-api]
"{module}".msg = "Do not import {module}."
```

## Rust

In `deny.toml`, read by `cargo deny check`:

```toml
[bans]
deny = [{ crate = "{module}" }]
```

## Example

You told agents twice to stop importing a chat SDK the product dropped. The lesson's check, for TypeScript, is:

```js
"no-restricted-imports": ["error", { paths: [{ name: "@acme/chat-sdk", message: "Do not import @acme/chat-sdk." }] }],
```
