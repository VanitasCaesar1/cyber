# Cyber for Codex

The Codex plugin for [Cyber](https://github.com/VanitasCaesar1/cyber): one skill, `$cyber`, that sets Cyber up for a project, asks past sessions, prints a brief for a task and walks the Inbox.

In the Codex app: **Plugins** › **Add a marketplace** › `VanitasCaesar1/cyber`, then **+** on Cyber. From a terminal:

```sh
codex plugin marketplace add VanitasCaesar1/cyber
codex plugin add cyber@cyber
```

Then ask Codex to *set up Cyber for this project*. The plugin carries no hooks and no MCP server; the skill runs Cyber's own commands, and installs Cyber (after asking) when it is missing. How it is built and why: [docs/designs/codex-plugin.md](../../docs/designs/codex-plugin.md). MIT, like Cyber.
