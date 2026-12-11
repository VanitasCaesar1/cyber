# ban-pattern

Catches text that matches a pattern in the files that match a glob, in CI. Proposed for a mistake no linter rule names, such as a call to a helper the project replaced.

**Parameters:** `pattern`, an extended regular expression that `git grep -E` reads; `glob`, the files to search. Neither may hold a quote, `|` or `$`.

## Any language

One step in `.github/workflows/ci.yml`:

```yaml
- name: Ban a pattern
  run: |
    ! git grep -nE -e '{pattern}' -- '{glob}'
```

The step fails, and lists each line, when any tracked file matching the glob has a line matching the pattern.

## Example

You corrected agents twice for calling `legacyFetch(` instead of the project's client:

```yaml
- name: Ban a pattern
  run: |
    ! git grep -nE -e 'legacyFetch\(' -- 'src/*.ts'
```
