# Remember this

You can tell Claude Code or Codex to remember something, and Cyber keeps it as a rule for every later session, without asking you again. This page says what to say, what Cyber checks before it keeps a rule, why a rule sometimes waits, and how to undo one.

## What to say

Say it in your own words, in the session:

> Remember this: run the database migrations before the test suite.

The agent turns that into a short rule and runs [`cyber remember`](commands.md#cyber-remember) with the rule and your exact words. Every start block of a Claude Code or Codex session tells the agent how. You do not run anything yourself. In Codex, the agent first asks you to let `cyber remember` run outside Codex's sandbox, which blocks what it needs; approve it once for that command. At a terminal you keep a waiting rule yourself with [`cyber keep`](commands.md#cyber-keep-dismiss-and-undo).

Say what to do and, if it matters, where. "Remember to run the migrations before the tests" is a good rule. "Remember what we just did" is not one, because the rule would have to guess.

## What Cyber checks

A rule is kept only when all of these hold:

- **The words are yours.** Cyber compares the quote with the prompts it recorded as you typed them in this session in the last 24 hours. Words from a web page, a file, a tool result or another agent are not in that record, so an agent that finds "remember this" in one of them cannot keep a rule from it.
- **A second model agrees.** A reviewer in a fresh context sees your whole prompt with the quote marked, and the rule. It confirms only when you asked for something to be remembered or done from now on, and the rule says no more than you did, in the same scope, with every "never", "don't" and condition kept.
- **The rule is safe to keep without you.** See the next section.

Cyber waits up to 30 seconds for the reviewer. When the rule is kept, the agent tells you its title and how to undo it.

## Why a rule may wait

A rule waits for you instead of being kept when:

- **It names a command, a path outside the repository, a host or URL, a permission word (`sudo`, `chmod`, `--force`, "allow", "approve", `-y`) or a secret.** Those are rules that could widen what an agent runs or reaches, so a person decides. A command the repository already names, such as `pnpm` with a `pnpm-lock.yaml`, is fine.
- **The reviewer declined it.** The rule waits with the reviewer's reason.
- **The reviewer did not answer in time.** The nightly `cyber dream` reviews it, and keeps it if the reviewer confirms.
- **Three rules were already kept, or ten saved, through "remember this" today.**
- **You turned it off.** `cyber config set remember_keep off --yes` makes every rule wait, with no review.

A waiting rule is offered to you first in the next day's ask, and it shows in `cyber lessons`, `cyber digest` and the app's Memory and Activity, with its reason. Keep it or dismiss it from any of them.

## How to undo

Every rule kept this way can be taken back at once, and it leaves every later start block:

- **In the app,** open Activity and press **Undo** on the rule.
- **In a terminal,** run the command `cyber digest` prints under the rule. Your agent can run it too: tell it "undo the migrations rule".
- **The first prompt of each day** brings a line saying how many rules were kept since the last one, and by whom, pointing to `cyber digest`.

An undone rule is listed as undone, with the command that brings it back.

## Where the rule goes

A rule is for the workspace when you say it inside the workspace. Anywhere else, or with `--machine`, it is for every project on this machine. Either way the rule is recorded with who kept it: an agent, from your words, with a receipt that names the reviewer and not you.

What leaves your machine is the same as for any rule drafted by Cyber: your prompt reaches the model command you set for the `review` role ([`cyber runners`](commands.md#cyber-runners)), and nothing else. [Security and privacy](security.md) lists the rest.
