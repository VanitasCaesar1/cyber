# Repository checks

When the lessons pass finds that a rule you keep correcting could be caught by your repository instead of by an agent remembering it, it gives the rule the route `check` and proposes one of the checks on these pages. `cyber lessons` shows the check Cyber built, the file it goes in, and a link here.

Cyber never writes a check into your repository. You read it, paste it where it belongs, and commit it, like any other change. The model only picks a kind and fills in its parameters; Cyber builds the text from the templates below, and refuses a parameter that holds a URL, a shell metacharacter or anything that looks like a secret. The rule stays in the start block either way: Cyber cannot see whether you applied the check.

| Kind | Catches | Parameters |
|---|---|---|
| [`ban-import`](ban-import.md) | importing a package or module the project no longer uses | `module` |
| [`ban-pattern`](ban-pattern.md) | text matching a pattern in files matching a glob | `pattern`, `glob` |
| [`banned-phrase`](banned-phrase.md) | a phrase in the project's prose | `phrase` |
| [`no-comments`](no-comments.md) | comment lines in code | none |
| [`pre-push`](pre-push.md) | pushing without running the project's own tests or lint | `run` |
| [`commit-message`](commit-message.md) | commit messages that don't follow the project's form | `pattern` |

A check that goes in `.github/workflows/ci.yml` is one step: add it under `steps:` in a job that has checked out the repository. A kind is added to this list only when the lessons pass shows a need for it ([routes.md](../designs/routes.md#the-catalogue)).
