---
name: ask
description: Ask whether a coding agent on this machine already solved something, answered from cyber's ranked past sessions.
argument-hint: <question>
disable-model-invocation: true
allowed-tools: Bash(cyber ask *), Bash(cyber show session *)
---

The user's question: $ARGUMENTS

If the question is empty, ask the user what they want to look for and stop.

Run `cyber ask --sources-only '<question>'`, with the question as one shell-quoted argument (escape any single quote in it). `--sources-only` ranks past sessions and turns without calling a model, so nothing is sent anywhere.

- If `cyber` is not found or says it is not set up, tell the user to run `/cyber:setup` and stop.
- Otherwise read the ranked sources and answer the question from them alone. Cite each source you use by its session id and date as printed. If you need more of a session, run `cyber show session <id>` for it.
- If the sources do not answer the question, say so plainly and suggest other words to try. Do not fill the gap from your own knowledge without saying that is what you are doing.
