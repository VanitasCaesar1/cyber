# Design documents

New designs go here, one Markdown file per feature or contract, written for a public reader before the code: the problem, what changes for a user, the record formats it touches, the alternatives and why they lost. Discuss one in an issue or a pull request before building it.

How hippo works today is described in [Architecture](../site/src/architecture.md) and the rest of the [documentation](../site/src/introduction.md).

## Designs for 1.0

The parent is [hippo 1.0](hippo-1.0.md) (to be renamed Cyber). [The 1.0 plan](../plan-1.0.md) gives the order and where each stands. Child designs so far:

*   [Delivery and coverage](coverage.md): every session gets its start block, and `hippo doctor --coverage` measures it.
*   [Removing what nobody uses](cuts.md): the community feed, the first desktop app and the commands only they used.
*   [Rules cache](rules-cache.md): the kept rules served from one file, so a hook run reads no lesson files.
*   [The desktop app](desktop.md): its screens, look and feel, on Rune.
*   [The app's console look](app-console.md): greys, brackets and tick meters, and Home as a map of the person's repositories.
*   [Chips](chips.md): one instruction file per kind of work, one per session.
*   [The Scorecard](scorecard.md): whether chips cut corrections, with a holdout and a kill rule fixed before the start.
*   [Skill toggles](skill-toggles.md): the person's switch for an agent's personal skill.
*   [The rename](rename.md): hippo becomes Cyber; what each name becomes and how an install moves.
*   [The Cyber mark](cyber-mark.md): the chip mark, the app icon, the page icon and where each is drawn.
*   [The landing page](landing.md): the site's front page, renamed to Cyber and drawn in the app's console look.

hippo is being renamed Cyber in 1.0. [rename.md](rename.md) says what each name becomes, which names keep `hippo` for good (the file formats among them), and how an existing install moves. The designs here keep the name they were written under.
