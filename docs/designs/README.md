# Design documents

New designs go here, one Markdown file per feature or contract, written for a public reader before the code: the problem, what changes for a user, the record formats it touches, the alternatives and why they lost. Discuss one in an issue or a pull request before building it.

How hippo works today is described in [Architecture](../site/src/architecture.md) and the rest of the [documentation](../site/src/introduction.md).

## Designs for 1.0

The parent is [hippo 1.0](hippo-1.0.md) (to be renamed Cyber). [The 1.0 plan](../plan-1.0.md) gives the order and where each stands. Child designs so far:

*   [Delivery and coverage](coverage.md): every session gets its start block, and `hippo doctor --coverage` measures it.
*   [Removing what nobody uses](cuts.md): the community feed, the first desktop app and the commands only they used.
*   [Rules cache](rules-cache.md): the kept rules served from one file, so a hook run reads no lesson files.
*   [The desktop app](desktop.md): its screens, look and feel, on Rune.
*   [Chips](chips.md): one instruction file per kind of work, one per session.
*   [The Scorecard](scorecard.md): whether chips cut corrections, with a holdout and a kill rule fixed before the start.
