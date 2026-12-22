# Design documents

New designs go here, one Markdown file per feature or contract, written for a public reader before the code: the problem, what changes for a user, the record formats it touches, the alternatives and why they lost. Discuss one in an issue or a pull request before building it.

How cyber works today is described in [Architecture](../site/src/architecture.md) and the rest of the [documentation](../site/src/introduction.md).

## Designs for 1.0

The parent is [cyber 1.0](cyber-1.0.md). [The 1.0 plan](../plan-1.0.md) gives the order and where each stands. Child designs so far:

*   [Delivery and coverage](coverage.md): every session gets its start block, and `cyber doctor --coverage` measures it.
*   [Removing what nobody uses](cuts.md): the community feed, the first desktop app and the commands only they used.
*   [Rules cache](rules-cache.md): the kept rules served from one file, so a hook run reads no lesson files.
*   [The desktop app](desktop.md): its screens, look and feel, on Rune.
*   [Welcome, rebuilt](welcome-rebuild.md): a first run that works end to end: a contract number, the engine in the app, one frame for every step, and what is sent and written shown before it is.
*   [Installing and updating Cyber.app](app-install.md): the notarised app for both chips, the Homebrew cask, and `cyber app install`, `update` and `rollback`, trusting the team signature rather than the page.
*   [The app's console look](app-console.md): the Mac look the app ships (type, corners, buttons, icons and chips), and Home as a map of the person's repositories.
*   [The app's interface system](app-system.md): one set of rules for colour, space, buttons, states and errors, the components that carry them and a test that enforces them; the map does triage by place.
*   [Chips](chips.md): one instruction file per kind of work, one per session.
*   [The Scorecard](scorecard.md): whether chips cut corrections, with a holdout and a kill rule fixed before the start.
*   [Rule checks](rule-replay.md): whether a kept rule stops its mistake: a per-rule count of repeats, then a replay on corrections the rule never saw, with nothing withheld from a live session.
*   [Skill toggles](skill-toggles.md): the person's switch for an agent's personal skill.
*   [The rename](rename.md): what each name becomes, in one step, with nothing reading the old one.
*   [The Cyber mark](cyber-mark.md): the chip mark, the app icon, the page icon and where each is drawn.
*   [The landing page](landing.md): the site's front page, renamed to Cyber and drawn in the app's console look.

## Designs for 1.1

1.1 is one memory and the first ten minutes ([ROADMAP](../../ROADMAP.md)). Its designs, children of [cyber 1.0](cyber-1.0.md):

*   [Lesson gates, group A](lesson-gates.md): a daily summary instead of an ask per session, "remember this" kept from the person's own words after a second model confirms it, and one set of verbs. In review.
*   [One memory](one-memory.md): one home for every profile, agent and folder; any number of workspaces; rules scoped to one repository, delivered in its worktrees too. In review.
*   [Home merge](home-merge.md): `cyber home merge` folds a second home into this one, with a dry run, a copy of what it changes and an undo. In review.
*   [Rule order](rule-order.md): the rules a person gave come before rules drafted from tool errors in the start block, and up to two places are set aside for those.

## Designs for 1.2

[The Poteto plan](../plan-1.2.md), first planned for 1.2 and shipped in 1.0.0, gives the order. The release now named 1.2 has [its own plan](../plan-1.2-loadouts.md). The Poteto plan's designs:

*   [Guard rules that hold a correction](guard-rules.md): rules that match the command that runs, "without", one repository, and `ask` and `block` measured before they act.
*   [Routes](routes.md): each drafted rule goes to a guard rule, a repository check or a line, and is replayed before it is shown.

1.2 itself is loadouts:

*   [Loadouts](loadouts.md): instincts (named groups of skills), loadouts, and a launcher that starts each thread with only its loadout's personal skills, plus a profile-wide route for apps that start the agent themselves. Draft; installing first-party loadouts is a separate design.
*   [Installed loadouts](installed-loadouts.md): first-party loadouts built into each release; `cyber add` checks, scans, reviews and asks before installing one, only the launcher delivers its skills, and installed sessions get a stricter guard that fails closed. Draft.

## Designs for 1.3

[The 1.3 plan](../plan-1.3.md) gives the order. Its designs:

*   [One fleet](fleet.md): the parent design for 1.3: nodes, join keys, the copy each node checks before it applies, staleness, the unguarded count, where the fleet's rules come from, loosening signed on the person's own machines, and how a change reaches a node. Draft, reviewed.
*   [Fleet hooks](fleet-hooks.md): the guard and the start block in every automated run on an unattended node, through each agent's managed channel; the root step that writes it, amending invariant 7; and the `policy` reason in the unguarded count. Draft, reviewed.
