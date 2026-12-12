# Changes

This skill, dbt-analytics-engineering, is from dbt-labs/dbt-agent-skills at commit b8facde20b7a92c40ce3e6b86b71c4b92aa44040, in skills/dbt/skills/using-dbt-for-analytics-engineering.

The Apache License 2.0 in the LICENSE file in this folder applies to it. This file states the
changes Cyber made to the upstream files, as section 4(b) of that licence asks.

Changes Cyber made to the upstream files:

- `SKILL.md`: the frontmatter is rewritten to `name`, a one-line `description` and `license`. Upstream had no `license` key; the repository's LICENSE covers the skill. `allowed-tools`, `user-invocable` and `metadata` are dropped. The name is `dbt-analytics-engineering`, because upstream's `using-dbt-for-analytics-engineering` is 35 characters and a skill name may hold 32. The folder is renamed to match.
- `SKILL.md`: three pointers to dbt Labs skills that Cyber's copy does not carry (`working-with-dbt-mesh`, twice, and `answering-natural-language-questions-with-dbt`) are removed. The rule itself stays: a breaking change to a model with consumers is versioned, not edited in place. The sentence that told the agent to help the person install and onboard the dbt MCP server is now "You should prefer working with the dbt MCP server's tools when they are available."
