# Milestone 2: Feed icons and new rows

Spec: `docs/spec/main-window.md`, every rule under "Planned": "Pane limits", "Feed icons", "Sidebar rows" and "Article list rows".
Design: `docs/design/feed-icons/README.md`, section "Chosen".
It holds scale A, the glyph for no icon, site icons as given, and a non-square icon whole on a 12% field.
It also holds no enlargement cap, a read title in the text color, and a sidebar minimum of 180.
Source of the sizes: the "Sizes" table, column A, and `docs/design/feed-icons/common.slint` (`SiteIcon`, `SideRows`, `ArtRows`).
Issue: none.
Decision record: none (the project has no decisions folder).

The rules that this plan builds are the **Not built** rules of the spec.
The order is below.
First the pane limits, then the stored icon with the sidebar, then the article rows.
The fetch comes last.
The steps before it test the icon look with sample images in window tests.

## The request

The owner's words, as the design record quotes them:
"change the list of items to look closer to this [image]. Only use source icons if a folder is selected (not a single feed where all the icons would be the same)."
"change the subscription list to look closer to this [image]. Use the source icons."

## The problem

Today a feed has no icon.
The sidebar rows are compact (32, 28 and 26 pixels) and the article rows are 48 pixels with two lines.
The feed name drops under a list width of 240 pixels.
A read title is gray.
The date shows with no time, and in UTC.
The sidebar can shrink to 140 pixels, and a feed name then shows 2 to 5 letters.

## Scope

All **Not built** rules of the spec, in these groups:

- Pane limits: sidebar minimum 180, window minimum 640 by 400, a restored size raised to the minimum.
- Feed icons: schema version 4, the stored icon, the glyph, the site icon look, the fetch from the site of the feed, the schedule and the limits.
- Sidebar rows: feed icon, folder icon, design A rows, rounded inset selection, one font weight.
- Article list rows:
  - icons for a folder, "Unfiled" or a source;
  - a fixed row of 90 pixels, a top line, and 3 lines shared by the title and the summary;
  - the summary with its Markdown removed;
  - the local time or date, the dot gutter, and the read title color;
  - a two-line tooltip and the spoken description;
  - the full local date in the article view.

## Not in this milestone

- SVG, WebP, GIF and BMP icons.
  The spec accepts PNG, JPEG and ICO only.
- An outside favicon service (the spec forbids it).
- A setting for the retry time, the limits or the icon look.
- A text size larger than the system default.
  The design record did not test it.
- A new look for a source row: it keeps no icon.
- Screen reader support (still off in this Slint build, see `docs/known-gaps.md`).
- A format pass: no step runs `cargo fmt`.

## Facts that shape the plan

- The sync loop is one task on a current-thread runtime, with the only write connection of its thread.
  A run (`refresh_all`) is awaited inside `synced(...)`, so the loop cannot take a command while a run is open.
  An icon attempt must run apart from it, as a spawned task that owns no store handle.
  The tasks send their result to the loop on a channel, and the loop writes the store.
- `SqliteStore` holds a `Connection`, which is not `Sync`, so a task cannot share it.
- `FeedFetcher` has no `dyn` form, and the loop is generic over it.
  The icon fetcher follows the same shape, as a second trait with a fake for the tests.
- The window tests exist: `crates/r2s2-slint/src/ui_test.rs` drives the real `AppWindow` with the Slint testing backend.
  It reads sizes, positions, colors and tooltips of the `.slint` elements.
  The profile's trap "No test runs the `.slint` files" is out of date.
  The plan does not edit the profile, and the coordinator will raise that line with the owner.
  This plan uses window tests for the sizes and colors.
  What they cannot check is a pixel, so the look in the real renderer is an owner check.
- `slint::Image::load_from_data(&[u8], Option<&str>)` is public API, and Slint's image decoders are on in this build.
  So the app needs no PNG decoder of its own, and the core needs `image` only from step 6.
- `image` 0.25.10 is in the lock file, pulled in by Slint, with the `png` and `jpeg` decoders only.
  The core needs the `ico` feature, and that brings in the `bmp` decoder too.
  So the core tests the format against an allow list (PNG, JPEG, ICO) before it decodes.
  A BMP stays refused.
- The ICO decoder of `image` picks the entry by bits per pixel first and by size second (`best_entry`).
  The spec says "largest entry".
  So the core picks the entry itself.
  An ICO directory entry with a width or height of 0 means 256.
- `html5ever` 0.40.1 and `url` 2.5.9 are in the lock file, through `htmd` and `reqwest`.
- feed-rs 3.1.0 has `Feed.icon` and `Feed.logo`, both `Option<Image>`.
  Atom `<icon>` is `icon`, and Atom `<logo>` and RSS `<image>` should be `logo`.
  Step 8 confirms that with fixtures.

## Design, by part

### Part 1: pane limits (step 1)

Files: `crates/r2s2-slint/src/layout.rs`, `crates/r2s2-slint/ui/main.slint`, `crates/r2s2-slint/src/app.rs` (`WindowState`).

- `PaneLayout::SIDEBAR_MIN` goes from 140 to 180.
- The window minimum width is 290 + 160 + 180 + 2 × 5 = 640.
  `main.slint` sets `min-width: 640px`, and `min-height` stays 400.
  The preferred size stays 1100 by 700.
- `layout.rs` gains `PaneLayout::WINDOW_MIN_HEIGHT` (400) and a function `window_min_width()`, the sum above.
  The window test checks that `minimum-window-width` of `main.slint` equals it.
- `WindowState::load` raises a saved size to the minimum.
  A new pure function `raise_to_minimum(size) -> size` does it, with the constants from `layout.rs`, so that no number repeats.
  The saved values stay as the owner left them until the next save.
- Tests that name 600 or 140 are rewritten to 640 and 180.
  They test the rule that the spec replaces, so this is not a loosening.
  They are the `layout.rs` tests.
  They are also the `app.rs` tests `save_session_saves_the_wanted_widths_not_the_shown_ones` and `restore_sets_the_wanted_widths_and_never_changes_the_saved_ones`.
  Those two set a width of 600, near lines 3494 and 3550.
  The `ui_test.rs` tests that name 600 or 140 are rewritten too, for example near lines 307, 326, 1094 and 2175.

### Part 2: stored icon, and the icon in a sidebar feed row (step 2)

Files: `crates/r2s2-core/src/db/schema.rs`, `db/queries.rs`, `db/mod.rs`, `crates/r2s2-slint/src/app.rs`, `ui/types.slint`, `ui/feed_list.slint`, new `ui/site_icon.slint`, new `ui/icons/lucide/rss.svg` and `folder.svg`.

Core:

- `migrate_v4`: see "Schema".
- `get_feed_icons() -> Vec<(i64, Vec<u8>)>` on `SqliteStore`, not on a store trait, as `rename_folder` and the session functions do.
  It lists the feeds that have an icon.
  The app calls it at start, so it has a caller in this step.
  The tests put an icon in a feed with plain SQL.
  The write query and the attempt time come with their first caller, in step 7.
App:

- `AppState` gains `icons: HashMap<i64, slint::Image>`.
  `run` loads it once, from `get_feed_icons`, before the first `reload_sidebar`.
  `reload_sidebar` drops the entries of feeds that no source lists.
  The app turns each PNG into an image with `Image::load_from_data(&png, Some("png"))`.
  A PNG that does not load is logged and left out, so the row shows the glyph.
- This step has no `set_icon`: nothing would call it before step 7, and clippy would warn.
  Step 7 adds `AppState::set_icon(feed_id, Option<Image>)`, with its caller in `apply_update`.
- `FeedListItem` gains `icon: image` and `has-icon: bool`.
  `build_feed_items` takes the icon map.
  `set_feed_unread` copies only the counts, as today, so it does not touch icons.
- Lucide files.
  The repo names no Lucide release.
  The coding agent fetches `rss.svg` and `folder.svg` in this step, once, as the owner approved.
  It takes the newest Lucide release whose copies of the existing SVG files in `ui/icons/lucide/` are identical to ours.
  The owner also approved the fetch of those upstream copies from Lucide's public GitHub releases, to find that release.
  It compares them byte for byte, and checks that the license file is the same as `ui/icons/lucide/LICENSE`.
  It names the release in the step report and in the commit body.
  If no release matches, it stops and reports.
  Step 3 uses `folder.svg` from the repo.
- `site_icon.slint` holds `SiteIcon`, from the design source:
  - A site icon is drawn as the site gives it: no backing tile, no ring.
  - No icon: the Lucide `rss` glyph at 56% of the square, on a tile.
    The tile is the selected-row text color at 6% on a selected row in the focused pane.
    It is the text color at 8% on a selected row in an unfocused pane.
    It is the text color at 12% on any other row.
    The glyph is the selected-row text color on a focused selected row, and the secondary text color elsewhere.
  - An icon whose width differs from its height is drawn whole, centered, on a field in the text color at 12% on every row.
  - A small icon is drawn at the icon size, with no cap.
  - The corners are rounded.
  - The component and its inner `Image` set `accessible-role: none`, so the label of a row stays its title.
    The `Text` items of the rows set it too.
- The feed row gets its final horizontal layout in this step.
  It has no chevron slot.
  The 20 pixel `SiteIcon` (radius 5) sits at 8 + (L − 1) × 12 + 38 pixels from the pane edge, for a feed at level L.
  The title follows with a 4 pixel gap.
  Step 3 moves the folder and source rows, the heights and the selection.
  The folder icons that the feed icon aligns to arrive in step 3.
- `README.md` is not in the coding agent's write paths.
  After the code commit of this step, the coordinator runs the documentation agent.
  It amends that commit with the change to the sentence "The toolbar icons come from Lucide", so that the sentence names the new icons.
  It changes nothing else.
- No step before step 7 writes an icon to a database that the owner can open.
  The window tests give a row a sample image made with `Image::from_rgba8`.

### Part 3: sidebar rows (step 3)

Files: `ui/feed_list.slint`, `ui/types.slint` (no new field), `src/app.rs` (no change expected), `src/ui_test.rs`.

- Row pitch 32 for source, folder and feed rows.
  The selection is a rounded rectangle (radius 6), inset 6 left and right, 30 high, 1 pixel from the row top.
  So rows are 2 pixels apart.
  The list has 6 pixels of space at the top, as `SideRows` has.
  `ListView` has no padding, so `feed_list.slint` wraps it in a `VerticalLayout` with `padding-top: 6px`.
  Those 6 pixels sit outside the scroll area, so they do not scroll.
  A spacer row is not used.
  The new test `the_sidebar_list_starts_6_pixels_below_the_header_and_the_space_does_not_scroll` checks both facts.
- Content starts 8 pixels from the pane edge (the inset plus 2).
  Each folder level adds 12 pixels.
  The icon of a folder at level L is at 8 + L × 12 + 28 pixels.
  A feed icon is 10 pixels right of the icon of its folder, so a feed at level L is at 8 + (L − 1) × 12 + 38.
  `FeedListItem.indent` already holds the level: 1 and 2 with several sources, 0 and 1 with one.
- A feed row has its final layout from step 2.
  A folder row and a source row keep the 24 pixel `TouchArea` for the chevron, now 32 pixels high.
- The `TouchArea` of the row title covers the left strip of 8 + L × 12 pixels as well.
  A click in that strip selects the row, as a click on the title does.
  A feed row has no chevron there, so the click selects it.
- The Lucide `folder.svg` comes from step 2.
- A folder row, "Unfiled" included, shows a 20 pixel Lucide `folder` icon after the chevron, colorized with the chevron color in every state.
  A source row has no icon.
- The right padding of a row is 12 pixels (the inset plus 6), as `SideRows` has it.
  The code has 8 today.
- Titles are 13 pixels, one weight for folder and feed rows (400).
  The source title keeps its 14 pixel size and its heavy weight, as design A draws it.
  The count is 12 pixels with the 8 pixel gap, as today.
- The context menu, the click targets, the tooltip for a cut title, the accessible role, label, description and state of a row stay as they are.
- Window tests of `ui_test.rs` for the replaced rules are rewritten:
  - `the_sidebar_rows_are_32_28_and_26_pixels_high` becomes 32, 32 and 32.
  - `the_chevron_is_a_24_pixel_target_with_an_icon` takes the folder height of 32.
  - The tests that read a title or a count position are rechecked against the new padding.
  - Tests of kept rules (the selected-row colors, 4.5:1, the count gap, no chevron on a feed) stay as they are, apart from element ids.

### Part 4: article rows (step 4)

Files: `ui/article_list.slint`, `ui/types.slint`, `ui/main.slint`, `src/app.rs`, `src/ui_state.rs`, `src/ui_test.rs`.

Rust, as pure functions with tests:

- `row_time(published: Option<DateTime<Utc>>, now: DateTime<Utc>, tz: &impl TimeZone) -> String`.
  The same local calendar day as `now` gives "%H:%M" (24 hour).
  Any other day, a future day included, gives "%b %d, %Y".
  No date gives an empty string.
  The app calls it with `Utc::now()` and `chrono::Local` when the list loads, and the text stays until the next load.
  The tests use `FixedOffset`, so they do not depend on the machine's zone.
  `crates/r2s2-slint/Cargo.toml` gains `chrono = "0.4"`, a new direct dependency of the app crate.
  It is in `Cargo.lock` already, through the core.
- `view_date(published, tz) -> String`: always "%b %d, %Y" in the local zone.
  `select_article_in_window` uses it for the article view, which formats the UTC date today.
- `row_summary(body: Option<&str>) -> String`: the stored text with its Markdown removed.
  It lives in `rich_text.rs`, and it parses with `PARSER_OPTIONS` of that file plus `Options::ENABLE_TABLES`, so the article view keeps its options.
  `PARSER_OPTIONS` becomes `pub(crate)` if it is not.
  A text of 4 KB or less is read whole.
  A longer text is cut at the last line break within its first 4 KB, or at a `char` boundary when there is none.
  Text that the cut leaves open shows as the parser gives it, so a mark or part of a URL can show.
  The event handling is this:
  - `Text`, `Code` and the text of a code block are kept.
  - Text inside an `Image` is dropped, with the image.
    A link that holds only an image has no text left, so it adds nothing.
  - Text inside a `Link` is kept, and the URL is dropped.
    The handler buffers the text of a link.
    When the text equals the target, it drops the link whole, as it does an autolink.
  - A link of type `Autolink` or `Email` is dropped, with its text.
  - A rule is dropped.
  - An HTML block (`Html` events) is dropped whole.
  - Inline HTML (`InlineHtml` events) is dropped, so the tags go and the text between them stays.
  - A table keeps its cell text.
    The pipes and the separator row are not events, so they go.
  - One space is added at a `SoftBreak`, at a `HardBreak` and at the `End` of each block.
    The blocks are a paragraph, a heading, a list item, a quote, a code block, a table cell and a table row.
  - A `<br>` in raw HTML is a line break, so it adds one space too.
    It is an `InlineHtml` event, so the handler checks its tag name before it drops the tag.
  - At the end, every white-space run becomes one space, and the ends are trimmed.
    The no-break space (U+00A0) counts as white space.
  It then cuts the output at 1000 characters, which no row can show.
  A body that gives an empty text, such as a lone rule or raw HTML, shows the title alone.
- The summary is built only for the rows that the `ListView` asks for.
  The list loads every article of its source, with no `LIMIT`, and each `Article` already holds its stored text.
  So parsing all of them at each load would cost time, and it would repeat at each selection.
  A new `ArticleRows` type implements `slint::Model<Data = ArticleItem>` over the loaded `Article`s.
  Its `row_data(i)` builds the `ArticleItem` of row `i`, with the icon from the cache and the summary from the summary cache.
  It replaces the `VecModel<ArticleItem>` of `AppState`.
- The summary cache lives in `AppState` and stays across selections.
  It maps an article id to its feed id, a hash of the part of the stored text that the row reads, and the stripped text.
  `row_data` parses again only when the article is not in the cache or its hash changed.
  `reload_articles` drops the entries of the feeds that the new list covers, for the articles that the list no longer holds.
  So the cache holds no entry for a deleted article, and a selection of another list keeps the entries of this one.
  Each entry is at most 1000 characters, and only rows that were shown are in it.
  A counter of parses lets a test see this.
- `shows_feed_icons(&Selection) -> bool`: true for a folder (also a folder that holds one feed), "Unfiled" and a source.
  False for a feed and for nothing.
  The window property comes from `ui_state`, so the rule depends only on the kind of the selected row.
- `ArticleItem` gains `summary: string`, `icon: image` and `has-icon: bool`.
  `published-at` now holds the row text (the time or the date).
  `ArticleRows` builds each item with the icon map, `now` and the zone.
  `reload_articles` and `UiUpdate::FeedMetaUpdated` keep updating `feed-name`.
  The article rows take each icon from the `AppState` cache, never from the sidebar rows.
  Step 7 makes `set_icon` update these rows too.

Slint (`article_list.slint`):

- A fixed row of 90 pixels, with padding 10 top, 10 bottom and 12 right.
- Left to right: the gutter, then the icon, then the text column.
  The gutter is 20 pixels wide.
  The unread dot is 8 pixels, centered in the gutter and on the top line.
  The icon is a `SiteIcon` of 46 pixels with radius 8, and a 10 pixel gap follows it.
  The icon and the gap show only while `show-icons` is true.
  A read row keeps the gutter.
  With `show-icons` false, no icon and no icon slot are drawn.
- The top line is 16 pixels high.
  The feed name is on the left, 12 pixels, semi-bold, cut with an ellipsis.
  The time or date is on the right, 12 pixels, whole.
  The room for the name is the line width minus the time width minus 8.
  It is never below zero.
  The name is hidden when the room is under 14 pixels.
  The 8 pixel gap stays when the row has no date.
  There is no list width threshold.
- Below it, the title and the summary share 3 lines.
  Both are 13 pixels.
  The title is bold when unread and regular when read, in the text color in both cases.
  The summary is in the secondary color.
  The title takes up to 3 lines, the summary takes the rest, and an empty summary leaves the title alone.
  A title that does not fit ends with an ellipsis.
  A summary that does not fit ends with an ellipsis at the end of the lines that the title leaves.
  The design source measures one line with a hidden probe text, and the step keeps that.
- Colors on a selected row in the focused pane: every text, the dot and the glyph use the selected-row text color, as today.
  In an unfocused pane the row is gray with the normal colors.
  These rules stay, so their tests stay.
- The tooltip is a `Tooltip` with two `Text` items: the full feed name in bold, then the full title.
  It follows the content shape of `ToolButton` in `toolbar.slint`, so a test can read it.
  It shows when the title is cut, or the feed name is cut or hidden.
- Accessible: label is the title.
  The description is "Unread, " (only while unread) plus the feed name and the row text, with a comma.
  It is the same at every list width.
  The icon, the glyph and the dot add no label and no role.
- `main.slint`: `min-width` is unchanged here.
  `ArticleList` gets `show-icons` from `ui_state`.
- Window tests of `ui_test.rs` for the replaced rules are rewritten (the list is in "Tests that must exist").

### Part 5: the site link (step 5)

Files: `crates/r2s2-core/Cargo.toml`, `src/feed/parser.rs`, `src/feed/fetcher.rs`.

- A link is usable when its `href`, trimmed, is not empty and resolves to an absolute `http` or `https` URL.
  Only usable links count, for the alternate rule and for the first-link fallback.
  The `rel` value is one value, compared without regard to case, as Atom defines it.
  So `self alternate` is not `alternate`.
- `parse_feed(bytes, feed_id)` keeps its signature, and the core passes no base URI to the parser.
  A base URI would change the id that feed-rs makes for an entry with no id.
  It hashes the first link and the title, and `Link::new` resolves every link against the base.
  Each such article would then be inserted again as new and unread.
- feed-rs applies an in-scope absolute `xml:base` to the links itself, from the link or its nearest ancestor that has one.
  A relative `xml:base` with no absolute base above it is not used.
  So the links that `parse_feed` returns are absolute, or relative with no base in scope.
- `ParsedFeed` gains `links: Vec<FeedLink { href, rel }>`, in feed order.
  `parse_feed` leaves `site_url` as `None`.
  A new function `site_link(links, base: &Url) -> Option<String>` picks the first usable link with `rel="alternate"` or no `rel`, and else the first usable link.
  It resolves only the chosen candidate with `Url::join` against `base`, which `HttpFetcher::fetch` takes from `response.url()` (the final feed URL after redirects).
  `HttpFetcher::fetch` then sets `site_url` from it.
  This uses the `url` crate, a new direct dependency of the core.
  The `ParsedFeed` literal in `sync/mod.rs` (line 306) gains `links: Vec::new()`.
  The `parse_feed` calls in the tests keep their arguments.
  One assertion changes: `extracts_feed_title_and_site_url` reads `parsed.site_url`, which is now `None`.
  The test is rewritten to the new rule, not loosened.
  It checks the title, then that `parsed.links` holds the feed's links in order, and that `site_link` on them gives a URL that starts with `https://example.com`.
- A 200 stores the result as `site_url` in the one save of that answer, as the spec section "Saving a fetch" says.
  That changes the stored `site_url` of some feeds at their next 200.
  A 200 with no usable link sends none, and `COALESCE` keeps the stored value.
  A 304 sends none, so the stored value stays.
- The app uses `site_url` only in tests, and "Open in Browser" does not use it.
  The effect of this step is the stored value, which step 8 reads.

### Part 6: the icon fetcher (step 6)

Files: `crates/r2s2-core/Cargo.toml`, `src/store.rs`, `src/feed/icon.rs`, and the module list of `src/feed/`.

The core is a library crate, so its `pub` items raise no dead-code warning.
This step adds the fetcher and its tests.
The loop calls it from step 7.

- New trait in `store.rs`, next to `FeedFetcher`:
  `trait IconFetcher: Send + Sync + 'static { fn fetch_icon(&self, request: IconRequest) -> impl Future<Output = Result<Vec<u8>, IconError>> + Send; }`.
  It gives the stored PNG, or an `IconError` when every candidate failed.
- `IconError` holds the kind of the last failure: fetch error, status, size cap, timeout, format, dimensions, decode or task failure.
  The loop logs the feed URL and that kind, and nothing of the response text.
- `IconRequest { feed_url, site_url: Option<String> }`.
  Step 8 adds the feed images.
- `HttpIconFetcher` (real, in `feed/icon.rs`):
  - Its own `reqwest::Client`: the same user agent, no cookie store, and a custom redirect policy.
    `icon_client_builder(limits: &Limits)` returns the `ClientBuilder` with that policy.
    The policy follows at most `limits.redirects` redirects (5), and refuses any target that is not `http` or `https`.
  - `HttpIconFetcher::new()` builds it as is.
    `HttpIconFetcher::with_client(client, limits)` is `#[cfg(test)]`.
    It takes a client that a test built from `icon_client_builder(&limits).no_proxy()`.
  - `fetch_candidate(url, limits)`: one request, in one `tokio::time::timeout` of 10 seconds for the whole request and body.
    The body is read with `Response::chunk()` and stops with a failure above 256 KB.
    A non-success status fails.
    Each failure gives an `IconError` kind.
  - This step has one candidate: `/favicon.ico` at the origin of `site_url`, or of `feed_url` when there is no site link.
    The origin is scheme, host and port, with no user info.
    Step 8 puts the real candidate list around it.
  - `normalize(bytes) -> Result<Vec<u8>, IconError>`:
    1. The format comes from the bytes (`image::guess_format`), and must be PNG, JPEG or ICO.
       Any other format fails, even though the build can decode it.
    2. For ICO, it picks the largest entry itself, by width × height and then by bits per pixel, with a size of 0 read as 256.
       It then builds a one-entry ICO for the decoder.
    3. It reads the dimensions from the decoder header, and fails above 1024 in either direction, before any pixel decode.
    4. It decodes with `image::Limits` set, scales down to fit 128 by 128 with the aspect kept, never up, and writes one PNG (RGBA).
  - `normalize` is CPU work, so the fetcher runs it in `tokio::task::spawn_blocking`, which the `rt` feature gives.
    A `JoinError` from that task (a panic or a cancel) becomes an `IconError` of the task-failure kind, through one small function.
  - `Limits { response_bytes: 256 * 1024, timeout: 10 s, redirects: 5 }` is `pub(crate)`.
    A test makes one with short values.
    The defaults are constants, not settings.
    The 60 second bound of a whole attempt is not here.
    The scheduler of step 7 owns it.
- Cargo: the core gains `image` with the features `png`, `jpeg` and `ico`.
  The `ico` feature brings in the `bmp` decoder, which the allow list keeps out.

### Part 7: the stored result, the scheduler, the loop and the app (step 7)

Files: `crates/r2s2-core/src/store.rs`, `src/sync/mod.rs`, `src/db/queries.rs`, `src/db/mod.rs`, `src/model/mod.rs`, `crates/r2s2-slint/src/app.rs`, and the article model of Part 4.

- `Feed` gains `icon_attempted_at: Option<DateTime<Utc>>`, and `get_feeds` reads it.
  Every `Feed` literal in the tests gains the field.
- `SqliteStore::set_feed_icon(feed_id, feed_url, png: Option<&[u8]>, attempted_at) -> bool`: with `Some`, it stores the PNG and the time.
  With `None`, it stores only the time, so a failed attempt keeps the old icon.
  It writes `WHERE id = ? AND url = ?` and returns true when a row matched.
  The id of a deleted feed can come back, because `feeds.id` is `INTEGER PRIMARY KEY` with no `AUTOINCREMENT`.
  The URL check keeps the result of an old attempt away from the new feed.
- The loop (`sync/mod.rs`) becomes generic over `I: IconFetcher`.
  `spawn_sync_loop` and `run_sync` gain the fetcher argument.
  Every test call of `run_sync` and of the `sync_for` helper in `sync/mod.rs` gains it too, with a fake that no test of that kind calls.
- A new `IconScheduler` holds these:
  - the fetcher and the `Semaphore` of 4;
  - the duration of one attempt, 60 seconds, as an argument of `IconScheduler::new`, so a test can pass a short one;
  - the in-flight set of feed ids;
  - a map of the attempt times that it settled, keyed by `(feed_id, feed_url)`;
  - both ends of the done channel, which is unbounded so that a drop guard can send.
- `schedule(feed, request, force)`:
  - It drops the call when the feed is in the in-flight set.
  - Unless `force`, it drops the call when the last attempt is under 7 days old.
    An attempt time in the future counts as due, so a clock set back does not stop attempts.
  - It then adds the feed to the set and spawns a task that waits for a permit and calls the fetcher.
  - The last attempt is the later of `feed.icon_attempted_at` and the settled map entry for that feed id and URL.
    The feed list of a run is a snapshot, and an attempt can settle after the snapshot.
    The map keeps that attempt visible to the rest of the run.
- The task acquires its permit, and then wraps the fetcher call in `tokio::time::timeout` of the scheduler's duration.
  So the 60 seconds start when the attempt gets its slot, and the home page of step 8 is inside them.
  A request that still runs at 60 seconds is dropped, and a timeout counts as a failed attempt.
  This is the only 60 second timer.
- The task owns a guard.
  The guard sends `IconDone { feed_id, feed_url, png: Option<Vec<u8>> }` when the task ends, and sends it on drop when the task panics.
  So the feed always leaves the in-flight set, and the next `schedule` for it runs.
  The loop logs the error when there is one.
- `settle(done, store, tx_ui)` removes the feed from the set and calls `store.set_feed_icon(feed_id, feed_url, png, now)`.
  It records the time in the map only when a row matched.
  It sends `UiUpdate::FeedIconUpdated { feed_id, png }` only with a PNG and only when a row matched.
  So the loop stays the only writer, and an attempt for a deleted feed, or for a feed whose id came back, changes nothing.
  The attempt time is `Utc::now()` at that moment, as `last_fetched_at` is.
- Two places read the done channel.
  The outer `select!` has an arm for it.
  That arm is not polled while `synced(refresh_all(..))` runs, so `refresh_all` and `refresh_feed` read it too.
  Each waits with a `select!` over its article fetches and `icons.next_done()`, and settles each result at once.
  So an icon can reach the window before `SyncDone`, while a slow article fetch still runs.
  The two places never run together, because the loop is inside one or the other.
- `apply_fetch` returns what the schedule needs.
  After a 200 it is the `site_url` as stored after that 200: the new usable link, else the kept one.
  After a 304 it is the stored `site_url`.
  After an error it is nothing.
  After a failed article fetch, and after a failed save as "Saving a fetch" says, it schedules no attempt and records no time.
  This holds for Refresh Feed too.
  A stored `site_url` that is not an absolute `http` or `https` URL counts as none, so the home page is the origin of the feed URL.
- `RefreshFeed` passes `force = true`.
  `RefreshAll`, the first refresh, the timed refresh and `AddFeed` pass `false`.
  A new feed has no attempt time, so it is due.
- `SyncStarted` and `SyncDone` never wrap an icon attempt.
- `UiUpdate::FeedIconUpdated { feed_id, png: Vec<u8> }` is new.
  The app's `apply_update` decodes the PNG and calls `AppState::set_icon`.
  An id that no feed has is ignored.
- `AppState::set_icon(feed_id, Option<Image>)` updates the cache, the sidebar rows of that feed and the article rows of that feed.
  The article rows change through `row_changed` of the article model.
- `run` in `app.rs` builds the `HttpIconFetcher` and passes it to `spawn_sync_loop`.
  A failure to build it stops the app with the error, as `HttpFetcher::new()?` does.
- The real fetcher has one candidate here.
  A site with a root favicon shows its icon, and the product works.

### Part 8: the candidate list (step 8)

Files: `src/feed/icon.rs`, new `src/feed/icon_links.rs`, `src/feed/parser.rs`, `src/store.rs`, `src/sync/mod.rs`, `crates/r2s2-core/Cargo.toml`.

- `ParsedFeed` gains `image_urls: Vec<String>`: Atom `icon`, then `logo`, and RSS `image` (feed-rs reads it as `logo`).
  `image_urls` skips an empty URI.
  feed-rs 3.1.0 returns no image for an RSS `<image>` with no `<url>` (`handle_image` gives `None` for an empty URI), so the filter is a guard.
  This step confirms the RSS 0.9 and 1.0 parsers with fixtures.
  The two `ParsedFeed` literals gain the field: the one in `parse_feed` and the one at `sync/mod.rs:306`.
  `IconRequest` gains `feed_images`.
  After a 200 the request holds the parsed images, and after a 304 it holds none.
  `parse_feed` has Atom and RSS fixtures in this step, so the code and its tests land together.
- `fetch_home(url, limits) -> Result<Home { final_url, html }, IconError>`:
  - One request, 10 seconds for the whole read, up to 5 redirects, only `http` and `https`.
  - It reads at most 1 MB, in chunks, with a deadline.
    A cap, a timeout or a read error after some bytes ends the read, and the bytes read are used.
  - A status that is not a success, or an error with nothing read, makes the home page unreadable (an `Err`, which the walk logs and goes on from).
  - The text is `String::from_utf8_lossy` of the bytes.
- `icon_links.rs`:
  - `declared_icons(html, page_url) -> Declared { touch: Vec<Url>, icon: Vec<Url> }`.
  - It uses the tokenizer of `html5ever` (already in the tree, new as a direct dependency) with a sink that collects `<link>` tags.
    The sink returns `TokenSinkResult::RawData` after these tags: `script`, `style`, `title`, `textarea`, `xmp`, `iframe`, `noembed`, `noframes` and `plaintext`.
    So a `<link rel=icon>` inside a `<script>` string is not a candidate.
    A cut page is fine for a tokenizer: a tag that the cap cuts is lost, and the rest stays.
    If the 0.40 tokenizer API cannot do this, the coding agent stops and asks.
  - `rel` is a list of tokens, matched without regard to case.
    `apple-touch-icon` and `apple-touch-icon-precomposed` give `touch`, and rank together by size and page order.
    A link whose `rel` holds both touch tokens, or a touch token and `icon`, is one candidate, in `touch` only.
    A link whose `rel` holds both `icon` and `apple-touch-icon` counts as `apple-touch-icon`.
    A `rel` that holds the token `icon` (also `shortcut icon`) gives `icon`.
  - `sizes` is read as `WxH` tokens.
    A link that declares several sizes ranks by its largest (width × height).
    `any`, no `sizes`, or an unreadable `sizes` rank with the unsized links.
    Within each kind: sized links by largest first, then the unsized ones in page order.
    Equal sizes keep page order.
  - A relative `href` resolves against `final_url` of the home page, after redirects.
    An empty `href` is dropped, and so is one that does not resolve to a URL.
    A candidate that is not `http` or `https` (a `data:` URL, for example) is dropped, because only those are fetched.
    A repeated URL is kept once, at its best place.
    All of this happens before the cut to 8.
- `candidates(request, home) -> Vec<Url>`:
  1. the declared links, `touch` then `icon`, cut to the 8 best in that order after the drops above;
  2. `/favicon.ico`.
     Its origin is that of `home.final_url`.
     With no readable home page, it is the origin of the site link, or of the feed URL when there is no site link;
  3. the feed images, resolved against the feed URL.
- An origin is scheme, host and port, with no user info.
- A URL counts once in the whole walk.
  The walk keeps the set of URLs it has tried.
  `/favicon.ico` and a feed image are skipped when that URL is in the set.
  A declared link that failed is not requested again.
- The home page URL is `site_url`, or the origin of the feed URL when there is none.
- The walk is one request after another: the home page, then each candidate.
  The first that gives a PNG after `normalize` ends it.
  A candidate moves to the next one when it fails.
  It fails on a fetch error, a cap hit, a format that is not accepted, an image over 1024 pixels or a decode error.
  The 60 second bound of step 7 ends the whole attempt, home page included, and the attempt counts as failed.
  When all fail, the result is the last `IconError`, and the attempt time is still stored.

## Schema

`migrate_v4` runs in one transaction with `PRAGMA user_version = 4`, as `migrate_v3` does:

```sql
ALTER TABLE feeds ADD COLUMN icon BLOB;
ALTER TABLE feeds ADD COLUMN icon_attempted_at TEXT;
```

- Two `schema.rs` tests assert version 3: `each_step_sets_its_own_version` and `no_database_keeps_a_feedly_column_or_source`.
  Step 2 rewrites them for version 4, so the rule they test stays and they do not loosen.
- Existing rows: both columns are `NULL`, and every other value stays.
  No table is rebuilt and no index is added.
- A `NULL` attempt time means the feed is due at its next sync.
  So after the upgrade, every existing feed gets one icon attempt, 4 at a time.
- `icon` holds one PNG of at most 128 by 128.
  `icon_attempted_at` holds an RFC 3339 UTC string, as `last_fetched_at` does.
- A failure rolls the transaction back.
  The database stays at version 3, and the app stops with the error.
- There is no down step.
  An older build opens a version 4 database and works, because its queries name their columns.
  That is not a supported path.
- Deleting a feed deletes its icon, because the icon is a column of the row.

## API

- Core, in the crate: `IconFetcher`, `IconRequest`, `IconError`, `HttpIconFetcher`, `UiUpdate::FeedIconUpdated`, `Feed.icon_attempted_at`, `ParsedFeed.links`, `ParsedFeed.image_urls`, `SqliteStore::get_feed_icons` and `set_feed_icon`, and `spawn_sync_loop` with one more argument.
  `set_feed_icon` takes the feed URL and returns whether a row matched.
- App: `FeedListItem.icon` and `has-icon`, `ArticleItem.summary`, `icon` and `has-icon`, `ArticleList.show-icons`.
  `ArticleItem.published-at` keeps its name and now holds the row text.
- No external API and no command line option.
- No new setting and no new environment variable.
  The limits are constants.
- No runbook changes: the project has no runbooks.
- Cargo (core): new direct dependencies `url` (step 5), `image` (`default-features = false`, features `png`, `jpeg` and `ico`, step 6) and `html5ever` (step 8).
  All three are in `Cargo.lock` already.
- Cargo (app): new direct dependency `chrono = "0.4"`, in `Cargo.lock` already, for `row_time` and `view_date`.
  No new tokio feature: the plan uses `spawn`, `Semaphore`, `time::timeout` and `mpsc`, and the crate has `rt`, `time` and `sync`.
  No new `reqwest` feature: `Response::chunk()` and `redirect::Policy::custom` need none.
  Steps 6 to 8 check that with a build.
  `spawn_blocking` is part of `rt`.
- No Slint version change.
  The local checkout reports 1.20.0, and the crate asks for `slint = "1.19"`, as today.
  The plan uses `Image::load_from_data` in the app and `Image::from_rgba8` in window tests, which are public API.

## Privacy

- The app contacts a new set of hosts: the home page of each feed, and each icon URL that the page declares.
  Those can be on another host than the feed, such as a CDN.
  The requests carry only the `r2s2/<version>` user agent, and no cookie, no login and no data of the owner.
- No outside favicon service is used.
- LAN and loopback addresses are allowed by the spec, so a feed can point an icon at a local address.
  The response is capped, decoded as an image, and stored only when it is an image.
  The log holds the URL and the failure kind, and no text of the response.
- No step reads the owner's database, runs the app, or reaches a real host.
  All tests use the in-memory store and local servers.

## Tests that must exist

Each test is seen to fail first, by running it against the old code or against a small break of the new code.
Tests use `SqliteStore::open_in_memory()`, paused tokio time where the loop's schedule is tested with a fake `IconFetcher`, and local servers (`127.0.0.1`, a client with `no_proxy`).
A paused clock jumps ahead whenever the runtime is idle, and a runtime that waits on a real socket is idle.
So every test with a real socket runs in real time, with short `Limits`.
The stall tests do the same.
`TestServer` is a test helper in `feed/icon.rs`.
It serves several requests on a free local port.
Each path has a scripted answer: a status, headers, a body, a redirect, a stall or a body over a cap.
It records the paths that it got, in order.
A test builds the fetcher with `HttpIconFetcher::with_client`, from `icon_client_builder(&limits).no_proxy()`.
"Window test" means `ui_test.rs`.

| Rule | Test | Kind | Step |
|---|---|---|---|
| Sidebar minimum is 180, and the window minimum width is the sum, 640 | `layout.rs` tests (shown widths at 640, shrink order, splitter limits) | app | 1 |
| The window minimum is 640 by 400 and the preferred size stays 1100 by 700 | window test | window | 1 |
| A restored size below the minimum is raised, one side at a time, to 640 and 400; a size above stays; a missing size stays missing | `app.rs` test of `raise_to_minimum` and `WindowState::load` | app | 1 |
| `minimum-window-width` of the window equals `window_min_width()` | window test | window | 1 |
| The saved values stay until the next save | `app.rs` test | app | 1 |
| The `schema.rs` tests `each_step_sets_its_own_version` and `no_database_keeps_a_feedly_column_or_source` are rewritten for version 4 | `schema.rs` tests | core | 2 |
| Schema version 4: columns exist, version is 4, existing rows keep every value and have `NULL` icon and time | `schema.rs` tests, on a v3 database with feeds | core | 2 |
| A failed v4 leaves version 3 and no new column: a v3 database that already has `icon_attempted_at` lets the first `ALTER` pass and makes the second fail; the test asserts that `icon` is gone and `user_version` is 3 | `schema.rs` test | core | 2 |
| Running the migrations twice does nothing; a fresh database reaches 4 | `schema.rs` tests | core | 2 |
| `set_feed_icon` stores the PNG and the time; with `None` it stores only the time and keeps the icon; with a wrong URL it changes nothing and returns false | `queries.rs` tests | core | 7 |
| `get_feed_icons` lists only feeds with an icon (the test sets the icon with plain SQL); deleting a feed removes its icon | `queries.rs` tests | core | 2 |
| `get_feeds` reads `icon_attempted_at` | `queries.rs` test | core | 7 |
| A stored PNG loads through `Image::load_from_data` with its size; bytes that are not a PNG give an error | `app.rs` tests | app | 2 |
| A feed with a stored icon gets `has-icon`; one without gets the glyph; a stored PNG that does not decode gets the glyph and no crash | `app.rs` tests | app | 2 |
| The cache drops the icon of a removed feed after `reload_sidebar` | `app.rs` test | app | 2 |
| `SiteIcon`: square, 20 pixels in the sidebar, rounded, no backing tile and no ring | window test | window | 2 |
| `SiteIcon`: no icon shows the glyph at 56% of the square; tile and glyph colors in the three row states (6%, 8%, 12%) | window test, colors from `@testable` properties | window | 2 |
| `SiteIcon`: a non-square icon is whole (image fit `contain`, both sides inside the square), on a field of 12% on every row, a selected row included | window test | window | 2 |
| `SiteIcon`: a 16 pixel icon is drawn at the icon size, not capped | window test | window | 2 |
| `SiteIcon` and its inner `Image` have no accessible role (the test checks the inner `Image`), and the row label stays its title | window test | window | 2 |
| A feed row has no chevron slot and its icon is at 8 + (L − 1) × 12 + 38 pixels, for one source and for several | window tests | window | 2 |
| Sidebar rows: pitch 32 for each kind; selection 30 high, inset 6, radius 6; rows 2 pixels apart | window test | window | 3 |
| New test: the list starts 6 pixels below the header, and those 6 pixels stay when the list scrolls | `the_sidebar_list_starts_6_pixels_below_the_header_and_the_space_does_not_scroll`, window test | window | 3 |
| A click in the left strip of a row (8 + L × 12 pixels) selects the row, for a feed, a folder and a source | window test | window | 3 |
| Sidebar content starts 8 pixels from the pane edge; the folder icon is at 8 + L × 12 + 28; the feed icon is 10 pixels right of the folder icon; for one source (levels 0 and 1) and for several (levels 1 and 2) | window tests, both source counts | window | 3 |
| A feed row has no chevron slot; a folder and a source row keep the 24 pixel slot, 32 high | window test | window | 3 |
| A folder row and the "Unfiled" row show a folder icon; a source row shows none; it follows the chevron color in the four states | window test | window | 3 |
| Folder and feed rows have one font weight | window test | window | 3 |
| Sidebar rows work with one source and with two or more (hidden headers) | window tests | window | 3 |
| `row_time`: same local day gives "20:05"; another day gives "Jun 05, 2024"; a future day gives a date; a UTC day that differs from the local day; the minute before and after local midnight; no date gives an empty text | `app.rs` tests with `FixedOffset` | app | 4 |
| `view_date`: always the date, in the local zone, even for today | `app.rs` test | app | 4 |
| `row_summary`, one test for each construct: heading, list item, quote, emphasis, inline code, code block and table cell keep their text; a link keeps its text and loses its URL, also when the text looks like a URL; a link whose text equals its target is dropped whole; an autolink, an image with its alt text, a rule and raw HTML (block and inline) are dropped | `rich_text.rs` tests | app | 4 |
| `row_summary`: a block end, a soft break and a hard break each give one space; white-space runs collapse, and U+00A0 counts as white space; the ends are trimmed; no body gives an empty text; a body of only a rule or HTML gives an empty text | `rich_text.rs` tests | app | 4 |
| `row_summary`: the output is cut at 1000 characters, at a `char` boundary, with multi-byte characters at the cut (no panic, valid text) | `rich_text.rs` tests | app | 4 |
| `row_summary`: a text of 4 KB or less is read whole; a longer text is cut at the last line break within 4 KB, or at a `char` boundary when there is none; text that the cut leaves open shows as the parser gives it; inline HTML tags go and the text between stays; an HTML block goes whole | `rich_text.rs` tests | app | 4 |
| `row_summary`: a table keeps its cell text with no pipes and no separator row, and its cells and rows are one space apart (`a|b` gives `a b`); `<br>`, `<br/>` and `<BR>` each give one space, and `a<br>b` gives `a b`; a link that holds only an image adds nothing; an autolink and an email link are dropped; a link whose text equals its target is dropped whole | `rich_text.rs` tests | app | 4 |
| A list of 1000 articles parses only the rows that `row_data` is asked for: 3 calls give 3 parses, and the same 3 again give none | `app.rs` test of `ArticleRows` | app | 4 |
| A window with a list of 1000 articles parses far fewer than 1000 rows | window test, with the parse counter | window | 4 |
| A reload does not parse an unchanged article again, parses one whose stored text changed, and drops the cache entries of articles that the list no longer holds, while a selection of another list keeps them | `app.rs` test | app | 4 |
| A row whose stripped summary is empty shows the title alone; a title of 3 lines leaves no summary; a summary that does not fit ends in an ellipsis | window tests | window | 4 |
| `shows_feed_icons`: folder, a folder with one feed, "Unfiled" and source give true; feed and none give false | `ui_state.rs` tests | app | 4 |
| Article row is 90 pixels high, with padding 10, 10 and 12 | window test | window | 4 |
| Gutter is 20 wide; the dot is 8, centered in the gutter and on the top line; a read row keeps the gutter and no dot; the icon is 46 with radius 8, 10 pixels before the text | window test | window | 4 |
| `show-icons` false: no icon and no icon slot, and the text starts after the gutter; `show-icons` true with the same rows draws the icons | window test | window | 4 |
| Top line: name left, time right, 12 pixels; the name is cut and the time is whole; the room is the line width less the time and 8; the name hides under 14 pixels (13, 14 and 15 pixels of room); the gap stays when the row has no date; no list width threshold (a 239 and a 240 pixel list act the same) | window tests, the list width is set from a measured time width | window | 4 |
| Title and summary share 3 lines: a long title takes all 3, a short one leaves the rest; an empty summary shows the title alone; text that does not fit ends with an ellipsis | window test | window | 4 |
| An unread title is bold, a read title regular, and a read title is in the text color; the summary and the top line are secondary | window test | window | 4 |
| Selected-row colors: the focused pane uses the selected-row text for every part, an unfocused pane the normal colors on gray (the kept tests, with new ids) | window tests | window | 4 |
| The tooltip has two lines (name in bold, then title) when the title is cut, or the name is cut, or the name is hidden; there is none when nothing is cut | window test, reading the tooltip texts | window | 4 |
| The description is "Unread, name, time" and the same at every list width; the icon and dot add no label | window test | window | 4 |
| The article view shows the full local date, never the time alone | `app.rs` test of the strings the window gets | app | 4 |
| An article with no date shows no time on its top line and no date in the view; the name still shows | window test, `app.rs` test | window, app | 4 |
| Article rows take their icons from the cache, for a feed that has one and for one that has none | `app.rs` test | app | 4 |
| A feed row, the "Unfiled" row, a folder that holds one feed, and a source row each give the icon decision of the rule, with one source and with two | `app.rs` tests | app | 4 |
| The site link is the first usable link with `rel="alternate"` or no `rel`; with only a `rel="self"` link it is that link; with no link it is none (Atom with `self` first, RSS); an unusable link (empty, white space, `mailto:`, `javascript:`) is skipped for both rules | `parser.rs` tests | core | 5 |
| `ParsedFeed` keeps the feed's links in order; `site_link` picks the first usable alternate or no-`rel` link, else the first usable link, and resolves only that link | `parser.rs` tests | core | 5 |
| `rel` is one value compared without regard to case (`ALTERNATE` matches; `self alternate` and `alternates` do not); a link with an empty `href` is skipped; the first usable link is the fallback | `parser.rs` tests | core | 5 |
| A 200 with no usable link keeps the stored `site_url` (the store keeps it through `COALESCE`) | `sync/mod.rs` test | core, paused time | 5 |
| A relative site link with no `xml:base` resolves against the final feed URL after a redirect | `fetcher.rs` test, local server | core | 5 |
| A link under an absolute `xml:base` (on the feed, or on an ancestor of the link) is absolute, and is not joined again | `parser.rs` test, Atom fixture | core | 5 |
| A relative `xml:base` with no absolute base above it is not used: the link resolves against the final feed URL | `parser.rs` and `fetcher.rs` tests | core | 5 |
| The guid of an RSS item with no `<guid>` and a relative link is the same before and after this step (the parser gets no base URI) | `parser.rs` test with a fixed expected guid | core | 5 |
| A 200 stores the new `site_url` and a 304 keeps the stored one | `sync/mod.rs` tests | core, paused time | 5 |
| Feed images: Atom `<icon>` comes before Atom `<logo>`; RSS `<image>` is read; an RSS `<image>` with no `<url>` gives no image, in RSS 2.0, 0.9 and 1.0 fixtures | `parser.rs` tests | core | 8 |
| The fetch of one icon: PNG, JPEG and ICO give one PNG | `icon.rs` tests, local server (`TestServer`, below) | core | 6 |
| An icon over 128 pixels shrinks to fit with its aspect; a 16 pixel icon stays 16; a 200 by 100 icon gives 128 by 64 | `icon.rs` tests | core | 6 |
| An ICO with a 16 pixel entry of 32 bits and a 48 pixel entry of 8 bits gives the 48 pixel entry; an entry with width and height 0 counts as 256 and wins over a 48 pixel entry | `icon.rs` tests | core | 6 |
| A BMP, which the `ico` feature can decode, is refused | `icon.rs` test | core | 6 |
| GIF, WebP, SVG, an HTML error page and random bytes fail, whatever `Content-Type` says; a PNG with a wrong `Content-Type` works | `icon.rs` tests | core | 6 |
| An image of 1025 pixels in either direction is refused before it is decoded (a header-only PNG of 1025 by 1, which would fail to decode, still reports the size error) | `icon.rs` test | core | 6 |
| A response over 256 KB fails; a response of exactly 256 KB works | `icon.rs` tests | core | 6 |
| A response that stalls fails at the limit (a short limit, real time) | `icon.rs` test | core | 6 |
| 5 redirects are followed and 6 fail, and a smaller `limits.redirects` takes effect; a redirect to a `file:` or `ftp:` URL is refused with no request; a redirect loop fails | `icon.rs` tests | core | 6 |
| A loopback and a LAN-style address work | `icon.rs` test | core | 6 |
| An attempt runs for a feed with no attempt time; one with a time 6 days old is skipped; one 8 days old runs | `sync/mod.rs` tests, times seeded in the store | core, paused time | 7 |
| Refresh Feed runs the attempt of its feed at once, though the time is a day old; Refresh All, the first refresh and the timed refresh keep the 7-day wait | `sync/mod.rs` tests | core, paused time | 7 |
| A feed that was added has no attempt time, so its first sync runs the attempt | `sync/mod.rs` test | core, paused time | 7 |
| After a 200 the request holds the `site_url` as stored after that 200 (the new link, else the kept one); after a 304 it holds the stored one; with none it holds none | `sync/mod.rs` tests with a recording icon fetcher | core, paused time | 7 |
| `apply_fetch` treats a stored `site_url` that is relative, empty or `mailto:` as none: the request holds no site link | `sync/mod.rs` test with a recording icon fetcher | core, paused time | 7 |
| A request with no site link has the origin of the feed URL as its home page | `icon.rs` test | core | 8 |
| After a 200 the request holds the parsed images; after a 304 it holds none | `sync/mod.rs` tests with a recording icon fetcher | core, paused time | 8 |
| After a failed article fetch there is no attempt and no attempt time, also for Refresh Feed | `sync/mod.rs` tests | core, paused time | 7 |
| A success stores the PNG and the time and sends `FeedIconUpdated`; a failure stores only the time and keeps the old icon, and sends nothing | `sync/mod.rs` tests | core, paused time | 7 |
| At most one attempt per feed runs; a second call for the same feed is dropped and the result of the first stands (Refresh Feed during a running attempt makes one fetch) | `sync/mod.rs` test | core, paused time | 7 |
| At most 4 attempts run at once over 10 feeds | `sync/mod.rs` test | core, paused time | 7 |
| A run whose snapshot predates a settled attempt does not start the attempt again: an attempt settles during a run, and the run's own `apply_fetch` for that feed schedules nothing | `sync/mod.rs` test | core, paused time | 7 |
| An attempt that lasts over 60 seconds counts as failed: the time is stored, the old icon stays, and the retry waits 7 days | `sync/mod.rs` test | core, paused time | 7 |
| An attempt that takes about 50 seconds (under the 60 second cut) does not delay the article sync: `SyncDone` arrives, and a later `RefreshAll` runs | `sync/mod.rs` test | core, paused time | 7 |
| An icon result reaches the UI before `SyncDone` while a slow article fetch of another feed still runs (one feed fetches in 100 s, the other feed's icon in 1 s) | `sync/mod.rs` test, in `refresh_all` and in `refresh_feed` | core, paused time | 7 |
| A feed deleted while its attempt runs gets no write and no `FeedIconUpdated` |  `sync/mod.rs` test | core, paused time | 7 |
| A feed settles, is deleted, and a new feed reuses its id: the new feed's attempt runs, because the settled map is keyed by id and URL and records only a matched row | `sync/mod.rs` test and `queries.rs` test of `set_feed_icon` with a wrong URL | core, paused time | 7 |
| The sync events stay a pair in a row that never nests, and no `FeedIconUpdated` sits in the pair counts (the `Seen` helper gains an `Icon` variant that may sit anywhere) | `sync/mod.rs` tests | core, paused time | 7 |
| `FeedIconUpdated` shows the icon in the sidebar row and in the article rows at once; for an unknown feed it does nothing; `set_icon` with `None` shows the glyph again | `app.rs` tests | app | 7 |
| One attempt tries at most the 8 best declared links in the ranking order, then `/favicon.ico` and the feed image: a page with 12 links gets 8 requests for links | `icon.rs` test, with a request log | core | 8 |
| The scheduler's bound covers the whole walk, home page included: with a scheduler duration of a few hundred milliseconds, a slow home page and slow candidates are cut at it, and the attempt counts as failed | `sync/mod.rs` test, real walker, local server, real time | core | 8 |
| The 60 seconds start at the slot, not at `schedule`: with 5 feeds and 4 slots, the fifth attempt gets its full time after a slot frees | `sync/mod.rs` test, fake fetcher | core, paused time | 7 |
| A fetcher that panics frees its feed: `IconDone` arrives with no PNG, the time is stored, and a second `schedule` for that feed runs | `sync/mod.rs` test, fake fetcher | core, paused time | 7 |
| A `JoinError` of the `normalize` task gives an `IconError` of the task-failure kind | `icon.rs` test | core | 6 |
| An attempt time in the future counts as due | `sync/mod.rs` test, time seeded in the store | core, paused time | 7 |
| A failed save of a 200 schedules no attempt and stores no attempt time | `sync/mod.rs` test | core, paused time | 7 |
| A `<link rel=icon>` inside `<script>`, `<style>`, `<title>`, `<textarea>`, `<xmp>`, `<iframe>`, `<noembed>`, `<noframes>` or `<plaintext>` is not a candidate (one case for each tag) | `icon_links.rs` tests | core | 8 |
| The home page is the site link, or the origin of the feed URL (scheme, host and port, no user info: `http://u:p@h:8080/f.xml` gives `http://h:8080/`) | `icon.rs` tests, local server | core | 8 |
| A URL counts once in the whole walk: a declared `/favicon.ico` that fails is not requested again as the root favicon, and a feed image equal to a tried link is skipped | `icon.rs` test, request log | core | 8 |
| Order of the candidates: touch, then icon, then `/favicon.ico`, then feed images; the first that works ends the walk (later paths get no request) | `icon.rs` tests, with a request log | core | 8 |
| A failed candidate moves to the next (404, SVG, 1025 pixels, garbage, a stall, a cap hit) | `icon.rs` tests | core | 8 |
| Sizes: the largest first; several sizes rank by the largest; unsized after sized in page order; `any` with the unsized; equal sizes keep page order | `icon_links.rs` tests | core | 8 |
| A link with `icon` and `apple-touch-icon` counts as `apple-touch-icon`; the same URL declared twice counts once at its best place; the 8 count after duplicates, empty `href`s, links that do not resolve and non-`http(s)` links are dropped (a page with 3 such links and 9 good ones gives 8 requests, all good) | `icon_links.rs` tests | core | 8 |
| `rel` tokens: `shortcut icon`, upper case `ICON` and `REL`, `apple-touch-icon` ahead of `icon`; a `rel` that only looks similar (`iconic`) is ignored | `icon_links.rs` tests | core | 8 |
| `apple-touch-icon-precomposed` ranks with `apple-touch-icon`: by size, then page order, in one list; a link with both tokens is one candidate | `icon_links.rs` tests | core | 8 |
| A relative `href` resolves against the final home page URL after a redirect; `/favicon.ico` uses the final origin | `icon.rs` tests | core | 8 |
| A `data:` link, an empty `href` and a link that does not resolve are dropped, and a repeated URL is fetched once | `icon_links.rs` tests | core | 8 |
| The home page is read to 1 MB: a link before the cap is found, a link after it is not, and a cap hit is not a failure | `icon.rs` tests | core | 8 |
| A home page that times out or fails after some bytes is parsed from what was read; with no bytes it is unreadable and the walk goes on to `/favicon.ico` at the origin of the site link, and the feed image | `icon.rs` tests, short limits | core | 8 |
| A home page answer that is not a success is a fetch error (404, 500) | `icon.rs` test | core | 8 |
| 5 redirects for the home page; a redirect to another scheme is refused | `icon.rs` tests | core | 8 |
| A relative feed image resolves against the feed URL | `icon.rs` test | core | 8 |
| The old icon stays when every candidate fails | `sync/mod.rs` test with the real walker, a failing local server and short `Limits`, real time | core | 8 |

Real client shapes:

- A page with several `<link>` kinds, such as a Wikipedia-style `shortcut icon`, a WordPress-style set of `sizes`, and a page with `sizes="any"`.
- Atom with `<icon>` and `<logo>`, and RSS with `<image>`.
- One source and several sources in every sidebar and article-list step.
- A folder that holds one feed.
- A feed with no title, so the name is its URL.

Failure paths:
- a failed v4;
- a stored PNG that does not load;
- an unreachable host, a stalled host and an oversized body;
- a redirect loop and a refused scheme;
- a deleted feed while its attempt runs;
- a closed channel, which ends the loop.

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

Parallel strands:

- Steps 1 and 2 both edit `app.rs`.
  Step 1 edits `WindowState`, `layout.rs` and `main.slint`, and so does step 4 (`main.slint`).
  Steps 1, 3 and 4 rewrite tests in `ui_test.rs`.
  So step 1 and step 2 do not run together, and the plan runs them in order.
- After step 2, two strands are possible.
  Steps 3 and 4 touch the `.slint` files and the row code of `app.rs`.
  Steps 5 to 8 touch the core, and step 7 adds one arm of `apply_update`.
  They could run as two strands in two worktrees.
  Both strands edit `app.rs`, and `AppState::set_icon` (step 7) ties them, so the merge needs care.
- Steps 3 and 4 share `types.slint`, `app.rs` and `ui_test.rs`, so they do not run together.
- Step 7 needs step 6, and step 8 needs step 7.
- Step 5 can run beside step 4, because it touches only the core parser and fetcher.
  Step 6 can run beside steps 3 and 4 for the same reason, but it follows step 5 in the plan.
- Most work stays in one line.
  The plan recommends one line, because the gains are small and the merges cost.

## Delivery

Each step is one commit, on the branch `feat/feed-icons`.
Each step passes the gate: `cargo test --workspace`, then `cargo clippy --workspace --all-targets` with no warnings for r2s2.
Before a push: `cargo build --release -p r2s2`.
Nobody runs `cargo run`, reaches a real host, or reads the owner's database.
No step runs `cargo fmt`.

The spec move: each step makes some **Not built** rules true.
The coding agent moves those rules from Planned to Behavior in the step's own commit, and replaces the Behavior lines that they name.
A rule moves in the step that makes it fully true, and it stays Planned until then.
A Behavior line that a step makes false before its rule moves is rewritten in that step, and the step lists it under "Behavior lines to rewrite".
Each step lists its rules under "Done when".

### Step 1: `feat(slint): Raise the sidebar minimum and the window minimum`

- Files: Part 1.
- Tests: the first five rows of the table, and the rewritten tests that name 600 or 140.
- Done when, the spec move: "Pane limits".
  It replaces the four Behavior > Layout lines that the rule names.
- Owner check: the window cannot shrink under 640 pixels, and the sidebar stops at 180.

### Step 2: `feat(slint): Store a feed icon and show it in the sidebar`

- Files: Part 2.
- Tests: the schema rows (the two version 3 tests are rewritten), `get_feed_icons`, the image load, the cache rows, the `SiteIcon` window tests and the feed row layout.
  To see a window test fail, run it against a build with a wrong glyph size or a wrong tile alpha.
- Done when, the spec move: "The database moves to schema version 4".
  It replaces the Behavior > Database lines "The database has schema version 3." and "it updates the database step by step to version 3."
- Stays Planned: the glyph, the site icon look and the draw rules (they also apply to the article list, step 4).
  The feed icon of the sidebar rows moves in step 3.
- Behavior lines to rewrite: none.
  The icon is new, and no Behavior line says that a row has none.
- Where the code gets its first caller: `get_feed_icons` has the app at start.
  `set_feed_icon`, `icon_attempted_at` and `AppState::set_icon` come in step 7, with the loop and `apply_update` that call them.
- The step report and the commit body name the Lucide release.
- `README.md` changes in this commit, as Part 2 says.
- Owner check: none for the icon look yet.
  The window tests use sample images, and the owner can see only the glyph in each feed row.
  The checks of the icon look are at step 8.

### Step 3: `feat(slint): Give the sidebar rows the new look`

- Files: Part 3.
- Tests: the sidebar rows of the table, with one source and with several, and the click in the left strip.
- Done when, the spec move:
  - "A feed row shows the icon of its feed before the title."
  - "A feed row has no chevron slot."
  - "The folder icon follows the chevron in every state."
  - "Sidebar rows are tall enough to fit the icons."
- Behavior lines to rewrite:
  - "Each row shows a title and, when it is above zero, an unread count."
  - The two Sidebar color lines that name the title, the count and the chevron (they gain the folder icon).
  - "Sidebar rows and article rows are compact": the sidebar half is replaced now.
    The article half stays until step 4.
  - The Appearance line "The colors, the alpha values, the row and icon sizes and the contrast figures are in `docs/design/main-window-cleanup/README.md`" stops being true for the sidebar here.
    It is rewritten to send the sidebar sizes to `docs/design/feed-icons/README.md`.
- Owner check, on the screen: the rows in fluent and cupertino, light and dark, against the `g-*` renders of the design record.
  The selection is a rounded rectangle, the folder icon follows the chevron, and the feed icon sits 10 pixels right of its folder icon.

### Step 4: `feat(slint): Show the new article rows and the feed icons in the list`

- Files: Part 4.
- Tests: the article rows of the table.
  The kept color tests stay as they are, with new element ids.
- Done when, the spec move:
  - "A feed with no stored icon shows a generic feed glyph on a square tile."
  - "A site icon shows as the site gives it, with no backing tile and no ring."
  - "The display draws an icon with its aspect kept and with rounded corners."
  - "The sizes of the icons and the rows are in `docs/design/feed-icons/README.md`."
  - Every rule of "Article list rows", the new Markdown rule included ("The row reads the stored summary as Markdown, with the same parser options as the article view").
- Behavior lines to rewrite:
  - "A row is 48 pixels high."
  - "Its second line shows the feed name and the date."
  - "When the list is narrower than 240 pixels, the line shows the date only."
  - "A read title is regular, in the secondary text color."
  - "The second line is in the secondary text color too."
  - "An article row shows an unread dot before a bold title".
  - "A row whose title is cut off shows a tooltip with the full title."
  - The Appearance line that lists "read titles" and "the second line".
  - The two selected-row lines that name "its second line".
  - The Article list description line ("at every list width").
  - The Article view line "the view shows the title, the date and the body" (the date is now the local date).
  - The second half of "Sidebar rows and article rows are compact".
  - The same Appearance line, for the article list: it now sends the row and icon sizes of both lists to `docs/design/feed-icons/README.md`.
- Tests rewritten, because their rule is replaced: `the_article_rows_are_48_pixels_high`, `an_unread_row_has_an_8_pixel_dot_before_a_bold_title`, `a_row_describes_its_state_its_feed_and_its_date_at_every_list_width`, `a_read_row_loses_its_dot_and_its_bold`, the two `the_second_line_…240_pixels` tests, `a_long_feed_name_is_cut_and_the_date_stays_whole` and `the_second_line_has_no_dangling_separator`.
  Each one is rewritten to its new rule, and none is deleted or loosened.
- Owner check, on the screen:
  - The rows with the glyph in the four styles, against the `g-*` renders.
  - A scrollbar that does not touch the time.
  - The tooltip.
  - A system font larger than the default.
  The design record lists the last three as risks.
  The checks that need real icons are at step 8.
- Cargo: `chrono = "0.4"` is a new direct dependency of `r2s2`.

### Step 5: `feat(core): Choose the site link of a feed`

- Files: Part 5.
- Tests: the `parser.rs`, `fetcher.rs` and `sync/mod.rs` rows for step 5.
  The `parse_feed` calls keep their arguments, and `extracts_feed_title_and_site_url` is rewritten as Part 5 says.
- Done when, the spec move: the site link rule, whole, and the `xml:base` rule ("A relative site link resolves against its in-scope absolute `xml:base`"), whole.
- Behavior lines to rewrite: none expected.
- The effect is the stored `site_url` of some feeds, at their next 200.
  No screen shows it until step 8.

### Step 6: `feat(core): Add the icon fetcher`

- Files: Part 6.
- Tests: the `icon.rs` rows for step 6, with `TestServer`.
  The code has no caller in the app yet, and the core is a library, so clippy raises no dead-code warning.
- Done when, the spec move: "The core accepts PNG, JPEG and ICO icons."
- Stays Planned: every other Feed icons rule, which needs the loop or the home page.
- Behavior lines to rewrite: none.
- No owner check, and no run against a host.

### Step 7: `feat(core): Fetch the favicon of each feed in the background`

- Files: Part 7.
- Tests: the `queries.rs`, `sync/mod.rs` and `app.rs` rows for step 7.
  The existing helper `runs()` gains the `Icon` variant in this step.
  That is a change to the helper, and the pair rules keep their tests.
  The `run_sync` and `sync_for` calls in the tests gain the fetcher argument.
- Done when, the spec move:
  - "The core stores the time of each icon attempt".
  - "Each new icon shows in the sidebar rows and the article rows as soon as it is stored."
- Stays Planned:
  - "At most one icon fetch runs for a feed at a time."
    Its last sentence says that an attempt tries the home page, then each candidate, which step 8 builds.
  - The attempt bound rule, which needs the 8 links (step 8), and with it the future-time sentence, which this step tests.
  - The other Feed icons rules, which need the home page and the candidate list.
- Behavior lines to rewrite: none expected.
  The Toolbar and Actions lines about the running state stay true.
- Note: the real fetcher has one candidate, `/favicon.ico`.
  The product works, and a site with a root favicon shows its icon.
- No owner check here, and no run against the owner's database.
  A feed whose site has no root `/favicon.ico` would get a failed attempt time, and would then wait 7 days.
  Step 8 lands before the app opens a real database, so no real feed has a failed time from step 7 alone.
  The real-feed checks are in step 8.

### Step 8: `feat(core): Find the icon of a feed on its home page`

- Files: Part 8.
- Tests: the `icon.rs`, `icon_links.rs`, `parser.rs` and `sync/mod.rs` rows for step 8.
  The two `ParsedFeed` literals gain `image_urls`.
- Done when, the spec move:
  - "Each feed has one icon, stored in the database with the feed."
  - "The home page of a feed is its `site_url`."
  - "The core tries these candidates in order", with the precomposed link and the one-candidate lines it now holds.
  - "Within each declared kind, the largest declared size comes first".
  - "A candidate fails on a fetch error".
  - "The icon attempt for a feed follows that feed's article fetch".
  - "One icon attempt tries at most the 8 best declared links", with the 60 second bound, the one-URL-once sentence and the future-time sentence.
  - "At most one icon fetch runs for a feed at a time."
  - "Each icon response is capped at 256 KB and 10 seconds."
- Behavior lines to rewrite: none expected.
- Owner check: start the app with real feeds, and wait.
  Icons appear one by one, and the sync indicator does not show for them.
  Only the owner can do this, because no step may reach a host.
  Look for a few real sites: one with `apple-touch-icon`, one with only `/favicon.ico`, one with an SVG icon, and one with a white glyph on transparent.
  The last one may vanish on a dark pane, which the design record names as a risk.
- Owner checks of the icon look, with real icons, in the four styles:
  - the rounded corners of an icon in the real renderer, which the design record did not check;
  - the field behind a non-square icon;
  - a small favicon, which looks soft;
  - the rows against the `g-*` renders.

### Step 9: docs

For the documentation agent.
Files: `README.md`, `docs/known-gaps.md`, and any page that names the sidebar, the article rows or the network use.

- `README.md`: the feature list gains feed icons.
  The sentence about the Lucide icons changed in step 2.
  A line says that the app contacts the home page of each feed and the icon URLs that it declares, and no outside service.
- `docs/known-gaps.md`: add these.
  - A small favicon looks soft, because the row draws it at the icon size with the default smooth scaling.
  - An icon with a white glyph on a transparent field can vanish on a dark pane.
  - The fixed row of 90 pixels was not tested with a larger system font.
  - The decoded icons stay in memory, up to 64 KB for each feed.
  - The icons of the sidebar and the list are decorative, with no accessible text.
- No status change in the milestone table: the documentation agent sets it when the milestone lands.

## Risks

- Size.
  The plan is large: two crates, five `.slint` files, a schema step and a network walk.
  Five review rounds each found real problems, mostly in the fetch and the loop.
  The request (icons, and rows that look like the reference) needs most of it.
  A cheaper design exists for the fetch: use only `/favicon.ico` (steps 6 and 7) and drop step 8.
  It would show icons for fewer sites, and the spec rules for the home page and the candidates would stay Planned.
  The plan keeps step 8 because the owner wrote those rules.
  Steps 6 to 8 land before the app opens a real database.
- Step 7 is the biggest core step, and step 4 is the biggest `.slint` step.
  If a review finds step 4 too large, the split is the layout (no icons) and then the icons.
  The spec rules then move together at the second part.
- The ICO choice of `image` is not the largest entry, and the `ico` feature brings in the BMP decoder.
  Both are handled in `normalize`, and both have tests.
- `html5ever` is a new direct dependency of the core.
  Its tokenizer API is not yet used in this tree.
  If it cannot do the job, the coding agent stops and asks.
- `reqwest` has no `gzip` feature here, and the request sends no `Accept-Encoding`.
  So servers send plain bytes.
- On the first start after the upgrade every feed gets one attempt, which can be 200 or more sites.
  They run 4 at a time, each with up to 10 seconds per response, so the list fills in over minutes.
  The article sync is not delayed.
- Memory: a decoded 128 by 128 icon is 64 KB, and a list of 1000 feeds holds up to 64 MB.
  Most icons are smaller.
  A smaller cap is the owner's choice and the spec fixes 128, so the plan does not change it.
- The real renderer was not checked for the rounded clip of an `Image`, the field behind a non-square icon, or the scrollbar over the time.
  Window tests read the element tree, not pixels.
  If the clip fails in the real renderer, the look is the owner's choice.
- The sync loop gains a second source of events, so its pair rules need care.
  The helper change in step 7 keeps the pair tests.
- A feed that lists only a `rel="self"` link has that link as its site link, as the spec says.
  The walk then reads no icon links from the feed document, and goes on to `/favicon.ico` on its host.
- The summary is built on demand, which needs a custom model in step 4.
  A scroll past many rows parses each new row once, at most 4 KB of text.
  The cache grows with the rows that were shown, at most 1000 characters each.
- The design record's contrast table is measured on stand-in icons.
  Real icons are less clean.
- The plan did not read the app's database, run the app or reach a host.
  The real-site checks wait for the owner.
  In step 2, the coding agent fetches two public Lucide files and the upstream copies of the existing Lucide icons.
  The owner approved these fetches.

## Open questions

None.
The owner answered the four questions of the first draft:

- The coding agent downloads `rss.svg` and `folder.svg` once, in step 2.
  It takes the newest Lucide release whose copies of our SVG files are identical, and names it in the report (Part 2).
- The row summary is the stored summary with its Markdown removed, with `pulldown-cmark` (Part 4).
- The site link is the first feed link with `rel="alternate"` or no `rel`, else the first link (Part 5).
- `apple-touch-icon-precomposed` ranks with `apple-touch-icon` (Part 8).

The last three are spec lines now.
Step 4 moves the Markdown rule, step 5 the site link rule, and step 8 the precomposed lines with the candidate rule.

## Timeline

The chart ends when the milestone landed on master, at 15:06 UTC on 2026-12-15.

```mermaid
gantt
    dateFormat YYYY-MM-DD HH:mm:ss
    axisFormat %m-%d %H:%M
    section Clarify
    4m 55s Clarify :t1, 2026-12-14 21:44:22, 2026-12-14 21:49:17
    59s spec-flow clarification :a1, 2026-12-14 21:44:35, 2026-12-14 21:45:34
    section Specify
    3m 16s Specify :t2, 2026-12-14 21:49:17, 2026-12-14 21:52:33
    43s spec-flow specification :a2, 2026-12-14 21:49:35, 2026-12-14 21:50:18
    16s spec-flow specification :a3, 2026-12-14 21:52:13, 2026-12-14 21:52:29
    section Review the spec (10 rounds over 2 commits cap reached each)
    12m 46s Review the spec round 1 :t3, 2026-12-14 21:52:34, 2026-12-14 22:05:20
    12m 16s Review the spec round 6 :t4, 2026-12-15 07:58:07, 2026-12-15 08:10:23
    55s spec-flow code-review-strict :a4, 2026-12-14 21:52:43, 2026-12-14 21:53:38
    24s spec-flow specification :a5, 2026-12-14 21:54:59, 2026-12-14 21:55:23
    53s spec-flow code-review-strict :a6, 2026-12-14 21:55:34, 2026-12-14 21:56:27
    18s spec-flow specification :a7, 2026-12-14 21:57:41, 2026-12-14 21:57:59
    1m 6s spec-flow code-review-strict :a8, 2026-12-14 21:58:09, 2026-12-14 21:59:15
    23s spec-flow specification :a9, 2026-12-14 22:01:01, 2026-12-14 22:01:24
    57s spec-flow code-review-strict :a10, 2026-12-14 22:01:36, 2026-12-14 22:02:33
    28s spec-flow specification :a11, 2026-12-14 22:02:57, 2026-12-14 22:03:25
    51s spec-flow code-review-strict :a12, 2026-12-14 22:03:40, 2026-12-14 22:04:31
    12s spec-flow specification :a13, 2026-12-14 22:04:53, 2026-12-14 22:05:05
    4s spec-flow specification :a14, 2026-12-14 22:05:13, 2026-12-14 22:05:17
    31s spec-flow specification :a27, 2026-12-15 07:58:18, 2026-12-15 07:58:49
    1m 12s spec-flow code-review-strict :a28, 2026-12-15 07:59:01, 2026-12-15 08:00:13
    15s spec-flow specification :a29, 2026-12-15 08:00:28, 2026-12-15 08:00:43
    1m 21s spec-flow code-review-strict :a30, 2026-12-15 08:00:52, 2026-12-15 08:02:13
    12s spec-flow specification :a31, 2026-12-15 08:02:27, 2026-12-15 08:02:39
    2m 13s spec-flow code-review-strict :a32, 2026-12-15 08:02:48, 2026-12-15 08:05:01
    12s spec-flow specification :a33, 2026-12-15 08:05:15, 2026-12-15 08:05:27
    5s spec-flow specification :a34, 2026-12-15 08:05:41, 2026-12-15 08:05:46
    1m 40s spec-flow code-review-strict :a35, 2026-12-15 08:05:57, 2026-12-15 08:07:37
    15s spec-flow specification :a36, 2026-12-15 08:07:49, 2026-12-15 08:08:04
    1m 51s spec-flow code-review-strict :a37, 2026-12-15 08:08:13, 2026-12-15 08:10:04
    8s spec-flow specification :a38, 2026-12-15 08:10:09, 2026-12-15 08:10:17
    section Design the UI
    8m 16s Design the UI :t5, 2026-12-15 07:01:55, 2026-12-15 07:10:11
    7m 54s spec-flow ui-design :a15, 2026-12-15 07:02:13, 2026-12-15 07:10:07
    section Review the designs (5 rounds cap reached)
    28m 25s Review the designs round 1 :t6, 2026-12-15 07:10:12, 2026-12-15 07:38:37
    2m 30s spec-flow ui-design-review :a16, 2026-12-15 07:10:20, 2026-12-15 07:12:50
    4m 3s spec-flow ui-design :a17, 2026-12-15 07:13:22, 2026-12-15 07:17:25
    1m 41s spec-flow ui-design-review :a18, 2026-12-15 07:17:36, 2026-12-15 07:19:17
    2m 15s spec-flow ui-design :a19, 2026-12-15 07:19:48, 2026-12-15 07:22:03
    2m 11s spec-flow ui-design-review :a20, 2026-12-15 07:22:13, 2026-12-15 07:24:24
    3m 46s spec-flow ui-design :a21, 2026-12-15 07:24:45, 2026-12-15 07:28:31
    3m 4s spec-flow ui-design-review :a22, 2026-12-15 07:28:41, 2026-12-15 07:31:45
    2m 0s spec-flow ui-design :a23, 2026-12-15 07:32:09, 2026-12-15 07:34:09
    2m 39s spec-flow ui-design-review :a24, 2026-12-15 07:34:19, 2026-12-15 07:36:58
    1m 17s spec-flow ui-design :a25, 2026-12-15 07:37:12, 2026-12-15 07:38:29
    section Plan
    14m 36s Plan :t7, 2026-12-15 08:10:23, 2026-12-15 08:24:59
    10m 24s spec-flow planning :a39, 2026-12-15 08:10:41, 2026-12-15 08:21:05
    37s spec-flow planning :a40, 2026-12-15 08:23:49, 2026-12-15 08:24:26
    16s spec-flow specification :a41, 2026-12-15 08:24:40, 2026-12-15 08:24:56
    section Review the plan (5 rounds cap reached last fixes checked by coordinator)
    2h 6m 56s Review the plan round 1 :t8, 2026-12-15 08:25:00, 2026-12-15 10:31:56
    6m 40s spec-flow code-review-strict :a42, 2026-12-15 08:25:11, 2026-12-15 08:31:51
    1m 7s spec-flow code-review-strict :a43, 2026-12-15 08:25:11, 2026-12-15 08:26:18
    18s spec-flow specification :a44, 2026-12-15 08:26:36, 2026-12-15 08:26:54
    2m 13s spec-flow planning :a45, 2026-12-15 08:32:28, 2026-12-15 08:34:41
    50s spec-flow code-review-strict :a46, 2026-12-15 08:34:59, 2026-12-15 08:35:49
    5m 52s spec-flow code-review-strict :a47, 2026-12-15 08:34:59, 2026-12-15 08:40:51
    18s spec-flow specification :a48, 2026-12-15 08:59:29, 2026-12-15 08:59:47
    6s spec-flow specification :a49, 2026-12-15 08:59:55, 2026-12-15 09:00:01
    2m 42s spec-flow planning :a50, 2026-12-15 09:00:16, 2026-12-15 09:02:58
    1m 26s spec-flow code-review-strict :a51, 2026-12-15 09:03:16, 2026-12-15 09:04:42
    5m 37s spec-flow code-review-strict :a52, 2026-12-15 09:03:16, 2026-12-15 09:08:53
    19s spec-flow specification :a53, 2026-12-15 09:09:23, 2026-12-15 09:09:42
    1m 35s spec-flow planning :a54, 2026-12-15 09:09:56, 2026-12-15 09:11:31
    1m 17s spec-flow code-review-strict :a55, 2026-12-15 09:11:55, 2026-12-15 09:13:12
    4m 11s spec-flow code-review-strict :a56, 2026-12-15 09:11:55, 2026-12-15 09:16:06
    15s spec-flow specification :a57, 2026-12-15 10:16:07, 2026-12-15 10:16:22
    2m 17s spec-flow planning :a58, 2026-12-15 10:16:32, 2026-12-15 10:18:49
    7m 43s spec-flow code-review-strict :a59, 2026-12-15 10:19:05, 2026-12-15 10:26:48
    1m 35s spec-flow code-review-strict :a60, 2026-12-15 10:19:05, 2026-12-15 10:20:40
    15s spec-flow specification :a61, 2026-12-15 10:27:26, 2026-12-15 10:27:41
    3m 18s spec-flow planning :a62, 2026-12-15 10:28:01, 2026-12-15 10:31:19
    11s spec-flow planning :a63, 2026-12-15 10:31:40, 2026-12-15 10:31:51
    section Hand over
    16s Hand over :t9, 2026-12-15 10:31:57, 2026-12-15 10:32:13
    section Fix the stale test trap in the agent profile
    48s Fix the stale test trap in the agent profile :t10, 2026-12-15 10:36:06, 2026-12-15 10:36:54
    19s spec-flow code-review-strict :a64, 2026-12-15 10:36:33, 2026-12-15 10:36:52
    section Fix lost articles after a failed save
    10m 42s Fix lost articles after a failed save :t11, 2026-12-15 10:36:55, 2026-12-15 10:47:37
    13s spec-flow specification :a65, 2026-12-15 10:36:59, 2026-12-15 10:37:12
    33s spec-flow code-review-strict :a66, 2026-12-15 10:37:18, 2026-12-15 10:37:51
    10s spec-flow specification :a67, 2026-12-15 10:38:07, 2026-12-15 10:38:17
    43s spec-flow code-review-strict :a68, 2026-12-15 10:38:23, 2026-12-15 10:39:06
    8s spec-flow specification :a69, 2026-12-15 10:39:18, 2026-12-15 10:39:26
    54s spec-flow code-review-strict :a70, 2026-12-15 10:39:32, 2026-12-15 10:40:26
    8s spec-flow specification :a71, 2026-12-15 10:40:31, 2026-12-15 10:40:39
    55s spec-flow code-review-strict :a72, 2026-12-15 10:40:46, 2026-12-15 10:41:41
    10s spec-flow specification :a73, 2026-12-15 10:41:48, 2026-12-15 10:41:58
    38s spec-flow code-review-strict :a74, 2026-12-15 10:42:04, 2026-12-15 10:42:42
    6s spec-flow specification :a75, 2026-12-15 10:42:50, 2026-12-15 10:42:56
    3m 30s spec-flow coding :a76, 2026-12-15 10:43:29, 2026-12-15 10:46:59
    29s spec-flow code-review-strict :a77, 2026-12-15 10:47:04, 2026-12-15 10:47:33
    section Build step 1 Raise the sidebar and window minimums
    2m 27s Build step 1 Raise the sidebar and window minimums :t12, 2026-12-15 10:47:37, 2026-12-15 10:50:04
    2m 18s spec-flow coding :a78, 2026-12-15 10:47:44, 2026-12-15 10:50:02
    section Verify step 1 (gate passed owner check open window minimums)
    0s Verify step 1 (gate passed owner check open window minimums) :t13, 2026-12-15 10:53:07, 2026-12-15 10:53:07
    section Report step 1
    0s Report step 1 :t14, 2026-12-15 10:53:08, 2026-12-15 10:53:08
    section Build step 2 Store a feed icon and show it in the sidebar
    7m 54s Build step 2 Store a feed icon and show it in the sidebar :t15, 2026-12-15 10:53:08, 2026-12-15 11:01:02
    7m 26s spec-flow coding :a84, 2026-12-15 10:53:18, 2026-12-15 11:00:44
    9s spec-flow documentation :a85, 2026-12-15 11:00:51, 2026-12-15 11:01:00
    section Verify step 2 (gate passed no owner check yet)
    0s Verify step 2 (gate passed no owner check yet) :t16, 2026-12-15 11:07:21, 2026-12-15 11:07:21
    section Report step 2
    0s Report step 2 :t17, 2026-12-15 11:07:22, 2026-12-15 11:07:22
    section Build step 3 Give the sidebar rows the new look
    5m 21s Build step 3 Give the sidebar rows the new look :t18, 2026-12-15 11:07:22, 2026-12-15 11:12:43
    5m 11s spec-flow coding :a91, 2026-12-15 11:07:30, 2026-12-15 11:12:41
    section Verify step 3 (gate passed owner check open sidebar look)
    0s Verify step 3 (gate passed owner check open sidebar look) :t19, 2026-12-15 11:16:51, 2026-12-15 11:16:51
    section Report step 3
    0s Report step 3 :t20, 2026-12-15 11:16:51, 2026-12-15 11:16:51
    section Build step 4 Show the new article rows
    12m 30s Build step 4 Show the new article rows :t21, 2026-12-15 11:16:52, 2026-12-15 11:29:22
    12m 16s spec-flow coding :a95, 2026-12-15 11:17:01, 2026-12-15 11:29:17
    section Verify step 4 (gate passed owner check open article rows look)
    0s Verify step 4 (gate passed owner check open article rows look) :t22, 2026-12-15 11:48:10, 2026-12-15 11:48:10
    section Report step 4
    0s Report step 4 :t23, 2026-12-15 11:48:10, 2026-12-15 11:48:10
    section Build step 5 Choose the site link of a feed
    2m 45s Build step 5 Choose the site link of a feed :t24, 2026-12-15 11:48:10, 2026-12-15 11:50:55
    2m 33s spec-flow coding :a105, 2026-12-15 11:48:18, 2026-12-15 11:50:51
    section Verify step 5 (gate passed no owner check JSON Feed question open)
    0s Verify step 5 (gate passed no owner check JSON Feed question open) :t25, 2026-12-15 12:03:12, 2026-12-15 12:03:12
    section Report step 5
    0s Report step 5 :t26, 2026-12-15 12:03:12, 2026-12-15 12:03:12
    section Build step 6 Add the icon fetcher
    6m 20s Build step 6 Add the icon fetcher :t27, 2026-12-15 12:03:13, 2026-12-15 12:09:33
    6m 3s spec-flow coding :a114, 2026-12-15 12:03:21, 2026-12-15 12:09:24
    section Verify step 6 (gate passed no owner check)
    0s Verify step 6 (gate passed no owner check) :t28, 2026-12-15 12:24:12, 2026-12-15 12:24:12
    section Report step 6
    0s Report step 6 :t29, 2026-12-15 12:24:12, 2026-12-15 12:24:12
    section Build step 7 Fetch the favicon of each feed in the background
    11m 2s Build step 7 Fetch the favicon of each feed in the background :t30, 2026-12-15 12:24:13, 2026-12-15 12:35:15
    10m 48s spec-flow coding :a123, 2026-12-15 12:24:23, 2026-12-15 12:35:11
    section Verify step 7 (gate passed do not run on a real database before step 8)
    0s Verify step 7 (gate passed do not run on a real database before step 8) :t31, 2026-12-15 12:53:28, 2026-12-15 12:53:28
    section Report step 7
    0s Report step 7 :t32, 2026-12-15 12:53:29, 2026-12-15 12:53:29
    section Build step 8 Find the icon of a feed on its home page
    8m 45s Build step 8 Find the icon of a feed on its home page :t33, 2026-12-15 12:53:29, 2026-12-15 13:02:14
    8m 30s spec-flow coding :a131, 2026-12-15 12:53:40, 2026-12-15 13:02:10
    section Verify step 8 (gate passed owner check open real feeds and icon look)
    0s Verify step 8 (gate passed owner check open real feeds and icon look) :t34, 2026-12-15 13:46:41, 2026-12-15 13:46:41
    section Report step 8
    0s Report step 8 :t35, 2026-12-15 13:46:41, 2026-12-15 13:46:41
    section Build step 9 Docs
    39s Build step 9 Docs :t36, 2026-12-15 13:46:42, 2026-12-15 13:47:21
    27s spec-flow documentation :a142, 2026-12-15 13:46:52, 2026-12-15 13:47:19
    section Report step 9
    15s Report step 9 :t37, 2026-12-15 14:00:40, 2026-12-15 14:00:55
    section Review fix 1 (clean in round 1)
    0s Review fix 1 (clean in round 1) :t38, 2026-12-15 10:36:54, 2026-12-15 10:36:54
    section Review fix 2 spec (5 rounds last fixes checked by coordinator)
    0s Review fix 2 spec (5 rounds last fixes checked by coordinator) :t39, 2026-12-15 10:43:17, 2026-12-15 10:43:17
    section Review fix 2 code (clean in round 1)
    0s Review fix 2 code (clean in round 1) :t40, 2026-12-15 10:47:36, 2026-12-15 10:47:36
    section Review step 1 (3 rounds round 3 accepted nothing)
    0s Review step 1 (3 rounds round 3 accepted nothing) :t41, 2026-12-15 10:53:07, 2026-12-15 10:53:07
    section Review step 2 (3 rounds round 3 accepted nothing)
    0s Review step 2 (3 rounds round 3 accepted nothing) :t42, 2026-12-15 11:07:21, 2026-12-15 11:07:21
    section Review step 3 (2 rounds round 2 accepted nothing)
    0s Review step 3 (2 rounds round 2 accepted nothing) :t43, 2026-12-15 11:16:50, 2026-12-15 11:16:50
    section Review step 4 (5 rounds last fixes checked by coordinator)
    0s Review step 4 (5 rounds last fixes checked by coordinator) :t44, 2026-12-15 11:48:09, 2026-12-15 11:48:09
    section Review step 5 (5 rounds last fixes made and checked by coordinator)
    0s Review step 5 (5 rounds last fixes made and checked by coordinator) :t45, 2026-12-15 12:03:11, 2026-12-15 12:03:11
    section Review step 6 (5 rounds last fix made and checked by coordinator)
    0s Review step 6 (5 rounds last fix made and checked by coordinator) :t46, 2026-12-15 12:24:11, 2026-12-15 12:24:11
    section Review step 7 (4 rounds round 4 accepted nothing)
    0s Review step 7 (4 rounds round 4 accepted nothing) :t47, 2026-12-15 12:53:28, 2026-12-15 12:53:28
    section Review step 8 (5 rounds last fixes checked by coordinator)
    0s Review step 8 (5 rounds last fixes checked by coordinator) :t48, 2026-12-15 13:46:40, 2026-12-15 13:46:40
    section Review step 9 (5 rounds last fixes made and checked by coordinator)
    11m 9s Review step 9 round 1 :t49, 2026-12-15 13:49:31, 2026-12-15 14:00:40
    1m 26s spec-flow code-review-strict :a145, 2026-12-15 13:49:45, 2026-12-15 13:51:11
    21s spec-flow documentation :a146, 2026-12-15 13:51:36, 2026-12-15 13:51:57
    2m 8s spec-flow code-review-strict :a147, 2026-12-15 13:52:04, 2026-12-15 13:54:12
    9s spec-flow documentation :a148, 2026-12-15 13:54:22, 2026-12-15 13:54:31
    1m 50s spec-flow code-review-strict :a149, 2026-12-15 13:54:38, 2026-12-15 13:56:28
    17s spec-flow documentation :a150, 2026-12-15 13:56:43, 2026-12-15 13:57:00
    2m 42s spec-flow code-review-strict :a151, 2026-12-15 13:57:07, 2026-12-15 13:59:49
    section Build fix 3 Keep passwords out of the logs
    1m 37s Build fix 3 Keep passwords out of the logs :t50, 2026-12-15 14:54:25, 2026-12-15 14:56:02
    section Review fix 3 (4 rounds round 4 accepted nothing)
    8m 38s Review fix 3 round 1 :t51, 2026-12-15 14:56:03, 2026-12-15 15:04:41
    43s spec-flow code-review-strict :a153, 2026-12-15 14:56:06, 2026-12-15 14:56:49
    1m 22s spec-flow coding :a154, 2026-12-15 14:57:13, 2026-12-15 14:58:35
    1m 23s spec-flow code-review-strict :a155, 2026-12-15 14:58:44, 2026-12-15 15:00:07
    1m 33s spec-flow code-review-strict :a156, 2026-12-15 15:00:46, 2026-12-15 15:02:19
    58s spec-flow coding :a157, 2026-12-15 15:02:34, 2026-12-15 15:03:32
    54s spec-flow code-review-strict :a158, 2026-12-15 15:03:38, 2026-12-15 15:04:32
    section Report fix 3
    0s Report fix 3 :t52, 2026-12-15 15:04:41, 2026-12-15 15:04:41
    section Agents
    12s spec-flow ui-design :a26, 2026-12-15 07:57:51, 2026-12-15 07:58:03
    39s spec-flow code-review-strict :a79, 2026-12-15 10:50:08, 2026-12-15 10:50:47
    15s spec-flow coding :a80, 2026-12-15 10:50:53, 2026-12-15 10:51:08
    46s spec-flow code-review-strict :a81, 2026-12-15 10:51:12, 2026-12-15 10:51:58
    18s spec-flow coding :a82, 2026-12-15 10:52:06, 2026-12-15 10:52:24
    34s spec-flow code-review-strict :a83, 2026-12-15 10:52:28, 2026-12-15 10:53:02
    1m 36s spec-flow code-review-strict :a86, 2026-12-15 11:01:08, 2026-12-15 11:02:44
    52s spec-flow coding :a87, 2026-12-15 11:03:05, 2026-12-15 11:03:57
    1m 4s spec-flow code-review-strict :a88, 2026-12-15 11:04:04, 2026-12-15 11:05:08
    28s spec-flow coding :a89, 2026-12-15 11:05:16, 2026-12-15 11:05:44
    1m 18s spec-flow code-review-strict :a90, 2026-12-15 11:05:50, 2026-12-15 11:07:08
    1m 22s spec-flow code-review-strict :a92, 2026-12-15 11:12:47, 2026-12-15 11:14:09
    53s spec-flow coding :a93, 2026-12-15 11:14:17, 2026-12-15 11:15:10
    1m 18s spec-flow code-review-strict :a94, 2026-12-15 11:15:15, 2026-12-15 11:16:33
    3m 20s spec-flow code-review-strict :a96, 2026-12-15 11:29:27, 2026-12-15 11:32:47
    1m 24s spec-flow coding :a97, 2026-12-15 11:33:19, 2026-12-15 11:34:43
    3m 14s spec-flow code-review-strict :a98, 2026-12-15 11:34:49, 2026-12-15 11:38:03
    23s spec-flow coding :a99, 2026-12-15 11:38:19, 2026-12-15 11:38:42
    2m 19s spec-flow code-review-strict :a100, 2026-12-15 11:38:51, 2026-12-15 11:41:10
    2m 8s spec-flow code-review-strict :a101, 2026-12-15 11:41:26, 2026-12-15 11:43:34
    23s spec-flow coding :a102, 2026-12-15 11:43:45, 2026-12-15 11:44:08
    2m 42s spec-flow code-review-strict :a103, 2026-12-15 11:44:14, 2026-12-15 11:46:56
    34s spec-flow coding :a104, 2026-12-15 11:47:28, 2026-12-15 11:48:02
    1m 9s spec-flow code-review-strict :a106, 2026-12-15 11:51:00, 2026-12-15 11:52:09
    37s spec-flow coding :a107, 2026-12-15 11:52:29, 2026-12-15 11:53:06
    1m 34s spec-flow code-review-strict :a108, 2026-12-15 11:53:11, 2026-12-15 11:54:45
    41s spec-flow coding :a109, 2026-12-15 11:55:17, 2026-12-15 11:55:58
    1m 45s spec-flow code-review-strict :a110, 2026-12-15 11:56:05, 2026-12-15 11:57:50
    1m 41s spec-flow code-review-strict :a111, 2026-12-15 11:58:08, 2026-12-15 11:59:49
    17s spec-flow coding :a112, 2026-12-15 12:00:11, 2026-12-15 12:00:28
    2m 14s spec-flow code-review-strict :a113, 2026-12-15 12:00:34, 2026-12-15 12:02:48
    1m 33s spec-flow code-review-strict :a115, 2026-12-15 12:09:38, 2026-12-15 12:11:11
    43s spec-flow coding :a116, 2026-12-15 12:11:26, 2026-12-15 12:12:09
    1m 46s spec-flow code-review-strict :a117, 2026-12-15 12:12:18, 2026-12-15 12:14:04
    1m 15s spec-flow coding :a118, 2026-12-15 12:14:24, 2026-12-15 12:15:39
    59s spec-flow code-review-strict :a119, 2026-12-15 12:15:48, 2026-12-15 12:16:47
    2m 32s spec-flow code-review-strict :a120, 2026-12-15 12:17:02, 2026-12-15 12:19:34
    1m 14s spec-flow coding :a121, 2026-12-15 12:19:52, 2026-12-15 12:21:06
    2m 39s spec-flow code-review-strict :a122, 2026-12-15 12:21:15, 2026-12-15 12:23:54
    2m 43s spec-flow code-review-strict :a124, 2026-12-15 12:35:21, 2026-12-15 12:38:04
    54s spec-flow coding :a125, 2026-12-15 12:38:14, 2026-12-15 12:39:08
    5m 44s spec-flow code-review-strict :a126, 2026-12-15 12:39:14, 2026-12-15 12:44:58
    58s spec-flow coding :a127, 2026-12-15 12:45:20, 2026-12-15 12:46:18
    2m 5s spec-flow code-review-strict :a128, 2026-12-15 12:46:27, 2026-12-15 12:48:32
    49s spec-flow coding :a129, 2026-12-15 12:48:47, 2026-12-15 12:49:36
    3m 20s spec-flow code-review-strict :a130, 2026-12-15 12:49:45, 2026-12-15 12:53:05
    3m 39s spec-flow code-review-strict :a132, 2026-12-15 13:02:21, 2026-12-15 13:06:00
    1m 50s spec-flow coding :a133, 2026-12-15 13:06:24, 2026-12-15 13:08:14
    3m 23s spec-flow code-review-strict :a134, 2026-12-15 13:08:25, 2026-12-15 13:11:48
    3m 14s spec-flow coding :a135, 2026-12-15 13:12:37, 2026-12-15 13:15:51
    13m 34s spec-flow code-review-strict :a136, 2026-12-15 13:16:01, 2026-12-15 13:29:35
    1m 14s spec-flow coding :a137, 2026-12-15 13:30:00, 2026-12-15 13:31:14
    4m 59s spec-flow code-review-strict :a138, 2026-12-15 13:31:23, 2026-12-15 13:36:22
    1m 16s spec-flow coding :a139, 2026-12-15 13:36:32, 2026-12-15 13:37:48
    6m 25s spec-flow code-review-strict :a140, 2026-12-15 13:37:57, 2026-12-15 13:44:22
    1m 56s spec-flow coding :a141, 2026-12-15 13:44:31, 2026-12-15 13:46:27
    1m 6s spec-flow code-review-strict :a143, 2026-12-15 13:47:25, 2026-12-15 13:48:31
    31s spec-flow documentation :a144, 2026-12-15 13:48:44, 2026-12-15 13:49:15
    1m 34s spec-flow coding :a152, 2026-12-15 14:54:25, 2026-12-15 14:55:59
```

**Busy time** (model and tool time, not wall clock time):

- Orchestrator: 56m 20s
- Working: 2h 19m 42s
- Review: 2h 45m 42s
- Total: 6h 1m 44s

It counts everything in the span of this chart, later sessions and other work included.
A wait at a permission prompt counts as busy time.

Unfinished work: a turn or an agent run has no end, so the figures can leave out part of that work.
