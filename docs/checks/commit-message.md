# commit-message

Refuses a commit whose message doesn't match the project's form, with a `commit-msg` hook. Proposed when you corrected agents more than once for the way they write commit subjects.

**Parameter:** `pattern`, an extended regular expression that `grep -E` reads; the message passes when any of its lines matches, so anchor it with `^` to test the subject. It may not hold a quote, `|` or `$`.

## Any language

The file `.githooks/commit-msg`, made executable:

```sh
#!/bin/sh
grep -qE '{pattern}' "$1" || { echo "the commit message does not match the required pattern" >&2; exit 1; }
```

Then point Git at the folder once per clone: `git config core.hooksPath .githooks`.

## Example

You corrected agents twice for commit subjects without an area in front, such as `lessons: what changed`:

```sh
#!/bin/sh
grep -qE '^[a-z0-9-]+: [a-z]' "$1" || { echo "the commit message does not match the required pattern" >&2; exit 1; }
```
