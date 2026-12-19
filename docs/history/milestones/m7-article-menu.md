# Milestone 7: Article context menu

Spec: `docs/spec/main-window.md`, the 10 **Not built** rules of the section "Article context menu", at the end of "Planned".
They sit after the rules of milestones 4, 5 and 6.
Spec commit: `7988da5`.
Design: none.
The design step fell away.
The toolkit draws the menu, the spec and the owner fix its items, and the row gets no mark while its menu is open.
Issue: [#11](https://github.com/mkrus/R2S2/issues/11).
Decision record: none (the project has none).
Branch: `feature/article-menu`, from the end of `feature/move-feed` (`0deb335` when this plan was written), and not from `master`.
The spec and the plan reach the branch like this:
the branch starts at the end of `feature/move-feed`.
The two commits of `spec/m7-article-menu` go on top of it: the spec commit `7988da5` and this plan.
At `0deb335` the section "Planned" of `docs/spec/main-window.md` reads "No rule is planned."
A merge of `spec/m7-article-menu` conflicts there, and only there.
The coordinator picks the two commits and resolves that one place, so that "Planned" holds only the section "Article context menu".
The branch must hold the spec, the plan, and the code of milestones 4, 5 and 6.

## The request

A right-click on an article row opens a context menu (issue #11).
The menu acts on the row that it opened on.
It holds Mark as Read or Unread, Star or Unstar, and Mark Below as Read.
It also holds Select Feed in Sidebar, Mark All Read in the feed, Open in Browser and Copy Article URL.
The Article menu in the menu bar gets four of these items, so a keyboard user has a path to them.
The owner's decisions are in the 10 rules.

## The problem

- No article row has a menu.
  An article can be starred, or marked unread, only when it is open.
- The store can mark one article, a feed, a folder, a source or the Starred list.
  It cannot mark a set of articles in one transaction.
- No code puts text on the clipboard.
- The sidebar shows the row of a feed only through a click on it.
  No code expands a folder or a source, or shows the hidden sidebar, to reach a feed.
- `AppState::toggle_star`, `toggle_read` and `connect_open_in_browser` act on the open article only.

## Depends on milestones 4, 5 and 6

None of them is merged.
This milestone starts from the end of `feature/move-feed`, the branch that holds all three.
Milestone 6 is complete and reviewed there: the drag is `db00061`, the mark and the dim are `72d8805`, and the branch ends at `0deb335`.
The owner has still not done the screen checks of milestones 4 to 6, so a look or a rule there can still change.

Parts of the earlier milestones that this plan uses:

- Milestone 4: the O key and Return, and the title link.
  `connect_open_in_browser` and the `open-in-browser-action` come from the code before it.
- Milestone 5: `ArticleItem.is-starred`, `AppState::toggle_star`, `ArticleRows::set_starred`, and the Starred row and its list.
  Also the kept unstarred rows of `reload_articles` and `load_articles` (the `keep` set and the `also` list).
  Also the Star and Mark as Unread items of the Article menu.
- Milestone 6: the focus fix (`focus-held`, `article-list.any-focused`), the context menu of a feed row, and the drag.
  `cancel-drag()` is a public function of the window (`main.slint`), and it calls `feed-list.cancel-drag()`.
  Each Rust function that reloads the sidebar calls `window.invoke_cancel_drag()`: `remove_feed_in_window`, `move_feed_in_window`, `remove_source_in_window`, `add_feed_in_window`, `import_opml_in_window`, `open_rename_dialog`, `connect_mark_all_read`, and the folder and source toggles.
  Step 3 reloads the sidebar, so it makes that call too.
  An Escape `KeyBinding` of the key scope takes the key only while `feed-list.dragged-feed-id >= 0`.
  `FeedListItem` has the new fields `url`, `block-start` and `block-len`, and `article_list.slint` and `ArticleItem` are as before.

Read this plan with names and not with line numbers.
The facts below were read in the code at `0deb335`, the end of `feature/move-feed`, with `git show` and `git diff`.
Nothing was built or run, unless a step says "proof".
The coding agent reads the code on the branch again, because lines move.

## Scope

All 10 rules, in 5 code steps and a docs step:

- The menu on the article row, with Mark as Read or Unread and Star or Unstar (step 1).
- Mark Below as Read, and the first Article menu item (step 2).
- Select Feed in Sidebar (step 3).
- Mark All Read in the feed (step 4).
- Open in Browser and Copy Article URL, and the end of the menu (step 5).

## Not in this milestone

- A Share item, a Mark Above as Read item, and a mark on the row while its menu is open.
- A key that opens the context menu, and shortcut keys for the new items.
- A context menu on the article view, and a selection of several rows.
- A change in the Slint checkout.
- A new crate.
- Screen reader support (AccessKit is off, see `docs/known-gaps.md`).
- A format pass: no step runs `cargo fmt`.
- A change to `docs/design/` (design records stay as made).

## Facts that shape the plan

Read in the code at `0deb335`, not run, unless a step says "proof".

- The only `ContextMenuArea` is in `feed_list.slint`.
  It wraps the row `Rectangle` and its `TouchArea` (`main-area`), and it is a child of a `ListView` row.
  `ui_test.rs` opens it with a right mock click on `FeedList::main-area`, and `app.rs` tests choose its entries (`open_feed_menu`, `menu_item`, `choose_from_context_menu`).
- Slint's `ContextMenu` item intercepts a right press before its children, and shows the menu at the pointer (`internal/core/items.rs`).
  It computes its entries when it shows, from the bindings at that time.
  A binding that calls a `pure callback` has no dependency, so Slint caches its value.
  So a menu entry state must come from a model field or a property that the app sets, and not from a pure callback.
- The article row is a `Rectangle` in `article_list.slint`.
  It has a `TouchArea`, and `clicked` runs `article-selected`.
  Its last child is a `Tooltip` that shows for a cut title or name.
  `article-list` sits after the `TouchArea` of the pane scope in `main.slint`, so a press on a row never reaches that area, which would run `click-pane(1)`.
  A right press that the menu intercepts reaches neither.
- `ArticleItem` has `id`, `feed-id`, `feed-name`, `is-read` and `is-starred`, and no link.
  `feed-name` is the feed title, or its URL while the feed has no title (`feed_name`), and `ArticleRows::set_feed_name` keeps it current.
- `ArticleRows` (`app.rs`) is the model.
  `set_read` and `set_starred` change one row and notify it.
  `mark_all_read` notifies each unread row.
  A reload calls `load`, which resets the model.
  `ArticleRows::set_read` keeps the row in its place.
- `AppState::toggle_star` and `toggle_read` read `selected_article`.
  `set_read_and_update(article_id, read)` takes an id, and updates the row, the feed count and the Starred count.
  `current_articles` always holds the open article.
  `toggle_star` does not take an id, so step 1 adds the id form.
- `connect_open_in_browser` reads `current_article_link`, which only `open_article` sets.
  An empty link counts as no link there.
  `is_web_link` and `open_web_link` are the link check.
- `AppState::mark_all_read` acts on the selection, and `connect_mark_all_read` then jumps to the next row of the same kind.
  It calls `reload_sidebar`, which rebuilds the sidebar rows with `set_vec`.
  The store has `mark_all_read_feed(feed_id)`, and `mark_all_read_starred(also)`.
  It has no function that marks a set of ids in one transaction.
  `SqliteStore::save_fetch` shows the transaction pattern (`unchecked_transaction`, then `commit`).
  The database runs in WAL mode, and rusqlite sets a busy wait of 5 seconds.
  So a write while the sync loop writes waits, and then succeeds or fails with an error.
- Counts.
  `set_feed_unread(feed_id, n)` is the one path for a feed count, and step 2 keeps it so (see Part 2).
  `copy_counts` copies counts to the rows with `set_row_data`, with no model reset.
  `move_starred_unread(delta)` moves the Starred count.
  `list_header` counts the unread rows of `current_articles`, and for the Starred list counts the starred ones only.
- A click on a feed row runs `click-pane(0)`, `feed-selected(id)`, then `open-first-article()`, in the `feed-selected` closure of `feed-list` in `main.slint`.
  `on_feed_selected` calls `select_feed`, `show_selection`, `ui_state::refresh`, then `invoke_show_sidebar_row` for the selected row.
  `select_feed` loads the list again also when the feed is already selected.
  `open_first_article` picks `first_unread_or_top`, and `article-selected` marks the article read.
- Expanding.
  `on_folder_toggled` writes `set_folder_expanded` and calls `reload_sidebar`.
  `on_source_toggled` writes `set_source_expanded`.
  `build_feed_items` ignores `source.expanded` while there is one source (`multi_source` is false).
  The folder "Unfiled" (id -1) is built expanded each time, and a write for it fails on the foreign key.
- `toggle-sidebar` in `main.slint` sets `sidebar-animates` to true, and then writes `sidebar-visible`.
  The flag stays true afterwards, so a plain write of `sidebar-visible` after a toggle animates too.
  `sidebar-drawn-width` is an `out` property, so a test can read it before it advances the mock time.
- `focused-panel` is changed by `click-pane` and `set-pane` only.
  `main.slint` says "A closing menu gives the focus back to the item that had it".
  The order of that give-back and the `activated` callback of a popup menu is unverified: the code on the branch does not show it.
  On macOS the menu is native, and the window tests do not reach it.
- The window search for `Menu` items uses `MenuItem`, `Menu` and `MenuSeparator`.
  Slint drops a separator at the start or the end of a menu, and merges two in a row (`internal/core/menus.rs`).
  So a menu that grows by group in each step has no stray separator.
- The clipboard.
  The app has no clipboard crate, and Slint has no public clipboard call for an app.
  `TextInput` has `select-all()` and `copy()` in `.slint` code.
  `copy()` calls `Platform::set_clipboard_text`, and it does not check `enabled` or `read-only`.
  The testing backend keeps the text in memory, and `paste()` of another `TextInput` reads it.
  Proof, run in a copy outside the worktree: a small crate with the local Slint.
  It has a `visible: false` read-only `TextInput` whose text is a property, and it calls `select-all()` then `copy()`.
  A second `TextInput` calls `paste()`.
  The test passed for a URL with a query string and a non-ASCII letter, and for a second copy that replaced the first.
  So the method needs no crate.
  The winit backend uses `arboard` on macOS, as `internal/backends/winit/clipboard.rs` shows.
  The proof and proof 4 use the testing backend.
  They show that the `.slint` code copies through the platform call.
  Only owner check 5 proves the real clipboard.
- Tests.
  `AppState` tests use `test_state()`, `menu_fixture`, `context_fixture`, `feed_with_linked_articles`, `article_id`, `recording_opener` and `saved_keys`.
  Window tests use `ui_test::find_by_id`, `click`, `press_key`, `press_chord`, `open_menu`, `menu_entry`, `click_menu_item` and `close_menu`.
  The existing test `the_menu_bar_has_the_file_edit_view_and_article_menus` lists the Article items, and it changes in step 2.
  The profile says the tests do not read pixels.

## The Behavior lines that change

The last rule of the spec section names 17 lines of Behavior that change.
This table is the one authority for which step edits which line, and with which words.
The "Done when" of each step names only the line numbers of this table.
The coding agent reads the line on the branch, and changes only the part that its step makes true.
The coordinator checks that the numbers of each step equal the table.

| # | Section: the line | Steps | The edit |
|---|---|---|---|
| 1 | Menu bar: "Article holds Next Unread (N), Mark All Read (L), Open in Browser (O), Star (S) and Mark as Unread (U)." | 2, 3, 4, 5 | Each step adds its item after a separator, and step 5 is final. |
| 2 | Menu bar: "Each action appears in one menu." | 1, 2, 3, 4, 5 | The new actions appear in the Article menu and in the context menu, as Move to Folder does.<br>Open in Browser, Star and Mark as Unread also appear in the context menu.<br>Step 1 writes the part for Star and Mark as Unread, and step 5 for Open in Browser. |
| 3 | Toolbar: "The context menu keeps the removal, rename and Move to Folder items." | 1 | That line is about the context menu of a sidebar row.<br>The context menu of an article row has its own items. |
| 4 | Toolbar: "Open in Browser is in the toolbar, in the Article menu and in the title of the article view only." | 5 | The spec gives no words.<br>The line names the context menu of an article row as a place of Open in Browser. |
| 5 | Actions: "The menus, the toolbar and the list header offer only these actions." | 1, 2, 3, 4, 5 | The list gets Mark Below as Read, Select in Sidebar, Mark All Read in a feed and Copy Article URL, each in its step.<br>It also names the article context menu, from step 1. |
| 6 | Actions: "Mark All Read is disabled only when nothing is selected." | 4 | That line is about the Mark All Read item.<br>"Mark All Read in “<feed>”" is a separate action with its own rules. |
| 7 | Layout: "A click anywhere in the sidebar or the article list makes that pane the focused pane." | 1 | A right-click on an article row does not. |
| 8 | Layout: "Showing the sidebar leaves the focused pane and the keyboard focus as they are." | 3 | That holds for the View item, Control+Alt+S and the Sidebar button.<br>"Select “<feed>” in Sidebar" makes the sidebar the focused pane. |
| 9 | Layout: "The View item, Control+Alt+S and the Sidebar button of the toolbar hide and show it." | 3 | "Select “<feed>” in Sidebar" also shows the sidebar. |
| 10 | Sidebar: "A selection of a sidebar row, by a click or a key step, closes the open article first." | 3 | "Select “<feed>” in Sidebar" is such a selection too. |
| 11 | Article list: "That covers a click, a click on the selected row, a key step that moves, the jump of Mark All Read or Next Unread, and the restore at start." | 3 | "Select “<feed>” in Sidebar" sets the default filter again too. |
| 12 | Article list: "Star sets `is_starred` on the open article, and Unstar clears it." | 1 | The same holds for the article of a context menu row. |
| 13 | Article list: "Mark as Unread on the open article sets it unread, and Mark as Read sets it read." | 1 | The same holds for the article of a context menu row. |
| 14 | Actions: "That covers the menu item, the toolbar button, Return, O and the title click." | 5 | The context menu item of an article row also runs Open in Browser. |
| 15 | Actions: "Open in Browser is disabled when no article with a link is selected." | 5 | In the context menu it is disabled when the article of the row has no link. |
| 16 | Actions: "Star is disabled when no article is open." and "Mark as Unread is disabled when no article is open." | 1 | The context menu items of a row are always enabled. |
| 17 | Article list: "A click on its own row, a key step from another row onto it, or Mark All Read marks it read." | 1, 2, 4 | Mark Below as Read, "Mark All Read in “<feed>”" and Mark as Read on the row also mark an article read that Mark as Unread set unread.<br>Step 1 writes the Mark as Read part, step 2 Mark Below, and step 4 Mark All Read in a feed. |

Lines 10, 11 and 17 have a test in the step that edits them, in addition to the tests of the rule.

## Design, by part

### Part 1: the menu, Mark as Read or Unread, Star or Unstar (step 1)

Files: `ui/article_list.slint`, `ui/main.slint`, `src/app.rs`, `src/ui_test.rs`, `README.md`, `docs/spec/main-window.md`.

- `article_list.slint`.
  Wrap the row `TouchArea` in a `ContextMenuArea`, as `feed_list.slint` wraps its row.
  Its `Menu` has, in order:
  - `MenuItem` titled `item.is-read ? "Mark as Unread" : "Mark as Read"`, running `root.toggle-read-of(item.id)`.
  - `MenuItem` titled `item.is-starred ? "Unstar" : "Star"`, running `root.toggle-star-of(item.id)`.
  The items have no `shortcut` and are always enabled.
  The row `Tooltip` stays the last child of the row.
  The test of the position clicks at the pointer plus the offset of an item in its menu, and that item must run.
  The test tree gives the place of a menu item relative to the menu, and not to the window.
  The row has no new fill, hover or pressed look.
  `ArticleList` gets `callback toggle-read-of(int)` and `callback toggle-star-of(int)`.
- `main.slint` forwards both to window callbacks of the same names.
  The forwards run no `click-pane`, so the menu changes no pane, no selection and no open article.
- `app.rs`.
  - `AppState::toggle_star_of(id) -> Option<bool>` and `toggle_read_of(id) -> Option<bool>`.
    Each finds the article in `current_articles`, and returns `None` when it is not there.
    `toggle_star()` and `toggle_read()` call them with `selected_article`, so the Article menu, S, U, the Star button and the context menu run one code path.
  - `connect_toggle_star` and `connect_toggle_read` also connect the two new callbacks.
    Each runs `ui_state::refresh` after a change, so the view (`article-starred`, `article-is-read`) and the actions follow when the row is the open one.
  - A row that is not the open one changes through `ArticleRows::set_read` and `set_starred`, the feed count, and the Starred count.
    The existing code does all that.
- The rules of the Article list section hold with no new code.
  A read row stays in a list that shows unread articles only, because no reload runs.
  An unstarred row stays in the Starred list for the same reason.
- `README.md`: a Features line for the context menu of an article row.

### Part 2: Mark Below as Read (step 2)

Files: `crates/r2s2-core/src/db/queries.rs`, `crates/r2s2-core/src/db/mod.rs`, `ui/article_list.slint`, `ui/main.slint`, `src/app.rs`, `src/actions.rs`, `src/ui_state.rs`, `src/ui_test.rs`, `docs/spec/main-window.md`.

- Proof S, first: how a `MenuSeparator` shows in the test element tree.
  The step reads the entries of the open context menu, with the enabled state and the separators.
  If the tree does not show a separator, the helper counts the entries between groups.
  The later steps use this helper.
- Core.
  `queries::mark_read_ids(conn, ids: &[i64])` and a `SqliteStore::mark_read_ids` wrapper.
  It opens one transaction (`unchecked_transaction`), runs one prepared `UPDATE articles SET is_read = 1 WHERE id = ?1` for each id, and commits.
  A prepared statement avoids the limit on bound variables of one `IN (...)` list, and the single transaction avoids one disk sync for each row.
  An empty list does nothing.
  An error rolls back the whole set.
- The enabled state comes from one window property, and not from a cache in the model.
  `AppState::last_unread_row() -> i32` gives the index of the last unread row of `current_articles`, or -1 for none.
  `ui_state::refresh` sets it on the window as `last-unread-row`.
  `ArticleList` gets `in property <int> last-unread-row`, and `main.slint` forwards it.
  The menu item has `enabled: index < root.last-unread-row`, where `index` is the row index of the `for item[index]` of the row.
  The article model and `current_articles` have the same order, and both are set together in `load_articles`.
  So `index` follows the rows after a reload, and a test pins it.
  `ArticleItem` and `ArticleRows` get no new field for this item.
  `refresh` is the one place that writes the property.
  Paths that change a read state, and the `refresh` that follows each, were read at `0deb335`:
  - `select_article_in_window`: a click, J, K, Next Unread, `open_first_article` and the restore.
  - `connect_toggle_read`, `connect_toggle_star` and `connect_mark_all_read`.
  - `toggle_unread_filter`, in `connect_unread_filter`.
  - `apply_update_to_window`, for the sync: `ArticlesAdded` reloads the list.
  - `remove_feed_in_window`, `move_feed_in_window`, `remove_source_in_window`, `add_feed_in_window` and `import_opml_in_window`.
  - The rename handler, and the four selection handlers in `connect_selection`.
  Two handlers reload the sidebar and call no `refresh`: `on_folder_toggled` and `on_source_toggled`.
  They change no read state and no list.
  Step 4 adds a `refresh` to both (see Part 4).
  The start-up `reload_sidebar` in `run()` is followed by the `refresh` after `restore_saved_selection`.
  A new method `ArticleRows::set_read_many(ids)` marks the rows and notifies each changed row once.
  It writes the data, drops the `borrow_mut`, and only then notifies.
  `row_changed` calls `row_data` at once, and that borrows the same cells.
  `ArticleRows::mark_all_read` shows the pattern, and `set_feed_read` and `set_unread_feeds` follow it.
- App.
  `AppState::mark_below_read(article_id) -> bool`:
  - It finds the row of the article in `current_articles`, and returns `false` when it is not there.
  - It takes the ids of the unread rows after it, in the order of the list.
    It returns `false` when there are none.
  - It calls `store.mark_read_ids` once, and on an error logs a warning and changes nothing.
  - It marks those articles read in `current_articles` and in `article_model`.
  - It reads `unread_count_for_feed` for each distinct feed of the marked rows.
    It sets all of them through a batch setter, `set_feed_unreads(map)`, which changes `feed_unread` and runs `copy_counts` once.
    `set_feed_unread(feed_id, n)` calls the batch setter with one entry, so the batch setter is still the one path for a feed count.
    The batch setter writes no flag in the model, because `refresh` does that (see Part 4).
  - It moves the Starred count down by the number of marked rows that are starred.
    The unstarred rows that the Starred list keeps do not count.
  - It never calls `reload_sidebar` and never touches the selection, the open article or the focused pane.
  The clicked row stays as it is.
  The header count follows, because `list_header` counts `current_articles`.
  A marked open article is read, because its row is in `current_articles`.
- Which rows "below" means.
  The app reads the list when the item runs.
  `ArticleRows` never moves a row without a reset.
  A reload of the list, such as a sync that adds articles, calls `notify.reset()`.
  The reset clears the row instances, so the menu that Slint draws closes, and no item of it can run.
  An item of a native menu that is still open finds its row gone, and does nothing.
  Each callback takes an article id, and does nothing for an id that is not in the list.
  Risks names the case.
- Window.
  `callback mark-below-read(int)` takes an article id.
  The `Menu` gets `MenuItem` "Mark Below as Read", with `enabled: index < root.last-unread-row`, right after "Star".
  It is in the first group, so no separator comes before it.
- Article menu.
  After the five items, a `MenuSeparator`, then "Mark Below as Read", running `root.mark-below-read(root.selected-article-id)`.
  `ActionInputs` gets `open_unread_below: bool`, `Actions` gets `mark_below`, and `ui_state::apply` sets a window property `mark-below-action`.
  `AppState::last_unread_row()` is a `pub(crate)` method, so `ui_state::refresh` can call it.
  `AppState::action_inputs` computes `open_unread_below` from it and the row of the open article.
  So one function gives the property of the row and the state of the action.
  The item is disabled with no open article.
  It is also disabled when the open article has no row in the list.
  That second case is a guard, because `current_articles` always holds the open article.
  One test at the `AppState` level keeps it, because the spec states the rule.
- Handler.
  A new `connect_mark_below_read(window, state)` in `app.rs`, next to `connect_toggle_read`.
  It calls `AppState::mark_below_read`, and on a change runs `ui_state::refresh`, so the actions, the header and the view follow.
  The new `connect_*` functions are called from `run()` where the existing ones are.
- Cost.
  A list of 20000 rows takes one transaction and one pass over the rows.
  Step 2 has a test with a long list, and it asserts the end state.

### Part 3: Select Feed in Sidebar (step 3)

Files: `ui/article_list.slint`, `ui/main.slint`, `src/app.rs`, `src/actions.rs`, `src/ui_state.rs`, `src/ui_test.rs`, `docs/spec/main-window.md`.

- Window.
  A new `in property <string> article-feed-name`, and a `callback select-feed-in-sidebar(int)` that takes an article id.
  `ArticleList` gets the same callback.
  The `Menu` gets a `MenuSeparator` and then `MenuItem` titled `"Select “\{item.feed-name}” in Sidebar"`, always enabled.
  The quotes are U+201C and U+201D, as in the spec.
  The feed name comes from `ArticleItem.feed-name`.
- Article menu.
  "Select Feed in Sidebar" comes after "Mark Below as Read", with no separator between them.
  Its title is `root.article-feed-name == "" ? "Select Feed in Sidebar" : "Select “\{root.article-feed-name}” in Sidebar"`.
  It runs `root.select-feed-in-sidebar(root.selected-article-id)`, and is enabled while an article is open (`Actions.select_in_sidebar`).
  `ui_state::refresh` sets `article-feed-name` from the feed of the open article.
- `main.slint`.
  - A function `select-feed-row(id: int)` holds the click path: `click-pane(0)`, `feed-selected(id)`, `open-first-article()`.
    The `feed-selected` closure of `feed-list` calls it, so a click and the menu run the same lines.
  - `public function show-sidebar-now()`: when `sidebar-visible` is false, it sets `sidebar-animates` to false, then `sidebar-visible` to true.
    `toggle-sidebar` still sets `sidebar-animates` to true.
  - `public function select-feed-from-menu(id)`: it runs `show-sidebar-now()`, then `select-feed-row(id)`.
    The Rust callback below calls it after the expand.
- `app.rs`.
  The handler of `select-feed-in-sidebar(article_id)`:
  - It finds the article in `current_articles` and its feed in `source_states`.
    When either is gone, it does nothing.
  - It expands the folder of the feed when it is collapsed, with `set_folder_expanded(folder, true)`.
    "Unfiled" has no write.
  - It expands the source of the feed when it is collapsed, with `set_source_expanded`, only when `source_states.len() > 1`.
  - On a save error it logs a warning with ids, and goes on, as `move_feed` does.
  - When it changed an expanded state, it calls `reload_sidebar`, and `cancel-drag()` as the other callers do.
    It does not call `reload_sidebar` when nothing was collapsed.
  - It drops its borrow, and then calls `invoke_select_feed_from_menu(feed_id)`.
    That is the pattern of `connect_mark_all_read`, which drops the borrow before it invokes a window callback.
  - The existing `on_feed_selected` then selects the feed, loads the list, scrolls the sidebar to its row, and `open-first-article` opens the first unread article.
  A new `connect_select_feed_in_sidebar(window, state)` holds this handler.
  It runs no `refresh` of its own, because the selection handler runs one at its end.
  The expand helper is one function, `AppState::expand_to_feed(feed_id) -> bool`, so that a test calls it alone.
- The focus.
  `click-pane(0)` gives `pane-scope` the keyboard focus.
  The closing popup can give the focus back after `activated`.
  Then the focus lands on the item that had it, and the sidebar does not take the keys.
  Proof 2 tests that, with a toolbar button that holds the focus when the menu opens.
  If the proof fails, the fix is to run the focus call from a timer with a zero delay.
  The step says so in its report.
  The coordinator does not need the owner for that fix, because the rule says what must happen.

### Part 4: Mark All Read in the feed (step 4)

Files: `ui/types.slint`, `ui/article_list.slint`, `ui/main.slint`, `src/app.rs`, `src/actions.rs`, `src/ui_state.rs`, `src/ui_test.rs`, `docs/spec/main-window.md`.

- The menu state comes from `refresh`, and from no other function.
  `ArticleItem` gets `feed-has-unread: bool`.
  `ArticleRows` keeps `unread_feeds: RefCell<HashSet<i64>>`, and its row data reads it.
  `AppState` gets two new `pub(crate)` methods, because `article_model` is private to `app.rs` and `refresh` is in `ui_state.rs`.
  `AppState::feeds_with_unread() -> HashSet<i64>` gives the feeds whose count in `feed_unread` is above zero.
  `AppState::sync_unread_feeds(&self)` passes that set to `ArticleRows::set_unread_feeds`.
  `refresh` also calls `AppState::last_unread_row() -> i32`, the `pub(crate)` method that step 2 adds.
  `ui_state::refresh` calls `state.sync_unread_feeds()` and sets `last-unread-row` from `state.last_unread_row()`.
  `ArticleRows::set_unread_feeds(set) -> Vec<usize>` keeps the set, notifies the rows of the changed feeds, and returns the rows that it notified.
  Two plain functions do the work: `changed_feeds(old, new) -> HashSet<i64>`, the symmetric difference, and `rows_of_feeds(rows, feeds) -> Vec<usize>`.
  It writes first and notifies after, as Part 2 says for `set_read_many`.
  A test cannot see a notification, so the tests assert the results of these functions and the row data that `row_data` gives after `refresh`.
  A count that goes from 5 to 4 gives equal sets, so `changed_feeds` is empty, and no row is read or notified.
  No other function writes the set.
  So the batch setter of step 2, `set_feed_unread`, `reload_sidebar` and the sync path need no code for it.
  A feed can fall to zero through Mark Below, through Mark All Read on a folder, or through the sync.
  Its rows are notified at the next `refresh`.
  `refresh` runs after each of these paths (see Part 2).
  `on_folder_toggled` and `on_source_toggled` call `reload_sidebar` and then no `refresh`.
  Step 4 gives each of them a `refresh`, with the window it already holds, so that a count that `reload_sidebar` re-reads reaches the rows.
  `ArticleRows::load` keeps its signature, so its callers and the two tests that call `rows.load(…)` do not change.
  `AppState::action_inputs` reads the count of one feed in `feed_unread` for `open_feed_unread`, with the same test: above zero.
  So one map gives the flag of the row and the state of the action.
  If the set is empty at the first list load, the first `refresh` fills it, and a test covers the start.
- Window.
  `callback mark-feed-read(int)` takes an article id.
  `ArticleList` gets it.
  The `Menu` gets `MenuItem` titled `"Mark All Read in “\{item.feed-name}”"`, after "Select …", with `enabled: item.feed-has-unread`.
- Article menu.
  "Mark All Read in Feed" or "Mark All Read in “<feed>”", after "Select …".
  It runs `root.mark-feed-read(root.selected-article-id)`.
  `ActionInputs` gets `open_feed_unread: bool`, `Actions` gets `mark_feed_read`, and the property is `mark-feed-read-action`.
- Handler.
  A new `connect_mark_feed_read(window, state)` in `app.rs`.
  It calls `AppState::mark_feed_read`, and on a change runs `ui_state::refresh`.
  It does not call the jump of `connect_mark_all_read`.
- App.
  `AppState::mark_feed_read(article_id) -> bool`:
  - It finds the article in `current_articles`, and returns `false` when it is not there.
    The feed is the feed of that article.
  - It calls `store.mark_all_read_feed(feed_id)`.
    On an error it logs a warning and changes nothing.
  - It marks every row of that feed in `current_articles` and `article_model` as read.
    The rows stay in place, as for Mark All Read.
    A new `ArticleRows::set_feed_read(feed_id)` notifies each changed row once.
    It writes first and notifies after, as Part 2 says for `set_read_many`.
  - It sets the feed count to 0 with `set_feed_unread`, which also moves the folder, source and total counts.
  - It reads `unread_count_starred` from the store, as `reload_sidebar` does.
    No list hides a starred unread article, so the value equals the delta of the rows.
    The read keeps the store as the one source of the Starred count, which is robust if a later list hides one.
    It sets `starred_unread` and calls `copy_counts`.
  - It never calls `reload_sidebar`, so the sidebar keeps its scroll position and no drag state is lost.
  - It never jumps, and never changes the selection, the filter, the open article or the focused pane.
    The existing `connect_mark_all_read` stays the only caller of the jump.
- The item acts on the feed of the row, also when that feed is the selected row.
  The Mark All Read item, button and L keep their rules.

### Part 5: Open in Browser, Copy Article URL, and the end of the menu (step 5)

Files: `ui/types.slint`, `ui/article_list.slint`, `ui/main.slint`, `src/app.rs`, `src/actions.rs`, `src/ui_state.rs`, `src/ui_test.rs`, `README.md`, `docs/spec/main-window.md`.

- Types.
  `ArticleItem` gets `has-link: bool` and `link-ok: bool`.
  `RowData` gets the same two bools, set in `ArticleRows::load` from `Article.link`.
  `has-link` is true for a non-empty link, and `link-ok` is true when `is_web_link` accepts it.
  The link text stays out of the model.
- Open in Browser.
  `callback open-article-in-browser(int)`, an article id.
  The `Menu` gets `MenuSeparator`, then `MenuItem` "Open in Browser" with `enabled: item.has-link`.
  `connect_open_in_browser` registers both callbacks.
  It puts the `open` closure in an `Rc`, and each callback holds a clone, because one closure cannot move into two callbacks.
  Open in Browser changes no state, so it runs no `refresh`.
  One function, `open_article_link(state, id, open)`, finds the article, treats an empty link as none, and calls `open_web_link`.
  The argless callback calls it with `selected_article`.
  So a link that fails the check is refused with the same warning, and the item stays enabled.
  It does not select the row, mark it read or change the focus.
  The link of the open article has one source: its row in `current_articles`.
  `action_inputs` and the handlers read it there, so a sync that changes a stored link changes the state and the action together.
  `AppState` has no `current_article_link` field after this step.
- Copy Article URL.
  `callback copy-article-url(int)`, an article id.
  The `Menu` gets `MenuSeparator`, then `MenuItem` "Copy Article URL" with `enabled: item.link-ok`, as the last item and with no separator after it.
  `AppState::article_url_to_copy(id) -> Option<String>` returns the stored link when it passes `is_web_link`, as it is stored.
  A new `connect_copy_article_url(window, state)` is the handler.
  It sets the window property `clipboard-text`, and calls `invoke_copy_clipboard_text()`.
  It changes no app state, so it runs no `refresh`.
- The clipboard helper, in `main.slint`:
  `in property <string> clipboard-text;`
  A `TextInput` child of the window with `visible: false`, `read-only: true` and `text: root.clipboard-text`.
  The proof ran with these settings and with the default `enabled`.
  The coding agent does not add `enabled: false` unless a test shows that the copy still works.
  `public function copy-clipboard-text()` calls its `select-all()` and then `copy()`.
  The helper takes no keyboard focus and no Tab stop, and draws nothing.
  A test reads the result with a second text input, as proof 4 says, in the testing backend.
  The real platform copy is owner check 5.
  If proof 4 or owner check 5 fails, the owner decides (see "Open questions").
- Article menu.
  "Copy Article URL" comes after "Mark All Read in …".
  It runs `root.copy-article-url(root.selected-article-id)`, and is enabled when the open article has a link that passes the check (`ActionInputs.article_link_ok`, `Actions.copy_url`, property `copy-url-action`).
  The existing "Open in Browser" item stays where it is, in the first group, and stays enabled by `open-in-browser-action`.
  The Article menu has no second "Open in Browser".
- The rule on the order is true in the context menu now.
  Its groups are: Mark as Read or Unread, Star, Mark Below; Select, Mark All Read in; Open in Browser; Copy Article URL.
  Each group has a `MenuSeparator` before it, except the first.
- Article menu order after the step:
  Next Unread, Mark All Read, Open in Browser, Star, Mark as Unread, one separator,
  then Mark Below as Read, Select, Mark All Read in, and Copy Article URL.
  There is no other separator.

## Schema

No change.
No migration.
`articles.is_read` exists, and the new store call writes only that column.
No new saved key, and no change to the saved state.

## API

No public API, no new setting and no new environment variable.
No runbook changes, and the project has no runbooks.
New core items, inside the workspace: `queries::mark_read_ids` and `SqliteStore::mark_read_ids`.
`UiUpdate`, `SyncCommand` and `FeedStore` do not change, and no sync code is touched.
New window items:

- `ArticleItem` fields `feed-has-unread`, `has-link` and `link-ok`.
- Callbacks `toggle-star-of(int)`, `toggle-read-of(int)`, `mark-below-read(int)`, `select-feed-in-sidebar(int)`, `mark-feed-read(int)`, `open-article-in-browser(int)` and `copy-article-url(int)`.
  Each takes an article id.
- Properties `last-unread-row`, `article-feed-name`, `mark-below-action`, `select-in-sidebar-action`, `mark-feed-read-action`, `copy-url-action` and `clipboard-text`.
- Functions `show-sidebar-now()`, `select-feed-from-menu(int)` and `copy-clipboard-text()`.
- `ActionInputs` fields and `Actions` fields for the four Article menu items.
  Each test that builds `ActionInputs` with all its fields changes (`ui_state.rs`, `actions.rs`).

## Privacy

Copy Article URL puts the stored link of an article on the system clipboard.
A link can hold a token in its query string.
The user chose the copy, and the text leaves the app only when the user pastes it.
The helper keeps the text in a window property until the next copy.
No log line holds the link, except the existing warning of `open_web_link` for a refused link.
The warnings of the new code name ids only.
No step reads the owner's database, and no test uses it.
No network use changes.

## Planning flags (profile)

- Schema change: none, and no `migrate_v5`.
- Slint version change: none.
  The elements in use (`ContextMenuArea`, `MenuSeparator`, `TextInput.select-all`, `copy`) are in the checkout that `[patch.crates-io]` names.
  The clipboard proof built and passed in a copy outside the worktree.
- New tokio API: none.
- New saved key: none.
- A new crate: none.
- A write-path exception.
  The profile gives `README.md` and `docs/` outside `docs/spec/` to the documentation role.
  Steps 1 and 5 edit `README.md`, as milestones 2 to 6 did, because `AGENTS.md` says "Docs follow code".
  The brief for the coding agent must say so.
- A second exception: a rule that several steps make true.
  Two rules are true step by step: the menu rule (rule 1) and the "acts on the row" rule (rule 2).
  Step 1 adds one Behavior line for the context menu, and steps 2, 3 and 4 extend it with their item.
  Step 5 replaces it with the two rules.
  This line comes from no whole Planned rule, so it is a named exception to the Coding write path.
  The Article menu rule (rule 9) and the rule that lists the changed lines (rule 10) need no exception.
  The table in "The Behavior lines that change" gives their edits, and step 5 moves both rules.
  The plans of milestones 5 and 6 name the same exception, and this plan follows them.
  The coordinator names them in the step brief.
- An owner step: none.
  No file is fetched.

## Tests that must exist

Each test lives in the `#[cfg(test)]` module of its file.
Window tests are in `crates/r2s2-slint/src/ui_test.rs` or in the `app.rs` test module, with `menu_fixture`.
Tests that need `AppState` are in `src/app.rs`.
Store tests are in `crates/r2s2-core/src/db/queries.rs` and use `test_db()`, a raw `Connection`.
Action tests are in `src/actions.rs`.
`menu_fixture` and `context_fixture` set no article model on the window, and connect only the removal, the rename and the move.
Step 1 adds a fixture with the article model and the `connect_*` functions that its tests use.
Each later step adds its own fixture in the same way.
"Fails when" names the change that makes the test fail.
The coding agent runs each new test against the old code, or against that change, and sees it fail.
Tests that use sources name two sources, so they cover a sidebar with source headers and one without.
A right-click test uses `mock_single_click(PointerEventButton::Right)` on the row element, as `open_feed_menu` does.
The helper `open_article_menu` of step 1 right-clicks the row of an article.
Step 2 adds `article_menu_entries`, which lists the entries with their enabled state, in order, with the separators.
The test tree gives each menu label several times, so a helper takes each entry once.
While the menu is open, its popup has the keyboard focus, so a focus test reads the focus after the menu closes.
Proof S of step 2 finds how the separator shows in the element tree, and step 2 writes the helper.
Step 1 has one group, so it needs no separator check.

### Step 1: the menu, Mark as Read or Unread, Star or Unstar

Proof 1, first.

| Test | Fails when |
|---|---|
| `a_right_click_on_an_article_row_opens_a_menu_and_the_tooltip_of_a_cut_title_or_name_does_not_take_it` (proof 1) | the `Tooltip` child, or the `TouchArea`, takes the press |
| `the_menu_of_an_unread_row_that_is_not_starred_holds_mark_as_read_then_star` | the order or a title differs |
| `the_menu_of_a_read_starred_row_holds_mark_as_unread_then_unstar` | a title does not follow the row |
| `the_items_are_enabled_for_every_row_and_have_no_shortcut` | an item is disabled or has a key |
| `the_menu_opens_at_the_pointer` (a click at the pointer plus the offset of an item in its menu runs that item, see Part 1) | the position is not the pointer |
| `a_right_click_selects_no_row_opens_no_article_marks_nothing_read_and_changes_no_saved_key` | a click path runs |
| `a_right_click_keeps_the_focused_pane_for_each_of_the_three_panes_and_the_keyboard_focus` (pane scope, a toolbar button, a header button) | `click-pane(1)` runs |
| `a_left_click_on_a_row_still_selects_and_opens_it` | the area takes the left click |
| `the_row_looks_the_same_while_its_menu_is_open` (a guard: no code adds a look; fill, title weight, dot, colors, star slot) | a change gives the row a hover or open fill, such as `background: touch.has-hover ? gray : transparent` on the row |
| `a_selected_row_keeps_its_fill_while_its_menu_is_open` (a guard; focused pane on the accent, unfocused pane on the gray) | `fill-color` gets another branch for an open menu |
| `an_item_acts_on_the_row_that_the_menu_opened_on_and_not_on_the_open_article` (open row A, menu on row B) | the code reads `selected_article` |
| `mark_as_unread_on_the_open_row_leaves_it_open_and_unread_and_the_view_and_pane_stay` | the article closes or the pane moves |
| `mark_as_read_on_the_open_row_leaves_it_open_and_read` | the row closes |
| `star_and_unstar_on_the_open_row_change_the_view_star_at_once` (`article-starred`, the Star button) | the view does not follow |
| `the_change_is_saved_at_once` (read the store) | the write waits |
| `the_row_the_feed_count_the_folder_the_source_the_total_and_the_header_change_at_once` | a count waits for a reload |
| `the_starred_count_changes_only_for_a_starred_article_that_changes_its_read_state` | the delta is wrong |
| `a_read_row_stays_in_a_list_that_shows_unread_articles_only` | a reload runs |
| `an_unstarred_row_stays_in_the_starred_list` | a reload runs |
| `the_menu_works_in_a_feed_a_folder_a_source_and_the_starred_list` | a selection kind differs |
| `a_menu_on_a_row_after_a_scroll_acts_on_that_row` (a list of many rows, the row below the first view) | the index maps wrong |
| `an_item_for_an_article_that_is_not_in_the_list_does_nothing_and_does_not_panic` (the callbacks with an unknown id) | the code unwraps |
| `a_failed_write_of_an_article_item_changes_nothing_on_screen` (the `articles` table dropped through a second `rusqlite` connection to a file store, `TempDb` of the `app.rs` tests, because `test_state()` is in memory) | the row changes on an error |
| `the_context_menu_and_the_article_menu_run_one_code_path_for_star_and_mark_as_unread` (the same article through both, then the same store and row state) | the paths differ |
| `the_context_menus_of_the_sidebar_rows_are_as_they_were` | a menu changed |
| `mark_as_read_on_the_row_marks_an_article_read_that_mark_as_unread_set_unread` (line 17) | the rule of the line is not met |

### Step 2: Mark Below as Read

| Test | Fails when |
|---|---|
| `mark_read_ids_marks_the_ids_in_one_transaction_and_no_other_row` (core) | another row changes |
| `mark_read_ids_rolls_back_the_whole_set_on_an_error` (core, with `test_db()`; a trigger `BEFORE UPDATE ON articles WHEN NEW.id = <last id> BEGIN SELECT RAISE(ABORT, 'x'); END` makes the last write fail, and the earlier ids stay unread) | a partial set stays, so the call is not one transaction |
| `mark_read_ids_with_an_empty_list_changes_nothing` (core) | the call errors |
| `mark_read_ids_takes_a_set_longer_than_the_variable_limit` (core, 40000 ids) | the list is one `IN (...)` |
| `the_menu_has_mark_below_as_read_right_after_star_with_no_separator_between` | a separator or another order shows |
| `mark_below_marks_every_article_after_the_row_in_the_order_the_list_shows_kept_read_rows_included` | a row is missed or taken |
| `the_clicked_row_and_the_rows_above_it_stay_as_they_are` | the row or an upper row changes |
| `the_marked_rows_stay_in_the_list_shown_as_read_also_under_the_unread_filter` | a row leaves |
| `the_change_is_saved_at_once_and_every_count_changes_at_once` (feed, folder, source, total, header) | a count waits |
| `the_starred_count_and_the_header_count_change_only_for_the_articles_that_count_there` | an unstarred row counts |
| `mark_below_does_not_count_an_unstarred_row_that_the_starred_list_keeps` | it counts |
| `the_open_article_becomes_read_when_its_row_is_below_the_clicked_row_and_not_when_it_is_above` | the open row differs |
| `the_selection_the_open_article_and_the_focused_pane_do_not_change` | a click path runs |
| `the_sidebar_rows_are_not_rebuilt_and_its_scroll_position_stays` | the code calls `reload_sidebar` |
| `the_item_is_disabled_when_no_row_below_is_unread_and_for_the_last_row` | the state is wrong |
| `the_disabled_item_shows_no_reason_in_the_context_menu_and_in_the_article_menu` | a reason shows |
| `the_item_follows_each_path_that_changes_a_read_state` (a click, J, Mark as Unread on a row below, Mark as Read of the last unread row, Mark All Read, a sync reload, the filter; each reads `last-unread-row` and the entry) | a path skips `refresh` |
| `the_index_of_a_row_follows_the_rows_after_a_reload_that_adds_and_reorders_rows` | `index < last-unread-row` uses an old order |
| `the_row_property_and_the_action_come_from_one_function` (a table of lists, rows and open articles) | the two differ |
| `a_marked_open_article_with_no_row_in_the_list_gives_a_disabled_action` (`AppState` level; the guard) | the action enables |
| `the_context_menu_entry_follows_last_unread_row_when_a_row_changes_under_it` (a real menu click; the test closes the menu and opens it again after the change) | the state is cached once |
| `a_list_of_20000_rows_marks_below_and_the_store_and_the_list_end_in_the_same_state` (no time is asserted) | a row is missed, or the store and the list differ |
| `a_reload_on_the_sync_path_while_the_menu_is_open_leaves_no_menu_entry_and_changes_nothing` (opens the menu, reloads the list through `apply_update_to_window`; no entry is left, nothing panics, and the store and the rows hold no change from the menu) | a stale entry stays, a panic, or a write |
| `the_article_menu_item_acts_on_the_open_article_and_is_disabled_with_none_open_or_none_below` | the item enables wrongly |
| `the_article_menu_has_the_five_items_a_separator_and_mark_below_as_read_in_that_order` (the existing menu test, updated) | the order differs |
| `mark_below_runs_one_code_path_for_the_article_menu_item_and_the_context_menu_item` | the paths differ |
| `the_new_item_has_no_shortcut_key` | a key shows |
| `mark_below_marks_read_an_article_that_mark_as_unread_set_unread` (line 17) | the item skips it |

### Step 3: Select Feed in Sidebar

Proofs 2 and 3, first.

| Test | Fails when |
|---|---|
| `after_the_menu_closes_the_sidebar_pane_has_the_pane_scope_focus_also_when_a_toolbar_button_had_it` (proof 2) | the popup gives the focus back later |
| `show_sidebar_now_after_a_toggle_shows_the_sidebar_at_once_with_no_slide` (proof 3: read `sidebar-drawn-width` before the mock time moves) | the flag stays true |
| `toggle_sidebar_still_slides_after_show_sidebar_now` | the flag stays false |
| `the_menu_has_a_separator_then_select_in_sidebar_with_the_quoted_feed_name` | the title or the group differs |
| `the_title_holds_the_feed_url_while_the_feed_has_no_title_and_follows_a_title_that_arrives` | the name is a stale copy |
| `a_long_feed_url_as_the_name_is_not_cut_in_the_context_menu_title_and_in_the_article_menu_title` (a guard: no code cuts a title, so it fails only if a later change does; owner check 5 is the real proof) | the title is cut |
| `the_item_is_always_enabled_and_has_no_shortcut` | the state differs |
| `choosing_select_in_sidebar_with_a_real_menu_click_resets_the_article_model_and_does_not_panic_and_the_list_is_loaded_again` | a panic, or the list stays old |
| `the_item_selects_the_feed_makes_the_sidebar_the_focused_pane_and_opens_its_first_unread_article` | a step is missing |
| `the_article_falls_back_to_the_top_article_when_none_is_unread_and_it_becomes_read` | the fallback is wrong |
| `the_item_runs_the_lines_of_a_click_on_the_feed_row` (the helper function `select-feed-row`, and the existing click test) | the two paths differ |
| `the_item_expands_a_collapsed_folder_and_saves_the_state` | the folder stays shut |
| `the_item_expands_a_collapsed_source_and_saves_the_state_with_two_sources` | the source stays shut |
| `the_item_writes_no_source_state_with_one_source_and_logs_no_warning` | the code writes it |
| `the_item_for_a_feed_in_unfiled_writes_no_folder_state_and_logs_no_warning` | the write of id -1 runs |
| `the_item_does_not_reload_the_sidebar_when_nothing_is_collapsed` | a reload runs |
| `the_item_shows_a_hidden_sidebar_with_no_animation_and_keeps_the_saved_width` | the sidebar slides or the width changes |
| `the_item_shows_the_sidebar_and_a_saved_hidden_state_follows_at_quit` | the quit saves the old state |
| `the_sidebar_scrolls_to_the_row_of_a_tall_sidebar_also_after_an_expand` (read the row y with `sidebar_row_y`, the helper of the `app.rs` tests) | the row is hidden |
| `the_sidebar_scrolls_to_the_row_after_it_was_hidden_and_shown_by_the_item` | the scroll runs on a hidden list |
| `the_feed_that_is_already_selected_loads_its_list_again` (a row that the store holds and the list does not is shown) | no reload |
| `select_in_sidebar_works_from_the_starred_list_a_folder_a_source_and_a_feed_list` | a selection kind differs |
| `the_item_works_with_one_source_and_with_two` | the indent or the expand differs |
| `the_item_for_a_feed_that_is_gone_or_an_article_that_is_gone_does_nothing` | the code unwraps |
| `the_item_saves_the_selection_keys_as_a_click_does` | the saved keys differ |
| `the_item_closes_the_open_article_first_and_then_opens_the_first_unread_one` | the open article stays, or the order differs |
| `the_item_sets_the_default_filter_again_for_the_feed_also_when_the_list_was_filtered_before` | the filter state stays |
| `a_drag_state_of_the_sidebar_is_cleared_when_the_item_reloads_the_sidebar` (m6) | `cancel-drag()` is missing |
| `the_article_menu_item_is_disabled_with_no_article_open_and_names_the_feed_of_the_open_article` ("Select Feed in Sidebar" without one) | the title or the state differs |
| `the_article_menu_title_follows_the_open_article_and_a_new_feed_title` | the title is stale |
| `select_in_sidebar_runs_one_code_path_for_the_article_menu_item_and_the_context_menu_item` | the paths differ |
| `the_right_click_still_changes_no_selection_and_no_focus_until_the_item_runs` | an earlier step breaks |

### Step 4: Mark All Read in the feed

| Test | Fails when |
|---|---|
| `the_menu_has_mark_all_read_in_the_quoted_feed_name_after_select_with_no_separator_between` | the order differs |
| `a_long_feed_url_as_the_name_is_not_cut_in_the_mark_all_read_titles_of_both_menus` (a guard, as in step 3) | the title is cut |
| `the_item_is_disabled_when_the_unread_count_of_the_feed_is_zero_and_enabled_when_it_is_not` | the state is wrong |
| `the_state_follows_a_count_that_reaches_zero_or_leaves_it_and_a_sync_that_adds_an_article` (`feed-has-unread` flips, in a list that does not reload) | the row is stale |
| `a_feed_that_falls_to_zero_through_mark_below_has_mark_all_read_in_disabled_on_its_rows` (the batch setter path) | the rows keep the old flag |
| `after_mark_all_read_on_a_folder_a_row_that_was_already_read_has_mark_all_read_in_disabled` (the old row stays read, its feed falls to zero) | the rows keep the old flag |
| `a_folder_or_source_toggle_refreshes_the_flags_of_the_rows` | the toggle skips `refresh` |
| `a_count_that_stays_above_zero_leaves_the_set_and_the_changed_feeds_empty` (asserts `changed_feeds`) | a count change counts as a change |
| `changed_feeds_gives_the_symmetric_difference_of_two_sets` | a feed is missed or added |
| `set_unread_feeds_returns_only_the_rows_of_the_feeds_that_changed_and_a_second_call_with_the_same_set_returns_none` (asserts the returned rows and `rows_of_feeds`) | an unchanged feed is returned, or a changed one is not |
| `refresh_gives_each_row_the_flag_of_its_feed_in_the_row_data` (reads `row_data`) | the flag is stale |
| `the_item_marks_every_article_of_the_feed_also_those_that_the_list_does_not_show` (the Starred list is selected, and an unstarred unread article of the same feed is not in it; read the store) | only the shown rows change |
| `the_rows_of_the_feed_stay_in_the_list_shown_as_read_and_other_feeds_do_not_change` (a folder list with two feeds) | a row leaves or another feed changes |
| `the_open_article_becomes_read_when_it_belongs_to_the_feed_and_not_otherwise` | the open row differs |
| `the_feed_the_folder_the_source_the_total_the_starred_row_and_the_header_change_at_once` | a count waits |
| `the_starred_count_after_the_item_equals_the_store_count_of_unread_starred_articles` | the count drifts from the store |
| `mark_all_read_in_a_feed_does_not_count_an_unstarred_row_that_the_starred_list_keeps` | it counts |
| `it_never_jumps_and_changes_no_selection_no_filter_no_open_article_and_no_pane_also_when_the_feed_is_selected` | a jump runs |
| `the_item_does_not_reload_the_sidebar_and_its_scroll_stays` | `reload_sidebar` runs |
| `the_mark_all_read_item_button_and_l_keep_their_rules_and_the_jump` | the old path changed |
| `a_gone_article_does_nothing_and_a_failed_write_changes_nothing` | a state changes |
| `the_article_menu_item_title_names_the_feed_or_feed_and_is_disabled_as_the_context_item` (a table of open articles) | the two differ |
| `mark_feed_read_runs_one_code_path_for_the_article_menu_item_and_the_context_menu_item` | the paths differ |
| `mark_all_read_in_a_feed_works_in_a_feed_a_folder_a_source_and_the_starred_list` | a kind differs |
| `mark_all_read_in_a_feed_marks_read_an_article_that_mark_as_unread_set_unread` (line 17) | the item skips it |

### Step 5: Open in Browser, Copy Article URL

Proof 4, first.

| Test | Fails when |
|---|---|
| `a_second_text_input_pastes_what_the_helper_copied` (proof 4: a `slint!` probe window in the test module, or the Add Feed field with the platform paste key) | the helper does not reach the clipboard |
| `the_helper_takes_no_keyboard_focus_changes_no_pane_and_is_no_tab_stop` | the helper takes the focus |
| `the_helper_copies_a_url_with_a_query_string_and_a_non_ascii_letter_and_a_second_copy_replaces_the_first` | the text differs |
| `the_menu_has_open_in_browser_then_copy_article_url_in_two_groups_and_nothing_follows` | an order or a separator differs |
| `the_whole_menu_order_and_separators_are_as_the_rule_says` (seven items, three separators, none at the end) | a group differs |
| `open_in_browser_opens_the_link_of_the_row_and_not_the_open_article` (open row A, menu on B, `recording_opener`) | the code uses the open link |
| `open_in_browser_uses_the_check_of_a_click_on_a_body_link_and_refuses_a_bad_link_with_the_item_still_enabled` | the check differs |
| `open_in_browser_is_disabled_with_no_link_and_an_empty_link_counts_as_none` | the state differs |
| `open_in_browser_does_not_select_the_row_or_mark_it_read` | a click path runs |
| `copy_article_url_copies_the_stored_link_as_it_is_stored` (read through the probe) | the text is changed |
| `copy_article_url_is_disabled_with_no_link_and_with_a_link_that_fails_the_check_and_open_in_browser_stays_enabled_for_the_same_link` | the two rules mix |
| `copy_article_url_does_not_select_the_row_or_change_the_open_article` | a click path runs |
| `a_copy_for_a_gone_article_changes_the_clipboard_not_at_all` | the old text is replaced |
| `the_article_menu_has_the_five_items_a_separator_and_the_four_new_items_in_order_with_no_other_separator` (updated) | the order differs |
| `the_article_menu_items_are_disabled_with_no_article_open_and_as_the_context_menu_item_for_the_open_article` (a table, all four items) | the two differ |
| `the_article_menu_open_in_browser_is_not_listed_twice` | a second item shows |
| `the_article_menu_items_have_no_shortcut_keys_and_the_old_five_keep_theirs` | a key shows or goes |
| `the_four_article_menu_items_and_the_context_menu_items_run_one_code_path` (each of the seven actions) | a path differs |
| `no_shortcut_key_runs_a_new_action_and_no_key_opens_the_context_menu` | a key is bound |
| `a_row_of_every_selection_kind_has_the_same_menu_and_two_sources_give_the_same_titles` | a kind differs |
| `the_menu_of_an_article_row_holds_no_share_item_and_no_mark_above_as_read` | a ruled-out item shows |

### Existing tests that change

AGENTS.md forbids a loosened test.
Each test below keeps what it asserted and gains the new items or fields.
Its old assertions stay as they are, and a new assertion covers the new part.

| Step | Test | What it asserts after the change |
|---|---|---|
| 2, 3, 4, 5 | `the_menu_bar_has_the_file_edit_view_and_article_menus` (`app.rs`) | The Article items are the old five, then each new item of the steps so far, in order.<br>The shortcut labels of the five are still `N`, `L`, `O`, `S` and `U`, and the new items have none.<br>The File, Edit and View lists are as before. |
| 2, 3, 4, 5 | `the_menu_keys_are_n_l_o_s_and_u_with_no_control_and_the_other_shortcuts_use_control` (`ui_test.rs`) | `menu_shortcuts(Article)` is the five old pairs, then a pair with an empty shortcut for each new title, with "Select Feed in Sidebar" and "Mark All Read in Feed" while no article is open.<br>The loop over File, Edit and View is as before. |
| 2, 4, 5 | The tests that build `ActionInputs` with all fields: `idle_inputs`, `all_on` and others in `ui_test.rs`, five in `ui_state.rs`, and the tests of `actions.rs` including `the_inputs_hold_no_sidebar_state_so_the_edit_actions_ignore_it` | Each literal gains the new field of its step, set to the value that keeps the old expectation (false).<br>The destructure test names the new field with `_`.<br>No expected value changes. |
| 4, 5 | The helpers that build an `ArticleItem` (`article_row` in `ui_test.rs`) and the readers of it in `app.rs` (`shown_row`) | The helper sets each new field to false, and the old assertions read the same values. |
| 3, 4, 5 | The tests of `ui_state::apply` that list the window action properties | Each reads the new action property of its step, and the old ones are as before. |

`ArticleRows::load` keeps its signature, so the two `rows.load(…)` tests of `app.rs` do not change.
Step 1 changes no existing test.
Step 4 adds a `refresh` to the folder and source toggle handlers.
The existing tests of those handlers keep their assertions, because `refresh` changes no value that they read.

### Checks that only the owner can do

The window tests read the element tree, not pixels (profile "Tests").
The coding agent does not run `cargo run`, so each check below is for the owner on a screen.

1. Step 1: the menu in the real app, on macOS and on Linux if available.
   It opens at the pointer.
   Choose an item while a refresh runs, on macOS.
   The item does nothing or works, and the app does not crash.
   It looks right in light and in dark.
   On macOS the menu is a native menu.
   Slint's winit backend runs `show_native_popup_menu` (`winitwindowadapter.rs`) under `cfg(muda)`, and the default features turn `muda` on.
   The window tests use the menu that Slint draws.
   So on macOS only the owner proves three things.
   They are the position at the pointer, the look of the row while the menu is open, and the focus after the menu closes.
   The row has no mark while its menu is open, and a selected row keeps its accent or gray fill.
   A right-click on a row whose title is cut: the tooltip of the row can stay beside the open menu.
   Slint's tooltip area does not hide on a press, and the app cannot read that a menu is open.
   This is a check, and not a rule.
   A right-click in an unfocused pane leaves the focus ring where it was.
2. Step 2: Mark Below as Read on a list of a few thousand rows.
   It feels instant, the counts change, and the open article reads as read when it was below.
3. Step 3: Select Feed in Sidebar.
   On macOS the menu is native, so check here that the sidebar takes the keys after the menu closes.
   With the sidebar hidden, it shows with no slide.
   After it, J and K step the sidebar, and the sidebar row has the focus color.
   A collapsed folder and a collapsed source open, and the sidebar scrolls to the row.
   This holds with one source and with two.
   Also with a sidebar of many rows.
4. Step 4: Mark All Read in a feed, from a folder list and from the Starred list.
   The counts change at once, and the list does not jump.
5. Step 5: Open in Browser opens the default browser.
   Copy Article URL, then a paste in another app, gives the stored link.
   Do this on macOS, and on Linux under X11 and Wayland if available.
   The Article menu in the menu bar shows the four items.
   On macOS, the native menu bar updates the two titles with a feed name when another article opens.
   A very long feed name, such as a feed URL, in the menu title.
   The owner chose not to cut it, so this check reads how the menu looks.
6. Step 6: nothing new, only the reports of checks 1 to 5.

## Progress

Create these tasks, one set for each step `s1` to `s6`.
The build, verify and report tasks carry `metadata.stage` and `metadata.step`.

| Task | `metadata.stage` | `metadata.step` |
|---|---|---|
| Build step N | `build` | `sN` |
| Verify step N (gate, owner checks listed) | `verify` | `sN` |
| Report step N | `report` | `sN` |

The review loop creates its own review task, with `metadata.stage` `review`.
The coordinator then sets that task's `metadata.step` with one `TaskUpdate`.
Step 6 has a build task for the documentation agent, and a report task.
Step 6 starts only after the owner reports owner checks 1 to 5.

Parallel strands: none.

- Every step edits `article_list.slint`, `main.slint`, `app.rs`, `ui_test.rs` and the same spec file.
- Step 2 needs the menu of step 1.
- Step 3 needs the menu, and adds the first title with a feed name.
- Step 4 needs the `article-feed-name` property of step 3 for its Article menu title.
- Step 5 needs the groups of steps 2 to 4 to test the whole order.

## Delivery

Each step is one commit, on the branch `feature/article-menu`.
Each step passes the gate: `cargo test --workspace`, then `cargo clippy --workspace --all-targets` with no warnings for r2s2.
Before a push: `cargo build --release -p r2s2`.
Window tests do not work with `--release`, so the release build is only a build.
Nobody runs `cargo run`, reaches a real host, or reads the owner's database.
No step runs `cargo fmt`.
The owner pushes.

The spec move: each step moves the rules it makes true from Planned to Behavior, in its own commit.
It replaces the Behavior lines that the rules name.
The ten rules are, in order:

1. The menu: contents, order, titles, look.
2. The menu acts on its own row.
3. Mark as Unread, Mark as Read, Star and Unstar.
4. Mark Below as Read.
5. Select Feed in Sidebar.
6. Mark All Read in the feed.
7. Open in Browser.
8. Copy Article URL.
9. The Article menu items.
10. The list of Behavior lines that change.

### Step 1: `feat(slint): Add a context menu to the article rows`

- Files: Part 1.
- Tests: the step 1 table.
  Proof 1 comes first.
  If it fails, the step stops, and the coordinator asks the owner.
- Done when, the spec move: rule 3, whole.
  Named exception for rules 1 and 2: one Behavior line.
  It lists the items of the context menu so far, which are two.
  It says the menu acts on its row, and changes no selection, pane or open article.
  Rules 1 and 2 stay Planned.
- Behavior lines: lines 2, 3, 5, 7, 12, 13, 16 and 17 of the table in "The Behavior lines that change".
- `README.md`: a Features line for the context menu.
- Owner check: 1.
- First caller: a right-click on a row runs `toggle-read-of` or `toggle-star-of`.

### Step 2: `feat(slint): Mark the articles below a row as read`

- Files: Part 2.
- Tests: the step 2 table.
  Proof S comes first.
- Done when, the spec move: rule 4, whole.
  The exception line for rule 1 gets Mark Below as Read.
- Behavior lines: lines 1, 2, 5 and 17 of the table.
- Owner check: 2.
- First caller: the context item and the Article menu item run `mark-below-read`.

### Step 3: `feat(slint): Select the feed of an article in the sidebar`

- Files: Part 3.
- Tests: the step 3 table.
  Proofs 2 and 3 come first.
  If proof 2 fails, the fix is in Part 3.
  If proof 3 fails, the step stops and the coordinator asks the owner.
- Done when, the spec move: rule 5, whole.
  The exception line for rule 1 gets Select Feed in Sidebar.
- Behavior lines: lines 1, 2, 5, 8, 9, 10 and 11 of the table.
- Owner check: 3.
- First caller: the menu item runs `select-feed-in-sidebar`.

### Step 4: `feat(slint): Mark all articles of a feed as read from the article menus`

- Files: Part 4.
- Tests: the step 4 table.
- Done when, the spec move: rule 6, whole.
  The exception line for rule 1 gets Mark All Read in the feed.
- Behavior lines: lines 1, 2, 5, 6 and 17 of the table.
- Owner check: 4.
- First caller: the menu items run `mark-feed-read`.

### Step 5: `feat(slint): Open an article in the browser and copy its URL from the menus`

- Files: Part 5.
- Tests: the step 5 table.
  Proof 4 comes first, in the testing backend.
  If it fails, the step stops and the coordinator asks the owner (see "Open questions").
- Done when, the spec move: rules 7, 8, 1, 2, 9 and 10, whole.
  The exception line of steps 1 to 4 goes, and rules 1 and 2 take its place.
  The edits of the 17 lines stay, because the table gives their final words.
- Behavior lines: lines 1, 2, 4, 5, 14 and 15 of the table.
  No Planned rule of the section stays.
  The section `## Planned` goes back to the line "No rule is planned.", as at `0deb335`.
- `README.md`: the Features line names all the items.
- Owner check: 5.
- First caller: the menu items run `open-article-in-browser` and `copy-article-url`.

### Step 6: docs

For the documentation agent.
It starts only after the owner reports owner checks 1 to 5.
Files: `README.md`, `docs/known-gaps.md`, and any page that names the menus.

- `README.md`: check the Features line.
  The Keyboard table does not change, because the new items have no key.
- `docs/known-gaps.md`:
  - The look of the menu is not tested in the real renderer, until owner check 1.
  - The context menu opens by a right-click only.
    The four Article menu items are the keyboard path for the actions that need it.
  - The tooltip of a cut row title can stay beside an open menu, if owner check 1 confirms it.
  - A sync that reloads the list closes an open context menu, or makes its items do nothing in a native menu.
  - The real clipboard copy is checked by hand only (owner check 5).
- `docs/design/` stays as made.
- The milestone table row is not for this step: `docs/plan/` is outside the documentation role's write paths.
  The planning agent or the coordinator changes the row from "Planned" when the milestone lands.

## Risks

- Size.
  Ten rules, five code steps.
  The cheaper design is the menu with the first three rules (steps 1 and 2), which needs no sidebar code and no clipboard.
  The sidebar reveal (step 3) and the clipboard (step 5) are the risky steps.
  The step-back check gives Proceed.
  Each step leaves a working product, and the rules are the owner's decisions.
- Proofs.
  Four proofs are read in the code and not run.
  Proof S: how a separator shows in the test element tree.
  Proof 1: the right press reaches the menu under the `Tooltip`.
  Proof 2: the focus after a popup closes.
  Proof 3: a show with no slide after a toggle.
  Proof 4 is the clipboard in the testing backend.
  It ran in a small separate crate and passed, and step 5 runs it again in the app window.
  Only owner check 5 proves the real clipboard.
  If proof 2 fails, a zero-delay timer fixes it, and the report says so.
- A reload under an open menu.
  A reload of the list resets the rows.
  The menu that Slint draws closes, and a native menu that is still open has items that do nothing.
  Each callback takes an article id and reads `current_articles` when it runs, so an unknown id changes nothing.
  Whether a sync update reaches the app while a native menu is open on macOS is unverified.
  A test pins the menu that Slint draws, and owner check 1 covers the native menu.
  The docs step names it as a known gap.
- Menu state that goes stale.
  `last-unread-row` and the `feed-has-unread` flag are set by `ui_state::refresh`, and by no other function.
  A path that changes a read state or a count and skips `refresh` leaves the menu wrong.
  Part 2 lists the paths that were read at `0deb335`, and the only two without a `refresh` are the folder and source toggles.
  Step 4 gives them one.
  A new path later must call `refresh`, as the profile's `refresh` comment says.
  The tests name each path, and two tests name the two failure cases of the notify.
- The cheaper alternative: a `pure callback` for the enabled state, with a revision argument that each change bumps.
  The plan does not take it.
  A plain property that `refresh` sets is tracked by Slint, so the entries update with no revision.
  A pure callback would also run Rust inside a binding, and a borrow of `AppState` that is still held would panic.
  The choice is made, and it is not open.
- The reload of the sidebar.
  Step 3 reloads the sidebar and must call `cancel-drag()` like the other callers of milestone 6.
  A new caller that forgets it leaves a stale drag state.
  Steps 2 and 4 never reload the sidebar, and a test says so.
- One transaction for a set of ids.
  A 20000 row list marks in one transaction.
  The sync loop writes on its own connection.
  A write that waits more than 5 seconds fails with an error, and the item changes nothing on screen and logs a warning.
- The clipboard helper.
  A hidden `TextInput` is a trick that Slint's docs do not name for this use.
  It works in the testing backend, and the real platform copy is an owner check.
  If a later Slint version gives an app a clipboard call, the helper can go.
  On Linux the helper does not set the primary selection: for a `TextInput`, Slint does that only when the mouse button is released.
- macOS.
  The context menu is native there: `show_native_popup_menu` in `internal/backends/winit/winitwindowadapter.rs` runs under `cfg(muda)`, and the default features turn `muda` on.
  The window tests use the menu that Slint draws.
  On macOS only the owner checks prove the focus after the menu closes, the position and the row look.
  Owner checks 1 and 3 name them.
- The name in the menu.
  The title "Select “<feed>” in Sidebar" holds the feed name, which can be a long URL.
  The owner chose "Do not cut": the title holds the whole name, and owner check 5 reads it on screen.
- Milestones 4, 5 and 6 are built and reviewed, and not merged.
  The owner has not checked their screens, so a look or a rule there can change.
  This plan names functions and elements, and not line numbers, for that reason.
- The plan did not run the app, read the owner's database, reach a host, or build the app with the new code.
  The proof points of steps 1, 3 and 5 are unverified.

## Open questions

One is conditional.

- Proof 4 can fail, or owner check 5 can show that the hidden `TextInput` does not reach the real clipboard.
  Then the owner decides how Copy Article URL reaches the clipboard.
  Option 1: a small clipboard crate such as `arboard`, which the Slint winit backend already uses on macOS.
  It adds a dependency, and the copy no longer goes through Slint's platform.
  Option 2: a Slint change that gives an app a clipboard call.
  The brief rules out a change in the Slint checkout, so this needs a new decision.
  Option 3: drop the item and its rule.
  Recommended: option 1.
  The coding agent does not choose.
