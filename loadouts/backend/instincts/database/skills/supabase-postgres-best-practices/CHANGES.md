# Changes

This skill, supabase-postgres-best-practices, is from supabase/agent-skills at commit c9be0e931b7930f7d02126d04774d904c381e7d7, in skills/supabase-postgres-best-practices.

Changes Cyber made to the upstream files:

- `SKILL.md`: the frontmatter is rewritten to `name`, a one-line `description` and `license`. Upstream had no `license` key. The `metadata` block is dropped.
- `SKILL.md`: the description is shortened. Upstream's told the agent to load the skill before any work on a Postgres database, and named topics the skill's rules do not cover (queues and scheduled jobs, vector search, restoring dumps, declarative schema files, triggers, database functions). Cyber's lists what the skill's own "When to Apply" section and rule categories cover.
- `SKILL.md`: the line in "How to Use" that listed `references/_sections.md` is removed.
- Left out: `CHANGELOG.md`, and `references/_contributing.md`, `references/_template.md` and `references/_sections.md`. These are the maintainers' notes, and a first-party loadout's paths start with a letter or digit. `_sections.md` says in its own text that its categories are placeholders.
