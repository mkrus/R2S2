# Main window

The main window of the app: its menus, its toolbar, and its three panes.
The sidebar, the article list and the article view sit side by side.
Code: `crates/r2s2-slint/ui/*.slint`, `crates/r2s2-slint/src/app.rs` and `crates/r2s2-core`.

## Behavior

### Layout

- The window has a minimum size of 600 by 400 pixels, and a preferred size of 1100 by 700.
- The panes run left to right: sidebar, article list, article view.
  The article view takes the remaining width.
- A splitter sits between the sidebar and the article list, and another between the article list and the article view.
  Dragging a splitter sets the width of the pane on its left.
- The app saves the pane widths and the window size, and restores them at the next start.
  The saved keys are `sidebar_width`, `article_list_width`, `window_width`, `window_height` and `window_maximized`.
- The default widths are 220 pixels for the sidebar and 320 pixels for the article list.
- The window has no header over any pane, and no toolbar.

### Menu bar

- The window uses Slint's `MenuBar`.
  On macOS it is the native menu bar.
- The menu bar has one menu, File.
- File holds Add Feed (Control+N), Import OPML (Control+Shift+O) and Connect Feedly.
  Connect Feedly has no shortcut.
- Connect Feedly needs the environment variables `FEEDLY_CLIENT_ID` and `FEEDLY_CLIENT_SECRET`.
  When one is missing, the action only writes a log line.
- No menu item is ever disabled.

### Sidebar

- The sidebar lists sources, folders and feeds as one flat list.
  A source header shows only when there are two or more sources.
- Each row shows a title and, when it is above zero, an unread count.
- A click on a folder row or a feed row selects it.
  A click on a source row, or on the chevron of a source or a folder, expands or collapses it.
- The context menu of a row holds Remove Source, Rename Folder or Remove Feed, by row kind.
  The local source (id 1) has no context menu.
- Feed rows and folder rows are selectable for accessibility.
  Source rows are not.
- Remove Source and Remove Feed in the context menu act at once, with no confirmation.
- Removing a feed clears the feed, the article and the article view on screen when that feed is selected.
  Removing a source clears the feed, folder and article selection on screen, for any source.
  Neither changes the saved selection keys.
- Each source that has unfiled feeds lists its own "Unfiled" folder.
- Every "Unfiled" folder counts as part of the local source (id 1), whatever source lists it.
  Selecting the "Unfiled" folder of another source shows the articles as for the local source.
  Mark All Read on it marks the unfiled articles of the local source.
- A sidebar row whose title is cut off shows a tooltip with the full title.
- The app saves the selected feed, folder and article, and selects them again at the next start.
  The saved keys are `selected_feed_id`, `selected_folder_id` and `selected_article_id`.
- The selected row shows in the accent color.
  The pane that has the keyboard focus shows a 2 pixel accent border.

### Article list

- The list shows the articles of the selected feed or folder.
  A row is 56 pixels high and shows the title and the published date.
- An unread title is bold.
  A read title is regular, in a dimmed color.
- A click on a row selects the article and marks it read.
- A row whose title is cut off shows a tooltip with the full title.

### Article view

- With no article selected, the view shows "Select an article".
- With an article selected, the view shows the title, the date, an Open in Browser button and the body.
- The body text can be selected.
  A click on a link in the body opens it in the browser.
- Selecting another article scrolls the view to the top.

### Keyboard

- N selects the next unread article.
  It looks in the article list first, then in the next feed or folder with unread articles.
- L marks all articles of the selected feed or folder as read.
- Left Arrow and Right Arrow move the focus to the sidebar and to the article list.
- Up Arrow and K step to the previous row, and Down Arrow and J to the next row, in the focused pane.

### Refresh

- The sync loop refreshes every feed at start and every 15 minutes.
- The core accepts `SyncCommand::RefreshAll` and `SyncCommand::RefreshFeed(id)`.
  No part of the UI sends them.

### Sync status

- The sync loop sends two `UiUpdate` events.
  `SyncStarted` goes out when a sync starts, and `SyncDone` when it is done.
  A sync is each fetch run of the sync loop.
  The runs are the first refresh at start, the timed refresh, Refresh All, Refresh Feed, and the fetch of a newly added feed (`SyncCommand::AddFeed`).
  The Feedly login fetches nothing, so it is not a sync.
  The sync state is "running" from the started event to the done event.
  One loop run sends one started event and one done event, and the pairs never nest.
  Each started event is followed by exactly one done event, on every path, errors included.
  A run that fetches nothing sends the pair with no other update between.
  Examples are a run with no feeds, a failed `get_feeds`, and a feed id that is not found.
- The app keeps the sync state as `sync_running`, and copies it to the window property `sync-running`.
  No part of the window reads that property yet.
- A sync error stays in the log.
  The window shows no error.

## Planned

### Actions

- **Not built**: The menus and the toolbar offer only these actions.
  Add Feed, Import OPML, Quit, Open in Browser, Next Unread, Mark All Read, Remove Feed, Rename Folder, Remove Source, Refresh All, Refresh Feed, the sidebar toggle and Reset Pane Widths.
  Star, mark as unread and search are not part of this area.
- **Not built**: No menu and no toolbar offers Connect Feedly.
  The Feedly code stays.
  A Feedly source that already exists still shows in the sidebar, and Remove Source works on it.
  The Behavior line "File holds Add Feed (Control+N), Import OPML (Control+Shift+O) and Connect Feedly" changes when the code lands.
  So does the line "Connect Feedly needs the environment variables ... the action only writes a log line".
- **Not built**: Refresh All sends `SyncCommand::RefreshAll`.
  Refresh Feed sends `SyncCommand::RefreshFeed` for the selected feed.
  The Refresh line "No part of the UI sends them" changes.
- **Not built**: Each action that already has a keyboard key or a context menu entry keeps it.
  The menu and the toolbar call the same code as the key and the context menu.
- **Not built**: Remove Feed and Remove Source ask for confirmation first, from the menus and the context menu.
  A small dialog names the feed or the source that the action acts on, and says what goes with it.
  It has Remove and Cancel buttons.
  Cancel has the initial focus, so Enter does not remove.
  Escape cancels.
  The removal is local: a Feedly account does not change, and the dialog says so.
  The Sidebar line "Remove Source and Remove Feed in the context menu act at once, with no confirmation" changes.
- **Not built**: After Remove Feed, when a folder or a source is selected, the article list reloads.
  It then no longer shows the articles of the removed feed.
  If the open article belongs to the removed feed, it closes, as when the selected feed is removed.
  An open article of another feed stays open.
  Remove Feed does not change the saved selection keys.
  The Behavior > Sidebar line "Removing a feed clears the feed, the article and the article view on screen when that feed is selected" gains this case.
- **Not built**: A key that runs an action follows the enabled state of the action.
  When the action is disabled, the key does nothing.
  This covers N, L and the new shortcuts.
  The Keyboard lines for N and L change.

### Source selection

- **Not built**: A click on a source row selects the source, and still expands or collapses it.
  The Sidebar line "A click on a source row, or on the chevron of a source or a folder, expands or collapses it" changes.
  A click on the chevron only expands or collapses.
- **Not built**: A selected source row shows in the accent color.
  The Sidebar line "The selected row shows in the accent color" then covers source rows.
  A source row is selectable for accessibility, and reports its selected state.
  The Sidebar line "Feed rows and folder rows are selectable for accessibility. Source rows are not." changes.
- **Not built**: With a source selected, the article list shows every article of that source's feeds, as a folder does.
  The Article list line "The list shows the articles of the selected feed or folder" changes.
- **Not built**: With a source selected, Mark All Read marks all articles of that source as read.
- **Not built**: A source header shows only with two or more sources, so with one source no source can be selected.
- **Not built**: Removing a source clears the selection only when the selection is that source, or one of its folders or feeds.
  It then also clears the saved keys: `selected_feed_id`, `selected_folder_id`, `selected_folder_source_id`, `selected_source_id` and `selected_article_id`.
  Removing a source that holds no part of the selection leaves the selection as it is.
  The Sidebar line about what removing a feed or a source clears changes.
- **Not built**: A selected "Unfiled" folder belongs to the source it is listed under.
  The Sidebar line "Every "Unfiled" folder counts as part of the local source" changes.
  The Remove Source selection rule above needs this.
- **Not built**: When a removal leaves one source, its header hides.
  If that source itself is selected, the selection clears.
  A selected folder or feed of that source stays selected.
- **Not built**: The app saves a selected source and restores it at the next start, as it does for a feed or a folder.
  It uses one new session key, `selected_source_id`.
  Selecting a source clears `selected_feed_id`, `selected_folder_id`, `selected_folder_source_id` and `selected_article_id`.
  Selecting a feed or a folder clears `selected_source_id`.
  A missing key or -1 means no saved source selection.
- **Not built**: A second new session key, `selected_folder_source_id`, holds the source of a selected folder.
  Selecting a folder saves it, with `selected_folder_id`.
  It is the id of the source that lists the folder.
  For the "Unfiled" folder of the local source, that is 1.
  Selecting a feed, and clearing the selection, clear it.
  A missing key or -1 means no saved source.
  Only "Unfiled" (id -1) is ambiguous, because every other folder id belongs to one source.
  A saved folder with a real id restores from its id, whatever the folder-source key holds.
  A saved folder with a real id that no longer exists restores no selection.
  A saved "Unfiled" with no saved source restores the "Unfiled" of the local source, as today.
  If the local source no longer lists it, nothing is restored.
  A saved "Unfiled" whose saved source no longer lists it restores no selection.
  When the restore selects nothing, the saved article is not restored either.
  If more than one saved key is set, the restore checks the feed first, then the folder, then the source.
  The first key that is set decides.
  If its target is gone, nothing is restored.
  The Behavior > Sidebar line "The app saves the selected feed, folder and article, and selects them again at the next start" changes.
  The new line names all five keys: `selected_feed_id`, `selected_folder_id`, `selected_article_id`, `selected_source_id` and `selected_folder_source_id`.
- **Not built**: At the next start, a saved source that no longer exists restores no selection.
  A saved source whose header is hidden, because it is the only source, restores no selection either.

### Menus

- **Not built**: The menu bar keeps Slint's `MenuBar`, and has four menus: File, Edit, View and Article.
  The Behavior > Menu bar line "The menu bar has one menu, File" changes.
- **Not built**: Each action appears in one menu.
  File holds Add Feed, Import OPML and Quit.
  Edit holds Rename Folder, Remove Feed and Remove Source.
  View holds the sidebar item, Refresh All, Refresh Feed and Reset Pane Widths.
  Article holds Next Unread, Mark All Read and Open in Browser.
  The Behavior > Menu bar line "File holds Add Feed ... and Connect Feedly" changes.
- **Not built**: A menu item that needs more input ends in an ellipsis: Add Feed…, Import OPML… and Rename Folder….
  Remove Feed and Remove Source have none, because a confirmation asks for no input.
- **Not built**: File holds Quit, with the shortcut Control+Q.
  Quit saves everything that closing the window saves, then closes the app.
  The Layout section says what that is.
- **Not built**: Refresh All has the shortcut Control+R.
  Refresh Feed has the shortcut Control+Shift+R.
- **Not built**: Reset Pane Widths has the shortcut Control+0.
  The sidebar item has the shortcut Control+Alt+S.
- **Not built**: The sidebar item is one item with no check mark.
  Its title is "Hide Sidebar" while the sidebar shows, and "Show Sidebar" while it hides.
- **Not built**: The Article menu shows N on Next Unread and L on Mark All Read.
  Each menu item has the same key as its key binding.
  Neither key fires while a text field has focus.
- **Not built**: Each shortcut uses `Control`, which Slint maps to Command on macOS.
  No new shortcut takes a key that the Behavior > Keyboard section already uses.
- **Not built**: An action that cannot run shows as disabled, in the menu and in the toolbar.
  The Behavior > Menu bar line "No menu item is ever disabled" changes.
  No menu item and no status line shows the reason, because only a toolbar button has a tooltip.
  The toolbar button of a disabled action has a tooltip with the reason, as the Toolbar section says.
- **Not built**: Add Feed, Import OPML, Quit and Reset Pane Widths are always enabled.
  So is the sidebar item.
- **Not built**: Remove Feed, Rename Folder and Remove Source in the menus act on the selected sidebar row.
  In the context menu they act on the row that the menu opened on, and do not change the selection, as today.
  Each is disabled unless the selected row is of its kind: a feed, a folder or a source.
  Remove Source is also disabled for the local source (id 1), as the context menu is today.
  Rename Folder is also disabled for the synthetic "Unfiled" folder (id -1), in the menus and the context menu.
  The Behavior > Sidebar line about the context menu of a row changes for the Unfiled folder.
  It is the line that starts "The context menu of a row holds".
- **Not built**: The Edit items stay enabled while the sidebar is hidden.
- **Not built**: Mark All Read is disabled only when nothing is selected.
  The Behavior > Keyboard line for L changes: L also marks the articles of a selected source.
- **Not built**: Next Unread is disabled when no article in any feed is unread.
  With a source selected, it looks in that source's article list first, as it does for a folder today.
  When none of them is unread, it moves on to the next feed or folder with unread articles, counted from the selected source.
  It can select a feed or folder that a hidden sidebar holds.
- **Not built**: Refresh Feed is disabled when no feed is selected.
- **Not built**: Open in Browser is disabled when no article with a link is selected.

### Sync status

- **Not built**: While the sync state is running, the right end of the toolbar shows a busy indicator.
  It is a spinner with the accessible label "Sync running", and the text "Syncing…".
  Both go when the sync state is no longer running.
- **Not built**: Refresh All and Refresh Feed are disabled while the sync state is running.
  The Toolbar section gives their tooltip reason.

### Toolbar

- **Not built**: The window has a toolbar over the panes.
  The Behavior > Layout line "The window has no header over any pane, and no toolbar" changes.
- **Not built**: The toolbar has seven icon-only buttons, in this order.
  They are Sidebar, Add Feed, Refresh All, Refresh Feed, Next Unread, Mark All Read and Open in Browser.
  Import OPML, Quit, Rename Folder, Remove Feed and Remove Source are in the menus only.
  The context menu keeps the removal and rename items.
- **Not built**: Open in Browser is in the toolbar and in the Article menu only.
  The Behavior > Article view line "the view shows the title, the date, an Open in Browser button and the body" changes.
- **Not built**: The Sidebar button is a normal button that toggles the sidebar.
  Its accessible name is always "Sidebar", with a checked state.
  Its icon, and a mark under it, show the state without a fill color, as the design page draws it.
  The button adds a rule, and changes no Behavior line, because the sidebar cannot hide today.
  Its tooltip is "Hide Sidebar" while the sidebar shows, and "Show Sidebar" while it hides.
- **Not built**: Each toolbar button has an accessible label with its name.
  An enabled button has a tooltip with its name.
- **Not built**: A disabled toolbar button has a tooltip with two lines.
  The first line is the name, and the second line is the reason.
  Its accessible description is the reason, only while the button is disabled.
- **Not built**: The reason texts are these.
  Refresh All and Refresh Feed, while a sync runs: "A sync is running."
  Refresh Feed, with no feed selected: "Select a feed first."
  When two reasons hold, the sync reason shows before the selection reason.
  Mark All Read, with nothing selected: "Select a feed, folder or source first."
  Open in Browser, with no article selected: "Select an article first."
  Open in Browser, when the article has no link: "This article has no link."
  When both hold, "Select an article first." shows first.
  Next Unread, with no unread article: "No unread articles."
- **Not built**: A disabled button takes no keyboard focus, and a tooltip shows on hover only.
  A keyboard user sees the disabled state in the menus.
- **Not built**: The toolbar sits inside the key scope.
  N, L, J, K and the arrow keys work while a toolbar button has focus.
  N and L also work while a splitter has focus.
- **Not built**: Tab moves through the enabled toolbar buttons from left to right.
  Then it moves to the key scope that holds the panes, then to the first splitter, then to the second splitter.
  With the sidebar hidden, only the second splitter is in the order.
  Shift+Tab goes back.
- **Not built**: A focused toolbar button that becomes disabled gives the keyboard focus back to the key scope.
  An example is Refresh All when a sync starts.
  The pane that last had focus then keeps working.
- **Not built**: Enter and Space activate the focused button.
- **Not built**: The icons come from the Lucide set, which has an open license.
  The license file of the set is in the repo.
  The icons for each button are in `docs/design/main-window-cleanup/icons/lucide/`.

### Layout

- **Not built**: The sidebar and the article list each have a header over their rows.
  The sidebar header shows "Feeds" and the total unread count.
  The total is the unread articles over all feeds of all sources, with each feed counted once.
  The list header shows the name of the selection and its unread count, or "No selection".
  The count is the unread articles in the list shown.
  It is the same number as the count of the selected row in the sidebar.
  The article view has no header.
  This changes the Behavior > Layout line that the Toolbar section names.
- **Not built**: An article row shows an unread dot before a bold title, for an unread article.
  Its second line shows the feed name and the date.
  When the list is narrower than 240 pixels, the line shows the date only.
  The Behavior > Article list line "A row is 56 pixels high and shows the title and the published date" changes.
  The line "An unread title is bold" keeps its meaning, and the dot is added.
- **Not built**: Sidebar rows and article rows are compact.
  An unread count keeps its width, and only the title is cut.
  The Behavior > Sidebar line "Each row shows a title and, when it is above zero, an unread count" keeps its meaning.
- **Not built**: The sidebar can hide.
  This changes the Behavior > Layout lines "The panes run left to right: sidebar, article list, article view" and "A splitter sits between ...".
  The Sidebar toolbar button, the View item and Control+Alt+S toggle it.
  The app saves the state under the new session key `sidebar_visible`, with the default `true`.
  The app saves it as it saves the pane widths, and restores it at the next start.
  It is stored as "true" or "false", like the other session values.
  A missing or invalid value restores `true`.
  The Behavior > Layout line about the saved keys gains `sidebar_visible`.
- **Not built**: Hiding the sidebar does not change the selection.
  The sidebar takes no width while it is hidden, and its wanted width stays.
  The list and the view share the room.
- **Not built**: Left Arrow does nothing while the sidebar is hidden.
  The Behavior > Keyboard line for Left Arrow and Right Arrow changes.
- **Not built**: Hiding the sidebar sets the focused pane to the article list, whatever holds the keyboard focus.
  That covers a toolbar button, a menu item and Control+Alt+S.
  If the keyboard focus is in the sidebar or in the first splitter, it moves to the article list.
  Showing the sidebar leaves the focused pane and the keyboard focus as they are.
- **Not built**: The app keeps a wanted width for the sidebar and for the article list.
  The Behavior > Layout line "Dragging a splitter sets the width of the pane on its left" changes.
- **Not built**: At start, and when the window size changes, the shown widths are the wanted widths within the limits.
  The article view keeps at least 290 pixels.
  The article list shrinks first, down to 160 pixels.
  The sidebar shrinks next, down to 140 pixels.
  At the minimum window width, the sidebar is 140 pixels and the list is 160.
  The limits do not count the splitters, whose width is in the design page.
  When the window grows, the panes return toward the wanted widths.
- **Not built**: A splitter move, by drag or arrow key, starts from the shown width.
  It stops where a limit would break, on either side.
  After a move, the wanted width of each shown side pane becomes its shown width.
  A hidden sidebar keeps its wanted width.
  So a move never changes the other side pane on screen.
- **Not built**: Reset Pane Widths sets the wanted widths to 220 pixels and 320 pixels.
  The shown widths follow, within the limits.
  It does not change whether the sidebar shows.
  The View has no Narrower or Wider items.
- **Not built**: Quit and window close save the wanted widths, `sidebar_visible`, and the window size and maximized state.
  A restore or a window resize never changes a saved width.
  Reset Pane Widths saves nothing at once, and the next Quit or close saves.
  The Behavior > Layout line "The app saves the pane widths ... and restores them at the next start" changes.
- **Not built**: Each splitter takes keyboard focus.
  Left Arrow and Right Arrow move the focused splitter by 16 pixels, within the limits.
  They do not move the pane focus.
  The Behavior > Keyboard line for Left Arrow and Right Arrow changes while a splitter has focus.
  A focused splitter shows a focus mark.
- **Not built**: The app tracks the focused pane in its own property, not only in the keyboard focus.
  While a toolbar button or a splitter has keyboard focus, J, K, Up Arrow and Down Arrow act on the pane that last had focus.
  While a toolbar button has focus, Left Arrow and Right Arrow move the pane focus, as today.
  On a focused splitter they move the splitter.
  The Behavior > Keyboard line "Up Arrow and K step ... in the focused pane" changes.
- **Not built**: A splitter has the slider role.
  Its labels are "Resize sidebar" and "Resize article list".
  Its minimum and maximum are the bounds of a move, for the current window size.
  Its value is the shown width in pixels.
- **Not built**: With nothing selected, the list shows "Select a feed, folder or source to see its articles."
  With no feeds, the sidebar shows "No feeds yet. Use Add Feed or Import OPML."
  With no feeds, the list shows "No articles yet."
  When the selected feed, folder or source has no articles, the list shows "No articles yet." too.
  These texts add rules, and change no Behavior line.
- **Not built**: The article body column has a maximum width, and is centered.
  The smallest text size, the article title size and the chevron click target are larger than today.
  The design page gives each value.
  These add rules, and change no Behavior line.

### Appearance

- **Not built**: The window uses Slint's std-widgets in the style of the platform, with no outside design guide.
- **Not built**: The window meets WCAG 2.2 level AA, in the light theme and in the dark theme.
  The gaps that the design page records are the exception.
  They are the spinner arc in cupertino dark, and the drag target of a splitter.
  A third gap is that accessible names, roles and descriptions reach no assistive technology in the current Slint build.
  The theme follows the system setting.
- **Not built**: The text of a selected row is black or white, by the lightness of the accent.
  It meets 4.5:1 in every style.
  The Behavior > Sidebar line "The selected row shows in the accent color" changes.
- **Not built**: A focused pane, and a focused splitter, show a focus mark that meets 3:1 on the pane colors.
  The Behavior > Sidebar line "The pane that has the keyboard focus shows a 2 pixel accent border" changes.
- **Not built**: The colors, the alpha values, the row and icon sizes and the contrast figures are in `docs/design/main-window-cleanup/README.md`.
  The code follows that page and its design B source.
