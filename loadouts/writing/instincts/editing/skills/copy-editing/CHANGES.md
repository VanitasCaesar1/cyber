# Changes

This skill, copy-editing, is from coreyhaines31/marketingskills at commit 64d38bd2457a813a7c8db1f2f7d0a0cd87bdecb1, in skills/copy-editing.

Changes Cyber made to the upstream files:

- `SKILL.md`: the frontmatter is rewritten to `name`, a one-line `description` and `license`. Upstream had no `license` key. The `metadata` block is dropped. The body is unchanged.
- `references/content-refresh.md`: in "Find the Gap", the agent now uses the results page the person gives it for the post's main query, where upstream said to read it, and checks Search Console's query list only if the person shares it. The skill does not send the agent to the network or into the person's accounts on its own.
- Left out: `evals/`, the maintainers' test cases.
