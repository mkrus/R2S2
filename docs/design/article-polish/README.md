# Article polish: designs

## Request

The owner's words in issue #8:
"The one in the tree has rounded corners, make the item selection look the same."
Issue #6 asks that the title of the article view open the article's link in the browser.
The rules leave two looks to this stage: the selected row of the article list, and the title of the article view as a link.

This page weighs three designs.
It does not choose one.
The owner chooses.

## Rules it covers

All rules are in `docs/spec/main-window.md`, under "Planned".

- Selected row: a rounded rectangle, radius 6 pixels, inset 6 pixels from the left and right pane edges.
  The row stays 90 pixels high.
  The focused (accent) and unfocused (gray) fills and the selected-row text colors do not change.
  The height of the rectangle, the gap between rows, the dividers, the inner padding and the room for the scrollbar are open.
- Title as a link: while the article has a link, the title is a button that runs Open in Browser, with the title as its label.
  With no link, it is plain text with no link look.
  It is not a Tab stop, so it needs no focus ring.
  The look is open.
  The spec does not require a hover look, a pressed look or a pointer shape.
  They are design choices.
- Rules with no look: Right Arrow from the sidebar, O and Return, the O key in the Article menu, and the link check of Open in Browser.
  The designs do not draw them.
- Not drawn: star, mark as unread, drag and drop, any change to the sidebar's look, and a new toolbar button.

## States

All renders are in `renders/`, in light and dark.
The app builds with the Fluent style on every platform, macOS included, because no `SLINT_STYLE` is set (`docs/known-gaps.md`).
The Fluent renders are therefore the look of the app.
The `cupertino` renders show the look only for a build with `SLINT_STYLE=cupertino`.
The window is 1000 by 560 pixels, with a mock sidebar at the left as the reference for the tree's selected row.

| State | What it shows | Renders |
|---|---|---|
| Main | List focused, third row selected on the accent, title with a link | `*-main-*` |
| Unfocused | Sidebar focused, so the selected row of the list is gray | `*-unfocused-*` |
| Scrolled | The list scrolled down, with the scrollbar next to the rows | `*-scrolled-*` |
| Narrow | A 230 pixel list in a 760 pixel window | `*-narrow-*` |
| No link | The article has no link: the title is plain text | `*-nolink-*` |
| Long title | A title that wraps to three lines in the view | `*-longtitle-*` |
| Title states | Rest, hover, pressed and no link, stacked | `*-titles-*`, `*-titles-long-*` |
| Mix | The mix (A's row, C's title without the pill): main, long title, title states, narrow, unfocused, scrolled, no link | `mix-*` |
| Link option | A's row, the title as a link span: main, long title, title states | `link-*` |
| Cupertino build | Main window and title states, for a build with `SLINT_STYLE=cupertino` only | `*-cupertino-main-*`, `*-cupertino-titles-*` |

States that the renders do not draw:

- The real pointer, so the pointer shape is stated in the text.
- The current look (full-width square fill with dividers).
  The owner's screenshot in issue #8 shows it.
- Empty list and loading: the rules do not change them.
- Right to left text and large text.
  The row keeps the 90 pixel height, as today, so large text changes nothing new here.

In the narrow render, the feed name runs into the date in a few rows.
That is a flaw of the mock, which has no name elision.
The app elides the name already.

## Project habits and my verdict

| Habit | Where | Verdict |
|---|---|---|
| The sidebar's selected row: 6 pixel inset, radius 6, 1 pixel above and below, no dividers | `feed_list.slint` | Kept. The owner asks for it. It passes: the gray and accent come from the theme, and the row is a plain `Rectangle`. |
| A 1 pixel divider at the bottom of each article row, full width | `article_list.slint` | Open. A and B drop it, C keeps it, inset. A divider next to a rounded selection looks wrong, so each design handles it. |
| The selection is the only focus mark of a pane | `known-gaps.md` | Kept. It is a known gap (no focus mark with no selected row). No design changes it. |
| Body links in the accent mixed 70% with the text color | `article_view.slint` | Kept in A and C for the title, so the two links look alike. B breaks it on purpose, to give a different cue. |
| A hover-only control | none today | Avoided. Only A makes hover the way to see the underline, and A's title look fails WCAG 1.4.1 for that reason (see Design A). |

The platform guides name no pattern for a clickable heading.
Material and the Apple HIG both show a link as colored or underlined text.
The HIG says a link must not rely on color alone.
WCAG 1.4.1 says the same.
Two designs (B, C) draw the underline at rest for that reason.
A pointing-hand cursor on a link is the web habit, and Slint has `mouse-cursor: pointer`.
Slint's `Text` has no underline property.
The title is a `StyledText` instead, with the `<u>` tag, so the underline follows each line of a wrapped title.
The title text goes in as an interpolation of `@markdown`, which escapes it, so a title with `*`, `<` or `[` shows as written.
The `<u>` underline takes the text color, so it is in the link color in every state.

## Common to all three designs

- **Fill colors:** unchanged.
  Focused is the accent.
  Unfocused is the text color at 12% over the pane.
  Selected text is black or white by the accent's lightness.
- **Radius and inset:** 6 pixels and 6 pixels, as the sidebar.
  The sidebar rectangle is 30 pixels high in a 32 pixel row, so it leaves 1 pixel above and below.
- **Row height:** 90 pixels.
  The content (top line, title, summary) is the same size, 66 pixels.
- **Scrollbar:** the Fluent scrollbar is a thin line at the right edge, and it grows on hover (see "The Fluent scrollbar").
  The Cupertino scrollbar (a build with `SLINT_STYLE=cupertino` only) is about 8 pixels wide and overlays the right edge.
- **Title pointer:** a pointing hand while the article has a link, the normal arrow with none.
- **Title size and weight:** 20 pixels, bold, as today.
  A title is large text in WCAG terms (bold, over 18.66 pixels), so it needs 3:1.
  The numbers below are all above 4.5:1 anyway, so the title also passes as normal text.
- **Title hit area:** the text width for a title on one line, and the full width of the column for a wrapped title.
  The height is the whole title block, at least 24 pixels per line.
  That meets WCAG 2.5.8 (24 pixels).
  The area is a `TouchArea` over the `StyledText`, so `StyledText` does not change it.
  A click on a wrapped title's blank space, right of a short last line, opens the link.
  The hover pill of C covers the same area, so it shows what is clickable.
  The mix has no pill.
  On a wrapped title, a click in the blank space right of a short last line opens the link with no visible target.
  This is a cost of the mix.
  A title on one line has no blank area.
  The mock sets the width from `StyledText.preferred-width`.
- **What `StyledText` costs:** the title is never a Tab stop and never takes the keyboard focus.
  In `internal/core/items/text.rs` of the Slint checkout, the `focus_event` of `StyledText` accepts `FocusIn` only when `selectable()` is true and the reason is not Tab navigation.
  Otherwise it returns `FocusIgnored`.
  `selectable` is false by default, and the title does not set it.
  The focus gap in `docs/known-gaps.md` comes from the body text, which sets `selectable: true` in `article_view.slint`.
  The `TouchArea` over the title is still code, so the code step tests that a click on the title does not move or drop the keyboard focus.
  `StyledText` also underlines the space at the end of each wrapped line.
  The stub is visible (see `link-longtitle-light` and `mix-titles-long-*`), and it looks like a rendering fault.
  It is the same in B, C and the mix.
- **A link that fails the check:** the title is a button for any article with a link.
  If the link is not http, https or mailto, the title looks and acts like a button and a click does nothing (decision 4).
  This is a known cost of that decision.
  No design adds a look for it, because the spec gives no reason text.
- **A screen reader:** the title has the button role and its text as the label while the article has a link.
  With no link, it is plain text.
  This is a rule, not a look.
  Accessible names reach no assistive technology while AccessKit is off, as `docs/known-gaps.md` says.
- **Visible way to Open in Browser:** the toolbar button and the Article menu item stay.
  The title click is the third way.
  No design makes the title the only way.

### The Fluent scrollbar

I read `internal/compiler/widgets/fluent/scrollview.slint` in the Slint checkout.
The article list uses the std `ListView`, which inherits `ScrollView` (`internal/compiler/widgets/common/listview.slint`), so it has this bar.
The vertical bar is 14 pixels wide at the right edge of the list.
The thumb is 2 pixels wide at rest, 4 pixels from the edge, so it covers the 6 to 4 pixels from the edge.
While the pointer is on the bar, the thumb grows to 6 pixels, covering the 10 to 4 pixels from the edge, and the bar shows a tinted 14 pixel track.
So in A and the mix, the 6 pixel margin holds at rest.
On hover, the thumb covers the right 4 pixels of the rectangle, the track tints the right 8 pixels, and the track touches the last 2 pixels of the date text (the row padding is 12 pixels).
The overlap lasts while the pointer is on the bar, and the same bar overlaps the full-width rows today.
The hover state is not drawn in the renders.
B's 10 pixel strip clears the 14 pixel bar in every state.

### The contrast numbers

I sampled the pixels of a swatch render, so the numbers are the style's real colors.
The title and the selected row use these pairs.

| Pair | fluent light | fluent dark | cupertino light | cupertino dark |
|---|---|---|---|---|
| Text on the pane | 17.01 | 17.04 | 14.93 | 13.56 |
| Selected text on the accent | 6.31 | 11.67 | 5.02 | 5.02 |
| Accent against the pane | 6.04 | 9.47 | 4.41 | 3.01 |
| Gray (unfocused) against the pane | 1.31 | 1.43 | 1.26 | 1.42 |
| Text on the gray | 12.95 | 11.90 | 11.82 | 9.57 |
| Secondary text on the gray | 7.33 | 6.68 | 5.34 | 5.53 |
| Link color (70% accent) on the pane | 8.54 | 11.25 | 6.49 | 4.97 |

The gray of an unfocused selected row stays 1.26:1 to 1.43:1 against the pane in every design.
That is the known gap in `docs/known-gaps.md`.
No design closes it, because the colors stay as the spec says.
A taller or shorter rectangle does not change it.
The rounded edge is as faint as the fill, so the gray row reads by its fill and its position, not by a boundary of 3:1.

## Design A: the tree's row, copied

The main idea: copy the sidebar's rule.
The rectangle is 88 pixels in the 90 pixel row, 1 pixel above and below, so neighbor rows are 2 pixels apart.
The dividers go.
The content has a left padding of 6 pixels from the row edge.
So the dot gutter starts at the left edge of the rectangle, 6 pixels from the pane edge.
The right padding is 12 pixels and the scrollbar overlays the 6 pixel margin.
The margin holds while the Fluent bar is at rest, and not while the pointer is on the bar (see "The Fluent scrollbar").

The title uses the body link color, with no underline at rest.
On hover it takes a color with more contrast against the pane (12.56:1 light, 13.78:1 dark) and an underline appears.
Pressed has more contrast again (15.97:1, 16.06:1).
The pointer is a pointing hand.

| Light | Dark |
|---|---|
| ![A main light](renders/a-main-light.png) | ![A main dark](renders/a-main-dark.png) |
| ![A unfocused light](renders/a-unfocused-light.png) | ![A unfocused dark](renders/a-unfocused-dark.png) |
| ![A titles light](renders/a-titles-light.png) | ![A titles dark](renders/a-titles-dark.png) |

More renders: `a-scrolled-*`, `a-narrow-*`, `a-nolink-*`, `a-longtitle-*`, `a-titles-long-*`, `a-cupertino-main-*`, `a-cupertino-titles-*`.

Weigh it:

- **Readability:** the densest list.
  Neighbor rows touch, with a 2 pixel gap, and nothing between them.
  The 90 pixel pitch and the text spacing keep rows apart.
  The title at rest looks like a colored heading.
- **Usability:** no new step.
- **Discoverability:** the title shows it is a link only by its color at rest, and by the underline and the pointer on hover.
  Hover and the pointer are not the only way: the toolbar, the menu, O and Return stay.
- **Themes:** both drawn.
  Link color on the pane: 8.54:1 light, 11.25:1 dark.
- **Accessibility:** the weak point.
  A's title look is rejected: it fails WCAG 1.4.1 at rest for the AA target.
  A's row can be chosen, and its title look cannot.
  At rest the link is told by color alone (WCAG 1.4.1).
  It is a heading, not a link in a text block, and its color is 2:1 from the body text, so it does not meet the 3:1 exception.
  The same is true of the body links today.
- **Platform:** closest to the tree, and nothing new.
- **Maintainability:** the least code.
  A change of one rectangle, the padding and the divider.
  The link look is one custom `TouchArea` with a `StyledText`.
- **Largest weakness:** the title at rest is not marked as a link in a way that survives color blindness.
  In a Cupertino build only, the 8 pixel scrollbar covers the right 2 pixels of the rectangle (see `a-cupertino-main-light.png`).
The Fluent bar has its own limit (see "The Fluent scrollbar").

## Design B: a card with room

The main idea: a taller, clearly separated card.
The rectangle is 82 pixels in the 90 pixel row, 4 pixels above and below, so neighbor rows are 8 pixels apart.
The dividers go.
The content starts 10 pixels inside the rectangle.
The rectangle ends 10 pixels before the right inset, so the scrollbar has its own strip and does not overlap it.

The title stays in the text color, with an underline on each line at rest and a small arrow character after the last word.
The arrow is the character U+2197, joined to the last word by a no-break space, so it stays next to it.
On hover the title and underline turn to the link color (8.54:1 light, 11.25:1 dark).
Pressed has more contrast: the accent mixed with more of the text color (11.85:1 light, 13.42:1 dark, 9.63:1 and 7.89:1 in cupertino).
The pointer is a pointing hand.

| Light | Dark |
|---|---|
| ![B main light](renders/b-main-light.png) | ![B main dark](renders/b-main-dark.png) |
| ![B scrolled light](renders/b-scrolled-light.png) | ![B scrolled dark](renders/b-scrolled-dark.png) |
| ![B titles light](renders/b-titles-light.png) | ![B titles dark](renders/b-titles-dark.png) |

More renders: `b-unfocused-*`, `b-narrow-*`, `b-nolink-*`, `b-longtitle-*`, `b-titles-long-*`, `b-cupertino-main-*`, `b-cupertino-titles-*`.

Weigh it:

- **Readability:** the airiest list.
  Each selected row is a clear card.
  The rows lose 14 pixels of text width against A: 4 for the wider left padding and 10 for the scrollbar strip.
  In a 230 pixel list the title wraps to three lines in rows 1, 2 and 4 of B (`b-narrow-*`).
  Both designs lose most summaries there, and the last visible row clips in both.
  A still shows one summary line in rows 1 and 4, and rows 2, 3 and 5 have none.
  B shows none in rows 1 to 4.
  So B costs two more summary lines than A in the first rows of a narrow list, which is the list's width after a pane drag.
  The narrow renders come from a mock with no feed name elision, so this comparison between A and B is approximate.
  The title reads as a link at rest, with two cues (underline and arrow) beyond color.
- **Usability:** no new step.
  The arrow tells the click opens the browser, not another view.
- **Discoverability:** best.
  The link shows at rest, with no hover.
- **Themes:** both drawn.
  The rest color is the text color, so the contrast is 17:1.
- **Accessibility:** the rest cue is an underline on every line, so it meets WCAG 1.4.1 as drawn.
  The underline and the arrow are not color.
  The hover and pressed cues are color only, but the rest cue is not.
- **Platform:** a card is a Cupertino and Material habit, and it parts a little from the tree: the tree row is 30 of 32 pixels high.
  The owner asked for the same look, so this one is the least "the same".
- **Maintainability:** one custom item (the title) and a 10 pixel strip in the list.
  The arrow is a text character, so it needs a font that has U+2197.
  I did not check the fonts of a Linux desktop.
  It is not the Lucide icon, so it does not match the toolbar.
- **Largest weakness:** the narrow list loses summaries, and the 8 pixel gap makes the list less like the tree.
- **Arrow font:** U+2197 may be missing from the fonts of a Linux desktop, and the arrow then shows as a blank box.
  A Lucide icon would need an inline image, which `StyledText` does not give.
- **Strip cost:** B pays its 10 pixel strip in every state of the default build.
  The strip clears only the transient hover overlap of the Fluent bar (see "The Fluent scrollbar"), and the overlap of a Cupertino build.
  In the default build I judge that cost larger than the benefit.

## Design C: the row with inset dividers

The main idea: round the selection and keep the dividers.
The rectangle is 86 pixels in the 90 pixel row, 2 pixels above and below, so neighbor rows are 4 pixels apart.
Each divider is 1 pixel, starts at the text and ends 12 pixels from the right edge.
A divider is not drawn above or below the selected row, so the rectangle has no line at its edge.
The content starts 8 pixels inside the rectangle.
The scrollbar overlays the 6 pixel margin, as in A.

The title uses the body link color with an underline on each line at rest.
On hover a soft rounded pill (the accent at 14%) shows behind the title.
Pressed deepens the pill (28%) and the title color.
The pointer is a pointing hand.

| Light | Dark |
|---|---|
| ![C main light](renders/c-main-light.png) | ![C main dark](renders/c-main-dark.png) |
| ![C unfocused light](renders/c-unfocused-light.png) | ![C unfocused dark](renders/c-unfocused-dark.png) |
| ![C titles light](renders/c-titles-light.png) | ![C titles dark](renders/c-titles-dark.png) |

More renders: `c-scrolled-*`, `c-narrow-*`, `c-nolink-*`, `c-longtitle-*`, `c-titles-long-*`, `c-cupertino-main-*`, `c-cupertino-titles-*`.

Weigh it:

- **Readability:** clear row bounds and a calm look.
  The hidden dividers around the selection add a rule that a reader does not see, but it reads as normal.
- **Usability:** no new step.
- **Discoverability:** the underline at rest, the pill on hover and the pointer.
  Color and underline together.
- **Themes:** both drawn.
  The link on the hover pill: 6.83:1 light, 8.48:1 dark, 5.42:1 cupertino light, 4.42:1 cupertino dark.
  On the pressed pill: 5.49:1, 5.95:1, 4.50:1 and 3.82:1.
  The pressed text has more contrast than the link color, and its pairs on the pressed pill are 7.61:1, 7.10:1, 6.68:1 and 6.07:1.
  The title is large text, so all pass 3:1.
  Two pairs in cupertino dark are under 4.5:1: the link on the hover pill (4.42:1) and on the pressed pill (3.82:1).
  The pressed pair is a risk: if the title were not large text, it would fail AA.
- **Accessibility:** meets WCAG 1.4.1 through the underline on each line.
  The pill is a hover cue only, never the only one.
- **Platform:** the divider habit of a list.
  The pill is a web habit more than a desktop one.
- **Maintainability:** a divider with a rule that depends on the next row's selection.
  The list needs the selected index to hide the divider above the selected row.
  The app has the selected id, so the code needs the id of the next item.
  It needs tests for the first row, the last row, and a selection that moves while the list scrolls.
  The pill is one more custom item.
- **Largest weakness:** the rule for hiding dividers around the selected row, and the pill, which is the most custom of the three.

## Two decisions

The row and the title look are two separate decisions.
Any title look works with any row.
The owner can choose a row from one design and a title look from another.

### The row

| | A | B | C |
|---|---|---|---|
| Rectangle in the row | 88 of 90 | 82 of 90 | 86 of 90 |
| Gap between rows | 2 pixels | 8 pixels | 4 pixels |
| Dividers | none | none | inset, hidden by the selection |
| Scrollbar room | none (overlay) | 10 pixel strip | none (overlay) |
| Readability | dense | airy, but the narrow list loses summaries | clear rows |
| Match to "same as the tree" | closest | loosest | close |
| Cost in code | one rectangle and the padding | the strip | divider rule: the next row's id, and tests for the first row, the last row and a selection that moves while the list scrolls |
| Caveat | in a Cupertino build only, the 8 pixel bar covers 2 pixels of the rectangle | 14 pixels less text width than A | the same in a Cupertino build |

### The title look

A's title look is out: it fails WCAG 1.4.1 at rest.
The owner's real title choices are B, C, the mix and the link option.
Each works with A's row or another row.

| | A (out) | B | C | Mix (C without the pill) | Link option |
|---|---|---|---|---|---|
| At rest | link color only | text color, underline, arrow | link color, underline | link color, underline | link color, underline |
| Hover | more contrast, underline | link color | pill | more contrast, and the pointer | the pointer only |
| Pressed | more contrast | more contrast (11.85:1 light) | deeper pill and text | most contrast | none |
| WCAG 1.4.1 | fails (color alone at rest) | meets, with the underline on each line | meets | meets | meets |
| Hit area | text width on one line, column width when wrapped | the same | the same | the same: a click in the blank space of a wrapped title opens the link | the glyphs of the title only |
| Custom parts | `StyledText` and a `TouchArea` | the same, and the arrow character | the same, and the pill | the same | `StyledText` with a link span, no `TouchArea` |
| Caveats | out | arrow needs a font with U+2197 | cupertino dark: 4.42:1 on the hover pill, 3.82:1 on the pressed pill | blank-area click, weak hover in dark | no hover or pressed color; click through `link-clicked` |

The common caveats of all four:

- A link that fails the http, https and mailto check looks like a button and does nothing on a click.
- `StyledText` underlines the space at the end of a wrapped line.
  The stub is visible and looks like a rendering fault.
- A click on the title must not move or drop the keyboard focus.
  `docs/known-gaps.md` records that the window can lose the keyboard focus after a click in the body text.
  The title is not selectable, so it does not take the focus itself (see "What `StyledText` costs").
  The `TouchArea` over it, or the `link-clicked` callback of the link option, is code, and the mock cannot show it, so the code step must test it.

### All priorities

| Priority | A (the row only; A's title is out and not scored) | B | C |
|---|---|---|---|
| Readability | dense; unselected rows are apart by the 2 pixel gap only | airy, loses summaries when narrow | clear rows |
| Usability | no new step | no new step | no new step |
| Discoverability | not scored: it is a title point | underline and arrow at rest | underline at rest, pill |
| Light and dark | both drawn, pass | both drawn, pass | both drawn, pass; in a Cupertino dark build, 4.42:1 on the hover pill and 3.82:1 on the pressed pill, which pass only as large text |
| Accessibility | no row issue; the title is not scored | meets 1.4.1 | meets 1.4.1 |
| Platform conformance | same as the tree | card, differs from the tree | list habit |
| Maintainability | least code | strip and arrow | divider rule and pill |

The title verdicts are in "The title look" table above.

## Comparison

See "Two decisions" above.
The row and the title are two choices.
A's title is out, because it fails WCAG 1.4.1 at rest.
The owner's real title choices are B, C, the mix and the link option, each with A's row or another row.
B and C meet 1.4.1 with a per-line underline from `StyledText`.
C's row needs the divider rule and its tests, and B's row loses summaries in a narrow list.

Without dividers (A, B), unselected rows are apart by the gap only: 2 pixels in A and 8 pixels in B.
In A the text spacing does most of the work.
Whether that reads as clear rows is a taste point for the owner.
C keeps the lines.

The mix's blank-area click is a weakness on every wrapped title.
A wrapped title is common at the widths in `mix-narrow-*`: at a 230 pixel list and a 760 pixel window, the title wraps to two lines.
The link option has no blank-area click.

## Recommendation

Row: A, because it is the same rule as the tree and costs the least.
The owner may weigh C's inset dividers against A's gap only.

Title: the link option, on the merits, with the uncertainty below.
It is drawn in `link-*` with A's row, and the mix is drawn in `mix-*`.

| | Mix (`TouchArea`) | Link option (`link-clicked`) |
|---|---|---|
| Hit area | whole width of a wrapped title, with an invisible click target: the blank space right of a short last line | the glyph run of each line only (see below) |
| Hand pointer | over the area | over the glyphs |
| Hover and pressed color | yes; in dark almost invisible | none: no hover and no pressed feedback |
| Custom parts | `StyledText` and `TouchArea` | `StyledText` with a link span |
| Code | click handler and area width | the `link-clicked` callback |

The owner trades hover and pressed feedback for an exact hit area and less code.
The color feedback is a design choice, not a spec rule.
The link option has no hover feedback and no pressed feedback, except the pointer.
That is a real cost.
A click on a link that fails the http, https and mailto check then shows no change at all, so the user cannot tell that the click did nothing.
The mix has a click target that nobody sees: the blank space right of a short last line of a wrapped title.
If the owner wants visible hover and pressed feedback, the mix gives it, or C's pill, which costs more.

**The link option is read from the source, not run.**
I did not run these four points:
- the pointer shape over the link span;
- `link-clicked` on release;
- no change of the keyboard focus on a click;
- the wrapper holding the button role and the default accessible action.

The code step must prove them first, with window tests.
If one fails, the fallback is the mix.

**The hit area of the link option.**
It is the glyph run of each line, not the title block.
The line box of the 20 pixel title is about 24 pixels high, measured from the line pitch in `link-titles-long-*`, so it is approximate.
That meets the 24 pixel target of WCAG 2.5.8 at the limit, and only if the span uses the whole line box, which I did not check.
The mix is a block at least 24 pixels per line, with the same line pitch.
In the link option the blank space right of a line's last word is not a target, and I did not check whether the gap between lines is one.

| Light | Dark |
|---|---|
| ![Link main light](renders/link-main-light.png) | ![Link main dark](renders/link-main-dark.png) |
| ![Link titles light](renders/link-titles-light.png) | ![Link titles dark](renders/link-titles-dark.png) |
| ![Link titles long light](renders/link-titles-long-light.png) | ![Link titles long dark](renders/link-titles-long-dark.png) |

More renders: `link-longtitle-*`.
The link option's hover and pressed rows in `link-titles-*` look the same as rest, because it has no such state.
I did not render it in a Cupertino build.

| Light | Dark |
|---|---|
| ![Mix main light](renders/mix-main-light.png) | ![Mix main dark](renders/mix-main-dark.png) |
| ![Mix long title light](renders/mix-longtitle-light.png) | ![Mix long title dark](renders/mix-longtitle-dark.png) |
| ![Mix titles light](renders/mix-titles-light.png) | ![Mix titles dark](renders/mix-titles-dark.png) |

More renders: `mix-titles-long-*`, `mix-narrow-*`, `mix-unfocused-*`, `mix-scrolled-*`, `mix-nolink-*`, `mix-cupertino-main-*`, `mix-cupertino-titles-*`.

The hover and pressed cues of the mix are a color with more contrast and the pointing-hand cursor.
The underline is the same width in every state, because `StyledText` has no thickness.
In dark, the hover color is nearly invisible: the step is 11.25:1 to 13.78:1 against the pane.
There the pointing-hand cursor is the only hover cue.
In light the step is 8.54:1 to 12.56:1, which shows.
The mix has no second shape cue for hover, so I count its hover as weak in dark.
A pill (C) or a bar under the title would give one, and costs a custom item.
Hover and pressed are not needed to find the link, because the underline at rest does that.

**How the link option meets the button role (decision 2).**
The button role and the article title as the label go on a wrapper element around the `StyledText`, a `Rectangle` with `accessible-role: button`.
Its `accessible-action-default` runs Open in Browser.
I found no accessibility code for `StyledText` in the checkout: `StyledTextItem` in `internal/core/items/text.rs` has none, and the code in `sharedparley/accessibility.rs` is for `TextInput`.
So the link span exposes nothing of its own, and the wrapper can hold the role while the span takes the mouse click.
The click and the accessibility action are separate paths.
The code step must test it, because AccessKit is off and the mock cannot show it.
With no link, the title is plain text, with no wrapper role and no link span.
The `link-clicked` callback must also make the view the focused pane, as the spec says for a click on the title.
The same wrapper holds the role in the mix, with the `TouchArea` taking the click.

**How the link option is read from the checkout.**
I read `internal/core/items/text.rs` and `sharedparley/shaping.rs`.
A link span gets an underline and the `link-color`.
A non-selectable `StyledText` shows the pointing hand over a link and calls `link-clicked` on release, over the glyphs of the link only.
I rendered the underline and the color.
I did not run the pointer or the click, because the viewer has no pointer.

The mix's largest weakness: in a build with `SLINT_STYLE=cupertino` only, the 8 pixel scrollbar covers the right 2 pixels of the selected rectangle.
In the default Fluent build the margin holds at rest and not on a hover of the bar.
The mix also has a blank-area click on a wrapped title, and its title is underlined while body links are not (below).

**Two link looks in one view.**
The mix and the link option underline the title at rest.
Body links in `article_view.slint` have the link color and no underline.
Body links at rest therefore fail WCAG 1.4.1 today.
That is a project pattern that fails the AA target, not a look to copy.
Underlining body links is a later step for the owner.
It is not drawn here.

## Interactions that are not visible

| Interaction | Visible way |
|---|---|
| Hover shows the underline (A) or the pill (C) | The underline at rest (B, C), the toolbar button, the Article menu item |
| The pointing-hand cursor | The same as above |
| Return and O open the link | The toolbar button and the Article menu item, which shows O |
| Click on the title | The same two |

## New rules

The spec leaves these to this stage, and they do not need a spec line before a design is chosen.
If the owner chooses one, the spec needs a line for it.

- **A, B, C:** the pointer is a pointing hand over the title while the article has a link, and the normal pointer with none.
- **B, C, mix:** the title has an underline on each line at rest while the article has a link.
- **B:** the arrow after the title, and the scrollbar strip that narrows the selected rectangle by 10 pixels.
- **C:** the divider between two rows is not drawn beside the selected row.
- **Mix:** the row of A and the title of C without the pill, and the hover and pressed colors of the mix.
- **Link option:** the title is a link span in a `StyledText`, with the underline and the link color, and no hover or pressed color.
- **All:** a title with a link has hover and pressed looks, as stated for each design.

## Risks

- **`StyledText` for the title:** it draws the underline on each line.
  It also underlines the space at the end of each wrapped line, a visible stub that looks like a rendering fault.
  It is never a Tab stop (see "What `StyledText` costs").
  The code step tests that a click on the title keeps the keyboard focus.
- **Arrow font in B:** U+2197 needs a font that has it.
- **Dead click:** a title for a link that fails the check looks like a button and does nothing (decision 4).
- **Pressed pair in C, in a Cupertino build only:** cupertino dark, 3.82:1 on the pressed pill.
  It passes only because the title is large text.
- **Scrollbar and the rectangle, in a Cupertino build only:** in A, C and the mix the Cupertino bar (8 pixels wide) covers the right 2 pixels of the rectangle.
  B has no overlap.
  The Fluent bar grows on hover (see "The Fluent scrollbar"), and the hover state is not drawn.
- **Unfocused gray:** 1.26:1 to 1.43:1, as the known gap says.
  No design changes it.
- **Keyboard and screen reader users:** the title is not a Tab stop, so keyboard and screen reader users reach Open in Browser by Return, O, the toolbar and the menu.
  AccessKit is off, so a screen reader sees the title as plain text.
- **The real look is not tested:** the window tests read the element tree, not pixels.
  The owner checks the look in the app.
- **Scope:** the screens do not grow past the rules.
  Each design changes the row of the article list and the title of the article view, and nothing else.
  The step-back check gives Proceed.
  The cheaper option is to round the selection of the current row and keep everything else (full height, full dividers).
  Its dividers would run under the rounded corners, which is the first thing the owner dislikes.

## Files

- `common.slint`: the shared mock, with the knobs that each design sets.
- `design_a.slint`, `design_b.slint`, `design_c.slint`: one design each.
- `design_link.slint`: the link-markup title with A's row.
- `design_mix.slint`: the mix, A's row with C's title and no pill.
- `renders/`: the screenshots, from `slint-viewer --edition 1.19 --style fluent-light --component AMain --screenshot renders/a-main-light.png --size 1000x560 design_a.slint`, and the same with `fluent-dark`, `cupertino-light` and `cupertino-dark`.

## Chosen

Chosen on 2026-12-18.

- **Row:** design A, the sidebar row copied.
- **Title:** the link option (the link span in a `StyledText`), with A's row.
- **Owner's reason:** the owner took the recommendation of this page for both choices.
  A's title look is out because it shows the link by color alone.
- **Changes asked:** none.
- **Fallback:** if a window test of the code step disproves the link option, the title falls back to the mix (the `TouchArea` title with an underline at rest and more contrast on hover and pressed, no pill).
  The four points to prove first are the pointer shape, `link-clicked` on release, no change of the keyboard focus on a click, and the wrapper with the button role and the default accessible action.

The other designs stay in this page as the record of what was weighed.
