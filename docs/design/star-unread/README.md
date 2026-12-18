# Star and mark as unread: designs

## Request

The owner asks for two things: star an article, and mark an article as unread.
The owner decided the controls: the Article menu items Star and Mark as Unread, with the bare keys S and U.
Both are toggles with no check mark, and there is no toolbar button.
A starred article shows a star in its list row and in the article view.
The sidebar gets a fixed Starred row above the first source, and it acts as a feed row.
An article set unread looks like any unread article.

The rules leave the looks to this stage:
the star mark in the list row, the star in the article view, and the Starred row.
This page weighs three designs.
It does not choose one.
The owner chooses.

## Summary

- **A, a quiet mark:** a star after the date in the row, and "Dec 17, 2026 · ★ Starred" in the view.
  **The list star is lost below a list width of 180 pixels with icons, for a row with a date.**
  At the minimum width of 160 the star is cut at the pane border, shows as a stray glyph on the splitter, and is not visible on the selected row.
  The spec requires the star in the row, so A fails that rule at a width the window allows.
  A has no drawn rule for that width.
  **So A's list mark is not selectable as drawn.**
  A's view mark and sidebar row can still be mixed in.
- **B, a gutter star and a chip:** a 12 pixel star under the unread dot, in the existing 20 pixel gutter, and a "Starred" chip in the view.
  The star does not depend on the width of the list.
  An earlier B with a 24 pixel gutter is dropped (see "Design B").
- **C, a star button:** the view gets a button that toggles Star.
  It is outside the owner's decision 2 ("no toolbar button and no header button for them").
  It stays in this record as a weighed option, and the owner can choose it only by changing that decision.
  Its list star is A's, so **its list star is lost below 180 pixels with icons**, too.
  **So C's list mark is not selectable as drawn**, and C is outside decision 2 as well.
  C's view mark and sidebar row can still be mixed in.
- The list mark, the view mark and the sidebar row are independent, so the owner can mix them (see "Mixes").
  The mix is drawn in every state (`mix-*`): B's gutter star, A's view line and B's tile row.
- I recommend that mix.

## Rules it covers

All rules are in `docs/spec/main-window.md`, under "Planned", from commit 27874ef.

- **Star mark:** a starred article shows a star in its article list row and in the article view.
  The star in the view is exposed as "Starred", and does not rely on color or shape alone.
  The row's accessible description reads "Unread, Starred, feed, date", so the row mark needs no name of its own.
- **Starred row:** fixed, above the first source, with one source and with several, and with no feeds.
  No chevron, no context menu, an unread count that is hidden at zero.
  It looks as a selected feed row does, in both pane states.
- **Starred list:** header "Starred" with its unread count.
  Rows show the feed icon of each article.
  A row that Unstar clears stays in the list, shown unstarred, until the next selection of a sidebar row.
- **Mark as Unread:** it changes only the dot and the weight of the row.
  The spec gives it no mark of its own, so it has no design here.
  The rows in the renders show it: an unread row has the dot and a bold title, whatever way it became unread.
- **Controls:** the Article menu items and the S and U keys only.
  The spec says the window has no toolbar button and no header button for them.
- **Base:** the chosen article-polish look is drawn under it.
  That is row A (a rounded rectangle, inset 6 pixels, radius 6) and the link-span title.
  Both are planned and not built.

## States

All renders are in `renders/`, in light and dark.
Each file is `<design>-<state>-<theme>.png`, such as `a-main-light.png`.
The app builds with the Fluent style on every platform (`docs/known-gaps.md`), so the renders use `fluent-light` and `fluent-dark`.
The window is 1000 by 560 pixels, except the narrow states (650 by 560) and the wide state (1600 by 560).
The view shows the article of the selected row.
The strings are the app's.
The list shows the time for an article of today ("09:12", `%H:%M`), else the date ("Dec 17, 2026", `%b %d, %Y`), and nothing with no date.
The view shows the date only, never the time alone, and no feed name.
Today in the mock is Dec 18, 2026.
The states share one data set, so each state compares with the next: Show HN is read and starred, Slint 1.20 is read and starred, Notes on SQLite is read and not starred, Why the new Linux scheduler is unread, starred and has no date, and Rust 1.94 is unread and starred.
Only the after-unread state sets Show HN unread.

| State | What it shows | Renders |
|---|---|---|
| Main | The Tech folder selected, so rows show feed icons. List focused, a read starred row selected on the accent. The view shows that row's article. Starred and unstarred rows, read and unread, and one starred row with no date (the second). | `*-main-*` |
| Unfocused | The sidebar has the focus, so the selected list row is gray. | `*-unfocused-*` |
| After Mark as Unread | A static look. Show HN was read, and Mark as Unread sets it unread while it is open: the dot on its selected row, and each count one higher than in Main (Tech 55 to 56, Hacker News 41 to 42, Starred 2 to 3, total 118 to 119). The renders show the result, not the change. | `*-after-unread-*` |
| Feed, no icons | A feed (Hacker News) selected. The spec gives no icon and no icon gutter, so the dot gutter sits before the text. | `*-feed-*` |
| Narrow list | The narrowest sizes of the spec: sidebar 180, list 160, view 308 in a 650 pixel window. The folder is selected, so rows have icons. | `*-narrow-*` |
| Narrow list, scrollbar hover | The narrow list with the Fluent scrollbar drawn as it is while the pointer is on it (a 14 pixel track and a 6 pixel thumb, drawn from `scrollview.slint`, an approximation of the colors). | `*-narrow-bar-*` |
| Narrow list, no icons | The same widths with a feed selected. | `*-narrow-feed-*` |
| Wide window | A 1600 pixel window: the view is 1058 pixels, and its column is 680 pixels, centered. Shows where B's chip sits. | `*-wide-*` |
| Starred list | The Starred row selected, the list not focused (gray row, accent Starred row). The last row is unstarred and stays. The list shows icons, as for a folder. | `*-starred-*` |
| Starred list, list focused | The Starred row gray, the list row on the accent. | `*-starred-focused-*` |
| Several sources | The sidebar with source headers, Starred above the first one. | `*-sources-*` |
| Sidebars | Four sidebars: one source selected and focused, several sources and not selected with no count, selected with another pane focused, and no feeds with no count. | `*-sides-*` |
| Article view | The view in states: starred with a link, not starred, starred with a long title, no link and no date, and the narrowest view of the spec (290 pixels). Design C adds the pointer on the button. | `*-view-*` |
| Mix | B's gutter star, A's view line, B's tile row, in every state above. | `mix-*` |

What the mock leaves out or fills:

- It draws no toolbar and no list header buttons (Mark All Read, the filter).
- The view's meta line has no fixed height, as the app's date is a bare 12 pixel `Text`.
  In B the chip (22 pixels) and in C the button (28 pixels) make the line taller than the app's, so the space above the divider grows by 6 or 12 pixels.
  The mix and A keep the app's space.
- The sidebar counts are not summed: the "Local" header has no count and the other rows are off screen, so the 118 total does not equal the visible rows.
- In `mix-starred-*` the open article is Slint 1.20 in the mock.
  In the app a click on the Starred row opens the first unread article.
- The chevron is 14 pixels, as in `feed_list.slint`.
- A date in the view is the row's date, as the app computes it (`Dec 18, 2026` for Rust 1.94, which the list shows as "09:12").
- The filter is off in every render: the Tech folder shows read rows that are not open, which an unread-only folder list would hide by default.
- The body text is the same Rust filler under every title.
- In `mix-starred-*` the unstarred "Notes on SQLite" row is not the open article, so the spec drops it at the next use of the filter.
  The filter is unchanged in that render, so the row is still shown.
- In `*-sides-*` the text "No feeds yet. Use Add Feed or Import OPML." is left-aligned right under the Starred row, to show "below it".
  The app's `Placeholder` is centered over the rows area, so the coder keeps the Starred row clear of it.

States that the renders do not draw:

- The real pointer, and the pointer shape of design C's button.
- A row with no date in a narrow list: it needs less room than a dated row, so it is the easy case.
- Large text, right to left text.
  The rows keep the fixed 90 pixel height and the star is a fixed 14 pixels, so large text can crowd the top line and the star does not grow with it.
- A Starred count of three digits or more.
  It narrows the text of the Starred row by the width of its extra digits.
- The focus ring of C's button, and of any control: no render draws a focus ring.
- Loading and error states: the rules do not change them.
- Empty Starred list: the text "No starred articles." has no new look.
- The disabled items of the Article menu: the menu is standard.
- The remove dialog line "N starred articles go with it.": it is one more line of text in the existing dialog.

## Project habits and my verdict

| Habit | Where | Verdict |
|---|---|---|
| Secondary text is the text color at 70% alpha, and the selected row on the accent uses black or white | spec Appearance, `common.slint` | Kept. The star in the list takes the same color as the date beside it, so it needs no new color. |
| Icons are Lucide, copied into `ui/icons/lucide/` with the license, and tinted with `colorize` | toolbar, `feed_list.slint` | Kept. The star is Lucide `star`. `star-filled.svg` is a local variant (the same path with `fill="currentColor"`), not a Lucide file. The license allows a modified copy. The crate records no Lucide release for its other icons, so I name none. |
| The selection is the only focus mark of a pane | `known-gaps.md` | Kept. The Starred row uses the feed row's selection. |
| A row at rest has no extra marks except the unread dot | `article_list.slint` | Broken, on purpose: the star is a second mark. A and C put it in the top line, B in the dot gutter. |
| Feed icon tile (20 pixels, radius 5) before a feed name | `feed_list.slint` | Used by B for the Starred row. A and C do not use it. |
| Fixed colors for status (no amber star) | the theme rule | Kept. No design uses a gold star, because a fixed color needs its own contrast check in four cases, and the star reads by shape and text. |

Platform guidance for the star: the Apple HIG and Material both use a star icon for "favorite", an outline for off and a filled star for on.
The icon alone is not a name, so each design pairs the view's star with the word "Starred".
The Fluent style has no guide for this.

## Common to all three designs

- **The star:** Lucide `star`, filled, 14 pixels in the top line of A and C, 12 pixels in the gutter of B and in a text line.
- **Color of the star in the list:** the color of the secondary text of its row.
  That is the text color at 70% on the pane, the same on the gray row, and black or white on the accent row.
- **The row's accessible description** carries "Starred".
  The star image has no name of its own, so a screen reader does not say it twice.
- **Row height:** 90 pixels.
  The star adds no line.
- **Mark as Unread:** no mark, as the owner decided.
- **The title:** the link span of article-polish.
  The star is outside it in every design, so the rule "a click outside the glyphs does nothing" holds.
- **Starred row:** 32 pixels high, inset 6 pixels, radius 6, as a feed row.
  It has a count at the right while the count is above zero.
  It has no chevron.
  The selected look is the feed row's: the accent in the focused pane, the gray in another.
  It has no context menu: the row has no `ContextMenuArea`.
- **The view:** it has no feed name, as the spec says.
  Its meta line is the date, then the mark of the design.
  With no date, the line holds the mark alone, with no leading separator.
- **Starred list rows:** feed icon tiles, as for a folder.
  The header shows "Starred" and "2 unread".
- **Accessible role of the Starred row:** a list item, selectable, with the label "Starred" and the description "N unread".
  The `accessible-expandable` properties stay off.

### The contrast numbers

I sampled the pixels of the renders and computed WCAG ratios.
A pair is fine at 4.5:1 for text and 3:1 for a mark.

| Pair | light | dark |
|---|---|---|
| Star (secondary text) on the pane | 6.41 | 8.88 |
| Star (secondary text) on the gray row | 5.61 | 6.75 |
| Star (black or white) on the accent row | 6.31 | 11.67 |
| Text color on the pane (Starred text, button, chip text) | 17.01 | 17.04 |
| Starred row icon (text color) on the gray row | 12.95 | 11.90 |
| Star glyph (secondary text) on the tile of B and the mix, unselected (tile: text color at 12%) | 5.68 | 6.75 |
| The same on the gray selection (tile at 8%) | 5.18 | 5.55 |
| The same on the accent (black or white glyph on a tile of the selected-text color at 6%) | 5.57 | 10.32 |
| Chip border (B), text color at 55% on the pane | 3.89 | 5.98 |
| Chip text on the chip (B) | 13.84 | 12.63 |
| Button text on its hover fill (C) | 13.32 | 11.90 |

The light secondary-on-gray figure is 5.61 here.
The article-polish page gave 7.33 for secondary text on the gray, with another method.
Both pass 4.5:1.
The gray row against the pane stays at 1.31:1 light and 1.43:1 dark: the known gap, which no design changes.

## Design A: a quiet mark

The main idea: the star is a mark and only a mark, beside text that is already there.

- **List row:** a 14 pixel filled star in an 18 pixel slot at the right end of the top line, after the date.
  The slot takes its room from the feed name, which the spec already cuts first.
  The date is never clipped.
  Starred rows have the date 18 pixels further left, so the stars make one column at the right edge.
  When the row has no date, the star sits after the name and the 8 pixel gap, as in the second row of `a-main-*`.
- **Article view:** in the line under the title, after the date: "Dec 17, 2026 · ★ Starred", in secondary text, with one separator.
  With no date the line is "★ Starred" alone.
  The word is the name, so the mark does not rely on shape alone.
- **Starred row:** a filled Lucide `star`, 20 pixels, in the chevron column, with the text "Starred" at the column of the folder icons.
  It is filled, as the star of a starred article is, so one star means one thing.
  The row's text is regular weight, so it cannot pass for a source header, which is bold.
  A 1 pixel divider under the row sets it apart from the sources, with 4 pixels of space on each side.
  The divider and the 9 pixels of height it adds are a new rule beyond "one flat list", in A and C.
  Selected, the icon and text use the selected-row colors, as a folder icon does.

| Light | Dark |
|---|---|
| ![A main light](renders/a-main-light.png) | ![A main dark](renders/a-main-dark.png) |
| ![A unfocused light](renders/a-unfocused-light.png) | ![A unfocused dark](renders/a-unfocused-dark.png) |
| ![A starred light](renders/a-starred-light.png) | ![A starred dark](renders/a-starred-dark.png) |
| ![A starred focused light](renders/a-starred-focused-light.png) | ![A starred focused dark](renders/a-starred-focused-dark.png) |
| ![A sources light](renders/a-sources-light.png) | ![A sources dark](renders/a-sources-dark.png) |
| ![A after unread light](renders/a-after-unread-light.png) | ![A after unread dark](renders/a-after-unread-dark.png) |
| ![A feed light](renders/a-feed-light.png) | ![A feed dark](renders/a-feed-dark.png) |
| ![A narrow light](renders/a-narrow-light.png) | ![A narrow dark](renders/a-narrow-dark.png) |
| ![A narrow bar light](renders/a-narrow-bar-light.png) | ![A narrow bar dark](renders/a-narrow-bar-dark.png) |
| ![A narrow feed light](renders/a-narrow-feed-light.png) | ![A narrow feed dark](renders/a-narrow-feed-dark.png) |
| ![A wide light](renders/a-wide-light.png) | ![A wide dark](renders/a-wide-dark.png) |
| ![A sides light](renders/a-sides-light.png) | ![A sides dark](renders/a-sides-dark.png) |
| ![A view light](renders/a-view-light.png) | ![A view dark](renders/a-view-dark.png) |

Weigh it:

- **Readability:** the star sits where the eye already reads the date.
  The word "Starred" in the view is plain text at 12 pixels, 6.41:1 and 8.88:1.
  With no date it stands alone as "★ Starred".
  Weak point: the star in the view is small and quiet, so it is easy to miss at a first look.
- **Usability:** no new step.
  The Article menu and S are the only way to star, as the owner decided.
  The view shows a state only: the user cannot learn from it how to star.
- **Discoverability:** the mark does not teach the control.
  The menu item and its key are the visible way.
- **Themes:** both drawn, all pairs pass.
- **Accessibility:** the view has the text "Starred" as its name, so the rule is met by text.
  The list star has no own name, and the row description says "Starred".
- **Platform:** a star icon in the row is the usual mark for a favorite in the Apple and Material lists.
- **Maintainability:** one `Image` in the row, one `HorizontalLayout` in the meta line, and the same `Image` in the sidebar row.
  No custom control.
- **The date moves under the user's eyes.**
  When the user presses S on the open row, its date moves 18 pixels left, at the moment of the action.
  B has no shift.
- **Narrow list, with icons:** the numbers are measured in `slint-viewer` at 12 pixels, Fluent.
  "Dec 17, 2026" is 68 pixels wide, "09:12" is 31, and the star slot is 18.
  The text column of a row with icons is the list width less 94 pixels (6 left, 20 gutter, 56 icon, 12 right padding from the row edge).
  At the minimum list width of 160 it is 66 pixels, so the date alone is 2 pixels wider than the column, and ends 10 pixels from the pane edge.
  The feed name has no room.
  The star needs 86 pixels (68 and 18), so it hangs 20 pixels out of the column: 14 pixels outside the selected rectangle and 8 pixels past the pane edge, so 8 of its 14 pixels are lost.
  The date is never clipped.
  `a-narrow-*` shows it: on an unselected row the star is a stray glyph on the splitter, and on the selected row the white (or black) star is on the pane color and is not visible.
  So the spec rule "a starred article shows a star in its row" fails at this width.
  The star fits only from a list width of 180 pixels, for a row with a date.
  A row with a time fits at any width: 49 pixels need a list of 143.
  The feed name needs 22 more pixels, so it returns at 202 pixels for a dated starred row, and at 184 for a dated unstarred row.
  With a feed selected there is no icon, the column is the list width less 38 pixels, and the star fits at 160 (`a-narrow-feed-*`, name cut to "Hac…").
  The rule for A and C is that the star takes its room from the feed name, which can fall to nothing, and the date is never clipped.
  I drew no rule for a list under 180 pixels with icons.
  The owner would have to choose one: hide the star there (the row's description still says "Starred"), or give the row more room.
  Neither is drawn, so as drawn A and C have no rule for that width.
- **The scrollbar on hover, at 160:** `a-narrow-bar-*` draws the Fluent track.
  It covers the last 4 pixels of a date and the hanging star.
  The date ends 10 pixels from the pane edge and the track is 14 pixels wide.
  The same track covers the last 2 pixels of a time or a date at a normal width (row padding 12), which the article-polish page noted for the row.
- **Weight in the sidebar:** the 20 pixel solid star of the Starred row is the heaviest mark in the sidebar.
  The folder icons are outlines and the feed icons are small tiles.
  B's tile is lighter: a 14 pixel star on a faint tile.
- **The mark does not teach the control:** the star in the row and in the view shows the state only.
  It does not tell the user that S or the Star item does it.
  The owner weighs that, because the owner ruled out a button.
- **Largest weakness:** the date moves 18 pixels in starred rows and when S is pressed, the star has no room in a list under 180 pixels with icons and a dated row, and the star in the view is small.

## Design B: a gutter star and a chip

The main idea: put the star where the row's other state mark lives, and give the view a visible badge.

- **List row:** a 12 pixel filled star in the dot gutter, under the unread dot, in the existing 20 pixel gutter.
  The star has 4 pixels on each side, so it is 4 pixels from the rounded edge of the selected rectangle and 4 pixels from the icon or the text.
  The gutter, the icon and the dot do not change, as the milestone 4 rule says ("The sizes of the icon, the gutter and the dot do not change").
  The top line is as it is without a star, so no date moves and the star does not depend on the date or the list width.
  A starred read row has the star alone in the gutter, and a starred unread row has the dot above the star.
  With a feed selected there is no icon, and the star is 4 pixels before the text (`b-feed-*`).
- **Article view:** a "Starred" chip at the right end of the line under the title, about 72 pixels wide and 22 high.
  It is a pill with a star and the word, a 10% fill, and a border of the text color at 55%.
  It is at the right edge of the 680 pixel column, so in a view wider than 712 pixels it is not at the pane's right edge.
  With no date the chip stands alone at the right.
- **Starred row:** the Lucide star in a 20 pixel tile (radius 5), with the alphas of `SiteIcon`: the text color at 12%, 8% on a gray selection, and the selected-text color at 6% on the accent.
  The glyph is the secondary text color, or the selected-text color on the accent, as the `SiteIcon` glyph is.
  The tile and the text sit in the columns of a top-level folder: the tile at 36 pixels, the text at 60 pixels.
  In a list with source headers, the tile is under the source header text column (36).
  These offsets are a rule of B and the mix.
  An unselected Starred tile looks like a feed with no icon (the `rss` fallback tile), and only the glyph differs.
  That fits "acts as a feed row", and it also means the row is less distinct from feeds than A's bare star.
  No divider: 8 pixels of space set it apart.
  The tile makes it look like a feed, which fits "acts as a feed row".

| Light | Dark |
|---|---|
| ![B main light](renders/b-main-light.png) | ![B main dark](renders/b-main-dark.png) |
| ![B unfocused light](renders/b-unfocused-light.png) | ![B unfocused dark](renders/b-unfocused-dark.png) |
| ![B starred light](renders/b-starred-light.png) | ![B starred dark](renders/b-starred-dark.png) |
| ![B starred focused light](renders/b-starred-focused-light.png) | ![B starred focused dark](renders/b-starred-focused-dark.png) |
| ![B sources light](renders/b-sources-light.png) | ![B sources dark](renders/b-sources-dark.png) |
| ![B after unread light](renders/b-after-unread-light.png) | ![B after unread dark](renders/b-after-unread-dark.png) |
| ![B feed light](renders/b-feed-light.png) | ![B feed dark](renders/b-feed-dark.png) |
| ![B narrow light](renders/b-narrow-light.png) | ![B narrow dark](renders/b-narrow-dark.png) |
| ![B narrow bar light](renders/b-narrow-bar-light.png) | ![B narrow bar dark](renders/b-narrow-bar-dark.png) |
| ![B narrow feed light](renders/b-narrow-feed-light.png) | ![B narrow feed dark](renders/b-narrow-feed-dark.png) |
| ![B wide light](renders/b-wide-light.png) | ![B wide dark](renders/b-wide-dark.png) |
| ![B sides light](renders/b-sides-light.png) | ![B sides dark](renders/b-sides-dark.png) |
| ![B view light](renders/b-view-light.png) | ![B view dark](renders/b-view-dark.png) |

Weigh it:

- **Readability:** the chip is the clearest first look of the three views, up to a view of about 700 pixels, where it sits close to the date.
  In a wide view the chip is at the column's right edge and far from the date (about 600 pixels in `b-wide-*`), so the claim holds only at normal widths.
  The gutter star is at the row's left edge, and it is a small mark in the margin.
  The row's text keeps its full width.
- **Usability:** no new step, as in A.
- **Discoverability:** the same as A: the mark does not teach the control.
- **Themes:** both drawn.
  The weakest tile pair is the glyph on the gray selection, 5.18:1 in light.
  Every tile pair passes 4.5:1.
- **Accessibility:** the chip text is the name.
  The chip is not a control, so it has no role of a button.
  The chip border is 3.89:1 and 5.98:1.
- **Platform:** the chip is a custom form, and it looks like a Fluent tag.
  The tile follows the feed icon's.
- **Maintainability:** the chip and the tile are two small custom `Rectangle` blocks.
  The standard alternative for the chip is plain text, which is design A.
- **The dropped 24 pixel gutter:** an earlier B widened the gutter to 24 pixels, so the star could be 14 pixels wide.
  It breaks the milestone 4 rule on the gutter size and the 20 pixel gutter of the Feed icons record.
  It narrows the text column by 4 pixels, to 62 pixels at a list of 160, where titles break inside a word and the date ends 6 pixels into the padding, at the edge of the selection, where the Fluent bar covers it on hover.
  So B is now the 12 pixel star in the 20 pixel gutter.
  The cost is a smaller star (12 pixels), which is the smallest list star of the three.
- **The chip when there is no room:** the meta line does not wrap and the chip does not shrink.
  The narrowest view is 290 pixels, so the line has 258 pixels: the date (68) and the chip (about 72) leave more than 100 pixels free (`b-view-*`).
  They would meet only on a line under about 150 pixels.
- **The mark does not teach the control:** as in A, it shows the state, not that S or the Star item does it.
- **Largest weakness:** in the gutter the star sits next to the dot, and two small marks stacked in a 20 pixel column are easy to confuse at a glance.
  The star shows only on the left edge of a row, and it is the only mark there on a read row.
  At 12 pixels it is the smallest list star of the three.

## Design C: a star button (outside the owner's decision 2)

The main idea: the star in the view is also a control.
The owner decided that Star has no toolbar button and no header button.
The button is a header button for Star, so this design is outside that decision.
The owner can choose it only by changing the decision.
It stays here as the record of what was weighed.

To be built, it would need these rules:

- the place of the button, and that it has no place when no article is open;
- a Tab stop or not, and its place in the Tab order;
- the role button, the checked state, and the accessible label "Star", which stays the same, so the state is said once by the checked property (the visible word changes from "Star" to "Starred");
- that a click on it does not change the focused pane or the selection, as S does not;
- that S, U and the menu stay the same, and a change to the spec line that says the window has no button for them.

- **List row:** as A, a star after the date, with A's narrow-list limits.
- **Article view:** a button at the right end of the line under the title, with the star icon and a word, at the right edge of the 680 pixel column.
  Not starred: an outline star and "Star".
  Starred: a filled star and "Starred".
  Hover shows a 12% fill.
  The button is always there while an article is open, so the layout does not shift.
  It is a toggle button: the same action as the Star item.
- **Starred row:** as in A, a filled star icon and regular text, with a divider under it.
  A text-only row in a heavier weight read as a source header in `c-sources-*`, so the text-only look is dropped.

| Light | Dark |
|---|---|
| ![C main light](renders/c-main-light.png) | ![C main dark](renders/c-main-dark.png) |
| ![C unfocused light](renders/c-unfocused-light.png) | ![C unfocused dark](renders/c-unfocused-dark.png) |
| ![C starred light](renders/c-starred-light.png) | ![C starred dark](renders/c-starred-dark.png) |
| ![C starred focused light](renders/c-starred-focused-light.png) | ![C starred focused dark](renders/c-starred-focused-dark.png) |
| ![C sources light](renders/c-sources-light.png) | ![C sources dark](renders/c-sources-dark.png) |
| ![C after unread light](renders/c-after-unread-light.png) | ![C after unread dark](renders/c-after-unread-dark.png) |
| ![C feed light](renders/c-feed-light.png) | ![C feed dark](renders/c-feed-dark.png) |
| ![C narrow light](renders/c-narrow-light.png) | ![C narrow dark](renders/c-narrow-dark.png) |
| ![C narrow bar light](renders/c-narrow-bar-light.png) | ![C narrow bar dark](renders/c-narrow-bar-dark.png) |
| ![C narrow feed light](renders/c-narrow-feed-light.png) | ![C narrow feed dark](renders/c-narrow-feed-dark.png) |
| ![C wide light](renders/c-wide-light.png) | ![C wide dark](renders/c-wide-dark.png) |
| ![C sides light](renders/c-sides-light.png) | ![C sides dark](renders/c-sides-dark.png) |
| ![C view light](renders/c-view-light.png) | ![C view dark](renders/c-view-dark.png) |

Weigh it:

- **Readability:** the label says the state in words, and there is always a mark in that place.
- **Usability:** one click stars an article, and a click is faster than the menu.
  This holds only if the owner changes decision 2.
  The click is outside the title's click area, so the title rule holds.
- **Discoverability:** the best of the three: the button shows how to star, even for an unstarred article.
  This also holds only if the owner changes decision 2.
- **Themes:** both drawn, all pairs pass.
- **Accessibility:** the button needs a role (button), a checked state, and the label "Star", which stays the same, so a screen reader does not hear the state twice.
  Its focus ring is not drawn.
  The visible word changes from "Star" to "Starred" while the accessible label stays "Star".
  That passes WCAG 2.5.3 (label in name), because the label is inside the visible word.
  The button is 28 pixels high, and the width is more than 24 pixels, so it meets WCAG 2.5.8.
  It is not a Tab stop unless the spec says so, and the owner's rules about the focus order do not cover it.
- **Platform:** a star toggle is standard.
  It breaks the owner's decision 2, and it adds a click target to an area that has none.
- **Maintainability:** a custom button with hover, or the std `Button` with `icon` and `checkable`, which has a fill and a 32 pixel height.
  The std button looks heavier than the mock.
  A new control also needs window tests for the click, the focus and the checked state.
- **Largest weakness:** it is outside the owner's decision 2, and it is a new control.
  A click on it must not take the keyboard focus from the focused pane, or must set a rule for it.

## Comparison

| Priority | A quiet mark | B gutter star and chip | C star button (outside decision 2) | Mix |
|---|---|---|---|---|
| Readability | good, small view mark | best view mark at normal widths | good | good, small view mark |
| Usability | menu and S only | menu and S only | one click, if decision 2 changes | menu and S only |
| Discoverability | menu only | menu only | best, if decision 2 changes | menu only |
| Light and dark | pass | pass | pass | pass |
| Weakest contrast pair | star on the gray row, 5.61:1 light | tile glyph on the gray selection, 5.18:1 light | as A | tile glyph on the gray selection, 5.18:1 light |
| Accessibility | text name in the view, the row description in the list | text name in the view, the row description in the list | control needs role, state, focus ring | text name in the view, the row description in the list |
| Platform | standard mark | custom chip and tile | standard toggle, breaks decision 2 | custom tile only, and a view line of four elements |
| Maintainability | the top-line room rule and its tests change | two small custom blocks | custom control, new tests | one small custom block, and a view line split into four elements (separator, image, "Starred" text, date) |
| Date moves on S | yes, 18 pixels | no | yes, 18 pixels | no |
| List mark selectable as drawn | **no**, see the next row | yes | **no**, as A | yes |
| List star at 160 pixels, icons, dated row | **lost**: cut at the border, invisible when selected, no rule drawn | kept | **lost**, as A | kept |
| Scrollbar hover at 160 | covers the star and 4 pixels of the date | covers 4 pixels of the date | as A | covers 4 pixels of the date |
| Extra rules beyond "one flat list" | the divider and 9 pixels under the Starred row | 8 pixels of space under the Starred row | as A | 8 pixels of space under the Starred row |
| New rules | 4: the star slot and the name's room, a rule for lists under 180 pixels (not drawn), the view line, the Starred row | 3: the gutter star, the chip, the tile row | A's list rules, plus a control and its focus rules | 3: the gutter star, the view line, the tile row |

The three parts are independent.
The list mark (top line or gutter), the view mark (text, chip or button) and the sidebar row (icon, tile or text) can be mixed.
The sidebar styles do not depend on the others.
C's sidebar row is A's.
The mix has no wider gutter, so it breaks no milestone 4 rule.

## Mixes

The owner can mix the parts.
These mixes do not need a control:

- **A's list mark with B's chip:** the star after the date, and the chip in the view.
  Rules: the star slot and the name's room, the narrow rule, and the chip.
- **B's gutter star with A's view line, and B's tile row (drawn in every state, `mix-*`):** a 12 pixel star under the dot, "Dec 17, 2026 · ★ Starred" in the view, and the tile in the sidebar.
  Rules: the gutter star, the view line (with its no-date form), and the tile row.
  It has no custom block except the tile, which is a rectangle with the star in it.
  The date never moves, the star has room at every width, and the view needs no chip.
  It keeps the 20 pixel gutter.
- **Any list mark with B's tile for the Starred row:** the sidebar row does not change the rest.
  The tile is lighter than A's solid star.

The mix in every state:

| Light | Dark |
|---|---|
| ![mix main light](renders/mix-main-light.png) | ![mix main dark](renders/mix-main-dark.png) |
| ![mix unfocused light](renders/mix-unfocused-light.png) | ![mix unfocused dark](renders/mix-unfocused-dark.png) |
| ![mix after-unread light](renders/mix-after-unread-light.png) | ![mix after-unread dark](renders/mix-after-unread-dark.png) |
| ![mix starred light](renders/mix-starred-light.png) | ![mix starred dark](renders/mix-starred-dark.png) |
| ![mix starred-focused light](renders/mix-starred-focused-light.png) | ![mix starred-focused dark](renders/mix-starred-focused-dark.png) |
| ![mix sources light](renders/mix-sources-light.png) | ![mix sources dark](renders/mix-sources-dark.png) |
| ![mix feed light](renders/mix-feed-light.png) | ![mix feed dark](renders/mix-feed-dark.png) |
| ![mix narrow light](renders/mix-narrow-light.png) | ![mix narrow dark](renders/mix-narrow-dark.png) |
| ![mix narrow-bar light](renders/mix-narrow-bar-light.png) | ![mix narrow-bar dark](renders/mix-narrow-bar-dark.png) |
| ![mix narrow-feed light](renders/mix-narrow-feed-light.png) | ![mix narrow-feed dark](renders/mix-narrow-feed-dark.png) |
| ![mix wide light](renders/mix-wide-light.png) | ![mix wide dark](renders/mix-wide-dark.png) |
| ![mix sides light](renders/mix-sides-light.png) | ![mix sides dark](renders/mix-sides-dark.png) |
| ![mix view light](renders/mix-view-light.png) | ![mix view dark](renders/mix-view-dark.png) |

## The Starred row in a long sidebar

The sidebar is one `ListView` of 32 pixel rows (`feed_list.slint`).
In the Slint checkout (`internal/core/model/repeater.rs`, `cached_item_height`), the `ListView` measures the rows it shows and estimates the content height from their average height.
So a taller first row works, but the scroll estimate and `ensure-row-visible` are then approximate.
The owner chooses one of two ways, with the design.
`mix-long-side-light.png` draws three states for the mix, with the Starred row selected in all of them (light only):
(a) in the list, not scrolled, with the row at the top; (a) in the list, scrolled, so the row is gone; and (b) pinned above the list, with the list scrolled behind it.

- **(a) In the list:** the Starred row is a 32 pixel row of the list, with no gap or with the gap inside it.
  It scrolls away with the list, so it is not always in view, and its selection is not visible when scrolled.
  The scroll estimate stays as it is if the row is 32 pixels, and is a little off with a taller row.
  The mix's other renders draw an 8 pixel space under the row, which (a) drops.
- **(b) Pinned above the list:** the row sits outside the `ListView`, above it, and is always in view.
  It is still the first row for J, K and the arrows, which a coder must wire by hand, because the arrows step on the list's rows.
  The accessibility cost: `feed_list.slint` sets `accessible-item-count: root.items.length` on the `ListView` and `accessible-item-index: index` on each row.
  A pinned row outside the list has no valid index, and the count is off by one, unless the app adds it to that math.
  The spec says the row is selectable for accessibility and reports its selected state, so the app must add it.

**Recommendation: (a).**
It keeps one list, so the arrows, J and K, the accessible index and count, and `ensure-row-visible` work as they do for every other row, with no new wiring.
Selecting the row by key scrolls it into view.
Its cost is that the row can scroll out of view, and then the selection mark is not visible, as for any other selected row.
(b) is the choice only if the owner wants the row always in view, and accepts the wiring and the accessibility math.

![Long sidebar, three states](renders/mix-long-side-light.png)

## Interactions that are not visible

| Interaction | Visible way |
|---|---|
| S and U | The Article menu items Star and Mark as Unread, which show the keys |
| Star in design C | The Article menu item and S |
| Hover fill on the button (C) | The button is drawn at rest, with its word |
| Mark as Unread | The Article menu item. There is no mark to see, as the owner decided. |

No design uses a gesture, a long press, or a control that shows only on hover.

## New rules

The spec does not give these.
If the owner chooses the design, the spec needs a line for each.

- **A and the mix (the view line):** the view line has four elements: the date, the separator " · ", the star image and the text "Starred".
  The separator and the star image take `accessible-role: none`, and the "Starred" text carries the name.
  With no date the separator and the date are absent.
- **A, B, C:** the star is a Lucide `star` icon, so the crate needs a new `star.svg`, and a `star-filled.svg`, a local variant with the fill.
- **A:** the star slot in the top line, so the date of a starred row moves 18 pixels left.
  The feed name yields to it, and the date is never clipped.
  Below a list width of 180 pixels with icons, a dated row has no room, and the star hangs out or is hidden.
  The view line is "Dec 17, 2026 · ★ Starred", and "★ Starred" alone with no date.
  It changes the Article list line "The room for the feed name is the width of the top line, less the time and an 8 pixel gap."
- **B:** a 12 pixel star in the 20 pixel gutter, under the dot, and the chip in the view, at the right edge of the column, alone with no date.
  The Starred row has a tile.
  No gutter size changes.
- **C (outside decision 2):** a button in the article view that toggles Star.
  It needs: its place, its role and label, its checked state, whether it is a Tab stop, and that a click on it keeps the focused pane.
  It also changes the spec line that says the window has no button for Star.
- **A, B, C:** the Starred row has a filled star icon in A and C, and a star on a tile in B.
  The set-apart is a divider and 9 pixels of height in A and C, and 8 pixels of space in B.
  The divider and the space are rules beyond "one flat list".
  The row's text is regular weight, so it differs from the bold source headers.

## Risks

- **The Lucide path:** I wrote the `star` path in `icons/star.svg` from memory of Lucide.
  The worktree has no Lucide `star.svg` to copy.
  The coder must copy the file from the same Lucide release as the other icons, with its license.
  The filled file is the same path with `fill="currentColor"`.
- **The filled star in `colorize`:** the render shows it works in `slint-viewer`.
  The `colorize` of an SVG with a fill is not tested in the app.
- **The gray row:** the gap of 1.31:1 and 1.43:1 against the pane stays, as in `docs/known-gaps.md`.
- **The Fluent scrollbar and A, C:** the star ends 18 pixels from the pane edge, and the bar's track is 14 pixels wide, so there is no overlap on hover at a normal width.
  I did not draw the hover.
- **Text widths:** I measured them in `slint-viewer` with the Fluent font.
  The app's font can differ by a few pixels.
- **Dot and star in the mix:** on a selected unread row the dot and the gutter star are 7 pixels apart in the same color (`mix-after-unread-dark.png`).
  This is a risk of B and of the mix, not of B alone.
- **The hover scrollbar and the date:** in `*-narrow-bar-*` the track clips the end of the date in B and the mix too.
  It does so today after milestone 4, with padding 12 and the date overflow, so it is known and not new.
- **Real look:** the window tests read the element tree, not pixels.
  The owner checks the look in the app.
- **Screen reader:** accessible names reach no assistive technology while AccessKit is off (`docs/known-gaps.md`).
- **Scope:** the screens do not grow past the rules, except design C, which adds a control.
  The step-back check gives Proceed for A, B and the mix, and Flag for C: it breaks the owner's decision 2 and adds a click target and a focus rule that the spec leaves out.
  The cheaper option for C is the plain text of A.

## Files

- `common.slint`: the shared mock.
  It holds the sidebar, the list, the view and the window states.
- `design_a.slint`, `design_b.slint`, `design_c.slint`, `design_mix.slint`: one design each, with its states as exported components.
- `icons/`: the Lucide `star` and its filled form, and the chevron and folder icons the mock reuses, with the Lucide license.
- `render.sh`: renders every state in both themes with `slint-viewer`, built in `/Users/Shared/Developer/slint`.
- `renders/`: the screenshots.
  `mix-long-side-light.png` is the long sidebar, in light only.

## Recommendation

The mix: B's 12 pixel gutter star in the list, A's view line, and B's tile for the Starred row.
It is the only list mark that keeps the star at every width the window allows, it keeps the date still, and it adds no chip, no control and no gutter change.
Its costs are the smallest list star (12 pixels), a tile block that looks like a feed with no icon, and a view line of four elements.
The weakest contrast pair is 5.18:1, the tile glyph on the gray selection in light.
A and C lose the list star below 180 pixels with icons, and have no drawn rule for it.
B alone adds the chip, which is the boldest view mark at normal widths.
Design C is outside the owner's decision 2, so I do not recommend it.

## Chosen

The owner chose the parts below.
No single render shows this combination.
The designs and the mix stay in this page as the record of what was weighed.

1. **List mark: A's star after the date.**
   Renders: `a-main-*`, `a-feed-*`, `a-starred-*`, `a-narrow-*`.
   The star is a 14 pixel filled Lucide `star` in an 18 pixel slot at the right end of the top line, and the date is never clipped.
   The owner raised the minimum width of the article list from 160 to 180 pixels, so the star fits at every width.
   The minimum width of the window grows by 20 pixels.
   The rule "below 180 pixels with icons" no longer applies.
   In `a-narrow-*` the list is 160 pixels, so that render shows the width that is now ruled out.
2. **View mark: C's Star button.**
   Renders: `c-view-*`, `c-main-*`.
   The owner changed decision 2 for Star only: the article view has a Star button, and Mark as Unread still has no button.
   The button follows the header button rules: it is a Tab stop after the filter button, it has the same focus mark, and a click on it keeps the focused pane.
   Its accessible label is "Star", with a checked state.
   The visible word is "Star" when the article is not starred and "Starred" when it is, as drawn.
   The focus ring is not drawn in any render.
3. **Sidebar row: B's star on a tile.**
   Renders: `b-sides-*`, `b-starred-*`, `mix-sides-*`.
   The tile uses the `SiteIcon` alphas: the text color at 12%, 8% on a gray selection, and the selected-text color at 6% on the accent.
   The text is regular weight, and the tile and the text sit in the columns of a top-level folder (36 and 60 pixels).
4. **Placement: (a), in the list.**
   Render: `mix-long-side-light.png`, the (a) columns.
   The Starred row is a 32 pixel row of the sidebar list, with no gap under it, and it scrolls with the list.
   The 8 pixel space that the tile renders draw under the row is dropped.

The list mark and the view mark are A's and C's.
So the sidebar's divider of A and C is not chosen, and the row has no divider.
