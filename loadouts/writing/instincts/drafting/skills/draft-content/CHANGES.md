# Changes

This skill, draft-content, is from anthropics/knowledge-work-plugins at commit ac1fedc80c3113d3e2dee55b7c5a17ff887d0c25, in marketing/skills/draft-content.

The Apache License 2.0 in the LICENSE file in this folder applies to it. This file states the
changes Cyber made to the upstream files, as section 4(b) of that licence asks.

Changes Cyber made to the upstream files:

- `SKILL.md`: the frontmatter is rewritten to `name`, a one-line `description` and `license`. Upstream had no `license` key; the plugin's `marketing/LICENSE` covers the skill. `argument-hint` is dropped.
- `SKILL.md`: the line near the top that linked `CONNECTORS.md`, a file Cyber's copy does not carry, is removed.
- `SKILL.md`, under "Brand Voice": upstream told the agent to apply a brand voice "configured in their local settings file", a file the skill does not name. It now says to apply brand voice guidelines the user has given, and the three places that said "configured" say "given".
