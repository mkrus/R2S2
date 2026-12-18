# Milestone 3: Unread filter

Spec: `docs/spec/main-window.md`, the 13 **Not built** rules under "Planned > Unread filter".
Design: none.
The owner skipped the UI design stage, and a picture is the design.
It is `issue-4-reference.png`, and the owner said "something like this".
So it is a direction, and the spec rules fix the sizes.
Section "The reference picture" puts what a coder needs from it in words.
Issue: [#4](https://github.com/mkrus/R2S2/issues/4), "Item list should filter out read items by default".
Decision record: none (the project has no decisions folder).
Branch: `feature/unread-filter`, from `master` at `eb26da8`.
Spec commit: `777ada0`.

## The request

The issue title: "Item list should filter out read items by default".
The owner's decisions are in the spec rules.
A folder shows its unread articles only, and a button, a View item and a key switch it.
Mark All Read moves from the toolbar to the header of the article list.
Both pane headers get two lines.

## The problem

A folder or a source shows all its articles, with the unread ones first.
A long folder buries the unread articles under the read ones.
The list has no way to hide the read articles.
The article list and the sidebar headers have one line and are 32 pixels high.

## Scope

All 13 **Not built** rules, in this order of groups:

- Filter logic: the default by selection, the kept read articles, the date order, the open article, the scroll, the restore, the first unread article and the empty text.
- The View item and its key.
- Two-line headers of 52 pixels.
- Mark All Read in the header of the article list, and the toolbar with six buttons.
- The filter button, and the Tab, focus and click rules of both header buttons.

## Not in this milestone

- A saved filter choice.
  The spec says nothing is saved.
- A filter in the sidebar, or a filter by text.
- A star or search filter (the Actions section says they are not part of this area).
- Screen reader support (AccessKit is still off, see `docs/known-gaps.md`).
- A format pass: no step runs `cargo fmt`.
- A change to `docs/design/` (design records stay as made).

## The reference picture

The picture shows the header of the article list in the dark style, at about twice the real size.
A coder cannot open it in the build, so here is what it holds.

- The header is a little lighter than the pane, with a thin line at its bottom edge.
- At the left, two lines.
  The name ("Apple") is bold and in the text color.
  The count ("0 unread") is below it, smaller and in the secondary text color.
- At the right, one rounded group, like a capsule, with a thin light border and a fill a little lighter than the header.
  It holds two buttons side by side, with no line between them.
- The left button is dim, because its action is disabled in the picture.
  Its glyph in the picture is a stack of circles.
  The plan does not use it: the spec says Mark All Read keeps `check-check`.
- The right button shows its glyph on a filled disc.
  The disc is the text color (white in the dark style), and the glyph is in the pane color.
  The glyph is three horizontal lines, from long at the top to short at the bottom.
  It is the Lucide `list-filter`.
- The group is about 73 by 36 pixels.
  A slot is about 36 pixels square, the glyph about 16 pixels and the disc about 28 pixels.
  These numbers are read from the picture, and they are the start values.
  The owner checks them on screen.

## Facts that shape the plan

- `AppState::reload_articles` (`crates/r2s2-slint/src/app.rs`) loads the list from the store.
  It runs after each selection, after an `ArticlesAdded` update and after a feed removal.
  Opening an article (`mark_read_and_update`) and Mark All Read change the rows in memory only.
- All three article queries in `crates/r2s2-core/src/db/queries.rs` order by `is_read ASC, published_at DESC`, with no tie-break.
  The app loads every article of the selection today.
  So the filter is built in Rust from that load, and `crates/r2s2-core` does not change.
- `upsert_articles` never writes `is_read`, so a sync cannot unread an article.
- Each selection closes the open article first (`load_feed`, `load_folder`, `load_source`).
  So an open article is always in the list.
- The filter must keep the read articles that are in the list now.
  The app passes their ids to a pure filter function, which works on the unfiltered load.
  An id that the load does not hold shows nothing, so an id from another selection is harmless.
- `PaneHeader` is one component that the sidebar and the article list share.
- `ToolButton` is private to `toolbar.slint`.
  It holds the tooltip, the accessible texts and the return of the focus.
  It uses the std `Button`, which draws a frame in every style.
  A flat button inside a capsule needs its own drawing, so the header gets its own component.
  `ToolButton` does not change.
- The restore at start selects the saved row through a window callback.
  Then it opens the saved article through `invoke_article_selected`, which does nothing when the article is not in the list.
  So the restore must reload the list with the saved article kept.
- A `TouchArea` under the panes turns a click on a header into a pane focus.
  A disabled std `Button` has no pointer grab, so a click on it would reach that `TouchArea`.
  The header button needs its own `TouchArea` that always takes the click.
  A `FocusScope` takes the pointer focus only after its children (`input_event` in `internal/core/items/input_items.rs` of the Slint checkout).
  So a click that the button's own `TouchArea` takes moves no keyboard focus.
- Slint facts, read in the Slint checkout:
  `@children` works in a component that inherits `Rectangle`, and a component can hold a `Tooltip`, as `ToolButton` does.
  The coding agent still reads `AGENTS.md` of the Slint checkout before the first `.slint` change.
- In a source or a folder, "the selection holds at least one article" cannot be seen from a filtered list.
  The app sees it in the unfiltered load, before it filters, so it needs no extra query.
- `ui_test.rs` has helpers that match every `ToolButton` of the window (`tool_buttons`, `tab_through`, `focus_holder`).
  The header buttons must not be `ToolButton`, or those helpers must look only inside `Toolbar`.
  The plan uses a new type `HeaderButton`, so the old helpers keep their meaning.

## Design, by part

### Part 1: the filter function (step 1)

`crates/r2s2-core` does not change.
No store method, no query and no trait changes, so no SQL is added.
The filter is a pure function in `crates/r2s2-slint/src/app.rs`, near `first_unread_or_top`:

- `unread_view(articles: Vec<Article>, keep: &HashSet<i64>) -> Vec<Article>`.
- It keeps each unread article, and each read article whose id is in `keep`.
- It sorts the result by `published_at`, newest first, with no date last, and by id, highest first, for equal or no dates.
  The sort key is `Reverse((published_at, id))`, since `None` is below any date.
- The unfiltered order stays what the queries give: unread first, then by date.
- No schema change, so no migration.

### Part 2: the filter in the app, the View item and the key (step 1)

Files: `crates/r2s2-slint/src/app.rs`, `actions.rs`, `ui_state.rs`, `ui/main.slint`, `ui_test.rs`.

State in `AppState`:

- `unread_only: bool`, true while the list shows unread articles only.
- `selection_has_articles: bool`.
- A pure function `hides_read_by_default(&Selection) -> bool` in `ui_state.rs`, next to `shows_feed_icons`.
  It is true for a folder (the "Unfiled" folder too) and a source, and false for a feed and for nothing.

Loading:

- A new private `load_articles(&mut self, keep: &HashSet<i64>)` does what `reload_articles` does now.
  It loads the unfiltered articles of the selection with the existing queries.
  It sets `selection_has_articles` from that load.
  With the filter on, it then calls `unread_view` with `keep`.
- `load_feed`, `load_folder` and `load_source` set `unread_only = hides_read_by_default(..)`, clear `current_articles` and call `load_articles` with no ids.
  So each selection sets the default again: a click, a click on the selected row, a key step, the jump of Mark All Read or Next Unread, and the restore.
- `reload_articles` (sync, feed removal) calls `load_articles` with the ids of the read rows of `current_articles`.
  So read articles that are in the list stay, and the filter stays on.
  New articles come in at their date.
  The articles of a removed feed go, because the load no longer holds them.
- `clear_selection` sets `unread_only = false` and `selection_has_articles = false`.
- `toggle_unread_filter(&mut self) -> bool`: with nothing selected it does nothing.
  Else it flips `unread_only`, and loads with the open article as the only kept id when the filter turns on.
  Turning it off shows the unfiltered load.
  It never opens, closes, marks or saves an article, and never changes the pane focus.
- The window handler `on_toggle_unread_filter` calls it, then `ui_state::refresh`, then `invoke_show_article_row` with the row of the open article, or row 0 when none is open.
  The call comes right after the model changes, and Slint aligns a row that is not yet realized at the bottom of the view.
  The owner checks that case (owner check 1).
- The restore: `restore_saved_selection` calls `load_articles` with the saved article as the only kept id, after the select, when the saved article is set.
  Then it calls `invoke_article_selected`, which finds the article when the selection holds it.
  `run()` calls `ui_state::refresh` right after `restore_saved_selection`, so the restore adds no refresh of its own, unless a test needs one.
- `first_unread_or_top` stays.
  A filtered list holds no read article at selection time, so its first row is the first unread article, and an empty list opens nothing.
  A feed lists all articles, so it keeps the fallback to the top article.
- `list_placeholder` gains `unread_only` and `selection_has_articles`.
  It returns "No unread articles." when the list is empty, the filter is on, and the selection holds an article.
  It returns "No articles yet." when the selection holds none.
- The header count (`list_header`) counts the unread rows of the list.
  A filtered list holds all unread articles of the selection, so it equals the sidebar count.
  It needs no change.

Action and menu:

- `Actions` gains `toggle_unread_filter`.
  It is disabled with `Selection::None`, with the reason "Select a feed, folder or source first."
  `ActionInputs` does not change.
- `main.slint` gains `in property <bool> unread-only`, `in property <ActionState> unread-filter-action`, `callback toggle-unread-filter()` and `property <string> unread-filter-title`.
  The title is "Show Read Articles" while `unread-only` is true, and "Hide Read Articles" else.
  The View menu gets an item after the sidebar item, with that title, `shortcut: @keys(Control + Shift + H)` and `enabled: root.unread-filter-action.enabled`.
  It has no check mark.
  The item and the key are the same menu item, so they run the same code.
  The disabled item takes no key, as the Refresh items do today.
- `UiState` carries `unread_only`, and `ui_state::apply` sets the two properties.
  The tooltip text of the button (step 4) uses `unread-filter-title`, so the text is written once.

Spec lines that step 1 rewrites: see step 1.

### Part 3: two-line headers (step 2)

Files: `ui/pane_header.slint`, `ui/feed_list.slint`, `ui/article_list.slint`, `ui_test.rs`.

- `PaneHeader` is 52 pixels high.
  The bottom line stays, so the lines under both headers are level.
- A `VerticalLayout` holds two texts.
  `title-text`: 13 pixels, bold, the text color, `overflow: elide`.
  `detail-text`: 12 pixels, the secondary text color, below it.
  The ids stay, so the tests keep their handles.
- Left and right padding stay 12 pixels.
  The two lines are centered on the height of the header.
- With an empty `detail` (nothing selected), the header keeps its height and shows the title alone.
- A `@children` slot at the right end holds the buttons of step 3.
  The slot is empty here, so the header has the same look as the spec says for the sidebar: no buttons.
- The sidebar header text is "Feeds" and the total unread count.
  It only changes layout, as the spec says.

### Part 4: Mark All Read in the list header (step 3)

Files: new `ui/header_button.slint`, `ui/article_list.slint`, `ui/pane_header.slint`, `ui/toolbar.slint`, `ui/main.slint`, `ui/types.slint`, `ui_state.rs`, `ui_test.rs`.

- New component `HeaderButton` in `ui/header_button.slint`.
  It has the same properties as `ToolButton`: `icon`, `name`, `description`, `tip` (a `TipText`), `enabled`, `checkable`, `checked`, `callback clicked()`, `callback focus-released()`.
  It has the same `@testable` outputs: `focused`, `tooltip-name`, `tooltip-reason`.
- Its drawing is a `FocusScope` over a `Rectangle` with an `Image`, and no std `Button`.
  - `accessible-role: button`, `accessible-label: name`, `accessible-description` only while disabled, `accessible-checkable` and `accessible-checked`, and `accessible-action-default` runs `clicked` only while enabled.
  - `key-pressed`: Space and Enter run `clicked` while enabled.
    Any other key is rejected, so J, K, N, L and the arrows reach the key scope.
  - `focus-on-tab-navigation: root.enabled`, so a disabled button takes no Tab stop.
  - A visible focus mark: a 2 pixel ring in `Sel.focus`, while the button has the keyboard focus.
  - Hover and press tint on the slot.
    A disabled button draws the glyph at 40% alpha.
  - A `TouchArea` that always takes the click, and runs `clicked` only while enabled.
    So a click on a disabled button does not reach the pane `TouchArea` under it.
  - `changed enabled`: a focused button that turns disabled emits `focus-released`.
  - A `Tooltip` as the last child, with the two texts of `ToolButton` (name in bold, reason below it).
    The lines are written in `HeaderButton`, and `ToolButton` does not change.
- `PaneHeader` gets a rounded group at the right, in a `@children` slot.
  The group is a `Rectangle`: 36 pixels high, radius 18, a 1 pixel `Palette.border` line, a fill of the text color at 6%.
  Its buttons are 36 pixels wide.
  The group is a `HorizontalLayout` that keeps its size.
  The title is the part that is cut with an ellipsis.
- `ArticleList` gains these properties and callbacks:
  `mark-all-read-action: ActionState`, `mark-all-read-tip: TipText`, `callback mark-all-read()`, `callback focus-released()`.
  Its header holds one `HeaderButton` with `check-check.svg`, named "Mark All Read".
- `main.slint` passes `root.mark-all-read-action` and `root.toolbar-tips.mark-all-read`.
  The `mark-all-read` callback runs the same code as the menu item and L.
  `focus-released` runs `scope.focus()`, as the toolbar does.
- `Toolbar` loses its Mark All Read button, its `mark-all-read-action` property and its callback.
  The separators stay as they are in `toolbar.slint`: Sidebar, sep, Add Feed, sep, Refresh All, Refresh Feed, sep, Next Unread, Mark All Read, sep, Open in Browser.
  Without Mark All Read, Next Unread is alone between its two separators.
- The tip struct `ToolbarTips` keeps its field `mark_all_read`.
  Its comment says "The tooltips of the buttons whose action can be disabled", so no rename is needed.
- The Article menu item and L stay.
- `check-check.svg` is in the repo already.

### Part 5: the filter button (step 4)

Files: new `ui/icons/lucide/list-filter.svg`, `ui/article_list.slint`, `ui/header_button.slint`, `ui/main.slint`, `ui_test.rs`, `app.rs` (a test or two).

- New Lucide icon: `list-filter`.
  The file goes to `crates/r2s2-slint/ui/icons/lucide/list-filter.svg`, beside the others.
  The build embeds it through `@image-url`.
  The coding agent takes it from Lucide release 1.92.0, the release that step 2 of milestone 2 used.
  It checks that the ten existing SVG copies and the license file in that release are the same as ours, as milestone 2 did.
  It names the release in the commit body.
  If the release has no `list-filter.svg`, it stops and reports.
  The owner approved this fetch.
- `ArticleList` gains `unread-only: bool`, `filter-action: ActionState`, `filter-title: string` and `callback toggle-filter()`.
  Its header holds a second `HeaderButton` after Mark All Read.
  - `name: "Unread only"`, `checkable: true`, `checked: root.unread-only`.
  - `tip: { name: root.filter-title, reason: root.filter-action.enabled ? "" : root.filter-action.reason }`, so the tooltip has the text of the menu item.
  - `enabled: root.filter-action.enabled`, and `description` is the reason.
- While `checked`, the button draws a disc of 28 pixels in the text color and the glyph in the pane color.
  While not checked, it draws no disc and the glyph in the text color.
  A `@testable out property <bool> disc-shown` lets a test read it.
- `main.slint` connects `toggle-filter` to `root.toggle-unread-filter()`, the same callback as the menu item.
- The Tab order follows the tree: the pane scope, Mark All Read, the filter button, then the splitters.
  The first splitter is not in the order while the sidebar is hidden.
- A click on either button does not change the focused pane, also while disabled (Part 4 built it for Mark All Read).

### Part 6: spec, README and docs (steps 1 to 5)

Each step moves its rules from Planned to Behavior, and rewrites the Behavior lines that the step makes false (see "Delivery").
A rule that spans two steps stays Planned until the last one.
README lines change in steps 1 and 4.
The coding agent edits `README.md` in the step that changes the behavior.
`AGENTS.md` says so under "Docs follow code", and milestone 2 did the same.
The profile's write-path table gives `README.md` to the documentation role, and this is the one exception.
Step 5 is for the documentation agent.

## Schema

No change.
No migration.
The filter is not saved.

## API

No public API, no new setting and no new environment variable.
No runbook changes, and the project has no runbooks.
`crates/r2s2-core` does not change.
New window properties and callbacks are listed in Part 2 and Part 4.

## Privacy

No new data is stored or sent.
The app does not read the owner's database in any step.

## Planning flags (profile)

- Schema change: none.
- Slint version change: none.
  The new `.slint` code uses `FocusScope`, `TouchArea`, `Tooltip` and `@children`, which the checkout has (read there).
  The coding agent reads `AGENTS.md` of the Slint checkout before the first `.slint` change.
- New tokio API: none.
- Not a profile flag, but new: a new file under `ui/icons/lucide/`, and a new component file.

## Tests that must exist

Each test lives in the `#[cfg(test)]` module of its file.
"Fails when" names the change that makes it fail.
The coding agent runs each new test against that change, or against the old code, and sees it fail.

### Step 1: the filter function (`app.rs`)

| Test | Fails when |
|---|---|
| `unread_view_keeps_unread_articles_and_the_kept_read_ones` | `keep` is ignored, or all read rows stay |
| `unread_view_orders_by_date_newest_first_with_no_date_last` | the sort uses `is_read` first, or puts no date first |
| `equal_dates_and_no_dates_go_by_id_highest_first` | the id tie-break is removed or made ascending |
| `unread_view_drops_a_read_article_that_is_not_kept` | the function keeps every read row |

### Step 1: the app (`app.rs`, `actions.rs`, `ui_state.rs`, `ui_test.rs`)

| Test | Fails when |
|---|---|
| `a_folder_the_unfiled_folder_and_a_source_hide_read_articles_and_a_feed_does_not` | `hides_read_by_default` is true for a feed |
| `each_way_to_select_sets_the_default_again` (click, same row again, key step, Mark All Read jump, Next Unread jump) | one of the `load_*` functions leaves `unread_only` as it was |
| `a_read_article_stays_after_a_sync_reload_and_a_new_article_comes_in_by_date` | `reload_articles` passes an empty `keep` |
| `a_sync_reload_with_the_filter_on_keeps_the_filter_on_and_the_list_filtered` | the reload resets `unread_only` or loads the unfiltered list |
| `reading_an_article_never_moves_its_row` | the order uses `is_read` |
| `mark_all_read_keeps_the_articles_as_read_when_the_selection_stays` | `mark_all_read` reloads the list |
| `removing_a_feed_drops_its_kept_articles_and_keeps_the_others` (folder and source) | the reload passes an empty `keep`, so all kept articles go |
| `turning_the_filter_on_keeps_the_open_article_and_drops_the_other_read_ones` | the toggle keeps the ids of all read rows |
| `turning_the_filter_off_shows_all_articles_in_the_old_order` | the toggle skips the reload |
| `the_toggle_changes_no_article_and_not_the_pane_focus_and_saves_nothing` | the toggle opens, marks or saves an article |
| `nothing_selected_has_the_filter_off_and_the_toggle_does_nothing` and `removing_the_selected_feed_turns_the_filter_off` | `clear_selection` keeps `unread_only` |
| `j_and_k_step_on_from_the_open_article_after_the_filter_turns_on` | the open article is not in the list, so a step starts at the top |
| `j_and_k_step_back_to_an_article_that_was_just_read` | the list drops read articles on each step |
| `a_click_on_a_folder_opens_the_first_unread_article_and_on_a_folder_with_only_read_articles_opens_nothing` | `first_unread_or_top` or the filter is bypassed |
| `a_click_on_a_feed_with_only_read_articles_opens_its_top_article` | the feed gets the filter |
| `restore_lists_a_read_saved_article_of_a_folder_and_opens_it` | the restore does not pass the saved id |
| `restore_of_a_saved_article_outside_the_selection_opens_nothing` | the restore opens another article, or the first unread one, in place of nothing |
| `the_placeholder_says_no_unread_articles_only_while_the_selection_holds_an_article` (pure function matrix) | the two texts swap, or `selection_has_articles` is ignored |
| `the_selection_holds_an_article_comes_from_the_unfiltered_load` | the flag reads the filtered list |
| `the_list_header_count_equals_the_sidebar_count_while_filtered` | the count reads the wrong list |
| `toggle_unread_filter_is_off_only_with_nothing_selected_and_gives_the_reason` (`actions.rs`) | it is enabled for `Selection::None` |
| `apply_copies_the_filter_state_and_action_to_the_window` (`ui_state.rs`) | a property is not set |
| `the_view_menu_item_is_titled_by_the_state_and_says_hide_read_articles_with_nothing_selected` | the title ignores the state, or shows "Show" with nothing selected |
| `the_view_menu_item_has_no_check_mark_and_runs_the_toggle` | the title expression is wrong, or the item is checkable |
| `control_shift_h_toggles_and_does_nothing_while_the_item_is_disabled` | the shortcut is missing, or `enabled` is not bound |
| `after_a_switch_the_list_scrolls_to_the_open_article_or_to_the_top` | `show-article-row` is not called, or called with the wrong row |

Tests that count rows of a folder or source list with read articles change, because the spec rule changes that list.
Examples are `a_selected_source_lists_the_articles_of_all_its_feeds`, `articles_added_reloads_a_folder_that_shows_the_feed`, `remove_feed_in_a_folder_reloads_the_list_and_closes_only_its_own_article` and the restore tests.
The coding agent lists each one in the step report with its reason.
None is deleted or loosened.
The View items test of `ui_test.rs` (line near 4199) gets the new item.

### Step 2: headers (`ui_test.rs`)

| Test | Fails when |
|---|---|
| `both_headers_are_52_pixels_high_and_the_lines_under_them_are_level` (rewrite of the 32 pixel test) | the height is 32 again |
| `the_name_is_above_the_count_13_bold_and_12_secondary` | the two texts are side by side, or the sizes differ |
| `a_long_title_is_cut_and_the_count_stays_whole` (rewrite of `a_long_list_header_title_is_cut_and_the_detail_keeps_its_width`) | the title can push the count |
| `no_selection_has_a_title_and_no_count_and_keeps_the_height` | the height follows the detail text |
| `the_sidebar_header_has_the_same_two_lines_and_no_buttons` | the sidebar gets a slot content |

### Step 3: Mark All Read in the header (`ui_test.rs`)

| Test | Fails when |
|---|---|
| `the_toolbar_has_six_buttons_in_order` (rewrite of the seven button test, `TOOLBAR_ORDER`) | the button stays in the toolbar |
| `the_header_has_a_mark_all_read_button_in_a_rounded_group_at_the_right_end` | the group is missing, or has the wrong radius or side |
| `the_button_runs_mark_all_read_like_the_menu_item_and_l` | the callback is not wired |
| `the_name_the_role_and_the_icon_are_kept` | the accessible label differs, or the glyph is not `check-check` |
| `a_disabled_button_has_a_two_line_tooltip_and_the_reason_as_description_and_an_enabled_one_has_none` | the reason shows while enabled |
| `an_enabled_button_takes_tab_and_enter_and_space_activate_it` | `focus-on-tab-navigation` is false, or the keys are not handled |
| `a_disabled_button_takes_no_focus` | the tab stop ignores `enabled` |
| `a_focused_button_that_becomes_disabled_gives_the_focus_to_the_key_scope` | `changed enabled` is removed |
| `n_l_j_k_and_the_arrows_work_while_the_button_has_focus` | `key-pressed` accepts every key |
| `left_and_right_arrow_move_the_pane_focus_while_the_button_has_focus` | the arrows are accepted by the button |
| `a_click_on_the_button_does_not_change_the_focused_pane_also_while_disabled` | the always-on `TouchArea` is missing |
| `a_click_elsewhere_on_the_header_still_makes_the_list_the_focused_pane` | the header takes every click |
| `a_narrow_list_cuts_the_name_and_the_button_keeps_its_size` | the button shrinks |
| `tab_walks_the_toolbar_then_the_pane_scope_then_mark_all_read_then_the_splitters` (rewrite) | the button is before the pane scope |
| `the_focus_ring_shows_only_with_keyboard_focus` | the ring follows hover |

The existing toolbar tests that name "Mark All Read" change to the header: `each_toolbar_button_runs_its_action`, the tooltip reason tests, `a_disabled_button_describes_its_reason...`, `tab_skips_a_disabled_toolbar_button` and `n_l_j_k_and_the_arrows_work_while_a_toolbar_button_has_focus`.
The Mark All Read tests that go through the window (`mark_all_read_in_a_folder_jumps...` and others) keep their form.

### Step 4: filter button (`ui_test.rs`)

| Test | Fails when |
|---|---|
| `the_list_header_has_the_filter_button_after_mark_all_read_in_the_same_group` | the order or the group is wrong |
| `the_filter_button_is_named_unread_only_and_is_checked_while_the_filter_is_on` | the label changes with the state, or `checked` is not bound |
| `the_disc_shows_while_the_filter_is_on_and_not_while_it_is_off` | `disc-shown` is not tied to `unread-only` |
| `the_tooltip_is_the_text_of_the_menu_item` (both states) | the tooltip text is written twice and differs |
| `with_nothing_selected_the_button_is_off_unchecked_and_disabled_with_a_two_line_tooltip_and_the_reason_as_description` | `filter-action` is not bound |
| `a_click_runs_the_same_toggle_as_the_item_and_the_key` (state and list equal after each way) | the button has its own code path |
| `the_button_scrolls_the_list_to_the_open_article` | the scroll is only in the menu path |
| `tab_walks_the_pane_scope_mark_all_read_the_filter_then_the_first_splitter_and_with_the_sidebar_hidden_the_second` | the order differs, or a hidden sidebar keeps its splitter |
| `the_filter_button_takes_focus_keys_and_clicks_as_mark_all_read_does` (focus return, keys, no pane change) | the button misses one of the rules |
| `the_filter_icon_is_list_filter_and_mark_all_read_is_check_check` | a wrong file is embedded |

### Checks that only the owner can do on screen

The window tests read the element tree, not pixels (profile "Tests").
These checks wait for the owner.
The coding agent does not run `cargo run`.

1. Step 1: with a real folder, the list shows unread articles only.
   Reading an article keeps its row.
   Control+Shift+H (Command+Shift+H on macOS) shows the read ones, and the list scrolls to the open article.
   In a long list with the open article far down, the switch scrolls to its row.
   Slint aligns a row that is not yet realized at the bottom of the view, so the row may sit at the bottom edge.
   After a restart, the saved read article is in its place.
   The macOS menu shows the new item and its key.
2. Step 2: both headers have two lines, and the lines under them are level.
   A long folder name ends in an ellipsis.
3. Step 3 and step 4: the capsule, the glyphs, the disc, the focus ring and the dim disabled look, in light and in dark, against the reference picture.
   The disc color and the sizes follow the picture.
4. Step 4: the `list-filter` glyph is the right one, and the tooltip looks right in the header.
5. Step 4: with the keyboard, Tab reaches both buttons, and Enter and Space work.
6. Step 5: the owner retakes `docs/screenshots/main-window-light.png` and `main-window-dark.png`.

## Progress

Create these tasks, one set for each step `s1` to `s5`.
The build, verify and report tasks carry `metadata.stage` and `metadata.step`.

| Task | `metadata.stage` | `metadata.step` |
|---|---|---|
| Build step N | `build` | `sN` |
| Verify step N (gate, owner checks listed) | `verify` | `sN` |
| Report step N | `report` | `sN` |

The review loop creates its own review task, with `metadata.stage` `review`.
The coordinator then sets that task's `metadata.step` with one `TaskUpdate`.
Step 5 has a build task for the documentation agent, and a report task.

Parallel strands: none.

- Steps 1, 3 and 4 all edit `main.slint`, `app.rs` or `ui_test.rs`.
- Step 2 edits only `.slint` header files and `ui_test.rs`, but step 3 builds on its slot, and both rewrite header tests in `ui_test.rs`.
- Step 4 needs step 1 (the toggle) and step 3 (the button component).
- The merges would cost more than the time that a second strand saves.

## Delivery

Each step is one commit, on the branch `feature/unread-filter`.
Each step passes the gate: `cargo test --workspace`, then `cargo clippy --workspace --all-targets` with no warnings for r2s2.
Before a push: `cargo build --release -p r2s2`.
Window tests do not work with `--release`, so the release build is only a build.
Nobody runs `cargo run`, reaches a real host, or reads the owner's database.
No step runs `cargo fmt`.
The owner pushes.

The spec move: each step makes some **Not built** rules true.
The coding agent moves those rules from Planned to Behavior in the step's own commit.
It replaces the Behavior lines that the rules name.
A rule that spans steps stays Planned until the step that makes it fully true.
A Behavior line that a step makes false before its rule moves is rewritten in that step.
Each step lists its rules under "Done when".
Rule numbers below follow the order of "Planned > Unread filter":

1. the default by selection
2. the filter button
3. the View item and its key
4. Mark All Read in the list header
5. the focus, Tab and click rules of the header buttons
6. the two-line headers
7. a read article stays in the list
8. the open article keeps its row when the filter turns on
9. the date order
10. the scroll after a switch
11. the restore at start
12. the click opens the first unread article
13. the empty text

### Step 1: `feat(slint): Hide the read articles of a folder by default`

- Files: Part 1 and Part 2.
  `crates/r2s2-slint/src/app.rs`, `actions.rs`, `ui_state.rs`, `ui/main.slint`, `ui_test.rs`, `README.md`, `docs/spec/main-window.md`.
- Tests: the two step 1 tables of "Tests that must exist".
- Done when, the spec move: rules 1, 8, 9, 11, 12 and 13.
  They replace these Behavior lines:
  - Article list: "The list shows the articles of the selected feed or folder." and "With a source selected, it shows every article of that source's feeds, as a folder does."
  - Sidebar: "When no article of the list is unread, it is the top article."
    The line "An empty list opens nothing." stays.
  - Layout: "When the selected feed, folder or source has no articles, the list shows "No articles yet." too."
- Stays Planned: rule 3 (it names the button), rule 7 (it names "a use of the filter button"), rule 10 (it names the button), and rules 2, 4, 5 and 6.
  The step rewrites the Behavior lines that it makes false, and the rules move in step 4.
- One new Behavior line in the Article list section, for the read row that stays.
  The coding agent writes it in step 1, worded for the View item and the key, with no mention of the filter button.
  Example: while the list shows unread articles only, an article that becomes read stays in its place, and a sync adds articles and removes none.
  Step 4 replaces this line when rule 7 moves.
- Behavior lines to rewrite, because the step makes them false:
  - Menu bar: "View holds the sidebar item (Control+Alt+S), Refresh All (Control+R), Refresh Feed (Control+Shift+R) and Reset Pane Widths (Control+0)." gains the filter item and its key.
  - Menu bar: "Each action appears in one menu." stays true.
  - Actions: the list "Add Feed, Import OPML, Quit, ..." gains the filter action.
  - Layout and Sidebar lines that name "the first unread article, in the order the list shows" stay true.
- `README.md` changes in this commit:
  - Features: a new bullet.
    "A folder or a source shows only its unread articles, and a feed shows all of them.
    A View item switches it."
  - Keyboard table: a row `Control+Shift+H | Hide or show the read articles`.
- Owner check: item 1 of the list above.
- First callers: `AppState` calls `unread_view` and `load_articles` in this step.
  No step adds code without a caller.

### Step 2: `feat(slint): Show two lines in the pane headers`

- Files: Part 3.
  `ui/pane_header.slint`, `ui/feed_list.slint`, `ui/article_list.slint`, `ui_test.rs`, `docs/spec/main-window.md`.
- Tests: the step 2 table.
  Rewrite the tests that name a header height of 32.
  Those are `the_sidebar_and_the_list_have_a_32_pixel_header_and_the_view_has_none` and `a_long_list_header_title_is_cut_and_the_detail_keeps_its_width`.
  Tests that read the rows under the header (`the_sidebar_list_starts_6_pixels_below_the_header...`) read the header height from the element, and are checked.
- Done when, the spec move: none.
  Rule 6 names the buttons, so it stays Planned and moves in step 4.
  Step 2 rewrites the two Layout lines that rule 6 names.
- Behavior lines to rewrite:
  - Layout: "The sidebar header shows "Feeds" and the total unread count." and "The list header shows the name of the selection and its unread count, or "No selection"." become the two-line headers of 52 pixels, as rule 6 says for the sidebar and for the list without buttons.
- Owner check: item 2.

### Step 3: `feat(slint): Move Mark All Read to the header of the article list`

- Files: Part 4, and `docs/spec/main-window.md`.
- Tests: the step 3 table, and the rewrites that it names.
- Done when, the spec move: none.
  Rule 4 names the filter button ("The header holds two buttons"), so it stays Planned and moves in step 4.
  Step 3 rewrites these Behavior lines, for the one button that exists:
  - Toolbar: "The toolbar has seven icon-only buttons, in this order." and "They are Sidebar, Add Feed, Refresh All, Refresh Feed, Next Unread, Mark All Read and Open in Browser."
    Now six, and Mark All Read is not in the list.
  - Toolbar: "Mark All Read, with nothing selected: ..." moves to the header button.
  - Actions: "The menus and the toolbar offer only these actions." and "The menu item, the toolbar button and L all do this."
  - Layout: "The sidebar and the article list each have a header over their rows."
- Behavior lines to rewrite, because the header button exists now and the filter button does not:
  - the lines that rule 5 names, for the Mark All Read button alone, in words that already say "header button".
    They are the Layout click line, the Toolbar key scope and Tab order lines, the focus return line, the accessible label lines, the disabled-button lines, the Actions disabled-state lines, the Keyboard toolbar-focus lines and the Appearance pane-focus line.
  - Step 4 adds the filter button to those lines.
- Stays Planned: rules 2, 3, 4, 5, 6, 7 and 10.
- No README change: the README does not name the toolbar.
- Owner check: item 3, for the Mark All Read button.

### Step 4: `feat(slint): Add the unread filter button to the list header`

- Files: Part 5.
  `ui/icons/lucide/list-filter.svg`, `ui/article_list.slint`, `ui/header_button.slint`, `ui/main.slint`, `ui_test.rs`, `README.md`, `docs/spec/main-window.md`.
- Tests: the step 4 table.
- Done when, the spec move: rules 2, 3, 4, 5, 6, 7 and 10.
  Rule 3 replaces no new Behavior line, because step 1 wrote the View lines already.
  Its sentence "The item, the button and the key run the same code" is now true.
- Behavior lines to rewrite: the lines of step 3 that name Mark All Read alone now name both buttons.
  Step 4 also makes rule 7 true for the use of the filter button.
  It replaces the step 1 Behavior line for the kept read row with the moved rule 7.
- The commit body names the Lucide release, as milestone 2 did.
- `README.md` changes in this commit:
  - Features: the new bullet says that a button in the list header switches the filter.
- Owner check: items 3, 4 and 5.

### Step 5: docs

For the documentation agent.
Files: `README.md`, `docs/known-gaps.md`, and any page that names the toolbar, the headers or the filter.

- `README.md`: check the Features bullet and the Keyboard row that steps 1 and 4 wrote.
  The alt text of the screenshot names "the articles of one feed", which stays true.
  The owner retakes the two screenshots in `docs/screenshots/`, because the headers and the toolbar changed.
  The documentation agent cannot run the app.
- `docs/known-gaps.md`: add what the build reports, for example:
  - The header buttons show a focus ring that was not checked in the real renderer.
  - The accessible names of the header buttons reach no assistive technology (the accessibility gap already says so for all names).
- `docs/design/` stays as made.
- The milestone table row changes from "Planned" when the milestone lands.

## Risks

- Size.
  The issue asks for hiding read articles by default.
  Step 1 alone does that, with the View item and its key.
  Steps 2 to 4 are the owner's decisions in the same rules: the header, the move of Mark All Read and the button.
  They cost about three more steps, a new button component and about 40 tests.
  A cheaper way to ship the issue is to build step 1 first and the rest later.
  The plan keeps all steps because the owner wrote all 13 rules.
- Step 1 is the biggest step: the filter function, the app state, the menu and about 25 tests.
  If a review finds it too large, the split is the default with the View item (rules 1, 9, 12, 13), then the kept articles and the restore (rules 8, 11).
  The first part needs the toggle to work, so the toggle stays in it.
- The filter works on the full load of the selection.
  The app loads that today, so the filter adds a sort and a pass, and no query.
- Order change: a filtered list has no "unread first" order, and a list with all articles keeps it.
  So a switch moves rows.
  The spec says so, and the scroll rule shows the open article after it.
- `HeaderButton` is a second button component.
  It repeats the tooltip and the accessible texts of `ToolButton`.
  If the owner prefers the std `Button` look, the cost is the capsule look, because the std style draws a frame in every style.
- A disabled button must take the click.
  The std `Button` does not, so a window test guards it (step 3).
- The existing `tool_buttons` helper matches every `ToolButton` in the window.
  The new type name keeps it as it is, and the Tab tests are rewritten for the header buttons.
- The pixel look is not tested.
  The capsule, the disc, the focus ring and the dim glyph are owner checks.
- The restore reloads the list once more.
  The cost is one query at start.
- The plan did not read the app's database, run the app or reach a host.
  A reviewer read the Slint facts in the Slint checkout.

## Open

None.
The owner and the coordinator settled the three points of the first draft:

- The coding agent fetches `list-filter.svg` from Lucide 1.92.0 in step 4.
  The owner approved it.
- The disc is in the text color, the glyph in the pane color, and the sizes come from the picture.
  The owner checks them on screen.
- Rules 3, 4, 7 and 10 name the filter button, so they stay Planned until step 4.
  The earlier steps rewrite the Behavior lines that they make false.
