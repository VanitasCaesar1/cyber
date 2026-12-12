# Changes

This skill, systematic-debugging, is from obra/superpowers at commit 522986dabe61efd8bee711a6ffe30df679cf6195, in skills/systematic-debugging.

Changes Cyber made to the upstream files:

- `SKILL.md`: the frontmatter is rewritten to `name`, a one-line `description` and `license`. Upstream had no `license` key. The body is unchanged.
- `root-cause-tracing.md`: the pointer to the bisection script `find-polluter.sh` and its `bash` command are replaced by one sentence that says to run the test files one by one with the project's own test command and stop at the first polluter.
- `condition-based-waiting.md`: the line that pointed at `condition-based-waiting-example.ts` is removed.
- Left out: `find-polluter.sh` and `condition-based-waiting-example.ts`. A first-party loadout carries instructions, not scripts.
