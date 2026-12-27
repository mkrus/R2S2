# Main window

The main window of the app: its menus, its toolbar, and its three panes.
The sidebar, the article list and the article view sit side by side.
Code: `crates/r2s2-slint/ui/*.slint`, `crates/r2s2-slint/src/app.rs` and `crates/r2s2-core`.

## Behavior

### Layout

- The window has a minimum size of 660 by 400 pixels, and a preferred size of 1100 by 700.
  The minimum width is the sum of the three pane minimums and the two splitters.
- The panes run left to right: sidebar, article list, article view.
  The article view takes the remaining width.
  While the sidebar is hidden, the panes are the article list and the article view.
- A splitter sits between the sidebar and the article list, and another between the article list and the article view.
  While the sidebar is hidden, the first splitter is not shown and takes no keyboard focus.
  Dragging a splitter, or pressing an arrow key on a focused splitter, sets the wanted width of the pane on its left.
  The width stays within the limits below.
  A move starts from the shown width, and stops where a limit would break, on either side.
  After a move, the wanted width of each shown side pane becomes its shown width.
  So a move never changes the other side pane on screen.
- The app saves the pane widths, whether the sidebar shows, and the window size, and restores them at the next start.
  A restored window size below the minimum is raised to the minimum.
  Each side is raised on its own.
  The saved values stay as they are until the next save.
  The saved keys are `sidebar_width`, `article_list_width`, `sidebar_visible`, `window_width`, `window_height` and `window_maximized`.
  `sidebar_visible` is "true" or "false".
  A missing or invalid value restores `true`.
- Quit and window close save the wanted widths, `sidebar_visible`, and the window size and maximized state.
  A restore or a window resize never changes a saved width.
  Reset Pane Widths saves nothing at once, and the next Quit or close saves.
- Hiding the sidebar does not change the selection.
  The sidebar takes no width once it is hidden, and its wanted width stays.
  A splitter move leaves that wanted width as it is.
  The list and the view share the room.
- Hiding the sidebar sets the focused pane to the article list, only when the sidebar was the focused pane.
  When the article list or the article view was the focused pane, it stays so.
  That covers the menu item, Control+Alt+S and the toolbar button.
  If the keyboard focus is in the sidebar or in the first splitter, it moves to the article list.
  Showing the sidebar leaves the focused pane and the keyboard focus as they are.
  That holds for the View item, Control+Alt+S and the Sidebar button.
  "Select “<feed>” in Sidebar" and Add Feed make the sidebar the focused pane.
- The sidebar can hide.
  The View item, Control+Alt+S and the Sidebar button of the toolbar hide and show it.
  "Select “<feed>” in Sidebar" and Add Feed also show the sidebar.
- Hiding and showing the sidebar animate.
  The sidebar width goes to 0, or back to its shown width, in about 180 milliseconds with an ease-out curve.
  The article list and the article view slide along with the edge of the sidebar.
  The article list keeps its width, and the view takes the rest.
  The sidebar clips its rows to its width, so nothing draws outside it.
- The state of a hidden sidebar applies at once, at the start of the animation.
  Its rows, its splitter, its header and its [message block](#message-block) take no click, no Tab focus and no key.
  The focus rules of Hiding the sidebar apply at once.
- A toggle during the animation turns it back from the width it has.
- Only the View item, Control+Alt+S and the Sidebar button animate.
  A splitter drag, a splitter key move, a window resize and the start of the app do not.
- When the system asks for reduced motion, the sidebar hides and shows at once.
- The animation never changes the wanted widths or the saved widths.
  The shown widths are the widths that the panes end with.
- The default widths are 220 pixels for the sidebar and 320 pixels for the article list.
- The app keeps a wanted width for the sidebar and for the article list.
- At start, and when the window size changes, the shown widths are the wanted widths within the limits.
  The article view keeps at least 290 pixels.
  The article list shrinks first, down to 180 pixels.
  The sidebar shrinks next, down to 180 pixels.
  At the minimum window width, the sidebar is 180 pixels and the list is 180.
  The limits do not count the splitters, whose width is in the design page.
  When the window grows, the panes return toward the wanted widths.
- Reset Pane Widths sets the wanted widths to 220 pixels and 320 pixels.
  The shown widths follow, within the limits.
  It does not change whether the sidebar shows.
  The View has no Narrower or Wider items.
- Each splitter takes keyboard focus.
  Left Arrow and Right Arrow move the focused splitter by 16 pixels, within the limits.
  They do not move the pane focus.
- An unfocused splitter shows a 1 pixel line in the text color at 50% alpha.
  A focused splitter shows a 3 pixel bar in the focus mark color in its place.
  No pane shows a border.
  The focused pane shows its focus by the selected row, as the Sidebar and Article list sections say.
  A focused pane with no selected row shows no focus.
  While the article view is the focused pane, neither list is, so both selected rows show on gray.
  The article view shows no focus mark of its own.
  A click anywhere in the sidebar or the article list makes that pane the focused pane.
  That covers a row, a chevron, a header and empty space.
  It takes the keyboard focus from a toolbar button or a splitter, too.
  A right-click on an article row does not make the list the focused pane.
  The two header buttons and the Star button are the exception: a click on one does not change the focused pane, also while a header button is disabled.
  So are the [message block](#message-block) and its button.
  The focus mark is the accent mixed half and half with the text color.
  It meets 3:1 on the pane colors.
- A splitter has the slider role.
  Its labels are "Resize sidebar" and "Resize article list".
  Its minimum and maximum are the bounds of a move, for the current window size.
  Its value is the shown width in pixels.
  The increment and decrement actions move it by 16 pixels.
- The window has a toolbar over the panes.
  The panes fill the height under the toolbar.
- The sidebar and the article list each have a header over their rows.
  The sidebar header shows "Feeds" in bold on its first line.
  The total unread count is on a second line below it, smaller and in the secondary text color.
  The sidebar header has no buttons.
  The total is the unread articles over all feeds of all sources, with each feed counted once.
  The list header shows the name of the selection in bold on its first line, or "No selection".
  Its unread count is on a second line below it, smaller and in the secondary text color.
  With "No selection", the header shows no count.
  Both headers are 52 pixels high, so the lines under them are level.
  The name is 13 pixels and the count is 12 pixels.
  In a narrow list, the name is cut with an ellipsis, and the header buttons keep their size.
  The count is the unread articles in the list shown, not counting an unstarred row that stays in the Starred list.
  It is the same number as the count of the selected row in the sidebar.
  The article view has no header.
- The list header holds two buttons, in this order: Mark All Read, then the filter button.
  They sit at the right end of the header, in one rounded group.
  The group is 36 pixels high and has a 1 pixel border.
  A button is 36 pixels wide.
  The icon of Mark All Read is `check-check`, and the icon of the filter button is `list-filter`, both from the Lucide set.
  The icon of the filter button shows on a filled disc while the filter is on, and with no disc while it is off.
  The disc is in the text color, and the icon on it is in the pane color.
  A button has no frame of its own, and shows a tint on hover and while pressed.
  A disabled button draws its icon dimmer.
  A button with the keyboard focus shows a focus ring.
- An article row has a fixed height, as the Article list section says.
- In the sidebar, an unread count keeps its width, and only the title is cut.
- With nothing selected, the list shows "Select a feed, folder or source to see its articles."
  With no feeds, the sidebar shows the Starred row, and below it "No feeds yet. Use Add Feed or Import OPML."
  With no feeds, the list shows "No articles yet."
  While the filter leaves the list empty, and the selection holds at least one article, read or unread, the list shows "No unread articles."
  A selection with no articles at all shows "No articles yet."
- No text in the window is smaller than 12 pixels.

### Menu bar

- The window uses Slint's `MenuBar`, with four menus: File, Edit, View and Article.
  On macOS it is the native menu bar.
- File holds, in this order: "Add Feed…" (Control+N), "Import OPML…" (Control+Shift+O), "Export OPML…", a separator,
  "Add FreshRSS Account…", "Enter API Password…", a separator, and "Quit" (Control+Q).
  Export OPML… has no shortcut key.
  Quit saves everything that closing the window saves, then closes the app.
- Edit holds Rename Folder…, Remove Feed, Move to Folder, Copy Feed URL and Remove Source.
  Copy Feed URL sits right after Move to Folder.
  It has no shortcut key and no ellipsis.
- Move to Folder is a submenu in the Edit menu, and also in the context menu of a feed row.
  The Edit item sits right after Remove Feed.
  It acts on the selected feed, and is disabled unless the selected row is a feed.
  So a folder, a source, the Starred row or no selection disables it.
  The submenu lists the folders of the source of the feed in sidebar order, then "Unfiled" last.
  It has no separator before "Unfiled".
  Two folders can share a name, because an OPML import does not dedupe, and their entries keep the sidebar order.
  It always lists "Unfiled", also when the sidebar shows no row for it.
  The current folder of the feed is listed and shown disabled, so a feed in no folder shows "Unfiled" disabled.
  Choosing an entry moves the feed, with the rules of a move in the Sidebar section.
  The submenu follows the folders, so a rename of a folder or a move changes it.
  The move has no keyboard shortcut.
  The submenu of the context menu lists the same entries, with the same order, the same disabled entry and no separator.
  It lists the folders of the source of its own row.
  Choosing an entry moves the feed of that row, with the rules of a move in the Sidebar section.
- View holds the sidebar item (Control+Alt+S), the filter item (Control+Shift+H), the images item, Refresh All (Control+R), Refresh Feed (Control+Shift+R) and Reset Pane Widths (Control+0).
- Article holds Next Unread (N), Mark All Read (L), Open in Browser (O), Star (S) and Mark as Unread (U), then a separator, Mark Below as Read, Select “<feed>” in Sidebar, Mark All Read in “<feed>” and Copy Article URL.
  N, L, O, S and U are the keys of the Behavior > Keyboard section, so each menu item has the same key as its key binding.
  N, L, O, S and U do not fire while a text field of a dialog has focus.
  The four items after the separator have no key.
  The Article menu has no other separator.
- Mark Below as Read, Select “<feed>” in Sidebar, Mark All Read in “<feed>” and Copy Article URL act on the open article, as Star does.
  They do what the context menu items of the same name do.
  Each is disabled while no article is open.
  Each is also disabled when the context menu item would be disabled on the row of the open article.
  With no article open, the two titles with a feed name are "Select Feed in Sidebar" and "Mark All Read in Feed".
  With an article open, they hold the quoted feed name of that article.
  "Mark Below as Read" is disabled when the open article has no row in the list, because nothing is below.
  They give a keyboard user a path to these actions, because an article row takes no keyboard focus.
- Each action appears in one menu.
  Open in Browser, Star and Mark as Unread also appear in the context menu of an article row.
  Mark Below as Read, Select “<feed>” in Sidebar, Mark All Read in “<feed>” and Copy Article URL appear in the Article menu and in the context menu of an article row, as Move to Folder does.
  Copy Feed URL appears in the Edit menu and in the context menu of a feed row.
  It has no toolbar button, and is not in the Article menu or in the context menu of an article row.
- The sidebar item is one item with no check mark.
  Its title is "Hide Sidebar" while the sidebar shows, and "Show Sidebar" while it hides.
- The Star item has no check mark.
  Its title is "Star" on an article that is not starred, and "Unstar" on a starred one.
  With no article open, the title is "Star" and the item is disabled.
- The Mark as Unread item has no check mark.
  Its title is "Mark as Unread" on a read article, and "Mark as Read" on an unread one.
  With no article open, the title is "Mark as Unread" and the item is disabled.
- The filter item has no check mark.
  Its title is "Show Read Articles" while the list shows unread articles only, and "Hide Read Articles" while it shows all.
  With nothing selected, the title is "Hide Read Articles", the item is disabled, and the key does nothing.
- The images item turns article images off and on, and has no shortcut key.
  It has no check mark.
  Its title is "Hide Images" while images are on, and "Show Images" while they are off.
- Each shortcut uses `Control`, which Slint maps to Command on macOS, except N, L, O, S and U.
  No new shortcut takes a key that the Behavior > Keyboard section already uses.
- Add Feed, Import OPML, Quit and Reset Pane Widths are always enabled.
  So are the sidebar item and the images item.
- Export OPML is disabled while the Local source has no feed.
- "Add FreshRSS Account…" opens the [Add FreshRSS Account dialog](#add-freshrss-account-dialog).
  It is disabled while an account exists.
- "Enter API Password…" opens the [Enter API Password dialog](#enter-api-password-dialog), which signs in again.
  The app saves the new sign-in only when it succeeds.
  The local data stays.
  It is disabled while no account exists.
- The Edit items stay enabled while the sidebar is hidden.
- A menu item is disabled while its action cannot run.
- A menu item that needs more input ends in an ellipsis: Add Feed…, Import OPML…, Export OPML…, Add FreshRSS Account…,
  Enter API Password… and Rename Folder….
  Remove Feed and Remove Source have none, because a confirmation asks for no input.

### Toolbar

- The window has a toolbar over the panes.
- The toolbar has six icon-only buttons, in this order.
  They are Sidebar, Add Feed, Refresh All, Refresh Feed, Next Unread and Open in Browser.
  Mark All Read is a header button of the article list, as the Layout section says.
  Import OPML, Export OPML, Quit, Rename Folder, Remove Feed, Move to Folder, Copy Feed URL and Remove Source are in the menus only.
  The context menu of a sidebar row keeps the removal, rename, Move to Folder and Copy Feed URL items.
  The context menu of an article row has its own items.
- Open in Browser is in the toolbar, in the Article menu, in the title of the article view and in the context menu of an article row only.
- The Sidebar button is a normal button that toggles the sidebar.
  Its accessible name is always "Sidebar", with a checked state.
  Its icon alone shows the state, with no fill color and no mark under it.
  The icon is `panel-left-close` while the sidebar shows, and `panel-left-open` while it hides.
  Its tooltip is "Hide Sidebar" while the sidebar shows, and "Show Sidebar" while it hides.
- Each toolbar button and each header button has an accessible label with its name.
  An enabled button has a tooltip with its name.
  For the filter button, the name in the tooltip is the text of the menu item.
- A disabled toolbar button and a disabled header button have a tooltip with two lines.
  The first line is the name in bold, and the second line is the reason.
  Its accessible description is the reason, only while the button is disabled.
- The reason texts are these.
  Refresh All and Refresh Feed, while a sync runs: "A sync is running."
  Refresh Feed, with no feed selected: "Select a feed first."
  When two reasons hold, the sync reason shows before the selection reason.
  Mark All Read and the filter button, with nothing selected: "Select a feed, folder or source first."
  Open in Browser, with no article selected: "Select an article first."
  Open in Browser, when the article has no link: "This article has no link."
  When both hold, "Select an article first." shows first.
  Next Unread, with no unread article: "No unread articles."
- A disabled toolbar button and a disabled header button take no keyboard focus, and a tooltip shows on hover only.
  A keyboard user sees the disabled state in the menus.
- The toolbar, the header buttons and the Star button sit inside the key scope.
  N, L, J, K and the arrow keys work while a toolbar button, a header button or the Star button has focus.
  N, L, O, S and U also work while a splitter has focus.
- Tab moves through the enabled toolbar buttons from left to right.
  Then it moves to the key scope that holds the panes, then to Mark All Read, then to the filter button, then to the Star button, while it shows, then to the first splitter, then to the second splitter.
  A disabled header button is not in the order.
  With the sidebar hidden, only the second splitter is in the order.
  Shift+Tab goes back.
- A focused toolbar button or header button that becomes disabled gives the keyboard focus back to the key scope.
  An example is Refresh All when a sync starts.
  The pane that last had focus then keeps working.
- Enter and Space activate the focused button.
  Return on a focused toolbar button, header button or Star button activates that button only, and does not run Open in Browser.
- The icons come from the Lucide set, which has an open license.
  The app copies of the icons and the license file of the set are in `crates/r2s2-slint/ui/icons/lucide/`.
  The build embeds the icons in the binary.

### Actions

- The menus, the toolbar, the list header and the context menu of an article row offer only these actions.
  Add Feed, Import OPML, Export OPML, Add FreshRSS Account, Enter API Password, Quit, Open in Browser, Star, Mark as Unread, Next Unread, Mark All Read, Mark Below as Read, Select in Sidebar, Mark All Read in a feed, Copy Article URL, Remove Feed, Move to Folder, Copy Feed URL, Rename Folder, Remove Source, Refresh All, Refresh Feed, the sidebar toggle, the unread filter toggle, the images toggle and Reset Pane Widths.
  Search is not part of this area.
- Copy Feed URL puts the feed URL on the clipboard.
  The feed URL is the URL that the app stores for the feed.
  For a Local feed, the app fetches that URL.
  For a FreshRSS feed, a [FreshRSS sync](freshrss.md#sync) stores it, and the server fetches the feed.
  The stored URL of a FreshRSS feed can [differ from the URL on the server](freshrss.md#feeds-and-sources).
  Copy Feed URL copies the full stored URL unchanged, query string included, with no link check.
  Copy Feed URL shows no confirmation and no message.
  Copy Feed URL changes no selection, no open article and no focused pane.
- Copy Feed URL in the Edit menu acts on the selected feed, and is disabled unless the selected row is a feed.
  In the context menu it acts on the feed of the row that the menu opened on.
- Copy Feed URL is enabled for every feed, of the Local source and of the FreshRSS source.
  It stays enabled while a sync runs, and while the [Remove Source dialog](#remove-source-dialog) sends.
- Each action that already has a keyboard key or a context menu entry keeps it.
  The menu, the toolbar and the header buttons call the same code as the key and the context menu.
- Open in Browser uses the same check as a click on a link in the body, which the Article view section states.
  That covers the menu item, the toolbar button, Return, O and the title click.
  The context menu item of an article row also runs Open in Browser.
  Open in Browser stays enabled for a link that fails the check, and it has no new reason text.
- An action that cannot run shows as disabled, in the menu, in the toolbar and in the list header.
  The Behavior > Menu bar line "A menu item is disabled while its action cannot run" covers the menus only.
  No menu item and no status line shows the reason, because only a toolbar button and a header button have a tooltip.
  The toolbar button or header button of a disabled action has a tooltip with the reason, as the Toolbar section says.
- The app offers no Feedly login.
  The app makes the local source (id 1), and a FreshRSS source for a FreshRSS account.
- Remove Feed and Remove Source ask for confirmation first, from the menus and the context menu.
  A small dialog names the feed or the source that the action acts on, and says what goes with it.
  It has Remove and Cancel buttons.
  For the FreshRSS source it is the [Remove Source dialog](#remove-source-dialog), which also sends the pending marks.
  Cancel has the initial focus, so Enter does not remove.
  Escape cancels.
  When starred articles go with it, a line says how many: "N starred articles go with it." for 2 or more, and "1 starred article goes with it." for one.
  With none, the dialog has no such line.
  The app counts them when it opens the dialog.
  The count line comes after the lines that name the feed or the source and say what goes with it.
  The removal is local, and the dialog says so, after the count line: "This removes it from R2S2 only."
- Remove Feed, Rename Folder and Remove Source in the menus act on the selected sidebar row.
  In the context menu they act on the row that the menu opened on, and do not change the selection.
  Each is disabled unless the selected row is of its kind: a feed, a folder or a source.
  Remove Source is also disabled for the local source (id 1), as the context menu is.
  Rename Folder is also disabled for the synthetic "Unfiled" folder (id -1), in the menus and the context menu.
  While the [Remove Source dialog](#remove-source-dialog) sends, Remove Feed and Remove Source are also disabled.
  That holds for every source, in the menus and the context menus.
- Remove Feed, Move to Folder and Rename Folder are disabled for the feeds and folders of the FreshRSS source.
  That covers the menus and the context menus.
- Move to Folder in the Edit menu acts on the selected feed, and is disabled unless the selected row is a feed.
  In the context menu it acts on the row that the menu opened on, and does not change the selection.
  A disabled item shows no reason, as the line "No menu item and no status line shows the reason" says for every menu item.
- Mark All Read is disabled only when nothing is selected.
  That line is about the Mark All Read item.
  "Mark All Read in “<feed>”" is a separate action with its own rules.
- Mark All Read marks the articles of the selection as read.
  Its articles for the Starred row are every article that the list shows, as the Article list section says.
  It then selects the next sidebar row of the same kind with unread articles: a folder after a folder, a source after a source, a feed after a feed.
  With the Starred row selected, it selects no other row.
  The "Unfiled" folder is a folder.
  The search starts after the selected row, follows the sidebar rows in order, and wraps at the end.
  It looks only at the rows the sidebar lists, so a feed in a collapsed folder or source is not a candidate.
  When the sidebar does not list the selected row, such as a feed in a collapsed folder, the search starts at the top.
  The new row is selected as a click on it selects it, and its first unread article opens.
  The sidebar scrolls to the new row.
  When no other row of that kind has unread articles, the selection stays, and the list shows its articles as read.
  The menu item, its header button and L all do this.
  It can select a row that a hidden sidebar holds.
  The pane focus does not change.
- Open in Browser is disabled when no article with a link is selected.
  Closing the article, by any path, disables it.
  In the context menu it is disabled when the article of the row has no link.
- Star is disabled when no article is open.
  It has no reason text, and no tooltip gives one.
  Closing the article, by any path, disables it.
  The context menu item of an article row is always enabled.
- Mark as Unread is disabled when no article is open.
  It has no button, no reason text, and no tooltip that gives one.
  Closing the article, by any path, disables it.
  The context menu item of an article row is always enabled.
- Refresh All sends `SyncCommand::RefreshAll`.
  Refresh Feed sends `SyncCommand::RefreshFeed` for the selected feed.
  Refresh All, and Refresh Feed on a FreshRSS feed, run a FreshRSS sync.
  The app cannot make the server fetch a feed.
- Refresh Feed is disabled when no feed is selected.
- Refresh All and Refresh Feed are disabled while the sync state is running.
  Their shortcut keys do nothing then.
- A key that runs an action follows the enabled state of the action.
  When the action is disabled, the key does nothing.
  This covers N, L and the new shortcuts.
- Next Unread is disabled when no article in any feed is unread.
  With the Starred row selected, it is disabled when no starred article is unread.
  With a source selected, it looks in that source's article list first, as it does for a folder today.
  When none of them is unread, it moves on to the next feed or folder with unread articles, counted from the selected source.
  A feed row or a folder row counts as having unread articles only when it holds an unread article other than the open one.
  With another unread article in the list, Next Unread selects it, the wrap included.
  With none in the list, it goes on to the next row that has one, and never back to the open article.
  With no other unread article anywhere, it stays enabled, because an unread article exists, and does nothing.
  It can select a feed or folder that a hidden sidebar holds.

### Sidebar

- The sidebar lists the Starred row, then sources, folders and feeds as one flat list.
  An account adds a source with the name "FreshRSS" next to the Local source, so the sidebar shows both source headers.
  A source header shows only when there are two or more sources.
  The Starred row is not a source header.
- The sidebar has a fixed row "Starred" above the first source.
  The row is there with one source and with several, and with no feeds.
  With no feeds, the row stays at the top, and the text "No feeds yet. Use Add Feed or Import OPML." shows below it.
  It is outside every source, has no chevron and no context menu, and a collapsed source never hides it.
  The Starred row is a row of its own kind, not a feed, a folder or a source.
  A click on it selects it, and shows the starred articles of every feed, read ones too.
  The click opens the first unread article of the list, else the top article, as a click on a feed row does.
  The row shows its unread count, hidden at zero.
  The count is the unread starred articles over all feeds.
  The total unread count in the sidebar header does not include the Starred count, so no article counts twice.
  A key step in the sidebar can select the row: it is the first row in the order of Up Arrow, Down Arrow, J and K.
  The row is selectable for accessibility and reports its selected state.
  It looks as a selected feed row does, in the focused pane and in another pane.
- Each row shows a title and, when it is above zero, an unread count.
  A feed row shows the icon of its feed before the title.
  A folder row, "Unfiled" included, shows a folder icon before the title.
  A source header row has no icon.
  These rules hold with one source and with two or more.
- A click on a folder row or a feed row selects it.
  A click on a source row selects the source, and expands or collapses it.
  A click on the chevron of a source or a folder only expands or collapses it.
  The chevron is a 24 pixel click target.
- A click on any row also opens an article of the list that it shows.
  That article is the first unread article, in the order the list shows.
  A click on a folder, the "Unfiled" folder or a source opens the first unread article of the list it shows, and nothing when the list is empty.
  A feed keeps the fallback to the top article.
  An empty list opens nothing.
  The article opens as a click on its row does: the view shows it, the list scrolls to it, the app saves `selected_article_id`, and the article becomes read.
  A click on the selected row loads the list again, and opens the first unread article.
  A click on a chevron opens no article.
  A click makes the sidebar the focused pane, and the article that opens does not move the pane focus.
- A selection of a sidebar row, by a click or a key step, closes the open article first.
  "Select “<feed>” in Sidebar" and Add Feed make such a selection too.
- A key step that moves selects the row and shows its list, and a step that cannot move does nothing.
  A step that cannot move is not a selection.
  It does not select the row again, does not load the list again, and does not close the open article.
  It marks no article read, and the kept rows stay.
  A step cannot move when it ends on the selected row, which is the first or the last row.
  The step skips source rows in the direction of the step.
  A step that ends on a source row selects nothing.
  A click on the selected row is not a step, and loads the list again.
  A key step opens no article, and marks nothing read.
- The context menu of a row holds Remove Source, Rename Folder…, or the items of a feed row, by row kind.
  A feed row holds Remove Feed, Move to Folder, a separator, and "Copy Feed URL".
  The context menu of the FreshRSS source header holds "Enter API Password…", a separator, and "Remove Source".
  Move to Folder is a submenu, and the Menu bar section states its entries.
  The local source (id 1) has no context menu.
  For the "Unfiled" folder, Rename Folder… is shown disabled.
- Feed rows, folder rows and source rows are selectable for accessibility, and report their selected state.
- Removing a feed clears the feed, the article and the article view on screen when that feed is selected.
  When a folder or a source is selected, the article list reloads.
  It then no longer shows the articles of the removed feed.
  If the open article belongs to the removed feed, it closes.
  An open article of another feed stays open.
  When it removes the last feed of the selected "Unfiled" folder, the row disappears and the selection clears on screen.
  Nothing is selected, and the open article closes, as when the selected feed is removed.
  A real folder that loses its last feed keeps its row and its selection.
  Removing a feed does not change the saved selection keys.
- Removing a source clears the selection on screen, and the saved keys `selected_feed_id`, `selected_folder_id`, `selected_folder_source_id`, `selected_source_id`, `selected_article_id` and `selected_starred`.
  It does so only when the selection is that source, or one of its folders or feeds.
  Removing a source that holds no part of the selection leaves the selection as it is.
  The Starred row is not part of any source.
  Removing a source while the Starred row is selected leaves the row selected and `selected_starred` "true".
  The list reloads without the articles of that source, and the counts follow.
  The open article closes if it belongs to that source.
- Removing a feed, or a source with that feed, removes its articles too, starred ones included.
  Removing a feed deletes its articles through the foreign key.
  Removing a source deletes its feeds, and their articles go the same way.
- When a removal leaves one source, its header hides.
  If that source itself is selected, the selection clears.
  A selected folder or feed of that source stays selected.
- A move sets the folder of the feed, and the store keeps it.
  A drop on a folder row, and the Move to Folder menus in the Edit menu and in the context menu of a feed row, move a feed to a folder of its own source, or to the "Unfiled" folder.
  A move to a folder other than "Unfiled" sets `folder_id` to that folder.
  A move to the "Unfiled" folder sets `folder_id` to none.
  A move across sources is refused.
  A move to the folder that already holds the feed does nothing.
  The fetch of a Local feed does not write its folder, so a fetch keeps the move, and so does a restart.
  A [FreshRSS sync](freshrss.md#sync) writes the folders of the FreshRSS source.
  An OPML import does not undo a move.
  The import skips a [feed that the app already has](#refresh), so a moved feed keeps its folder.
  The moved feed takes its place in the new folder by the existing order, which is `position`, then `id`.
  No order data is written.
  The unread counts of the old folder, the new folder and their source are recalculated at once.
  The sidebar shows the "Unfiled" folder while it has feeds.
  So its row appears when a feed moves into it, and disappears when the last feed leaves it.
  A folder other than "Unfiled" that loses its last feed keeps its row.
  A move to a collapsed folder expands it, by a drop and by the Move to Folder menus.
  The app saves the expanded state as a click on the chevron does.
  The "Unfiled" folder never collapses, because the sidebar builds it expanded every time.
  So a move to it needs no expand rule.
  Folders of the Local source come only from OPML import, those of the FreshRSS source from the server,
  and the app has no New Folder action.
  When the store write fails, nothing changes on screen, and the app logs a warning, as the chevron save does.
- A move keeps the selection.
  A selected feed that moves stays selected.
  The sidebar scrolls to its row at its new place, as it does after Mark All Read.
  When its row is not in the sidebar, the sidebar does not scroll.
  When its new folder is collapsed, the folder expands, as the rule above says.
  A selected feed that moves does not reload its list, because its articles do not change.
  Only the place of its row and the counts change.
  With a source selected, a move inside the source does not reload the list, for the same reason.
  The Starred list does not change and does not reload after a move, because starred articles stay starred in their feed.
  With a folder or the "Unfiled" folder selected, a move into it or out of it reloads the article list.
  The open article closes only when its feed is no longer in the selected row, as for a removed feed.
  Otherwise it stays open.
  When the selected "Unfiled" folder loses its last feed by a move, the row disappears, the selection clears on screen and the open article closes.
  This is the rule for a removal above, and it holds for a removal and for a move.
  A move does not change the saved selection keys.
  A reload by a move is not a selection of a sidebar row, as a reload by a removal is not.
  A removal reloads the list with the unread filter state it had, and keeps the read articles that the list already shows while the filter shows unread articles only.
  A move does the same.
  So the filter state stays.
  A feed that moves in adds only its unread articles under that filter.
  A feed that moves out takes its kept read rows with it.
- Each source that has unfiled feeds lists its own "Unfiled" folder.
- A selected "Unfiled" folder belongs to the source it is listed under.
  Selecting it shows the unfiled articles of that source.
  Mark All Read on it marks the unfiled articles of that source.
- A feed row has no chevron slot.
  A folder row and a source row keep their 24 pixel chevron slot, which is the click target of the chevron.
  Each folder level indents 12 pixels.
  The row content starts 8 pixels from the pane edge, which is the 6 pixel selection inset plus 2.
  The icon of a folder at level L is at 8 + L × 12 + 28 pixels.
  The 28 pixels are the 24 pixel chevron slot and a 4 pixel gap.
  A feed icon sits 10 pixels right of the icon of its folder.
  With several sources, folders and feeds are at levels 1 and 2.
  With one source, they are at levels 0 and 1.
  The right padding of a row is 12 pixels.
- A click in the strip of 8 + L × 12 pixels left of the row content selects the row, as a click on its title does.
- The folder icon follows the chevron in every state.
- Starred, source, folder and feed rows are 32 pixels apart, and the list starts 6 pixels below the header.
  The 6 pixels do not scroll.
  The selected row is a rounded rectangle, 30 pixels high with a radius of 6, inset 6 pixels from the left and right edges of the pane.
  So the selected rows of two neighbours are 2 pixels apart.
  The scrollbar is centered between the selected row and the line of the splitter on the right of the pane.
  The 8 pixels between the right edge of the rectangle and that line hold the 2 pixel thumb, with 3 pixels on each side.
  While the splitter has the focus, its line is 3 pixels wide, and the gap on the right is 2 pixels.
  The row, the rectangle and the row content keep the width of the pane.
  The list is 3 pixels wider than the pane and is cut at the pane edge, so the bar sits 3 pixels further right than the Fluent style puts it.
  While the pointer is on the bar, the Fluent thumb widens to 6 pixels and keeps its right edge, and the bar gets a background, so both cover part of the rectangle.
  The numbers are those of the Fluent style, which the app builds with.
  Folder rows and feed rows have one font weight.
  The icon sizes are in the "Sizes" table, column A, of `docs/design/feed-icons/README.md`.
- The Starred row looks as a feed with a star on a tile.
  It is a 32 pixel row of the sidebar list, with no gap and no divider under it.
  It scrolls with the list, as any row does.
  The tile is 20 pixels, with a radius of 5, and holds a 14 pixel filled Lucide `star`.
  The tile has the alphas of the feed icon tile (`crates/r2s2-slint/ui/site_icon.slint`): the text color at 12%, 8% on a gray selection, and the selected-row text color at 6% on the accent.
  The glyph is in the secondary text color, and in the selected-row text color on a selected row of the focused pane.
  The title "Starred" is in regular weight, at 13 pixels.
  The tile is at 36 pixels and the title at 60 pixels from the left edge, the columns of a top-level folder with one source.
  With several sources the row keeps these columns, because it is outside every source.
- A sidebar row whose title is cut off shows a tooltip with the full title.
- The app saves the selected source, feed or folder with its source, or the Starred row, and the selected article.
  The saved keys are `selected_feed_id`, `selected_folder_id`, `selected_folder_source_id`, `selected_source_id`, `selected_article_id` and `selected_starred`.
  Selecting a feed, a folder, a source or the Starred row sets the keys of that selection, and gives the other keys their none value.
  The none values are -1, -2 for `selected_folder_id`, and "false" for `selected_starred`.
  Selecting any of them also clears `selected_article_id`.
  A missing key or -1 means no saved source.
  `selected_starred` is "true" or "false", and a missing or invalid value means "false".
  Selecting the Starred row sets it to "true", and selecting any other row sets it to "false".
- `selected_folder_source_id` is the id of the source that lists the selected folder.
  For the "Unfiled" folder of the local source, that is 1.
  Only "Unfiled" (id -1) is ambiguous, because every other folder id belongs to one source.
- The app selects the saved selection and article again at the next start.
  If more than one saved key is set, it checks the feed first, then the folder, then the source, then the Starred row.
  The first key that is set decides.
  If its target is gone, nothing is restored.
  A saved feed that no longer exists restores nothing.
  A saved folder with a real id restores from its id, whatever `selected_folder_source_id` holds.
  A saved folder with a real id that no longer exists restores nothing.
  A saved "Unfiled" with no saved source restores the "Unfiled" of the local source.
  If the local source no longer lists it, nothing is restored.
  A saved "Unfiled" whose saved source no longer lists it restores nothing.
  A saved source that no longer exists restores nothing.
  A saved source whose header is hidden, because it is the only source, restores nothing either.
  When the restore selects nothing, the saved article is not restored either.
  The restore opens no article other than the saved one.
- After a restart, the saved article is in the list in its place by date, read or unread as the user left it.
  This holds only when the restored selection holds the article.
  The restore opens it, and its read state stays as saved.
- The selected row, a source row too, shows on the accent color while the sidebar is the focused pane.
  Its title, its unread count, its chevron and its folder icon are then in the selected-row text color.
  The icon of a feed row keeps its own colors.
- While another pane is the focused pane, the selected row shows on gray.
  Its title is in the text color, and its unread count, chevron and folder icon are in the secondary text color.
- A feed row can be dragged onto a folder, to move the feed to that folder.
  A feed row of the FreshRSS source cannot be dragged.
  Only feed rows can be dragged.
  A source row, a folder row, the row of the "Unfiled" folder and the Starred row cannot.
  The targets are a folder other than "Unfiled", the "Unfiled" folder of the same source, and a feed row inside a folder, except the folder that holds the feed.
  A drop on a feed row inside a folder counts as a drop on that folder.
  That holds for a feed row inside the "Unfiled" folder too.
  The folder that already holds the feed is not a target.
  It shows no mark, the toolkit's no-drop pointer shows over it, and a drop on it does nothing.
  The same holds for each feed row inside that folder, the dragged row included.
  A feed in no folder has the "Unfiled" folder as its own folder, so that folder and its feed rows are not targets.
  A source header and the Starred row are not targets.
  A move across sources is refused, so a target of another source does not accept the drop.
  The "Unfiled" folder is a target only while the sidebar shows its row.
  The 6 pixels above the first row are no row, so they are no target.
  The drag allows move only, with no copy and no link.
  The drag carries the full stored URL of the feed as text, unchanged, query string included.
  A private feed URL can hold a token in its query string, and the drag carries it.
  The app accepts a drop only while a drag of its own sidebar runs, and only when the dropped data carries the mark of the app.
  The move uses the feed row that the sidebar drag started on.
  The app never reads the dropped text to pick the feed.
  So a drop from another app is refused, also when its text is a feed URL.
  Another app that accepts text can receive the URL when the drag leaves the window.
  A refused drop shows no text, and no target shows a mark for it.
  Inside the window, the toolkit shows its no-drop pointer over a refused target and everywhere outside an accepting target.
  That covers the article pane and the toolbar.
  The no-drop pointer is not an app mark.
  While a drag runs, the pointer carries the icon of the dragged feed, 12 pixels below and to the right of it.
  The longest side of the icon is 32 pixels, and the icon keeps its aspect.
  A feed with no icon shows the feed glyph on a solid tile, in the colors of a plain sidebar row.
  The icon goes away when the drag ends, also on Escape.
  While a feed is over a target, the target shows a mark.
  The mark covers the folder row and, while the folder is expanded, its feed rows.
  A collapsed folder and a folder with no feeds mark one row.
  The "Unfiled" folder is always expanded, so its mark covers its row and its feeds.
  The mark is the same wherever the pointer is in the block.
  It is one 2 pixel accent ring with a 9 pixel radius, and a 10% accent tint inside, under the rows.
  At the sides, the ring is in the 6 pixel inset, with a 2 pixel gap to the rows.
  At the top and bottom, it is in the 2 pixel gap between two rows, with no gap to the rows.
  The scrollbar thumb at rest covers 1 pixel of the ring on the right.
  The ring follows the rows as the list scrolls.
  A scroll from the keyboard or from the app moves the mark to the folder under a still pointer, or ends it over a refused row.
  In a drag inside the window, a wheel scroll ends the mark until the next pointer move.
  A release after it still drops on the folder under the pointer.
  The ring and the tint are cut at the list, which starts below the 6 pixels above the first row.
  So they never draw over the "Feeds" header, over those 6 pixels, or past the bottom of the pane.
  `docs/design/move-feed/README.md` has the details and the renders.
  The mark ends when the pointer leaves the sidebar, when it reaches a refused row, on a drop and on Escape.
  While a drag runs, the dragged feed row shows its icon and its title at 70% opacity, and its count is unchanged.
  A selected row, with the accent or the gray selection, is not dimmed and keeps its look.
  The row is back at its look after the drop or the cancel.
  No tooltip shows while a drag runs, so the cut-title tooltip of a sidebar row stays hidden.
  A drop outside a target, or Escape, changes nothing.
  A drag does not select the row, does not close the open article and does not move the pane focus.
  There is no confirmation and no undo.
  Folders cannot be dragged or reordered, and a feed cannot be reordered.
  The sidebar does not scroll by itself while a drag runs.
  A scroll that the user makes does not end the drag, also when it scrolls the dragged row out of view.
  Escape ends the drag, also with the body text of the article view having had the focus.
  The drag also ends when a sidebar action reloads the rows: Mark All Read, a toggle of a folder or a source, a removal, a rename, Add Feed and an OPML import.
  After a scroll hid the dragged row and the drag ended outside a target, a press of the left button on a sidebar row ends the old drag state.
  Until then, no cut-title tooltip shows.

### Message block

The look is the block of [design B](../design/freshrss/README.md#design-b-a-block-under-the-header).
Its place is not the one that the design draws.

- After a FreshRSS sync that fails, a message block shows at the bottom of the sidebar, below the list.
  It is a fixed panel outside the list, so it does not scroll.
  In a low window the list shrinks, and the block keeps its height.
  The causes are a sign-in error, a server error and an unreachable server.
  The block goes at the next FreshRSS sync that succeeds.
  It also shows while the source is collapsed, and goes when the source is removed.
  The app keeps the error in memory only.
  A sync that fails because the app cannot store the data keeps the last message.
- A click on the block selects nothing, and does not change the focused pane.
  The block is not a drop target.
- The block has a heading and one sentence, by cause.
  A certificate failure counts as an unreachable server.
  An answer that is not from FreshRSS counts as a server error.

  | Cause | Heading | Sentence in the block |
  |---|---|---|
  | Sign-in | Sign-in failed | Use File > Enter API Password. Your marks wait. |
  | Server error | Server error | Error 500. Your marks wait for the next sync. |
  | Unreachable | Server unreachable | Your marks wait for the next sync. |
  | Certificate failure | Server unreachable | The certificate is not trusted. Your marks wait for the next sync. |
  | Not a FreshRSS answer | Server error | No FreshRSS API answers. Check that FreshRSS allows API access. Your marks wait. |
  | 503 | Server error | The server answered with error 503. Check that FreshRSS allows API access. Your marks wait. |
  | Empty feed list | Server error | The server sent no feeds. R2S2 keeps your feeds. |

  "500" stands for the status of the answer.
- For a sign-in error, the block also has the button "Enter API Password…", which does what the menu item does.
- The button is for the mouse and screen readers only: a click or the default action activates it.
  It takes no keyboard focus, and it is not in the Tab order.
  Keyboard users use File > Enter API Password.
  A click on it changes neither the focused pane nor the keyboard focus.
- The FreshRSS header has the accessible label "FreshRSS".
  While the block shows, the accessible description of the header holds the unread count and the full sentence, such as
  "57 unread. Sign-in failed. Choose File > Enter API Password. Your marks wait until then."

  | Cause | Full sentence |
  |---|---|
  | Sign-in | Sign-in failed. Choose File > Enter API Password. Your marks wait until then. |
  | Server error | The server answered with error 500. Your marks wait for the next sync. |
  | Unreachable | R2S2 cannot reach the server. Your marks wait for the next sync. |
  | Certificate failure | R2S2 cannot trust the server certificate. Your marks wait for the next sync. |
  | Not a FreshRSS answer | No FreshRSS API answers. Check that FreshRSS allows API access. Your marks wait for the next sync. |
  | 503 | The server answered with error 503. Check that FreshRSS allows API access. Your marks wait for the next sync. |
  | Empty feed list | The server sent no feeds. R2S2 keeps your feeds. |

### Article list

- A folder shows only its unread articles by default, and a feed and the Starred row show all their articles.
  The "Unfiled" folder and a source count as folders.
  Each selection of a sidebar row sets this default again.
  That covers a click, a click on the selected row, a key step that moves, the jump of Mark All Read or Next Unread, and the restore at start.
  "Select “<feed>” in Sidebar" sets the default filter again too.
- The header of the article list has a filter button, and the View menu has a filter item with the key Control+Shift+H.
  The button, the item and the key run the same code.
  They switch the list between unread articles only and all articles.
  The switch changes only the list on screen, and nothing is saved.
  The choice lasts until the next selection of a sidebar row.
  A reload of the list from a sync, from a feed removal or from a feed move keeps it.
- The accessible name of the filter button is always "Unread only", with a checked state.
  The state is true while the list shows unread articles only.
  Its tooltip has the text of the menu item.
  With nothing selected, the filter is off: the button is not checked, and it is disabled.
- After a switch, the list scrolls so that the row of the open article is visible.
  With no open article, it scrolls to the top.
  No other article opens, and the focused pane does not change.
- While the list shows unread articles only, an article that becomes read stays in the list.
  It shows as read, in its place by date, until the next selection of a sidebar row or a use of the filter.
  A sync adds new articles to the list, and removes only those that leave the selection,
  such as with a feed that a FreshRSS sync removes.
  J and K can step back to an article that was just read.
  Mark All Read does the same: when the selection stays, its articles stay in the list, shown as read.
  Removing a feed while a folder or a source is selected removes the kept read articles of that feed, and keeps those of the other feeds.
- When the filter changes to unread articles only, the open article keeps its row.
  It stays in its place by date, shown as read, and all other read articles leave the list.
  The article view does not change.
  J and K step on from it.
- A list that shows unread articles only is in date order, newest first.
  Articles with no date come last.
  Articles with the same date, or with no date, are in order of their id, highest first, so that a reload never swaps them.
  Reading an article never changes its position.
  New articles from a sync go in at their date.
  While the list stays filtered, the open article stays between the same neighbors, except for new articles that arrive.
  A list that shows all articles stays in the order of today: unread first, then by date, newest first.
  The Sidebar line "the first unread article, in the order the list shows" holds for both.
- An article row shows the icon of its feed, only while the selected row is a folder, the "Unfiled" folder, a source or the Starred row.
  While a feed is selected, no row shows an icon, and there is no icon gutter.
  The rule depends only on the kind of the selected row.
  A folder that holds one feed still shows icons.
- An article row has a fixed height of 90 pixels.
  The icon size, and the gutter and dot sizes, are in the design record named in the Feed icons section.
- The top line of an article row shows the feed name at the left, and the time or date at the right, followed by a star on a starred row.
  Every view has this one row layout, a single feed included.
  The time or date, when the article has one, shows in full.
  The feed name is cut with an ellipsis.
  The room for the feed name is the width of the top line, less the time or date, an 8 pixel gap, and the 18 pixel star slot on a starred row.
  The 8 pixel gap stays when the article has no date.
  The room is never below zero.
  The feed name is hidden when less than 14 pixels remain for it.
  There is no list width threshold, so only the room left for the name decides.
- A starred row shows a star after the time or date, in the top line.
  The star is a 14 pixel filled Lucide `star` in an 18 pixel slot at the right end of the top line, 4 pixels from the slot start.
  Its color is the secondary text color of the row, and on a selected row of the focused pane the selected-row text color.
  A starred row has its time or date 18 pixels further left, so the stars of dated rows make one column at the right edge.
  The feed name yields the room to the slot, and the time or date is never clipped.
  With no time or date, the star sits after the feed name and the 8 pixel gap.
  With no time or date and a hidden feed name, the star sits at the start of the top line.
  The star has no name of its own, because the accessible description of the row says "Starred".
- Star sets `is_starred` on the open article, and Unstar clears it.
  The change is saved at once.
  A starred article shows a star in its article list row, and in the article view.
  The row and the view show or lose the star at once.
  Star and Unstar change the unread count of the Starred row at once, when the article is unread.
  It does not change `is_read`.
  The same holds for the article of a context menu row.
- Mark as Unread on the open article sets it unread, and Mark as Read sets it read.
  Both are saved at once, as Star is.
  The article stays open, and the article view does not change.
  Its row gets the unread look, or the read look.
  Every unread count in the sidebar changes at once.
  Those are the counts of its feed, its folder and its source.
  They are also the count of the Starred row, when the article is starred, and the total.
  The count in the list header, and the count of the selected row, change when the article counts in the list.
  So the Layout line "It is the same number as the count of the selected row in the sidebar." stays true.
  The rule for an unstarred row that stays in the Starred list is in the Starred list lines.
  The line "While the list shows unread articles only, an article that becomes read stays in the list." holds for an article that Mark as Read sets read.
  Mark as Unread has no button, and no tooltip gives a reason for it.
  The same holds for the article of a context menu row.
- An article that Mark as Unread sets unread stays unread while it is open.
  Being open does not mark it read, and it stays unread when another article opens.
  A click on its own row, a key step from another row onto it, or Mark All Read marks it read.
  Mark All Read selects no article on the Starred row.
  It marks the open article read.
  Mark as Read on the row also marks an article read that Mark as Unread set unread.
  Mark Below as Read does the same for an article below the clicked row.
  "Mark All Read in “<feed>”" does the same for an article of that feed.
- A right-click on an article row opens a context menu at the pointer.
  The menu holds these groups, in this order, with a separator between groups:
  - "Mark as Unread" or "Mark as Read", then "Star" or "Unstar", then "Mark Below as Read".
  - "Select “<feed>” in Sidebar", then "Mark All Read in “<feed>”".
  - "Open in Browser".
  - "Copy Article URL".

  Nothing follows "Copy Article URL", and no separator follows it.
  "<feed>" is the feed name of the row: the feed title, or the feed URL while the feed has no title.
  "Mark as Unread" shows on a read row, and "Mark as Read" on an unread row.
  "Star" shows on a row that is not starred, and "Unstar" on a starred row.
  The menu has no shortcut keys, and shows no reason for a disabled item.
  The row looks the same while its menu is open, and a selected row keeps its fill.
- The context menu of an article row acts on the row that it opened on, and does not change the selection.
  A right-click does not select the row, open its article, mark it read, or change the focused pane.
  An item that acts on an article acts on the article of that row, and not on the open article.
  When the row is the open row, the same rules hold, and the article stays open.
  So "Mark as Unread" on the open row leaves it open and unread, as the lines above say.
- "Mark as Unread", "Mark as Read", "Star" and "Unstar" in the context menu do what the Article menu items do, on the article of the row.
  The change is saved at once.
  The row, the view when the article is open, and every unread count change at once.
  The rules of the Article list section hold.
  A read row stays in a list that shows unread articles only.
  An unstarred row stays in the Starred list.
  These items are always enabled.
- "Mark Below as Read" marks every article after the clicked row as read, in the order that the list shows.
  That is the order of the rows on screen, kept read rows included.
  The clicked row stays as it is.
  There is no "Mark Above as Read".
  The change is saved at once, and every unread count changes at once.
  The Starred count and the header count change only for the articles that count there.
  An unstarred row that stays in the Starred list is not counted.
  The marked rows stay in the list, shown as read, as for Mark All Read.
  The open article becomes read when its row is below the clicked row.
  The selection, the open article and the focused pane do not change.
  The item is disabled when no row below the clicked row is unread, the last row included.
  It shows no reason, and has no shortcut key.
  The Article menu has the same item, and it acts on the open article.
  It is disabled while no article is open, and when the open article has no row in the list.
  It is also disabled when the item would be disabled on the row of the open article.
- "Select “<feed>” in Sidebar" does what a click on the feed row of that feed does.
  It selects the feed and makes the sidebar the focused pane.
  It opens the first unread article of the feed, with the fallback to the top article.
  That article becomes read.
  The Sidebar section states a click on a feed row.
  The item makes the row visible first.
  It expands the folder of the feed when that folder is collapsed.
  It expands the source of the feed when that source is collapsed, only while the sidebar shows source headers.
  The app saves each expanded state, as a click on the chevron does.
  It shows the sidebar when the sidebar is hidden.
  The show does not animate, because only the View item, Control+Alt+S and the Sidebar button animate.
  The sidebar scrolls to the row.
  It takes the keyboard focus, as a click on a feed row does.
  The item is always enabled.
  When the feed is already selected, it loads the list again, as a click on the selected row does.
  The Article menu has the same item, and it acts on the open article.
  Its title is "Select Feed in Sidebar" while no article is open, and it is disabled then.
  With an article open, it holds the quoted feed name of that article, and it is enabled.
- "Mark All Read in “<feed>”" marks every article of that feed as read, also those that the list does not show.
  It never jumps.
  It changes no selection, no open article, no filter state and no focused pane, also when that feed is the selected row.
  Its rows stay in the list, shown as read.
  The open article becomes read when it belongs to that feed.
  The unread counts change at once: the feed, its folder, its source, the total, the Starred row, and the header count of the list.
  The Starred count and the header count change only for the articles that count there.
  An unstarred row that stays in the Starred list is not counted.
  The item is disabled when the unread count of the feed is zero.
  The Mark All Read item of the Article menu, its header button and L keep the rules of the Actions section.
  The Article menu has the same item, and it acts on the open article.
  Its title is "Mark All Read in Feed" while no article is open, and it is disabled then.
  With an article open, it holds the quoted feed name of that article.
  It is disabled when the unread count of that feed is zero.
- "Open in Browser" in the context menu does what the Article menu item does, on the article of the row.
  It uses the same link check as a click on a link in the body.
  It stays enabled for a link that fails the check.
  It is disabled when the article has no link.
  It does not select the row and does not mark the article read.
- "Copy Article URL" puts the link of the article of the row on the clipboard.
  It uses the same link check as Open in Browser.
  A link that passes is copied as it is stored.
  The item is disabled when the article has no link, and when the link fails the check.
  Open in Browser keeps its own rule: it stays enabled for a link that fails the check.
  It does not select the row.
  The Article menu has the same item, and it acts on the open article.
- The Starred row acts as a feed row.
  The list shows all starred articles by default, and the filter button and the filter item work on its list.
  Each selection of the row sets the default again.
  The list header shows "Starred" and the unread count of the list.
  The list is in the order of the other lists: unread articles only is by date, newest first, and all articles is unread first, then by date, newest first.
  Mark All Read marks every article that the list shows as read, an unstarred row that stays too, and never selects another row.
  Next Unread looks only in the Starred list, and is disabled when no starred article is unread, with the reason "No unread articles."
  N and L never jump from the Starred row to another row, and never jump into it.
  The Starred row has no context menu, and the existing disabled rules for its kind apply to Refresh Feed, Remove Feed, Rename Folder and Remove Source.
  With feeds and no starred article, the list shows "No starred articles."
  With no feeds, the list shows "No articles yet." also while the Starred row is selected.
  With starred articles that the filter hides, it shows "No unread articles."
  Removing a feed while the Starred row is selected reloads the list without that feed's articles, and closes the open article if it belongs to that feed.
  A fetch that adds Local articles does not reload the Starred list, because a new article is never starred.
  A FreshRSS sync that stars articles adds them to a shown Starred list, at their place in its order.
  A row whose star the sync removes stays, shown unstarred, as after Unstar.
  The Starred count and the header count change at once.
  The rows of the Starred list show the feed icon of each article, as for a folder.
- While the Starred list shows an article that Unstar clears, its row stays, shown unstarred.
  The Article list lines "While the list shows unread articles only, an article that becomes read stays in the list." and "When the filter changes to unread articles only, the open article keeps its row." hold for the Starred list.
  While the unstarred article is the open article, a use of the filter keeps its row, and J and K step on from it.
  When it is no longer the open article, the row leaves the list at the next use of the filter.
  Both leave the list at the next selection of a sidebar row.
  The open article stays in the view.
  That row does not count in the list header count or the Starred count, and N skips it.
  So Mark as Unread and Mark as Read on it, and reading it by a click, change no Starred count and no header count.
  Its feed, folder, source and total counts do change.
  Star on that row stars it again, and it counts again.
  Mark All Read on the Starred list marks that row too.
  A sync keeps that row, as a sync keeps a kept read article.
  Removing a feed or a source removes that row only when the article belongs to the removed feed or source.
- Below the top line, the title and the summary share 3 lines.
  The title is bold when unread, and regular when read.
  A read title is in the text color, not the secondary text color.
  The summary is gray, in the secondary text color.
  A long title takes all 3 lines, and a short title leaves the rest to the summary.
  A title that does not fit ends in an ellipsis.
  The summary is the stored text of the article, the same text the article view shows, from its start, with its Markdown removed.
  A summary that does not fit in the lines that the title leaves ends in an ellipsis.
  When the title takes all 3 lines, the row shows no summary.
  An article whose stripped summary is empty shows the title alone.
- The stored text of an article is its feed content first, else its entry summary.
  A text longer than 4 KB is cut at the last line break within its first 4 KB.
  With no line break there, or when the cut at the last line break leaves no summary text, the cut is at a character boundary.
  The row reads that text as Markdown, with the parser options of the article view, plus tables.
  Text that the cut leaves open shows as the parser gives it.
  In that rare case, a mark or part of a URL can show.
  The text of a heading, a list item, a quote, emphasis, inline code and a code block stays.
  A link whose text is the same as its target is dropped whole, as an autolink is.
  Other links keep their text, even when it looks like a URL.
  Their target goes.
  An autolink (`<https://…>`) is dropped.
  An image is dropped with its alt text.
  A link that holds only an image has no text left, so it shows nothing.
  A rule (`---`) is dropped.
  In raw HTML, inline tags go and the text between them stays.
  A `<br>` is a line break.
  An HTML block goes whole.
  A table keeps its cell text, and its pipes and separator row go.
  Each block boundary, line break, table cell and table row becomes one space.
  Runs of white space collapse to one space.
  The no-break space (U+00A0) counts as white space.
- Times and dates use the local time zone.
  An article from the local calendar day shows the time in 24 hour form, such as "20:05".
  An article from another day, a future day included, shows the date as `%b %d, %Y`, such as "Jun 05, 2024".
  The text is set when the list loads its rows.
  A row shown across midnight keeps its text until the list next loads.
  An article with no date shows no time or date on its top line.
  The feed name still shows.
- The article list shows rounded selected rows.
  The selected row is a rounded rectangle with a radius of 6 pixels, inset 6 pixels from the left and right edges of the pane.
  It matches the selected row of the sidebar in radius and inset only.
  The rectangle is 88 pixels high in the 90 pixel row, 1 pixel below the top and 1 pixel above the bottom.
  The gap between the rectangles of two neighbor rows is 2 pixels.
  The article rows have no divider lines.
  The row content has a left padding of 6 pixels from the row edge.
  The right padding is 12 pixels from the row edge, and the top and bottom padding are 10 pixels.
  The scrollbar has no strip of its own.
  It is centered in the 8 pixels between the right edge of the rectangle and the line of the splitter, as in the rule for the selected row of the sidebar.
- The unread dot sits in a narrow gutter that starts 6 pixels right of the row edge, at the left edge of the rectangle.
  The icon follows the gutter, or the text follows it when the row has no icon.
  A read row keeps the gutter, so the rows line up.
- The selected row shows on the accent color while the article list is the focused pane.
  Its title, its dot, its feed name, its time or date and its summary are then in the selected-row text color.
- While another pane is the focused pane, the selected row shows on gray.
  Its title, its feed name, its time or date and its summary keep their normal colors, and its dot is on the accent.
- A click on a row selects the article and marks it read, the open row and an unstarred row that stays in the Starred list included.
  A row of the list that the user steps onto from another row, by J, K, Down Arrow or Up Arrow, does the same.
- When the title is cut, or the feed name is cut or hidden, the tooltip of the row has two lines.
  The first line is the full feed name in bold, and the second line is the full title.
  This follows the two-line tooltip of a disabled toolbar button.
- The feed icon and the folder icon are decorative.
  They add no accessible label and no role, so the label of a row stays its title.
  The accessible label of a row is its title.
  Its accessible description has these parts, in order: "Unread" on an unread row, "Starred" on a starred row, the feed name, then the time or date.
  A part that does not apply is left out.
  The time or date is the same text as on the top line.
  The description is the same at every list width.
  No text is smaller than 12 pixels.

### Article view

- With no article selected, the view shows "Select an article".
- With an article selected, the view shows the title, the date with the Star button, and the body.
  The date is the full date in the local time zone, in the format `%b %d, %Y`, and never the time alone.
  An article with no date shows no date, and the line under the title then holds the Star button alone.
- The article view has a Star button, and the Mark as Unread item has none.
  The date and the Star button share one line under the title: the date at the left, and the button at the right edge of the body column.
  The line is as high as the button, 28 pixels, while an article is open.
  The button is outside the click area of the title.
  It shows only while an article is open, and the layout does not shift between its two states.
  It shows an outline star and the word "Star" on an article that is not starred.
  It shows a filled star and the word "Starred" on a starred article.
  The star is 14 pixels and the word is 12 pixels, with 5 pixels between them.
  The padding is 8 pixels at the left and 10 pixels at the right.
  The star and the word are in the text color, and they stay so on hover.
  The button is 28 pixels high, with a radius of 6.
  On hover it has a fill of the text color at 12%.
  The pointer over it is the arrow, as over a header button.
  Its tooltip is the text of the Star item: "Star" on an article that is not starred, and "Unstar" on a starred one.
  Its accessible role is button, its accessible label is always "Star", and its checked state is true on a starred article.
  So the checked state and the visible word say the state, and the star in the view needs no other name.
  A click on it runs the same code as the Star item and S.
- The Star button follows the header button rules.
  It is a Tab stop after the filter button and before the first splitter, and it takes no Tab stop while no article is open.
  Its focus ring is 2 pixels of `Sel.focus`, inset 2 pixels from the button edge, with a radius of 4 pixels.
  The ring runs parallel to the 6 pixel corners of the button, as the header ring runs parallel to its capsule.
  A click on it does not change the focused pane, and does not change the selection.
  A key on it does not make the view the focused pane.
  Enter and Space on the focused button run Star.
  Return on it runs Star too, because a focused button takes Return itself, so it does not run Open in Browser.
  The keys of the key scope work while it has focus, as they do for a header button: N, L, O, S, U, J, K and the arrow keys.
  Left Arrow and Right Arrow move the pane focus, and J and K act on the pane that last had focus.
  When the article closes while the button has focus, the keyboard focus goes back to the key scope.
- The body text is 18 pixels.
  Its line height is 1.6 times its size, in any font.
- The body text can be selected.
  A click on a link in the body opens it in the browser, only when the link starts with `https://`, `http://` or `mailto:`, in lower case.
  Any other link opens nothing, and the app logs it.
  The window shows no message.
- The alt text form of an image depends on where the image is.
  Outside a link, it is a link to the image, with the alt text as its label, or "image" with no alt text.
  Inside a link, it is the alt text, or "image", as part of that outer link.
  [Article images](#article-images) states where the link of a relative image goes.
- Images are on by default.
  The choice applies to all feeds, and a change applies to the open article at once.
  The app saves the choice at once, and restores it at the next start.
  The saved key is `images_visible`, "true" or "false".
  A missing or invalid value means on.
- With images off, each image of the body is in its alt text form, an emoji image too.
  The app then downloads no image, and shows no image from disk.
  When images go off, the running downloads stop.
  When images go on again, the downloads of the open article start.
- With images on, the body shows each image of the article in place of its alt text form.
  Until an image arrives, it stays in that form.
- An image shows at the pixel size of its file.
  An image wider than the text shrinks to the width of the text, with its aspect kept.
- With images on, an image whose alt text holds only emoji, one or more, shows them as plain text.
  The app does not fetch that image.
  The text has no link of its own, and inside a link it is part of that link.
- With images on, an image at most 2 pixels wide and at most 2 pixels high is fetched, and then shows nothing.
  Its link goes too when nothing else is in it, and so does a paragraph, a list item or a quote.
  The app has no list of trackers.
- A click on a shown image outside a link opens the image address in the browser.
  A click on an image inside a link opens that link.
  The link check of a click on a link in the body holds for both.
- The arrival of an image marks no article read, and does not move the focus or the pane focus.
  It does not scroll the view or the article list, so the text below the image can move.
- A heading in the body shows as a bold paragraph.
  It shows without the spaces at its start and end, and a heading with no text does not show.
- In a list in the body, the text of an item starts on the line of its bullet or number.
  Each more paragraph, heading or code line of the item starts on a new line.
  This does not apply to a list where an item has more content after a nested list or quote.
  Each bullet or number of such a list can be alone on its line.
- The article title is 20 pixels.
  While the article has a link, the title is also bold, in the link color of the body, and has an underline on each line.
  The link color is 70% accent and 30% text color.
  With no link, the title is plain text in the text color, with no underline, no button role and no pointer change.
- The title in the article view is clickable while the article has a link, and opens the link in the browser.
  A click on the glyphs of the title makes the view the focused pane, as a click in the view outside the body text does, and then runs Open in Browser.
  The title is a link in a `StyledText` that is not selectable.
  So it is never a Tab stop and takes no keyboard focus: Return and O are its keyboard path, and the Tab order does not change.
  The pointer is the pointing hand over the glyphs of the title only.
  The click area is the glyphs of each line, and not the title block or the blank space after a short last line.
  A click on the title block outside its glyphs does nothing.
  It opens no link, and it does not change the focused pane.
  The title has no hover look and no pressed look.
  The title text shows as written: a `*`, `<`, `[` or `\` in it is not read as markup.
  An element around the title has the role button and the article title as its accessible label.
  Its default accessible action does what a click on the glyphs does: it makes the view the focused pane, then runs Open in Browser.
  With no link, a click on the title acts as a click in the view outside the body text.
  A click on a row of the article list keeps its meaning: it selects the article.
- The body column is 680 pixels at most, and is centered.
  The view keeps a 16 pixel padding on each side at any width.
  A view narrower than 712 pixels shows a column as wide as the view less the padding.
- Selecting another article scrolls the view to the top.
- The article view is the third pane that can be the focused pane.
  A click in the view outside the body text makes it the focused pane at once, except a click on the title block while the article has a link, and a click on the Star button.
  A click in the body text gives the text the keyboard focus.
  When the article closes while the text has the keyboard focus, the focus goes back to the key scope.
  The view then becomes the focused pane at the next key press, and that key acts on the view.
  Left Arrow in the body text moves the focused pane to the article list, and the keyboard focus with it.
- While the view is the focused pane, Up Arrow and Down Arrow scroll the article by 40 pixels.
  The scroll stops at the top and at the bottom of the article.
  They do not change the selected article.
- When no article is open, the view cannot be the focused pane.
  A click in the empty view does not change the focused pane.
  If the view is the focused pane when the article closes, the article list becomes the focused pane.

### Article images

- With images on, the app downloads the images of an article when it opens, not during a sync.
  An image that is in the cache is not downloaded again.
- An image download is at most 10 MiB, takes at most 30 seconds, and follows at most 5 redirects.
  At most 4 image downloads run at once in the whole app.
  The app downloads the images of the first 50 different addresses of an article, in body order.
  A repeated address counts once.
  An emoji image does not count, because the app does not fetch it.
  The images past the first 50 addresses stay in their alt text form.
- A relative image address resolves against a usable article link, with images on or off.
  A usable article link is a stored article link that is an absolute `http` or `https` address.
  Outside a link, the alt text form links to the resolved address, so a click can open the image.
  This holds for every image of the body, also past the first 50 addresses.
  With images on, the download uses the resolved address, and so does a click on a shown image outside a link.
  With no usable article link, the image stays in its alt text form, and a link to it keeps the address as written.
- The app fetches only `http` and `https` addresses, at every redirect too.
  LAN and loopback addresses are allowed, as for [feed icons](#feed-icons).
  A request sends no cookies and no `Referer`, and drops the user name and password of the address.
  A log message can hold the query string of an image address.
- The app accepts PNG, JPEG, GIF and WebP images, by the content of the file.
  An image with a side over 10000 pixels is refused before it is decoded, and the decoder has a memory limit.
  The limit does not hold for a crafted WebP image.
- The app converts each download to PNG in the background.
  The EXIF orientation applies first, for each accepted image that carries it.
  A GIF or an animated WebP gives its first frame only.
  One WebP image is converted at a time.
  A transparent image gets a white background, in the light theme and in the dark theme.
  An image over 1360 pixels wide or 8000 pixels high is scaled down to fit both limits, with its aspect kept.
- The images of the open article download first.
  When the user leaves an article, its running downloads finish and go to the cache.
  Its downloads that have not started are dropped.
  They start again when that article opens again.
  An image shows when it arrives, if the open article holds its address.
  Otherwise it does not change the view.
- A failed download, a passed limit, no network or a `data:` address leaves the image in its alt text form.
  So does an image in another format, such as SVG, AVIF, BMP, ICO or TIFF.
  The window shows no message.
  The next open of the article tries again.
- The image files are in the cache folder of the system, and take 200 MB at most.
  The files with the oldest download time go first.
  The files of a removed feed stay until the size limit drops them.

### Keyboard

- N runs Next Unread: it selects the next unread article.
  It looks in the article list first, then in the next feed or folder with unread articles.
  It never selects the open article.
  It does nothing while Next Unread is disabled.
- L runs Mark All Read: it marks all articles of the selected feed, folder, source or the Starred row as read.
  With a source selected, that is every article of the feeds of that source.
  It then jumps to the next row of the same kind with unread articles, except from the Starred row, where the selection stays.
  It does nothing while Mark All Read is disabled.
- Right Arrow moves the focused pane one step to the right, while no splitter has focus.
  From the sidebar it goes to the article list.
  With an article open, it keeps that article selected and only moves the pane focus.
  With no article open and a list that is not empty, it selects the first row of the list as shown.
  It opens that article as a click on its row does: the view shows it, the list scrolls to it, the app saves `selected_article_id`, and the article becomes read.
  On an empty list it only moves the pane focus.
  The rule also holds while the sidebar is the focused pane and a toolbar button, a header button or the Star button has the keyboard focus.
  From the article list it goes to the article view, only while an article is open.
  In the article view it does nothing.
- O runs Open in Browser in every pane, the sidebar included.
  It follows the enabled state of Open in Browser.
  It works while a toolbar button, a header button, the Star button or a splitter has keyboard focus.
- S runs Star: it stars the open article, or unstars it when it is starred.
  It does nothing while Star is disabled.
  It works in every pane, and while a toolbar button, a header button, the Star button or a splitter has keyboard focus.
  It does not change the focused pane or the selection.
- U runs Mark as Unread: it sets the open article unread, or read when it is unread.
  It does nothing while Mark as Unread is disabled.
  It works in every pane, and while a toolbar button, a header button, the Star button or a splitter has keyboard focus.
  It does not change the focused pane or the selection.
- Return runs Open in Browser only while the article list or the article view is the focused pane.
  In the sidebar, Return does nothing.
  While a splitter has keyboard focus and the last focused pane is the list or the view, Return runs Open in Browser.
  It follows the enabled state of Open in Browser.
- Left Arrow moves the focused pane one step to the left, while no splitter has focus.
  From the article view it goes to the article list.
  From the article list it goes to the sidebar.
  In the sidebar it does nothing.
- On a focused splitter, Left Arrow and Right Arrow move the splitter.
- Left Arrow does nothing in the article list while the sidebar is hidden.
- Up Arrow and K step to the previous row, and Down Arrow and J to the next row, in the sidebar and in the article list.
  In the article list, a step that cannot move is not a selection, and changes nothing.
  In the article view, J and K step to the next and the previous article, as in the list.
  A step that cannot move changes nothing.
  In the article view, Up Arrow and Down Arrow scroll instead, as the Article view section says.
  In the sidebar, a step only selects the row, as the Sidebar section says.
  A step that cannot move is not a selection, and changes nothing.
- The app tracks the focused pane in its own property, not only in the keyboard focus.
  While a toolbar button, a header button, the Star button or a splitter has keyboard focus, J, K, Up Arrow and Down Arrow act on the pane that last had focus, the article view included.
  While a toolbar button, a header button or the Star button has focus, Left Arrow and Right Arrow move the pane focus.
  On a focused splitter they move the splitter.

### Add FreshRSS Account dialog

- The dialog has the title "Add FreshRSS Account", and the buttons "Cancel" and "Sign In".
  Its fields are "Server URL:", "User:" and "API password:", each with its label beside it.
  The URL field has the placeholder "https://rss.example.com".
  Under the password is the text "Set in your FreshRSS profile. Not the web password."
  Any FreshRSS server works.
- The URL field takes the web address of FreshRSS, and the app adds the API path.
  An address with no scheme gets `https://`.
  An address that holds a user name or a password is refused as not a web address.
  So is one that starts with `http:` or `https:` and no `//`.
- A box over the buttons has the heading "Your Local feeds", and says what happens to them:
  "A Local feed that is also on the server moves to FreshRSS, with its articles and its read and starred marks."
- An `http://` address is allowed.
  While the URL field starts with `http://`, the dialog warns, before "Sign In" too:
  "This address is not encrypted. Others on the network can read your password and articles."
- The app signs in to the server before it saves the account.
  When the sign-in fails, the dialog shows an error, and the app saves nothing.
  It does not store the API password.
- The app has at most one FreshRSS account.
- The app refuses a server certificate that the system does not trust, and offers no way to accept it.
  That holds for every request to the server.
- The error texts of the dialog are these.
  - Not a web address: "This is not a web address. Enter an address such as https://rss.example.com."
  - Sign-in refused: "Sign-in failed. Check the user and the API password."
  - Unreachable: "R2S2 cannot reach the server. Check the address and your connection."
  - No FreshRSS API: "No FreshRSS API answers at this address. Check the address, and that FreshRSS allows API access."
  - Certificate failure: "R2S2 cannot trust the certificate of this server, so it did not sign in."
  - Error 503: "The server answered with error 503. Check that FreshRSS allows API access."
  - Another server error, with its status and name: "The server answered with error 500 (Internal Server Error). Try again later."
    A status with no name shows the number only.

### Enter API Password dialog

- The dialog has the title "Enter API Password", and the buttons "Cancel" and "Sign In".
  It names the "Server URL:" and the "User:" as plain text that wraps, and has one field, "API password:".
  For an `http://` address it shows the warning of the Add dialog.
- A failed sign-in shows an error.
  A refused sign-in says "Sign-in failed. Check the API password."
  An unreachable server says "R2S2 cannot reach the server. Check your connection."
  The other causes have the texts of the Add dialog.

### Both sign-in dialogs

- "Sign In" is disabled until each field of the dialog has text.
- When the app cannot save a sign-in, the dialog shows "R2S2 could not save the account:" and the reason.
- While the app checks the sign-in, the dialog shows "Signing in…" with a spinner.
  The fields are disabled, and "Cancel" has the focus.
  Cancel or Escape stops the check, saves nothing and closes the dialog.
- The initial focus is on the URL field in the Add dialog, and on the password field in the other.
  Enter signs in while "Sign In" is enabled.
  Escape acts as Cancel.
- After a failure, the focus goes to the field that the error is about.
  In the Add dialog that is the URL for a bad address, an unreachable server, no FreshRSS API and a certificate failure.
  It is the password for a refused sign-in, and "Sign In" for a server error.
  In the Enter API Password dialog it is the password field.
- The error text and the progress text are polite live regions.
  The focused field also has the error as its accessible description.
- A dialog takes its height from its content, and grows when a warning or an error appears.
  Its text wraps, and is never cut.

### Remove Source dialog

Remove Source on the FreshRSS source opens one dialog, which holds the confirmation, the send and the result.
[freshrss.md](freshrss.md#marks) defines "pending mark".
The look is [design B](../design/freshrss/README.md#design-b-a-block-under-the-header).
The texts are in the rules here.
Where the design differs from a rule here, the rule holds.

- The confirmation has the lines and the buttons that the [Actions](#actions) section states.
  With pending marks, it then gives their number.
  It says "3 marks are not sent yet. R2S2 tries to send them first. Marks that it cannot send are lost."
  For one mark it says "1 mark is not sent yet. R2S2 tries to send it first. If it cannot, the mark is lost."
  With none, it has no such line.
  Cancel has the initial focus, and Enter presses it.
- Remove checks the pending marks again.
  With none, it deletes the source at once.
  Otherwise it first sends them.
- While it sends, the dialog stays open, with only "Cancel".
  It says "R2S2 stops after 10 seconds at most. Cancel keeps the source.", and shows "Sending 3 marks…" with a spinner.
  The send does not wait for a sync run, and is not a FreshRSS sync.
  This is an exception to the [freshrss.md](freshrss.md#marks) rule that a pending mark goes out with the next FreshRSS sync.
- Cancel, Escape, closing the dialog, closing the main window or Quit stops the send.
  The source stays, unsent marks stay pending, and sent marks stay sent.
  When the server took marks, a FreshRSS sync then runs.
  Each of these also closes the confirmation, and keeps the source.
- When the database fails at the delete or during the send, the dialog closes and the source stays.
  Only the log says why.
- The send also takes each mark that the user makes while it runs, and then shows "Sending 1 more mark…".
  The app deletes the source only when no mark is pending, or when the send fails.
  The whole send takes 10 seconds at most.
- From the time the confirmation opens until the dialog closes or the send ends,
  no sync [moves a Local feed](freshrss.md#moved-local-feeds) into the FreshRSS source.
- After a good send, the dialog closes and the source is gone.
  A send that fails with no mark left ends in the same way.
- After a failed send, the app removes the source, and the dialog says why, with "Done".
  It has no way to keep the source.
  Done has the focus, and Enter or Escape closes the dialog.
  Closing the dialog, closing the main window or Quit closes it too.
  Another removal leaves it open.
  A screen reader reads the heading, the cause and the last line as the description of "Done".
  - Its heading counts the marks that are left:
    "3 marks were not sent" when all of several are left, "2 of 3 marks were not sent",
    "1 of 3 marks was not sent", or "1 mark was not sent" when the send had one mark.
  - Its cause is one of these:
    "The server refused the sign-in.",
    "R2S2 could not reach the server.",
    "The server answered with error 503." with the number of the status only, and no status name,
    "The server did not answer as FreshRSS.",
    "R2S2 cannot trust the certificate of the server." or
    "The send did not finish in 10 seconds."
  - Then it says "The source is removed from R2S2. The server keeps the old state of these articles."
    With one mark left, it ends in "this article."
- Removing the source deletes its local data and the stored login.
  It deletes nothing on the server.
  A sync run that is under way drops its results for the removed source.

### OPML

- "Export OPML…" asks for a file, and writes an OPML file that holds each feed of the Local source, in its folder.
  A feed with no folder is at the top level, and a folder with no feed is left out.
  The owner imports that file in the FreshRSS web page, to move the feeds to the server.
- The app writes a temporary file in the folder of the target, and renames it.
  A file that it replaces keeps its permissions.
  When "Export OPML…" cannot write its file, the app says "R2S2 could not save the OPML file." with the reason from the system.
  It says so in a small dialog with a "Done" button.
  Done has the focus, and Escape closes the dialog.
  A file that was there before stays as it was.
- Import OPML decodes the XML entities in attribute values, such as `&amp;` in a feed URL.
  It decodes each value once.
  So a file from "Export OPML…" imports with the same URLs and folder names.
  There is one exception.
  Two Local feeds whose URLs match by the [URL rules](#refresh) import into an empty app as one feed.
  A URL that is already stored with an entity stays as it is.

### Refresh

- The sync loop refreshes every Local feed at start and every 15 minutes.
  A [FreshRSS sync](freshrss.md#sync) runs at those times too.
- The core accepts `SyncCommand::RefreshAll` and `SyncCommand::RefreshFeed(id)`.
  The View menu sends them.
- Add Feed and an OPML import ignore white space around a feed URL.
  The core saves the URL without it, and fetches the new feed at once.
- Add Feed and Import OPML always put new feeds in the local source (id 1).
  The folder rules below hold for a selection in that source.
  With a selection in the FreshRSS source, Add Feed puts a new feed in "Unfiled" of the Local source.
  A new feed goes to the folder of the selection.
  That is the selected folder, or the folder of the selected feed.
  With nothing selected, or with the Starred row, a source or the "Unfiled" folder selected, the feed goes to "Unfiled".
  It also goes to "Unfiled" when the selected feed is in no folder.
- After Add Feed saves a feed address, the window selects the feed that the address names, as a click on its feed row does.
  This holds for a new feed and for a feed that the app already has.
  The folder of the feed opens and stays open, and so does its source while the sidebar shows source headers.
  The sidebar scrolls to the row, and the open article closes first.
  A feed that the app already has stays in its folder, and no message shows.
  It opens its first unread article, which becomes read.
  A new feed opens no article, because its articles arrive after the selection.
  A feed that no source lists has no row in the sidebar, and Add Feed does not select it.
- Add Feed refuses an address that does not start with `http://` or `https://`, after it trims the white space.
  Nothing changes on screen, and the app logs a warning.
  A save that fails selects nothing and changes nothing on screen either, and the app logs a warning.
  An OPML import selects nothing.
- For Add Feed and Import OPML, a URL rule decides whether the app already has a feed.
  It has the feed when a stored URL matches the address by one of these two URL rules:
  1. the URL is the same text;
  2. the URL is the same, apart from `http` or `https`, a leading `www.`, a slash at the end of the path,
     and the letter case of the scheme and host.

  The app ignores the letter case of the scheme only in a stored URL.
  Add Feed and Import OPML refuse an address whose scheme is not in lower case.
  When more than one stored URL matches, Add Feed selects the feed with the same text.
  With none, it selects the first in list order: the sidebar rows from the top.
  Such a feed keeps its folder and its stored URL, and Add Feed fetches it again.
  A feed of the FreshRSS source is different: Add Feed selects it, adds nothing, and fetches nothing from its site.
  An OPML import fetches a found Local feed again too.
  It adds only the first of two matching addresses in one file, and fetches a feed only once.
- Import OPML makes each top-level folder of the file, also one that gets no feed, and the sidebar shows it.

### Sync status

- The sync loop sends two `UiUpdate` events.
  `SyncStarted` goes out when a sync starts, and `SyncDone` when it is done.
  A sync is each fetch run and each FreshRSS sync of the sync loop.
  The runs are the first refresh at start, the timed refresh, Refresh All, Refresh Feed, the fetch of a newly added feed (`SyncCommand::AddFeed`),
  and the FreshRSS sync after a sign-in (`SyncCommand::SyncFreshRss`).
  After a FreshRSS sync that changes a feed, a folder or an article, the loop sends `SourceSynced`.
  The window then reloads the sidebar, the counts and the list.
  A sync with no change reloads nothing.
  The reload keeps the selection, the filter, the open article and the read or unstarred rows of the list.
  A selected feed or folder that is gone clears the selection, as Remove Feed does.
  The sync state is "running" from the started event to the done event.
  One loop run sends one started event and one done event, and the pairs never nest.
  Each started event is followed by exactly one done event, on every path, errors included.
  A run that fetches nothing sends the pair with no other update between.
  Examples are a run with no feeds, a failed `get_feeds`, and a feed id that is not found.
- The app keeps the sync state as `sync_running`, and copies it to the window property `sync-running`.
  The toolbar reads it to show the busy indicator.
- While the sync state is running, the right end of the toolbar shows a busy indicator.
  It is a spinner with the accessible label "Sync running", and the text "Syncing…".
  Both go when the sync state is no longer running.
  The indicator takes no fixed width, so it clips no button at the minimum window width.
- A sync error stays in the log.
  The window shows no error, except the [message block](#message-block) after a failed FreshRSS sync.

### Saving a fetch

- A fetch of a Local feed keeps `is_read` and `is_starred` of an article that it updates.
  A new Local article is unread and unstarred.
  The state of a FreshRSS article follows [freshrss.md](freshrss.md#sync).
- The sync saves the articles of a 200 and the values of the feed from it in one transaction.
  The values are the title, `site_url`, `ETag`, `Last-Modified` and the time of the last fetch (`last_fetched_at`).
  Either all of them are stored, or none.
  A 200 with no articles stores the new values.
  A failed save is any error in the transaction, its commit included.
  This holds for a 200 with articles and for a 200 with none.
  After a save succeeds, the core sends `FeedMetaUpdated`, `ArticlesAdded` and `UnreadCountChanged` for that feed, after the commit.
- The sync stores the title of an article and of a feed as plain text.
  A known HTML text tag, such as `<em>`, `<a href="…">` or `</span>`, goes, and the text around it stays.
  A tag that breaks a line, such as `<br>` or `<p>`, becomes a space.
  Other text in angle brackets stays, such as `Vec<String>` or `<dialog>`.
  A tag of one uppercase letter stays when the title has no close tag for it, such as the `<B>` of `Option<B>`.
  An opening tag with attributes stays when they hold no `=`, such as `<span hidden>`.
  An HTML entity becomes its character, so `&lt;em&gt;` in the HTML of a title shows as `<em>`.
  In an Atom feed, the feed parser decodes such a title twice, so that `<em>` goes as a tag.
  An `&` with no `;` after its name stays as written, such as in `?a=1&copy=2`.
  Control characters that are not white space, soft hyphens, zero width spaces and byte order marks go.
  Runs of white space collapse to one space, and none stays at the start or the end.
  The no-break space (U+00A0) counts as white space.
  A title with no text left counts as no title.
  A stored title changes only when a later fetch brings that article or feed again.
- When the save fails, nothing from that answer is stored.
  The next fetch sends the old validators, so it gets the full feed again, and stores the values of that later answer when its save succeeds.
  The core sends `UiUpdate::SyncError` for that feed, and no other update about that feed from that answer.
  It sends no `FeedMetaUpdated`, no `ArticlesAdded` and no `UnreadCountChanged`.
  `SyncDone` and the log follow the Sync status section.

### Database

- The database has schema version 5.
  When the app opens a database with an older version, it updates the database step by step to version 5.
  Each step sets its own version number.
  The step to version 3 is one transaction, with its version number.
  That step deletes each Feedly source, with its folders, feeds, articles and tokens.
  After it, `sources` has only the columns `id`, `kind`, `name` and `expanded`, and `kind` can only be `local`.
  `feeds` loses the column `feedly_id`.
  The local source and its folders, feeds and articles do not change.
  If the step to version 3 fails, the database stays at version 2, and the app stops with the error.
- The step to version 4 is one transaction, with its version number.
  It adds the stored icon and the time of the last icon attempt to `feeds`.
  Existing feeds get no icon and no attempt time, and keep all other values.
  If the step to version 4 fails, the database stays at version 3, and the app stops with the error.
- The step to version 5 is one transaction, with its version number.
  A source can then also be a FreshRSS source, and there is at most one.
  The app never gives the id of a removed source to a new one.
  The step adds the table for the account, which holds the server address, the user and the sign-in token.
  It also adds the columns that the FreshRSS sync uses on feeds and articles.
  Existing rows keep all their values, and get nothing in the new columns.
  If the step to version 5 fails, the database stays at version 4, and the app stops with the error.
- At start, the app reads the stored icon of each feed that has one.
  A stored icon that does not load as an image is logged and left out.

### Feed icons

- A feed with no stored icon shows a generic feed glyph on a square tile.
  The same look applies in the sidebar and the article list, in the light theme and in the dark theme.
  The tile is the selected-row text color at 6% on a selected row in the focused pane.
  It is the text color at 8% on a selected row in a pane that is not the focused pane.
  It is the text color at 12% on an unselected row.
  The glyph is in the selected-row text color on a selected row in the focused pane.
  It is in the secondary text color on any other row.
  The glyph is 56% of the tile.
  The feed glyph and the folder icon come from the upstream Lucide set, with its license, as the Toolbar section says.
  The stand-in icons in `docs/design/feed-icons/icons/stand-in/` are not used.
- A site icon shows as the site gives it, with no backing tile and no ring.
  The same look applies in the sidebar and the article list.
- The display draws an icon with its aspect kept and with rounded corners.
  A non-square icon is one whose width differs from its height.
  It is drawn whole, centered on a field in the text color at 12%, in the icon square.
  The field is the text color at 12% on every row, a selected row included, and not the selected-row text color.
  The display does not cap a small icon: it draws it at the icon size.
- The sizes of the icons and the rows are in `docs/design/feed-icons/README.md`.
  They are the "Sizes" table, column A, and the "Chosen" section, with the looks of this section.
  The "Sizes" column A wins over any value read from a render.
- The site link of a feed is its first usable link with `rel="alternate"` or with no `rel`.
  When it has none, the site link is the first usable link.
  A link is usable when its `href` resolves to an absolute `http` or `https` URL.
  An `href` that is empty after white space is trimmed is not usable.
  The exception is an `href` under an absolute `xml:base`, where it is that base URL.
  Only usable links count, for the alternate rule and for the first-link fallback.
  The `rel` value is one value, compared without regard to case, as Atom defines it.
- A relative site link resolves against its in-scope absolute `xml:base`, from the link or its nearest ancestor that has one.
  With none, it resolves against the final feed URL, after redirects.
  A link that resolves against the final feed URL takes no user name or password from it.
  A relative feed image resolves the same way: against the final feed URL, with no user name or password from it.
  A relative `xml:base` with no absolute base above it is not used.
  The core passes no base URI to the parser.
  The fetch stores the result as `site_url`.
  This changes the stored `site_url` of some feeds at the next fetch that gives a 200.
  A 304 keeps the stored `site_url`.
  A 200 with no usable link keeps the stored `site_url` too.
- The core accepts PNG, JPEG and ICO icons.
  The format comes from the content bytes, and not from `Content-Type`.
  A response in another format, such as SVG, or one that does not decode, fails.
  The core makes one PNG per feed, at most 128 by 128 pixels.
  The PNG keeps the aspect of the image.
  A smaller icon keeps its own size, and is not enlarged.
- The core stores the time of each icon attempt, a success or not.
  Any feed with no attempt time gets an icon attempt at its next sync.
  That covers existing, imported and added feeds.
  It tries again 7 days after the last attempt, so a site with no icon is tried once per 7 days.
  An attempt time in the future counts as due, so a clock set back does not stop icon attempts.
  Refresh Feed also tries the icon of that one feed again, and ignores the 7-day wait.
  Refresh All, the refresh at start and the 15-minute refresh keep the 7-day wait.
- Each new icon shows in the sidebar rows and the article rows as soon as it is stored.
  Icon fetches do not count toward the sync state "running".
  So they show no busy indicator, and Refresh All and Refresh Feed stay enabled.
  The Toolbar and Actions sections disable them only while the sync state is running.
- Each feed has one icon, stored in the database with the feed.
  The sync loop fetches it from the site of the feed.
  The app uses no outside favicon service.
- The home page of a feed is its `site_url`.
  A stored `site_url` that is not an absolute `http` or `https` URL counts as no site link.
  A feed with no site link uses the origin of its feed URL: scheme, host and port, such as `https://example.com/` for `https://example.com/feed.xml`.
  The core reads the first 1 MB of the home page, within 10 seconds, and parses the part it read.
  That holds after a cap, a timeout or an error, so a cap hit on the home page is not a failure.
  A home page answer that is not a success status counts as a fetch error.
  The home page is unreadable only when nothing was read.
  The parse of the home page stops after 2 seconds, and keeps the links found by then.
- The core tries these candidates in order, and takes the first that works.
  They are the declared `apple-touch-icon` links, the declared `rel=icon` links, `/favicon.ico`, and the image of the feed.
  The image of the feed is Atom `<icon>` first, because it is square, then Atom `<logo>` or RSS `<image>`.
  A declared `apple-touch-icon-precomposed` link counts as an `apple-touch-icon` link.
  It ranks with those links, by size and page order.
  A link whose `rel` holds both `icon` and `apple-touch-icon` is one candidate, and counts as `apple-touch-icon`.
  A `<link>` inside a comment or an element whose content is not markup is not a declared link.
  Those elements are `script`, `style`, `title`, `textarea`, `xmp`, `iframe`, `noembed`, `noframes` and `plaintext`.
  `rel` values match with no regard to case.
  The same URL declared twice counts once, at its best place.
  Two URLs that differ only in the fragment count as one.
  A relative icon URL resolves against the URL of the page that declares it, after redirects.
  A home page that cannot be read still leads to `/favicon.ico` and the image of the feed.
  `/favicon.ico` uses the origin of the final home page URL, after redirects.
  When the home page could not be read, it uses the origin of the site link.
- Within each declared kind, the largest declared size comes first, then the next largest.
  A link that declares several sizes ranks by its largest.
  Links with no declared size come after the sized ones, in page order.
  A link with `sizes="any"` ranks with the links that declare no size.
  An ICO file uses its largest entry.
- One icon attempt tries at most the 8 best declared links, in the ranking order, then `/favicon.ico` and the image of the feed.
  The 8 count after these links are dropped:
  - duplicates;
  - links with an empty `href`;
  - links that do not resolve to a URL;
  - links that are not `http` or `https`.
  A URL counts once in the whole walk.
  `/favicon.ico` and the image of the feed are skipped when the walk already tried the same URL.
  The 60 seconds start when the attempt gets one of the 4 slots, and include the home page.
  A request still running at 60 seconds is cut off.
  The attempt then counts as failed, so the retry waits 7 days.
- A candidate fails on a fetch error, a cap hit, an unaccepted format, an image wider or taller than 1024 pixels, or a decode error.
  A failed candidate moves to the next one.
  A failed fetch keeps the old icon.
  The window shows no error, as the Sync status section says.
- The icon attempt for a feed follows that feed's article fetch in the same sync, and does not block the article sync.
  After a fresh download (200), it uses the `site_url` as stored after that 200, and the parsed feed image.
  That `site_url` is the new usable link, else the kept one.
  After "not modified" (304), it uses the stored site link, or the origin of the feed URL when there is none.
  It has no feed image candidate then.
  After a failed article fetch, there is no icon attempt and no attempt time is recorded.
  A failed save, as the Saving a fetch section says, counts as a failed article fetch.
  Both hold for Refresh Feed too, so the next sync tries again.
- At most one icon fetch runs for a feed at a time.
  A new attempt for a feed whose fetch is still running is dropped.
  The running attempt stands for the dropped one.
  So a Refresh Feed during a running attempt gets the result of that attempt.
  The attempt time is recorded when the attempt ends.
  At most 4 icon attempts run at once in the whole app, one per feed.
  An attempt makes its requests one after another: the home page, then each candidate.
- Each icon response is capped at 256 KB and 10 seconds.
  At most 5 redirects are followed, for icon responses and for the home page.
  Only `http` and `https` URLs are fetched, at every redirect too.
  LAN and loopback addresses are allowed.
  An image wider or taller than 1024 pixels is refused before it is decoded.

### Appearance

- The window uses Slint's std-widgets in the style of the platform, with no outside design guide.
- The window meets WCAG 2.2 level AA, in the light theme and in the dark theme.
  The gaps that the design page records are the exception.
  They are the spinner arc in cupertino dark, and the drag target of a splitter.
  A third gap is that accessible names, roles and descriptions reach no assistive technology in the current Slint build.
  The theme follows the system setting.
- The text of a selected row is black or white, by the lightness of the accent.
  It meets 4.5:1 in every style.
  It applies to the title, the feed name, the time or date, the summary, the unread dot, the unread count, the chevron and the folder icon of the selected row of the focused pane.
- The selected row of a pane that is not the focused pane shows on gray.
  The gray is the text color at 12% over the pane background, as an opaque color.
  It differs from the pane background by at least 1.2:1.
  Its title and its secondary text meet 4.5:1 on it, in fluent and cupertino, light and dark.
  A toolbar button, a header button, the Star button or a splitter with the keyboard focus does not change which pane is the focused pane.
- Secondary text is the text color at 70% alpha.
  That covers dates, feed names, unread counts, header details and the empty-list texts.
- The row and icon sizes of the sidebar and of the article list are in `docs/design/feed-icons/README.md`.
  The colors, the alpha values and the contrast figures are in `docs/design/main-window-cleanup/README.md`.
  The code follows that page and its design B source.
  Two things differ from design B.
  The Sidebar button has no mark under its icon.
  The pane focus shows by the selection color, in place of a border.

## Planned

The rules of the FreshRSS account and its sync are in [freshrss.md](freshrss.md).
That file defines "FreshRSS sync".

### Menu bar

- **Not built** The Edit menu has the item "Remove Folder", right after "Rename Folder…".
  It has no shortcut key and no ellipsis.
  This changes the line "Edit holds Rename Folder…, Remove Feed, Move to Folder, Copy Feed URL and Remove Source."
  It adds Remove Folder to the line "Remove Feed and Remove Source have none, because a confirmation asks for no input."
  It also adds to the line "Import OPML, Export OPML, Quit, Rename Folder, Remove Feed, Move to Folder, Copy Feed URL and Remove Source are in the menus only."

### Actions

- **Not built** Remove Folder removes only the folder.
  Its feeds move to "Unfiled" of the same source.
  No feed and no article is lost.
  This adds Remove Folder to the line that starts "The menus, the toolbar, the list header and the context menu of an article row offer only these actions."
- **Not built** Remove Folder always asks for confirmation first, also for a folder with no feeds.
  A small dialog has the title "Remove Folder".
  It asks "Remove the folder “<name>”?", where "<name>" is the folder name.
  Then it says "Its feeds move to Unfiled. This removes it from R2S2 only."
  For a folder with no feeds, it says "It has no feeds. This removes it from R2S2 only."
  The app checks for feeds when it opens the dialog.
  It has Remove and Cancel buttons.
  Cancel has the initial focus, so Enter does not remove.
  Escape cancels.
  This adds to the line "Remove Feed and Remove Source ask for confirmation first, from the menus and the context menu."
- **Not built** Remove Folder in the Edit menu acts on the selected folder, and is disabled unless the selected row is a folder.
  In the context menu it acts on the folder of the row that the menu opened on, and does not change the selection.
  This adds to the line "Remove Feed, Rename Folder and Remove Source in the menus act on the selected sidebar row."
  It also adds to the line "The Starred row has no context menu, and the existing disabled rules for its kind apply to Refresh Feed, Remove Feed, Rename Folder and Remove Source."
- **Not built** Remove Folder is disabled for the "Unfiled" folder of every source, and for the folders of the FreshRSS source.
  That covers the Edit menu and the context menu.
  This adds to the lines "Rename Folder is also disabled for the synthetic "Unfiled" folder (id -1), in the menus and the context menu."
  and "Remove Feed, Move to Folder and Rename Folder are disabled for the feeds and folders of the FreshRSS source."
- **Not built** Remove Folder is also disabled while the [Remove Source dialog](#remove-source-dialog) sends.
  That holds for every source, in the Edit menu and in the context menu.
  This adds to the line "While the [Remove Source dialog](#remove-source-dialog) sends, Remove Feed and Remove Source are also disabled."
- **Not built** When Remove Folder removes the selected folder, nothing is selected, and the open article closes.
  The app also clears the saved keys of that folder: it sets `selected_folder_id` to -2, and `selected_folder_source_id` to -1.
- **Not built** Removing a folder that is not selected keeps the selection, as a move does.
  A selected feed of that folder stays selected, and the sidebar scrolls to its row.
  A selected "Unfiled" folder of the same source reloads its list, and keeps the filter state and the open article.
  A selected source or the Starred row does not reload its list.
- **Not built** When the store write of Remove Folder fails, nothing changes on screen, and the app logs a warning.

### Sidebar

- **Not built** The context menu of a folder row holds Rename Folder…, and Remove Folder right after it.
  This changes the line "The context menu of a row holds Remove Source, Rename Folder…, or the items of a feed row, by row kind."
  For the "Unfiled" folder, both items show disabled.
  This changes the line "For the "Unfiled" folder, Rename Folder… is shown disabled."
