# Milestone 4: Article polish

Spec: `docs/spec/main-window.md`, the 7 **Not built** rules under "Planned".
Spec commits: `b3f19af` (the rules, and two Behavior lines that are true today), `d44b203` (the chosen look), `edbdc9b` (a click on the title block outside its glyphs does nothing).
Design: `docs/design/article-polish/README.md`, commit `9f572f5`.
The owner chose row A and the link-span title (its "Chosen" section).
Issues: [#9](https://github.com/mkrus/R2S2/issues/9) (Right Arrow into the list), [#5](https://github.com/mkrus/R2S2/issues/5) (Return and O open the link), [#6](https://github.com/mkrus/R2S2/issues/6) (clickable title), [#8](https://github.com/mkrus/R2S2/issues/8) (rounded selected row).
Decision record: none (the project has none).
Branch: `feature/article-polish`, from `master` once `spec/m4-article-polish` is merged into it.
The branch must hold the spec, the design record and this file.

## The request

Four issues, one area: the article list and the article view.

- #9: Right Arrow from the sidebar selects the article that was open, or else the first one.
- #5: Return opens the article link, and so does O.
- #6: the title of the article view is clickable and opens the link in the desktop browser.
- #8: the selected row of the article list has rounded corners, like the sidebar.

The owner's decisions are in the 7 rules and in the "Chosen" section of the design record.

## The problem

- Right Arrow from the sidebar only moves the pane focus.
  After a key step in the sidebar, no article is open, so the list shows no selected row, and Down must select the first one.
- Open in Browser has two ways to run: the toolbar button and the Article menu item.
  It has no key.
- The title in the article view is plain text.
- The selected row of the article list is a full-width square fill with a divider under each row.
- Open in Browser opens `current_article_link` with no check (`on_open_in_browser` in `crates/r2s2-slint/src/app.rs`).
  The feed sets that link.
  A click on a link in the body opens only `https://`, `http://` and `mailto:` (`on_open_link`).
  The new keys and the title click add more ways to reach the unchecked path.

## Scope

All 7 **Not built** rules, in 5 code steps and a docs step:

- Right Arrow from the sidebar (rule 1).
- One scheme check for Open in Browser and for a body link (rule 6, in part until step 5).
- O, Return and the O key in the Article menu (rules 2, 3 and 4).
- The rounded selected row, with no dividers (rule 7).
- The clickable title, and its link look (rules 5 and 6).

## Not in this milestone

- An underline for body links.
  The design record says body links fail WCAG 1.4.1 at rest, and the owner may underline them later.
  This milestone records the gap and does not change body links.
- A message, a tooltip or a disabled state for a link that fails the check.
  The spec says Open in Browser stays enabled and shows nothing.
- A hover look or a pressed look for the title.
  The link span has none.
- Star, mark as unread, drag and drop, a change to the sidebar look.
- Screen reader support (AccessKit is off, see `docs/known-gaps.md`).
- A format pass: no step runs `cargo fmt`.
- A change to `docs/design/` (design records stay as made), and no change to the Slint checkout.

## Facts that shape the plan

Read in the code, not run.

- The sidebar click path ends in `root.open-first-article()` (`main.slint`), which opens the first unread article, or the top article.
  The key path (`navigate-sidebar`, then `invoke_*_selected`) does not.
  So after a click an article is open, and after a key step none is, as the spec Behavior line says.
- `AppState::selected_article` and `current_articles` (`app.rs`) hold the open article and the list as shown.
  `select_article_in_window` shows an article, scrolls to its row, saves `selected_article_id` and marks it read.
  `window.invoke_article_selected(id)` calls it, and does not move the pane focus.
- `first_unread_or_top` is not the rule of #9.
  The rule says "the first row of the list as shown".
  A filtered list can hold a kept read article in row 0 with no article open, for example after a feed removal closes the open one.
  So the new code opens row 0, and does not reuse `open-first-article`.
- The key scope in `main.slint` (`scope := FocusScope`) holds the `KeyBinding` items for N, L, the arrows, J and K.
  A toolbar button, a header button and a splitter sit inside it, so a key they reject reaches it.
  `Splitter` has `KeyBinding` for Left and Right only.
  `HeaderButton` and the std `Button` of `ToolButton` take Enter and Space.
- N and L are both a menu shortcut and a `KeyBinding`.
  O follows the same pattern.
- `on_open_in_browser` runs only when `selected_article` is set and `current_article_link` is some.
  The window property `open-in-browser-action.enabled` holds the same condition (`actions.rs`).
  So the title can read `open-in-browser-action.enabled` for "the article has a link", with no new window property.
- Window tests click `ArticleView::title-text` to make the view the focused pane, at every call site in `ui_test.rs` that does so (about lines 3633 to 3721).
  They run with no link, so the title is plain text there.
  That holds for `window_with_a_long_article`, which does not enable the action.
  The coding agent confirms it at each call site.
  With `has-link`, the id `title-text` is gone.
- `StyledText` in the Slint checkout (`internal/core/items/text.rs`, `input_event`):
  a non-selectable one returns `EventAccepted` for press, move and release anywhere inside its rectangle.
  Only the pointer cursor and the call of `link-clicked` depend on what is under the pointer.
  So a press on the blank part of the title block never reaches the `TouchArea` of the view.
  The owner chose that rule: a click there does nothing (point 5 below).
- The testing backend keeps the last mouse cursor (`TestingWindow::mouse_cursor` in `internal/backends/testing/testing_backend.rs`).
  The coding agent must find out whether the test crate can reach it, and whether the testing renderer lays out link spans.
  The Slint guides read for this plan: `docs/development/input-event-system.md` and `docs/development/text-layout.md`.
- The row of the article list is `row := Rectangle` with `background: row.fill-color` and a 1 pixel "Bottom border" `Rectangle` (`article_list.slint`).
  The sidebar row already has the target look: a child `Rectangle` at `x: 6px`, `y: 1px`, `width: parent.width - 12px`, `border-radius: 6px`, with a testable `radius` (`feed_list.slint`).
- The body link color is written inline in `article_view.slint`: `Palette.accent-background.mix(Palette.foreground, 0.7)`.
  The title needs the same color, so it goes to `Sel.link` in `common.slint`, as the design mock does.
- No schema, no `crates/r2s2-core` change is needed.

## Design, by part

### Part 1: Right Arrow from the sidebar (step 1)

Files: `ui/main.slint`, `src/app.rs`, `src/ui_test.rs`.

- A new window callback `open-list-top()`.
- The `RightArrow` binding of the key scope, in the sidebar case (`focused-panel == 0`), sets the pane to the list, then calls `open-list-top()`.
  The binding is shared, so the rule holds with the sidebar as the focused pane and a toolbar button or a header button as the keyboard focus owner.
- A pure function `top_article_to_open(articles: &[Article], open: Option<i64>) -> Option<i64>` in `app.rs`, near `first_unread_or_top`.
  It returns `None` with an article open or an empty list, and the id of row 0 else.
- The handler `on_open_list_top` calls it, and then `win.invoke_article_selected(id)`.
  `select_article_in_window` takes `state.borrow_mut()`.
  So the handler drops its own borrow of the state before the invoke.
  The step 1 window tests run this path through the window, so a double borrow panics in a test.
  So the view shows the article, the list scrolls to it, the app saves `selected_article_id`, and the article becomes read, as a click on the row does.
- With an article open, or with an empty list, only the pane focus moves.

### Part 2: one scheme check (step 2)

Files: `src/app.rs`.

- A pure function `is_web_link(url: &str) -> bool`: `https://`, `http://` or `mailto:`, in lower case.
  It is the check that `on_open_link` has today, and it moves out of that handler.
- A function `open_web_link(url: &str, open: impl FnOnce(&str) -> std::io::Result<()>)`.
  It runs the opener once for each call, so `FnOnce` fits here.
  It refuses and logs a link that fails `is_web_link`, and calls `open` for the others.
  It returns nothing: the tests read what the opener recorded.
- `connect_open_in_browser` and `connect_open_link` become functions that take the opener, as `connect_navigate_article` is a function.
  Each stores a callback that runs many times, so the opener is `impl Fn(&str) -> std::io::Result<()> + 'static`, not `FnOnce`.
  `run()` passes `|url| open::that(url)`.
  Tests pass a recorder, so no test starts a browser.
- Open in Browser keeps its enabled rule.
  A link that fails the check leaves it enabled, with no new reason text.
- First caller: `run()`, in this step.

### Part 3: O, Return and the menu key (step 3)

Files: `ui/main.slint`, `src/ui_test.rs`, `src/app.rs` (a test), `README.md`, `docs/spec/main-window.md`.

- A `KeyBinding` for `O` in the key scope, as N and L: it calls `root.open-in-browser()` while `open-in-browser-action.enabled`.
  It works in every pane, and while a toolbar button, a header button or a splitter has the keyboard focus.
- A `KeyBinding` for `Return`: the same call, only while `focused-panel != 0` and `open-in-browser-action.enabled`.
  In the sidebar it does nothing.
- The Article menu item "Open in Browser" gets `shortcut: @keys(O)`.
- A toolbar button or header button that has the keyboard focus takes Return itself, so the scope must not run it a second time.
  A test guards that.
- `click_body_text` in `ui_test.rs` takes the first `StyledText` of the window.
  Step 5 adds a second `StyledText`, the title with a link, and it comes first.
  So step 3 gives the body `StyledText` an id (`body-text`) and makes `click_body_text` find it by that id.
  This costs one id, and it keeps the body test of step 3 valid in step 5.
- The selectable body text takes the keyboard focus after a click.
  Its `key_event` ignores Return and O, so they should reach the scope.
  A test proves it.
- A text field of a dialog is in another window, so N and L never reach the scope from it.
  O and Return follow the same path.
  The owner repeats the macOS dialog check for both keys (owner check 3).

### Part 4: the rounded selected row (step 4)

Files: `ui/article_list.slint`, `src/ui_test.rs`, `docs/spec/main-window.md`.

- The row `Rectangle` has no background.
  A child `Rectangle` holds the fill: `x: 6px`, `y: 1px`, `width: parent.width - 12px`, `height: 88px`, `border-radius: 6px`, `background: row.fill-color`.
  It sits before the `TouchArea`, so the content draws over it.
- The fill colors, the text colors and `fill-color` as a testable property stay.
  A testable `radius` property on the rectangle mirrors the sidebar.
- The "Bottom border" `Rectangle` goes.
  The row has no divider.
- The `HorizontalLayout` of the content gets `padding-left: 6px`.
  The top, bottom and right padding stay (10, 10 and 12 pixels).
  So each element of the row content moves 6 pixels right.
  The icon, gutter and dot sizes stay.
- The scrollbar gets no strip.
  Nothing changes in the `ListView`.
- Existing window tests that read an x offset in the row change by 6 pixels (for example the icon at 20 becomes 26).
  The coding agent lists each one in the step report with its reason.

### Part 5: the clickable title (step 5)

Files: `ui/article_view.slint`, `ui/common.slint`, `ui/main.slint`, `src/ui_test.rs`, `docs/known-gaps.md`, `docs/spec/main-window.md`, and `README.md` only if the title makes a line false.

Proof first.
The design record read four points in the Slint source and did not run them.
The coding agent writes the window tests of these points before it builds the look, and runs them against a bare version of the title (a `StyledText` with a link span, in a wrapper).
The five points:

1. The pointer is the pointing hand over the glyphs of the title only, and the normal pointer elsewhere.
2. `link-clicked` fires on release, not on press.
3. Two claims, with two tests.
   - 3A, the stop point: a press on the title block does not take or drop the keyboard focus, and keys still act.
     A press on the blank part and a press on a glyph run the same `input_event` path of the `StyledText`.
     Only the release on a glyph adds `link-clicked`.
     So the test presses on the blank part, and needs no glyph layout.
     If 3A fails, the step stops, and it does not become an owner check.
   - 3B, the wiring: after the title runs `open-title-link`, the view is the focused pane, the pane scope has the keyboard focus, and a key acts on the view.
     The test runs the default accessible action of the wrapper (the route of point 4).
     That action runs `open-title-link`.
4. A wrapper element around the title holds the role button and the label, and its default accessible action does what a click does.
5. A click on the title block outside the glyphs, such as the blank part after a short last line, does nothing.
   It opens no link and does not change the focused pane.
   Point 5 comes from this plan, and the owner chose this rule.

The owner's rulings on the proofs:

- One rule covers every test that needs a glyph click or a cursor read.
  `TestingWindow::mouse_cursor` exists in the testing backend, and the open point is whether the test crate can reach it.
  The testing API (`internal/backends/testing/search_api.rs`) cannot call a callback of an inner item.
  Its only action call is `invoke_accessible_default_action`.
  So the wiring part of a test runs the default accessible action of the wrapper.
  If a window test cannot read the cursor, or cannot lay out the link glyphs to click on one, the glyph part or the pointer part of that test moves to owner check 5.
  What stays a window test, and by what route:
  - Point 1 (pointer): the cursor read, if the test crate can reach it.
    Else owner check 5.
  - Point 2 (release, not press): it needs a glyph click.
    It goes to owner check 5 when the glyphs cannot be laid out.
  - Point 3A: a press on the blank part, as above.
  - Point 3B and point 4: the default accessible action.
  - Point 5: a press and a release on the blank part, with no call of Open in Browser and no change of the pane.
    It is a window test only if the testing renderer lays out the link span.
    Else the press proves nothing, and it goes to owner check 5.
  - `a_click_on_the_title_glyphs_makes_the_view_the_focused_pane_and_runs_open_in_browser`: the wiring runs the default accessible action.
    The glyph click goes to owner check 5 when the glyphs cannot be laid out.
  - `a_click_on_the_title_of_a_wrapped_title_hits_the_glyphs_of_each_line`: a glyph click on each line.
    It goes to owner check 5 when the glyphs cannot be laid out.
  - `with_no_link_the_title_is_plain_text_in_the_text_color_with_no_role_and_no_pointer`: the role and the color stay a window test.
    The "no pointer" part is a cursor read, or owner check 5.
  The one link that only a glyph click proves is `link-clicked` running `open-title-link`.
  It follows this rule.
  It costs no code, and the step does not stop for it.
  The report names each test or part that moved to an owner check.
- If point 3A or point 4 fails, the step stops, nothing is built on it, and the coordinator asks the owner.
  The design record names the mix title (a `TouchArea` title with an underline) as the fallback.
  It needs a spec change, so the coding agent does not build it alone.
- The proof tests that can run stay in the code, as the tests of the title.

Then the build:

- `ArticleView` gets `in property <bool> has-link` and `callback open-title-link()`.
  `main.slint` binds `has-link` to `open-in-browser-action.enabled`, and runs `root.click-pane(2)` then `root.open-in-browser()` for `open-title-link`.
- The wrapper `Rectangle` has no content size of its own, so it needs a height in the `VerticalLayout`.
  The coding agent sets its `preferred-height` to the `StyledText` height, and checks the wrapper size in the layout, for a title of one line and of three lines, before the look is built.
- While `has-link`, the title is a wrapper `Rectangle` with `accessible-role: button`, `accessible-label: root.title` and `accessible-action-default` that runs `open-title-link`.
  Inside it, a non-selectable `StyledText`: `default-font-size: 20px`, bold, `link-color: Sel.link`, `default-color: Sel.link`, text `@markdown("**[\{root.title}](open)**")`.
  `link-clicked` runs `open-title-link`.
  The interpolation shows the title as plain text.
  Read in the Slint checkout: `from_at_markdown` in `internal/compiler/passes/resolving.rs` parses the markdown with a placeholder for each `\{}`, and wraps the value with `StringToStyledText`.
  The value is put in after the parse, so a `*`, `<`, `[`, `]` or `\` in it is never read as markup.
  The coding agent still proves it by a test, or by owner check 5 if a test cannot read the shown text.
- With no link, the title stays the plain `Text` in `Palette.foreground`: no underline, no wrapper role, no pointer change.
  It keeps the id `title-text`, so every existing click on `title-text` in `ui_test.rs` keeps working.
  A plain `Text` does not accept the press, so the click reaches the `TouchArea` of the view, as the spec says for a title with no link.
  A `StyledText` would swallow it, so the plain title must not become a `StyledText`.
- The two modes are two `if` branches with different ids, so no id repeats.
  The no-link branch is `if !root.has-link : title-text := Text { … }`.
  The link branch is `if root.has-link : title-link := Rectangle { … }`, which holds `title-link-text := StyledText { … }`.
  Slint may reject the two branches or the ids.
  If so, the coding agent settles the ids first, and reports them in the step report.
  The new tests use `title-link` and `title-link-text`.
- Window tests that look for a `StyledText` by type, or that turn on `open-in-browser-action`, can now hit the title in place of the body.
  The coding agent finds every `find_by_type(.., "StyledText")` and every test that sets that action on (for example `enable_every_action` in `ui_test.rs`), makes each lookup unambiguous, and lists each one in the step report.
- `title-size` stays `20px` and stays testable.
- `Sel.link` in `common.slint` holds `Palette.accent-background.mix(Palette.foreground, 0.7)`.
  The body `StyledText` reads it too, so the two links share one color.
- Open in Browser from the title uses the check of Part 2, through the same callback.
- The link span has no hover look and no pressed look.

## Schema

No change.
No migration.

## API

No public API, no new setting and no new environment variable.
No runbook changes, and the project has no runbooks.
`crates/r2s2-core` does not change.
New window items:

- step 1: `callback open-list-top()`.
- step 5: `ArticleView` gets `has-link` and `open-title-link()`, and `Sel.link`.
  The window gets no new property.

## Privacy

No new data is stored or sent.
A link is opened only after the check, so a feed cannot make the app open a `file:` link or a custom scheme from Open in Browser.
The app does not read the owner's database in any step.

## Planning flags (profile)

- Schema change: none.
- Slint version change: none.
  `StyledText` with a link span, `link-clicked` and `KeyBinding` are in the checkout (read there).
  The checkout is on the branch `feat/styled-text-block-quotes`.
  The coding agent reads its `AGENTS.md` before the first `.slint` change.
- New tokio API: none.
- A write-path exception.
  The profile gives `README.md` and `docs/` outside `docs/spec/` to the documentation role.
  Steps 1, 3 and 5 edit `README.md`, and step 5 edits `docs/known-gaps.md`, as milestones 2 and 3 did, because `AGENTS.md` says "Docs follow code".
  The brief for the coding agent must say so.

## Tests that must exist

Each test lives in the `#[cfg(test)]` module of its file.
Window tests are in `crates/r2s2-slint/src/ui_test.rs`.
Tests that need `AppState` with the window are in `src/app.rs`.
"Fails when" names the change that makes the test fail.
The coding agent runs each new test against the old code, or against that change, and sees it fail.

### Step 1: Right Arrow (`app.rs`, `ui_test.rs`)

| Test | Fails when |
|---|---|
| `right_arrow_from_the_sidebar_opens_the_first_row_after_a_key_step` (open, read, saved, scrolled, pane is the list) | the callback is not wired |
| `right_arrow_after_a_click_on_a_sidebar_row_keeps_the_open_article` (the id and the view stay, no second select) | the handler opens row 0 always |
| `right_arrow_with_an_empty_list_only_moves_the_pane_focus` | the handler opens something, or the pane stays |
| `top_article_to_open_is_row_zero_as_shown_and_not_the_first_unread` (list: read, unread) | it reuses `first_unread_or_top` |
| `top_article_to_open_is_none_with_an_article_open_or_an_empty_list` | the open article is ignored |
| `right_arrow_runs_the_callback_while_the_scope_a_toolbar_button_or_a_header_button_has_focus` | the binding sits on the scope only |
| `right_arrow_from_the_list_and_from_the_view_does_not_run_the_callback` | the callback runs in every pane |
| `right_arrow_in_a_folder_with_only_read_articles_opens_nothing` (a filtered list with no row) | the empty list opens an article |

The existing test `right_arrow_in_the_sidebar_moves_to_the_list_and_not_to_the_view` must still pass.

### Step 2: the scheme check (`app.rs`)

| Test | Fails when |
|---|---|
| `is_web_link_accepts_https_http_and_mailto_in_lower_case` | a scheme is missing |
| `is_web_link_refuses_file_javascript_ftp_upper_case_relative_and_empty_links` | the check is a prefix test of one scheme, or ignores case rules |
| `open_in_browser_opens_a_checked_link_and_refuses_the_others` (recorder as opener, through the window callback) | the handler calls `open` with no check |
| `open_link_and_open_in_browser_use_the_same_check` | the two handlers have two checks |
| `a_refused_link_leaves_open_in_browser_enabled_with_no_reason` | the action reads the check |
| `an_opener_error_is_logged_and_does_not_panic` | the error path unwraps |

### Step 3: O and Return (`ui_test.rs`, `app.rs`)

| Test | Fails when |
|---|---|
| `o_runs_open_in_browser_in_every_pane_the_sidebar_included` | the binding checks the pane |
| `o_works_while_a_toolbar_button_a_header_button_or_a_splitter_has_focus` | a focus holder swallows the key |
| `o_does_nothing_while_open_in_browser_is_disabled` | the `enabled` check is missing |
| `return_runs_open_in_browser_in_the_list_and_in_the_view` | Return is not bound |
| `return_does_nothing_in_the_sidebar` | the pane check is missing |
| `return_does_nothing_while_open_in_browser_is_disabled` | the `enabled` check is missing |
| `return_with_a_splitter_focused_follows_the_last_pane` (list and view run, sidebar does nothing) | the splitter takes Return, or the pane is ignored |
| `return_on_a_focused_toolbar_button_activates_that_button_once_and_not_open_in_browser` (a Refresh button, and the Open in Browser button) | the scope runs it too |
| `return_on_a_focused_header_button_activates_that_button_only` | the same |
| `o_and_return_work_after_a_click_in_the_body_text` (start with the sidebar as the focused pane, click the body text, press Return: it runs Open in Browser; the same with O) | the selectable text takes the keys, or the pane switch comes after the Return pane check |
| `the_article_menu_item_open_in_browser_shows_o_and_runs_the_callback` | the shortcut is missing |
| `the_article_menu_keys_are_n_l_and_o_and_the_other_shortcuts_use_control` | the key list in the menu test is not updated |
| `o_and_return_with_a_link_that_fails_the_check_open_nothing` (`app.rs`, recorder) | the key path skips the check |

Existing tests that name "N and L" for the menu keys change to name O too.
The coding agent lists each one in the step report with its reason.

### Step 4: the row (`ui_test.rs`)

| Test | Fails when |
|---|---|
| `the_selected_row_is_a_rounded_rectangle_of_radius_6_inset_6_and_88_high` | the radius, the inset or the height differs |
| `the_rectangle_is_1_pixel_below_the_top_and_two_neighbors_are_2_pixels_apart` | the offset or the height differs |
| `a_row_has_no_divider` (no element of height 1 at the bottom of a row) | the divider stays |
| `the_content_starts_6_pixels_right_of_the_row_edge_and_the_dot_gutter_at_the_rectangle_edge` | the padding is missing |
| `the_right_top_and_bottom_padding_and_the_icon_gutter_and_dot_sizes_stay` | a size changes |
| `the_fill_is_the_accent_in_a_focused_pane_and_gray_in_another_and_none_for_an_unselected_row` | a color moves |
| `the_selected_text_colors_stay` | a text color moves |
| `the_row_height_is_90_pixels` | the height changes |
| `an_unselected_row_draws_no_fill_at_all_in_the_inset_and_the_row_keeps_its_click_area` (a click at the row edge selects it) | the touch area shrinks with the rectangle |
| `the_rectangle_follows_the_list_width` (at the minimum width) | the width is fixed |

### Step 5: the title (`ui_test.rs`)

The proof tests come first.

| Test | Fails when |
|---|---|
| `the_title_shows_the_pointing_hand_over_its_glyphs_and_not_beside_them` (point 1) | the span has no pointer, or the whole block has it |
| `the_title_link_fires_on_release_and_not_on_press` (point 2) | the callback is on press |
| `a_press_on_the_title_block_leaves_the_keyboard_focus_alone_and_keys_still_act` (point 3A, a press on the blank part), and `the_title_default_action_makes_the_view_the_focused_pane_and_gives_the_scope_the_keyboard_focus` (point 3B) | the title takes the focus, or the focus drops |
| `the_title_wrapper_has_the_role_button_and_the_title_as_label_and_its_default_action_opens_the_link` (point 4) | the role, the label or the action is missing |
| `a_click_on_the_blank_part_of_a_wrapped_title_opens_nothing_and_leaves_the_focused_pane` (point 5; an owner check if the glyphs cannot be laid out) | the press reaches the view, or opens a link |

Then the rules:

| Test | Fails when |
|---|---|
| `a_click_on_the_title_glyphs_makes_the_view_the_focused_pane_and_runs_open_in_browser` (also from the sidebar, and from a splitter that had the keyboard focus) | the order is wrong, or the pane stays |
| `a_click_on_the_title_of_a_wrapped_title_hits_the_glyphs_of_each_line` | only the first line is a target |
| `with_a_link_the_title_is_20_pixels_bold_and_in_the_link_color` (size, weight, color from `Sel.link`; the underline is owner check 5) | a size, the weight or the color differs |
| `the_title_link_color_is_the_body_link_color` | the two colors are written twice and differ |
| `with_no_link_the_title_is_plain_text_in_the_text_color_with_no_role_and_no_pointer` | the title is a link with no link |
| `a_click_on_a_title_with_no_link_acts_as_a_click_in_the_view_outside_the_body_text` | a plain title takes the click |
| `a_title_with_star_angle_bracket_square_brackets_or_backslash_shows_as_written` (`*`, `<`, `[`, `]`, `\`) | the title is read as markup |
| `a_title_that_wraps_over_three_lines_stays_inside_the_column` | the wrapper clips or overflows |
| `the_title_is_not_a_tab_stop_and_the_tab_order_does_not_change` | the wrapper takes Tab |
| `an_empty_title_with_a_link_shows_an_empty_title_and_o_and_return_still_open_the_link` (no new rule) | the empty markdown link breaks the view, or the keys stop |
| `a_click_on_a_row_of_the_article_list_still_selects_the_article` | the row click changes |
| `open_title_link_opens_nothing_for_a_link_that_fails_the_check_and_open_in_browser_stays_enabled` (`app.rs`: a window test that calls `open-title-link` with a recorder; the check itself is tested in step 2) | the title path has its own handler with no check |
| `the_title_follows_the_open_article_link_state` (open a linked article, then one with no link, then close) | `has-link` is a constant, or is not bound again when the article changes: the wrapper (`title-link`, role button) is missing with a link, or stays with none |

Rewrite: the test `the_article_title_is_20_pixels` stays as it is.
The tests that click `ArticleView::title-text` stay if the id stays on the plain title.

### Checks that only the owner can do on screen

The window tests read the element tree, not pixels (profile "Tests").
The coding agent does not run `cargo run`.

1. Step 1: with a real folder, a key step in the sidebar, then Right Arrow: the first article opens, the list scrolls to it, and the focus is in the list.
   After a click on a sidebar row, Right Arrow keeps the open article.
2. Step 3: O and Return open the link in the real browser, from the list and from the view.
   The Article menu shows O.
3. Step 3: the macOS dialog check.
   With the Add Feed dialog open and a text field focused, type O and press Return.
   Neither key opens a link, and the main window does not change.
4. Step 4: the rounded row in light and in dark, with the pane focused and not focused.
   The gap between rows, the content position, the unread dot, and the scrollbar over the right margin, also while the pointer is on the bar.
   A narrow list.
5. Step 5: the title look in the real renderer, in light and in dark.
   No hover look and no pressed look: the title looks the same under the pointer and while pressed.
   Also each proof point that no window test could prove: the pointing hand over the glyphs only, a click on the glyphs only, and a click on the blank part after a short last line, which does nothing.
   It has the link color and an underline on each line.
   The pointing hand shows over the glyphs only.
   A click opens the browser, and the view becomes the focused pane.
   A long title that wraps, and the underline of the trailing space of each wrapped line.
6. Step 5: a feed article whose link is not `http`, `https` or `mailto`: a click on the title shows no change.
7. Step 6: the owner retakes `docs/screenshots/main-window-light.png` and `main-window-dark.png`.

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
Step 6 starts only after the owner reports owner checks 3, 4 and 5.

Parallel strands: none.

- Steps 1, 3 and 5 all edit `main.slint`, `app.rs` or `ui_test.rs`, and the key bindings of steps 1 and 3 sit next to each other in one `FocusScope`.
- Step 2 edits `app.rs` and steps 3 and 5 depend on it.
- Step 4 edits only `article_list.slint` and its tests, so it could run beside another step.
  But every step edits `ui_test.rs` and the same spec file, and the merges would cost more than the time that a second strand saves.

## Delivery

Each step is one commit, on the branch `feature/article-polish`.
Each step passes the gate: `cargo test --workspace`, then `cargo clippy --workspace --all-targets` with no warnings for r2s2.
Before a push: `cargo build --release -p r2s2`.
Window tests do not work with `--release`, so the release build is only a build.
Nobody runs `cargo run`, reaches a real host, or reads the owner's database.
No test starts a browser: tests pass a recorder as the opener.
No step runs `cargo fmt`.
The owner pushes.

The spec move: each step moves the rules it makes true from Planned to Behavior, in its own commit.
It replaces the Behavior lines that the rules name.
Rule numbers below follow the order of "Planned":

1. Right Arrow from the sidebar
2. O in every pane
3. Return in the list and the view
4. O in the Article menu
5. the clickable title
6. the same check for Open in Browser
7. the rounded selected row

The step order puts the title last, because it holds the only step that can stop (points 3A and 4).

### Step 1: `feat(slint): Select the first article on Right Arrow from the sidebar`

- Files: Part 1.
  `ui/main.slint`, `src/app.rs`, `src/ui_test.rs`, `README.md`, `docs/spec/main-window.md`.
- Tests: the step 1 table.
- Done when, the spec move: rule 1.
  It replaces the Keyboard line "From the sidebar it goes to the article list."
- `README.md`: the Keyboard row "Left, Right | Move between the panes" says that Right Arrow from the sidebar also opens the first article when none is open.
- `docs/known-gaps.md`: the gap "A focused pane with no selected row shows no focus" stays true.
  It lists an empty list, the start with no article selected, and the article view.
  Right Arrow now selects a row in a list that is not empty, and none of the three listed cases changes.
  The coding agent checks the gap against the finished code, and says in the report whether it holds.
- Owner check: 1.
- First caller: the `RightArrow` binding calls `open-list-top`, in this step.

### Step 2: `fix(slint): Check the link before Open in Browser opens it`

- Files: Part 2.
  `src/app.rs`, `docs/spec/main-window.md`.
- Tests: the step 2 table.
- Done when, the spec move: none.
  Rule 6 names Return, O and the title click, so it stays Planned until step 5.
  The step adds one Behavior line, in the Actions section, for what is true now: the menu item and the toolbar button open only a link that passes the check of the Article view section.
  The line comes from no Planned rule, so it is a named exception to the Coding write path of the profile.
  The coordinator gives it in the step 2 brief, as it does for the README and known-gaps edits.
  Step 3 extends that line to name O and Return.
  Step 5 replaces it with rule 6, which adds the title.
- Behavior lines to rewrite: none.
  The Article view line about a body link stays true, and it is the one source of the check.
- Owner check: none.
  The step has no screen change.
- First caller: `run()` passes the real opener to `connect_open_in_browser` and `connect_open_link`.

### Step 3: `feat(slint): Open the article link with O and Return`

- Files: Part 3.
  `ui/main.slint`, `ui/article_view.slint` (the id of the body text), `src/ui_test.rs`, `src/app.rs`, `README.md`, `docs/spec/main-window.md`.
- Tests: the step 3 table.
- Done when, the spec move: rules 2, 3 and 4.
  They rewrite these Behavior lines:
  - Toolbar: "N and L also work while a splitter has focus" names N, L and O.
  - Toolbar: "Enter and Space activate the focused button" gains the Return rule.
  - Menu bar: the four lines that rule 4 names (the Article menu list, "N and L are the keys", the dialog line, and the `Control` exception line).
  - Keyboard: a line for O and a line for Return.
  - Actions: "This covers N, L and the new shortcuts" stays true.
  - Actions: the line that step 2 wrote names O and Return too, besides the menu item and the toolbar button.
- `README.md` changes in this commit:
  - Keyboard table: a row `O | Open the article's link in the browser`.
  - Keyboard table: a row `Return | Open the article's link in the browser, in the list and the view`.
- Owner checks: 2 and 3.
- First caller: the key scope and the Article menu run the existing `open-in-browser` callback.

### Step 4: `feat(slint): Round the selected row of the article list`

- Files: Part 4.
  `ui/article_list.slint`, `src/ui_test.rs`, `docs/spec/main-window.md`.
- Tests: the step 4 table.
  The tests that read an x offset in a row change by 6 pixels, and the coding agent lists each one with its reason.
  None is deleted or loosened.
- Done when, the spec move: rule 7.
  It replaces the Article list line "The unread dot sits in a narrow gutter before the icon, or before the text when the row has no icon", for the position of the gutter.
  No Behavior line states the 1 pixel divider, so no line goes for it.
  The icon size and the gutter and dot sizes in the design record of the Feed icons section stay, and its positions move as the rule says.
- `docs/design/` is not edited.
- Owner check: 4.

### Step 5: `feat(slint): Open the article link from its title`

- Files: Part 5.
  `ui/article_view.slint`, `ui/common.slint`, `ui/main.slint`, `src/ui_test.rs`, `src/app.rs`, `docs/known-gaps.md`, `docs/spec/main-window.md`, and `README.md` only if the title makes a line false.
- Tests: the step 5 tables.
  The proof tests come first.
  The step stops if point 3A or 4 fails.
  A point that no window test can prove becomes an owner check (see Part 5).
- Done when, the spec move: rules 5 and 6.
  They rewrite these Behavior lines:
  - Toolbar: "Open in Browser is in the toolbar and in the Article menu only" becomes "…, in the Article menu and in the title of the article view only".
  - Article view: "The article title is 20 pixels" also states the bold weight, the link color and the underline while the article has a link.
  - The Actions line that steps 2 and 3 wrote is replaced by rule 6.
  - Article view: "A click in the view outside the body text makes it the focused pane at once" gains the exception for the title block, as the spec line of rule 5 says.
    Its test is `a_click_on_the_blank_part_of_a_wrapped_title_opens_nothing_and_leaves_the_focused_pane` (proof point 5), so no new test is needed.
    If the point moves to an owner check, the line still changes, and owner check 5 covers it.
- `README.md`: the Keyboard rows for Return and O (step 3) stay.
  The README does not name the toolbar or the title, so the step adds no line, unless the finished title makes a README line false.
- `docs/known-gaps.md`, three entries (Appearance and Accessibility):
  - `StyledText` underlines the space at the end of each wrapped line of the title, and the stub looks like a rendering fault.
  - A click on a title whose link fails the check shows no change, because Open in Browser stays enabled and shows no reason.
  - Body links have no underline, so they fail WCAG 1.4.1 at rest, while the title has one.
    The owner may underline them later.
- Owner checks: 5 and 6.
- First caller: the title calls `open-title-link`, which runs the existing `open-in-browser` callback.

### Step 6: docs

For the documentation agent.
It starts only after the owner reports owner checks 3, 4 and 5, because two entries wait for them.
Files: `README.md`, `docs/known-gaps.md`, and any page that names the keys, the list rows or the title.

- `README.md`: check the Keyboard rows that steps 1 and 3 wrote.
  The owner retakes the two screenshots in `docs/screenshots/`, because the rows changed.
  The documentation agent cannot run the app.
- `docs/known-gaps.md`:
  - The entry "The screenshots in `docs/screenshots/` show the toolbar and the headers as they were before the unread filter" also says that the rows have the square look until the owner retakes them.
  - The entry for the dialog check of N and L names O and Return, only after the owner has run owner check 3 and said the result.
  - The look of the rounded row and the title is not tested in the real renderer, until the owner checks 4 and 5.
- `docs/design/` stays as made.
- The milestone table row is not for this step: `docs/plan/` is outside the documentation role's write paths.
  The planning agent or the coordinator changes the row from "Planned" when the milestone lands.

## Risks

- Size.
  The four issues are small, and the plan has five code steps.
  Steps 1 to 4 are small.
  Step 5 is the one with cost: five proofs, a wrapper, a new color name, and 19 tests (6 proof tests and 13 rule tests).
  A cheaper title is the mix (a `TouchArea` over the `StyledText`).
  The owner did not choose it, because its click area includes a blank space that nobody sees.
  The step-back check gives Proceed.
- The title can stop the build.
  Five points are read from the Slint source and are not run.
  Points 3A and 4 stop the step if they fail.
  If the testing backend cannot show the cursor or the link hit area, those points move to the owner checks, and the step goes on.
  The steps before it are safe: the title is step 5, so an owner decision there blocks no other step.
- `StyledText` underlines the space at the end of each wrapped line.
  The stub is a known gap, not a defect of the plan.
- A title whose link fails the check looks like a button, and a click shows no change.
  The spec decides that, and the gap entry records it.
- Return and O are plain keys in the key scope.
  A focused control that takes Return must keep it.
  The tests of step 3 guard the toolbar buttons, the header buttons, the splitters and the body text.
  A new focusable control later must reject Return, or it will also open the link.
- Step 1 opens an article from a key.
  It marks that article read, as a click does.
  The spec says so.
- The row look is not tested in pixels.
  The overlap of the Fluent scrollbar with the rectangle on hover, as the design record says, is an owner check.
- The row step moves every element of the row content by 6 pixels.
  Existing tests that read an offset change, and each must be listed in the report.
- The plan did not run the app, read the owner's database or reach a host.
  It did not run the proof points of the title.

## Open questions

None.
The owner settled these:

- A click on the title block outside the glyphs does nothing (step 5, point 5).
- A point that no window test can prove is an owner check, and the step does not stop for it (step 5, points 1 and 5).
- If point 3A or 4 fails, the coding agent stops and the coordinator asks the owner.
