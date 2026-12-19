# Milestone 5: Star and mark as unread

Spec: `docs/spec/main-window.md`, the 16 **Not built** rules from "The Article menu has two more items, Star and Mark as Unread" to "A step that cannot move changes nothing".
They sit after the 7 rules of milestone 4.
Spec commits: `27874ef` (the rules, and two Behavior lines that are true today), `9ef8182` (the chosen look), `c63e7d2` (the owner's answers to three plan gaps: the no-feeds text, a step that cannot move, and the focus ring).
Design: `docs/design/star-unread/README.md`, commit `202e2d6`.
The owner chose the star after the date, the Star button, the star on a tile, and the Starred row in the list (its "Chosen" section).
Issues: [#2](https://github.com/mkrus/R2S2/issues/2) (mark an article as unread), [#3](https://github.com/mkrus/R2S2/issues/3) (star an article, and a list of starred articles).
Decision record: none (the project has none).
Branch: `feature/star-unread`, from `master` once `spec/m5-star-unread` and milestone 4 are merged into it.
The branch must hold the spec, the design record and this file.

## The request

Two issues, one area: the article list, the article view, the sidebar and the Article menu.

- #2: the user marks the open article as unread, and back.
- #3: the user stars the open article, sees the star in the list and in the view, and opens a list of all starred articles from a fixed sidebar row.

The owner's decisions are in the 16 rules and in the "Chosen" section of the design record.

## The problem

- The store has `articles.is_starred`, and nothing sets it.
  `row_to_article` reads it, and `ArticleRows` passes it to the row model, but no `.slint` file draws it.
- An article opens, and a click or a key step marks it read.
  No path marks an article unread.
- The selection is a feed, a folder or a source (`Selection` in `crates/r2s2-core/src/model/mod.rs`).
  No selection shows articles from all feeds.
- Next Unread ends on the open article when that article is the only unread one, because its scan wraps.
  Today the open article is always read, so this never shows.
- Restore at start opens the saved article through the click path, so it marks the article read.

## Depends on milestone 4

Milestone 4 is Planned and not built.
Milestone 5 starts after all five code steps of milestone 4 are merged into `master`.
The rules of milestone 5 name these parts of milestone 4:

- The O key and Return (m4 step 3): rule 1 names "N, L, O, S and U", and rule 14 names the Return rule.
- The Right Arrow rule (m4 step 1): rule 14 names the Star button in it.
- The title link and the body id (m4 step 5 and step 3): the date line of rule 14 sits under the new title.
- The rounded row with a 6 pixel left padding (m4 step 4): the star slot of rule 12 and the 180 pixel list of rule 13 are measured on that row.

The spec lines that rules 1 and 14 call "Planned, the O rule", "Planned, the Return rule" and "Planned, the Right Arrow rule" become Behavior lines when milestone 4 lands.
Each step of this milestone rewrites the Behavior line as milestone 4 wrote it.
The coding agent reads the text on `master`, not the quote in the rule.
The two milestones cannot run in parallel: both edit `main.slint`, `article_list.slint`, `article_view.slint`, `app.rs` and `ui_test.rs`.

## Scope

All 16 **Not built** rules, in 8 code steps and a docs step:

- Star: the store, the Article menu item, S, the star in the list row, and the 180 pixel list (rules 12 and 13, and part of rules 1 and 6).
- The remove dialog names the starred articles (rule 11).
- The Starred row, its list, and its saved selection (rules 8, 9, 10 and 15).
- The unstarred row that stays in the Starred list (rule 7).
- Mark as Unread, its counts, and the restore (rules 1 to 4).
- Next Unread skips the open article (rule 5).
- A step that cannot move changes nothing: the list and the view in step 5, the sidebar in step 7 (rule 16).
- The Star button in the article view (rule 14, and the rest of rule 6).

## Not in this milestone

- A button for Mark as Unread.
  The spec says it has none.
- A star or unread mark in a context menu, a drag, or a gesture.
- A search over starred articles.
- A rule for a date wider than "Dec 17, 2026" at the 180 pixel list.
  The design measured only that date.
  Owner check 1 reads the widest date in the real app.
- Screen reader support (AccessKit is off, see `docs/known-gaps.md`).
- A format pass: no step runs `cargo fmt`.
- A change to `docs/design/` (design records stay as made), and no change to the Slint checkout.

## Facts that shape the plan

Read in the code, not run.

- No schema change is needed.
  `articles.is_starred INTEGER NOT NULL DEFAULT 0` is in `migrate_v1` (`crates/r2s2-core/src/db/schema.rs`).
  `upsert_articles` does not touch `is_read` or `is_starred` on a conflict, and a new row takes the default 0.
  `ON DELETE CASCADE` on `articles.feed_id` deletes the articles of a removed feed, and `PRAGMA foreign_keys = ON` is set.
  The two Behavior lines that are true today need tests only.
- The Starred count is one `COUNT(*)` over `articles` with `is_starred = 1 AND is_read = 0`.
  `schema.rs` has indexes on folders and feeds only, so the count is a full scan of `articles`.
  `mark_read_and_update` runs on every click, J, K and N.
  So the full count runs only in `reload_sidebar` and in Mark All Read.
  Every other path moves `starred_unread` by a delta of 1, and only when the changed article is starred and its read state changes.
  The delta for Star and Unstar applies only when the article is unread.
  A partial index would be a schema change (`migrate_v5`).
  The plan adds none, and says so in "Risks".
- A new article is unstarred, so a sync never changes the Starred count.
  `UiUpdate` needs no new variant.
- `AppState` holds `selected: Selection`, `current_articles`, `selected_article`, `feed_unread` and `feed_model` (`app.rs`).
  `Selection` has four variants and is matched in `app.rs`, `actions.rs`, `ui_state.rs` and `crates/r2s2-core/src/logic/articles.rs`.
  The core matches in `logic/articles.rs` are in functions that the app does not call.
  The new variant `Selection::Starred` gets the arm that `Selection::Source(_)` has there.
- The sidebar is one `FeedList` of `FeedListItem` rows, with `SidebarKind` folder, feed and source.
  J, K and the arrows step on `feed_model` (`sidebar_step_target`).
  So the Starred row is a new `SidebarKind::starred` row at index 0 of `feed_model`, and the arrows, the accessible index and `ensure-row-visible` work as for any row.
  This is the "in the list" placement the owner chose.
- `build_feed_items` and `set_feed_unread` copy counts by matching `kind`, `source_id` and `id`.
  The Starred row uses `id` 0 and `source_id` 0, and the kind tells it apart.
- `select_article_in_window` shows an article and marks it read.
  The window callback `article-selected` runs it for a click, for J and K, and for Next Unread.
  Restore calls the same callback, which is why restore marks the article read.
- The list always holds the open article, after every step.
  `select_article_in_window` returns early when `current_articles` lacks the id.
  The restore loads the list with the saved id kept.
  `toggle_unread_filter` keeps the open article, for the Starred list too: from step 3 it passes the open id to `get_starred_articles` (as `keep` does for read rows), so an unstarred open article keeps its row through a use of the filter.
  `kept_unstarred` (step 4) keeps the other unstarred rows.
  So `toggle_star` and `toggle_read` read the open article from `current_articles`, and need no store read by id.
  `mark_read_and_update` already does so for the feed count.
- `reload_articles` keeps the read articles of the list (`keep`).
  A kept unstarred row of the Starred list is not read in general, and it is not in a query for starred articles.
  So the Starred list needs its own set of kept ids (`kept_unstarred`) that the load adds.
- `connect_next_unread` scans `current_articles` with a wrap.
  `next_unread_row_where` counts a row by `unread_count > 0`, and its search wraps back to the selected row.
- The pane scope in `main.slint` holds the `KeyBinding` items for N, L, the arrows, J and K (and O and Return after milestone 4).
  A toolbar button, a header button and a splitter sit inside it, so a key they reject reaches it.
- `view-scope` is declared after both splitters, so a Tab stop inside the view comes after the splitters.
  Rule 14 puts the Star button before the first splitter.
  `view-scope.capture-key-pressed` sets the pane to the view on every key.
  A key typed on the Star button would then change the focused pane, which rule 14 forbids.
  Both points are proved first in step 8.
- `HeaderButton` is the pattern for a focusable button: a `FocusScope` with `accessible-role: button`, the Space and Return keys, the focus ring `Sel.focus`, a `focus-released` callback, a `Tooltip`, and a `TouchArea` that takes every click.
- `SiteIcon` has the tile alphas that rule 15 names, and a fixed `rss.svg` glyph at 56%.
- Window tests drive the real window and read the element tree (`ui_test.rs`).
  `TestingWindow::mouse_cursor` exists in the Slint testing backend.
  The testing API (`internal/backends/testing/search_api.rs`) cannot call an inner callback.
  Its action call is `invoke_accessible_default_action`.
  The checkout is on the branch `feat/styled-text-block-quotes`, and its `AGENTS.md` has no rule for these files.
  The coding agent reads it before the first `.slint` change.
- `TestingWindow` text layout is a stub, so no window test can read the real width of a date.
  The widest date is an owner check.

## Design, by part

### Part 1: star, the list mark and the 180 pixel list (step 1)

Files: `crates/r2s2-core/src/db/queries.rs`, `crates/r2s2-core/src/db/mod.rs`, `ui/main.slint`, `ui/article_list.slint`, `ui/icons/lucide/star.svg` and `star-filled.svg` (new), `src/app.rs`, `src/actions.rs`, `src/ui_state.rs`, `src/layout.rs`, `src/ui_test.rs`, `README.md`, `docs/spec/main-window.md`.

- Core: `queries::set_starred(conn, article_id, starred: bool)`, with a `SqliteStore` wrapper.
  The `ArticleStore` trait stays as it is: the app calls `SqliteStore` directly, as it does for `mark_read`.
- The icons.
  `star.svg` is the Lucide `star`, copied from Lucide release 1.92.0, the release of the other copies.
  `star-filled.svg` is the same path with `fill="currentColor"`, a local variant.
  The design record's `icons/star.svg` was written from memory.
  The coding agent compares it with the release file, and the release file wins.
  The step needs a fetch from outside this computer, so it starts with owner step 0.
  The existing copies and the license stay.
- Window: `in property <bool> article-starred`, `in property <ActionState> star-action`, `callback toggle-star()`.
  The Article menu gets `MenuItem` "Star" or "Unstar" with `shortcut: @keys(S)` and `enabled: root.star-action.enabled`.
  The title follows `article-starred`, as `unread-filter-title` follows `unread-only`.
  A `KeyBinding` for `S` in the pane scope runs the same callback, while `star-action.enabled`.
  It works in every pane and while a toolbar button, a header button or a splitter has keyboard focus.
- Actions: `Actions.star` is `ActionState::when(selected_article.is_some())`, with no reason text.
  The spec says no tooltip gives a reason.
- App: `AppState::toggle_star() -> Option<bool>`.
  It reads the open article from `current_articles`, which always holds it.
  It saves, updates the entry of `current_articles`, calls `ArticleRows::set_starred` (a `row_changed`), and returns the new state.
  The handler calls `ui_state::refresh`.
  `AppState::open_flags()` gives the starred and read flags of the open article from `current_articles`, and `false, false` with no article open.
  `ui_state::refresh` sets `article-starred` (and, in step 5, `article-is-read`) and the Star and Mark as Unread titles from it, so the flags follow every change, and every close path resets them with no extra code.
  The paths that close an article are `show_selection`, `remove_feed_in_window`, `remove_source_in_window`, the Starred selection and `clear_selection`.
  Each runs `refresh` after the close.
- The row, in `article_list.slint`.
  The top line is the name box, the time, then the star slot.
  The slot is 18 pixels, and the star is a 14 pixel filled `star-filled.svg` 4 pixels from the slot start.
  The color is `row.meta-color`, so it is the selected-row text color on a selected row of the focused pane.
  The slot exists only while `item.is-starred`, so a starred row has its time 18 pixels further left.
  The name box yields: its width loses the slot, and the time is never clipped.
  With no time, the star follows the name and its 8 pixel gap.
  With no time and a hidden name, the star is at the start of the top line.
  The star has `accessible-role: none`.
  The accessible description lists "Unread", "Starred", the feed name, then the time or date, each only when it applies.
- Width: `PaneLayout::LIST_MIN` is 180, and `main.slint` `min-width` is 660px.
  `window_min_width()` stays the sum of the limits.
  Window tests that use 640 as the minimum change.

### Part 2: the remove dialog (step 2)

Files: `crates/r2s2-core/src/db/queries.rs`, `crates/r2s2-core/src/db/mod.rs`, `src/app.rs`, `src/ui_test.rs`, `docs/spec/main-window.md`.

- Core: `starred_count_for_feed(feed_id)` and `starred_count_for_source(source_id)`, each a `COUNT(*)` of `is_starred = 1`.
- `removal_text(kind, name, starred: i64)` adds one line before "This removes it from R2S2 only.".
  "N starred articles go with it." for 2 or more, "1 starred article goes with it." for one, and no line for none.
- `confirm_removal` reads the count from the store when it builds the dialog.
- The dialog height may need to grow for the extra line.
  `confirm_remove_dialog.slint` has `preferred-height: 170px`, and `center_dialog_on_parent` centers with the same numbers.
  The coding agent checks the text still fits, and reports the numbers it sets.
  The look is owner check 3.

### Part 3: the Starred row and its list (step 3)

Files: `crates/r2s2-core/src/model/mod.rs`, `crates/r2s2-core/src/db/queries.rs`, `crates/r2s2-core/src/db/mod.rs`, `crates/r2s2-core/src/logic/articles.rs`, `ui/types.slint`, `ui/feed_list.slint`, `ui/main.slint`, `ui/site_icon.slint`, `src/app.rs`, `src/actions.rs`, `src/ui_state.rs`, `src/ui_test.rs`, `README.md`, `docs/spec/main-window.md`.

- Core:
  `Selection::Starred`, and `get_starred_articles(also: &[i64])`, `unread_count_starred` and `mark_all_read_starred`.
  `also` holds the open article for a use of the filter, and the kept rows from step 4.
  `get_starred_articles` returns the starred articles and the articles of `also`, and uses `ORDER BY is_read ASC, published_at DESC`, as the other lists do.
  `logic/articles.rs` gets the `Source` arm for the new variant.
- Sidebar rows.
  `SidebarKind::starred`, and `FeedListItem` for it with `id` 0, `source_id` 0, the title "Starred" and the count.
  `build_feed_items` takes `starred_unread` and puts the row first, with one source and with several, and with no feeds.
  `selected_row()` gives `Some(0)` for `Selection::Starred`, or J and K from the Starred row break.
  `AppState.starred_unread` is set by `reload_sidebar` and by every path that changes a count (`set_feed_unread` keeps it, `mark_read_and_update`, `toggle_star` and `toggle_read` move it by a delta of 1 when the article is starred; `reload_sidebar` and Mark All Read run the full count).
  `sidebar_total_unread` is unchanged, so the total never counts the Starred row.
- The row look, in `feed_list.slint`.
  It uses the layout of a top-level folder: the 28 pixel slot, then a 24 pixel box with the tile, so the tile is at 36 and the title at 60 pixels.
  It has no chevron `TouchArea` and no context menu.
  `accessible-expandable` is true only for folder and source rows.
  `SiteIcon` gets `in property <image> glyph` (default `rss.svg`) and `in property <float> glyph-ratio` (default 0.56).
  The Starred tile is 20 pixels, radius 5, with the 14 pixel `star-filled.svg` (ratio 0.7).
  The alphas and the glyph color stay in `SiteIcon`, so there is one source for them.
  The title is regular weight, 13 pixels.
  The row is selected from a new property `selected-starred`, and it looks as a selected feed row in the focused pane and in another pane.
- The window: `in property <bool> selected-starred`, `callback starred-selected()`.
  A click runs `click-pane(0)`, `starred-selected()` and `open-first-article()`, as a feed row does.
  `show_selection` sets `selected-starred`.
  `on_navigate_sidebar` calls `invoke_starred_selected` for the new kind.
- The list.
  `load_articles` has a `Selection::Starred` arm.
  `hides_read_by_default` is false and `shows_feed_icons` is true for it.
  `selection_feed_ids` is every listed feed, and `selection_shows_feed` is false, because a new article is never starred.
  `list_header` gives "Starred" and the unread count of the list.
  `list_placeholder` gives "No starred articles." with feeds and no starred article, and "No unread articles." when the filter hides them.
  With no feeds it keeps "No articles yet.", also with the Starred row selected, so the existing `!has_feeds` check stays first.
- The actions.
  `ActionInputs` gets `starred_unread`.
  Next Unread is enabled with the Starred row selected only while a starred article is unread.
  Mark All Read is enabled, as for any selection.
  Refresh Feed, Remove Feed, Rename Folder and Remove Source stay disabled by their existing rules.
- Keys and rows.
  `next_unread_row` skips the Starred row, so N and L never jump into it.
  `next_unread_row_of_selection_kind` returns none for the Starred selection, so L never jumps out of it.
  `connect_next_unread` looks only in the Starred list for that selection.
  `mark_all_read` has a `Selection::Starred` arm over the starred articles.
  `connect_mark_all_read` stops after the mark for that selection.
- Removal.
  `remove_feed` reloads the list for `Selection::Starred`, and closes the open article when it belongs to the feed.
  `remove_source` reloads the list for `Selection::Starred`, keeps the selection, and closes the open article when it belongs to the source.
  `remove_source_in_window` closes the article in the window for that case.
  The feed ids of the source are read before the delete.
- Star and Unstar change the count of the Starred row at once, when the article is unread.
- Save and restore.
  The saved key `selected_starred` is "true" or "false".
  `save_selection` writes it, and selecting the Starred row writes the other keys with their none values, and clears `selected_article_id`.
  The test helper `saved_keys` in `app.rs` lists five keys and gets a sixth.
  `SavedSelection` gets `starred`, `restore_selection` checks it after the source, and `restore_saved_selection` calls `invoke_starred_selected`.
  No migration: `ui_state` is a key and value table, and a missing key means "false".
- The placeholder "No feeds yet. Use Add Feed or Import OPML." stays below the row.
  The coding agent checks it does not overlap the row at the minimum window height.

### Part 4: the unstarred row that stays (step 4)

Files: `crates/r2s2-core/src/db/queries.rs`, `crates/r2s2-core/src/db/mod.rs`, `src/app.rs`, `src/ui_state.rs`, `src/ui_test.rs`, `docs/spec/main-window.md`.

- Core: `mark_all_read_starred(also: &[i64])` marks the starred articles and the articles of `also`.
  `get_starred_articles` already takes `also`; the use of the filter adds `kept_unstarred` to the open id that step 3 already passes.
  The id list is a run of `?` placeholders.
- `AppState.kept_unstarred: HashSet<i64>`.
  `toggle_star` adds the article to it on Unstar while the Starred list is shown, and removes it on Star.
  `load_articles` passes it to the store and to `unread_view`, so the row stays through a sync, a feed removal and a reload.
- It resets in two places.
  A sidebar selection empties it.
  A use of the filter sets it to the open article alone, when that article is unstarred.
- The list header count, the Starred count and Next Unread skip a row that is not starred.
  `mark_all_read` marks the kept rows too, and `mark_all_read` never selects another row.
- A removal drops the row only through the foreign key, because the query then finds no article.
- A sync does not reload the Starred list (`selection_shows_feed` is false), so the row stays.

### Part 5: Mark as Unread, and a list step that cannot move (step 5)

Files: `crates/r2s2-core/src/db/queries.rs`, `crates/r2s2-core/src/db/mod.rs`, `ui/main.slint`, `src/app.rs`, `src/actions.rs`, `src/ui_state.rs`, `src/ui_test.rs`, `README.md`, `docs/spec/main-window.md`.

- Core: `queries::mark_unread(conn, article_id)`.
- Window: `in property <bool> article-is-read`, `in property <ActionState> mark-unread-action`, `callback toggle-read()`.
  The Article menu item is "Mark as Unread" on a read article and "Mark as Read" on an unread one, with `shortcut: @keys(U)`.
  `ui_state::refresh` sets `article-is-read` and the title from `AppState::open_flags()`, as it does for Star.
  A `KeyBinding` for `U` runs the same callback, with the same scope as S.
- App: `AppState::toggle_read() -> Option<bool>`.
  It reads the open article from `current_articles`, which always holds it.
  It saves, updates the entry and the row (`ArticleRows::set_read`), and recomputes the feed count.
  It moves the Starred count by a delta of 1 when the article is starred.
  The list header and the count of the selected row follow, because they read `current_articles` and `feed_unread`.
  The article stays open and the view does not change.
- Nothing marks an open article read, so an article set unread stays unread while open.
  A click on its own row, a key step from another row onto it, and Mark All Read mark it read through the existing paths.
- Restore.
  `select_article_in_window` takes a flag for whether the open marks the article read.
  `restore_saved_selection` calls it with "keep", and never changes the read state.
  The click, J, K, the arrows and N pass "mark".
- A list and view step that cannot move (part of rule 16).
  `connect_navigate_article` returns when the target row is the row of the open article, so nothing is selected again and nothing is marked read.
  It covers J, K, Up Arrow and Down Arrow in the list and in the view.
- Rules 1 to 4 move here, and rule 1 now covers S and U.

### Part 6: Next Unread (step 6)

Files: `src/app.rs`, `src/ui_test.rs`, `docs/spec/main-window.md`.

- The scan of the list skips the open article.
- The row search excludes the unread of the open article from the count of the rows that hold it: its feed row and its folder row.
  A row is a candidate only when it holds another unread article.
  Source rows and the Starred row are not candidates.
- The second step of `connect_next_unread` picks the first unread article of the new list after the jump.
  It remembers the id of the open article before the jump, and skips that id in the pick.
  The new list can hold the open article when the next row is a folder that holds its feed, and the open article can be unread.
  With no other unread article in the new list, nothing is selected.
- With no other unread article anywhere, N and the menu item stay enabled and do nothing.
- With the Starred row selected, N stays in the Starred list and skips the open article.
- The action "Next Unread" keeps its rule: it is disabled only when no article is unread.

### Part 7: a sidebar step that cannot move (step 7)

Files: `src/app.rs`, `src/ui_test.rs`, `docs/spec/main-window.md`.

- `on_navigate_sidebar` does nothing when the step target is the selected row, or is a source row.
- `sidebar_step_target` skips source rows in the direction of the step and never turns back, so the only ends are a new row or a source row at the end of the list.
- A click on the selected row still runs the selection and loads the list again.

### Part 8: the Star button (step 8)

Files: new `ui/star_button.slint`, `ui/article_view.slint`, `ui/main.slint`, `src/app.rs`, `src/ui_test.rs`, `README.md`, `docs/spec/main-window.md`.

Order: the component and the tree move, then the proof tests, then the rest.
Three points are read in the code and not run.

1. Tab order.
   `view-scope` comes after both splitters in `main.slint`.
   The plan moves the declaration of `view-scope` to just after `pane-scope`, before `sidebar-splitter`.
   The view does not overlap a splitter, so the draw order does not matter.
   The coding agent writes the Tab test first.
   It proves that the order is the pane scope, Mark All Read, the filter button, the Star button, the first splitter, the second splitter, and that no other order changes (the body text takes no Tab stop).
   If the move changes another stop, the step stops and the coordinator asks the owner.
2. Keys on the button.
   `view-scope.capture-key-pressed` sets the pane to the view on every key, and handles Left Arrow.
   With the Star button focused, that would change the pane.
   The capture handler gets a guard: it does nothing while `article-view.star-focused`.
   The coding agent proves with tests that, with the Star button focused and the list as the focused pane, J and K step the list, Left Arrow moves the pane to the sidebar, and no key changes the pane to the view.
3. Hiding.
   The button must hide, take no Tab stop, and release its focus, when the article closes.

Then the build:

- `StarButton` is a new component in `star_button.slint`, built on the `HeaderButton` pattern.
  It has `in property <bool> starred`, `in property <bool> shown` (bound to `has-article` by `ArticleView`), `callback clicked()`, `callback focus-released()`, and testable properties for its focus, tooltip name, word, star color, text color, fill and radius.
- Look: 28 pixels high, radius 6, padding 8 pixels left and 10 right.
  An outline `star.svg` and "Star" when not starred, a filled `star-filled.svg` and "Starred" when starred.
  The star is 14 pixels, the word is 12 pixels, with 5 pixels between them, both in the text color, also on hover.
  The hover fill is the text color at 12%.
  The pointer is the arrow, which is the default of `TouchArea`.
- Role: `accessible-role: button`, `accessible-label: "Star"`, `accessible-checkable: true`, `accessible-checked: root.starred`.
  The default accessible action runs `clicked`.
  The tooltip is "Star" or "Unstar", as the menu item.
- Focus: a `FocusScope` that is a Tab stop, with a ring of 2 pixels of `Sel.focus`, inset 2 pixels, with corners that follow the radius of 6.
  Space and Return run `clicked` and return accept.
  A click takes every press, so it does not reach the view's `TouchArea`, and it changes no pane and no selection.
- `ArticleView` gets `in property <bool> starred`, `callback toggle-star()`, `callback star-focus-released()` and `out property <bool> star-focused`.
  Under the title, one `HorizontalLayout` of 28 pixels holds the date at the left and the button at the right edge of the column.
  The button keeps its element and hides with the content, as `HeaderButton` keeps its element and uses `changed enabled`.
  The `ScrollView` is `visible: root.has-article`, so the button is not visible, and a hidden item takes no Tab stop.
  The line is 28 pixels high while an article is open.
  Proof 3 below tests that it is not visible, not a Tab stop and not found by an accessible search while hidden.
  With no date, the line holds the button alone.
  The button is outside the click area of the title.
  A `changed shown` inside `StarButton` (as `changed enabled` in `HeaderButton`) runs `focus-released` when `scope.has-focus`, so the element is still there when the handler runs.
  If the button cannot stay and hide, or the release does not run, proof 3 fails and the step stops.
- `main.slint` binds `starred: root.article-starred`, runs `root.toggle-star()` for the click (no `click-pane`), and runs `scope.focus()` for the focus release.
- No new `S` code: the button calls the same callback as the item and the key.

## Schema

No change.
No migration.
`is_starred` exists, and no code reads or sets it today except the row model.
One new saved key, `selected_starred`, goes into the existing `ui_state` table.
A missing or invalid value reads as "false", so an older database needs no step.

## API

No public API, no new setting and no new environment variable.
No runbook changes, and the project has no runbooks.
New core items, all inside the workspace:

- `Selection::Starred`.
- `SqliteStore` methods: `set_starred`, `get_starred_articles`, `unread_count_starred`, `mark_all_read_starred`, `mark_unread`, `starred_count_for_feed`, `starred_count_for_source`.
- `UiUpdate` and `SyncCommand` do not change.

New window items:

- `SidebarKind::starred`, `selected-starred`, `starred-selected()`.
- `article-starred`, `article-is-read`, `star-action`, `mark-unread-action`, `toggle-star()`, `toggle-read()`.
- `StarButton`, and `ArticleView` gets `starred`, `toggle-star()`, `star-focus-released()` and `star-focused`.

## Privacy

No new data leaves the computer.
The star state and the read state stay in the local database.
No step reads the owner's database, and no test uses it.

## Planning flags (profile)

- Schema change: none, and no `migrate_v5`.
  A partial index on `is_starred` is not planned (see "Risks").
- Slint version change: none.
  `MenuItem` titles that follow a property, `KeyBinding`, `FocusScope` and `Tooltip` are in use today.
- New tokio API: none.
- Saved key: `selected_starred`, in an existing table.
- A write-path exception.
  The profile gives `README.md` and `docs/` outside `docs/spec/` to the documentation role.
  Steps 1, 3 and 5 edit `README.md`, and step 8 may edit `docs/known-gaps.md`, as milestones 2 to 4 did, because `AGENTS.md` says "Docs follow code".
  The brief for the coding agent must say so.
- A second exception: a rule that two steps make true.
  Rule 1 (S in step 1, U in step 5), rule 16 (the list and the view in step 5, the sidebar in step 7) and rule 6 (the flag, the row mark and the accessible description in step 1, the count in step 3, the view in step 8) stay Planned until their last step.
  The earlier step adds a Behavior line for the part it makes true.
  These lines come from no whole Planned rule, so they are a named exception to the Coding write path.
  The coordinator names them in the step brief.
  The last step replaces them with the rule.
- An owner step before step 1: the fetch of the Lucide `star.svg`.

## Tests that must exist

Each test lives in the `#[cfg(test)]` module of its file.
Window tests are in `crates/r2s2-slint/src/ui_test.rs`.
Tests that need `AppState` are in `src/app.rs`.
Store tests are in `crates/r2s2-core/src/db/queries.rs` and use `open_in_memory`.
"Fails when" names the change that makes the test fail.
The coding agent runs each new test against the old code, or against that change, and sees it fail.
A test of a line that is true today (the sync row of step 1 and the first two rows of step 2) fails against a small change that breaks the code, such as an upsert that also writes `is_starred`.

### Step 1: star and the list mark

| Test | Fails when |
|---|---|
| `set_starred_sets_and_clears_the_flag_and_keeps_is_read` | the update touches `is_read`, or the flag does not store |
| `a_sync_upsert_keeps_is_read_and_is_starred` (core, with an article that is read and starred) | the upsert resets either flag |
| `a_new_article_is_unread_and_unstarred` | it guards the schema default and the upsert: the insert sets `is_read` or `is_starred` from the feed, or the column default changes |
| `s_stars_the_open_article_and_s_again_unstars_it_and_the_flag_is_saved` | the key is not bound, or nothing saves |
| `s_works_in_every_pane_and_while_a_toolbar_button_a_header_button_or_a_splitter_has_focus` | the binding checks the pane, or a focus holder takes the key |
| `s_does_nothing_with_no_article_open_and_while_the_item_is_disabled` | the `enabled` check is missing |
| `s_does_not_change_the_focused_pane_or_the_selection` | the handler selects a row |
| `s_works_after_a_click_in_the_body_text` | the selectable text takes the key |
| `the_article_menu_item_is_star_then_unstar_with_the_key_s` | the title does not follow the state, or the shortcut is missing |
| `with_no_article_open_the_menu_item_is_star_and_disabled` | the title or `enabled` is wrong |
| `the_menu_keys_are_n_l_o_and_s_with_no_control_and_the_other_shortcuts_use_control` | the S item gets `Control + S`, or the S item loses its shortcut |
| `the_star_title_and_article_starred_follow_the_open_article_and_reset_on_every_close_path` (one case each: a sidebar selection, `remove_feed_in_window`, `remove_source_in_window`, the Starred selection, `clear_selection`) | a path leaves the flag set |
| `a_starred_row_shows_a_14_pixel_star_in_an_18_pixel_slot_4_pixels_from_the_slot_start` | a size or an offset differs |
| `an_unstarred_row_has_no_star_and_its_time_is_where_it_was` | the slot stays on an unstarred row |
| `a_starred_row_has_its_time_18_pixels_further_left_and_the_stars_of_dated_rows_share_one_column` | the time does not move, or the column is ragged |
| `the_feed_name_yields_to_the_slot_and_the_time_is_never_clipped` (at the 180 pixel list, with icons) | the name keeps its room, or the time is cut |
| `a_starred_row_with_no_date_puts_the_star_after_the_name_and_the_8_pixel_gap` | the star goes to the right edge |
| `a_starred_row_with_no_date_and_a_hidden_name_puts_the_star_at_the_start_of_the_line` | the star keeps a gap |
| `the_star_color_is_the_secondary_color_and_the_selected_text_color_on_a_focused_selected_row` | a color is wrong, in light and in dark |
| `the_star_has_no_accessible_role_and_the_row_description_lists_unread_starred_name_then_time` (all eight combinations) | the order or a part is wrong |
| `the_list_minimum_is_180_and_the_window_minimum_is_660_and_main_slint_agrees` | `LIST_MIN`, the sum or `min-width` is not updated |
| `the_list_shrinks_first_down_to_180_and_the_sidebar_is_180_at_the_minimum_window` | `LIST_MIN` is 160 or 170 |
| `a_saved_window_width_below_660_is_raised_to_660` | `raise_to_minimum` is not updated |

The tests of `layout.rs` and the toolbar tests that resize to 640 change to the new numbers.
The coding agent lists each one in the step report with its reason.

### Step 2: the remove dialog

| Test | Fails when |
|---|---|
| `removing_a_feed_deletes_its_articles_starred_ones_included` (core) | the foreign key is off |
| `removing_a_source_deletes_its_feeds_and_their_starred_articles` (core) | the cascade stops |
| `starred_count_for_feed_and_for_source_count_only_starred_articles` | the query counts every article |
| `the_remove_feed_dialog_names_n_starred_articles_for_two_or_more` | the line is missing |
| `the_remove_feed_dialog_says_1_starred_article_goes_with_it_for_one` | the plural is not handled |
| `the_remove_dialog_with_no_starred_article_is_as_it_was` | the line shows with a zero |
| `the_count_line_comes_after_the_lines_that_say_what_goes_and_before_this_removes_it_from_r2s2_only` | the order is wrong |
| `the_remove_source_dialog_counts_the_starred_articles_of_all_its_feeds` | only one feed is counted |
| `the_dialog_count_is_read_when_the_dialog_opens_and_not_when_the_user_clicks_remove` | the count is a constant |

### Step 3: the Starred row

| Test | Fails when |
|---|---|
| `starred_articles_are_listed_unread_first_then_by_date_from_every_feed` (core) | the order or the join is wrong |
| `get_starred_articles_with_extra_ids_returns_starred_and_those_articles_in_one_order` (core) | the order splits or an id repeats |
| `unread_count_starred_counts_unread_starred_articles_only` | read or unstarred rows count |
| `the_starred_row_is_the_first_sidebar_row_with_one_source_with_several_and_with_no_feeds` | it is missing in one case |
| `the_starred_row_has_no_chevron_no_context_menu_and_a_collapsed_source_never_hides_it` | it behaves as a source |
| `the_total_unread_count_does_not_include_the_starred_count` | an article counts twice |
| `the_starred_row_shows_its_unread_count_and_hides_it_at_zero` | the count is wrong |
| `a_click_on_the_starred_row_selects_it_shows_every_starred_article_and_opens_the_first_unread_else_the_top_one` | the click path differs from a feed row |
| `the_starred_row_is_selectable_and_reports_its_selected_state` (accessible) | the role or the state is missing |
| `the_starred_row_looks_as_a_selected_feed_row_in_the_focused_pane_and_in_another_pane` | a color is wrong |
| `the_starred_row_is_32_pixels_with_the_tile_at_36_and_the_title_at_60_with_one_source_and_with_several` | a column moves |
| `the_starred_tile_is_20_pixels_radius_5_with_a_14_pixel_star_and_the_feed_icon_alphas` | the tile has its own alphas |
| `the_starred_glyph_color_is_secondary_and_the_selected_text_color_on_a_focused_selected_row` | the colors are wrong |
| `the_starred_title_is_regular_weight_at_13_pixels` | it is bold |
| `a_feed_row_tile_and_glyph_are_unchanged_after_the_site_icon_change` | `SiteIcon` defaults changed |
| `j_k_and_the_arrows_reach_the_starred_row_first_and_it_is_scrolled_into_view` | the row is not in the order |
| `j_with_nothing_selected_selects_the_starred_row` | `step` or `sidebar_step_target` starts at the first feed row, or `selected_row()` gives `None` for the Starred selection |
| `unstar_of_the_open_article_in_the_starred_list_then_a_use_of_the_filter_keeps_its_row_and_s_still_stars_it_again` | the filter load does not pass the open id to `get_starred_articles` |
| `the_starred_list_shows_all_starred_articles_by_default_and_the_filter_works_on_it` | the default is unread only |
| `each_selection_of_the_starred_row_sets_the_default_again` | the filter state stays |
| `the_starred_list_header_shows_starred_and_the_unread_count` | the header is "No selection" |
| `the_starred_rows_show_the_feed_icon_of_each_article` | `shows_feed_icons` is false |
| `the_starred_list_placeholders_are_no_starred_articles_and_no_unread_articles` (with feeds) | a text is wrong |
| `with_no_feeds_the_starred_selection_shows_no_articles_yet` | the Starred text wins over the no-feeds text |
| `with_no_feeds_the_starred_row_is_shown_and_the_no_feeds_text_is_below_it_at_the_minimum_height` | the text overlaps the row |
| `next_unread_on_the_starred_row_stays_in_the_list_and_is_disabled_when_no_starred_article_is_unread_with_the_reason` | N leaves the list |
| `n_and_l_never_jump_into_the_starred_row_from_a_feed` | `next_unread_row` offers it |
| `l_on_the_starred_row_marks_every_shown_article_read_and_selects_no_other_row_and_no_article` | the row jumps |
| `the_menu_and_the_toolbar_actions_for_the_starred_selection_follow_the_existing_disabled_rules` | Remove Feed or Refresh Feed enables |
| `star_and_unstar_change_the_starred_count_at_once_when_the_article_is_unread` | the count waits for a reload |
| `a_click_or_a_key_step_that_reads_a_starred_article_lowers_the_starred_count_by_one_and_an_unstarred_article_changes_nothing` | the delta is missing, or applies to an unstarred article |
| `mark_all_read_of_a_feed_a_folder_a_source_and_the_starred_row_each_set_the_starred_count_to_the_full_count` | a path skips the recount |
| `a_sidebar_reload_sets_the_starred_count_to_the_full_count` | `reload_sidebar` keeps the old count |
| `the_starred_count_after_each_path_equals_a_full_count_of_the_store` | a delta drifts |
| `the_click_and_key_read_paths_move_the_starred_count_by_a_delta_and_do_not_recount` (the stored data holds one more starred unread article than `starred_unread` says; after a click on a starred unread article the count is the old count minus one, not the full count) | the click path runs the full count |
| `star_and_unstar_on_a_read_article_change_no_starred_count` | the delta applies to a read article |
| `removing_a_feed_with_the_starred_row_selected_reloads_the_list_and_closes_the_article_of_that_feed_only` | the list keeps the articles |
| `removing_a_source_with_the_starred_row_selected_keeps_the_selection_and_selected_starred_true_and_closes_the_article_of_that_source_only` | the selection clears |
| `a_sync_that_adds_articles_does_not_reload_the_starred_list` | the list reloads |
| `selecting_the_starred_row_saves_selected_starred_true_clears_the_other_keys_and_the_saved_article` | a key stays |
| `selecting_any_other_row_saves_selected_starred_false` | the key stays "true" |
| `a_missing_or_invalid_selected_starred_means_false` | a bad value selects the row |
| `restore_checks_the_feed_then_the_folder_then_the_source_then_the_starred_row` | the order is wrong |
| `restore_selects_the_starred_row_and_no_article` | an article opens |
| `removing_a_source_that_clears_the_selection_sets_the_six_saved_keys_to_none` | the old test, with five keys, passes |
| `the_sidebar_rows_are_32_pixels_apart_with_the_starred_row_first` | the first row differs |

Existing tests that index `feed_model` or the sidebar rows from 0 shift by one row.
The coding agent lists each one in the step report with its reason.

### Step 4: the row that stays

| Test | Fails when |
|---|---|
| `unstar_in_the_starred_list_keeps_the_row_and_shows_it_unstarred` | the row leaves at once |
| `the_kept_row_is_not_counted_in_the_header_or_the_starred_count` | it counts |
| `reading_the_kept_row_by_a_click_changes_no_starred_count_and_no_header_count_but_changes_the_feed_folder_source_and_total_counts` | a count is wrong |
| `n_skips_the_kept_row` | N selects it |
| `star_on_the_kept_row_stars_it_again_and_it_counts_again` | it stays unstarred |
| `while_the_unstarred_article_is_open_a_use_of_the_filter_keeps_its_row_and_j_and_k_step_on_from_it` | the row leaves |
| `when_it_is_no_longer_open_the_row_leaves_at_the_next_use_of_the_filter` | the row stays |
| `both_leave_the_list_at_the_next_selection_of_a_sidebar_row` | the set survives a selection |
| `the_open_article_stays_in_the_view_when_its_row_leaves` | the view clears |
| `a_sync_keeps_the_kept_row` | a reload drops it |
| `a_feed_removal_removes_the_kept_row_only_when_the_article_belongs_to_the_feed` | the row goes for another feed |
| `a_source_removal_removes_the_kept_row_only_when_the_article_belongs_to_the_source` | the same |
| `mark_all_read_on_the_starred_list_marks_the_kept_row_too_and_no_row_keeps_the_unread_look` | the row stays unread |
| `the_unread_filter_with_a_kept_unread_row_keeps_it_through_the_same_rules` | `unread_view` drops it |
| `the_layout_header_count_is_the_unread_starred_articles_of_the_list` | `list_header` counts the kept unstarred row |

### Step 5: Mark as Unread

| Test | Fails when |
|---|---|
| `j_k_up_and_down_on_the_first_or_the_last_row_of_the_list_select_nothing_again_and_leave_an_unread_open_article_unread` | the clamped step re-selects the row |
| `the_same_steps_in_the_article_view_change_nothing` | the view path selects again |
| `a_step_that_cannot_move_marks_no_article_read_and_keeps_the_kept_rows` (a kept read row under the filter, a kept unstarred row) | the list reloads |
| `mark_unread_sets_the_flag_and_keeps_is_starred` (core) | the update touches the star |
| `u_marks_the_open_article_unread_and_u_again_marks_it_read_and_both_are_saved` | the key is not bound, or nothing saves |
| `u_works_in_every_pane_while_a_toolbar_button_a_header_button_or_a_splitter_has_focus_and_after_a_click_in_the_body_text` | a focus holder takes the key |
| `u_does_nothing_with_no_article_open_and_while_the_item_is_disabled` | the `enabled` check is missing |
| `u_does_not_change_the_focused_pane_or_the_selection` | the handler selects a row |
| `the_menu_item_is_mark_as_unread_on_a_read_article_and_mark_as_read_on_an_unread_one` | the title is fixed |
| `with_no_article_open_the_menu_item_is_mark_as_unread_and_disabled` | the title or `enabled` is wrong |
| `the_menu_keys_are_n_l_o_s_and_u_with_no_control` | the U item gets `Control + U` |
| `article_is_read_and_the_title_reset_on_every_close_path` (the five paths of step 1) | a path leaves the flag set |
| `mark_as_unread_has_no_button_and_no_tooltip_reason` | a control or a reason exists |
| `the_article_stays_open_and_the_view_does_not_change` | the article closes |
| `the_row_gets_the_unread_look_and_the_read_look` | the row model is not updated |
| `every_count_changes_at_once_feed_folder_source_total_and_the_starred_row_when_starred` | a count waits for a reload |
| `u_on_a_starred_article_moves_the_starred_count_by_one_and_on_an_unstarred_article_not_at_all` | the delta is wrong |
| `u_on_the_kept_unstarred_row_changes_no_starred_count_and_no_header_count_but_changes_the_feed_folder_source_and_total_counts` | a count is wrong |
| `the_header_count_and_the_selected_row_count_follow_the_open_article` | a count lags |
| `an_article_set_unread_stays_unread_while_open_and_when_another_article_opens` | the open marks it read |
| `a_click_on_its_own_row_a_key_step_from_another_row_onto_it_and_mark_all_read_mark_it_read` | a path is missing |
| `mark_all_read_on_the_starred_row_marks_the_open_article_read_and_selects_no_article` | the article stays unread |
| `restore_opens_the_saved_article_and_leaves_its_read_state_as_saved` (read and unread) | restore marks it read |
| `restore_keeps_the_saved_read_article_in_a_filtered_list` | the kept read article leaves |

### Step 6: Next Unread

| Test | Fails when |
|---|---|
| `next_unread_never_selects_the_open_article_and_the_wrap_skips_it` | the scan ends on it |
| `next_unread_goes_to_the_next_row_with_another_unread_article_and_never_back_to_the_open_one` | the row search wraps to it |
| `after_the_jump_to_a_folder_that_holds_the_feed_of_the_open_article_the_pick_skips_the_open_article` (the open article is unread by U, its feed is in the next folder row, which has another unread article) | the pick after the jump takes the first unread article, which is the open one |
| `after_that_jump_with_no_other_unread_article_in_the_folder_nothing_is_selected_and_the_open_article_is_not_chosen` | the pick falls back to the open article, or to the first row, when no other article is unread |
| `next_unread_with_no_other_unread_article_stays_enabled_and_does_nothing` | the item disables, or the list reloads |
| `next_unread_on_the_starred_row_stays_in_the_starred_list_and_skips_the_open_article` | N leaves the list |
| `a_folder_row_whose_only_unread_article_is_the_open_one_is_not_a_candidate` | the folder count is not reduced |
| `a_source_row_and_the_starred_row_are_never_candidates` | the search offers one |

### Step 7: a sidebar step that cannot move

| Test | Fails when |
|---|---|
| `in_the_sidebar_up_on_the_starred_row_and_down_on_the_last_row_do_not_select_reload_or_close_the_open_article` | the row is selected again |
| `a_sidebar_step_that_skips_source_rows_and_ends_on_a_source_row_at_the_end_selects_nothing_and_changes_nothing` | the source end reloads |
| `a_sidebar_skip_never_turns_back_onto_the_selected_row` | the skip wraps back |
| `a_click_on_the_selected_sidebar_row_still_loads_the_list_again` | the click is treated as a step |
| `a_sidebar_step_that_moves_still_selects_the_row_and_shows_its_list` | the guard blocks a real step |

### Step 8: the Star button

The order is: the component and the tree move, then the proof tests, then the rest.

| Test | Fails when |
|---|---|
| `tab_walks_the_pane_scope_mark_all_read_the_filter_button_the_star_button_then_the_splitters_and_shift_tab_walks_back` (proof 1; the existing Tab test, rewritten) | the view is after the splitters |
| `the_body_text_and_the_title_take_no_tab_stop_after_the_move` | the move adds a stop |
| `with_the_star_button_focused_and_the_list_the_focused_pane_j_and_k_step_the_list_and_left_arrow_moves_the_pane_to_the_sidebar` (proof 2) | the capture handler changes the pane |
| `no_key_on_the_star_button_makes_the_view_the_focused_pane` | the guard is missing |
| `with_no_article_open_the_button_is_not_visible_takes_no_tab_stop_and_is_not_found_by_an_accessible_search` (proof 3) | the hidden element is reachable |
| `when_the_article_closes_while_the_button_has_focus_the_keyboard_focus_goes_to_the_key_scope` (proof 3) | the release does not run before the element hides |

Then the rules:

| Test | Fails when |
|---|---|
| `the_button_shows_only_while_an_article_is_open_and_the_layout_does_not_shift_between_its_two_states` | the line height or the date x changes |
| `the_date_and_the_button_share_one_28_pixel_line_with_the_button_at_the_right_edge_of_the_column` | a size or an edge is wrong |
| `with_no_date_the_line_holds_the_button_alone` | the date keeps a gap |
| `the_button_is_outside_the_click_area_of_the_title` | it overlaps the title |
| `not_starred_shows_an_outline_star_and_star_and_starred_shows_a_filled_star_and_starred` | a word or a glyph is wrong |
| `the_star_is_14_pixels_the_word_12_pixels_5_pixels_apart_with_8_and_10_pixel_padding` | a size differs |
| `the_star_and_the_word_are_in_the_text_color_and_stay_so_on_hover` | the hover changes the text |
| `the_button_is_28_high_radius_6_with_a_12_percent_fill_on_hover` | a value differs |
| `the_pointer_over_the_button_is_the_arrow` (`mouse_cursor`, or owner check 9) | the cursor is the hand |
| `the_tooltip_is_star_or_unstar_as_the_menu_item` | the text is fixed |
| `the_role_is_button_the_label_is_always_star_and_checked_follows_the_state` | the label follows the word |
| `a_click_on_the_button_runs_star_and_changes_no_pane_and_no_selection` (from the sidebar, the list and the view) | the click path selects a pane |
| `the_default_accessible_action_runs_star` | the action is missing |
| `enter_space_and_return_on_the_focused_button_run_star_once_and_return_does_not_run_open_in_browser` | the scope runs Return too |
| `n_l_o_s_u_j_k_and_the_arrows_work_while_the_star_button_has_focus` | a key is swallowed |
| `left_and_right_arrow_with_the_button_focused_move_the_pane_focus_and_j_k_act_on_the_pane_that_last_had_focus` | the pane changes at a key |
| `the_star_button_ring_is_2_pixels_of_the_focus_color_inset_2_pixels_with_corners_of_radius_6` | the ring is missing, a capsule, or a wrong inset |
| `a_click_on_the_view_outside_the_body_text_and_the_button_still_makes_it_the_focused_pane` | the exception is too wide |
| `a_title_of_three_lines_and_a_view_of_290_pixels_keep_the_button_inside_the_column` | the button overflows |
| `the_date_line_follows_the_title_link_look_of_milestone_4_with_no_overlap` | the layout breaks the title |

### Checks that only the owner can do

The window tests read the element tree, not pixels (profile "Tests").
The coding agent does not run `cargo run`.

0. Before step 1 (owner step): approve the fetch of `star.svg` from Lucide release 1.92.0, as the owner approved the earlier fetches.
   The coding agent compares the 13 existing copies and the license with that release first, and stops if they differ.
   The alternative is that the owner puts the file in the worktree.
1. Step 1: the star in the row, in light and dark, selected in a focused pane, selected in another pane, and unselected.
   The filled glyph takes the color (`colorize` with a fill is not tested in the app).
   The stars of dated rows share one column.
   At the minimum list width of 180 pixels with a folder selected, find the widest date text of the 12 months, such as "May 28, 2026".
   The date is not clipped, and the star does not hang past the pane edge.
   If a date is clipped, the owner decides (see "Risks").
   Then the macOS dialog check: with the Add Feed dialog open and a text field focused, type S.
   The main window does not change.
2. Step 1: the minimum window width is 660, and a window saved at 650 opens at 660.
3. Step 2: the remove dialog for a feed and for a source with starred articles.
   The extra line is not clipped, and the dialog is centered.
4. Step 3: the Starred row in light and dark, focused and not focused, with one source and with several.
   The tile and the star, the count, the columns at 36 and 60 pixels.
   A long sidebar: the row scrolls with the list.
   A click opens the first unread article.
   The "No feeds yet" text below the row.
   Quit with the Starred row selected, start again: the row is selected.
5. Step 4: Unstar on the Starred list keeps the row, shown unstarred.
   The filter or a click on another row drops it.
   The counts do not count it.
6. Step 5: U and the menu item, in the list and with the sidebar focused.
   The dot returns on the open row, the counts change, N does not reopen the article.
   Quit with an article marked unread, start again: it is open and still unread.
   The dialog check for U, as for S.
   With an article set unread by U on the last row, press J: it stays unread.
7. Step 6: with an article set unread by U, press N: it never reopens that article, also when the next row is a folder that holds its feed.
8. Step 7: in the sidebar, Up on the Starred row and Down on the last row do nothing: the open article stays, and a kept row stays.
9. Step 8: the button in light and dark.
   Hover fill, no change of the text color, the arrow pointer (if no test reads it), and the focus ring look.
   Tab reaches it after the filter button.
   Keys with the button focused.
   A narrow view of 290 pixels, a long title, and an article with no date.
   A click on it does not change the focused pane.
10. Step 9: the owner retakes `docs/screenshots/main-window-light.png` and `main-window-dark.png`.
   They show the list rows and the sidebar, which change.

## Progress

Create these tasks, one set for each step `s1` to `s9`.
The build, verify and report tasks carry `metadata.stage` and `metadata.step`.

| Task | `metadata.stage` | `metadata.step` |
|---|---|---|
| Build step N | `build` | `sN` |
| Verify step N (gate, owner checks listed) | `verify` | `sN` |
| Report step N | `report` | `sN` |

The review loop creates its own review task, with `metadata.stage` `review`.
The coordinator then sets that task's `metadata.step` with one `TaskUpdate`.
Step 9 has a build task for the documentation agent, and a report task.
Step 1 waits for owner step 0.
Step 9 starts only after the owner reports owner checks 1, 4 and 9.

Parallel strands: none.

- Every step edits `app.rs`, `ui_test.rs` and the same spec file.
- Step 2 touches only the removal code and core queries, and it needs only step 1.
  It could run beside step 3.
  The merges of `app.rs`, `queries.rs` and `ui_test.rs` cost more than the time it saves.
- Steps 3, 4 and 5 share `load_articles`, `mark_all_read` and the count code, and each needs the one before it.
- Steps 6 and 7 touch different functions, but both edit the step code in `app.rs` and `ui_test.rs`.

## Delivery

Each step is one commit, on the branch `feature/star-unread`.
Each step passes the gate: `cargo test --workspace`, then `cargo clippy --workspace --all-targets` with no warnings for r2s2.
Before a push: `cargo build --release -p r2s2`.
Window tests do not work with `--release`, so the release build is only a build.
Nobody runs `cargo run`, reaches a real host (the icon fetch of owner step 0 is the one exception, and only with the owner's approval), or reads the owner's database.
No test opens a browser.
No step runs `cargo fmt`.
The owner pushes.

The spec move: each step moves the rules it makes true from Planned to Behavior, in its own commit.
It replaces the Behavior lines that the rules name.
Rule numbers follow the order of "Planned" after the rules of milestone 4:
(Rule 9 also holds the no-feeds text, and rule 14 the focus ring, as `c63e7d2` wrote them.)

1. S and U in the Article menu
2. Mark as Unread and Mark as Read
3. An unread article stays unread while open
4. Restore keeps the read state
5. Next Unread skips the open article
6. Star and Unstar
7. The unstarred row stays in the Starred list
8. The Starred row
9. The Starred row acts as a feed row
10. The saved selection of the Starred row
11. The remove dialog line
12. The star in the list row
13. The 180 pixel list
14. The Star button
15. The Starred row look
16. A step that cannot move changes nothing

### Step 1: `feat(slint): Star the open article with S and show it in the list`

- Files: Part 1.
- Tests: the step 1 table.
- Done when, the spec move: rules 12 and 13.
  Rule 13 rewrites the two Layout lines about 160 and 640.
  Rule 12 rewrites the Article list lines it names.
- Named exception: one new Behavior line for the S item and key, and one for the stored flag, the row mark and the accessible description of rule 6.
  The Article list line "Its accessible description is the feed name and the time or date, after "Unread" on an unread row." is rewritten here to "Unread", "Starred", the feed name, then the time or date.
  Step 8 checks that line when it moves rule 6.
  Rules 1 and 6 stay Planned.
  The lines that rule 1 names (the four Menu bar lines, the Toolbar splitter line, the Actions line) are rewritten to name S, and not yet U.
- Two Behavior lines that are true today get tests only: "A sync keeps `is_read` and `is_starred`", and (in step 2) "Removing a feed deletes its articles".
- `README.md`: the Keyboard table gets a row `S | Star or unstar the open article`.
  The window minimum, if the README names it, changes to 660.
- Owner step 0 before it.
  Owner checks: 1 and 2.
- First caller: the menu item and the key run `toggle-star`, which `app.rs` connects in this step.

### Step 2: `feat(slint): Name the starred articles in the remove dialog`

- Files: Part 2.
- Tests: the step 2 table.
- Done when, the spec move: rule 11.
  The Behavior line "Removing a feed deletes its articles" is true today and needs its test.
- Owner check: 3.
- First caller: `confirm_removal` reads the count.

### Step 3: `feat(slint): Add the Starred row and its list to the sidebar`

- Files: Part 3.
- Tests: the step 3 table.
- Done when, the spec move: rules 8, 9, 10 and 15.
  Rule 9 keeps the Layout line "With no feeds, the list shows "No articles yet."" as it is.
  They rewrite the Sidebar, Layout, Article list, Keyboard and Actions lines that they name.
- Named exception: the part of rule 6 that this step makes true (the Starred count follows Star and Unstar).
  Rule 6 stays Planned.
- `README.md`: a line for the Starred row, if the Features list names the sidebar.
- Owner check: 4.
- First caller: a click or a key step on the row, and the restore, run `starred-selected`.

### Step 4: `feat(slint): Keep an unstarred row in the Starred list`

- Files: Part 4.
- Tests: the step 4 table.
- Done when, the spec move: rule 7.
  It rewrites the Layout line "The count is the unread articles in the list shown."
- Owner check: 5.
- First caller: Unstar in the Starred list.

### Step 5: `feat(slint): Mark the open article as unread, and stop a list step that cannot move`

- Files: Part 5.
- Tests: the step 5 table.
- Done when, the spec move: rules 1, 2, 3 and 4.
  Named exception for rule 16: a new Behavior text for the list and the view, in the Keyboard lines it names.
  Rule 16 stays Planned until step 7, which adds the sidebar.
  Rule 1 now covers S and U.
  Rule 4 rewrites the two Sidebar lines.
  Rule 3 rewrites the Article list line about a click on a row, to the "from another row" wording of `c63e7d2`.
- `README.md`: the Keyboard table gets a row `U | Mark the open article as unread, or as read`.
- Owner check: 6.
- First caller: the menu item and the key run `toggle-read`.

### Step 6: `fix(slint): Never select the open article with Next Unread`

- Files: Part 6.
- Tests: the step 6 table.
- Done when, the spec move: rule 5.
  It rewrites the Keyboard and Actions lines it names.
- Owner check: 7.
- First caller: the existing N key and menu item.

### Step 7: `fix(slint): Do nothing when a sidebar step cannot move`

- Files: Part 7.
- Tests: the step 7 table.
- Done when, the spec move: rule 16, which step 5 began for the list and the view.
  It completes the Keyboard line and rewrites the Sidebar line that it names.
- Owner check: 8.
- First caller: J, K and the arrows in the sidebar, the existing keys.

### Step 8: `feat(slint): Add the Star button to the article view`

- Files: Part 8.
- Tests: the step 8 tables.
  The proof tests come first.
  The step stops if proof 1, 2 or 3 fails: nothing is built on it, and the coordinator asks the owner.
  The fallback for proof 1 is to move only the order of the date line, which needs a spec change, so the coding agent does not choose it alone.
- Done when, the spec move: rules 14 and 6.
  Rule 14 rewrites the Layout, Toolbar, Article view, Keyboard and Appearance lines it names, and the three lines that milestone 4 moved to Behavior (the Right Arrow, O and Return rules).
  Rule 6 is complete, and the three Behavior lines that steps 1 and 3 added for it go.
- `docs/known-gaps.md`: an entry if the focus ring of the Star button, or the unmeasured wide date, is not settled by the owner checks.
- Owner check: 9.
- First caller: the button runs `toggle-star`, the callback of the item.

### Step 9: docs

For the documentation agent.
It starts only after the owner reports owner checks 1, 4 and 9.
Files: `README.md`, `docs/known-gaps.md`, and any page that names the keys, the sidebar, the list rows or the view.

- `README.md`: check the Keyboard rows for S and U, and the Features list.
  The owner retakes the two screenshots in `docs/screenshots/`.
  The documentation agent cannot run the app.
- `docs/known-gaps.md`:
  - The entry about the screenshots also says that the rows and the sidebar have the old look until the owner retakes them.
  - The entry for the dialog check of N, L, O names S and U, only after the owner has run the checks and said the result.
  - The look of the star, the Starred row and the Star button is not tested in the real renderer, until the owner checks 1, 4 and 9.
  - The date width: the owner's result of check 1, if a date is clipped at 180 pixels.
- `docs/design/` stays as made.
- The milestone table row is not for this step: `docs/plan/` is outside the documentation role's write paths.
  The planning agent or the coordinator changes the row from "Planned" when the milestone lands.

## Risks

- Size.
  Sixteen rules, eight code steps.
  Steps 3 and 8 are the large ones.
  Step 3 changes `Selection`, the sidebar, the list, the actions, the keys, the removal paths and the saved keys.
  It also shifts the row index in many existing tests.
  The step-back check gives Proceed, because the rules are the owner's and each step is one reviewable change.
  A cheaper design for the Starred row would be a pinned row outside the list.
  The owner chose "in the list", and it is the cheaper of the two.
- The Star button can stop step 8.
  The tree move for the Tab order and the guard on the capture handler are read in the code, not run.
  If either proof fails, the owner decides.
- The wide date.
  The design measured "Dec 17, 2026" only.
  If the owner finds a clipped date at 180 pixels, the options are a wider minimum, a smaller star slot, or a rule that the star yields.
  That is a spec change, so it is the owner's.
- `colorize` of a filled SVG is not tested in the app.
  The design render shows it works in `slint-viewer`.
  Owner checks 1, 4 and 9 read it.
- The Starred count query scans `articles`, and no number is claimed for its cost.
  It runs only in `reload_sidebar` and Mark All Read; the per-article paths use a delta.
  A partial index on `is_starred` would need `migrate_v5`.
  The plan adds none.
  The owner can ask for it, with its cost, if a reload feels slow.
- Many paths change a count.
  Steps 3 and 5 add the places that move the Starred count by a delta.
  A wrong delta drifts until the next reload.
  The tests of steps 3, 4 and 5 name each path, and compare the delta with the full count.
- Next Unread now excludes the open article from the row counts.
  The folder row that holds it has the count of its feeds.
  The helper needs the folder of the feed, which `source_states` has.
- The row index of the sidebar changes by one.
  Existing tests that read `feed_model` from 0 change, and the report lists each.
- The unread filter and the kept rows share `keep`.
  Step 4 adds a second source of kept ids.
  The tests of step 4 cover the four ways a list loads: a selection, a filter use, a sync and a removal.
- Milestone 4 is not built.
  Milestone 5 must start after it, as the section "Depends on milestone 4" says.
  If the owner wants to build milestone 5 first, steps 1 and 2 could run, but rule 1 and the title line of rule 14 would need a spec rewrite.
- The plan did not run the app, read the owner's database, reach a host, or fetch the Lucide file.
  It did not run the proof points of step 8.

## Open questions

None.
The owner settled these in `c63e7d2`:

- With no feeds, the list shows "No articles yet." also with the Starred row selected (step 3).
- A step that cannot move changes nothing, in the sidebar, the list and the view (rule 16, step 7).
- The Star button ring is 2 pixels of `Sel.focus`, inset 2 pixels, with corners that follow the radius of 6 (step 8).
