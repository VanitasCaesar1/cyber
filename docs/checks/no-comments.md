# no-comments

Catches comment lines in code, in CI. Proposed when you corrected agents more than once for adding comments to a project that keeps its code free of them.

**Parameters:** none.

The check looks only at lines that start with a comment, so a comment after code on the same line, or a block comment, is not caught. It matches doc comments too (`///` in Rust). A project that keeps some comments, such as Rust's `// SAFETY:` notes, needs to exclude them by hand.

## TypeScript and JavaScript

One step in `.github/workflows/ci.yml`:

```yaml
- name: No comments
  run: |
    ! git grep -nE '^\s*//' -- '*.ts' '*.tsx' '*.js'
```

## Rust

```yaml
- name: No comments
  run: |
    ! git grep -nE '^\s*//' -- '*.rs'
```

## Go

```yaml
- name: No comments
  run: |
    ! git grep -nE '^\s*// ' -- '*.go'
```

This leaves directives such as `//go:build`, which have no space after `//`.

## Python

```yaml
- name: No comments
  run: |
    ! git grep -nE '^\s*#[^!]' -- '*.py'
```

This leaves a `#!` line at the top of a script.

## Example

For a Rust project, the lesson's check is the Rust step above as it stands: the kind has no parameters.
