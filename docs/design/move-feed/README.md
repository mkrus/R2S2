# Move a feed to another folder: designs

## Request

The owner asks to move a feed to another folder (issue #10).
A feed row is dragged onto a folder row, onto the "Unfiled" row, or onto a feed row inside a folder.
A drop on a feed row counts as a drop on its folder.
The non-drag way is a "Move to Folder" submenu on the context menu of a feed row and in the Edit menu, right after Remove Feed.
A target shows a mark, and the design sets its look.
The owner has not decided whether the dragged row shows a mark of its own.

This page weighs three looks for the target mark.
It also weighs the optional mark on the dragged row, the drag image, and the menus.
It does not choose one.
The owner chooses.

## Summary

- **A, a ring on the folder row:** a 2 pixel accent ring and a 14% tint on the folder row only.
  A drop on a feed row marks the folder row above it.
  **Two failures:** with the folder row scrolled out of view, a drag over its feed rows shows no mark at all (`a-edge-*`, panel 9).
  When the target is the selected row of the focused sidebar, the ring is the selected-row text color on the accent fill, and in the light theme it blends into the pane.
  It then reads as a fill that is 2 pixels smaller (`a-targets-light`, panel 5).
- **B, a ring around the block:** one 2 pixel accent ring around the folder row and its feed rows, with a 10% tint inside.
  The ring sits in the 6 pixel inset with a 2 pixel gap to the rows at the sides.
  At the top and bottom it sits in the 2 pixel gap between rows, so it touches the fill of a selected row there.
  The mark is the same wherever the pointer is in the block.
  **Weakness:** it needs the block's first row and row count from the model.
  A tall folder draws a tall ring with open ends, under the overlay scrollbar.
  Where the ring touches an accent selected row, its line runs into the fill (`b-more-*`, panels 11 to 13).
- **C, a bar and a tint:** a 3 pixel accent bar in the inset, left of the block, and a 12% tint on the block.
  It never touches a row, so a selected row cannot clash with it, and it shows with the folder row scrolled out.
  **Weakness:** it is thin and sits at the pane edge, far from the pointer, and its tint alone is 1.2:1 against the pane.
- The dragged row, the drag image and the menus are independent of the three looks.
  The owner can choose them separately (see "Dragged row and drag image" and "Menus").
- I lean to B over C, with the trade-off in "Recommendation".

## Rules it covers

The rules are the **Not built** bullets at the end of `docs/spec/main-window.md`, from commit aecda2c.
They are the drag and the targets, the move, the selection after a move, and Move to Folder.
The owner's decisions in the brief add the points below.

- **Draggable:** only feed rows.
  No folder or feed reordering.
- **Targets:** a folder row other than "Unfiled", the "Unfiled" row of the same source, and any feed row inside a folder.
  A feed row in the "Unfiled" folder counts too.
- **Not targets:** a source header, the Starred row, the folder that holds the feed, and a folder of another source.
  A refused drop shows no text and no mark.
- **Move only:** no copy and no link.
  A drop outside a target, or Escape, changes nothing.
- **No side effects:** a drag does not select the row, close the open article or move the pane focus.
  The sidebar does not scroll by itself during a drag.
- **Collapsed folder:** a drop on it expands it.
- **Menu:** "Move to Folder" lists the folders of the source in sidebar order, then "Unfiled" last.
  The folder that holds the feed is listed and disabled.
  The Edit item is disabled unless a feed is selected.
  The move has no confirmation, no undo and no shortcut.
- **Base:** the sidebar is drawn with the planned looks of milestones 4 and 5.
  Those are the rounded selected row (inset 6 pixels, 30 pixels high, radius 6) and the Starred row (a star on a tile, a 32 pixel row of the list).
  Both are not built, and the renders show them as `docs/design/article-polish/README.md` and `docs/design/star-unread/README.md` ("Chosen") set them.

## States

All renders are in `renders/`, in light and dark.
Each file is `<name>-<theme>.png`, such as `a-targets-light.png`.
The app builds with the Fluent style on every platform (`docs/known-gaps.md`), so the renders use `fluent-light` and `fluent-dark`.
`render.sh` makes all of them, with the Slint viewer.
Each sidebar is drawn from `feed_list.slint`: its offsets, its 32 pixel rows, its icons and its colors.
The counts and the names of the feeds are sample data.
The dragged feed is Ars Technica, in the News folder, and it is the selected row of the focused sidebar, except where a state says otherwise.
The pointer is a mock arrow.
The refused pointer is a mock of the system no-drop pointer.

| State | What it shows | Renders |
|---|---|---|
| Targets | Six panels: over a folder row, over a feed row inside a folder, over a collapsed folder, over the "Unfiled" row, with the target as the selected row of the focused sidebar, and with the target as the selected row of a sidebar that is not focused (gray). | `a-targets-*`, `b-targets-*`, `c-targets-*` |
| Edge | Four panels: the narrowest sidebar (180 pixels) over a folder row and over a feed row, a scrolled list with the folder row above the top, and two sources. | `a-edge-*`, `b-edge-*`, `c-edge-*` |
| Refused | Over the Starred row, over a source header, over a folder of another source, and over the folder that holds the feed. | `refused-*` (the same in every design) |
| More | Six panels: a selected row just above the block, the last row of the block selected, a selected row just below it, a folder of 14 feeds taller than the view with the scrollbar at rest and on hover, and long titles cut at 180 pixels. | `a-more-*`, `b-more-*`, `c-more-*` |
| Dragged row and image | The dragged row as a plain row, a gray selected row and an accent selected row, with and without the dim, and lighter dims on a plain row (60%, 70% and 85% on the whole row, and 40% and 70% on the icon and the title only), and the 70% dim of the icon and the title on a dragged feed that is the accent or the gray selected row. The two drag images (outside the spec) are on a plain row. It uses A's mark. | `dragged-*` |
| Context menu | A right click on a feed row, with the submenu open, and a variant with a separator. | `menu-context-*` |
| Edit menu | A feed selected, with the submenu open and the variant (outside the spec). A folder selected, with the item disabled. | `menu-edit-*` |
| More menus | A feed already in "Unfiled" (the entry "Unfiled" disabled), a feed of a source with no folder (the one disabled "Unfiled"), and the Edit menu with the Starred row or nothing selected, and with a source selected. | `menu-more-*` |

What the mock leaves out or approximates:

- **The popups:** the std `ContextMenuArea` and `MenuBar` draw them.
  The app sets only the titles, the order and the enabled flags.
  The mock draws Fluent-like popups, so sizes, shadows and the submenu placement are approximate.
  On macOS, the menu bar can be the native one.
- **The pointer:** the viewer cannot draw it.
  The shapes are mocks.
- **The drag image:** the viewer cannot show it.
  The renders draw it as an element.
- **The scrollbar:** it is drawn only in `*-more-*`, panels 14 and 15, in colors that approximate the Fluent ones.
  The Fluent `scrollview.slint` shows the 14 pixel track only on hover, and at rest only a thin thumb.
  Panel 14 draws the rest state: a 2 pixel thumb (`size: 2px`) just left of B's ring.
  Panel 15 draws the hover state: the track over the ring.
  The 14 pixel track also hides the last digit of the count ("96" shows "9").
  That is a gap of today's `feed_list.slint`, with its 12 pixel right padding, and no design causes it.
- **Large text and right to left text:** not drawn.
  The rows keep their 32 pixel pitch, so the marks do not change with them.
- **Feed icons:** every feed has no stored icon, so each shows the feed glyph on a tile.
- **Two sources, narrow:** not drawn together.
  The 180 pixel sidebar is drawn with one source.
  Two sources only add 12 pixels to the indent of each level, so a title has 12 pixels less room.
- **Loading and error states:** the rules do not change them.
  A failed store write changes nothing on screen, so there is no render for it.

## What Slint allows

I read `internal/core/items/drag_n_drop.rs`, `internal/compiler/builtin_elements.rs` and the drag-and-drop guide in the Slint checkout (`docs/astro/src/content/docs/guide/development/drag-and-drop.mdx`).

- **`DragArea`:** it has `data`, `drag-image`, `drag-image-offset-x` and `-y`, `allow-move`, `dragging` and `drag-finished`.
  A press followed by a move past a small threshold starts a drag.
  A click starts none, so the row's `TouchArea` and `ContextMenuArea` keep working.
- **`data`:** it is a `data-transfer` value.
  Slint code cannot build one.
  Rust builds it from plain text, an image or file paths.
  So the payload of a feed is a text such as the feed id.
  Another app that takes text can receive that text, if the drag leaves the window (see "Risks").
- **`drag-image`:** it is an `image` property.
  Slint code has no way to turn an element into an image.
  So the image is a file (`@image-url`, the same for every feed and fixed in color), or a bitmap that Rust draws.
  With no image, the in-window drag draws nothing under the pointer.
  I did not check what the macOS or Linux drag draws then.
- **`DropArea`:** `can-drop(event)` runs on each pointer move and returns a `DragAction`.
  The core sets the no-drop pointer on every drag move before it dispatches the event (`internal/core/window.rs`, about line 1097).
  Only an accepting `DropArea` replaces it: `DragAction.move` gives the arrow, and `DragAction.none` keeps no-drop (`cursor_for_action`).
  So the no-drop pointer shows over every refused row and outside the list, whatever the app does.
  `has-drag` is true while an accepted drag is over that `DropArea`.
  `event.position` is the pointer position, and `event.data` is the payload.
- **A block mark:** `has-drag` is per `DropArea`, so a mark over several rows needs shared state.
  One `DropArea` over the whole list can read `event.position`, work out the row, and set one property for all rows.
  That is how B and C get their block.
  A needs only the folder row of the pointer's row.
- **Escape:** I found no handler in the core for Escape during an in-window drag.
  A native drag is the operating system's, which cancels on Escape.
  I did not verify either on a screen.

## Project habits and my verdict

| Habit | Where | Verdict |
|---|---|---|
| The selected row is a rounded rectangle, 30 pixels high, inset 6 pixels, with a 2 pixel gap to its neighbor | `feed_list.slint`, spec Sidebar | Kept. It decides the room for a mark: a ring outside a row can only be 2 pixels thick and must sit in the gaps. B and C use the 6 pixel inset instead. A draws inside the row. |
| The sidebar rows have no hover look | `feed_list.slint` | Kept. No design adds one, so the mark has no hover to clash with. The Tooltip for a cut title is a hover. It must not show during a drag (see "New rules"). |
| The focused pane selects on the accent, an unfocused pane on gray | spec Sidebar | Kept. All three marks are drawn on both. The accent mark and the accent selection clash, and the table below shows where. |
| Secondary text is the text color at 70% | `common.slint` | Kept. The tint keeps it above 4.5:1. |
| Colors come from the theme: `Palette`, `Sel.text`, `Sel.secondary` | `common.slint` | Kept for the marks. Broken, on purpose, for the static drag image, which is a file with fixed colors. |
| One kind of control per task, standard `ContextMenuArea` and `MenuBar` | `feed_list.slint`, `main.slint` | Kept. The submenu is a nested `Menu` with a `for` loop of `MenuItem`s. |
| A selection is the only focus mark of a pane | `docs/known-gaps.md` | Kept. A drop mark is not a focus mark, and it is the only extra mark in the sidebar. |

Platform guidance: I could not read the Apple HIG "Drag and drop" page, because it returned only its title.
I did not read Material or Fluent drag pages.
I cite no platform source for the target mark or the dim, so these are my designs, not a platform pattern.
The Fluent style in Slint has no drop-target look.

## Contrast numbers

I sampled the pixels of the renders (`a-targets-*` and the others) and computed WCAG ratios.
A mark needs 3:1 against its neighbors, and text needs 4.5:1.

| Pair | light | dark |
|---|---|---|
| Accent ring or bar against the pane | 6.04 | 9.47 |
| Accent ring or bar against the gray selection | 4.60 | 6.62 |
| Accent ring or bar against A's tint (14%) | 4.83 | 7.14 |
| Accent ring or bar against B's tint (10%) | 5.19 | 7.84 |
| Accent bar against C's tint (12%) | 4.99 | 7.53 |
| A's ring on the accent fill (selected-row text color) against the fill | 6.31 | 11.67 |
| **A's ring on the accent fill against the pane outside it** | **1.04** | **1.23** |
| B's ring against the accent fill of a selected row at the sides: a 2 pixel gap of pane | gap | gap |
| **B's ring against the accent fill of a selected row at the top or bottom of the block: it touches the fill, the same color** | **1.00** | **1.00** |
| Title of the dragged row dimmed to 40%, on a plain row / on the gray selection / on the accent selection | 2.54 / 2.49 / 1.33 | 3.75 / 3.63 / 1.80 |
| Title of the dragged row dimmed to 60% / 70% / 85%, on a plain row | 4.61 / 6.41 / 10.90 | 6.84 / 8.78 / 12.43 |
| **Unread count of the dragged row, the whole row dimmed to 40% / 60% / 70% / 85%, on a plain row** | 1.88 / 2.76 / 3.40 / 4.81 | 2.32 / 3.65 / 4.50 / 5.98 |
| Dimming the icon and the title only: title at 40% / 70%, count not dimmed | 2.54 / 6.41, count 6.92 | 3.75 / 8.78, count 7.77 |
| Title at 70%, icon and title only, on the accent selection / on the gray selection | 3.87 / 5.79 | 6.40 / 6.68 |
| Feed glyph on its tile at 70% (non-text, 3:1), on a plain row / gray / accent selection. Undimmed on a plain row: 5.92 light, 5.87 dark | 3.18 / 3.07 / 3.33 | 3.93 / 3.41 / 5.13 |
| Tint against the pane: A 14% / B 10% / C 12% | 1.25 / 1.17 / 1.21 | 1.33 / 1.21 / 1.26 |
| Title text on the tint (A / B / C) | 13.61 / 14.60 / 14.04 | 12.84 / 14.10 / 13.55 |
| Count text (70%) on the tint (A / B / C) | 5.76 / 5.98 / 5.86 | 7.16 / 7.71 / 7.47 |
| Accent selection against the pane (known) | 6.04 | 9.47 |
| Gray selection against the pane (known gap) | 1.31 | 1.43 |
| Menu text on the popup | 15.58 | 13.97 |
| Disabled menu text (text at 38%) on the popup | 2.35 | 3.35 |

Reading the table:

- The tints are 1.2:1 against the pane, so no tint carries the mark alone.
  Each design has a line or a bar at 6:1 or more that does.
- A's row on a selected accent row is the one pair that fails: the ring is white (light) or black (dark) on a fill, with the pane outside it at about 1:1.
  The ring shows only as a smaller fill.
- The disabled menu entry is 2.35:1 in the light theme.
  A disabled control is exempt from the contrast rule, and the std menu draws it, so the app cannot change it.
  Still, the folder that holds the feed is faint, and the spec asks for it to be listed and disabled.
- A dim of 40%, the value in the Slint guide's example, puts the title under 4.5:1 in every case.
  The row has a second text, the unread count, at 12 pixels in the 70% secondary color, and a dim compounds it.
  So the whole-row dim must pass for the count too.
  On a plain row, a common case, 60% and 70% pass for the title (4.61 and 6.41 in light) and fail for the count (2.76 and 3.40 in light).
  In dark, 60% fails for the count (3.65), and 70% only just passes (4.50).
  A whole-row dim of 85% passes for both texts (title 10.90 and count 4.81 in light), but it is a faint change (`dragged-*` panel 9).
  No whole-row dim passes on the accent selection: 40% gives 1.3:1, and a hand computation of 80% gives about 2.9:1 (I did not render 80%).
  A dim of the icon and the title only, with the count left as it is, passes for both at 70% on a plain row (`dragged-*` panel 11).
  On a dragged feed that is also the selected row (panels 12 and 13), the title at that dim is 3.87 in light and 6.40 in dark on the accent selection, and 5.79 and 6.68 on the gray selection.
  So it fails 4.5:1 on the accent selection in light, and passes in the other three cases.
  At 40% it fails for the title (panel 10).
- These dim figures come from the mock, which dims each item of the row at 40%, 60%, 70% or 85% in turn.
  Panels 10 and 11 dim the icon and the title alone.
  The real row composited as one group would differ (about 1.9:1 on the accent at 40%), and both fail.
- WCAG 1.4.3 asks 4.5:1 for text, and exempts text of an inactive component.
  I think a dim shown only during a drag does not count as inactive, because the row is not disabled and its name is the label of what moves.
  I am about 60% sure, so a dim that passes for every text of the row is the safer choice.
  On a plain row and on the gray selection, the 70% dim of the icon and the title passes.
  On the accent selection in light, no dim I drew passes (the best, that dim, gives 3.87).

## Common to all three designs

- **The mark follows the pointer's folder.**
  The target is the folder of the row under the pointer, for a folder row and for a feed row.
- **No mark for a refused target.**
  The core shows the system no-drop pointer there, and everywhere outside an accepting target (see "New rules").
- **The mark ends** when the pointer leaves the sidebar, when the pointer reaches a refused row, on a drop, and on Escape.
- **No motion.**
  The mark appears at once and disappears at once, so reduced motion needs no rule.
  The expand of a collapsed folder on a drop is the same as a click on its chevron.
- **No keyboard path in the drag.**
  The Move to Folder menu is the non-drag way, as WCAG 2.2 criterion 2.5.7 asks.
  The Edit menu is reached by the keyboard, and the context menu by the platform's menu key.
- **Screen readers:** a drag is not announced.
  The menu is the way, and its entries are plain `MenuItem` titles.
- **Meaning is not by color alone:** the ring and the bar are shapes, and the pointer is the second cue.
  The tint is only support.

## Design A: a ring on the folder row

Renders: `a-targets-*`, `a-edge-*`.

- **Mark:** the folder row gets a 2 pixel ring in the accent, inside its 30 pixel rounded rectangle, and a 14% accent tint behind its text.
  On the selected row of the focused sidebar, the ring is the selected-row text color, because an accent ring on an accent fill would vanish, and the tint is not drawn.
- **Over a feed row:** the folder row above it gets the mark, and the feed row gets none.
  The pointer's row and the marked row are different rows.
- **Collapsed folder, "Unfiled":** the folder row is the whole mark.
- **Cost:** the least of the three.
  It needs the folder row of the pointer's row, and one bordered rectangle on that row.
- **Weakness 1:** with the folder row scrolled out of view, a drag over its feed rows shows no mark, and the pointer is the only cue (`a-edge-*`, panel 9).
  The sidebar must not scroll by itself, so this cannot be fixed with auto scroll.
- **Weakness 2:** on a selected row of the focused sidebar, the ring blends into the pane in the light theme (1.04:1), and in the dark theme (1.23:1).
  It reads as a smaller fill.
- **Priorities:** readability good except the two cases above.
  Usability weak in a long sidebar.
  Discoverability: the mark is the only cue.
  Platform: no source read.
  Maintainability: best.

## Design B: a ring around the block

Renders: `b-targets-*`, `b-edge-*`.

- **Mark:** one 2 pixel accent ring around the folder row and all its feed rows, with a 10% accent tint inside.
  At the sides the ring is in the 6 pixel inset, with a 2 pixel gap to the rows.
  At the top and bottom it is in the 2 pixel gap between two rows, with no room to spare, so it touches the fill of a selected row there.
  The tint is under the rows, so the text stays on a plain fill.
- **Next to a selected row:** when the first or last row of the block is the selected accent row (`b-targets-*` panel 5, `b-more-*` panel 12), or a selected row is just above or below the block (`b-more-*` panels 11 and 13), the ring and the fill have the same color and join.
  The ring's line is lost along that edge.
  The block is still readable from its side lines, the other edge and the tint, but the clean outline is gone.
  I did not change the geometry.
  A gap at the top and bottom would need the ring to overlap the neighbor rows, which are 2 pixels apart and cannot spare it.
- **Over a feed row:** the same block.
  The mark is the same wherever the pointer is in it, which matches the rule that a drop on a feed row is a drop on its folder.
- **Collapsed folder:** the block is one row.
  **"Unfiled":** the folder row and its feeds, as it never collapses.
- **Scrolled out:** the ring shows its sides and its bottom, and the top is out of view (`b-edge-*`, panel 9).
- **A tall folder** (`b-more-*`, panels 14 and 15): the ring has open ends.
  At rest the thin scrollbar thumb sits just left of the ring.
  On hover the 14 pixel track shows over the ring's right side.
  The tint and the left side still mark the block.
- **Cost:** a first row and a row count for the block, from the model.
  The count is the folder row and the feed rows that follow it, in the flat list.
  With one `DropArea` over the list, the app sets them in `can-drop` and clears them when the pointer leaves.
  The ring is one bordered rectangle, and the tint is one rectangle.
- **Weakness:** it joins a selected neighbor row, and a tall folder draws a tall ring that meets the overlay scrollbar.
  It uses a 9 pixel radius, which no other element has.
- **Priorities:** readability and usability best: the mark is where the pointer is, in every case that I drew.
  Discoverability: the mark is the cue.
  Platform: no source read.
  Maintainability: the same as C, as both need the same block range.

## Design C: a bar and a tint

Renders: `c-targets-*`, `c-edge-*`.

- **Mark:** a 3 pixel accent bar in the 6 pixel inset, along the block, and a 12% accent tint on the block.
  It never overlaps a row, so it works on a selected row and on any selection color.
- **Over a feed row:** the same block as B.
- **Cost:** the same data as B, with one bar and one tint.
- **Shows in every state I drew:** on each selected row (`c-targets-*` panels 5 and 6), next to selected rows (`c-more-*` panels 11 to 13), scrolled out (`c-edge-*` panel 9) and in a tall folder (`c-more-*` panels 14 and 15).
- **Weakness:** the bar is a thin line at the pane edge, 3 pixels wide, and the pointer is up to 250 pixels away from it.
  The tint is 1.2:1, so the bar carries the mark alone.
  A user can miss it, or read it as a selection bar, which the sidebar does not use.
- **Priorities:** readability middle, because of the distance.
  Usability good.
  Discoverability: the weakest cue of the three.
  Platform: a bar can read as an insertion mark, which suggests a position and a reorder, and the rules do not allow those.
  Maintainability: the same as B, as both need the same block range.

## Dragged row and drag image

Renders: `dragged-*`.
The owner has not decided whether the dragged row shows a mark.
These are independent of the target mark.
All thirteen panels use A's target mark.

**Dragged row mark:**

- **None.**
  The row stays as it is.
  Pro: no code, and no contrast loss.
  Con: with the pointer as an arrow and no image, nothing shows that a drag runs, and the selected row looks as before.
- **Dim while `dragging`.**
  Pro: one binding (`opacity: da.dragging ? 0.4 : 1.0`), the pattern the Slint guide shows, and the row shows what moves.
  At 40% (the guide's value) the title falls to 2.5:1 on a plain row and 1.3:1 on the accent selection.
  A whole-row dim at 60% or 70% passes for the title only, and fails for the count (2.76 and 3.40 in light).
  A whole-row dim at 85% passes for both, but it is faint.
  Dimming the icon and the title only, at 70%, passes for both on a plain row, at the cost of one more binding on two elements.
  On the accent selection, every whole-row dim fails, and the 70% dim of the icon and the title fails in light (3.87) and passes in dark (6.40) (see the table).
  A drag does not select, so a common dragged row is a plain row (`dragged-*` panels 2, 7 and 8).
  A user can also select a feed and then drag it (panels 12 and 13).
  On a selected row the 40% whole-row dim makes it look disabled (panels 3 and 4).
  The dim is not an accessible state, so a screen reader does not say it.

**Drag image** (outside the spec unless the owner asks, as the rules say nothing of one):

- **None.**
  Pro: no code and no Rust drawing.
  Con: the in-window drag draws nothing under the pointer, and the native drag may show a generic image (not checked).
- **One static glyph** (`@image-url`, 28 pixels).
  Pro: one file, no Rust drawing.
  Con: the same for every feed, and the colors are fixed, so it cannot follow the theme.
  It breaks the habit "colors come from the theme".
- **A bitmap of the row** (the icon and the name, `drag-image`).
  Pro: the user sees what moves, with its name.
  Con: Rust must draw the bitmap, with the theme colors, the scale factor and the text, and no test can check its pixels.
  The source row stays in view, so the name is already on the screen.
  It is the most code for the least new information.

Weighed note: the options left are a whole-row dim of 85% or more, a dim of the icon and the title only, a drag image instead, or no dragged-row mark at all.
With no drag image, the dimmed name is the only label of what moves.
A dim weak enough to pass AA is also a weak cue, so the owner should check any of them on a screen.
"Reads as a drag" is my judgment, not a measurement.
Dimming the icon and the title only, to 70%, passes 4.5:1 for every text on a plain row, on the gray selection, and on the accent selection in dark.
It fails on the accent selection in light (3.87).
The feed glyph on its tile at that dim is about 3.1 to 5.1:1 against its tile, so it passes the 3:1 of WCAG 1.4.11 narrowly in light.
I sampled the extreme glyph pixel, and a pixel of an antialiased icon is at most as strong as its nominal color, so these figures are probably lower bounds.
The whole-row 85% passes the texts too but barely shows.
No mark at all is the cheapest, passes everything, and leaves the pointer as the only cue.
I lean to the 70% dim of the icon and the title with no drag image, but no mark is an equal option, and the owner decides after seeing it on a screen.
Add the static glyph only if the owner's screen shows that the drag gives no cue.
I do not recommend the row bitmap.

## Menus

Renders: `menu-context-*`, `menu-edit-*`.
The std `ContextMenuArea` and `MenuBar` draw the popups.
The app sets the items.

- **Context menu of a feed row:** "Remove Feed", then "Move to Folder" with the submenu.
  The spec does not set the order here (see "New rules").
  The render uses the Edit order.
- **Submenu:** "Tech", "News", "Podcasts", then "Unfiled" last.
  "News" is the folder that holds Ars Technica, so it is listed and disabled.
  The menu is a nested `Menu` with a `for` loop of `MenuItem`s, each with `enabled: id != current`.
  The folder list of the source is data that the row needs, so the app adds it to the model.
- **Edit menu, a feed selected:** "Rename Folder…" (disabled), "Remove Feed", "Move to Folder", "Remove Source" (disabled).
  The new item is right after Remove Feed, as the owner decided.
- **Edit menu, a folder selected:** "Move to Folder" is disabled, with no reason shown, as the spec says for every menu item.
- **Feed already in "Unfiled", or a source with no folder:** the submenu always lists "Unfiled", and it is the disabled entry.
  For a source with no folder it is the only entry, and it is disabled (`menu-more-*`).
- **Edit menu with the Starred row, a source or nothing selected:** "Move to Folder" is disabled (`menu-more-*`).
  A source other than Local keeps "Remove Source" enabled.
- **Variant, a separator before "Unfiled" (outside the spec unless the owner asks):** a `MenuSeparator` sets "Unfiled" apart, so a user does not read it as a real folder.
  The spec lists the entries in sidebar order and says nothing of a separator.
  The cost is one line, and the entry list is the same.
- **A long folder list:** the submenu grows with the number of folders.
  I did not check whether the std popup scrolls.
- **Two folders with one name:** the entries look the same, and they keep the sidebar order, as the spec says.
  The menu cannot tell them apart.

## Comparison

| Priority | A, a ring on the folder row | B, a ring around the block | C, a bar and a tint |
|---|---|---|---|
| Readability | Good, but none when scrolled off | Good, largest, near the pointer | Middle, a thin bar |
| Usability | Weak in a long sidebar | Good | Good |
| Discoverability | The ring only | The ring and the block | The bar only, far from the pointer |
| Light and dark | Fails on a selected accent row | Passes, but joins a selected neighbor row | Passes in both, never touches a row |
| Accessibility | Pointer is the second cue | Ring is a shape, with the pointer | Bar is a shape, with the pointer |
| Platform | No source read | No source read | A bar can read as an insertion mark |
| Maintainability | Best | Same as C: block range from model | Same as B |

Interactions that are not visible on the screen:

- The drag is a gesture, and the menu is the visible way for each design, in the Edit menu and in the context menu.
- The context menu is a right click, and the Edit menu is visible on the menu bar.
  The context menu is reached by the keyboard through the platform menu key, if the toolkit supports it (not checked).

Custom components:

- A: one bordered rectangle and one tint, in `feed_list.slint`.
  A standard control would not do it.
- B: one bordered rectangle and one tint, over a range of rows.
- C: one bar and one tint, over a range of rows.
- All three: a `DragArea` on each feed row and a `DropArea` over the list.
  Both are std elements.

## Recommendation

B or C, and I lean to B.
Both show the target in every state I drew: on a selected row, with the folder row scrolled out, and in a tall folder.
Both need the same block range from the model, so their maintainability is the same.
The trade-off is this.
B is larger and nearer the pointer, so a user sees it without looking at the pane edge.
But B touches the row next to it, so its line joins a selected neighbor row, and in a tall folder the scrollbar track covers it on hover.
C never touches a row and has no such case, but it is a 3 pixel bar at the pane edge, up to 250 pixels from the pointer, and its tint is 1.2:1.
I pick B for readability, the first priority.
If the owner finds the join at a selected neighbor row too untidy, C is the safe pick.
The dimmed row and the drag image are separate choices.
The dragged row mark is the owner's choice.
My lean is a dim of the icon and the title only, at 70%, and no image, with no mark as an equal option, and the dimmed name as the only label of what moves.

## New rules

The spec does not give these.
I did not write them into it.

1. **All designs: the pointer over a refused target.**
   The core sets the no-drop pointer on every drag move, and only an accepting `DropArea` replaces it.
   So every refused row, and the area outside the list, shows the system no-drop pointer.
   The spec says a refused drop shows no mark.
   It must say that the pointer is not an app mark, or choose the other way.
   - **Accept the system pointer:** nothing more to build, and it is the only sign of a refused target.
   - **Accept and ignore the drop on refused rows:** a `DropArea` on each refused row accepts in `can-drop`, so the pointer stays the arrow.
     `dropped` returns `DragAction.none`, and the core reports the action that `dropped` returns, clamped to the allowed set (`drag_n_drop.rs`, about lines 350 to 357), so the drag does not report a false move.
     The remaining cost is that `has-drag` is true on that row, so the mark must be guarded to show only for a real target.
     A refused row then shows no sign of a refusal at all while the pointer is over it.
   I recommend the first: the pointer is honest, and it needs no code.
2. **All designs: the order in the context menu.**
   The spec puts Move to Folder after Remove Feed in the Edit menu.
   It does not say the order in the context menu of a feed row.
   The render uses "Remove Feed", then "Move to Folder".
   The other order puts the destructive item last.
3. **All designs: the payload.**
   A feed drag carries a text.
   Another app that takes text can receive it when the drag leaves the window.
   The spec needs a rule for what the text is, and that the app takes only its own payload, so a drop from another app is refused.
4. **All designs: no tooltip during a drag.**
   A sidebar row with a cut title shows a tooltip on hover.
   The spec must say it does not show while a drag runs.
5. **All designs: when the mark ends.**
   It ends when the pointer leaves the sidebar, reaches a refused row, on a drop and on Escape.
6. **A: the folder row off screen.**
   A needs a rule that the mark shows only while the folder row is in view, or the owner drops A.
7. **B and C: the block.**
   The mark covers the folder row and, while the folder is expanded, its feed rows.
   A collapsed folder and a folder with no feeds mark one row.
   The "Unfiled" folder is always expanded.
8. **B: the ring geometry.**
   The ring has a 2 pixel gap to the rows at the sides, and none at the top and bottom, where it sits in the gap between rows.
   It follows the model as the list scrolls.
   C: the bar is 3 pixels, in the same inset.
9. **If the owner chooses it: the dragged row.**
   The icon and the title of the dragged row at 70% opacity (the count unchanged) while the drag runs, and back at its look after the drop or the cancel.
   The row keeps its accessible state.
   The title fails 4.5:1 on the accent selected row in light (3.87).
   If the owner will not accept that, the fallback is no dim on a selected row.
10. **If the owner chooses it: the drag image (outside the spec).**
    The static glyph or the row bitmap, with its size and its offset.
11. **Menu: a separator before "Unfiled" (outside the spec).**
    Only if the owner asks for that variant.

## Risks

- **A cheaper way exists.**
  The Move to Folder menu is already required as the non-drag way, and it moves the feed by itself.
  The drag adds a `DragArea` per feed row, a `DropArea`, the payload, a mark with its model data, the pointer rules and the native drag behavior.
  The drag is the owner's decision, so I weigh only the look.
  The menu alone would remove all the new risk below.
- **The native drag:** the macOS and Linux backends start a native drag when the payload is a text, an image or file paths.
  I could not check the Escape cancel, the pointer shapes or the generic drag image on a screen.
  That is an owner check.
- **Escape in the window:** I found no handler for Escape during an in-window drag in the core.
  The spec says Escape changes nothing, so a window test must prove it.
- **Scrollbar:** B's ring is 2 pixels from the right edge, where the overlay scrollbar sits.
  `b-more-*` panels 14 and 15 draw an approximation of the rest and hover states.
- **The sidebar width:** at 180 pixels (the minimum) the marks hold, and only titles are cut.
  With two sources, the titles are 12 pixels narrower still.
- **Many feeds in one folder:** B and C draw a tall block.
  A folder with more rows than the view shows an open ring, and the tint carries the mark.
- **Same-name folders:** two folders with one name show two marks that look alike, one at a time.
  The menu has the same issue.
- **The scope:** the looks stay inside the sidebar and the two menus.
  No design adds a control, a toolbar item or a dialog.

## Not checked

- The Apple HIG drag and drop page returned no text, so I cite no section.
  I did not read Material or Fluent guidance.
- The real pointer, the real drag image, the Escape cancel and the popup sizes: the viewer cannot show them.
- The focus ring and keyboard access of the menus: the std menus have them, and I did not render them.
- The real Fluent scrollbar colors and width.
- Large text, right to left text, and a screen reader.
- A folder list long enough that the submenu scrolls.
- The profile has no doc link check, so I ran none.

## Chosen

The owner chose the parts below.
The designs and the weighing stay in this page as the record of what was weighed.

1. **Target mark: B, the ring around the block.**
   A 2 pixel accent ring and a 10% tint around the folder row and its feed rows, with the geometry of New rule 8: a 2 pixel gap to the rows at the sides, and none at the top and bottom.
   Renders: `b-targets-*`, `b-edge-*`, `b-more-*`.
2. **Dragged row: dim the icon and the title to 70%, with the count unchanged, while the drag runs.**
   A selected row, accent or gray, is not dimmed and keeps its look.
   This is the fallback of New rule 9, so the title never fails 4.5:1 on the accent selection.
   Renders: `dragged-*` panel 11 shows the chosen dim on a plain row.
   `dragged-*` panels 12 and 13 show the 70% dim on a selected row, which is what the chosen look does not do.
   `b-targets-*` panels 1 to 4 show a selected dragged feed with no dim, as the accent selected row.
   No render shows a selected dragged feed with no dim on the gray selection.
3. **Drag image: none.**
4. **Menus as drawn.**
   The context menu of a feed row is "Remove Feed", then "Move to Folder".
   The Edit item is right after Remove Feed.
   No separator before "Unfiled".
   Renders: `menu-context-*`, `menu-edit-*`, `menu-more-*`.
   The separator variant in them is not chosen.
5. **New rules accepted:**
   - Rule 1, the first option: the system no-drop pointer over a refused target is not an app mark.
   - Rule 2: the order in the context menu, as item 4 says.
   - Rule 3: the drag carries a text that only the app accepts, and a drop from another app is refused.
   - Rule 4: no tooltip shows during a drag.
   - Rule 5: the mark ends when the pointer leaves the sidebar or reaches a refused row, and on a drop and on Escape.
   - Rule 7: the block rule.
   - Rule 8, for B: the ring geometry.
   - Rule 9: the dim of item 2, with its fallback.
   - Rules 6, 10 and 11 do not apply: A is not chosen, and the drag image and the separator are not chosen.
6. **Refused targets:** `refused-*` shows them.
   They show no mark and the system no-drop pointer.

No render shows B and the chosen dim together.
The renders of B use an undimmed dragged feed, and the dim renders use A's mark.
The owner should check the pair on a screen.
