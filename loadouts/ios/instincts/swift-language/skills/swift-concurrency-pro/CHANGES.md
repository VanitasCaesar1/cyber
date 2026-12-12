# Changes

This skill, swift-concurrency-pro, is from twostraws/Swift-Concurrency-Agent-Skill at commit bee3f69ba17142da148d3c5406f148ed62592b69, in swift-concurrency-pro.

Changes Cyber made to the upstream files:

- `SKILL.md`: the frontmatter is rewritten to `name`, a one-line `description` and `license`. The other keys are dropped. The body is unchanged. The `metadata` block is dropped.
- `references/hotspots.md`, line 47: the exclamation mark of a force unwrap is in a code span with a space inside each end (two backticks each side) instead of a plain one-backtick span. Markdown renders the two the same. The plain span, followed by another code span on the same line, reads as a command line that runs when a skill loads, which a first-party loadout may not hold.
- Left out: `agents/openai.yaml`, `assets/` (an icon as PNG and SVG), `.claude-plugin/plugin.json` and a nested copy of the skill under `skills/`.
