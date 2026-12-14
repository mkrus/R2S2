# Main window cleanup: designs

## Request

The owner's words:
"I would like to clean up the UI of the app to make it look nicer.
Should also add a toolbar for common operations, as well as menus (edit, view, maybe more).
Do a review of the layout and suggest ways of making it better, show me options."

This page weighs three designs.
It does not choose one.
The owner chooses.

## Rules it covers

All rules are in `docs/spec/main-window.md`, under "Planned".

- Actions: the menus and the toolbar offer only Add Feed, Import OPML, Quit, Open in Browser, Next Unread, Mark All Read, Remove Feed, Rename Folder, Remove Source, Refresh All and Refresh Feed.
  No menu and no toolbar offers Connect Feedly.
- Menus: Slint's `MenuBar` stays, with Edit and View next to File.
  Quit has Control+Q, Refresh All has Control+R, Refresh Feed has Control+Shift+R.
  A disabled menu item shows no reason.
- Disabled actions: a disabled toolbar button has a tooltip that says why.
  An icon-only button has a tooltip with its name.
- Sync status: a busy indicator in the toolbar, with an accessible label.
  Refresh All and Refresh Feed are disabled while a sync runs.
- Removal: Remove Feed and Remove Source ask first, in a small dialog with Remove and Cancel.
- Toolbar: text or icons is open, and so is the set of buttons.
  Icons come from an open-licensed set, with its license file in the repo.
- Layout: pane headers, the feed name in article rows, row density and a pane that hides are open.
  A pane that hides has one new saved setting.
- Appearance: Slint std-widgets in the platform style, WCAG 2.2 AA, light and dark from the system.
- Source selection: this area changes the sidebar rows (a selected source row).
  The designs draw the sidebar as the spec says, but they do not need a source row to be selected.

## States

The renders show these states, in light and dark.

| State | What it shows | Renders |
|---|---|---|
| Main | Two sources, a folder selected, an article selected, a long title that is cut off | `*-main-*` |
| Busy | A sync runs: busy indicator, Refresh All and Refresh Feed disabled, a tooltip | `*-busy-*` |
| Nothing selected | Disabled buttons, empty list, empty view, a tooltip | `*-empty-*` |
| Narrow | The minimum size, 600 by 400 pixels, with the default saved pane widths and the pane limit below | `*-narrow-*` |
| Narrow and busy | Same size, sync running: shows C's narrow-toolbar rule | `*-busy-narrow-*` |
| No unread | Next Unread disabled, with its reason | `*-nounread-*` |
| No link | An article with no link: Open in Browser disabled (in the view in A, in the toolbar in B and C) | `a-nolink-*`, `b-nolink-*`, `c-nolink-*` |
| One source | The sidebar with one source: no source header, folders and feeds one level up (design A, the rows are shared) | `a-one-source-*` |
| Source selected | A source row selected, its articles in the list, and in B the header text for a source | `b-source-selected-*` |
| First run | Zero feeds: empty sidebar and list, Refresh All enabled, the rest disabled | `*-first-run-*` |
| macOS look | Main and busy states of A, B and C, and the Remove Source dialog, in the cupertino style | `cupertino-*` |
| Wide | 1700 pixels wide: the line length of the article body (design A only, all designs share it) | `a-wide-*` |
| Sidebar hidden | Design B only, with the toggle tooltip | `b-sidebar-hidden-*`, `b-sidebar-hidden-narrow-*` |
| Menus | The menu map, with a feed, a folder or nothing selected | `menus-*` |
| Confirmation | Remove Feed and Remove Source | `confirm-*` |

States that the renders do not draw:

- Loading: the app has no loading state for the lists.
- Error: a sync error stays in the log, as the spec says.
  The window shows none.
- One source: the sidebar hides the source header.
  Each design uses the same rows, so the change is only the missing header rows.
- Translated text: no design has a rule for it.
  See "Risks".

A screenshot cannot hover.
Each tooltip in a render is a static drawing of the tooltip, not the real `Tooltip` element.
The busy indicator is a `Spinner` that a screenshot freezes at one frame.
The real one is indeterminate and stops when the sync ends.
The contrast numbers in this page for a tooltip are for the drawing.
The real `Tooltip` takes its colors from the style, and I check them when the code is built.
The native macOS menu bar is not in a screenshot, so the menus are a static drawing too.
On Linux, `MenuBar` draws one row at the top of the window, above the toolbar.

## Review of today's layout

I read the `.slint` files and drew the current rules at the default size.
These points hold for the current window.
Each design fixes the ones marked "all".

| # | Finding | Why it matters | Fix |
|---|---|---|---|
| 1 | Secondary text uses the text color at 40% and 50% alpha | Contrast is 2.83:1 and 3.94:1 in the light theme.<br>It fails the 4.5:1 target of WCAG 1.4.3 | All: 70% alpha, 8.4:1 |
| 2 | Text on the selected row uses 80% and 67% alpha of the accent text color | The date on a selected article row has 3.71:1 in the light theme | All: full accent text color, 6.3:1 |
| 3 | The chevron target is 22 pixels wide | WCAG 2.2 (2.5.8) asks for 24 by 24 pixels | All: 24 pixels, Lucide chevron icons |
| 4 | The article body has no width limit | At 1700 pixels, a line of body text holds about 200 characters | All: the body column is 680 pixels at most |
| 5 | Nothing says what the article list shows | A selected folder or source has no visible name outside the sidebar | B: a pane header names it.<br>A and C: not fixed.<br>The selected sidebar row is the only cue |
| 6 | The article rows do not name the feed | A folder or source list mixes feeds, and a row does not say where its article comes from | All: the feed name joins the date line (this is not a header, and it does not name the list) |
| 7 | At 600 pixels the article view is about 50 pixels wide | The saved pane widths are 220 and 320, and nothing limits them | All: a pane limit (see "Narrow windows").<br>B: also a hideable sidebar |
| 8 | The dark theme border (`Palette.border`) has 1.26:1 | The splitter is a control, and its line is hard to find in dark | All: the splitter line uses the text color at 50% alpha, 3.9:1 or more |
| 10 | In the cupertino style, `Palette.accent-foreground` is light gray (#E7E7E7) | Text on a selected row has 4.06:1 on the accent, and the primary button text has about 3.0:1.<br>Today's app does the same | All: the selected-row text is black or white by the accent's lightness (at least 5.0:1 in all four styles).<br>Open in Browser is a normal button, not a primary one |
| 9 | The date is 11 pixels and the unread count is 11 pixels | Small text | All: 12 pixels |

## Project habits and my verdict

| Habit | Verdict | Reason |
|---|---|---|
| Colors from `Palette`, no fixed colors | Kept | It follows the system theme and the style |
| `Palette.accent-foreground` for text on a selected row, and `primary` for Open in Browser | Broken | Both fail 4.5:1 in cupertino, see finding 10 |
| Dimmed text with `with-alpha(40%)` and `(50%)` | Broken | Fails 4.5:1, see findings 1 and 2 |
| 2 pixel accent border on the focused pane | Kept in shape, changed in color | The accent alone has 2.8:1 on the cupertino dark sidebar.<br>The mark is the accent mixed half and half with the text color, 6.3:1 or more in all four styles |
| `▶` and `▼` text glyphs for chevrons | Broken | The glyph depends on the font, and the target is 22 pixels.<br>Lucide icons and a 24 pixel target fix both |
| Unread shown by bold only | Kept in A | Weight is not color.<br>B and C add a dot, which is a shape |
| Open in Browser as a primary `Button` inside the scroll area | Kept in A, broken in B and C | In B and C the toolbar holds it, and it moves out of the article view.<br>A button in the scroll area scrolls away with the text |
| Source rows 38, folder rows 34, feed rows 28 pixels high | Kept in A, changed in B and C | All three pass the 24 pixel target |
| `Palette.border` for the splitter line | Broken | It has 1.3:1 in dark.<br>The text color at 50% alpha has 3.9:1 or more on both pane colors.<br>It is still a `Palette` role and follows the theme, but it is not the border role, so it bends "colors from the platform" |
| Custom `Splitter` | Kept | A std-widgets component does not exist for it |
| Tooltip for a cut-off title in the last child of the row | Kept | It works today |
| `ListView` with accessible list-item rows | Kept | The designs only restyle the rows.<br>The accessible role, label, description and state stay |

## Common to all three designs

### Menu map

Each action is in one menu.
The map is the same in all designs, except that the sidebar item exists only in B.
It is one item whose title follows the state, "Hide Sidebar" or "Show Sidebar", with no check mark, because the native macOS menu bar toggles the title.

| Menu | Items |
|---|---|
| File | Add Feed… (Control+N), Import OPML… (Control+Shift+O), Quit (Control+Q) |
| Edit | Rename Folder…, Remove Feed, Remove Source |
| View | Hide Sidebar or Show Sidebar (B only), Refresh All (Control+R), Refresh Feed (Control+Shift+R), Reset Pane Widths (Control+0) |
| Article | Next Unread, Mark All Read, Open in Browser |

- Edit holds the actions that change the selected sidebar row.
  They are disabled unless the row is of their kind, as the spec says.
- View holds Refresh, as browsers do (View, Reload).
  Without a hideable pane, View would hold only the two refresh items.
- Reset Pane Widths sets the sidebar and the article list to the default widths, 220 and 320 pixels, in one click.
  It is always enabled.
  It does not change whether the sidebar shows.
  Control+0 is free in the Keyboard section, and it is the usual "reset" key of a View menu.
  It is optional: without it, the item has no shortcut.
- Article is a fourth menu.
  The owner said "maybe more", and Next Unread, Mark All Read and Open in Browser fit no other menu.
- Menu items that need more input end in an ellipsis (Add Feed…, Import OPML…, Rename Folder…).
  This follows the Apple HIG and the GNOME HIG.
- Next Unread and Mark All Read show the keys N and L in the menu.
  This needs a `shortcut` on the menu item, next to the existing `KeyBinding`.
  See "New rules".
- Edit has no Undo, Cut, Copy or Paste.
  The spec lists no such action.
  The body text can be selected, so a Copy item is a likely next step.

Each item follows the enabled rules of the spec's "Menus" section.
The renders show these states:

| Item | Feed and article selected | Folder and article selected | Nothing selected |
|---|---|---|---|
| Add Feed, Import OPML, Quit, Reset Pane Widths, Hide Sidebar | on | on | on |
| Rename Folder | off | on | off |
| Remove Feed | on | off | off |
| Remove Source | off | off | off |
| Refresh All | on | on | on |
| Refresh Feed | on | off | off |
| Next Unread | on | on | on |
| Mark All Read | on | on | off |
| Open in Browser | on | on | off |

Remove Source is on only when a source row other than the local source is selected, and no render selects one.
Refresh All and Refresh Feed are off while a sync runs, in every state.
Next Unread is off when no article is unread.

![Menus with a feed and an article selected, light](renders/menus-active-light.png)
![Menus with a feed and an article selected, dark](renders/menus-active-dark.png)
![Menus with a folder and an article selected, light](renders/menus-folder-light.png)
![Menus with a folder and an article selected, dark](renders/menus-folder-dark.png)
![Menus with nothing selected, light](renders/menus-idle-light.png)
![Menus with nothing selected, dark](renders/menus-idle-dark.png)
![Menus without the sidebar item (designs A and C), light](renders/menus-no-sidebar-light.png)
![Menus without the sidebar item (designs A and C), dark](renders/menus-no-sidebar-dark.png)

### Toolbar button set

- Common actions on the toolbar: Add Feed, Refresh All, Refresh Feed, Next Unread, Mark All Read.
  Designs B and C add Open in Browser.
- Only in the menus (and in the context menu where it exists): Import OPML, Quit, Rename Folder, Remove Feed, Remove Source.
  They are rare, or they destroy data.
  A destroy button next to Refresh invites a wrong click.
- Connect Feedly is in no menu and no toolbar, as the spec says.

### Tooltip wording

The reason is one short sentence that names the missing thing.

| Action | Disabled because | Reason text |
|---|---|---|
| Refresh All | A sync runs | A sync is running. |
| Refresh Feed | A sync runs | A sync is running. |
| Refresh Feed | No feed selected | Select a feed first. |
| Mark All Read | Nothing selected | Select a feed, folder or source first. |
| Open in Browser | No article selected (B and C, in the toolbar) | Select an article first. |
| Open in Browser | The article has no link (A in the view, B and C in the toolbar) | This article has no link. |
| Next Unread | No unread article anywhere | No unread articles. |

How the name and the reason combine, for an icon-only button:

- Enabled: the tooltip shows the name only, such as "Refresh Feed".
- Disabled: the tooltip shows two lines.
  The first line is the name in bold.
  The second line is the reason.
- The accessible label is always the name.
  The accessible description is the reason, and only while the button is disabled.
  A screen reader then says "Refresh Feed, dimmed, Select a feed first."

For a text button, the name is already on the button.
The tooltip of a disabled text button shows the reason only.

No design shows a disabled reason to a keyboard user.
A reason shows in a tooltip, on hover.
The owner chose tooltips, so I added no status line.
A disabled button in the article view (A's Open in Browser) may show its reason in a tooltip too, but it is hover-only, like the toolbar ones.

What the Slint checkout allows (`/Users/Shared/Developer/slint`):

- `Tooltip` shows on hover only.
  Its `TooltipArea` has a hover state and a delay, and no focus input.
  So no tooltip shows on keyboard focus.
- A `Tooltip` cannot sit directly in a layout.
  Put each toolbar button in a `Rectangle` and the `Tooltip` as its last child.
- A disabled `Button` cannot take focus: its `FocusScope` follows `enabled`.
  A keyboard user never sees the reason in a tooltip.
  The reason shows on hover only.
  A keyboard user sees the disabled state in the menus.
- Accessible names, roles and descriptions do not reach assistive technology in this Slint build.
  The winit backend has its AccessKit bridge off: `internal/backends/winit/build.rs` prints "Accesskit disabled for winit 0.31 port", and `accesskit_winit` is commented out in its `Cargo.toml`.
  This is so for today's app too.
  Every accessible label and description in this page is correct for the day the bridge returns, and a screen reader does not read them now.
  That counts against the icon-only buttons most: with no tooltip on focus and no accessible name, an icon has no name for a keyboard user or a screen reader user.
- The enabled icon buttons have the accessible label as their name for keyboard and screen reader users.

### Removal confirmation

One small std-widgets `Dialog`, the same in all designs.
`Dialog` lays out its buttons in the order of the platform.
Cancel is a `StandardButton`, and Remove is a `Button` with the action role.
Cancel has the initial focus (`forward-focus`), so Enter does not remove.
`Dialog` gives no Escape key.
The app's rename dialog adds its own Escape `KeyBinding`, and this dialog does the same.
The dialog names the feed or the source, and says what goes with it.
`Dialog` takes its padding from the style metrics, and that is 0 in these styles, so the dialog sets 20 pixels around its content and its buttons.
std-widgets has no destructive button look, so Remove is a normal button.
The focused Cancel button is the strong mark, and Remove is the second button, away from the Enter key.

- Remove Feed: the feed and its articles.
  The `articles` table deletes with the feed (`ON DELETE CASCADE`), and a test covers it.
- Remove Source: the source's feeds and folders, and so their articles.
  `delete_source` in `crates/r2s2-core/src/db/queries.rs` deletes the feeds, then the folders, then the source.
  The articles go with the feeds.
  The removal is local.
  `delete_source` and `delete_feed` change this app's database only, and the window's handler calls `store.delete_source` and nothing else (`crates/r2s2-slint/src/app.rs`).
  A Feedly account is not changed.
  The dialog says so: "This removes it from R2S2 only", and for a source "your Feedly account does not change".
- The menu items Remove Feed and Remove Source have no ellipsis.
  A confirmation is not a request for more input.
  Rename Folder keeps its ellipsis, because it asks for a name.

![Remove Feed, light](renders/confirm-feed-light.png)
![Remove Feed, dark](renders/confirm-feed-dark.png)
![Remove Source, light](renders/confirm-source-light.png)
![Remove Source, dark](renders/confirm-source-dark.png)

### Contrast of the chosen colors

All colors are `Palette` roles, except the selected-row text, which is black or white by the lightness of the accent.
The values are for the four styles that a build can get: Fluent light and dark, and Cupertino light and dark.
The real accent follows the system.
Check the accent pairs again if the owner uses another accent.

| Pair | Fluent light | Fluent dark | Cupertino light | Cupertino dark | Used for |
|---|---|---|---|---|---|
| Text on window background | 16.9 | 17.0 | 14.9 | 13.6 | Titles, body |
| Text on sidebar and toolbar background | 15.7 | 14.0 | 13.8 | 12.5 | Sidebar rows, labels |
| Secondary text (70% alpha) on window background | 8.4 | 8.9 | 5.9 | 7.4 | Dates, feed names, read titles |
| Secondary text (70% alpha) on sidebar and toolbar background | 8.0 | 7.7 | 5.7 | 6.9 | Unread counts, pane header detail |
| Tooltip text (85% alpha) on tooltip background | 13.6 | 10.5 | 9.1 | 9.5 | Tooltip reason (drawing only) |
| Selected-row text on the accent (black or white by lightness) | 6.3 (white) | 11.7 (black) | 5.0 (white) | 5.0 (white) | Selected rows |
| Habit: `accent-foreground` on the accent | 6.3 | 11.7 | 4.06 | 4.06 | Fails in cupertino |
| Focus mark (accent mixed half with text color) on window background | 10.7 | 12.6 | 8.5 | 6.8 | Focused pane border, focused splitter bar |
| Focus mark on sidebar background | 9.8 | 10.4 | 7.8 | 6.3 | Focused sidebar border |
| Spinner arc (style accent) on toolbar background | 5.5 | 7.8 | 4.1 | 2.8 | Busy indicator (cupertino dark is under 3:1) |
| Unread dot (accent) on window background (B, C) | 6.0 | 9.5 | 4.4 | 3.0 | Unread dot on a normal row |
| Unread dot on the selected row (selected-row text color on accent) | 6.3 | 11.7 | 5.0 | 5.0 | Unread dot on the selected row |
| Habit: plain accent as focus mark, on window and sidebar background | 6.0 and 5.5 | 9.5 and 7.8 | 4.4 and 4.1 | 3.0 and 2.8 | Fails 3:1 in cupertino dark |
| Toolbar icon (cupertino control text) on its button | not measured | not measured | 12.5 | 3.9 | B and C icon buttons on macOS |
| Splitter line (text at 50% alpha) on window background | 3.9 | 5.2 | 3.2 | 4.5 | Splitter, and the dividers that continue into C's toolbar |
| Splitter line (text at 50% alpha) on sidebar background | 3.9 | 4.7 | 3.1 | 4.3 | Same |
| Sidebar toggle bar (text color) on toolbar background | 15.7 | 14.0 | 13.8 | 12.5 | B's checked mark |
| Border on window background | 3.3 | 1.3 | low | low | Row dividers only, which carry no meaning |

For comparison, the habit values fail: 40% alpha is 2.83:1 and 50% alpha is 3.94:1 in the Fluent light theme.
The focus mark is `Sel.focus` in `common.slint`, as `Sel.text` is for the selected row.
In cupertino dark the toolbar buttons are #636366 on the #2C2C2E toolbar, which is 2.3:1.
The icon on its button is 3.9:1, so the icon passes 3:1 and the button edge alone does not.
Fluent icons use the text color on the control background and were not measured separately.
The cupertino primary button (text #E7E7E7 on a blue fill) has about 3.0:1, so Open in Browser is a normal button.
Disabled buttons and disabled menu items are exempt from the contrast rule.
They use the style's disabled colors.
The unread state is bold text in A, and bold text with a dot in B and C, so it is not color alone.

### Line length

The article body column is 680 pixels at most, centered, in all designs.

![Wide window, light](renders/a-wide-light.png)

### Splitter keys and reset

The owner chose keys and a reset for resizing without a drag.

- Each splitter is a focus stop in the Tab order, after the panes.
- Left Arrow and Right Arrow move the focused splitter by 16 pixels.
  The new width stays within the pane limits below.
- A focused splitter draws a 3 pixel bar in place of its 1 pixel line, in the focus mark color of the contrast table.
  That is 6.3:1 or more on the pane colors in all four styles.
  The 2 pixel border of a focused pane uses the same color.
- Role and label: the splitter reports the slider role.
  The labels are "Resize sidebar" and "Resize article list".
  The Slint checkout allows `accessible-role: slider` with `accessible-value`, `accessible-value-minimum`, `accessible-value-maximum` and `accessible-value-step`, and it allows the increment and decrement actions.
  The std-widgets `Slider` sets these in the same way (`slider.slint`).
  The designs report the width in pixels as the value, with the pane minimum and a maximum.
- View > Reset Pane Widths restores the defaults in one click, with the optional shortcut Control+0.

Drag alone is a dragging movement (WCAG 2.5.7).
The doc has no earlier note on this, so nothing was removed.
The keys and the reset meet it in these ways:

- The keys set any width in steps, without a drag, and they work for a keyboard user.
- The reset returns to a usable layout with one click, for a pointer user who cannot drag.
- A pointer user who cannot drag and wants another width has no step control.
  Add "Narrower" and "Wider" items to View if the owner wants that.

![A focused splitter, light](renders/a-focus-splitter-light.png)
![A focused splitter, dark](renders/a-focus-splitter-dark.png)

The same `Split` component is in A, B and C, so the focus bar and the role are the same in all three.
The render shows A.

### Narrow windows

The window keeps its 600 by 400 pixel minimum.
On Linux the in-window `MenuBar` takes about 28 pixels of height, so 372 pixels are left for the toolbar and the panes at that size.
On macOS the menu bar is outside the window.
The saved pane widths (220 and 320 pixels) leave the article view about 50 pixels at that size.
All designs limit the pane widths, both when the app restores them and when the user drags a splitter.

- The article view keeps at least 290 pixels.
- The article list gives way first, down to 160 pixels.
  The sidebar gives way next, down to 140 pixels.
- At 600 pixels, the sidebar is 140 pixels and the list is 160 pixels.
  The saved widths do not change, so a wider window restores them.
- The feed name drops under a list width of 240 pixels.
  The meta line then shows the date only, so the date is not cut after the feed name at 160 pixels.
- The unread count keeps its width and an 8 pixel gap, and only the title is cut.
  At 140 pixels a long title no longer runs into its count, such as "Ars Techn…  12".
  The first version of the narrow render showed "Ars Technica12".
- The minimums add up to the window width: 140 + 160 + 290 + 10 (two splitters) = 600.
  A pane limit does not need a new saved setting.
- The pane limits make the panes small.
  The `*-narrow-*` renders show the result.
  An alternative is a larger minimum window width, which changes the spec's 600 pixel line.

### Keyboard: Tab order, and N and L with a toolbar button focused

- Tab moves through the enabled toolbar buttons from left to right.
  A disabled button takes no focus, so Tab skips it.
  After the last button, Tab moves to the window's key scope, which holds the panes.
  After the key scope, Tab moves to the first splitter (after the sidebar), then to the second splitter (after the article list).
  With the sidebar hidden (B), only the second splitter is in the order.
  Left Arrow and Right Arrow move between the sidebar and the article list while the key scope has focus, as today.
  Shift+Tab goes back.
- With a splitter focused, Left Arrow and Right Arrow move it by 16 pixels, within the pane limits.
  They do not move the pane focus.
  N, L, J and K still reach the key scope.
- Enter and Space activate the focused button.
- N, L, J, K and the arrow keys are `KeyBinding`s on the key scope.
  A key that a focused child does not handle reaches its ancestors.
  If the toolbar is a child of the key scope, N and L still work while a button has focus.
  If the toolbar is a sibling of the scope, they do not.
  The designs assume the first case.
  See "New rules".

### Style on each platform

The app sets no style.
Slint picks the native style at build time (`get_native_style` in `internal/common/lib.rs`):
cupertino on macOS, fluent on Windows, and fluent or qt on Linux (qt only when Qt is available at build time).
The page holds two sets of renders:

- The `fluent-light` and `fluent-dark` renders, which are the main set in this page.
  They show Windows and a Linux build without Qt.
- The `cupertino-*` renders, which show macOS: main and busy for A, B and C, and the Remove Source dialog.
  The menu drawings use the `Palette` of the style, and the tooltip drawings are static, so they do not change.
  I did not render the qt style.

| Design | The macOS look |
|---|---|
| A | The text buttons are rounded and light.<br>They keep their names, so the look is clear |
| B | The icon buttons are small gray squares.<br>The sidebar toggle is a normal button, so it has no accent fill, and its icon is 3.9:1 or more on its button |
| C | The grouped toolbar looks like a macOS unified toolbar, with the least change from the Fluent look |

| Light | Dark |
|---|---|
| ![](renders/cupertino-a-main-light.png) | ![](renders/cupertino-a-main-dark.png) |
| ![](renders/cupertino-a-busy-light.png) | ![](renders/cupertino-a-busy-dark.png) |
| ![](renders/cupertino-b-main-light.png) | ![](renders/cupertino-b-main-dark.png) |
| ![](renders/cupertino-b-busy-light.png) | ![](renders/cupertino-b-busy-dark.png) |
| ![](renders/cupertino-c-main-light.png) | ![](renders/cupertino-c-main-dark.png) |
| ![](renders/cupertino-c-busy-light.png) | ![](renders/cupertino-c-busy-dark.png) |
| ![](renders/cupertino-confirm-source-light.png) | ![](renders/cupertino-confirm-source-dark.png) |

### Busy indicator and reduced motion

- The `Spinner` cannot be recolored: its arc takes the accent of the style (`spinner.slint` of each style), and the widget has no color property.
  Its contrast on the toolbar is in the contrast table.
  In cupertino dark it is 2.8:1, at every width.
  So the text "Syncing…" carries the state wherever it shows, and the spinner is a second cue.
  Below the width where the text drops (640 pixels in A, 360 pixels of view width in C), the state is the spinner and its hover tooltip only, which is a cost in cupertino dark.

- The indicator is the std-widgets `Spinner` with the accessible label "Sync running".
  It stops when the sync ends, because the sync state is no longer running.
- Slint reads a process-wide reduced-motion setting from the system (`MotionPreference::Reduced` in `internal/core/context.rs`).
  With it, an `animate` block goes straight to its target.
- The `Spinner` draws its turn from `animation-tick()`, not from an `animate` block.
  I did not confirm that it stops when the system asks for less motion, so assume it keeps turning.
- The text "Syncing…" carries the state in every design.
  A user who sees no motion still reads it, and a screen reader reads the label.
  In C the text drops below 360 pixels of view width, and the spinner and its label stay.
In A the text shows from 640 pixels of window width, and below 680 pixels the group dividers go.
Below 640 pixels the spinner stays and shows "Syncing…" as its tooltip.

## Design A: text toolbar, quiet panes

The smallest change.
A toolbar of text buttons sits over the three panes.
The panes keep their rows and sizes, with the contrast fixes and the feed name in each article row.
Open in Browser stays as the button in the article view.

- Toolbar: Add Feed, Refresh All, Refresh Feed, Next Unread, Mark All Read.
  A busy sync shows a spinner and the text "Syncing…" at the right end.
  The spinner has the accessible label "Sync running", and it stops when the sync ends.
- Panes: no headers.
  Rows 38, 34 and 28 pixels (sidebar), 56 pixels (articles).
- Feed name: in the date line of each article row.
- Collapse: none.
  No new saved setting.
- Menus: the map above, with no sidebar item.

| State | Light | Dark |
|---|---|---|
| Main | ![](renders/a-main-light.png) | ![](renders/a-main-dark.png) |
| Busy | ![](renders/a-busy-light.png) | ![](renders/a-busy-dark.png) |
| Nothing selected | ![](renders/a-empty-light.png) | ![](renders/a-empty-dark.png) |
| Narrow, 600 by 400 | ![](renders/a-narrow-light.png) | ![](renders/a-narrow-dark.png) |
| Narrow and busy | ![](renders/a-busy-narrow-light.png) | ![](renders/a-busy-narrow-dark.png) |
| First run, no feeds | ![](renders/a-first-run-light.png) | ![](renders/a-first-run-dark.png) |
| No unread | ![](renders/a-nounread-light.png) | ![](renders/a-nounread-dark.png) |
| Article with no link | ![](renders/a-nolink-light.png) | ![](renders/a-nolink-dark.png) |

Source: `design_a.slint`.

### How it meets the priorities

1. Readability: the same density as today, with fixed contrast and a 20 pixel title.
   The article list has no header, so nothing names the selected folder.
2. Usability: every toolbar button has its name on it.
   Open in Browser is in the view, under the date.
   Disabled text buttons keep their name, and the tooltip adds only the reason.
3. Discoverability: the best of the three, because every action has a word on it.
4. Themes: both drawn.
   All pairs are in the contrast table.
5. Accessibility: each button has its text as its name.
   The reason is the accessible description, but it reaches no keyboard user and no screen reader in this build (see "Tooltip wording").
   Targets are 32 pixels high.
   The sidebar chevron is 24 by 28 pixels.
6. Platform: std-widgets `Button`, `Spinner` and `MenuBar`.
   A row of text buttons is a Fluent and GNOME habit.
   It is less usual on macOS, where toolbars show icons.
7. Maintainability: the lowest cost.
   No custom component beyond a divider.

Interactions that are not visible, and the visible way to do them:

- N, L and the arrow keys: Next Unread and Mark All Read are on the toolbar.
- Right click on a sidebar row: the Edit menu holds the same actions.

Weaknesses:

- The five buttons need about 500 pixels.
  At 600 pixels it fits, with the feed names and dates in the lists cut.
  Overflow rule: below 640 pixels "Syncing…" goes and the spinner stays, with the tooltip "Syncing…", so a longer label does not clip a button.
  A longer translation or a larger font can still clip the right end (see "Risks").
- At 600 pixels the panes are small (140 and 160 pixels), because the sidebar cannot hide.
- The disabled Open in Browser button in the article view shows its reason on hover only, like the toolbar buttons.

Custom components: none beyond a divider.
A standard one is already used for each control.

## Design B: icon toolbar, pane headers, hideable sidebar

An icon toolbar, a header over the sidebar and the article list, compact rows, and a sidebar that hides.

- Toolbar: Show Sidebar (a toggle), Add Feed, Refresh All, Refresh Feed, Next Unread, Mark All Read, Open in Browser.
  Each button is icon-only, grouped by dividers.
  Refresh All uses Lucide `refresh-cw` (two arrows in a circle).
  Refresh Feed uses `list-restart` (a list with a restart arrow), so the two do not look alike.
  Next Unread uses `skip-forward`, which reads as "next" and not as a download.
  I found no clearer Refresh Feed icon that stays distinct from `refresh-cw`, so `list-restart` is obscure and its tooltip must carry the meaning.
  The busy indicator is a spinner and the text "Syncing…" at the right end.
  The spinner has the accessible label "Sync running", and it stops when the sync ends.
- Sidebar toggle: a normal button, not a checkable one, so it has no accent fill.
  The state has two cues, and neither relies on a fill color.
  The glyph changes (`panel-left-close` while the sidebar shows, `panel-left-open` while it hides).
  A 3 pixel bar in the text color sits under the button, on the toolbar color: 12.5:1 or more in all four styles.
  Its accessible name is fixed, "Sidebar", so a screen reader does not say "Hide Sidebar, pressed".
  The button sets `accessible-checkable` and `accessible-checked`, so a screen reader gets the state: "Sidebar, checked".
  The sighted cues are the glyph and the 3 pixel bar.
  The tooltip and the menu label follow the state: "Hide Sidebar" while the sidebar shows, "Show Sidebar" while it hides.
  The View menu item is a plain `MenuItem` with no check mark, and its title follows the state.
- Panes: a 32 pixel header over the sidebar ("Feeds" and the total unread count) and over the article list (the name of the selection and its unread count).
  The article view has no header, because the article title is its header.
- Density: sidebar rows 32, 28 and 26 pixels.
  Article rows 48 pixels, with the feed name and the date on the second line.
  An unread row also has C's 8 pixel dot before the bold title.
- Collapse: the sidebar hides.
  It is set by the toggle button, by View > Show Sidebar, and by Control+Alt+S.
- New saved setting: `sidebar_visible`, default `true`.
  See "New rules".
- Open in Browser: only in the toolbar and in the Article menu.
  The in-view button goes.

| State | Light | Dark |
|---|---|---|
| Main | ![](renders/b-main-light.png) | ![](renders/b-main-dark.png) |
| Busy | ![](renders/b-busy-light.png) | ![](renders/b-busy-dark.png) |
| Nothing selected | ![](renders/b-empty-light.png) | ![](renders/b-empty-dark.png) |
| Sidebar hidden | ![](renders/b-sidebar-hidden-light.png) | ![](renders/b-sidebar-hidden-dark.png) |
| Narrow, 600 by 400 | ![](renders/b-narrow-light.png) | ![](renders/b-narrow-dark.png) |
| Narrow and busy | ![](renders/b-busy-narrow-light.png) | ![](renders/b-busy-narrow-dark.png) |
| First run, no feeds | ![](renders/b-first-run-light.png) | ![](renders/b-first-run-dark.png) |
| No unread | ![](renders/b-nounread-light.png) | ![](renders/b-nounread-dark.png) |
| Narrow, sidebar hidden | ![](renders/b-sidebar-hidden-narrow-light.png) | ![](renders/b-sidebar-hidden-narrow-dark.png) |

Source: `design_b.slint`.

### How it meets the priorities

1. Readability: the header names the selection.
   The compact rows show more articles, but the 26 pixel feed row is the densest of the three.
   Text sizes stay at 12 pixels or more.
2. Usability: with the sidebar hidden, the list keeps 295 pixels at 600 pixels, against 160 pixels with it shown (see the last render).
   Hiding is a convenience.
   The pane limit is what keeps the article view usable.
   The icon toolbar takes the least width.
3. Discoverability: the weakest.
   An icon alone does not say "Mark All Read".
   The tooltip needs a hover.
   A keyboard user gets the name from the accessible label, and the full list of actions from the menus.
4. Themes: both drawn, same contrast as A.
5. Accessibility: each icon button has an accessible label and a description for the reason.
   Neither reaches a user in this build, and an icon has no visible name for a keyboard user.
   Targets are about 32 pixels.
   The hidden sidebar needs a focus rule (see "New rules").
6. Platform: icon toolbar buttons match macOS and GNOME.
   Fluent, the style used on Linux here, also shows icon buttons.
7. Maintainability: one new saved setting, one new focus rule, and a custom pane header.
   The header is a `Rectangle` with two `Text` elements.

Interactions that are not visible, and the visible way to do them:

- Hover tooltip: the name is also the accessible label, and each action is in a menu.
- Control+Alt+S: the toggle button and View > Show Sidebar.
- Left Arrow to focus the sidebar: when the sidebar is hidden, the key must do nothing (see "New rules").

Weaknesses:

- Seven icons in a row cost discoverability.
  Refresh All and Refresh Feed use different icons, but an icon still needs its tooltip or the menu to be certain.
- An icon-only button shows its name and its reason on hover only.
  A sighted keyboard user sees neither, because a disabled button takes no focus and the tooltip has no focus trigger.
  The accessible label and description reach a screen reader only.
- Open in Browser moves out of the article view, which today holds the button.
  A user who looks for it next to the title does not find it.
- The headers and the toolbar take 76 pixels of a 400 pixel window.
  On Linux the in-window `MenuBar` takes about 28 pixels more, so 372 pixels are left at 600 by 400, and the 76 pixels are 20% of them.

Custom components: the pane header.
A standard one does not exist in std-widgets.

## Design C: toolbar over the panes, comfortable rows

One toolbar whose groups sit over the pane they act on.
Feed-level actions (Add Feed, Refresh All and Refresh Feed) are above the sidebar, which lists the feeds.
Refresh All acts on every feed, so the group is by place and not by scope.
Article list actions are above the list, and Open in Browser is above the article view.
The toolbar also acts as the pane header, so the panes have no header of their own.

- Toolbar: over the sidebar, icon-only Add Feed, Refresh All and Refresh Feed.
  Over the article list, icon and text for Next Unread and Mark All Read.
  Over the article view, icon and text for Open in Browser.
  Refresh All uses `refresh-cw` and Refresh Feed uses `list-restart`, so the two do not look alike.
  `list-restart` is obscure, and the tooltip must carry its meaning (see B).
  The busy indicator is a spinner and the text "Syncing…" at the right end of the toolbar.
  The spinner has the accessible label "Sync running", and it stops when the sync ends.
- Narrow-toolbar rule: the list group drops its labels when the list is narrower than 300 pixels.
  The view group drops its labels below 200 pixels.
  The "Syncing…" text shows only when the view group is 360 pixels wide or more, so Open in Browser keeps its shape when a sync starts or ends.
  Below 360 pixels the spinner and its label stay, the spinner gets the tooltip "Syncing…", and the text goes.
  The narrow renders show the rule: no button clips.
- Panes: no headers.
  The divider lines run up into the toolbar.
- Density: sidebar rows 42, 38 and 34 pixels.
  Article rows 68 pixels with a title of up to two lines, a 14 pixel title and an unread dot.
  A one-line title is followed by its meta line, with no gap.
- Feed name: in the second line of each article row.
- Collapse: none.
  No new saved setting.
- Open in Browser: only in the toolbar and in the Article menu.

| State | Light | Dark |
|---|---|---|
| Main | ![](renders/c-main-light.png) | ![](renders/c-main-dark.png) |
| Busy | ![](renders/c-busy-light.png) | ![](renders/c-busy-dark.png) |
| Nothing selected | ![](renders/c-empty-light.png) | ![](renders/c-empty-dark.png) |
| Narrow, 600 by 400 | ![](renders/c-narrow-light.png) | ![](renders/c-narrow-dark.png) |
| Narrow and busy | ![](renders/c-busy-narrow-light.png) | ![](renders/c-busy-narrow-dark.png) |
| First run, no feeds | ![](renders/c-first-run-light.png) | ![](renders/c-first-run-dark.png) |
| No unread | ![](renders/c-nounread-light.png) | ![](renders/c-nounread-dark.png) |

Source: `design_c.slint`.

### How it meets the priorities

1. Readability: the largest text and the most space.
   Two-line titles show the whole headline more often.
   The dot adds an unread cue next to the bold title.
   The list shows about 9 rows at 700 pixels, against 11 in A.
2. Usability: a button sits near what it changes.
   Labeled buttons over the list and the view need no hover.
3. Discoverability: good.
   Only the three sidebar icons depend on tooltips, until the narrow rule drops the labels.
4. Themes: both drawn, same contrast as A.
5. Accessibility: the same as B for the icon buttons, and text names on the others.
   The reason of a disabled button shows on hover only.
   The row targets are the largest.
6. Platform: a unified toolbar over split panes is a macOS pattern (Mail, Notes).
   It is less usual on Linux.
7. Maintainability: the highest.
   The toolbar groups take the widths of the panes.
   A drag of a splitter moves the groups.

Interactions that are not visible, and the visible way to do them:

- Hover tooltip on the three sidebar icons, and on the icon-only buttons when the rule drops the labels: each action is in a menu.
- Splitter drag: the toolbar groups follow.
  There is no other way to size the panes, as today.

Weaknesses:

- The toolbar couples to the pane widths.
  Without the narrow-toolbar rule, the right buttons clip.
  The rule is more logic to build and test, and no test drives the `.slint` files.
- Below 360 pixels of view width, the "Syncing…" text is not shown, so only the spinner shows the state.
- Mixed icon-only and labeled buttons in one bar are less consistent.
- The icon-only buttons have the same hover-only cost as B.
  C also drops its labels at the narrow width, which is where labels help most, so a small window gets the same icon-only bar as B.
- It has the fewest rows on screen.

Custom components: the three toolbar groups and the dividers that continue into the toolbar.
A standard toolbar does not exist in std-widgets.

## Which choices combine freely

The designs are bundles.
These choices are mostly independent, and the owner can mix them.

- Text or icons: free.
  A text toolbar with B's headers works.
  Icons need a tooltip, and the narrow rule of C is the only part that depends on the layout.
- Pane headers: free.
  They add 32 pixels at the top of two panes, and they work with a text or an icon toolbar.
  C's toolbar groups already act as headers, so headers add little there.
- Row density: free.
  Compact, normal and comfortable rows are a height and a font size.
  The dot and the two-line title go with the larger rows.
- Hideable sidebar: free, with an extra cost.
  It needs the saved setting, the shortcut and the focus rule, with any toolbar.
  It does not combine with C's pane-aligned toolbar without more work, because the sidebar group would then need its own rule.
- Feed name in the article row, the contrast fixes, the 24 pixel chevron, the line length cap, the splitter color, the pane limit, the confirmation dialog and the menu map: the same in all three.

## Comparison

Notes on the table:

- A's toolbar has five buttons, B's and C's have six, because A leaves Open in Browser in the article, under the date.
- A has no pane header, so nothing names what the list shows.
  The feed name in each row says where an article comes from, not what the list is.
- The focus mark has 6.3:1 or more in all four styles in every design (the plain accent had 2.8:1 on the cupertino dark sidebar).
- A needs the shared fixes too: the pane limit, the keyboard splitters, Reset Pane Widths and the focus rule for the splitters.
  They are in B and C as well.
  So the cost gap between A and the others is the headers, the hide, the icons and the label rule, which is smaller than the setting alone suggests.
- At 600 pixels the first narrow render had a collision: the unread count touched the title ("Ars Technica12").
  The fix is in all designs: the count keeps its width and an 8 pixel gap, and only the title is cut.
- No design shows a disabled reason to a keyboard user.
  A reason shows on hover only.
  This is the same in A, B and C, and A's disabled Open in Browser button in the article view is no exception.
- In this Slint build, accessible names, roles and descriptions do not reach assistive technology, because the AccessKit bridge of the winit backend is off.
  This is so for today's app too.
  It counts against icon-only buttons most: B has seven, and C has three, and more when its labels drop.
- Text or icons is a free choice, but it brings the costs above: an icon-only button has a hover-only name and reason, and no accessible name in this build.

| Priority | A: text toolbar | B: icon toolbar, headers, hideable sidebar | C: toolbar over panes |
|---|---|---|---|
| 1 Readability | Same density as today, fixed contrast.<br>Nothing names the selection | Header names the selection, compact rows | Best: largest text, dot cue.<br>Fewer rows, nothing names the selection |
| 2 Usability | Few steps, Open in Browser under the date | Hide gives the list room, small toolbar.<br>Open in Browser moves to the toolbar | Buttons near their pane, labels where there is room |
| 3 Discoverability | Best, all text.<br>A disabled reason is hover-only | Weakest: 7 icons, names and reasons on hover only | Fair: 3 icons, and labels drop at the narrow width |
| 4 Themes | Both pass | Both pass | Both pass |
| 5 Accessibility | Names on buttons, so a keyboard user sees them.<br>No reason for a keyboard user, no accessible names in this build | Icons have no visible name for a keyboard user and no accessible name in this build.<br>No reason for a keyboard user | Same as B for the icons.<br>No reason for a keyboard user |
| 6 Platform | Fluent and GNOME habit.<br>On macOS: rounded text buttons | Matches macOS and GNOME.<br>On macOS: gray icon squares, and the checked toggle needs its bar and glyph (a normal button, so no accent fill) | Matches macOS, odd on Linux.<br>On macOS: unified-toolbar look, closest to macOS |
| 7 Maintainability | Lowest cost | One setting, one shortcut, one focus rule | Width-coupled toolbar, label rule |
| Narrow window (600 by 400, pane limit) | Panes 140 and 160 pixels, fits with cut text | Same, or list 295 pixels with the sidebar hidden | Same, labels drop |
| Narrow list (160 pixels) | Feed name drops, date shows | Same | Same |
| New saved setting | None | `sidebar_visible` | None |
| Largest weakness | Text width, no hide, no header to name the list | A sighted keyboard user gets no name and no reason for an icon button.<br>Refresh Feed's icon is obscure.<br>Open in Browser moves | Same icon cost as B for 3 icons, and for more when labels drop.<br>Width coupling.<br>No busy text below 360 pixels |

## Recommendation

Design A.

A is not the best design on readability, which is the first priority: C is, and B is next because its headers name the selection.
A is best on discoverability and on maintainability, and it needs no new saved setting.
I recommend A because the owner asked for a toolbar, menus and a cleaner look, and A does that with the fewest new rules.
A also takes every shared rule: the pane limit, the keyboard splitters, Reset Pane Widths, the contrast fixes and the focus mark.
A third option is A with B's pane headers: headers combine freely with any toolbar, and they fix A's unnamed list for the cost of 32 pixels of height.
Choose C if readability weighs most, and B if small windows matter, because only B gives the list 295 pixels at 600 pixels.
B costs a saved setting, a shortcut and a focus rule, its icons rely on tooltips, and it moves Open in Browser to the toolbar.

The fixes that apply to all three designs:

- Contrast: secondary text at 70% alpha, and selected-row text that is black or white by the accent, at 5.0:1 or more in four styles.
- The focus mark (pane border and splitter bar) is the accent mixed with the text color, 6.3:1 or more in all four styles.
- The chevron target is 24 pixels, with Lucide icons.
- The article body column is 680 pixels at most.
- The splitter line is the text color at 50% alpha, 3.9:1 or more.
- The pane limit: the article view keeps 290 pixels at least.
- Under a list width of 240 pixels the meta line shows the date only.
- Keyboard resize of each splitter, and View > Reset Pane Widths.
- Refresh All and Refresh Feed do not look alike, in the designs that use icons.
- The busy indicator has a label and the text "Syncing…".
- The confirmation dialog is a `Dialog`, and it names what goes with the removal.
- The menu map, and the tooltip wording.

## New rules

The spec does not give these.
I did not write them into the spec.

Each shared change is marked "needed" (a spec rule, the 600 pixel minimum or the WCAG 2.2 AA target asks for it) or "optional" (the owner can drop it).

| Shared change | Status | Reason |
|---|---|---|
| Menu map, toolbar buttons, tooltips, busy indicator, confirmation dialog | needed | Spec rules |
| Pane limit (290, 160 and 140 pixels) | needed | The 600 pixel minimum leaves the view 50 pixels without it |
| Keyboard splitters and View > Reset Pane Widths | needed | The owner chose "keys and reset" |
| Secondary text at 70% alpha, selected-row text by accent | needed | WCAG 1.4.3 |
| Splitter line at 50% alpha | needed | WCAG 1.4.11 |
| 24 pixel chevron target, Lucide chevrons | needed | WCAG 2.5.8 |
| Open in Browser as a normal button (A) | needed | The cupertino primary button has about 3.0:1 |
| Toolbar inside the key scope | needed | N and L must keep working |
| Reason texts | needed | The spec asks for a reason and gives none |
| Article body column of 680 pixels | optional | Line length, not a WCAG rule |
| 12 pixel minimum text | optional | Today's 11 pixel date and count |
| 20 pixel article title | optional | Hierarchy |
| Empty article list text, and the first-run texts | optional | The spec has no text for these states |
| Shortcut Control+0 for Reset Pane Widths | optional | The item works without it |
| Shortcut Control+Alt+S for Show Sidebar | optional | B only, the item works without it |
| Keys N and L shown in the Article menu | optional | See "Open points for the owner" |
| Feed name in each article row | optional | Context in a folder list |
| Article menu, and Refresh in View | optional | The owner named Edit and View |

| Rule | Needed by | Detail |
|---|---|---|
| Pane limit: article view at least 290 pixels, list at least 160, sidebar at least 140 | A, B, C | Applies when the app restores the widths and when a splitter drags.<br>The saved widths stay as they are |
| Keyboard-focusable splitters, 16 pixel steps with Left Arrow and Right Arrow, within the pane limit | A, B, C | Tab order: toolbar, panes, first splitter, second splitter.<br>Slider role, label and value, as above |
| View > Reset Pane Widths, shortcut Control+0 optional | A, B, C | Sets the sidebar to 220 pixels and the list to 320 pixels.<br>Saves them as Quit does |
| Saved setting `sidebar_visible`, default `true` | B | One new key in `ui_state`.<br>Quit and window close save it, as they save the pane widths |
| Shortcut Control+Alt+S for Show Sidebar | B | `S` is free in the Keyboard section.<br>Finder and Pages use Option+Command+S |
| Fixed accessible name "Sidebar" on the toggle, with a checked state | B | The tooltip and the menu label follow the state |
| Sidebar menu item titled "Hide Sidebar" or "Show Sidebar", no check mark | B | The title follows the state, as the native macOS menu bar does |
| Focus rule for a hidden sidebar | B | Left Arrow does nothing while the sidebar is hidden.<br>Hiding it with the focus in it moves the focus to the article list |
| Selection kept while the sidebar is hidden | B | Hiding does not change the selected feed or folder.<br>Next Unread can still select a feed or folder that the hidden sidebar holds.<br>Edit stays enabled, because the confirmation dialog names the item |
| Toolbar inside the key scope | A, B, C | N, L, J, K and the arrows keep working while a toolbar button has focus |
| Menu `shortcut` of N and L | A, B, C | To show N and L in the Article menu, each menu item needs the same key as its `KeyBinding`.<br>Without this, the menu shows no key |
| Tooltip on a disabled toolbar button | A, B, C | The spec asks for it.<br>A disabled `Button` takes no focus, so the reason shows on hover only.<br>Check that the `Tooltip` gets the pointer over a disabled `Button` in the build |
| Empty article list text: "Select a feed, folder or source to see its articles." | A, B, C | Shown in the article list when nothing is selected.<br>The spec has no text for this state |
| First-run texts: "No feeds yet. Use Add Feed or Import OPML." in the sidebar, "No articles yet." in the list | A, B, C | Shown with zero feeds.<br>The spec has no text for this state |
| Selected-row text color by the lightness of the accent | A, B, C | A shared row component, so that the text meets 4.5:1 in every style |
| Reason texts | A, B, C | The table in "Tooltip wording".<br>The spec gives none |
| Icon-to-text rule below a width | C | The list group below 300 pixels, the view group below 200 pixels.<br>The busy text shows at 360 pixels or more of view width |
| Escape key in the confirmation dialog | A, B, C | `Dialog` has none, so the dialog adds a `KeyBinding` as the rename dialog does |
| Edit and Article as menu names | A, B, C | The spec names Edit and View only.<br>Article is a new menu title |

## Open points for the owner

None.
The owner answered the three earlier points; see "Chosen".

## Risks

Step back: the owner asked for a cleaner look, a toolbar and menus.
The spec already holds each of those, and A needs no saved setting beyond the spec.

- First build check: a `Tooltip` shows over a disabled `Button`.
  The rule that a disabled toolbar button has a reason tooltip rests on it.
  If it fails, wrap the button in a `Rectangle` and put the `Tooltip` last, as the sidebar rows do, and check again.
- Build check: the menu shortcuts N and L, if shown, do not fire while a text field has focus.
- Build check: in cupertino dark, the sidebar toggle shows its glyph and bar, and the focus mark shows on every pane.
- B adds a saved setting, a shortcut, a focus rule and a hide state for one pane.
  That is the most that grew past the request.
  A plan can split it: build A first, and add the hideable sidebar as a later task.
- C couples the toolbar to the pane widths.
  It adds logic that no test runs today, because no test drives the `.slint` files.
- The pane limit is new logic in every design, and it changes what a restored width means.
  At 600 pixels the panes are small.
  A larger minimum window width is the alternative, and it changes the spec.
- Tooltips show on hover only in Slint, and a disabled button takes no focus.
  A keyboard user sees a reason in no tooltip.
  The menus show the disabled state.
  The accessible description reaches no screen reader in this build, because the AccessKit bridge is off.
- The contrast figures for a tooltip are for the drawing.
  The real `Tooltip` takes its colors from the style, and I check them at build time.
- Translated or larger text is not drawn.
  A has the widest toolbar, B the narrowest.
  C's rule drops labels first.
- A static drawing stands for the native menu bar and for the tooltips.
  The real menu may differ in spacing and in how a disabled item looks.
- The renders use sample data and the default accent for the style.
  A system accent in another color changes the selected-row pairs.
- A cheaper path to most of the gain: ship design A, and keep the headers and the hideable sidebar for a later change.
  The fixes for all three designs cost little.

## Files

- `common.slint`: the shared sample data and row components.
- `design_a.slint`, `design_b.slint`, `design_c.slint`: one design each.
- `menus.slint`, `confirm.slint`: the menu map and the dialog.
- `icons/lucide/`: the Lucide icons that the designs use, with the license file.
- `renders/`: the PNG screenshots.

The screenshots come from `slint-viewer --edition 1.19 --style fluent-light` and `fluent-dark`, with `--component` for each state.

## Chosen

**Design B, with C's blue unread dot in the article rows.**

B keeps its compact rows, its pane headers, its icon toolbar and its hideable sidebar.
An unread row has the 8 pixel dot before its title, as C draws it, and the title stays bold.
The `*b-*` renders and the `cupertino-b-*` renders draw B with the dots.
A and C stay in this page as the record of what was weighed.

Unread dot contrast, on the pane colors (see the contrast table):

| Pair | Fluent light | Fluent dark | Cupertino light | Cupertino dark |
|---|---|---|---|---|
| Dot (accent) on a normal row | 6.0 | 9.5 | 4.4 | 3.0 |
| Dot on the selected row (selected-row text color on accent) | 6.3 | 11.7 | 5.0 | 5.0 |

All eight pairs are 3:1 or more, which is the target for a non-text mark.
The cupertino dark pair on a normal row is the lowest, and it is near the limit.
The bold title carries the unread state as well, so the dot is a second cue.

The owner's answers:

- The menu with Rename Folder, Remove Feed and Remove Source is named Edit.
  The menus are File, Edit, View and Article.
- The Article menu shows N and L as the shortcuts of Next Unread and Mark All Read.
  Build check: these shortcuts must not fire while a text field has focus.
- No Narrower or Wider items in View.
  The splitter gap stays as recorded: the drag target is 5 pixels wide, under the 24 pixel minimum of WCAG 2.2 (2.5.8), and a pointer user who cannot drag has no way to a width other than the default.
  The keys and Reset Pane Widths are the only other ways.
- The optional extras in "New rules" stay as drawn in B: the 680 pixel body column, 12 pixel minimum text, the 20 pixel article title, the empty-list and first-run texts, Control+0, Control+Alt+S, and the feed name in each row.

Renders of the chosen design (fluent, then cupertino; each in light and dark):

| State | Fluent | Cupertino |
|---|---|---|
| Main | `renders/b-main-*.png` | `renders/cupertino-b-main-*.png` |
| Busy | `renders/b-busy-*.png` | `renders/cupertino-b-busy-*.png` |
| Narrow, 600 by 400 | `renders/b-narrow-*.png` | `renders/cupertino-b-narrow-*.png` |
| Sidebar hidden | `renders/b-sidebar-hidden-*.png` | `renders/cupertino-b-sidebar-hidden-*.png` |

![B main, fluent light](renders/b-main-light.png)
![B main, cupertino dark](renders/cupertino-b-main-dark.png)

### Rules that B needs, for the spec

- Menus: File (Add Feed…, Import OPML…, Quit), Edit (Rename Folder…, Remove Feed, Remove Source), View (Hide Sidebar or Show Sidebar, Refresh All, Refresh Feed, Reset Pane Widths), Article (Next Unread, Mark All Read, Open in Browser).
  The enabled rules are in "Menu map".
- Shortcuts: Control+N, Control+Shift+O, Control+Q, Control+R, Control+Shift+R, Control+0 for Reset Pane Widths, Control+Alt+S for the sidebar.
  The Article menu shows N and L.
- Toolbar: seven icon-only buttons (sidebar toggle, Add Feed, Refresh All, Refresh Feed, Next Unread, Mark All Read, Open in Browser), with the icons and the fixed names in "Design B".
  A disabled button has the tooltip texts in "Tooltip wording".
  The busy indicator is a spinner with the label "Sync running" and the text "Syncing…".
- Pane headers: "Feeds" with the unread total over the sidebar, and the name of the selection with its unread count over the list.
- Rows: sidebar 32, 28 and 26 pixels, article rows 48 pixels, the feed name in the meta line, and the unread dot before a bold unread title.
  Below a list width of 240 pixels the meta line shows the date only.
- Pane limit: the article view keeps 290 pixels at least, the list 160 pixels and the sidebar 140 pixels.
  It applies when the widths restore and when a splitter drags.
- Splitters: keyboard focus, slider role, 16 pixel steps with Left Arrow and Right Arrow, the focus mark of the contrast table, and Reset Pane Widths in View.
- Sidebar: the new saved setting `sidebar_visible`, default `true`, saved on Quit and on window close.
  The toggle has the accessible name "Sidebar" with a checked state.
  The menu item title follows the state, with no check mark.
  Left Arrow does nothing while the sidebar is hidden.
  Hiding it with the focus in it moves the focus to the article list.
  The selection stays.
- Colors: secondary text at 70% alpha, selected-row text by the lightness of the accent, the splitter line at 50% alpha, and the focus mark of the contrast table.
- The chevron target is 24 pixels.
- The article body column is 680 pixels at most.
- Removal: a dialog with Cancel (the initial focus) and Remove, Escape cancels, and the text names the item and what goes with it.
  The removal is local.
- Keys: the toolbar sits inside the key scope, so N, L, J, K and the arrows work while a toolbar button has focus.
- Texts: the empty-list text, the first-run texts and the reason texts of this page.
