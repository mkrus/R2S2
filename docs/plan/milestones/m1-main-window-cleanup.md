# Milestone 1: Main window cleanup

Spec: `docs/spec/main-window.md`, every **Not built** rule.
Design: `docs/design/main-window-cleanup/README.md`, section "Chosen" (design B with C's unread dot).
Issue: none.
Decision record: none.

The rules that this plan builds are the **Not built** rules of the spec.
The order is below, so that each step finds the parts it needs.
First the engine rules (sync events, sources), then actions and menus, then pane widths, then the toolbar, then the look.

## The request

The owner's words:
"I would like to clean up the UI of the app to make it look nicer.
Should also add a toolbar for common operations, as well as menus (edit, view, maybe more).
Do a review of the layout and suggest ways of making it better, show me options."

## The problem

Today the window has one menu (File), no toolbar and no headers.
Most actions have only a key or a context menu entry.
Nothing in the UI sends `SyncCommand::RefreshAll` or `SyncCommand::RefreshFeed`.
Nothing shows that a sync runs.
Removal acts at once.
Source rows cannot be selected.
The saved pane widths can leave the article view 50 pixels wide at the minimum window size.
Some text fails WCAG 2.2 AA.

## Scope

All **Not built** rules of the spec, in these groups:

- Actions, menus and shortcuts: four menus, Quit, Refresh All, Refresh Feed, enabled states, keys that follow enabled states, Connect Feedly hidden.
- Confirmation before Remove Feed and Remove Source.
- Source selection: selectable source rows, per-source "Unfiled" folders, removal and restore rules, one new session key.
- Sync status: `SyncStarted` and `SyncDone` events, a busy indicator, no error in the window.
- Toolbar: seven icon buttons, tooltips with reasons, key scope, Tab order, focus hand-back.
- Layout: pane headers, compact rows, unread dot, hideable sidebar, wanted and shown pane widths, keyboard splitters, Reset Pane Widths, texts, body column.
- Appearance: colors, contrast, focus mark, Lucide icons.

## Not in this milestone

- Star, mark as unread and search.
- Narrower and Wider items in View (the owner declined them).
- A translated UI.
- Screen reader support in this build: the AccessKit bridge of Slint's winit backend is off.
  The accessible properties are set, and they reach no user until the bridge returns.
- A shown reason for a keyboard user (reasons are tooltips only, by the owner's choice).
- A recolored spinner, and a larger drag target for the splitter.
- A format pass: the code is not rustfmt-clean, and no step runs `cargo fmt`.
- Removing the Feedly code.
  Only the menu entry and its UI callback go.

## Known gaps to record

The docs step writes these in `docs/known-gaps.md`.
Nothing in this milestone fixes them.

- Accessible names, roles and descriptions reach no assistive technology.
  Slint's winit backend has AccessKit off (`internal/backends/winit/build.rs` in the Slint checkout).
- A keyboard user cannot learn why an action is disabled.
  A disabled button takes no focus, and a tooltip shows on hover only.
  The menus show the disabled state, with no reason.
- The std `Spinner` cannot be recolored.
  In cupertino dark its arc is 2.8:1 on the toolbar.
  The text "Syncing…" carries the state.
- The splitter drag target is 5 pixels wide, under the 24 pixel minimum of WCAG 2.5.8.
  The keys and Reset Pane Widths are the other ways to a width.
- Added by this plan, not by the owner: the Feedly login has no caller in the UI.
  `SyncCommand::ConnectFeedly` and the Feedly code stay.
- Added by this plan, not by the owner: tooltip colors come from the style, and the design page measured a drawing.

## Design, by part

### Where logic lives

No test runs the `.slint` files today.
So each rule that can be pure goes into a Rust function with a test.
The `.slint` files hold only layout, bindings and key routing.
Step 1 proves that the real `AppWindow` can be built with debug info and driven by the Slint testing backend.
If it can, later steps add window tests where this plan says "window test".
If it cannot, those checks become owner checks.

New Rust code goes in `crates/r2s2-slint/src/`, in small modules with their tests at the end of each file:

- `actions.rs`: the enabled state and the reason of each action, from plain inputs.
- `layout.rs`: the pane width model.
- `ui_state.rs`: `fn ui_state(&AppState) -> UiState`, a pure function, and a thin setter that copies a `UiState` to the window.
- `app.rs` keeps the wiring and `AppState`.

### Part 1: build checks (step 1)

Three checks from the design page "Risks".
Each one decides a choice in a later step.

1. A `Tooltip` shows over a disabled `Button`.
   Fallback, from the design page: wrap the button in a `Rectangle` with the `Tooltip` as its last child, as the sidebar rows do, and check again.
   If that fails too, stop and report to the owner.
2. The Article menu shortcuts N and L do not fire while a text field has focus.
   The text fields are in the Add Feed dialog and the Rename Folder dialog.
   Both dialogs inherit `Dialog`, and the app shows each one as its own window.
   So they are outside the key scope of the main window, and the `KeyBinding`s do not see their keys.
   A menu shortcut is different: it belongs to the application menu, so it may fire while a dialog has focus.
   The step 1 test is a pre-check in the testing backend only.
   A pass there does not prove the native macOS menu bar.
   The real check is the owner check at step 7, on macOS, where the Article menu exists.
   Step 7 keeps the spec rule "The Article menu shows N on Next Unread and L on Mark All Read" Planned until the owner confirms.
   If that check fails, Q2 goes to the owner then.
   Fallback: the menu items show no key, and the `KeyBinding`s on the key scope stay.
   That breaks the spec rule, so the owner decides (see Open questions, Q2).
3. In cupertino dark, the sidebar toggle shows its glyph and its bar.
   Also in cupertino dark, the unread dot shows.
   This is a visual check, so it runs where the parts exist: the toggle in step 12 and the dot in step 14.
   The `cupertino-b-*` renders show that the design works.
   The check is on the real app components.

How the checks run:

- Add the Slint testing backend (`i-slint-backend-testing`) as a dev dependency of `r2s2`.
  The root `Cargo.toml` patches only `slint` and `slint-build`, so the testing backend needs a patch entry for the local checkout too.
  This is a Cargo change and the step names it.
- The window tests drive the real `AppWindow`, so `build.rs` must emit debug info for element search.
  `build.rs` reads the environment variable `PROFILE` and calls `with_debug_info(true)` when it is `debug`.
  Tests and `cargo run` use that profile, and the release build does not.
  The step proves it with one real test: it builds `AppWindow`, finds a sidebar element by id, and clicks it.
  That test fails before the `build.rs` change, because the element search finds nothing.
- The step keeps a small test helper module (`ui_test.rs`, test builds only) that later window tests use.
- Check 1 and check 2 are probes, not committed tests.
  A probe is a throwaway test with an inline `slint::slint!` component, and its result goes into the step report.
  A real test for the tooltip over a disabled button comes in step 12, on the real toolbar.
- Check 2 uses two windows, because the real text fields are in dialog windows.
  Slint's `window.rs` handles menu bar shortcuts before it gives a key to the focus item.
  So one shared window with a menu bar and a text field shows a fail that the app never has.
  The probe has a window with a `MenuBar` item with `shortcut: @keys(N)`, and a dialog-like window with no menu bar and a `LineEdit`.
  It sends N to the dialog window, and checks that the text field gets it and the menu item does not fire.
  This shows how the testing backend routes keys.
  It does not show how the native macOS menu bar routes them.
- The check 2 probe also checks that `focus-on-tab-navigation: false` works on a `FocusScope`, for the Tab order of Part 10.
- If the backend cannot show a tooltip or a menu shortcut, the check is an owner check on the screen.
  The step says which one.

### Part 2: sync events (step 2)

Files: `crates/r2s2-core/src/sync/mod.rs`, `crates/r2s2-slint/src/app.rs`.

- `UiUpdate` gains `SyncStarted` and `SyncDone`.
- A new `async fn` in `sync/mod.rs` wraps one fetch run: it sends `SyncStarted`, awaits the run, then sends `SyncDone`.
  All five call sites use it: the first refresh, the timed refresh, `RefreshAll`, `RefreshFeed` and `AddFeed`.
  One wrapper gives exactly one pair on every path, errors and early returns included.
  The Feedly login is not wrapped.
- `AppState` gains `sync_running: bool`.
  `apply_update` sets it from the two events.
- The sync loop runs on its own thread.
  The events travel on the existing `UiUpdate` channel and reach the UI thread through the `spawn_local` loop in `run`.
  `AppState` is not `Send`, and nothing new crosses a thread.
  After each update, that loop copies a `UiState` to the window.
  `fn ui_state(&AppState) -> UiState` is pure, and a thin setter writes the result to the window properties.
  Step 2 puts `sync_running` in `UiState`, and later steps extend it.
  The tests call `ui_state` after each change of the state.
- A sync error stays in the log, as today.
- A run of `AddFeed` per feed means an OPML import of 100 feeds sends 100 pairs in a row.
  The spec says each run is one pair, so the plan keeps that.
  See Risks.

### Part 3: name sidebar rows by their source (step 3)

Files: `crates/r2s2-core/src/logic/feeds.rs`, `crates/r2s2-slint/src/app.rs`, `ui/types.slint`, `ui/feed_list.slint`, `ui/main.slint`.

- `build_folder_states` gains a `source_id` argument, and `build_source_states` passes `source.id`.
  The hard-coded `source_id: 1` of the synthetic Unfiled folder goes.
- Until this step, `load_folder` finds a folder by id only, so a selected Unfiled folder is the first one with id -1.
  The core change and the lookup change are one step.
  This step replaces the Sidebar line about the Unfiled folder, and no other Behavior line goes false.
- The existing queries `get_articles_for_folder(folder_id, source_id)` and `mark_all_read_unfiled_for_source` already take a source id.
  No query changes.
- `FeedListItem` gains `source-id`.
  A feed or folder row carries the source it is listed under.
  A sidebar row is now named by `(kind, source id, id)`, because Unfiled folders share id -1.
- `AppState::sidebar_row` and `selected_sidebar_row` take the source id.
- `folder-selected` takes `(source, folder)`.
  `load_folder` takes the source id, and no longer looks it up by folder id.
- `AppWindow` gains `selected-folder-source-id`, so two Unfiled rows do not both look selected.
- `on_next_unread` and `on_navigate_sidebar` pass the source id when they call `invoke_folder_selected`.
- The restore call at start passes the local source for a saved folder, until step 5 restores the saved source.
  This is harmless for a real folder id, because the folder query ignores `source_id` there.
- Mark All Read of an Unfiled folder uses the source of the selected folder.
- Tests use one source and two sources, and a folder id that equals a feed id.
- Core tests: `build_folder_states` with source 2 gives the Unfiled folder `source_id` 2, and `build_source_states` for two sources.

### Part 4: select a source row (step 4)

Files: `crates/r2s2-core/src/db/queries.rs`, `crates/r2s2-core/src/db/mod.rs` (the `SqliteStore` wrapper), `crates/r2s2-core/src/store.rs`, `crates/r2s2-core/src/logic/articles.rs`, `crates/r2s2-slint/src/app.rs`, `ui/feed_list.slint`, `ui/main.slint`.

- New queries `get_articles_for_source(source_id)` and `mark_all_read_source(source_id)`, with the same order as the folder query.
  They go on the `ArticleStore` trait, and on `SqliteStore` in `db/mod.rs`.
  The fake store in the tests of `logic/articles.rs` gains the methods.
  The `FakeStore` in `logic/feeds.rs` implements `FeedStore` only, so it needs none.
- A new `source-selected(int)` callback, and `AppWindow` gains `selected-source-id` (default -1).
  `feed_selected`, `folder_selected` and `source_selected` each set all the selection properties.
- `AppState::load_source` sets `Selection::Source(id)` and reloads the articles.
  `reload_articles` and `selection_shows_feed` handle `Selection::Source`.
  A source shows the articles of all feeds of that source.
  So `ArticlesAdded` reloads the list when the feed belongs to the source.
- Mark All Read handles `Selection::Source`.
- The row click: a click on a source row selects it and toggles it.
  A click on the chevron only toggles.
  The source row gets `accessible-item-selectable: true`, its selected state, and the accent background when selected.
- Next Unread with a source selected.
  Today `on_next_unread` finds its start row with `selected_sidebar_row(feed_id, folder_id)`, so with a source selected it starts at row 0.
  A new `AppState::next_unread_row(&self) -> Option<usize>` takes the start row from the selected `Selection`, including the source row.
  It looks in the article list of the source first, then at the next feed or folder row with unread articles after the source row.
  The handler calls `invoke_folder_selected(source, folder)` or `invoke_feed_selected(id)` with the result.
- Saving: selecting a source saves `selected_source_id` and clears `selected_feed_id`, `selected_folder_id`, `selected_folder_source_id` and `selected_article_id`.
  Selecting a folder saves `selected_folder_source_id` with `selected_folder_id`, and clears `selected_source_id`.
  Selecting a feed clears both source keys.
  Restore comes in step 5.
  So a selected source is saved in step 4 and restored in step 5, and the gap between them is one commit.
- Removing a source today clears the selection on screen.
  This step also clears the selected source id, and sets `AppState.selected` to `Selection::None`, which the handlers do not reset today.
- `on_navigate_sidebar` starts from `selected_sidebar_row(feed_id, folder_id)` today.
  With a source selected, J and K would jump to the first or last row.
  The step starts from the selected `Selection`, source row included.
  `navigate-sidebar` (J, K, arrows) still skips source rows when it lands on one.
  The spec does not ask for keys to step onto a source row.
- With one source there is no header, so no source can be selected.
  The tests cover one source and two sources.

### Part 5: source selection, removal, header hide, restore (step 5)

Files: `crates/r2s2-slint/src/app.rs`.

- A pure function `selection_after_source_removal(selection, removed_source, source_states_before) -> Selection` decides if the selection clears.
  It takes the source states from before the delete and the removed id.
  It computes inside what remains.
  It clears when the selection is the source, or one of its folders or feeds.
  Otherwise the selection stays.
- When the selection clears, the handler sets `AppState.selected` to `Selection::None`.
  `on_remove_feed` and `on_remove_source` do not reset it today.
  So the actions and the list would follow a selection that is gone.
- When the selection clears, five saved keys clear: `selected_feed_id`, `selected_folder_id`, `selected_folder_source_id`, `selected_source_id` and `selected_article_id`.
  The article, the article list and the article view clear with it.
- Remove Feed does not change the saved selection keys.
  After Remove Feed, when a folder or a source is selected, the article list reloads.
  It no longer shows the articles of the removed feed.
  If the open article belongs to the removed feed, it closes, as when the selected feed is removed.
  When the removed feed is the selection, it also sets `AppState.selected` to `Selection::None`.
- A removal that leaves one source hides its header.
  If the selection is that source, it clears.
  A selected folder or feed of that source stays.
  The same pure function computes the sources that remain.
- Session keys `selected_source_id` and `selected_folder_source_id` have the default -1.
  A missing key or -1 means no saved source.
  Saving is in step 4.
- A pure function `restore_selection(saved, source_states) -> Selection` decides the start selection.
  - A saved source that no longer exists restores nothing.
  - A saved source whose header is hidden (it is the only source) restores nothing.
  - A saved folder with a real id restores from its id, whatever `selected_folder_source_id` holds.
  - A saved folder with a real id that no longer exists restores nothing.
  - A saved Unfiled folder with no saved source restores the Unfiled folder of the local source.
  - If the local source no longer lists that Unfiled folder, nothing is restored.
  - A saved Unfiled folder whose saved source no longer lists it restores nothing.
  - When the restore selects nothing, the saved article is not restored either.
  - If more than one saved key is set, the restore checks the feed first, then the folder, then the source.
    The first key that is set decides.
    If its target is gone, nothing is restored.
  - A saved feed that no longer exists restores nothing, and no article.
- No schema change: `ui_state` is a key and value table.

### Part 6: confirmation dialog (step 6)

Files: new `ui/confirm_remove_dialog.slint`, `ui/main.slint`, `ui/feed_list.slint`, `app.rs`.

- A `Dialog` component, built like `RenameFolderDialog`: an own window, shown and centered with `center_dialog_on_parent`, held in an `Rc<RefCell<Option<_>>>`.
- Cancel is a `StandardButton` with the initial focus (`forward-focus`).
  Remove is a `Button` with the action role.
  Escape cancels, with a `KeyBinding`, as the rename dialog does.
  The dialog sets 20 pixels of padding itself, because `Dialog` takes 0 from the style metrics.
- Remove is a normal button.
- A pure function `removal_text(kind, name, source_kind) -> (title, body)` builds the text.
  It names the item.
  Feed: the feed and its articles go.
  Source: the source's feeds, folders and articles go.
  Both: "This removes it from R2S2 only".
  A Feedly source: also "your Feedly account does not change".
- The context menu callbacks `remove-feed` and `remove-source` open the dialog.
  The dialog's `accepted` calls the old removal code.
  The menus in step 7 call the same code.
- The removal itself is `delete_feed` and `delete_source`, which change this database only.
  `delete_source` already guards the local source.

### Part 7: actions and menus (step 7)

Files: new `src/actions.rs`, `ui/main.slint`, `ui/feed_list.slint`, `app.rs`, `ui/types.slint`.

- `actions.rs` has `ActionInputs` and `fn actions(&ActionInputs) -> Actions`.
  `ActionInputs` holds these:
  - the selection, and whether it is the Unfiled folder or the local source;
  - `sync_running`;
  - whether any article in any feed is unread;
  - the selected article id, and whether that article has a link.
  Each action gives `enabled` and a `reason`.
  The reason texts are the table of the spec (Toolbar section).
  When two reasons hold, the order of the spec applies.
  The sync reason comes first for Refresh Feed.
  "Select an article first." comes first for Open in Browser.
- Rules from the spec "Menus" section, for the actions that exist in this step:
  - Mark All Read is disabled only when nothing is selected.
  - Next Unread is disabled when no feed has an unread article, from `feed_unread`.
  - Open in Browser is disabled with no selected article, or with no link.
  - Remove Feed, Rename Folder and Remove Source need a selected row of their kind.
  - Remove Source is disabled for the local source.
  - Rename Folder is disabled for the Unfiled folder.
  The Refresh actions are in `actions.rs` too, but their menu items come in step 8.
- `AppState` gains `selected_article: Option<i64>`, so the actions need no window read.
- `UiState` gains an `ActionState { enabled, reason }` per action, and the setter copies them to window properties.
  The setter runs after every change that can alter an input.
  These are selection, article select, mark read, removal, unread count change, sync events and add feed.
  The tests change the `AppState` step by step and read `ui_state` each time.
  The steps are an unread count change, an article select, a removal, and a sync start and done.
- Menus in this step: File (Add Feed…, Import OPML…), Edit (Rename Folder…, Remove Feed, Remove Source), Article (Next Unread, Mark All Read, Open in Browser).
  Connect Feedly goes: the `connect-feedly` callback and its handler in `app.rs` are removed.
  `SyncCommand::ConnectFeedly` and the Feedly code stay.
- The Article menu shows N and L.
  The owner check of this step on macOS is check 2.
  Each `MenuItem` has `enabled` bound to its action state.
- The keys N and L follow the enabled state.
  An enabled menu item takes its shortcut before any `KeyBinding`, because `window.rs` handles menu bar shortcuts before the focus item.
  A disabled item is dropped from the shortcut list.
  The `KeyBinding`s of the scope are then reached, and each one does nothing while its action is disabled.
- Edit items in the menus act on the selected row.
  The context menu keeps acting on the row that it opened on, with no change to the selection.
  The Unfiled folder row keeps its context menu.
  Its Rename Folder item is shown disabled, as in the Edit menu.
- The Rename Folder menu item opens the same rename dialog as the context menu.
  The Remove items open the step 6 dialog.

### Part 8: Quit, Refresh and the View menu (step 8)

Files: `ui/main.slint`, `app.rs`, `src/actions.rs`.

- Quit: a new function `save_session` holds what the close handler saves now.
  Both the close handler and the Quit callback call it.
  Quit then calls `slint::quit_event_loop()`.
  File gains Quit (Control+Q), always enabled.
- Refresh All sends `SyncCommand::RefreshAll` (Control+R).
  Refresh Feed sends `SyncCommand::RefreshFeed(id)` for the selected feed (Control+Shift+R).
- The View menu is new, with Refresh All and Refresh Feed.
  Both are disabled while a sync runs, and Refresh Feed also when no feed is selected.
- The shortcut keys check the enabled state, as N and L do.
- The sidebar item and Reset Pane Widths come in steps 9 and 11.

### Part 9: pane width model (step 9)

Files: new `src/layout.rs`, `ui/main.slint`, `ui/splitter.slint`, `app.rs`.

- A pure `PaneLayout` with the constants: view minimum 290, list minimum 160, sidebar minimum 140, splitter width 5, defaults 220 and 320.
  - `shown(wanted_sidebar, wanted_list, window_width, sidebar_visible) -> (sidebar, list)`.
    The wanted widths are raised to the minimums.
    Then the list shrinks first, down to 160.
    The sidebar shrinks next, down to 140.
    A hidden sidebar takes 0 and has one splitter fewer.
  - `moved(side, shown, delta, window_width, sidebar_visible) -> (wanted_sidebar, wanted_list)`.
    The move starts from the shown width.
    It stops at a limit on either side.
    The wanted width of each shown side pane becomes its shown width.
    A hidden sidebar keeps its wanted width.
- `main.slint` calls these as pure callbacks that Rust implements, so the shown widths follow the window width at once.
  This step checks that a pure callback with a struct result is re-evaluated when the window width changes.
  The check is a committed window test, or an owner check if the testing backend cannot resize the window.
  The fallback is the same math in a `.slint` function, with the Rust function as the test oracle.
- The drag handler changes.
  `splitter.slint` emits `max(120px, width-at-press + dx)` from `panel-width` today.
  The `Splitter` now gets the shown width, sends the move to `layout.moved`, and drops the 120 pixel floor.
  The limits of `layout.moved` replace the floor.
- `sidebar-width` and `article-list-width` become the wanted widths.
  Restore and window resize never write them.
- View gains Reset Pane Widths (Control+0), always enabled.
  It sets the wanted widths to 220 and 320, and does not change the sidebar state, and saves nothing at once.
- `save_session` saves the wanted widths, as the close handler does now.

### Part 10: keyboard splitters and focus marks (step 10)

Files: `ui/splitter.slint`, `ui/main.slint`, new `ui/common.slint` (a `Sel` global).

- `Splitter` becomes a `FocusScope` with a 3 pixel bar in the focus mark color while it has focus.
  Otherwise it shows the 1 pixel line in the text color at 50% alpha.
  This is the only place that sets the splitter line.
- Left Arrow and Right Arrow on a focused splitter call `layout.moved` with 16 pixels, within the limits, and do not move the pane focus.
- Slider role: `accessible-role: slider`, with the labels "Resize sidebar" and "Resize article list".
  The value is the shown width.
  The minimum and maximum are the bounds of a move.
  It has increment and decrement actions.
- The `Sel` global holds the focus mark: the accent mixed half and half with the text color.
  The pane focus border in `feed_list.slint` and `article_list.slint` uses it.
- Tab order.
  Slint's focus chain is pre-order: an item, then its first child.
  A toolbar inside one key scope would give the order scope, buttons, splitters.
  So the structure has two scopes.
  - An outer `FocusScope` holds the `KeyBinding`s and everything else, so keys bubble to it.
    It sets `focus-on-tab-navigation: false`, so it is not a Tab stop (step 1 checks the property).
  - Inside it, the toolbar comes first.
  - After the toolbar, a pane `FocusScope` holds the sidebar and the article list, and it is the Tab stop for the panes.
  - The splitters come after the pane scope.
  - The Tab order is then toolbar buttons, the pane scope, splitter 1, splitter 2.
  N, L, J and K reach the outer scope from a splitter or a toolbar button.
- `focused-panel` stays the own property that J, K, Up and Down read.

### Part 11: hideable sidebar (step 11)

Files: `ui/main.slint`, `app.rs`, `src/layout.rs`.

- Window property `sidebar-visible` (default true).
  Session key `sidebar_visible`, "true" or "false", a missing or invalid value restores `true`.
  `save_session` saves it, and the start code restores it.
- View gains one item: "Hide Sidebar" while it shows and "Show Sidebar" while it hides, with no check mark, and the shortcut Control+Alt+S.
- Hiding sets `focused-panel` to 1.
  If the keyboard focus is in the sidebar or in the first splitter, it moves to the key scope.
  Showing changes neither.
- Left Arrow does nothing while the sidebar is hidden.
- The selection stays.
  Next Unread can select a feed or folder that the hidden sidebar holds.
  The Edit items stay enabled.
- The sidebar takes no width while hidden, and its wanted width stays (`layout.shown` handles it).
- The first splitter leaves the Tab order while hidden.

### Part 12: toolbar (step 12)

Files: new `ui/toolbar.slint`, new `ui/icons/lucide/` (the icons and `LICENSE`), `build.rs`, `ui/main.slint`, `ui/article_view.slint`.

- Icons.
  The app copies of the Lucide icons go in `crates/r2s2-slint/ui/icons/lucide/`.
  They are the files of `docs/design/main-window-cleanup/icons/lucide/` that the app uses: `panel-left-close`, `panel-left-open`, `plus`, `refresh-cw`, `list-restart`, `skip-forward`, `check-check`, `external-link`, `chevron-down`, `chevron-right`.
  The `LICENSE` file of the set goes next to them.
  The design copies stay where they are, because the design role owns `docs/design/`.
- Embedding.
  `slint_build::compile(".")` loads images from their path at run time.
  A release binary that moves to another machine would lose them.
  So the `compile_with_config` call that step 1 adds also gets `EmbedResourcesKind::EmbedFiles`.
  The step checks that the release binary embeds the SVG data.
  Icons are tinted with `colorize-icon`, so they follow the theme.
- The toolbar holds seven buttons in this order: Sidebar, Add Feed, Refresh All, Refresh Feed, Next Unread, Mark All Read, Open in Browser.
  Each button sits in a `Rectangle` with a `Tooltip` as its last child (or the check 1 result decides).
  Each button has an accessible label with its name.
  A disabled button has a two line tooltip (name, then reason) and the reason as its accessible description.
  An enabled button has a tooltip with its name.
- The Sidebar button is a normal button.
  Its accessible name is "Sidebar", with `accessible-checkable` and `accessible-checked`.
  The glyph switches (`panel-left-close` while shown, `panel-left-open` while hidden) and a 3 pixel bar in the text color shows under it.
  Its tooltip is "Hide Sidebar" or "Show Sidebar".
- The toolbar is a child of the outer key scope of Part 10.
  So N, L, J, K and the arrows work while a button has focus.
- The tooltip text comes from a pure function `tooltip(name, &ActionState) -> String`: the name, or the name and the reason on two lines.
  It has a test.
- A focused button that becomes disabled gives the focus back to the key scope.
- Open in Browser leaves the article view.
  `article_view.slint` loses its button and the `open-in-browser` callback.
- Check 3 (cupertino dark toggle) runs here.

### Part 13: busy indicator (step 13)

Files: `ui/toolbar.slint`, `ui/main.slint`.

- At the right end of the toolbar, while `sync-running`: a std `Spinner` with the accessible label "Sync running", and the text "Syncing…".
  Both are gone when the state is not running.
- The text is the main cue.
  The spinner arc is 2.8:1 in cupertino dark, a recorded gap.
- The spinner and the text use no fixed width that clips a button at 600 pixels.
- `ui_state` gives the busy label and text as `Option<_>`, `None` when no sync runs.
  The test follows the sync start and done events.

### Part 14: headers, rows, texts (step 14)

Files: `app.rs`, `ui/types.slint`, `ui/feed_list.slint`, `ui/article_list.slint`, `ui/main.slint`, new `ui/pane_header.slint`.

- A pure `sidebar_total_unread(feed_unread)` sums every feed once, over all sources.
- A pure `list_header(selection, source_states, current_articles) -> (name, unread)`.
  The name is the source name, the folder name, the feed title (or its URL), or "No selection".
  The count is the unread articles of the list shown.
- `ArticleItem` gains `feed-name`.
  `article_to_item` takes the feed title (or URL) from the sidebar data.
  A feed title update (`FeedMetaUpdated`) updates the row names in a shown list.
- Header `Rectangle` of 32 pixels over the sidebar ("Feeds", the total) and over the list.
  The article view has none.
- Rows: sidebar 32, 28 and 26 pixels, article rows 48 pixels.
  The second line shows the feed name and the date, and the date only below a list width of 240 pixels.
  An unread row has an 8 pixel accent dot before a bold title.
  The unread count keeps its width, with an 8 pixel gap, and only the title is cut.
  The chevron uses the Lucide icons with a 24 pixel target.
- Texts, from a pure `list_placeholder(has_feeds, selection, article_count)`:
  - Priority: with no feeds, "No articles yet." wins over the nothing-selected text, as the first-run render of design B shows.
  - nothing selected, with feeds: "Select a feed, folder or source to see its articles."
  - a feed, folder or source with no articles: "No articles yet."
  - no feeds, in the sidebar: "No feeds yet. Use Add Feed or Import OPML."
  - no feeds, in the list: "No articles yet."
- Check 3 (the unread dot in cupertino dark) runs here.

### Part 15: appearance (step 15)

Files: `ui/common.slint`, `src/app.rs`, `ui/feed_list.slint`, `ui/article_list.slint`, `ui/article_view.slint`.

- `Sel.text`: black or white by the lightness of `Palette.accent-background`, for text on a selected row, 4.5:1 in every style.
  The choice is a pure Rust function `text_on_accent(color) -> Color`, which `Sel.text` calls through a pure callback.
  A test checks it for the accents of the four styles of the design page.
- Secondary text at 70% alpha.
  Selected-row text at full `Sel.text`.
- The splitter line is set in step 10, and not here.
- The text minimum is 12 pixels.
  The article title is 20 pixels.
  The body column is 680 pixels at most, centered.
- Every color pair meets the design page contrast table.
  The check renders the app components with `slint-viewer` in the four styles, or the owner looks at the screen.

### Part 16: docs (step 16)

For the documentation agent.
See Delivery.

## Schema

No migration.
The new session keys `selected_source_id`, `selected_folder_source_id` and `sidebar_visible` are rows in `ui_state`, a key and value table.
A missing key reads as the default.
Existing rows stay as they are.

## API

- Core, in-crate: `UiUpdate::SyncStarted` and `UiUpdate::SyncDone`.
  `ArticleStore` gains `get_articles_for_source` and `mark_all_read_source`.
  `build_folder_states` gains a `source_id` argument.
- No external API.
  No new environment variable.
  No new setting except the three session keys.
- App: `FeedListItem.source-id`, `ArticleItem.feed-name`, and the changed `folder-selected(source, folder)` callback.
- Cargo: a dev dependency on the Slint testing backend and a patch entry for it (step 1), and `compile_with_config` in `build.rs` (step 1, for debug info).
  Step 1 keeps what `compile(".")` does today.
  Step 12 adds `EmbedResourcesKind::EmbedFiles` to the same call.
  No new Slint version.
  No new tokio feature.

## Privacy

Nothing leaves the computer.
Feedly tokens are not read or changed.
Remove Source on a Feedly source deletes local rows only, and the dialog says so.
No step runs the app, the Feedly login, or reads the owner's database.

## Tests that must exist

Each test is seen to fail first, by running it against the old code or against a small break of the new code.
Tests use `SqliteStore::open_in_memory()`, paused tokio time (`#[tokio::test(start_paused = true)]`) and local test servers.

| Rule | Test | Kind | Step |
|---|---|---|---|
| `AppWindow` builds with debug info and a test finds and clicks an element | window test | window | 1 |
| Tooltip over a disabled button, on the real toolbar | window test, or owner check | window or owner | 12 |
| N and L do not fire in a text field of a dialog (a probe in step 1, and the native macOS menu by owner check at step 7) | owner check | owner | 7 |
| A sync sends one started and one done event, for each of the five runs | `sync/mod.rs` tests with `CountingFetcher` | core, paused time | 2 |
| A run with no feeds, a failed `get_feeds` and an unknown feed id still send the pair | `sync/mod.rs` tests | core, paused time | 2 |
| Pairs never nest, and nothing else sits between them for an empty run | `sync/mod.rs` tests | core, paused time | 2 |
| `apply_update` sets `sync_running` | `app.rs` test | app | 2 |
| The Unfiled folder of source N has `source_id` N | `feeds.rs` test | core | 3 |
| Two Unfiled folders are two different sidebar rows, and each selects its own articles | `app.rs` test, with two sources | app | 3 |
| Mark All Read of an Unfiled folder marks the articles of its own source | `app.rs` test, with two sources | app | 3 |
| Articles of a source, and Mark All Read of a source | `queries.rs` tests, `app.rs` test | core, app | 4 |
| A selected source lists its articles, and `ArticlesAdded` reloads it | `app.rs` tests | app | 4 |
| One source: no header, so no source selection | `app.rs` test | app | 4 |
| Next Unread with a source selected: two sources, a source selected, no unread article in its own list, so it starts after the source row and picks the next feed or folder with unread articles | `app.rs` test | app | 4 |
| Removing a source clears the selection only when it holds it | `app.rs` tests, for source, folder, feed and Unfiled | app | 5 |
| Removing a source that holds the selection clears all five saved keys, `selected_folder_source_id` too | `app.rs` test, for `remove_source` | app | 5 |
| A removal that leaves one source clears a selected source, and keeps a selected folder or feed | `app.rs` tests | app | 5 |
| Restore: a saved source restores; a missing or hidden source restores nothing | `app.rs` tests | app | 5 |
| Restore: a saved folder with a real id restores from its id, whatever the folder-source key holds | `app.rs` test | app | 5 |
| Restore: a saved folder with a real id that no longer exists restores nothing | `app.rs` test | app | 5 |
| Restore: a saved Unfiled with no saved source (missing or -1) restores the local Unfiled | `app.rs` test | app | 5 |
| Restore: a saved Unfiled whose saved source no longer lists it restores nothing | `app.rs` test | app | 5 |
| Selecting a source, feed or folder rewrites the saved keys, `selected_folder_source_id` too | `app.rs` tests | app | 4 |
| J and K with a source selected step from the source row, not from the first or last row | `app.rs` test, with two sources | app | 4 |
| `AppState.selected` is `None` after a removal that clears the selection | `app.rs` test, for `remove_source` | app | 4 |
| `AppState.selected` is `None` after `remove_feed` of the selected feed | `app.rs` test | app | 5 |
| With a folder selected, and with a source selected, Remove Feed of one of their feeds reloads the list; the open article closes only when it belongs to that feed | `app.rs` tests | app | 5 |
| Restore: a saved feed that no longer exists restores nothing, and no article | `app.rs` test | app | 5 |
| Remove Feed leaves the saved selection keys unchanged | `app.rs` test | app | 5 |
| The context menu acts on its own row and does not change the selection | `app.rs` test, or window test | app | 5 |
| Restore: when nothing is selected, the saved article is not restored | `app.rs` test | app | 5 |
| Restore: with more than one saved key, the feed wins over the folder, and the folder over the source | `app.rs` test | app | 5 |
| Two sources that both have an Unfiled folder, a saved source of 2: restore gives the Unfiled folder of source 2 | `app.rs` test | app | 5 |
| A saved Unfiled with no saved source restores nothing when the local source no longer lists it | `app.rs` test | app | 5 |
| `ui_state` follows an unread count change, an article select, a removal, and a sync start and done | `app.rs` or `ui_state.rs` tests | app | 7 |
| `tooltip` gives the name, or the name and the reason | `ui_state.rs` test | app | 12 |
| The busy label shows while a sync runs and goes after | `ui_state.rs` test | app | 13 |
| Removal text names the item and says what goes with it, Feedly too | `app.rs` test | app | 6 |
| Cancel has the initial focus, and Escape cancels | window test, or owner check | window or owner | 6 |
| Enabled state and reason of Mark All Read, Next Unread, Open in Browser and the three Edit actions, and their order when two hold | `actions.rs` tests, one per row of the spec | app | 7 |
| Remove Source is off for the local source, Rename Folder off for Unfiled | `actions.rs` tests | app | 7 |
| The Rename Folder item of the Unfiled row in the context menu is shown disabled | window test, or owner check | window or owner | 7 |
| Next Unread is off when no feed has unread articles | `actions.rs` test | app | 7 |
| N and L do nothing when their action is disabled | window test, or owner check | window or owner | 7 |
| `save_session` writes every key that close writes | `app.rs` test | app | 8 |
| Refresh All and Refresh Feed send the commands | `app.rs` test with the command channel | app | 8 |
| Refresh actions are off while a sync runs, and Refresh Feed with no feed | `actions.rs` tests | app | 8 |
| The Refresh and Quit keys do nothing when disabled | window test, or owner check | window or owner | 8 |
| Shown widths: defaults, 600 pixel minimum, shrink order, growth back, hidden sidebar | `layout.rs` tests | app | 9 |
| A splitter move starts from the shown width, stops at the limits, and changes no other shown pane | `layout.rs` tests | app | 9 |
| Reset gives 220 and 320, and keeps the sidebar state | `layout.rs` test | app | 9 |
| Restore and resize never change the saved widths | `app.rs` test | app | 9 |
| Splitter keys step 16 pixels, and the pane focus does not move | window test, or owner check | window or owner | 10 |
| Splitter focus mark, slider role and values | window test, or owner check | window or owner | 10 |
| `sidebar_visible` saves and restores, and an invalid value restores true | `app.rs` tests | app | 11 |
| Left Arrow is off while hidden, hiding moves the focus | window test, or owner check | window or owner | 11 |
| The toolbar buttons, tooltips, accessible text and focus hand-back | window test, or owner check | window or owner | 12 |
| Tab order: toolbar buttons, key scope, splitter 1, splitter 2, and with the sidebar hidden | window test, or owner check | window or owner | 12 |
| Icons are in the release binary | check of the release build | build | 12 |
| Busy indicator shows and goes with the sync state | window test, or owner check | window or owner | 13 |
| Sidebar total counts each feed once, over all sources | `app.rs` test, with a feed in a folder | app | 14 |
| List header name and count for source, folder, feed and nothing | `app.rs` tests | app | 14 |
| Feed name in each article row, and after a title update | `app.rs` tests | app | 14 |
| Placeholder texts for each state, "No articles yet." for an empty feed, folder and source; with no feeds and nothing selected the list shows "No articles yet.", not the nothing-selected text | `app.rs` test | app | 14 |
| `text_on_accent` is black or white by the lightness of the accent | `app.rs` test | app | 15 |
| Contrast pairs and look in four styles | owner check, with `slint-viewer` renders | owner | 15 |

Real client shapes:

- One source and two or more sources, in every sidebar step.
- A Feedly source with a name, in the removal text.
  The test creates it with `insert_feedly_source` and fake credentials.
- A folder id that equals a feed id, as the existing test `sidebar_row_matches_the_kind_and_the_id` does.
- An OPML import of many feeds, for the sync pairs.

Failure paths: `get_feeds` fails, a feed id is unknown, a saved source is gone, a saved value is invalid, a store write fails (logged, no crash).

## Progress

Create these tasks, one set for each step `s1` to `s16`.
The build, verify and report tasks carry `metadata.stage` and `metadata.step`.

| Task | `metadata.stage` | `metadata.step` |
|---|---|---|
| Build step N | `build` | `sN` |
| Verify step N (gate, owner checks listed) | `verify` | `sN` |
| Report step N | `report` | `sN` |

The review loop creates its own review task, with `metadata.stage` `review`.
The coordinator then sets that task's `metadata.step` with one `TaskUpdate`.

## Delivery

Each step is one commit, on the branch `ui-cleanup`.
Each step passes the gate: `cargo test --workspace`, then `cargo clippy --workspace --all-targets` with no warnings for r2s2.
Before a push: `cargo build --release -p r2s2`.
Nobody runs `cargo run` or the Feedly login.
Owner checks need the owner's screen and are named in each step.
Some moved rules rest only on an owner check:
- the 3:1 focus mark;
- the tooltip over a disabled button, if the backend cannot show it;
- the contrast pairs and the WCAG rule;
- the ellipsis titles, and "Each shortcut uses `Control`".
Each step's report names the moved rules that rest only on an owner check.
No step runs `cargo fmt`.

The spec move: each step makes some **Not built** rules true.
The coding agent moves those rules from Planned to **Behavior** in the step's own commit, and replaces the Behavior lines that they name.
It edits `docs/spec/` for this and nothing else.
The profile allows this.
The coding agent cannot split a rule.
A rule moves in the step that makes it fully true, and it stays Planned until then.
A rule is named by its first words.
A Behavior line that rules in two steps name is rewritten in the first step to keep only what is still true.
The last step replaces it.
This is done for each Behavior line that two steps name.
The lines, with their steps, are these:
- "The window has no header over any pane, and no toolbar" (steps 12 and 14).
- The Left Arrow and Right Arrow lines (steps 10 and 11).
- The File menu line (steps 7, 8 and 11).
- "The menu bar has one menu, File" (steps 7 and 8).
- The Sidebar accent line (steps 4, 10 and 15).
- The Sidebar saved-selection line, and the line about what removing a feed or a source clears (steps 4 and 5).
- "Dragging a splitter sets the width of the pane on its left" (steps 9 and 10).
- The Sidebar line about the context menu and confirmation (steps 6 and 7).
- The Keyboard N and L lines (steps 4 and 11).
A Behavior line can also become false before its rule moves.
Then the step rewrites it in the same commit, and lists it under "Behavior lines to rewrite".
Each step lists its rules in "Done when".

### Step 1: `chore(slint): Drive the real window with the Slint testing backend`

- Files: `Cargo.toml`, `crates/r2s2-slint/Cargo.toml`, `crates/r2s2-slint/build.rs`, a test helper module, and one test.
- Committed: the dev dependency and patch, the debug info rule in `build.rs`, the helper, and the test that builds `AppWindow`, finds an element and clicks it.
  The probes for checks 1 and 2 are not committed.
- Tests: the window test, seen to fail before the `build.rs` change.
- Output: the result of each probe, and the fallback that applies, in the step report.
- Owner check: the tooltip over a disabled button, if the backend cannot show it.
  The N and L check on the native macOS menu is at step 7, not here.
- Done when: no spec rule moves.
- A pass or a fail of a probe does not stop this step.

### Step 2: `feat(sync): Send events when a sync starts and ends`

- Files: `crates/r2s2-core/src/sync/mod.rs`, `crates/r2s2-slint/src/app.rs`.
- Tests: the five runs, the three early-exit paths, no nesting; `apply_update` sets `sync_running`.
- Done when, the spec move:
  - "The sync loop sends two new `UiUpdate` events" (Sync status).
  - "A sync error stays in the log."
- The busy indicator rule stays Planned until step 13.
- `sync_running` has no reader until step 8, where the Refresh actions use it, and step 13, which shows it.

### Step 3: `fix(slint): Name sidebar rows and Unfiled folders by their source`

- Files: Part 3.
- Tests: two Unfiled folders as two rows, each with its own articles, and Mark All Read of its own source; the core tests of Part 3.
- Done when, the spec move: "A selected "Unfiled" folder belongs to the source it is listed under."
  It replaces the Sidebar line "Every "Unfiled" folder counts as part of the local source".
- Owner check: with two sources, select each Unfiled folder.

### Step 4: `feat(slint): Select a source row`

- Files: Part 4.
- Tests: the source queries, the list, `ArticlesAdded`, and one source.
  Next Unread and J and K with a source selected.
  The saved keys of each selection, and `AppState.selected` after a removal.
- Done when, the spec move:
  - "A click on a source row selects the source".
  - "A selected source row shows in the accent color."
  - "With a source selected, the article list shows every article".
  - "With a source selected, Mark All Read marks all articles of that source".
  - "A source header shows only with two or more sources".
- The Next Unread rule stays Planned until step 11, because its last sentence is about a hidden sidebar.
- Behavior lines to rewrite:
  - Keyboard: "L marks all articles of the selected feed or folder as read" gets "or source".
  - Sidebar: "The selected row shows in the accent color. The pane that has the keyboard focus shows a 2 pixel accent border" keeps its second half, and is replaced in step 10.
  - Sidebar: "The app saves the selected feed, folder and article" gets the source and the folder source, and is replaced in step 5.
  - Sidebar: "Removing a source clears the feed, folder and article selection" gets the source, and is replaced in step 5.
- Owner check: click a source row, and its chevron, with two sources.

### Step 5: `feat(slint): Keep and restore the source selection`

- Files: Part 5.
- Tests: the Part 5 rows of the table.
  They include these:
  - Remove Feed with the saved keys unchanged.
  - The context menu on its own row.
  - The restore rules about the saved article, the key order and a gone feed.
  - Remove Feed in a folder and in a source: the list reloads, and the open article closes only for the removed feed.
  One row has two sources that both have an Unfiled folder, and a saved source of 2.
  It restores the Unfiled folder of source 2.
- Done when, the spec move:
  - "Removing a source clears the selection only when" (with its five keys).
  - "When a removal leaves one source, its header hides."
  - "The app saves a selected source and restores it".
  - "A second new session key, `selected_folder_source_id`".
  - "After Remove Feed, when a folder or a source is selected, the article list reloads."
  - "At the next start, a saved source that no longer exists restores no selection."
- Behavior lines replaced:
  - "Removing a feed clears the feed, the article and the article view on screen when that feed is selected.
    It does not change the saved selection keys.
    Removing a source clears the selection on screen, and the five saved keys.
    It does so only when the selection is that source or one of its folders or feeds."
  - "Removing a feed clears the feed, the article and the article view on screen when that feed is selected".
    It gains the case of a folder or a source selected.
    The list reloads, and the open article closes when it belongs to the removed feed.
  - The Sidebar saved-selection line becomes: the app saves the selected source, feed or folder with its source, and the selected article, and selects them again at the next start.
    It checks the feed first, then the folder, then the source.
- The feed half of the first line is today's line, with `AppState.selected` also reset.
  The source half follows the new rule.
- Owner check: remove a source, restart.

### Step 6: `feat(slint): Ask before removing a feed or a source`

- Files: Part 6.
- Tests: `removal_text`; window test or owner check for Cancel focus and Escape.
- Done when: no spec rule moves.
  The confirmation rule says "from the menus and the context menu", and the menus come in step 7.
- Behavior line to rewrite: the Sidebar line "Remove Source and Remove Feed in the context menu act at once, with no confirmation" says the context menu asks first.
  Step 7 replaces it.
- Owner check: the dialog look in light and dark.

### Step 7: `feat(slint): Add the File, Edit and Article menus with action states`

- Files: Part 7.
- Tests: `actions.rs`, the `ui_state` tests of Part 7, and the key that follows the enabled state for N and L.
- Done when, the spec move:
  - "No menu and no toolbar offers Connect Feedly."
  - "Remove Feed and Remove Source ask for confirmation first".
  - "A menu item that needs more input ends in an ellipsis".
  - "Remove Feed, Rename Folder and Remove Source in the menus act on the selected sidebar row."
  - "Mark All Read is disabled only when nothing is selected."
  - "Open in Browser is disabled when no article with a link is selected."
- Stays Planned:
  - "The Article menu shows N on Next Unread and L on Mark All Read", until the owner confirms check 2.
  - The four menus, and "Each action appears in one menu".
  - The shortcut rules.
  - "Next Unread is disabled when no article in any feed is unread" (step 11, for the hidden sidebar).
  - "A key that runs an action follows the enabled state" (step 11, when the last new shortcut exists).
  - "An action that cannot run shows as disabled, in the menu and in the toolbar".
- Behavior lines to rewrite:
  - Menu bar: "The menu bar has one menu, File" names the menus File, Edit and Article.
  - Menu bar: "File holds Add Feed, Import OPML and Connect Feedly" loses Connect Feedly, and its environment variable line goes.
  - Menu bar: "No menu item is ever disabled" says a menu item is disabled when its action cannot run.
  - Sidebar: the context menu line says Rename Folder is disabled for the Unfiled folder.
  - Sidebar: the confirmation line of step 6 is replaced here.
- Named checks for the moved rules:
  - Connect Feedly rule: the callback is gone, so the code does not compile with it; owner check that no menu shows it.
  - Confirmation from the menus: owner check that Remove Feed and Remove Source in the Edit menu open the dialog.
  - Ellipsis rule: owner check of the menu titles Add Feed…, Import OPML… and Rename Folder….
  - Menus act on the selected row, and the three disabled rules: the `actions.rs` tests.
- Owner check: the menus on macOS (native bar) and on Linux.
- Owner check, check 2: on macOS, type N and L in the text field of the Add Feed dialog and the Rename Folder dialog.
  The keys must reach the field, and the menu items must not fire.
  If the owner confirms, the coordinator briefs the coding role for a follow-up commit.
  That commit moves the rule "The Article menu shows N on Next Unread and L on Mark All Read".
  If not, the step reports it, and Q2 goes to the owner.

### Step 8: `feat(slint): Add Quit, Refresh and the View menu`

- Files: Part 8.
- Tests: `save_session`, the two refresh commands, the Refresh action states, and the Refresh keys when disabled.
  Quit is always enabled, so it has no disabled key test.
- Done when, the spec move:
  - "The menu bar keeps Slint's `MenuBar`, and has four menus".
  - "File holds Quit, with the shortcut Control+Q."
  - "Refresh All has the shortcut Control+R."
  - "Refresh All sends `SyncCommand::RefreshAll`."
  - "Refresh Feed is disabled when no feed is selected."
  - "Refresh All and Refresh Feed are disabled while the sync state is running."
- Stays Planned: "Each action appears in one menu" (the sidebar item and Reset Pane Widths come later).
- Behavior lines to rewrite:
  - Menu bar: "The menu bar has one menu, File" is replaced by the four menus.
  - Refresh: "No part of the UI sends them" is replaced here by the Refresh rule that moves.
- Owner check: Quit saves the window, and a refresh starts and ends.
- Owner check on macOS: File > Quit (⌘Q) fires once and saves once.
  Command+Q already reaches the close handler there, so the check confirms it does not run the save twice.

### Step 9: `feat(slint): Keep wanted pane widths and limit the shown widths`

- Files: Part 9, with `ui/splitter.slint`.
- Tests: `layout.rs`, restore does not change saved widths, and the window resize check of Part 9.
- Done when, the spec move:
  - "The app keeps a wanted width for the sidebar and for the article list."
  - "At start, and when the window size changes, the shown widths are the wanted widths within the limits."
  - "Reset Pane Widths sets the wanted widths to 220 pixels and 320 pixels."
- Stays Planned:
  - "Reset Pane Widths has the shortcut Control+0. The sidebar item has the shortcut Control+Alt+S." (one rule, step 11).
  - The splitter move rule (the arrow key comes in step 10).
  - The Quit and close save rule (it names `sidebar_visible`, step 11).
- Behavior line to rewrite: Layout: "Dragging a splitter sets the width of the pane on its left" keeps only what is still true.
  It says the drag sets the wanted width of that pane within the limits.
  Step 10 replaces it.
- Owner check: drag a splitter at the minimum window size, grow the window, Reset Pane Widths.

### Step 10: `feat(slint): Move the splitters with the keyboard`

- Files: Part 10.
- Tests: window tests for the keys, the focus mark, the slider role and values, or owner check.
  The Tab order test is in step 12.
- Done when, the spec move:
  - "A splitter move, by drag or arrow key, starts from the shown width."
  - "Each splitter takes keyboard focus."
  - "A splitter has the slider role."
  - "A focused pane, and a focused splitter, show a focus mark".
- Stays Planned: "The app tracks the focused pane in its own property" (it also covers toolbar buttons, step 12).
- Behavior lines to rewrite:
  - Keyboard: the Left Arrow and Right Arrow line gets "while the pane scope has focus", and step 11 replaces it.
  - Sidebar: the focus border line is replaced here by the focus mark.
- Owner check: the focus mark in four styles.

### Step 11: `feat(slint): Hide and show the sidebar`

- Files: Part 11.
- Tests: the session key tests, window tests for Left Arrow and the focus rule.
- Named checks for the moved rules:
  - "Add Feed, Import OPML, Quit and Reset Pane Widths are always enabled": an `actions.rs` test.
  - "The Edit items stay enabled while the sidebar is hidden": an `actions.rs` test that has no sidebar input, and the owner check below.
  - "A key that runs an action follows the enabled state": the key tests of steps 7 and 8, and a test for the Reset key.
  - "Next Unread is disabled when no article is unread": an `actions.rs` test, and a test that Next Unread can select a feed that a hidden sidebar holds.
  - "Each action appears in one menu": owner check of the four menus.
  - "Each shortcut uses `Control`": owner check that the menus show Command on macOS and Control on Linux.
- Done when, the spec move:
  - "The sidebar can hide."
  - "Hiding the sidebar does not change the selection."
  - "Left Arrow does nothing while the sidebar is hidden."
  - "Hiding the sidebar sets the focused pane to the article list".
  - "Quit and window close save the wanted widths, `sidebar_visible`".
  - "The sidebar item is one item with no check mark."
  - "Next Unread is disabled when no article in any feed is unread."
  - "A key that runs an action follows the enabled state of the action."
  - "Reset Pane Widths has the shortcut Control+0. The sidebar item has the shortcut Control+Alt+S."
  - "Each action appears in one menu."
  - "Each shortcut uses `Control`".
  - "Add Feed, Import OPML, Quit and Reset Pane Widths are always enabled."
  - "The Edit items stay enabled while the sidebar is hidden."
- Owner check: hide and show with the menu, with Control+Alt+S, and with the focus in the sidebar.

### Step 12: `feat(slint): Add the toolbar with Lucide icons`

- Files: Part 12.
- Tests: `tooltip(name, &ActionState)`.
  Window tests, or owner check, for the Tab order and for the tooltip over a disabled button on the real toolbar.
  A check of the embedded icons: build with `cargo build --release -p r2s2`, then search the binary for a string unique to one icon.
  An example is the path data of `list-restart`.
  The search fails if the icons are loaded from a path.
- Done when, the spec move:
  - "The menus and the toolbar offer only these actions."
  - "Each action that already has a keyboard key or a context menu entry keeps it."
  - "An action that cannot run shows as disabled, in the menu and in the toolbar."
  - "The app tracks the focused pane in its own property".
  - Every Toolbar rule except the busy indicator rule.
- The Toolbar rules are these:
  - the toolbar, the seven buttons, Open in Browser, and the Sidebar button;
  - the accessible labels, the disabled tooltip, the reason texts, and no focus on a disabled button;
  - the key scope, the Tab order, the focus hand-back, Enter and Space, and the icons.
- The busy indicator rule is step 13.
- Behavior lines to rewrite:
  - Layout: "The window has no header over any pane, and no toolbar" says the window has a toolbar and no header, and step 14 replaces it.
  - Article view: the Open in Browser button line is replaced here.
- Owner checks: the toolbar in cupertino dark (check 3), tooltips on hover, Tab and Enter and Space.

### Step 13: `feat(slint): Show a busy indicator while a sync runs`

- Files: Part 13.
- Tests: the `ui_state` busy tests, and a window test or owner check.
- Done when, the spec move: "While the sync state is running, the right end of the toolbar shows a busy indicator."
- Owner check: start a refresh and watch the indicator.

### Step 14: `feat(slint): Add pane headers, compact rows and the unread dot`

- Files: Part 14.
- Tests: the Part 14 rows of the table.
- Done when, the spec move:
  - "The sidebar and the article list each have a header over their rows."
  - "An article row shows an unread dot".
  - "Sidebar rows and article rows are compact."
  - "With nothing selected, the list shows" (with the first-run texts and "No articles yet.").
- Owner check: the dot and the headers in four styles (check 3).

### Step 15: `feat(slint): Meet the contrast targets and set the text sizes`

- Files: Part 15.
- Tests: `text_on_accent` for the accents of the four styles, seen to fail when the lightness choice is inverted.
  A window test with `set_system_accent_color` can also read `Sel.text`, if the backend allows it.
- Owner check: the contrast pairs of the design page in four styles, with `slint-viewer` renders or on the screen.
  A render cannot fail by itself, so it is not a test.
- Done when, the spec move:
  - "The article body column has a maximum width".
  - "The window uses Slint's std-widgets".
  - "The window meets WCAG 2.2 level AA".
    It moves as written, because the spec lists its three gaps.
  - "The text of a selected row is black or white".
  - "The colors, the alpha values, the row and icon sizes".
- Behavior line replaced: the Sidebar accent line "The selected row shows in the accent color" gets the black or white text of a selected row.

### Step 16: `docs(slint): Record the main window behavior and its known gaps`

- For the documentation agent.
- Writes `docs/known-gaps.md` (the list above).
- Checks that each page of `README.md` and `docs/` that describes the window matches the code.
  No such page exists now, and `README.md` does not exist.
- Checks that the spec has no **Not built** rule left, and that no Behavior line names a changed line.
  One exception: "The Article menu shows N on Next Unread and L on Mark All Read".
  It stays Planned until the owner confirms check 2.
- Does not change the milestone row: the documentation role cannot write `docs/plan/`.
  The coordinator or the planning role sets the final status.
- The icon license is in the app tree since step 12.

### Parallel strands

None.
Step 2 edits `sync/mod.rs` and `app.rs`, and every later step edits `app.rs` or `main.slint`, so the steps run one after another.

## Risks

- Size.
  The rules are large for a "cleanup".
  The design page already says a plan can build design A first and keep the hideable sidebar for later.
  The owner chose design B.
  Steps 11 and 14 are the cheapest to cut: the hideable sidebar and the headers with the compact rows.
  Step 9 (the pane limit) and step 10 stay either way, because the 600 pixel minimum needs them.
- Nothing runs the `.slint` files today.
  Much of the new logic is in `.slint` bindings: Tab order, focus hand-back, key routing, colors.
  If step 1 shows that the testing backend cannot drive them, those checks are owner checks, and bugs there reach the review late.
- The Cargo patch for the testing backend may not exist in the Slint checkout, or may not match the patched `slint` crate.
  Step 1 then reports it, and the checks fall back to owner checks.
- A pure callback that Rust implements in a binding may not re-run when the window width changes.
  Part 9 gives a fallback.
- An OPML import of many feeds sends one pair for each `AddFeed`, so the busy indicator and the two Refresh buttons can flicker.
  Focus hand-back can fire many times.
  The spec fixes this behavior.
- `Quit` with `quit_event_loop` skips `on_close_requested`.
  The step calls `save_session` first, so the data is the same.
- The Slint testing backend and `with_debug_info(true)` add build cost to the test build.
- `ConnectFeedly` has no caller after step 7.
  The spec says the Feedly code stays.
  A later milestone can remove it or re-add an entry.
- The owner check of step 7 can raise Q2.
  The other steps do not depend on it.
- The three static drawings in the design page (tooltip, native menu, spinner frame) may differ from the real widgets.
- The coding agent writes `docs/spec/` only for the spec move of its step.
  The status change of the milestone row needs the planning role or the coordinator.

## Open questions

The owner answered Q1, Q3 and Q4.
Q2 stays open until the owner check of step 7.

### Answered

- Q1, a saved Unfiled folder: a second new session key, `selected_folder_source_id`, holds the source of a selected folder, and restore uses it.
  Part 5 plans it.
- Q3, the spec move: the coding agent moves the rules of its step, in the step's own commit.
  Delivery plans it.
- Q4, an empty list: "No articles yet." for a feed, folder or source with no articles.
  Step 14 builds it.

### Q2: What if the menu keys N and L fire in a text field? (only if the owner check of step 7 fails)

Options:

- A: The Article menu shows no key, and the `KeyBinding`s on the key scope stay.
  The spec rule "The Article menu shows N on Next Unread and L on Mark All Read" changes.
- B: Keep the keys in the menu, and make the dialogs swallow N and L in their text fields.
  The code is larger and each new text field needs it.
- C: Change the two keys to a shortcut with a modifier.
  This changes the Keyboard section.

Recommendation: A.
It keeps the keys and loses only the hint in the menu.
This question is asked only if the check fails.
