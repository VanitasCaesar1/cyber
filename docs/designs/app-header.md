# Cyber.app: one header, Settings, and overlays that fit

Status: accepted for 0.8.5. Amends [app-night-map.md](app-night-map.md) (the top bar) and [app-instrument.md](app-instrument.md) (the sidebar and the title bar).

## Why

In 0.8.4 a narrow window (about 770 points) showed two header rows on Settings: the 0.7 top bar (the mark, the workspace, Morning, Brain, Agents and Guard, search, the index state, the theme), and under it the older title bar holding a sidebar toggle, the word "Manage" and `workspace tern · <path>`. The toggle opened nothing, and nothing in the window said what "Manage" was. The search palette in the same window had a thick white ring round its field, ran past the window's right edge with no backdrop behind it, and drew a note's title and path as one run of text, cutting the kind label (`note`) off.

## What 0.8.4 had, at each width

With cyber set up (after setup and onboarding):

| | Below 900 points | 900 points and wider |
|---|---|---|
| Sidebar | Never drawn. Its docked form was switched off when the top bar came in (0.7.0), and its overlay was drawn only before setup finished, so ⌃⌘S and the toggle set a flag nothing read. | Never drawn. |
| Sidebar toggle (`panel-left`, with the Needs you or Working count) | In the second row of every view the top bar does not draw itself, 90 points in. | Not shown (the sidebar counted as docked), and the second row started 16 points in. |
| Sidebar foot (Manage, the health word, `indexed hh:mm`) | Never drawn. Manage was reached by ⌘, ⌘5 and the workspace chip. | Never drawn. |
| Second row on Manage | The toggle, `Manage`, `workspace tern · <$CYBER_HOME>`. | `Manage`, `workspace tern · <$CYBER_HOME>`. |
| Second row on an item opened from a section (a session, an x-ray, a sub-task, a note, a change, an incident, an answer, a brief) | The breadcrumb (`Agents / <session>`), the view's actions (Normal or Verbose, Open thread, Copy resume) and its pane toggles. | The same. |
| Second row on the older views (Home ⌘1, Inbox ⌘2, Fleet ⌘3, Memory ⌘4, Incidents ⌘6) | The view's name and its filters or controls. | The same. |
| Morning, Brain, Agents and Guard | No second row. | No second row. |

Before setup finishes, the title bar is the window's only row: it keeps the traffic lights' inset and names the setup step.

## Decisions

- **No sidebar.** It has had no job since the top bar took the sections: its sections are the top bar's four and the older views' keys, its foot's Manage is the gear (below), the index state is in the top bar and cyber's health is Settings' Health card. The sidebar, its toggle, ⌃⌘S (`View: Fold Sidebar`) and its overlay are removed; the menu, the palette and the help no longer list them. A saved `sidebar_width` in `preferences.json` is kept as it is and not read. Fleet's rows keep their Settle and Snooze controls, which lived in the same module.
- **One header.** The top bar is the window's header at every width. The second row stays only where it carries something the top bar does not: an item's breadcrumb inside a section, the view's own actions and pane toggles, and the older views' names and filters. It starts 16 points in at every width (the traffic lights sit in the top bar). No view has two rows that both say where you are.
- **Manage is now Settings.** It is cyber's settings (agents, hooks, schedule, context, dreaming, models, packs, health) and Cyber.app's own, as macOS apps put theirs: ⌘, opens it, and so does a gear (Lucide `settings`) in the top bar's right group, before the theme toggle, shown pressed while Settings is open. Settings has no second row; the gear says where you are. Below 1000 points, where its side list does not fit, the side list's foot (the workspace and `$CYBER_HOME`) heads the cards instead. The card that was called Settings is **This app** (the theme, written answers in Ask, text size, the terminal, the menu-bar item, open at login); it was built but not drawn in 0.8.4, and is drawn again. The CLI has no `manage` command; `cyber config` (whose `show` prints what Settings reads) is unchanged. In code the section is still `Section::Manage` and the action `ShowManage`, so a saved key binding keeps working; its name in the palette, the menus and the help is `Cyber: Settings`.
- **Overlays fit the window.** Every overlay (the pickers, menus and popovers, sheets and confirmations, toasts) keeps at least 16 points from each side of the window at every width from 760 points, and from the top and foot. The pickers (the finder ⌘P, the command palette ⇧⌘P, the theme picker ⇧⌘T) are 560 points wide, or the window less 32. The pickers and the sheets, which take the keys until they close, sit on the dimmed backdrop (the theme's scrim); a menu hangs off its trigger and a toast sits in a corner without one, as macOS draws them, since dimming the window for a menu or a passing message would take the view away for no reason.
- **The pickers in the theme's tokens.** The panel is the night kit's raised surface with its 1-point line, 12-point corners and floating shadow. Its field has no ring of its own: the panel is what has the focus, as the Ask bar's field has none; a search icon leads it and a hairline parts it from the rows. A row is 32 points: the title, then (for a note) its path or (for a session) its date and id in the faint colour, each cut short on its own, and the kind (`note`, `session`) or the shortcut at the right, always whole. The selected row takes the selection fill; there is no lime or white edge.

## After the first review

- **The keys follow the top bar.** ⌘1 to ⌘4 are Morning, Brain, Agents and Guard; Settings is ⌘,. The older views are named for the view that leads to them (`Brain: Treemap`, `Agents: Lanes and Rows`, `Guard: All Incidents`); Home and Inbox, which nothing leads to, leave the palette and the menus. `Dreaming:` is `Night pass:` and `Morning: Open Last Night's Run`. Rows that cannot run go last.
- **Words, not letters.** Text that does not fit wraps at words and, where it must be cut, ends on a whole word and `…` (`kit::words`); a single word wider than its line, such as a URL, is cut at a `/`; a path is cut from its start at a `/` (`…/profiles/.claude/projects`) and only when the row has no room. The map engine's and the map painter's cuts do the same.
- **The finder's rows.** The title, then the folder (a note) or the day (a session, `3 Nov`) whole; the id is matched, not shown. Where the query runs whole it is set in bold; rows where it runs whole come first, and once one does, rows that match only as scattered letters drop out. One fill marks the selected row; the pointer's row shows only once the pointer moves. The finder is 720 points wide, or the window less 32.

## After the second review

- **Tabs that stay put.** The four tabs do not all fit with their names at 760 points beside the workspace and the right group, so below 1000 points every tab is its icon (and its count) in a slot of one fixed width, its name in a tooltip, the shown one on the selection fill; from 1000 every tab has its name, each holding its semibold width. No tab moves when the view changes, Settings included. (Round 1's "the shown tab keeps its name" moved the group on every switch; it is undone.)
- **One inset.** Settings uses the other views' page inset at each width (18 points below 900, 28 above).
- **One picker width**, 720 points or the window less 32, for the finder, the palette and the theme picker. The palette leads with the four views, `cyber: Settings`, `cyber: About` and `cyber: Quit` (the brand's lowercase).
- **Mono** is Menlo: "SF Mono" is not a family on every Mac, and where it is missing the night views fell back to the UI font.

## Tests

- `one_header_with_settings_behind_a_gear`: at 760, 1100 and 1440 points, Morning has no second row, the gear is in the top bar and opens Settings, Settings has no second row, and there is no sidebar toggle; ⌘, opens Settings from Brain; an x-ray keeps its breadcrumb row.
- `every_overlay_fits_a_760_point_window`: in a 760 by 520 window, the command palette, the theme picker and the finder (on a long title and path), every menu the test home draws, the Settings change sheet, the resume sheet, the revert sheet, the step-two sheet, the hook sheet and both toasts lie inside the window, 16 points clear of its sides. It found the revert sheet running off the foot of a short window; the sheet's height now follows the window's.
- `a_finder_row_draws_its_title_and_its_path_apart`, `the_picker_keeps_16_points_from_each_side`, and the finder's `title_len` in `cyber-view`'s finder test.
