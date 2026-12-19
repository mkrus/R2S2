# Milestone 6: Move a feed to another folder

Spec: `docs/spec/main-window.md`, the 4 **Not built** rules at the end of "Planned".
They are: drag and targets; the move; the selection after a move; Move to Folder.
They sit after the rules of milestones 4 and 5.
Spec commits: `aecda2c` (the rules), `bbda425` (the chosen drag look).
Design: `docs/design/move-feed/README.md`, commit `52d61f3`.
The owner chose design B, a ring around the folder block.
The dragged row dims its icon and title to 70%, and not on a selected row.
The menus are as drawn (its "Chosen" section).
The pointer carries the feed icon during a drag, which the owner chose after a check on the screen.
Issue: [#10](https://github.com/mkrus/R2S2/issues/10).
Decision record: none (the project has none).
Branch: `feature/move-feed`, from `master` once `spec/m6-move-feed`, milestone 4 and milestone 5 are merged into it.
The branch must hold the spec, the design record and this file.

## The request

Move a feed to another folder of its source (issue #10).
The user drags a feed row in the sidebar onto a folder, or picks "Move to Folder" in a menu.
The menu is the way that needs no drag.
The owner's decisions are in the 4 rules and in the "Chosen" section of the design record.
Four answers of the owner sit in the rules.
They are the ring look, the menu order (Remove Feed first), and the dim.
The fourth is a set of design rules: no-drop pointer, no separator, no tooltip during a drag, when the mark ends, and own-sidebar drags only.
The drag text is the feed URL.

## The problem

- No code changes `feeds.folder_id` after the insert.
  A feed stays in the folder that the OPML import gave it.
- Folders come only from OPML import, and the sidebar has no way to regroup feeds.
- The sidebar rows have no `DragArea` or `DropArea`.
- The context menu of a feed row holds "Remove Feed" only, and the Edit menu has no move item.

## Depends on milestones 4 and 5

Both are Planned and not built.
This milestone starts after all their steps are merged into `master`.
It does not run in parallel with them: all three edit `main.slint`, `app.rs` and `ui_test.rs`.

Milestone 5 changes parts that this plan names:

- `SidebarKind.starred`, a Starred row at index 0 of `feed_model`, `selected-starred`, and `Selection::Starred` (m5 step 3).
  The Starred row is not draggable and not a target.
  Every new `match` on `Selection` gets an arm for it (a move changes nothing for it).
  Every row index of the ring counts the Starred row, because the index is the place in `feed_model`.
- `build_feed_items` gets a `starred_unread` parameter, and `ui_state::refresh` sets more window properties (m5 steps 1, 3 and 5).
  This plan adds its fields next to those, and the coding agent reads the code on `master`.
- Tests that index `feed_model` from 0 already shift by one row in m5.
  This plan's tests use the shifted rows.

Milestone 4 changes the article list row and the Article menu.
It does not change the sidebar rows or the Edit menu.
The design record counts the rounded sidebar row among the planned looks, but `feed_list.slint` has it today (`selection`: x 6, height 30, radius 6).
The existing Behavior line "the sidebar has a rounded selected row" stays as it is.

## Scope

All 4 rules, in 4 code steps and a docs step:

- The move, the selection after it, and the Edit item (step 1).
- The context menu item (step 2).
- The drag and the drop, with the target rules (step 3).
- The ring, the tint and the dim (step 4).
- The feed icon at the pointer (after step 4).

## Not in this milestone

- A New Folder action, a folder reorder, a feed reorder, a drag of a folder, or a move across sources.
  The spec says the app has none.
- An undo, a confirmation, a keyboard shortcut for the move, or a picture of the whole row at the pointer.
- A tooltip or a reason for a disabled Move to Folder.
- Auto scroll while a drag runs.
- Screen reader support (AccessKit is off, see `docs/known-gaps.md`).
- A format pass: no step runs `cargo fmt`.
- A change to `docs/design/` (design records stay as made), and no change to the Slint checkout.

## Facts that shape the plan

Read in the code, not run, unless a step says "proof".

- Store.
  `feeds.folder_id` is nullable with `ON DELETE SET NULL`, `feeds.url` is UNIQUE, and `feeds.position` defaults to 0 (`schema.rs`).
  `folders` has `source_id` and `position`, and no parent column.
  No function in `queries.rs` writes `folder_id` after `insert_feed_in_source`.
  That insert uses `ON CONFLICT(url) DO NOTHING`, so an import of a stored URL keeps the old folder.
  `update_feed_meta` takes `FeedMetaUpdate`, which has no folder field, so a sync never writes the folder.
  `get_feeds` orders by `position, id`, and `build_folder_states` keeps that order inside each folder.
  So a moved feed takes its place by the existing order, with no write of `position`.
- No schema change is needed, so there is no `migrate_v5` for this milestone.
- The sidebar.
  "Unfiled" is built in `build_folder_states` with id `UNFILED_FOLDER_ID` (-1), `expanded: true`, and `position: i32::MAX`, only while a feed has no folder.
  Each source has its own "Unfiled" folder, so a folder is named by the pair (source id, folder id).
  `build_feed_items` makes the flat list of source, folder and feed rows.
  A collapsed folder emits its row and no feed rows.
  The row height is 32 pixels, and the list starts 6 pixels below the header.
  A selected row is a 30 pixel rectangle at x 6, with a 2 pixel gap to its neighbor.
  The sidebar is 180 pixels wide at least (`PaneLayout::SIDEBAR_MIN`).
- The chevron save.
  `on_folder_toggled` finds the folder by id and writes `set_folder_expanded`.
  For id -1 the write fails on the foreign key and the code only logs a warning.
  A move to "Unfiled" needs no expand, because the folder is built expanded every time.
- Removal.
  `AppState::remove_feed` calls `reload_sidebar`, then clears the selection, reloads the list with `reload_articles`, or leaves it, by the selection kind.
  `remove_feed_in_window` shows the result.
  `reload_articles` keeps the read articles that the list holds, so the unread filter state stays.
  `folder_gone` is true when the "Unfiled" folder of a source has no row.
  A move follows these paths.
- Counts.
  `reload_sidebar` reads `unread_count_for_feed` for each feed, so every folder and source count is right after it.
  The chevron path calls it too.
- The selected row.
  `selected_row()` finds the row of the selected feed from `feed_model`.
  `window.invoke_show_sidebar_row(row)` scrolls to it (`FeedList::show-row`, `ListView::ensure-row-visible`).
- The Slint checkout (`/Users/Shared/Developer/slint`, branch `feat/styled-text-block-quotes`).
  Its `AGENTS.md` has no rule for `.slint` use from an app.
  `DragArea` has `data`, `enabled`, `allow-move`, `dragging` and `drag-finished`.
  `DropArea` has `can-drop`, `dropped`, `has-drag` and `current-action`.
  A press is forwarded to the children, and the drag starts only after the pointer moves past a threshold.
  So a click reaches a `TouchArea` under a `DragArea`, as the Slint case `dragarea_droparea.slint` shows.
  A left press starts the drag, so a right click opens a context menu.
  The Fluent `ListView` sets `mouse-drag-pan-enabled: false`, so it does not take the drag.
  The core sets the no-drop pointer on every drag move, and only an accepting `DropArea` replaces it (`internal/core/window.rs`).
  A drag whose pointer exits the window ends the in-window drag.
  The core has no Escape handler for a drag, and a native drag ends by the platform.
  The winit backend declines a native drag when the payload is empty, and the core then uses the in-window drag (`internal/core/input.rs`).
  Other backends and the testing backend can use that path too, so Escape in the window must end it.
  `data-transfer` is opaque in Slint code.
  Rust builds it (`slint::DataTransfer`, `set_plain_text`) in a `pure callback`, as `Sel.text-on-accent` is a Rust callback in `common.slint` today.
  A `DragArea` with an empty `data` never starts a drag.
- The testing backend.
  `TestingWindow` has `set_simulate_native_drag`, `simulate_native_drag_move`, `simulate_native_drop` and `mouse_cursor`.
  `ElementHandle::drag` is async.
  The window tests of this repo dispatch raw `WindowEvent`s without an event loop (`ui_test.rs`), and a raw press, move and release should start the in-window drag.
  A test gets it with `i_slint_backend_testing::access_testing_window(window.window(), |w| ...)`, which is public.
  The Slint case `dragarea_droparea.slint` uses it.
- Menus.
  `Menu` can sit in a `Menu`, and has `enabled` (`builtin_elements.rs`).
  `menubar_for.slint` shows a `for` of `MenuItem` in a nested `Menu` of a `MenuBar`.
  A nested `Menu` with a `for` inside a `ContextMenuArea` that sits in a repeater row is not shown by any Slint case.
  Step 1 proves the first, and step 2 proves the second.
- Tests.
  `AppState` tests use `test_state()`, `folder_with_two_feeds`, `second_source`, `two_unfiled_sources` and `saved_keys`.
  Menu tests use `menu_fixture`, `edit_item_runs` and `click_menu_item` in `ui_test.rs`.
  The existing test `the_menu_bar_has_the_file_edit_view_and_article_menus` lists the Edit items, and it changes in step 1.
  The profile says the tests do not read pixels.

## Design, by part

### Part 1: the move, and the Edit item (step 1)

Files: `crates/r2s2-core/src/db/queries.rs`, `crates/r2s2-core/src/db/mod.rs`, `ui/types.slint`, `ui/main.slint`, `src/app.rs`, `src/actions.rs`, `src/ui_state.rs`, `src/ui_test.rs`, `README.md`, `docs/spec/main-window.md`.

- Core: `queries::set_feed_folder(conn, feed_id, folder_id: Option<i64>)`, with a `SqliteStore` wrapper.
  `None` runs `UPDATE feeds SET folder_id = NULL WHERE id = ?`.
  `Some` runs `UPDATE feeds SET folder_id = ?2 WHERE id = ?1 AND source_id = (SELECT source_id FROM folders WHERE id = ?2)`.
  No changed row is an error (unknown feed, unknown folder, or a folder of another source), so the store itself refuses a move across sources.
  It writes no other column.
  The `FeedStore` trait stays as it is: the app calls `SqliteStore` directly, as it does for `mark_read`.
  The error text names the ids and never a URL.
- Types.
  `MoveTarget { id: int, title: string }` in `types.slint`, with id -1 for "Unfiled".
  A helper builds the targets of one source: its folders in `folder_states` order, then "Unfiled" last, always.
  A folder with no feeds is a target, and "Unfiled" is a target also when no row shows it.
  Step 1 uses it for the window model of the Edit menu.
  Step 2 reuses it for the row fields.
- App: `AppState::move_feed(feed_id, target_folder: i64) -> Option<FeedMove>`, where -1 is "Unfiled".
  - It finds the feed and its folder in `source_states`.
    A target in another source, an unknown target, or the folder that already holds the feed returns `Some(FeedMove::Unchanged)`, with no write and no reload.
  - It calls `set_feed_folder`.
    On an error it logs a warning with the ids only, changes nothing on screen, and returns `None`, as the chevron save does.
  - When the target is a real folder and is collapsed, it writes `set_folder_expanded(target, true)`.
    On an error it logs a warning, and the move stays.
    A target "Unfiled" has no expand step.
  - It calls `reload_sidebar`, so every count, the "Unfiled" row, and the order are right.
    A folder other than "Unfiled" that loses its last feed keeps its row, because `get_folders` lists it.
  - It then follows the removal rules, by the selection:
    - `Feed(id)`: the selection stays, and the list does not reload.
      When `id` is the moved feed, the result says to scroll to its row.
    - `Source(_)` and `Starred` (m5), and `None`: no reload.
    - `Folder { source_id, folder_id }`, when the folder is the old or the new folder of the feed: if `folder_gone` is true, `clear_selection` and the result `SelectionCleared`.
      Otherwise `reload_articles`.
      The open article closes (`ArticleClosed`) when it belongs to the moved feed and the selected folder is the old one, because its feed left the row.
    - A folder that is neither: no reload.
  - The saved selection keys stay as they are.
- Window: `callback move-selected-feed(int)` (the Edit item), `in property <[MoveTarget]> move-targets`, `in property <int> move-current-folder: -2`, and `in property <ActionState> move-feed-action`.
  `ui_state::refresh` sets the targets, the current folder and the action from the selected feed, and clears them for any other selection.
  So the submenu always follows the model, also after a rename of a folder or a move.
- `move_feed_in_window(state, window, feed_id, target)`, next to `remove_feed_in_window`.
  It reads the open article id from the window, as that function does.
  On `SelectionCleared` it calls `show_selection`.
  On `ArticleClosed` it clears `selected-article-id` and `article-has-content`.
  It then runs `ui_state::refresh`, and `invoke_show_sidebar_row` for a moved selected feed.
  When `selected_row()` is `None`, because the row hides in a collapsed folder or source, it does not scroll and does not panic.
  The Edit callback moves the selected feed with it.
- Actions: `Actions.move_feed` is `ActionState::when(matches!(selection, Selection::Feed(_)))`, with no reason text.
- The Edit menu (`main.slint`) holds, in order: "Rename Folder…", "Remove Feed", a nested `Menu`, and "Remove Source".
  The nested `Menu` is titled "Move to Folder", with `enabled: root.move-feed-action.enabled`.
  It holds `for t in root.move-targets : MenuItem { title: t.title; enabled: t.id != root.move-current-folder; ... }`.
  There is no separator and no shortcut.
- Proof 1, first: a window test that opens Edit, opens the "Move to Folder" submenu, finds the entries, and clicks one.
  If the nested `for` does not work in the `MenuBar`, the step stops and the coordinator asks the owner.
- `README.md`: the Features list gets a line that a feed can move to another folder, from the Edit menu.

### Part 2: the context menu (step 2)

Files: `ui/feed_list.slint`, `ui/main.slint`, `src/app.rs`, `src/ui_test.rs`, `docs/spec/main-window.md`.

- Types.
  `FeedListItem` gets `folder-id: int` and `move-targets: [MoveTarget]`.
  For a feed row, `folder-id` is its folder, and -1 when it has none.
  For a folder row it is the folder id, and for a source row -2.
  `move-targets` is set on feed rows only.
  `build_feed_items` gives every feed of one source the same `ModelRc`, built once per source with the helper of step 1.
- In the `ContextMenuArea` of a feed row: "Remove Feed", then `Menu { title: "Move to Folder"; for t in item.move-targets : MenuItem { ... } }`.
  Each entry has `enabled: t.id != item.folder-id` and runs `root.move-feed(item.id, t.id)`.
  `FeedList` gets `callback move-feed(int, int)`.
  `main.slint` forwards it to a new window callback `move-feed(int, int)` (feed id, target folder; step 3 uses it too).
  It runs no `click-pane`, so the menu changes no pane, no selection and no open article.
  The menu acts on the row it opened on.
- Proof 2, first: a nested `Menu` with a `for` inside a `ContextMenuArea` in a repeater row opens, shows its entries, and runs the entry with the ids of its own row.
  If it does not work, the step stops and the coordinator asks the owner (see "Open questions").
- The source row and the folder row menus stay as they are.

### Part 3: the drag and the drop (step 3)

Files: `ui/types.slint`, `ui/feed_list.slint`, `ui/main.slint`, `ui/common.slint` or a new `ui/drag.slint` (the global), `src/app.rs`, `src/ui_test.rs`, `README.md`, `docs/spec/main-window.md`.

Order: the proofs, then the build.
Five points are read in the code and not run.

1. A raw left press, a move past the threshold, and a release start the in-window drag.
   The test dispatches them as `WindowEvent`s on a feed row.
   The drag runs `dropped` on a `DropArea` of the same window.
   The first `can-drop` must see `dragged-feed-id >= 0`, because `changed dragging` may not run before it.
   If it does not, the state is set from the `DragArea` press (the feed id and its folder), and the proof runs again.
2. With the `DragArea` in the row, a click still runs `feed-selected` and a right click still opens the context menu, and the row sizes do not change.
3. A test can reach the `TestingWindow`, for `mouse_cursor`, `set_simulate_native_drag` and a drop from a second window.
4. The pointer over a refused row is the no-drop cursor in the testing backend.
5. A key event reaches the window during an in-window drag, so Escape can end it.
   The sidebar may not be the focused pane, and `FeedList` has no key focus in a drag.
   So the Escape `KeyBinding` of the root `scope` takes it (see "State").
   Proof 5 also runs after the article closed while the body text had the keyboard focus.
   The spec says Escape cancels the drag, and a drag must not move the pane focus.
   With no focused item, Escape cannot reach the app.
   So the focus fix before step 3 keeps the window from losing its focus (see "Delivery").
   If Escape does not end the drag, the step stops and the coordinator asks the owner.

If proof 1, 2 or 5 (any case) fails, the step stops and the coordinator asks the owner: no test can then prove the drag.
If proof 3 or 4 fails, the checks they cover become owner checks, and the plan says so in the step report.

Then the build:

- Payload.
  `FeedListItem` gets `url: string` for feed rows (empty for the others).
  A global `DragApi` with `pure callback text-to-transfer(string) -> data-transfer` is connected in Rust (`connect_colors` is the pattern): it builds a `DataTransfer` with `set_plain_text`.
  The row's `DragArea` is `enabled: item.kind == SidebarKind.feed`, `allow-move: true`, `allow-copy` and `allow-link` false, and `data: DragApi.text-to-transfer(item.url)`.
  The text is the full stored URL, unchanged, and the model copy is never logged.
  The `DragArea` wraps the row content inside the `ContextMenuArea`, and the `TouchArea` and the chevron stay inside it.
  The `drag-image` comes in Part 5.
- State.
  `FeedList` has three `out` properties for the dragged row: `dragged-feed-id: -1`, `dragged-source-id` and `dragged-folder-id`.
  Rust cannot write an `out` property, so a function clears them.
  The `DragArea` sets them in `changed dragging`, and clears them in `drag-finished`.
  `FeedList` has `public function cancel-drag()`, as `show-row` is a public function.
  It clears the three properties, and `target-row` is then -1.
  `AppWindow` has a public function `cancel-drag()` that forwards to it, so Rust can call it.
  After it runs the accept test fails, so a release on a folder moves nothing, and the mark ends.
  Escape.
  `main.slint` has two scopes.
  The root `scope` holds the existing `KeyBinding` elements, and it wraps the toolbar, the panes and the splitters.
  `pane-scope` covers the sidebar pane only.
  The Escape `KeyBinding` goes in the root `scope`, next to the existing ones, and its `activated` calls `cancel-drag()`.
  It works when any pane, a toolbar button or a splitter has the focus, because a key the focused item rejects reaches `scope`.
  The app has no Escape binding in `main.slint` today.
  Escape closes a menu or a popup in the core, and the dialogs have their own Escape.
  The binding has `enabled: feed-list.dragged-feed-id >= 0`.
  `KeyBinding` has `keys`, `enabled` and `activated`, and a disabled binding does not take the key, so each Escape behavior of today stays.
  The core sends a key to the focused item and then to its ancestors.
  The root `forward-focus: scope` gives `scope` the focus at start.
  The core clears the focus when the focused item becomes invisible (`window.rs`, the focus visibility tracker).
  With no focused item, `scope` never sees Escape.
  Each item that can hide with the focus hands it back first, and the focus fix adds the body text.
  The proof 5 case for a closed article covers this.
  Sidebar reloads.
  `reload_sidebar` has no window handle and runs from many places, so it does not call `cancel-drag()`.
  Each window-level function that reloads the sidebar calls it, after the reload: `move_feed_in_window`, `remove_feed_in_window`, `remove_source_in_window`, the Mark All Read connection (`connect_mark_all_read`), the folder and source toggle callbacks, the rename and Add Feed callbacks, and the OPML import.
  The coding agent finds the others by searching the window-level code for `reload_sidebar`.
  The `dropped` handler clears them before it calls Rust, because the move rebuilds the rows, and the rebuild destroys the `DragArea` before `drag-finished` can reach it.
  The app never reads the dropped text.
  The accept test has two parts: `dragged-feed-id >= 0`, and the transfer holds the private mark of the app.
  `text-to-transfer` sets the mark with `set_user_data`, and a pure callback of `DragApi` reads it from `event.data`.
  The core restores the mark when a native drag comes back to the window, and a transfer from another app has none.
  So a drop from another app is refused, also when its text is a feed URL.
- A scroll during a drag.
  The list drops a row that scrolls out of view, and its `DragArea` with it.
  Then `drag-finished` does not run, and the three properties keep their values after a release outside a target.
  The drag goes on during a scroll, as the spec says, so a scroll does not call `cancel-drag()`.
  A press of the left button on a row while `dragged-feed-id >= 0` calls `cancel-drag()`, because that button is down during a real drag.
  The hover is no proof that the drag is over: a wheel event gives a row the hover during a drag.
  Until that press, the next drag or Escape, no tooltip shows.
- Targets.
  One `DropArea` is a sibling over the `ListView`, in the same rectangle, below the header.
  A `DropArea` on each row would be destroyed inside its own `dropped` call when the sidebar rebuilds, so one area covers the list.
  `can-drop(event)` finds the row from `event.position.y`, the 6 pixel top padding, `list.viewport-y` and the 32 pixel pitch, reads `items[row]`, and answers `DragAction.move` for a target and `DragAction.none` otherwise.
  A row is a target when it is a folder or a feed row, `source-id` equals the dragged source, and `folder-id` differs from the dragged folder.
  A feed row counts as its folder.
  A source row, the Starred row and a row of another source are refused.
  `dropped` runs `root.feed-moved(dragged-feed-id, items[row].folder-id)`, and returns `DragAction.move`.
  A refused row shows the system no-drop pointer, which is not an app mark.
- Window: the public function `cancel-drag()` of the window, as above.
  `FeedList.feed-moved(int, int)` runs the window callback `move-feed` from step 2, with no `click-pane`.
  So a drag does not select, does not close the article, and does not move the pane focus.
  A drop on a collapsed folder expands it through `move_feed` of step 1.
  The sidebar does not scroll by itself.
- No tooltip: `if title.preferred-width > title.width && root.dragged-feed-id < 0 : Tooltip`.
- `README.md`: the line of step 1 also says that a feed row can be dragged.

### Part 4: the ring, the tint and the dim (step 4)

Files: `ui/types.slint`, `ui/feed_list.slint`, `ui/site_icon.slint`, `ui/main.slint`, `src/app.rs`, `src/ui_test.rs`, `docs/spec/main-window.md`.
`site_icon.slint` gets a `@testable` opacity.
`main.slint` exports `Palette`, because the testing backend has no call that sets the color scheme.

- Block data.
  `FeedListItem` gets `block-start: int` and `block-len: int`.
  For a folder row and for each of its feed rows, `block-start` is the index of the folder row in the flat list.
  `block-len` is 1 plus the number of feed rows that follow the folder row.
  A collapsed folder and a folder with no feeds have `block-len` 1.
  "Unfiled" counts all its feeds, because it is always expanded.
  `build_feed_items` sets both while it pushes rows, with the Starred row of m5 counted in the index.
- The mark.
  `can-drop` stores the y of the pointer in the area, and `FeedList` computes `target-row` from it.
  It is `row-at` of that y while `drop-area.has-drag` is true and `accepts` takes the row, else -1.
  So a scroll from the keyboard or the app moves the mark to the block under a still pointer, which a release uses.
  The `DropArea` sets `has-drag` false when the pointer leaves, and `can-drop` does not run then.
  `accepts` is false after `cancel-drag()`, so Escape and a sidebar reload end the mark too.
  Both sit in a `clip: true` container that covers exactly the list area, before the `ListView` in the tree.
  So they are under the rows, they follow `list.content-y`, and they never draw over the header or past the pane bottom.
  The geometry is that of `common.slint` in the design record (B).
  It is: x 2, width pane width minus 4, y first row top minus 1, height `block-len` times 32 plus 2.
  The radius is 9, and the border is 2 in `Palette.accent-background`.
  The tint is `Palette.accent-background` at 10%, inside the ring.
  The ring is the same wherever the pointer is in the block.
  The mark is declared with `@testable` values, so the window tests read its rectangle.
- The dim.
  The icon and the title of the dragged feed row get `opacity: 0.7` while the row's own `DragArea` is `dragging`, `item.id == root.dragged-feed-id` and `!row.is-selected`.
  The `dragging` test keeps a row from a lasting dim, when a scroll hid the row and the drag then ended outside a target.
  Folder ids and feed ids come from separate tables, so a folder can have the id of the dragged feed.
  Only a feed row's `DragArea` is enabled, so `dragging` keeps such a folder row from the dim.
  The count keeps its opacity.
  A selected row, with the accent or the gray fill, keeps its look.
  The accessible label, description and state do not change.
- The dragged row is not a target, so the ring never covers the dragged row's own folder.

### Part 5: the feed icon at the pointer (after step 4)

Files: `ui/common.slint`, `ui/feed_list.slint`, `src/app.rs`, `crates/r2s2-core/src/feed/icon.rs`, `docs/spec/main-window.md`.

The rule, which replaces "There is no drag image." in Behavior:

> While a drag runs, the pointer carries the icon of the dragged feed, 12 pixels below and to the right of it.
> The longest side of the icon is 32 pixels, and the icon keeps its aspect.
> A feed with no icon shows the feed glyph on a solid tile, in the colors of a plain sidebar row.
> The icon goes away when the drag ends, also on Escape.

Facts, read in the source and not run:

- `DragArea.drag-image` is an `image`.
  A native drag reads it once, before `dragging` is true (`offer_native_drag` in `internal/core/input.rs`).
  A drag inside the window reads it again on each pointer move (`drag_image_at_pointer` in `internal/core/window.rs`).
- `drag-image-offset-x` and `-y` name the point of the image that is under the pointer.
  So -12 puts the image 12 pixels right of or below it.
- On macOS, winit draws one image pixel as one point, with no scale factor.
  So the image must have the size that it shows at, and a Retina screen shows it a little soft.
- A stored icon has sides of up to 128 pixels, so it needs a scale to 32.
- `Image::to_rgba8` gives the pixels of a decoded PNG.

The build:

- `DragApi` gets a pure callback that takes `has-icon`, the icon, a tile color and a glyph color, and returns an image.
  Rust implements it in `connect_drag`.
- With an icon, the image is the icon scaled to fit 32 by 32, up or down, with its aspect kept.
  The scale is `fit` in `feed/icon.rs`, which runs on premultiplied colors and takes the side as a parameter.
  The app reaches it through `fit_rgba`, a public function of the core crate.
  The icon is drawn as the site gives it, with no tile, as in the row.
- With no icon, or with an icon that gives no pixels, the image is a 32 pixel tile with a radius of 8 and an 18 pixel glyph in the center.
  These are the proportions of `SiteIcon`.
  The tile is `Sel.unfocused`, which is opaque, and the glyph is `Sel.secondary`.
  The glyph comes from `ui/icons/lucide/rss.svg`, with no copy of its paths.
- The image is empty while the row's `DragArea` is `dragging` and `dragged-feed-id` is not the id of the row.
  `cancel-drag()` ends only the state of the app, and the toolkit's drag inside the window goes on until the release.
  Without this test, the icon would stay at the pointer after Escape.
- The dim and the mark do not change.

## Schema

No change.
No migration.
`feeds.folder_id` exists, and the move writes only that column.
A move to a folder never changes `position`, so the order in the new folder is by the existing `position, id`.
No new saved key, and no change to the saved state.

## API

No public API, no new setting and no new environment variable.
No runbook changes, and the project has no runbooks.
New core item, inside the workspace: `SqliteStore::set_feed_folder`.
`UiUpdate` and `SyncCommand` do not change, and no sync code is touched.
New window items:

- `MoveTarget`, and the `FeedListItem` fields `folder-id`, `move-targets`, `url`, `block-start` and `block-len`.
- `move-feed(int, int)` (step 2), `move-selected-feed(int)`, `move-targets`, `move-current-folder`, `move-feed-action`.
- The `DragApi` global, and `FeedList.dragged-feed-id`, `dragged-source-id`, `dragged-folder-id` and `cancel-drag()`.
- The window function `cancel-drag()`, and the Escape binding of the root `scope`.

## Privacy

The drag carries the full stored URL of the feed as text.
A private feed URL can hold a token in its query string.
The URL leaves the window only when the user drags the row out of the window onto an app that takes text.
The owner chose this text.
The row model holds the URL while the sidebar runs, and no log line, no test name and no error message holds it.
The warning of a failed move names ids only.
No step reads the owner's database, and no test uses it.
No network use changes.

## Planning flags (profile)

- Schema change: none, and no `migrate_v5`.
- Slint version change: none.
  `DragArea`, `DropArea`, `data-transfer` and a nested `Menu` are in the checkout that `[patch.crates-io]` names, read in its source and not built.
  The first build of step 3 shows whether the app crate compiles them.
- New tokio API: none.
- New saved key: none.
- A write-path exception.
  The profile gives `README.md` and `docs/` outside `docs/spec/` to the documentation role.
  Steps 1 and 3 edit `README.md`, as milestones 2 to 5 did, because `AGENTS.md` says "Docs follow code".
  The brief for the coding agent must say so.
- A second exception: a rule that two steps make true.
  The "Move to Folder" rule: the Edit item in step 1, the context menu in step 2.
  The "move" and "selection" rules: the menu in step 1, "by a drop" in step 3.
  The "drag and targets" rule: the drag in step 3, the mark and the dim in step 4.
  The earlier step adds a Behavior line for the part it makes true, and the last step replaces it with the rule.
  These lines come from no whole Planned rule, so they are a named exception to the Coding write path.
  The coordinator names them in the step brief.
- An owner step: none.
  No file is fetched.

## Tests that must exist

Each test lives in the `#[cfg(test)]` module of its file.
Window tests are in `crates/r2s2-slint/src/ui_test.rs`, and tests that need `AppState` are in `src/app.rs`.
Store tests are in `crates/r2s2-core/src/db/queries.rs` and use `open_in_memory`.
"Fails when" names the change that makes the test fail.
The coding agent runs each new test against the old code, or against that change, and sees it fail.
A test of a line that is true today fails against a small change that breaks the code.
Those lines are the import and the sync rows of step 1.
An example of the change is an insert that updates `folder_id` on a conflict.
Tests that use sources name two sources, so they cover a sidebar with source headers and one without.

### Step 1: the move and the Edit item

| Test | Fails when |
|---|---|
| `set_feed_folder_moves_a_feed_into_a_folder_and_out_to_none` (core) | a value does not store |
| `set_feed_folder_writes_no_other_column` (url, title, position, source, articles, read flags stay) | the update touches another column |
| `set_feed_folder_refuses_a_folder_of_another_source_and_changes_nothing` (core) | the source check is missing |
| `set_feed_folder_with_an_unknown_feed_or_folder_is_an_error_and_changes_nothing` (core) | an unknown id passes |
| `an_import_of_a_stored_url_does_not_undo_a_move` (core, `insert_feed_in_source` with the old folder) | the insert updates the folder on a conflict |
| `a_feed_meta_update_from_a_sync_keeps_the_folder` (core) | the sync writes `folder_id` |
| `a_moved_feed_sits_by_position_then_id_among_the_feeds_of_its_new_folder` (core, ids 3, 5, 7) | the order is by time of the move |
| `the_move_is_kept_after_the_sidebar_is_built_again_from_the_store` | the move is only in memory |
| `a_move_to_a_folder_moves_the_feed_row_and_changes_the_folder_and_source_counts_at_once` | a count waits for a reload |
| `a_move_to_unfiled_sets_none_and_shows_the_unfiled_row` | the row stays hidden |
| `the_unfiled_row_disappears_when_its_last_feed_moves_out` | the row stays |
| `a_folder_that_loses_its_last_feed_keeps_its_row` | the row goes |
| `a_move_to_a_collapsed_folder_expands_it_and_saves_the_state` | the folder stays collapsed, or the state is not stored |
| `a_move_to_unfiled_writes_no_expand_state_and_logs_no_warning` | the code writes id -1 |
| `a_move_to_the_folder_that_already_holds_the_feed_or_to_a_folder_of_another_source_changes_nothing_and_does_not_reload` | a refused move reloads |
| `a_failed_store_write_changes_nothing_on_screen` (an id that the store refuses) | the rows change |
| `a_selected_feed_that_moves_stays_selected_and_its_list_is_not_reloaded` (an article that the store holds and the list does not is still missing) | the list reloads |
| `the_edit_item_on_a_selected_feed_whose_row_hides_in_a_collapsed_folder_or_source_does_not_panic_and_does_not_scroll` | the code unwraps `selected_row()` |
| `a_selected_feed_that_moves_is_scrolled_into_view` (a sidebar of many rows, `viewport-y` read) | the scroll call is missing |
| `a_selected_feed_that_moves_into_a_collapsed_folder_is_visible_in_the_expanded_folder` | the row is hidden |
| `a_selected_source_does_not_reload_its_list_for_a_move_inside_it_and_its_counts_change` | the list reloads |
| `the_starred_selection_does_not_reload_and_the_starred_list_stays` (m5) | a reload runs |
| `a_selected_folder_reloads_its_list_when_a_feed_moves_into_it_or_out_of_it_and_not_for_another_folder` | a case differs |
| `the_unread_filter_state_stays_through_a_move_and_a_feed_that_moves_out_takes_its_kept_read_rows_with_it` | the filter resets, or a kept row stays |
| `a_feed_that_moves_in_adds_only_its_unread_articles_under_the_unread_filter` | read rows show |
| `the_open_article_stays_open_unless_its_feed_left_the_selected_row` (feed, source and folder selections) | the article closes too often or too rarely |
| `the_selected_unfiled_folder_that_loses_its_last_feed_clears_the_selection_and_closes_the_article` (window props too) | the selection stays |
| `a_move_changes_no_saved_selection_key` | a key is written |
| `a_move_does_not_change_the_sidebar_total_unread_count` | the total drifts |
| `a_move_of_an_unselected_feed_changes_no_selection_and_no_open_article` | the move selects |
| `the_move_to_folder_action_is_enabled_only_for_a_selected_feed` (`actions.rs`; folder, unfiled, source, starred, none) | another selection enables it |
| `the_edit_menu_lists_rename_folder_remove_feed_move_to_folder_remove_source` (the existing menu test, updated) | the order differs |
| `the_move_to_folder_item_is_disabled_unless_a_feed_is_selected_and_shows_no_reason` | it enables, or a reason shows |
| `the_submenu_lists_the_folders_of_the_source_in_sidebar_order_then_unfiled_last_with_no_separator` | the order or a separator differs |
| `the_submenu_always_lists_unfiled_also_when_the_sidebar_shows_no_unfiled_row` | the entry is missing |
| `the_current_folder_is_listed_and_disabled_and_a_feed_in_no_folder_shows_unfiled_disabled` | the entry is enabled or missing |
| `two_folders_with_one_name_are_both_listed_in_sidebar_order` | one entry is dropped |
| `the_submenu_lists_no_folder_of_another_source` (two sources) | a foreign folder shows |
| `choosing_an_entry_moves_the_selected_feed_with_the_rules_of_a_move` (a folder, a collapsed folder, unfiled) | the callback ids are wrong |
| `the_submenu_follows_a_rename_of_a_folder_and_a_move` | the model is stale |
| `the_nested_submenu_opens_in_the_menu_bar_and_a_click_on_an_entry_runs_it` (proof 1) | the nested `for` does not work |

### Step 2: the context menu

| Test | Fails when |
|---|---|
| `the_nested_submenu_opens_in_the_context_menu_of_a_feed_row_and_an_entry_runs_with_the_ids_of_its_row` (proof 2) | the nested `for` does not work in a repeater row |
| `the_context_menu_of_a_feed_row_holds_remove_feed_then_move_to_folder` | the order differs |
| `the_menu_of_a_folder_row_and_of_a_source_row_are_as_they_were` | a menu changed |
| `the_context_menu_moves_the_row_it_opened_on_and_not_the_selected_feed` | the menu acts on the selection |
| `the_context_menu_changes_no_selection_no_pane_and_no_open_article` | a click path runs |
| `the_context_menu_lists_the_targets_of_the_source_of_its_row` (two sources) | the list is of another source |
| `the_context_menu_lists_unfiled_last_and_disables_the_current_folder` | an entry is wrong |
| `a_click_on_the_disabled_entry_moves_nothing` | the disabled entry runs |
| `the_context_menu_move_follows_the_rules_of_step_1` (the same cases through the menu) | the paths differ |

### Step 3: the drag and the drop

The order is: the proofs, then the rest.

| Test | Fails when |
|---|---|
| `a_left_press_a_move_past_the_threshold_and_a_release_drag_a_feed_row_onto_a_folder_row_and_run_the_drop` (proof 1) | no drag starts |
| `a_click_on_a_feed_row_still_selects_it_and_a_right_click_still_opens_its_menu_and_the_row_sizes_are_as_before` (proof 2) | the `DragArea` takes the click or the layout |
| `the_first_can_drop_sees_the_dragged_feed_id_set` (proof 1) | the state is set too late |
| `escape_during_an_in_window_drag_ends_it_and_a_release_on_a_folder_moves_nothing_and_the_mark_ends` (proof 5; run with the list focused, with the sidebar not the focused pane, and after the article closed while the body text had the focus) | no Escape handler, or the state stays |
| `escape_with_no_drag_running_keeps_today_s_behavior` (an open menu still closes, and nothing else changes) | the binding takes the key with no drag |
| `a_test_can_reach_the_testing_window_with_access_testing_window_for_the_cursor_and_a_native_drag` (proof 3) | the handle is not reachable |
| `the_row_under_the_pointer_is_right_at_a_scroll_offset_that_is_not_a_multiple_of_32` | the padding or `viewport-y` is not in the mapping |
| `a_sidebar_reload_in_the_middle_of_a_drag_leaves_no_drag_state_and_a_release_moves_nothing` (one case for each caller named in "State": the Mark All Read key, a folder toggle, a source toggle, a feed removal, a source removal, a rename, Add Feed and an OPML import; the move path is covered by `a_drop_that_rebuilds_the_sidebar_runs_without_a_panic_and_leaves_no_drag_state`) | a path misses `cancel-drag()` and the state is stale |
| `the_pointer_over_a_refused_row_is_the_no_drop_cursor` (proof 4, or owner check 3) | the cursor is not read |
| `only_a_feed_row_starts_a_drag` (source, folder, unfiled, Starred m5) | another row drags |
| `a_folder_other_than_unfiled_is_a_target` | the folder refuses |
| `the_unfiled_folder_of_the_same_source_is_a_target_while_its_row_shows` | the folder refuses |
| `a_feed_row_inside_a_folder_counts_as_that_folder_and_so_does_a_feed_row_in_unfiled` | a feed row refuses |
| `the_folder_that_holds_the_feed_its_feed_rows_and_the_dragged_row_are_not_targets` | one accepts |
| `a_feed_in_no_folder_has_unfiled_and_its_feed_rows_as_its_own_folder_so_they_are_not_targets` | unfiled accepts |
| `a_source_row_the_starred_row_and_a_folder_of_another_source_are_not_targets` | one accepts |
| `a_drop_on_a_refused_row_or_outside_a_target_changes_nothing` (store and rows) | a move runs |
| `the_drag_allows_move_only` | copy or link is allowed |
| `the_drag_text_is_the_full_stored_url_with_its_query_string` | the text is cut or changed |
| `a_drop_from_another_app_is_refused_also_when_its_text_is_a_feed_url` (second window, or the accept test if proof 3 fails) | the drop is accepted |
| `the_app_uses_the_feed_of_the_sidebar_drag_and_not_the_dropped_text` | the text picks the feed |
| `a_drop_on_a_folder_moves_the_feed_with_the_rules_of_a_move` (the cases of step 1, through the drop) | the paths differ |
| `a_drop_on_a_collapsed_folder_moves_the_feed_and_expands_the_folder` | the folder stays collapsed |
| `a_drop_that_rebuilds_the_sidebar_runs_without_a_panic_and_leaves_no_drag_state` | the state stays, or a borrow fails |
| `the_drag_state_clears_on_a_drop_a_release_outside_and_a_pointer_exit` | the state stays |
| `a_drag_goes_on_after_a_scroll_that_hides_the_dragged_row_and_a_drop_on_a_folder_moves_the_feed` (also with the row still in view) | the scroll ends the drag |
| `after_a_scroll_that_hides_the_dragged_row_and_a_release_outside_a_foreign_drop_is_refused` (a feed URL as its text) | the accept test reads the state only |
| `after_a_scroll_that_hides_the_dragged_row_and_a_release_outside_the_next_press_on_a_row_clears_the_drag_state` | the state stays, and no tooltip shows |
| `a_drag_does_not_select_the_row_close_the_article_or_move_the_pane_focus` | a click path runs |
| `no_tooltip_shows_while_a_drag_runs_and_it_shows_again_after_it` (a cut title) | the tooltip shows during the drag |
| `the_sidebar_does_not_scroll_while_a_drag_runs_to_the_edge` (a guard: no step adds a scroll, so it fails only if a later change does) | the list scrolls |
| `the_drag_of_a_feed_that_is_selected_keeps_it_selected` | the selection changes |

### Step 4: the ring, the tint and the dim

| Test | Fails when |
|---|---|
| `the_ring_is_x_2_width_pane_minus_4_y_first_row_minus_1_height_rows_times_32_plus_2_radius_9_border_2` | a value differs |
| `the_ring_covers_the_folder_row_and_its_feed_rows_while_the_folder_is_expanded` | the block range is wrong |
| `a_collapsed_folder_and_a_folder_with_no_feeds_mark_one_row` | the ring is taller |
| `the_unfiled_folder_marks_its_row_and_its_feeds` | the ring is short |
| `the_ring_is_the_same_over_the_folder_row_and_over_each_of_its_feed_rows` | the ring follows the pointer row |
| `the_ring_counts_the_starred_row_in_its_row_index` (m5) | the ring is one row off |
| `the_ring_is_right_with_one_source_and_with_two` | the indent or the index differs |
| `the_ring_follows_the_scroll_of_the_list` | the ring stays still |
| `with_the_folder_row_above_the_top_the_visible_part_of_the_ring_and_the_tint_stays_inside_the_list` | the mark has no clip and draws over the header |
| `the_mark_ends_when_the_pointer_leaves_the_area_with_no_can_drop_call` | the ring waits for a drag move |
| `the_ring_and_the_tint_are_under_the_rows` | the tint covers a text |
| `the_ring_is_the_accent_and_the_tint_is_10_percent_accent_in_light_and_in_dark` | a color differs |
| `the_text_of_a_row_on_the_tint_is_4_5_to_1_in_light_and_in_dark` | a contrast falls |
| `a_refused_target_shows_no_ring_and_no_tint` | a mark shows |
| `the_mark_ends_when_the_pointer_leaves_the_sidebar_reaches_a_refused_row_on_a_drop_and_on_a_release_outside` | a mark stays |
| `the_mark_changes_no_selection_fill_and_no_row_color` | the mark recolors a row |
| `the_dragged_feed_row_shows_its_icon_and_title_at_70_percent_and_its_count_unchanged` | the opacity differs |
| `a_folder_row_and_a_feed_row_with_the_same_id_dim_only_the_feed_row` | `dragging` is not in the condition |
| `a_selected_dragged_row_is_not_dimmed_with_the_accent_or_the_gray_selection` | the dim shows |
| `no_other_row_is_dimmed_and_the_dragged_row_is_back_after_a_drop_a_release_outside_and_a_pointer_exit` | a dim stays |
| `the_dim_changes_no_accessible_label_description_or_state` | an accessible value changes |

### After step 4: the feed icon at the pointer

`the_drag_image_stays_unset` and the words "and sets no image" in a second test name go, because the owner changed the rule.
The tests below replace them.

| Test | Fails when |
|---|---|
| `a_dragged_feed_with_an_icon_carries_it_with_its_longest_side_at_32_pixels` (a 128 pixel icon, a 16 pixel icon, and one that is not square) | the stored size is used, or the aspect changes |
| `a_dragged_feed_with_no_icon_carries_the_glyph_on_an_opaque_tile_in_light_and_in_dark` (the tile pixels and the glyph pixels) | there is no image, the tile is transparent, or a color ignores the theme |
| `an_icon_that_gives_no_pixels_falls_back_to_the_glyph_tile` | the image is empty |
| `the_icon_sits_12_pixels_below_and_to_the_right_of_the_pointer` | an offset or its sign differs |
| `escape_and_a_sidebar_reload_remove_the_icon_of_a_drag_inside_the_window` | the icon stays until the release |
| `a_new_icon_of_the_feed_shows_at_the_next_drag` | the image is stale |
| `fitting_to_32_leaves_no_dark_rim_at_a_transparent_edge` in `feed/icon.rs` | the scale runs on straight colors |

### Checks that only the owner can do

The window tests read the element tree and the cursor, not pixels (profile "Tests").
The coding agent does not run `cargo run`, so each check below is for the owner on a screen.

1. Step 1: the Edit menu in the real app.
   The submenu placement, the faint disabled entry, a move into a collapsed folder, and a long sidebar where the moved selected row scrolls into view.
   On macOS, the native menu bar shows the submenu.
   It shows the new folder list after a move and after a rename of a folder, because no window test uses the native menu.
2. Step 2: the context menu of a feed row with its submenu, on macOS and on Linux if available.
3. Step 3: the native drag.
   The drag starts after a small move, and a click still selects.
   A drop on a folder moves the feed.
   Escape during a native drag cancels, and nothing changes (no test reaches the native cancel).
   Click in the body text, then remove that article's feed from the Edit menu: J still steps.
   A release outside a target cancels.
   The system no-drop pointer shows over refused rows, the article pane and the toolbar.
   The feed icon follows the pointer, inside and outside the window, in light and in dark.
   Check a feed with an icon and a feed with the glyph.
   The icon hides neither the pointer nor the target, and it is sharp enough.
   Report what the icon does after a refused drop and after Escape.
   A drop into a text editor gives the feed URL.
   A text dragged from another app onto the sidebar is refused, also when it is a feed URL.
   The sidebar does not scroll during the drag, and a drag changes no selection and no pane focus.
4. Step 4: the ring B and the 70% dim together, which no render shows.
   Light and dark, over a folder row, a feed row, a collapsed folder, "Unfiled", and a tall folder with the overlay scrollbar.
   The sidebar at 180 pixels, and with two sources.
   The ring where it touches a selected row, on the accent and on the gray.
   The dimmed icon and title on a plain row, and no dim on a selected row.
   A wheel or trackpad scroll during the drag, then a small pointer move: the ring is on the folder under the pointer.
   Report also whether the ring shows before that move.
   In an in-window drag it does not, and no test shows what a native drag does.
   A release right after the scroll moves the feed to the folder under the pointer.
   The ring follows the scroll of the list.
   With the folder row scrolled above the top, the ring does not draw over the "Feeds" header, and a tall block does not draw past the pane bottom.
5. Step 5: nothing new, only the reports of checks 1 to 4.

## Progress

Create these tasks, one set for each step `s1` to `s5`.
The focus fix before step 3 has one build task and its review task, with `metadata.step` `s3`.
The feed icon at the pointer has a build, a review and a verify task, with `metadata.step` `s4`.
The build, verify and report tasks carry `metadata.stage` and `metadata.step`.

| Task | `metadata.stage` | `metadata.step` |
|---|---|---|
| Build step N | `build` | `sN` |
| Verify step N (gate, owner checks listed) | `verify` | `sN` |
| Report step N | `report` | `sN` |

The review loop creates its own review task, with `metadata.stage` `review`.
The coordinator then sets that task's `metadata.step` with one `TaskUpdate`.
Step 5 has a build task for the documentation agent, and a report task.
Step 5 starts only after the owner reports owner checks 1 to 4.

Parallel strands: none.

- Every step edits `app.rs`, `ui_test.rs`, `feed_list.slint` or `main.slint`, and the same spec file.
- Step 2 needs the callback and the targets of step 1.
- Step 3 needs the move of step 1, and the `move-feed` callback of step 2.
- Step 4 needs the drag of step 3.

## Delivery

Each step is one commit, on the branch `feature/move-feed`.
Each step passes the gate: `cargo test --workspace`, then `cargo clippy --workspace --all-targets` with no warnings for r2s2.
Before a push: `cargo build --release -p r2s2`.
Window tests do not work with `--release`, so the release build is only a build.
Nobody runs `cargo run`, reaches a real host, or reads the owner's database.
No step runs `cargo fmt`.
The owner pushes.

The spec move: each step moves the rules it makes true from Planned to Behavior, in its own commit.
It replaces the Behavior lines that the rules name.
The four rules are, in order:

1. Drag and targets.
2. The move.
3. The selection after a move.
4. Move to Folder.

### Step 1: `feat(slint): Move a feed to another folder from the Edit menu`

- Files: Part 1.
- Tests: the step 1 table.
  Proof 1 comes first.
  If it fails, the step stops, and the coordinator asks the owner.
- Done when, the spec move: rules 2 and 3.
  Named exception: rule 2 says "by a drop and by the Move to Folder menu".
  The Behavior line says "by the Move to Folder menu" until step 3 adds the drop.
  Rule 4 stays Planned.
  A Behavior line says that the Edit menu has the item, and the Menu bar, Actions and Toolbar lines that rule 4 names are rewritten for the Edit item.
  Step 2 adds the context menu.
- Two Behavior lines that are true today get tests only: an import does not undo a move, and a sync keeps the folder.
- `README.md`: a Features line for the move from the Edit menu.
- Owner check: 1.
- First caller: the Edit item runs `move-selected-feed`, which `app.rs` connects in this step.

### Step 2: `feat(slint): Add Move to Folder to the context menu of a feed row`

- Files: Part 2.
- Tests: the step 2 table.
  Proof 2 comes first.
  If it fails, the step stops, and the coordinator asks the owner.
- Done when, the spec move: rule 4, whole.
  It rewrites the Sidebar and Toolbar lines it names, and replaces the Behavior line of step 1.
- Owner check: 2.
- First caller: the context menu entry runs `move-feed`.

### Before step 3: `fix(slint): Give the keyboard focus back when the article closes`

The owner chose this fix when proof 5 failed with no focused item.

- The rule, in the Article view lines of the spec:
  "When the article closes while the text has the keyboard focus, the focus goes back to the key scope."
- Files: `main.slint`, `toolbar.slint`, `article_list.slint`, `src/ui_test.rs`, `src/app.rs`, `docs/spec/main-window.md`.
- `StyledText` has no focus property.
  So the window hands the focus back when the article closes and no pane, splitter or button has it.
  The toolbar and the list header each tell the window that one of their buttons has the focus (`any-focused`).
- Tests, next to the step 3 table:
  - J works after the article closes with the body text focused, through a feed removal, a feed move, a cleared selection and the context menu.
  - The pane scope, a splitter or a button that has the focus keeps it when the article closes.
- Owner check: 3 also covers J after the article closes this way.

### Step 3: `feat(slint): Drag a feed row onto a folder to move it`

- Files: Part 3.
- Tests: the step 3 table.
  The proofs come first.
  The step stops if proof 1, 2 or 5 fails.
  If proof 3 or 4 fails, the report says which checks became owner checks.
- Done when, the spec move: rule 1 stays Planned.
  Named exception: Behavior lines for the drag, the targets, the payload, the refusal of a foreign drop, the no tooltip, and the no side effects.
  Rule 2 gets back the words "by a drop".
- `README.md`: the Features line also names the drag.
- Owner check: 3.
- First caller: a drop runs `feed-moved`, and so `move-feed`.

### Step 4: `feat(slint): Mark the drop target and dim the dragged feed row`

- Files: Part 4.
- Tests: the step 4 table.
- Done when, the spec move: rule 1, whole.
  The Behavior lines of step 3 go, and the rule takes their place.
- Owner check: 4.
- First caller: the same drag.

### After step 4: `feat(slint): Show the feed icon at the pointer during a drag`

The owner asked for it after a check on the screen: the dim alone is hard to see, and a selected row has none.

- Files: Part 5.
- Tests: the table "After step 4".
- Done when, the spec: the rule of Part 5 replaces the line "There is no drag image." in Behavior.
- Owner check: 3.
- First caller: the `DragArea` of a feed row.

### Step 5: docs

For the documentation agent.
It starts only after the owner reports owner checks 1 to 4.
Files: `README.md`, `docs/known-gaps.md`, and any page that names the menus or the sidebar.

- `README.md`: check the Features line.
  The Keyboard table does not change, because the move has no key.
- `docs/known-gaps.md`:
  - The look of the ring, the tint and the dim is not tested in the real renderer, until the owner checks 4.
  - No test covers the native drag of macOS: its Escape cancel, its pointer shapes and the look of the icon at the pointer (owner check 3).
  - On a Retina screen the icon at the pointer is a little soft, because the toolkit gives macOS no scale for it.
  - In a drag inside the window, the icon goes away when a scroll hides the dragged row.
  - The drag has no keyboard path in the drag itself, and the Move to Folder menu is the other way.
  - The drag text is the feed URL, and a private URL with a token leaves the window if the user drops the row on another app.
  - Two folders of one name look alike in the Move to Folder menu.
  - When a scroll hides the dragged row and the drag then ends outside a target, no cut-title tooltip shows until the next click on a sidebar row.
    When the row comes back into view during the same drag, it is not dimmed.
  - In an in-window drag, a wheel scroll ends the mark until the next pointer move, and a release still drops on the folder under the pointer.
- `docs/design/` stays as made.
- The milestone table row is not for this step: `docs/plan/` is outside the documentation role's write paths.
  The planning agent or the coordinator changes the row from "Planned" when the milestone lands.

## Risks

- Size.
  Four rules, four code steps.
  The menu alone (steps 1 and 2) is the cheaper design, and it needs no `DragArea`, no payload and no pointer rule.
  The drag is the owner's choice, so it stays.
  Step 3 is the risky step, because it rests on the Slint drag in a `ListView` row.
  The step-back check gives Proceed, because each step leaves a working product and the first two steps give the whole move without a drag.
- Proofs.
  The nested `Menu` with a `for` in a context menu, and the drag in the testing backend, are read in the Slint source and not run.
  If a proof fails, the step stops and the coordinator asks the owner.
- The native drag.
  The macOS and Linux backends take over a drag with a text payload.
  The native Escape cancel, the pointer shapes, the drag image and the drop from another app are checked by hand.
  If proof 3 fails, the refusal of a foreign drop is also a hand check, and the plan says so in the step report.
- A rebuild during a drag.
  A drop runs `reload_sidebar` while the `DropArea` callback runs, and it destroys the source row.
  The drag state clears before the move for that reason, and a test names the case.
  A sync never rebuilds the sidebar, but a key such as Mark All Read reloads it in an in-window drag.
  Each window-level function that reloads the sidebar calls `cancel-drag()`, and a test covers each path.
  A new path that reloads and forgets the call leaves a stale state, so the review of step 3 checks every `reload_sidebar` caller.
  The effect is that the drag in flight is refused, and nothing moves.
- Many paths reload.
  `move_feed` has four selection cases, and a wrong case shows a stale list or closes an article.
  The step 1 table names each case.
- The ring needs the block data from Rust.
  A row index that is off by one (the Starred row of m5) draws the ring on the wrong rows.
  The tests of step 4 name the Starred row and two sources.
- The URL in the model.
  A row holds the full URL while the sidebar runs.
  No log line may print it.
  The owner can ask for a pure callback that reads the URL from the state instead, with the cost of a borrow in a binding.
- The ring joins the fill of a selected neighbor row, and a tall folder meets the overlay scrollbar.
  The design record weighed both, and the owner chose B.
  Owner check 4 reads them.
- A real drop onto a refused row leaves the system no-drop pointer, and no app mark, as the owner accepted.
- Milestones 4 and 5 are not built.
  This milestone must start after them, as the section "Depends on milestones 4 and 5" says.
  Without milestone 5, the Starred arms and the row index have no code to attach to.
- The plan did not run the app, read the owner's database, reach a host, or build the Slint drag.
  It did not run the proof points of steps 1, 2 and 3.

## Open questions

None now.
One is conditional.

- If proof 2 shows that a nested submenu does not work inside a `ContextMenuArea` row, the owner decides what the feed row menu does.
  Option 1: no Move to Folder in the context menu, and the menu and the drag stay.
  The rule "The context menu of a feed row holds Remove Feed, then Move to Folder" changes.
  Option 2: one flat entry for each folder, such as "Move to News".
  The rule changes, and a long folder list makes a long menu.
  The coding agent does not choose.
