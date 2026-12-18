# Main window

The main window of the app: its menus, its toolbar, and its three panes.
The sidebar, the article list and the article view sit side by side.
Code: `crates/r2s2-slint/ui/*.slint`, `crates/r2s2-slint/src/app.rs` and `crates/r2s2-core`.

## Behavior

### Layout

- The window has a minimum size of 640 by 400 pixels, and a preferred size of 1100 by 700.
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
- The sidebar can hide.
  The View item, Control+Alt+S and the Sidebar button of the toolbar hide and show it.
- Hiding and showing the sidebar animate.
  The sidebar width goes to 0, or back to its shown width, in about 180 milliseconds with an ease-out curve.
  The article list and the article view slide along with the edge of the sidebar.
  The article list keeps its width, and the view takes the rest.
  The sidebar clips its rows to its width, so nothing draws outside it.
- The state of a hidden sidebar applies at once, at the start of the animation.
  Its rows, its splitter and its header take no click, no Tab focus and no key.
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
  The article list shrinks first, down to 160 pixels.
  The sidebar shrinks next, down to 180 pixels.
  At the minimum window width, the sidebar is 180 pixels and the list is 160.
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
  The two header buttons are the exception: a click on one does not change the focused pane, also while the button is disabled.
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
  The count is the unread articles in the list shown.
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
  With no feeds, the sidebar shows "No feeds yet. Use Add Feed or Import OPML."
  With no feeds, the list shows "No articles yet."
  While the filter leaves the list empty, and the selection holds at least one article, read or unread, the list shows "No unread articles."
  A selection with no articles at all shows "No articles yet."
- No text in the window is smaller than 12 pixels.

### Menu bar

- The window uses Slint's `MenuBar`, with four menus: File, Edit, View and Article.
  On macOS it is the native menu bar.
- File holds Add Feed… (Control+N), Import OPML… (Control+Shift+O) and Quit (Control+Q).
  Quit saves everything that closing the window saves, then closes the app.
- Edit holds Rename Folder…, Remove Feed and Remove Source.
- View holds the sidebar item (Control+Alt+S), the filter item (Control+Shift+H), Refresh All (Control+R), Refresh Feed (Control+Shift+R) and Reset Pane Widths (Control+0).
- Article holds Next Unread (N), Mark All Read (L) and Open in Browser.
  N and L are the keys of the Behavior > Keyboard section, so each menu item has the same key as its key binding.
  Neither key fires while a text field of a dialog has focus.
- Each action appears in one menu.
- The sidebar item is one item with no check mark.
  Its title is "Hide Sidebar" while the sidebar shows, and "Show Sidebar" while it hides.
- The filter item has no check mark.
  Its title is "Show Read Articles" while the list shows unread articles only, and "Hide Read Articles" while it shows all.
  With nothing selected, the title is "Hide Read Articles", the item is disabled, and the key does nothing.
- Each shortcut uses `Control`, which Slint maps to Command on macOS, except N and L.
  No new shortcut takes a key that the Behavior > Keyboard section already uses.
- Add Feed, Import OPML, Quit and Reset Pane Widths are always enabled.
  So is the sidebar item.
- The Edit items stay enabled while the sidebar is hidden.
- A menu item is disabled while its action cannot run.
- A menu item that needs more input ends in an ellipsis: Add Feed…, Import OPML… and Rename Folder….
  Remove Feed and Remove Source have none, because a confirmation asks for no input.

### Toolbar

- The window has a toolbar over the panes.
- The toolbar has six icon-only buttons, in this order.
  They are Sidebar, Add Feed, Refresh All, Refresh Feed, Next Unread and Open in Browser.
  Mark All Read is a header button of the article list, as the Layout section says.
  Import OPML, Quit, Rename Folder, Remove Feed and Remove Source are in the menus only.
  The context menu keeps the removal and rename items.
- Open in Browser is in the toolbar and in the Article menu only.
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
- The toolbar and the header buttons sit inside the key scope.
  N, L, J, K and the arrow keys work while a toolbar button or a header button has focus.
  N and L also work while a splitter has focus.
- Tab moves through the enabled toolbar buttons from left to right.
  Then it moves to the key scope that holds the panes, then to Mark All Read, then to the filter button, then to the first splitter, then to the second splitter.
  A disabled header button is not in the order.
  With the sidebar hidden, only the second splitter is in the order.
  Shift+Tab goes back.
- A focused toolbar button or header button that becomes disabled gives the keyboard focus back to the key scope.
  An example is Refresh All when a sync starts.
  The pane that last had focus then keeps working.
- Enter and Space activate the focused button.
- The icons come from the Lucide set, which has an open license.
  The app copies of the icons and the license file of the set are in `crates/r2s2-slint/ui/icons/lucide/`.
  The build embeds the icons in the binary.

### Actions

- The menus, the toolbar and the list header offer only these actions.
  Add Feed, Import OPML, Quit, Open in Browser, Next Unread, Mark All Read, Remove Feed, Rename Folder, Remove Source, Refresh All, Refresh Feed, the sidebar toggle, the unread filter toggle and Reset Pane Widths.
  Star, mark as unread and search are not part of this area.
- Each action that already has a keyboard key or a context menu entry keeps it.
  The menu, the toolbar and the header buttons call the same code as the key and the context menu.
- The Open in Browser menu item and toolbar button open the link only when it passes the check of the Article view section.
  A link that fails the check opens nothing, and the action stays enabled.
- An action that cannot run shows as disabled, in the menu, in the toolbar and in the list header.
  The Behavior > Menu bar line "A menu item is disabled while its action cannot run" covers the menus only.
  No menu item and no status line shows the reason, because only a toolbar button and a header button have a tooltip.
  The toolbar button or header button of a disabled action has a tooltip with the reason, as the Toolbar section says.
- The app offers no Feedly login.
  The local source (id 1) is the only source that the app makes, so the sidebar shows no source header.
- Remove Feed and Remove Source ask for confirmation first, from the menus and the context menu.
  A small dialog names the feed or the source that the action acts on, and says what goes with it.
  It has Remove and Cancel buttons.
  Cancel has the initial focus, so Enter does not remove.
  Escape cancels.
  The removal is local, and the dialog says so: "This removes it from R2S2 only."
- Remove Feed, Rename Folder and Remove Source in the menus act on the selected sidebar row.
  In the context menu they act on the row that the menu opened on, and do not change the selection.
  Each is disabled unless the selected row is of its kind: a feed, a folder or a source.
  Remove Source is also disabled for the local source (id 1), as the context menu is.
  Rename Folder is also disabled for the synthetic "Unfiled" folder (id -1), in the menus and the context menu.
- Mark All Read is disabled only when nothing is selected.
- Mark All Read marks the articles of the selection as read.
  It then selects the next sidebar row of the same kind with unread articles: a folder after a folder, a source after a source, a feed after a feed.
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
- Refresh All sends `SyncCommand::RefreshAll`.
  Refresh Feed sends `SyncCommand::RefreshFeed` for the selected feed.
- Refresh Feed is disabled when no feed is selected.
- Refresh All and Refresh Feed are disabled while the sync state is running.
  Their shortcut keys do nothing then.
- A key that runs an action follows the enabled state of the action.
  When the action is disabled, the key does nothing.
  This covers N, L and the new shortcuts.
- Next Unread is disabled when no article in any feed is unread.
  With a source selected, it looks in that source's article list first, as it does for a folder today.
  When none of them is unread, it moves on to the next feed or folder with unread articles, counted from the selected source.
  It can select a feed or folder that a hidden sidebar holds.

### Sidebar

- The sidebar lists sources, folders and feeds as one flat list.
  A source header shows only when there are two or more sources.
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
- The key steps in the sidebar select the row and show its list.
  They open no article, and they mark nothing read.
- The context menu of a row holds Remove Source, Rename Folder… or Remove Feed, by row kind.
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
- Removing a source clears the selection on screen, and the saved keys `selected_feed_id`, `selected_folder_id`, `selected_folder_source_id`, `selected_source_id` and `selected_article_id`.
  It does so only when the selection is that source, or one of its folders or feeds.
  Removing a source that holds no part of the selection leaves the selection as it is.
- Removing a feed, or a source with that feed, removes its articles too, starred ones included.
  Removing a feed deletes its articles through the foreign key.
  Removing a source deletes its feeds, and their articles go the same way.
- When a removal leaves one source, its header hides.
  If that source itself is selected, the selection clears.
  A selected folder or feed of that source stays selected.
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
- Source, folder and feed rows are 32 pixels apart, and the list starts 6 pixels below the header.
  The 6 pixels do not scroll.
  The selected row is a rounded rectangle, 30 pixels high with a radius of 6, inset 6 pixels from the left and right edges of the pane.
  So the selected rows of two neighbours are 2 pixels apart.
  Folder rows and feed rows have one font weight.
  The icon sizes are in the "Sizes" table, column A, of `docs/design/feed-icons/README.md`.
- A sidebar row whose title is cut off shows a tooltip with the full title.
- The app saves the selected source, feed or folder with its source, and the selected article.
  The saved keys are `selected_feed_id`, `selected_folder_id`, `selected_folder_source_id`, `selected_source_id` and `selected_article_id`.
  Selecting a feed, a folder or a source sets the keys of that selection, and gives the other keys their none value.
  The none values are -1, and -2 for `selected_folder_id`.
  Selecting any of them also clears `selected_article_id`.
  A missing key or -1 means no saved source.
- `selected_folder_source_id` is the id of the source that lists the selected folder.
  For the "Unfiled" folder of the local source, that is 1.
  Only "Unfiled" (id -1) is ambiguous, because every other folder id belongs to one source.
- The app selects the saved selection and article again at the next start.
  If more than one saved key is set, it checks the feed first, then the folder, then the source.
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
- After a restart, the saved article is in the list although it is read, in its place by date.
  This holds only when the restored selection holds the article.
  The restore opens it.
- The selected row, a source row too, shows on the accent color while the sidebar is the focused pane.
  Its title, its unread count, its chevron and its folder icon are then in the selected-row text color.
  The icon of a feed row keeps its own colors.
- While another pane is the focused pane, the selected row shows on gray.
  Its title is in the text color, and its unread count, chevron and folder icon are in the secondary text color.

### Article list

- A folder shows only its unread articles by default, and a feed shows all its articles.
  The "Unfiled" folder and a source count as folders.
  Each selection of a sidebar row sets this default again.
  That covers a click, a click on the selected row, a key step, the jump of Mark All Read or Next Unread, and the restore at start.
- The header of the article list has a filter button, and the View menu has a filter item with the key Control+Shift+H.
  The button, the item and the key run the same code.
  They switch the list between unread articles only and all articles.
  The switch changes only the list on screen, and nothing is saved.
  The choice lasts until the next selection of a sidebar row.
  A reload of the list from a sync or from a feed removal keeps it.
- The accessible name of the filter button is always "Unread only", with a checked state.
  The state is true while the list shows unread articles only.
  Its tooltip has the text of the menu item.
  With nothing selected, the filter is off: the button is not checked, and it is disabled.
- After a switch, the list scrolls so that the row of the open article is visible.
  With no open article, it scrolls to the top.
  No other article opens, and the focused pane does not change.
- While the list shows unread articles only, an article that becomes read stays in the list.
  It shows as read, in its place by date, until the next selection of a sidebar row or a use of the filter.
  A sync adds new articles to the list and removes none.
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
- An article row shows the icon of its feed, only while the selected row is a folder, the "Unfiled" folder or a source.
  While a feed is selected, no row shows an icon, and there is no icon gutter.
  The rule depends only on the kind of the selected row.
  A folder that holds one feed still shows icons.
- An article row has a fixed height of 90 pixels.
  The icon size, and the gutter and dot sizes, are in the design record named in the Feed icons section.
- The top line of an article row shows the feed name at the left, and the time or date at the right.
  Every view has this one row layout, a single feed included.
  The time or date, when the article has one, shows in full.
  The feed name is cut with an ellipsis.
  The room for the feed name is the width of the top line, less the time and an 8 pixel gap.
  The 8 pixel gap stays when the article has no date.
  The room is never below zero.
  The feed name is hidden when less than 14 pixels remain for it.
  There is no list width threshold, so only the room left for the name decides.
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
- The unread dot sits in a narrow gutter before the icon, or before the text when the row has no icon.
  A read row keeps the gutter, so the rows line up.
- The selected row shows on the accent color while the article list is the focused pane.
  Its title, its dot, its feed name, its time or date and its summary are then in the selected-row text color.
- While another pane is the focused pane, the selected row shows on gray.
  Its title, its feed name, its time or date and its summary keep their normal colors, and its dot is on the accent.
- A click on a row selects the article and marks it read.
- When the title is cut, or the feed name is cut or hidden, the tooltip of the row has two lines.
  The first line is the full feed name in bold, and the second line is the full title.
  This follows the two-line tooltip of a disabled toolbar button.
- The feed icon and the folder icon are decorative.
  They add no accessible label and no role, so the label of a row stays its title.
  The accessible label of a row is its title.
  Its accessible description is the feed name and the time or date, after "Unread" on an unread row.
  The time or date is the same text as on the top line.
  The description is the same at every list width.
  No text is smaller than 12 pixels.

### Article view

- With no article selected, the view shows "Select an article".
- With an article selected, the view shows the title, the date and the body.
  The date is the full date in the local time zone, in the format `%b %d, %Y`, and never the time alone.
  An article with no date shows no date.
- The body text can be selected.
  A click on a link in the body opens it in the browser, only when the link starts with `https://`, `http://` or `mailto:`, in lower case.
  Any other link opens nothing, and the app logs it.
  The window shows no message.
- A heading in the body shows as a bold paragraph.
  It shows without the spaces at its start and end, and a heading with no text does not show.
- In a list in the body, the text of an item starts on the line of its bullet or number.
  Each more paragraph, heading or code line of the item starts on a new line.
  This does not apply to a list where an item has more content after a nested list or quote.
  Each bullet or number of such a list can be alone on its line.
- The article title is 20 pixels.
- The body column is 680 pixels at most, and is centered.
  The view keeps a 16 pixel padding on each side at any width.
  A view narrower than 712 pixels shows a column as wide as the view less the padding.
- Selecting another article scrolls the view to the top.
- The article view is the third pane that can be the focused pane.
  A click in the view outside the body text makes it the focused pane at once.
  A click in the body text gives the text the keyboard focus.
  The view then becomes the focused pane at the next key press, and that key acts on the view.
  Left Arrow in the body text moves the focused pane to the article list, and the keyboard focus with it.
- While the view is the focused pane, Up Arrow and Down Arrow scroll the article by 40 pixels.
  The scroll stops at the top and at the bottom of the article.
  They do not change the selected article.
- When no article is open, the view cannot be the focused pane.
  A click in the empty view does not change the focused pane.
  If the view is the focused pane when the article closes, the article list becomes the focused pane.

### Keyboard

- N runs Next Unread: it selects the next unread article.
  It looks in the article list first, then in the next feed or folder with unread articles.
  It does nothing while Next Unread is disabled.
- L runs Mark All Read: it marks all articles of the selected feed, folder or source as read.
  With a source selected, that is every article of the feeds of that source.
  It then jumps to the next row of the same kind with unread articles.
  It does nothing while Mark All Read is disabled.
- Right Arrow moves the focused pane one step to the right, while no splitter has focus.
  From the sidebar it goes to the article list.
  With an article open, it keeps that article selected and only moves the pane focus.
  With no article open and a list that is not empty, it selects the first row of the list as shown.
  It opens that article as a click on its row does: the view shows it, the list scrolls to it, the app saves `selected_article_id`, and the article becomes read.
  On an empty list it only moves the pane focus.
  The rule also holds while the sidebar is the focused pane and a toolbar button or a header button has the keyboard focus.
  From the article list it goes to the article view, only while an article is open.
  In the article view it does nothing.
- Left Arrow moves the focused pane one step to the left, while no splitter has focus.
  From the article view it goes to the article list.
  From the article list it goes to the sidebar.
  In the sidebar it does nothing.
- On a focused splitter, Left Arrow and Right Arrow move the splitter.
- Left Arrow does nothing in the article list while the sidebar is hidden.
- Up Arrow and K step to the previous row, and Down Arrow and J to the next row, in the sidebar and in the article list.
  In the article view, J and K step to the next and the previous article, as in the list.
  In the article view, Up Arrow and Down Arrow scroll instead, as the Article view section says.
  In the sidebar, a step only selects the row, as the Sidebar section says.
- The app tracks the focused pane in its own property, not only in the keyboard focus.
  While a toolbar button, a header button or a splitter has keyboard focus, J, K, Up Arrow and Down Arrow act on the pane that last had focus, the article view included.
  While a toolbar button or a header button has focus, Left Arrow and Right Arrow move the pane focus.
  On a focused splitter they move the splitter.

### Refresh

- The sync loop refreshes every feed at start and every 15 minutes.
- The core accepts `SyncCommand::RefreshAll` and `SyncCommand::RefreshFeed(id)`.
  The View menu sends them.

### Sync status

- The sync loop sends two `UiUpdate` events.
  `SyncStarted` goes out when a sync starts, and `SyncDone` when it is done.
  A sync is each fetch run of the sync loop.
  The runs are the first refresh at start, the timed refresh, Refresh All, Refresh Feed, and the fetch of a newly added feed (`SyncCommand::AddFeed`).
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
  The window shows no error.

### Saving a fetch

- A sync keeps `is_read` and `is_starred` of an article that it updates.
  A new article is unread and unstarred.
- The sync saves the articles of a 200 and the values of the feed from it in one transaction.
  The values are the title, `site_url`, `ETag`, `Last-Modified` and the time of the last fetch (`last_fetched_at`).
  Either all of them are stored, or none.
  A 200 with no articles stores the new values.
  A failed save is any error in the transaction, its commit included.
  This holds for a 200 with articles and for a 200 with none.
  After a save succeeds, the core sends `FeedMetaUpdated`, `ArticlesAdded` and `UnreadCountChanged` for that feed, after the commit.
- When the save fails, nothing from that answer is stored.
  The next fetch sends the old validators, so it gets the full feed again, and stores the values of that later answer when its save succeeds.
  The core sends `UiUpdate::SyncError` for that feed, and no other update about that feed from that answer.
  It sends no `FeedMetaUpdated`, no `ArticlesAdded` and no `UnreadCountChanged`.
  `SyncDone` and the log follow the Sync status section.

### Database

- The database has schema version 4.
  When the app opens a database with an older version, it updates the database step by step to version 4.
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
  A toolbar button, a header button or a splitter with the keyboard focus does not change which pane is the focused pane.
- Secondary text is the text color at 70% alpha.
  That covers dates, feed names, unread counts, header details and the empty-list texts.
- The row and icon sizes of the sidebar and of the article list are in `docs/design/feed-icons/README.md`.
  The colors, the alpha values and the contrast figures are in `docs/design/main-window-cleanup/README.md`.
  The code follows that page and its design B source.
  Two things differ from design B.
  The Sidebar button has no mark under its icon.
  The pane focus shows by the selection color, in place of a border.

## Planned

- **Not built**: O runs Open in Browser in every pane, the sidebar included, as N and L run their actions.
  It follows the enabled state of Open in Browser.
  It works while a toolbar button, a header button or a splitter has keyboard focus.
  It does not fire while a text field of a dialog has focus.
  It adds to the Keyboard section.
  It changes the Toolbar line "N and L also work while a splitter has focus" to name N, L and O.
- **Not built**: Return runs Open in Browser only while the article list or the article view is the focused pane.
  In the sidebar, Return does nothing.
  A focused toolbar button or header button takes Return itself, as it does now.
  While a splitter has keyboard focus and the last focused pane is the list or the view, Return runs Open in Browser.
  It follows the enabled state of Open in Browser.
  It does not fire while a text field of a dialog has focus.
  It adds to the Keyboard section.
  It adds to the Toolbar line "Enter and Space activate the focused button".
- **Not built**: The Article menu shows O as the key of Open in Browser.
  It changes these Menu bar lines.
  "Article holds Next Unread (N), Mark All Read (L) and Open in Browser" lists Open in Browser with the key O.
  "N and L are the keys of the Behavior > Keyboard section, so each menu item has the same key as its key binding" reads "N, L and O are the keys".
  "Neither key fires while a text field of a dialog has focus" reads "N, L and O do not fire while a text field of a dialog has focus".
  "Each shortcut uses `Control`, … except N and L" reads "except N, L and O".
- **Not built**: The title in the article view is clickable, and opens the article's link in the browser.
  It changes the Toolbar line "Open in Browser is in the toolbar and in the Article menu only" to "Open in Browser is in the toolbar, in the Article menu and in the title of the article view only".
  A click on the glyphs of the title makes the view the focused pane, as a click in the view outside the body text does, and then runs Open in Browser.
  While the article has a link, the title is a link in a `StyledText` that is not selectable.
  So it is never a Tab stop and takes no keyboard focus: Return and O are its keyboard path, and the Tab order does not change.
  It is 20 pixels and bold, as the article title is today.
  Its color is the link color of the body: 70% accent and 30% text color.
  Each line of the title has an underline.
  The pointer is the pointing hand over the glyphs of the title only.
  The click area is the glyphs of each line, and not the title block or the blank space after a short last line.
  While the article has a link, a click on the title block outside its glyphs does nothing.
  It opens no link, and it does not change the focused pane.
  It changes the Article view line "A click in the view outside the body text makes it the focused pane at once", which gains this exception for the title block.
  The title has no hover look and no pressed look.
  The title text shows as written: a `*`, `<` or `[` in it is not read as markup.
  An element around the title has the role button and the article title as its accessible label.
  Its default accessible action does what a click on the glyphs does: it makes the view the focused pane, then runs Open in Browser.
  With no link, the title is plain text in the text color, with no underline, no button role and no pointer change.
  A click on it then acts as a click in the view outside the body text.
  It changes the Article view line "The article title is 20 pixels", which then also states the bold weight, the link color and the underline while the article has a link.
  A click on a row of the article list keeps its meaning: it selects the article.
- **Not built**: Open in Browser uses the same check as a click on a link in the body, which the Article view section states.
  That covers the menu item, the toolbar button, Return, O and the title click.
  Open in Browser stays enabled for a link that fails the check, and it has no new reason text.
- **Not built**: The selected row of the article list is a rounded rectangle with a radius of 6 pixels, inset 6 pixels from the left and right edges of the pane.
  It matches the selected row of the sidebar in radius and inset only.
  The rectangle is 88 pixels high in the 90 pixel row, 1 pixel below the top and 1 pixel above the bottom.
  The gap between the rectangles of two neighbor rows is 2 pixels.
  The article rows have no divider lines.
  The row content has a left padding of 6 pixels from the row edge.
  So the unread dot gutter starts at the left edge of the rectangle, and every element of the row content moves 6 pixels right of where it is today.
  The right padding stays 12 pixels from the row edge, and the top and bottom padding stay 10 pixels.
  The sizes of the icon, the gutter and the dot do not change.
  The scrollbar has no strip of its own.
  At rest it sits in the 6 pixel right margin.
  While the pointer is on the Fluent bar, the bar widens and covers part of the rectangle, as it covers the full-width row today.
  The row height of 90 pixels, the fill colors and the selected-row text colors stay.
  It changes the Article list line "The unread dot sits in a narrow gutter before the icon, or before the text when the row has no icon", for the position of the gutter.
  The icon size and the gutter and dot sizes in the design record of the Feed icons section stay, and its positions move as stated here.
- **Not built**: The Article menu has two more items, Star and Mark as Unread, with the bare keys S and U.
  This rule applies after the O rule above, so the lines named here read "N, L, O, S and U" where they name keys.
  The items act on the open article, and both are disabled with no article open.
  They are toggles, with no check mark, and the title names what the item does.
  The S item is "Star" on an article that is not starred, and "Unstar" on a starred one.
  The U item is "Mark as Unread" on a read article, and "Mark as Read" on an unread one.
  With no article open, the titles are "Star" and "Mark as Unread".
  The key does the same as the item, and does nothing while the item is disabled.
  S and U work in every pane, and while a toolbar button, a header button, the Star button or a splitter has keyboard focus.
  They do not fire while a text field of a dialog has focus.
  They do not change the focused pane or the selection.
  Mark as Unread has no button, and no tooltip gives a reason for it.
  Star has the Star button of the article view, as the Star button rule below says.
  It adds two bullets to the Keyboard section.
  "S runs Star: it stars the open article, or unstars it when it is starred.
  It does nothing while Star is disabled."
  "U runs Mark as Unread: it sets the open article unread, or read when it is unread.
  It does nothing while Mark as Unread is disabled."
  It changes these lines.
  Menu bar: "Article holds Next Unread (N), Mark All Read (L) and Open in Browser" also lists Star (S) and Mark as Unread (U).
  Menu bar: "N and L are the keys of the Behavior > Keyboard section, so each menu item has the same key as its key binding" also names S and U.
  Menu bar: "Neither key fires while a text field of a dialog has focus" also covers S and U.
  Menu bar: "Each shortcut uses `Control`, which Slint maps to Command on macOS, except N and L" also excepts S and U.
  Toolbar: "N and L also work while a splitter has focus" also names S and U.
  Actions: "Star, mark as unread and search are not part of this area" leaves out star and mark as unread, and the list of actions above it gains Star and Mark as Unread.
- **Not built**: Mark as Unread on the open article sets it unread, and Mark as Read sets it read.
  Both are saved at once, as Star is.
  The article stays open, and the article view does not change.
  Its row gets the unread look, or the read look.
  Every unread count in the sidebar changes at once.
  Those are the counts of its feed, its folder and its source.
  They are also the count of the Starred row, when the article is starred, and the total.
  The count in the list header, and the count of the selected row, change when the article counts in the list.
  So the Layout line "It is the same number as the count of the selected row in the sidebar." stays true.
  The rule for an unstarred row that stays in the Starred list is in its own bullet below.
  The Article list line "While the list shows unread articles only, an article that becomes read stays in the list." stays true for an article that Mark as Read sets read.
- **Not built**: An article that Mark as Unread sets unread stays unread while it is open.
  Being open does not mark it read, and it stays unread when another article opens.
  A click on its own row, a key step from another row onto it, or Mark All Read marks it read.
  Mark All Read selects no article on the Starred row.
  It marks the open article read.
  It changes the Article list line "A click on a row selects the article and marks it read." to two sentences.
  "A click on a row selects the article and marks it read, the open row and an unstarred row that stays in the Starred list included."
  "A row of the list that the user steps onto from another row, by J, K, Down Arrow or Up Arrow, does the same."
- **Not built**: The restore at start opens the saved article and never changes its read state.
  It changes the Sidebar line "After a restart, the saved article is in the list although it is read, in its place by date."
  The line then reads "After a restart, the saved article is in the list in its place by date, read or unread as the user left it."
  It changes the Sidebar line "The restore opens it." to "The restore opens it, and its read state stays as saved."
- **Not built**: Next Unread never selects the open article.
  Today its scan of the list wraps and ends on the open article, which is always read.
  The scan now skips the open article.
  The search of the next row does too: a row is a candidate only when it holds an unread article other than the open one.
  With another unread article in the list, N selects it, the wrap included.
  With none in the list and unread articles elsewhere, N goes on to the next row with unread articles, as it does today.
  It never goes back to the open article.
  With no other unread article anywhere, N and the menu item stay enabled, because an unread article exists, and do nothing.
  On the Starred row, N stays in the Starred list.
  It changes the Keyboard line "It looks in the article list first, then in the next feed or folder with unread articles." to add "It never selects the open article."
  It changes the Actions line "Next Unread is disabled when no article in any feed is unread." to add "With the Starred row selected, it is disabled when no starred article is unread."
- **Not built**: Star sets `is_starred` on the open article, and Unstar clears it.
  The change is saved at once.
  A starred article shows a star in its article list row, and in the article view.
  The look is in the two bullets below: the star in the top line of the row, and the Star button in the article view.
  Star and Unstar change the unread count of the Starred row at once, when the article is unread.
  The accessible description of a row that is starred has these parts in order.
  They are "Unread" on an unread row, "Starred", the feed name, then the time or date.
  It changes the Article list line "Its accessible description is the feed name and the time or date, after "Unread" on an unread row."
- **Not built**: While the Starred list shows an article that Unstar clears, its row stays, shown unstarred.
  The Article list lines "While the list shows unread articles only, an article that becomes read stays in the list." and "When the filter changes to unread articles only, the open article keeps its row." stay true for the Starred list.
  While the unstarred article is the open article, a use of the filter keeps its row, and J and K step on from it.
  When it is no longer the open article, the row leaves the list at the next use of the filter.
  Both leave the list at the next selection of a sidebar row.
  The open article stays in the view.
  That row does not count in the list header count or the Starred count, and N skips it.
  So Mark as Unread and Mark as Read on it change no Starred count and no header count.
  Its feed, folder, source and total counts do change.
  It changes the Layout line "The count is the unread articles in the list shown." to "The count is the unread articles in the list shown, not counting an unstarred row that stays in the Starred list."
  Star on that row stars it again, and it counts again.
  A sync keeps that row, as a sync keeps a kept read article.
  Removing a feed or a source removes that row only when the article belongs to the removed feed or source.
- **Not built**: The sidebar has a fixed row "Starred" above the first source.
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
  The look of the row is in the bullet on the Starred row look below.
  It changes the Sidebar line "The sidebar lists sources, folders and feeds as one flat list." to "The sidebar lists the Starred row, then sources, folders and feeds as one flat list."
  The Sidebar line "A source header shows only when there are two or more sources." stays true, because the Starred row is not a source header.
  It changes the Layout line "With no feeds, the sidebar shows "No feeds yet. Use Add Feed or Import OPML."" to "With no feeds, the sidebar shows the Starred row, and below it "No feeds yet. Use Add Feed or Import OPML."".
- **Not built**: The Starred row acts as a feed row.
  The list shows all starred articles by default, and the filter button and the filter item work on its list.
  Each selection of the row sets the default again.
  The list header shows "Starred" and the unread count of the list.
  The list is in the order of the other lists: unread articles only is by date, newest first, and all articles is unread first, then by date, newest first.
  Mark All Read marks every article that the list shows as read, an unstarred row that stays too, and never selects another row.
  So no row keeps the unread look after L.
  Next Unread looks only in the Starred list, and is disabled when no starred article is unread, with the reason "No unread articles."
  N and L never jump from the Starred row to another row, and never jump into it.
  The Starred row has no context menu, and the existing disabled rules for its kind apply to Refresh Feed, Remove Feed, Rename Folder and Remove Source.
  With feeds and no starred article, the list shows "No starred articles."
  With no feeds, the list shows "No articles yet." also while the Starred row is selected.
  The Layout line "With no feeds, the list shows "No articles yet."" stays true.
  With starred articles that the filter hides, it shows "No unread articles."
  Removing a feed while the Starred row is selected reloads the list without that feed's articles, and closes the open article if it belongs to that feed.
  Removing a source while the Starred row is selected, from the context menu of the source, leaves the Starred row selected and `selected_starred` "true".
  The list reloads without the articles of that source.
  The counts follow, and the open article closes if it belongs to that source.
  The Sidebar line "Removing a source that holds no part of the selection leaves the selection as it is." stays true, because the Starred row is not part of any source.
  The rows of the Starred list show the feed icon of each article, as for a folder.
  It changes the Article list line "An article row shows the icon of its feed, only while the selected row is a folder, the "Unfiled" folder or a source." to "An article row shows the icon of its feed, only while the selected row is a folder, the "Unfiled" folder, a source or the Starred row."
  It changes the Article list line "A folder shows only its unread articles by default, and a feed shows all its articles." to "A folder shows only its unread articles by default, and a feed and the Starred row show all their articles."
  The Layout line "With nothing selected, the list shows "Select a feed, folder or source to see its articles."" stays true, because the Starred row is a selection.
  The Actions line "Mark All Read marks the articles of the selection as read." stays true.
  Its articles for the Starred row are every article that the list shows, as the Mark All Read rule above says.
  It changes the Actions line "It then selects the next sidebar row of the same kind with unread articles" to add "With the Starred row selected, it selects no other row."
  It changes the Keyboard line "L runs Mark All Read: it marks all articles of the selected feed, folder or source as read." to "… of the selected feed, folder, source or the Starred row as read."
  It changes the Keyboard line "It then jumps to the next row of the same kind with unread articles." to "It then jumps to the next row of the same kind with unread articles, except from the Starred row, where the selection stays."
- **Not built**: The app saves the selection of the Starred row, and restores it at the next start.
  The saved key is `selected_starred`, "true" or "false", and a missing or invalid value means "false".
  Selecting the Starred row sets it to "true", and gives the other selection keys their none values.
  Selecting any other row sets it to "false".
  Selecting the Starred row clears `selected_article_id`.
  The check order of the restore is the feed, then the folder, then the source, then the Starred row.
  It changes these Sidebar lines.
  "The app saves the selected source, feed or folder with its source, and the selected article."
  "The saved keys are `selected_feed_id`, `selected_folder_id`, `selected_folder_source_id`, `selected_source_id` and `selected_article_id`."
  "Selecting a feed, a folder or a source sets the keys of that selection, and gives the other keys their none value."
  "The app selects the saved selection and article again at the next start."
  "If more than one saved key is set, it checks the feed first, then the folder, then the source."
- **Not built**: The remove dialog of Remove Feed and Remove Source names the starred articles that go with the feed or the source, when there are any.
  With none, the dialog is as it is today.
  It adds one line with the count, "N starred articles go with it." for 2 or more, and "1 starred article goes with it." for one.
  The count line comes after the lines that name the feed or the source and say what goes with it, and before the line "This removes it from R2S2 only."
  The Actions line "A small dialog names the feed or the source that the action acts on, and says what goes with it." stays true, and the count line adds to it.
- **Not built**: A starred row of the article list shows a star after the time or date, in the top line.
  The star is a 14 pixel filled Lucide `star` in an 18 pixel slot at the right end of the top line, 4 pixels from the slot start.
  Its color is the secondary text color of the row, and on a selected row of the focused pane the selected-row text color.
  A starred row has its time or date 18 pixels further left, so the stars of dated rows make one column at the right edge.
  The feed name yields the room to the slot, and the time or date is never clipped.
  With no time or date, the star sits after the feed name and the 8 pixel gap.
  With no time or date and a hidden feed name, the star sits at the start of the top line.
  The star has no name of its own, because the accessible description of the row says "Starred".
  It changes the Article list line "The top line of an article row shows the feed name at the left, and the time or date at the right." to "…, and the time or date at the right, followed by a star on a starred row."
  It changes the Article list line "The room for the feed name is the width of the top line, less the time and an 8 pixel gap." to "The room for the feed name is the width of the top line, less the time or date, an 8 pixel gap, and the 18 pixel star slot on a starred row."
  The Article list lines "The 8 pixel gap stays when the article has no date." and "The feed name is hidden when less than 14 pixels remain for it." stay true.
- **Not built**: The article list has a minimum width of 180 pixels.
  The design measured that the star slot fits beside the date "Dec 17, 2026" and the feed icon at that width, in the Fluent font.
  A wider date text is not measured, and no rule covers it.
  The window has a minimum width of 660 pixels.
  It changes the Layout line "The window has a minimum size of 640 by 400 pixels, and a preferred size of 1100 by 700." to "… 660 by 400 pixels …".
  The Layout line "The minimum width is the sum of the three pane minimums and the two splitters." stays true: the minimum stays that sum, so it grows by the 20 pixels.
  It changes the Layout line "The article list shrinks first, down to 160 pixels." to "… down to 180 pixels."
  It changes the Layout line "At the minimum window width, the sidebar is 180 pixels and the list is 160." to "… and the list is 180."
  A saved window size below the new minimum is raised to it, as the Layout line "A restored window size below the minimum is raised to the minimum." says.
- **Not built**: The article view has a Star button, and the Mark as Unread item has none.
  The date and the Star button share one line under the title: the date at the left, and the button at the right edge of the body column.
  The line is as high as the button, 28 pixels, while an article is open.
  With no date, the line holds the button alone.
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
  It follows the header button rules.
  It is a Tab stop after the filter button and before the first splitter.
  Its focus ring is 2 pixels of `Sel.focus`, inset 2 pixels from the button edge, as the header button ring is.
  The ring has a radius of 4 pixels.
  It is inset 2 pixels, so it runs parallel to the 6 pixel corners of the button, as the header ring runs parallel to its capsule.
  A click on it does not change the focused pane, and does not change the selection.
  Enter and Space on the focused button run Star.
  Return on it runs Star too, because a focused button takes Return itself, so it does not run Open in Browser.
  The keys of the key scope work while it has focus, as they do for a header button: N, L, O, S, U, J, K and the arrow keys.
  Left Arrow and Right Arrow move the pane focus, and J and K act on the pane that last had focus.
  When the article closes while the button has focus, the keyboard focus goes back to the key scope.
  The precedent is the Toolbar line "A focused toolbar button or header button that becomes disabled gives the keyboard focus back to the key scope."
  It changes these lines.
  Layout: "The two header buttons are the exception: a click on one does not change the focused pane, also while the button is disabled." to "The two header buttons and the Star button are the exception: …".
  Toolbar: "Tab moves through the enabled toolbar buttons …" reads "… then to Mark All Read, then to the filter button, then to the Star button, while it shows, then to the first splitter, then to the second splitter."
  Toolbar: "The toolbar and the header buttons sit inside the key scope." reads "The toolbar, the header buttons and the Star button sit inside the key scope."
  Toolbar: "Enter and Space activate the focused button." stays true for it.
  Article view: "A click in the view outside the body text makes it the focused pane at once." gains the exception of the Star button.
  Article view: "With an article selected, the view shows the title, the date and the body." reads "With an article selected, the view shows the title, the date with the Star button, and the body."
  Article view: "An article with no date shows no date." stays true: the line then holds the button alone.
  Toolbar: "N, L, J, K and the arrow keys work while a toolbar button or a header button has focus." reads "… while a toolbar button, a header button or the Star button has focus."
  Keyboard: "While a toolbar button, a header button or a splitter has keyboard focus, J, K, Up Arrow and Down Arrow act on the pane that last had focus, the article view included." names the Star button after "a header button".
  Keyboard: "While a toolbar button or a header button has focus, Left Arrow and Right Arrow move the pane focus." reads "… a header button or the Star button has focus, …".
  Appearance: "A toolbar button, a header button or a splitter with the keyboard focus does not change which pane is the focused pane." names the Star button after "a header button".
  Planned, the Right Arrow rule: "… a toolbar button or a header button has the keyboard focus." names the Star button too.
  Planned, the O rule: "It works while a toolbar button, a header button or a splitter has keyboard focus." names the Star button too.
  Actions: "An action that cannot run shows as disabled, in the menu, in the toolbar and in the list header." is not affected, because the Star button is never disabled: it shows only while an article is open.
  Planned, the Return rule: "A focused toolbar button or header button takes Return itself, as it does now." names the Star button too.
- **Not built**: The Starred row looks as a feed with a star on a tile.
  It is a 32 pixel row of the sidebar list, with no gap and no divider under it.
  It scrolls with the list, as any row does.
  The tile is 20 pixels, with a radius of 5, and holds a 14 pixel filled Lucide `star`.
  The tile has the alphas of the feed icon tile (`crates/r2s2-slint/ui/site_icon.slint`): the text color at 12%, 8% on a gray selection, and the selected-row text color at 6% on the accent.
  The glyph is in the secondary text color, and in the selected-row text color on a selected row of the focused pane.
  The title "Starred" is in regular weight, at 13 pixels.
  The tile is at 36 pixels and the title at 60 pixels from the left edge, the columns of a top-level folder with one source.
  With several sources the row keeps these columns, because it is outside every source.
  It changes the Sidebar line "Source, folder and feed rows are 32 pixels apart, and the list starts 6 pixels below the header." to "Starred, source, folder and feed rows are 32 pixels apart, and the list starts 6 pixels below the header."
- **Not built**: A step that cannot move changes nothing, in the sidebar, in the article list and in the article view.
  A step that cannot move is not a selection.
  It does not select the row again, does not reload the list, and does not close the open article.
  It does not mark an article read, and the kept rows stay.
  So an article that Mark as Unread set unread stays unread.
  In the list, J, K, Up Arrow and Down Arrow on the first or the last row stay on the same row.
  In the view, J and K on the open article that is the first or the last row do the same.
  In the sidebar, a step cannot move when it ends on the selected row, because the selected row is the first or the last row.
  The step skips source rows in the direction of the step.
  A step that ends on a source row selects nothing, today and after the change.
  A click on the selected row is not a step, and loads the list again as the Sidebar line says.
  It changes these lines.
  Keyboard: "Up Arrow and K step to the previous row, and Down Arrow and J to the next row, in the sidebar and in the article list." gains "A step that cannot move is not a selection, and changes nothing."
  Keyboard: "In the article view, J and K step to the next and the previous article, as in the list." gains "A step that cannot move changes nothing."
  Sidebar: "The key steps in the sidebar select the row and show its list." reads "A key step that moves selects the row and shows its list, and a step that cannot move does nothing."
  The Sidebar line "A selection of a sidebar row, by a click or a key step, closes the open article first." stays true, because a step that cannot move is not a selection.
  The Article list line "Each selection of a sidebar row sets this default again." stays true for the same reason.
  The Article list line "That covers a click, a click on the selected row, a key step, the jump of Mark All Read or Next Unread, and the restore at start." reads "… a key step that moves, …".
  The kept-row lines "until the next selection of a sidebar row" stay true for the same reason.
- **Not built**: A feed row can be dragged onto a folder, to move the feed to that folder (issue #10).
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
  The drag allows move only, with no copy and no link.
  The drag carries the full stored URL of the feed, unchanged.
  A private feed URL can hold a token in its query string, and the drag carries it.
  The app accepts a drop only while a drag that its own sidebar started runs.
  The move uses the feed row that the sidebar drag started on.
  The app never reads the dropped text to pick the feed.
  So a drop from another app is refused, also when its text is a feed URL.
  Another app that accepts text can receive the URL when the drag leaves the window.
  A refused drop shows no text, and no target shows a mark for it.
  Inside the window, the toolkit shows its no-drop pointer over a refused target and everywhere outside an accepting target.
  That covers the article pane and the toolbar.
  The no-drop pointer is not an app mark.
  There is no drag image.
  While a feed is over a target, the target shows a mark.
  The mark covers the folder row and, while the folder is expanded, its feed rows.
  A collapsed folder and a folder with no feeds mark one row.
  The "Unfiled" folder is always expanded, so its mark covers its row and its feeds.
  The mark is the same wherever the pointer is in the block.
  It is one 2 pixel accent ring with a 9 pixel radius, and a 10% accent tint inside, under the rows.
  At the sides, the ring is in the 6 pixel inset, with a 2 pixel gap to the rows.
  At the top and bottom, it is in the 2 pixel gap between two rows, with no gap to the rows.
  The ring follows the rows as the list scrolls.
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
  It adds to the Sidebar section.
- **Not built**: A move sets the folder of the feed, and the store keeps it.
  A move to a folder other than "Unfiled" sets `folder_id` to that folder.
  A move to the "Unfiled" folder sets `folder_id` to none.
  The sync does not write a feed's folder, so a sync keeps the move, and so does a restart.
  An OPML import does not undo a move.
  The import skips a URL that is already stored, so a moved feed keeps its folder.
  The moved feed takes its place in the new folder by the existing order, which is `position`, then `id`.
  No order data is written.
  The unread counts of the old folder, the new folder and their source are recalculated at once.
  The sidebar shows the "Unfiled" folder while it has feeds.
  So its row appears when a feed moves into it, and disappears when the last feed leaves it.
  A folder other than "Unfiled" that loses its last feed keeps its row.
  A move to a collapsed folder expands it, by a drop and by the Move to Folder menu.
  The app saves the expanded state as a click on the chevron does.
  The "Unfiled" folder never collapses, because the sidebar builds it expanded every time.
  So a move to it needs no expand rule.
  Folders still come only from OPML import, and the app has no New Folder action.
  When the store write fails, nothing changes on screen, and the app logs a warning, as the chevron save does.
  It adds to the Sidebar section.
- **Not built**: A move keeps the selection.
  A selected feed that moves stays selected.
  The sidebar scrolls to its row at its new place, as it does after Mark All Read.
  When its new folder is collapsed, the folder expands, as the rule above says.
  A selected feed that moves does not reload its list, because its articles do not change.
  Only the place of its row and the counts change.
  With a source selected, a move inside the source does not reload the list, for the same reason.
  The Starred list does not change and does not reload after a move, because starred articles stay starred in their feed.
  With a folder or the "Unfiled" folder selected, a move into it or out of it reloads the article list.
  The open article closes only when its feed is no longer in the selected row, as for a removed feed.
  Otherwise it stays open.
  When the selected "Unfiled" folder loses its last feed by a move, the row disappears, the selection clears on screen and the open article closes.
  This is the Sidebar rule for a removal: "When it removes the last feed of the selected "Unfiled" folder, the row disappears and the selection clears on screen."
  It holds for a removal and for a move.
  A move does not change the saved selection keys.
  A reload by a move is not a selection of a sidebar row, as a reload by a removal is not.
  Today a removal reloads the list with the unread filter state it had, and keeps the read rows that the list already shows while the filter shows unread articles only.
  A move does the same.
  So the filter state stays.
  A feed that moves in adds only its unread articles under that filter.
  A feed that moves out takes its kept read rows with it.
  The Article list lines "Each selection of a sidebar row sets this default again" and "until the next selection of a sidebar row" stay true.
  The Article list line "A reload of the list from a sync or from a feed removal keeps it" also names a reload from a move.
  It adds to the Sidebar section, next to the removal rules.
- **Not built**: Move to Folder is a submenu on the context menu of a feed row, and in the Edit menu for the selected feed.
  It is the way to move a feed without a drag.
  The submenu lists the folders of the source of the feed in sidebar order, then "Unfiled" last.
  The submenu has no separator before "Unfiled".
  Two folders can share a name, because an OPML import does not dedupe, and their entries keep the sidebar order.
  It always lists "Unfiled", also when the sidebar shows no row for it.
  The current folder of the feed is listed and shown disabled, so a feed in no folder shows "Unfiled" disabled.
  Choosing an entry moves the feed with the same rules as a drop on that folder.
  The context menu of a feed row holds "Remove Feed", then "Move to Folder".
  The context menu acts on the row that the menu opened on, and does not change the selection.
  The Edit menu acts on the selected feed.
  The Edit item sits right after Remove Feed.
  It is disabled unless the selected row is a feed, so a folder, a source, the Starred row or no selection disables it.
  It joins the Actions rule that each of Remove Feed, Rename Folder and Remove Source is disabled unless the selected row is of its kind.
  A disabled item shows no reason, as the Actions line "No menu item and no status line shows the reason" says for every menu item.
  The move has no keyboard shortcut.
  It changes these lines.
  Menu bar: "Edit holds Rename Folder…, Remove Feed and Remove Source." reads "Edit holds Rename Folder…, Remove Feed, Move to Folder and Remove Source."
  Sidebar: "The context menu of a row holds Remove Source, Rename Folder… or Remove Feed, by row kind." also lists Move to Folder, after Remove Feed, on a feed row.
  Actions: the list of actions gains Move to Folder.
  Toolbar: "Import OPML, Quit, Rename Folder, Remove Feed and Remove Source are in the menus only." reads "Import OPML, Quit, Rename Folder, Remove Feed, Move to Folder and Remove Source are in the menus only."
  Toolbar: "The context menu keeps the removal and rename items." reads "The context menu keeps the removal, rename and Move to Folder items."
