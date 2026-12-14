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

## Planned

### Actions

- **Not built**: The menus and the toolbar offer only these actions.
  Add Feed, Import OPML, Quit, Open in Browser, Next Unread, Mark All Read, Remove Feed, Rename Folder, Remove Source, Refresh All and Refresh Feed.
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
- **Not built**: Remove Feed and Remove Source ask for confirmation first, from the menus, the toolbar and the context menu.
  A small dialog names the feed or the source, and has Remove and Cancel buttons.
  Escape cancels.
  The Sidebar line "Remove Source and Remove Feed in the context menu act at once, with no confirmation" changes.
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
  It then also clears the saved selection keys.
  Removing a source that holds no part of the selection leaves the selection as it is.
  The Sidebar line about what removing a feed or a source clears changes.
- **Not built**: A selected "Unfiled" folder belongs to the source it is listed under.
  The Sidebar line "Every "Unfiled" folder counts as part of the local source" changes.
  The Remove Source selection rule above needs this.
- **Not built**: When a removal leaves one source, its header hides.
  If that source itself is selected, the selection clears.
  A selected folder or feed of that source stays selected.
- **Not built**: The app saves a selected source and restores it at the next start, as it does for a feed or a folder.
  It uses one new session key.
  Selecting a source clears the saved feed, folder and article selection.
  Selecting a feed or a folder clears the saved source.
- **Not built**: At the next start, a saved source that no longer exists restores no selection.
  A saved source whose header is hidden, because it is the only source, restores no selection either.
  The Sidebar line about the saved selection changes to include the source.

### Menus

- **Not built**: The menu bar keeps Slint's `MenuBar`, and gains menus next to File, among them Edit and View.
  The menu bar line "The menu bar has one menu, File" changes when the code lands.
- **Not built**: Each action in the actions list above appears in a menu, Open in Browser included.
  The menu for each action, except Quit, is undecided until the design stage.
  Edit and View are the menus the owner named; the design can add more.
- **Not built**: File holds Quit, with the shortcut Control+Q.
  Quit saves everything that closing the window saves, then closes the app.
  That is the window size, the maximized state, the pane widths, and any new saved pane setting.
- **Not built**: Refresh All has the shortcut Control+R.
  Refresh Feed has the shortcut Control+Shift+R.
- **Not built**: Each shortcut uses `Control`, which Slint maps to Command on macOS.
  No new shortcut takes a key that the keyboard section already uses.
- **Not built**: An action that cannot run shows as disabled, in the menu and in the toolbar.
  The toolbar button of a disabled action has a tooltip that says why.
  A disabled menu item shows no reason, because only a toolbar button has a tooltip.
- **Not built**: Add Feed, Import OPML and Quit are always enabled.
- **Not built**: Remove Feed, Rename Folder and Remove Source act on the selected sidebar row.
  Each is disabled unless the selected row is of its kind: a feed, a folder or a source.
  Remove Source is also disabled for the local source (id 1), as the context menu is today.
  Rename Folder is also disabled for the synthetic "Unfiled" folder (id -1), in the menus, the toolbar and the context menu.
  The Sidebar line "The context menu of a row holds Remove Source, Rename Folder or Remove Feed, by row kind" changes for the Unfiled folder.
- **Not built**: Mark All Read is disabled only when nothing is selected.
  The Keyboard line for L changes: L also marks the articles of a selected source.
- **Not built**: Next Unread is disabled when no article in any feed is unread.
  With a source selected, it looks in that source's article list first, as it does for a folder today.
  When none of them is unread, it moves on to the next feed or folder with unread articles, counted from the selected source.
- **Not built**: Refresh Feed is disabled when no feed is selected.
- **Not built**: Open in Browser is disabled when no article with a link is selected.
- **Not built**: Refresh All and Refresh Feed are also disabled while a sync runs, as the Sync status section says.
  The line "No menu item is ever disabled" changes when the code lands.

### Sync status

- **Not built**: The sync loop sends two new `UiUpdate` events, one when a sync starts and one when it is done.
  A sync is each fetch run of the sync loop: the first refresh at start, the timed refresh, Refresh All, Refresh Feed, and the fetch of a newly added feed (`SyncCommand::AddFeed`).
  The Feedly login fetches nothing, so it is not a sync.
  The sync state is "running" from the started event to the done event.
  One loop run sends one started event and one done event, and the pairs never nest.
  Each started event is followed by exactly one done event, on every path, errors included.
  A run that fetches nothing sends the pair with no other update between.
  Examples are a run with no feeds, a failed `get_feeds`, and a feed id that is not found.
- **Not built**: While the sync state is running, the toolbar shows a busy indicator.
  The indicator has an accessible label.
- **Not built**: A sync error stays in the log.
  The window shows no error.
- **Not built**: Refresh All and Refresh Feed are disabled while the sync state is running.
  Their tooltip says that a sync is running.

### Toolbar

- **Not built**: The window has a toolbar over the panes.
  The Behavior > Layout line "The window has no header over any pane, and no toolbar" changes.
- **Not built**: The toolbar holds buttons for the common actions in the actions list.
  The set of buttons, and whether they show text or icons, are open until the design stage.
- **Not built**: Each toolbar button has an accessible label.
  A toolbar button that shows only an icon also has a tooltip with its name.
  When such a button is disabled, its tooltip gives both the name and the reason.
  How the two combine in the tooltip is left to the design stage.
- **Not built**: Any icon comes from an open-licensed set.
  The license file of the set is in the repo.

### Layout

- **Not built**: The layout of the three panes can change.
  Pane headers, the feed name in article rows, row density and panes that collapse are open until the design stage.
  The lines under "Behavior > Layout", "Sidebar" and "Article list" that these choices change are named when the choice is made.
- **Not built**: A pane that can hide has one new saved setting, which the app restores at the next start.
  Its key and its default are open until the design stage.

### Appearance

- **Not built**: The window uses Slint's std-widgets in the style of the platform, with no outside design guide.
- **Not built**: The window meets WCAG 2.2 level AA, in the light theme and in the dark theme.
  The theme follows the system setting.
