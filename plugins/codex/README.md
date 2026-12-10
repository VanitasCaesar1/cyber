# Cyber for Codex

The Codex plugin for [Cyber](https://github.com/VanitasCaesar1/hippo): one skill, `$hippo` (renamed from hippo; the plugin's id `hippo@hippo` and the skill's name keep the old name), that sets Cyber up for a project, asks past sessions, prints a brief for a task and walks the Inbox.

In the Codex app: **Plugins** › **Add a marketplace** › `VanitasCaesar1/hippo`, then **+** on Cyber. From a terminal:

```sh
codex plugin marketplace add VanitasCaesar1/hippo
codex plugin add hippo@hippo
```

Then ask Codex to *set up Cyber for this project*. The plugin carries no hooks and no MCP server; the skill runs Cyber's own commands, and installs Cyber (after asking) when it is missing. How it is built and why: [docs/designs/codex-plugin.md](../../docs/designs/codex-plugin.md). MIT, like Cyber.
