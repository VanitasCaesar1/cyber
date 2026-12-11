# banned-phrase

Catches a phrase in the project's Markdown and text files, in CI, ignoring case. Proposed when you corrected agents more than once for writing words the project doesn't use, such as an old product name.

**Parameter:** `phrase`, plain words (letters, digits, spaces, `_` and `-`).

## Any language

One step in `.github/workflows/ci.yml`:

```yaml
- name: Ban a phrase
  run: |
    ! git grep -niF -e '{phrase}' -- '*.md' '*.txt'
```

## Example

You corrected agents twice for calling the product by its old name:

```yaml
- name: Ban a phrase
  run: |
    ! git grep -niF -e 'old name' -- '*.md' '*.txt'
```
