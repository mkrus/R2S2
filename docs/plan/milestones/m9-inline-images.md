# Milestone 9: Inline images in the article body

Spec: `docs/spec/main-window.md`, every **Not built** rule under "Planned".
Spec: `5277fab`, and the later commit on this branch that adds the link of a relative image with images off.
Design: none.
The owner's decisions fix the menu item and the look.
Issue: none.
Decision record: none (the project has none).
Branch: `inline-images`, from `master` (`24d4277`).

## The request

Show the images of an article in its body text, in place of the alt text.

## The problem

`simplify()` in `crates/r2s2-slint/src/rich_text.rs` turns each image into a link with the alt text as its label.
The app downloads no article image.
The Slint checkout that R2S2 builds against has no image support in `StyledText`.

## Scope

- The move to the Slint branch `r2s2-text-images`.
- The download, the conversion and the cache of article images, in `r2s2-core`.
- The body with images, built off the UI thread, and built again when an image arrives.
- Emoji images, tiny images, and the "Hide Images" item of the View menu.
- The docs and the spec moves.

## Not in this milestone

- A change in Slint.
- A download during a sync.
- SVG, AVIF, BMP, ICO and TIFF images, and `data:` images.
- GIF and WebP animation.
- The width and height of the HTML, `srcset` and `data-src`.
  The stored text does not keep them.
- A message for a failed image, a retry button, or a setting for the limits.
- A scroll correction when an image arrives.

## Facts that shape the plan

Checked in the code:

- `StyledText::from_markdown_with_images` reads and fully decodes each file during the call, to check it.
  It keeps the encoded bytes.
  The renderer decodes again when it draws the image.
- One call keeps each file once, but two calls share nothing.
  So each rebuild decodes every image of the body again.
- A source is a relative path inside the base folder, with no percent-decoding.
  The file extension picks the decoder.
- `StyledText` of `r2s2-text-images` is `Send` on macOS.
  A compile-time assertion in a scratch copy of R2S2 passed `cargo check -p r2s2`, in a dev build.
  Linux is unchecked.
- A `StyledText` selection is a pair of byte offsets into the visible text.
  A change of the text keeps the offsets, and clamps them.
- A selection takes an image only with a byte of its alt text.
  So a shown image needs a label, "image" at least.
- Slint supports an image inside a link, and `links_cover_their_images` covers the click area.
- The Slint accessibility pass gives a `StyledText` no label, and AccessKit is off.
- `select_article_in_window` builds the body, marks the article read and scrolls its row into view.
  So the rebuild on arrival needs its own path.
- `reqwest` sets a `Referer` on a redirect unless the builder turns it off.
  `icon_client_builder` does not turn it off.
- The app crate has no network code.
  The sync loop cannot take a command while a run is open (`synced`).
  So the image downloads get their own thread.
- `Cargo.lock` already holds `gif`, `image-webp`, `tempfile` and `unicode-segmentation`.
  It does not hold `sha2` or `emojis`.

## Step 0: the Slint checkout (coordinator, on the owner's machine)

This step has no commit, and no coding agent runs it.

1. Check that `/Users/Shared/Developer/slint-wt-r2s2` and `/Users/Shared/Developer/slint` have no changed and no untracked files (`git status --porcelain`).
   When one has, stop and list the files.
2. Run `git -C /Users/Shared/Developer/slint worktree remove /Users/Shared/Developer/slint-wt-r2s2`.
   Git allows a branch in one worktree only.
   The removal also deletes the ignored `target/` folder of that worktree.
3. Run `git -C /Users/Shared/Developer/slint switch r2s2-text-images`, and check that the head is `b546ac9502`.

The paths in `Cargo.toml` stay the same.
From this step until the merge, a build of `master` also uses the new Slint and rewrites its `Cargo.lock`.

## Design, by part

### Part 1: build against the new Slint (step 1)

Files: `Cargo.lock`, the comment in `Cargo.toml`, `crates/r2s2-slint/src/rich_text.rs` (tests).

- `Cargo.lock` takes what the new Slint needs: `rspolib` 0.2.0, `snafu` 0.9.2, and no `lazy_static`.
  Run a normal build, not `cargo update`.
- The comment in `Cargo.toml` names both needs: `default-style` and `from_markdown_with_images`.
- Two permanent tests prove the two facts that the design rests on:
  - `StyledText` is `Send`, as a compile-time assertion.
  - `from_markdown_with_images` loads a PNG from a temporary folder, so the result differs from `from_markdown`.
  Against the old Slint, the second one does not compile, which is how it is seen to fail.
- If `StyledText` is not `Send`, stop and report.
  Part 4 then needs a new design, and the coordinator takes the choice to the owner.
- Measure, with a temporary `#[ignore]` test in release that is not committed:
  - the time of one `from_markdown_with_images` call with 50 photo-like PNG files of 1360 by 900;
  - the same with 50 files of 1360 by 8000;
  - the time of one plain PNG decode of each size, as a stand-in for the draw.
- Put the numbers in the step report.
  See the open question.
- The coordinator amends this commit with the Slint trap in `.claude/agent-profile.md`: the branch is `r2s2-text-images`.
  No agent role has that file in its write paths.
- The documentation agent amends it with the README build lines, which name the needed Slint.

### Part 2: the core: fetch, convert, cache, load (step 2)

New folder `crates/r2s2-core/src/article_images/`, with `mod.rs`, `fetch.rs`, `convert.rs` and `cache.rs`.
It takes the approach of `feed/icon.rs`, with other limits.

`fetch.rs`:

- `trait ImageFetcher` with `fetch_image(url) -> impl Future<Output = Result<Vec<u8>, ImageError>> + Send`, as `IconFetcher` in `store.rs`.
- `HttpImageFetcher`, with its own client:
  - the `r2s2/<version>` user agent, and no cookie store;
  - `referer(false)`;
  - the redirect rule `follows()` of `icon.rs`: at most 5, and `http` or `https` only.
- One request removes the user name, password and fragment from the address first.
- One 30 second timeout covers the request and the body.
- The body is read in chunks, and fails over 10 MiB (10,485,760 bytes).
- A status that is not a success fails.
- `with_client` is `#[cfg(test)]`, for a `no_proxy` client and short limits.
- A log line gives the address through `redacted`, so it keeps the query string.

`convert.rs`, `convert(bytes) -> Result<Vec<u8>, ImageError>`:

1. The format comes from the bytes (`image::guess_format`).
   Step 2 accepts PNG and JPEG, and step 3 adds GIF and WebP.
2. A side over 10000 pixels fails, from the header, before any pixel decode.
3. The memory limit fails, also before any pixel decode.
   See below.
4. It decodes with `image::Limits` set, and applies the EXIF orientation.
5. It puts the pixels on white.
6. It scales down to fit 1360 by 8000 with the aspect kept, and never up.
7. It writes one opaque PNG.

The decoder memory limit is **256 MiB**.
The app checks the larger of `decoder.total_bytes()` and width × height × 4 against it.

- The check is the app's own, because not every decoder of `image` obeys `max_alloc`.
  `limits.max_alloc` is set to the same number too.
- Four bytes per pixel counts the RGBA copy of the conversion, so a gray image cannot grow past the limit.
- It admits about 67 megapixels of 8-bit pixels, such as 8192 by 8192 or a 48 megapixel photo.
- Four conversions at once then take about 1 GiB of source pixels at worst.
- An image can pass the side check and fail this one, such as 10000 by 10000 or 9000 by 9000.
  It is a passed limit: it stays in its alt text form, the log names it, and the next open tries again.

`cache.rs`, `ImageCache { dir, limit }`:

- The folder is an argument, so a test passes a temporary folder.
- A file name is the SHA-256 of the address in hex, plus `.png`.
  The address has no user info and no fragment.
  New dependency: `sha2`.
  A hash that a stranger can collide would let one feed replace the image of another.
- `lookup(url) -> Option<CachedImage { name, width, height }>` reads the size from the PNG header.
  A file that is missing or has no PNG header gives none.
- `store(url, png)`:
  1. creates the folder, because the system can empty it at any time;
  2. writes a temporary file in the same folder, with a name that holds the process id and a counter;
  3. prunes, so that the new file fits under the limit;
  4. renames the temporary file to the final name.
- `prune` removes the files with the oldest modification time first, until the total is at most 200,000,000 bytes.
  A read never changes the modification time, so it is the download time.
  It removes a temporary file that is older than one hour, which a stopped app left.
  It touches only names that the app makes.
  A file that another instance already removed is no error.
- Two instances can store the same address.
  Each rename is atomic, and the last one wins.

`mod.rs`, the loader:

- `spawn_image_loader(fetcher, cache, rx_cmd) -> rx_event`, on its own thread with a current-thread runtime, as `spawn_sync_loop`.
- `ImageCommand::Open(Vec<Url>)` replaces the waiting list with the addresses of the article that opened.
  An empty list means that no article is open.
  An address that is in flight is not added again.
- `ImageCommand::Stop` empties the waiting list and aborts the running downloads.
- `Open` skips an address that is already in the cache, and sends nothing for it.
- `ImageEvent::Arrived(Url)` is sent after a store of this loader only.
  No other event is needed, because the select asks for a build itself.
  A download that ends between the lookup of that build and the `Open` command still sends its event after the store.
  The UI thread handles that event after the select, so one more build follows.
  A file that another instance stores in that moment shows at the next select.
- At most 4 downloads run.
  Running downloads of an article that the user left finish, and go to the cache.
- A failure is logged, and sends no event.
  The loader never tries again by itself.
- The conversion runs in `spawn_blocking`.
  A permit of a 4 permit semaphore moves into that closure.
  So an abort cannot leave more than 4 conversions running.
  The store runs after the await, so an aborted download writes nothing.
- The loader prunes once at start.

Cargo (core): `sha2`; `tempfile` as a dev-dependency.

### Part 3: the body with images (step 2)

Files: `crates/r2s2-slint/src/rich_text.rs`, `crates/r2s2-core/src/feed/parser.rs`.

- `article_body(markdown)` and `simplify(markdown)` keep their signatures and give the alt text form, with each address as written.
  Only tests call them from step 2 on, so both are `#[cfg(test)]`, as `row_summary` is.
  So the three tests `image_becomes_link`, `image_without_alt_text_gets_a_label` and `linked_image_keeps_outer_link` stay as they are.
- A new `image_addresses(markdown, link) -> Vec<Url>` gives the first 50 different `http` and `https` addresses, in body order.
  A relative source resolves against a usable article link, with `resolve_http` of `parser.rs`, which becomes `pub`.
  With no usable link, a relative source gives none.
- A new `article_body_with_images(markdown, link, cache: Option<&ImageCache>) -> StyledText`, the form with images on.
  With no cache it reads no file, and every image keeps its alt text form.
  - An address past the first 50 stays in its alt text form, even when its file exists.
  - An image with a cached file becomes an image with the file name as its source.
    Its alt text is the alt text, or "image".
    So the visible text is the same before and after.
  - Outside a link, that image is wrapped in a link to the resolved address.
    Inside a link, it stays part of that link.
  - An image with no cached file keeps the alt text form.
    Outside a link, a relative one links to the resolved address.
  - The result comes from `StyledText::from_markdown_with_images(&simplified, cache.dir())`.
- `simplify` and `article_body_with_images` call one shared function.
  It takes the article link and the mode: images off, or images on with an optional cache.
  The function is not `#[cfg(test)]`.
- Step 5 adds `article_body_with_link(markdown, link) -> StyledText`, the form with images off.
  `article_body(markdown)` is that function with no link.
  Each relative image address goes to the full address when the article link is usable, and nothing reads a file.
  With no usable link, the address stays as written.
  Every image resolves, past the first 50 too, and an emoji image keeps its alt text form.
  An image inside a link is unchanged.
- No source from the feed reaches the loader of Slint: each image event is replaced by a link or by a cache name.
- The fallback to plain text stays.

### Part 4: the app (step 2)

Files: `crates/r2s2-slint/src/app.rs`.

- `AppState` gains the cache, `tx_images`, `tx_build`, and `open_body: Option<OpenBody>`.
  `OpenBody` holds the article id, the stored text, the link, the addresses and a generation number.
  It keeps the text as opened, so a list reload does not lose it.
- `select_article_in_window` also runs on a click on the row of the open article.
  When the article id, the stored text and the link equal those of `open_body`, it keeps the body and the generation.
  A sync can change the link and leave the text the same.
  A body with no images would be shorter, and the scroll area would clamp the reading place.
  It then only sends `Open(addresses)`, for the retry, and asks for a build.
  The rest of the select, such as the read mark, is as today.
- For every other select, it:
  - sets the body at once with no cache, so relative links are resolved and no file is read;
  - fills `open_body`;
  - sends `Open(addresses)`;
  - sends a build request when the article has an image address.
- `close_article` clears `open_body` and sends `Open([])`.
- A builder thread runs `article_body_with_images` for each request, and sends the result back with its generation.
  The full decode of the check then stays off the UI thread.
  It takes the newest request only, and drops older ones.
- At most one build is queued behind the running one.
  Arrivals during a build set a flag, and one more build follows.
  So the number of rebuilds follows the speed of the builds.
- `apply_built` drops a result with an old generation.
  Else it calls `window.set_article_body`, and nothing else.
  It marks nothing read, and moves no focus and no scroll.
- `Arrived(url)` asks for a build only when `open_body` holds the address.
- `images_dir()` sits next to `db_path()`: `~/Library/Caches/R2S2/images` on macOS, else `$XDG_CACHE_HOME/R2S2/images` or `~/.cache/R2S2/images`.
  A pure function takes the home folder, the variable and the system, so a test reads no real folder.
  Only `run` calls `images_dir()`.
- `test_state` gets a temporary folder, and channels that the test reads.
  No app test starts the loader or the builder thread.
- Events and results reach the UI thread through `slint::spawn_local`, as `rx_update` does.

### Part 5: GIF and WebP (step 3)

Files: `article_images/convert.rs`, `crates/r2s2-core/Cargo.toml`.

- The core `image` dependency gains the features `gif` and `webp`.
  Cargo unifies features, so Slint's copy of `image` gains them too.
  The app only gives Slint PNG files.
- The icon code keeps its own allow list, so icons stay PNG, JPEG and ICO.
- A GIF gives its first frame.
- WebP applies its EXIF orientation.

### Part 6: emoji and tiny images (step 4)

Files: `rich_text.rs`, `crates/r2s2-slint/Cargo.toml`.

- With images on, an image is an emoji image when its alt text, without white space, is one or more emoji graphemes.
  Use `unicode-segmentation` for the graphemes and the `emojis` crate to test each one.
  An emoji with no U+FE0F, such as U+2764 or U+263A, counts too.
  If the crate does not know it, test it again with U+FE0F added.
  New dependencies of the app: both.
- An emoji image becomes its alt text, with no image and no link of its own.
  It is not in `image_addresses`, and it does not count toward 50.
- With images off, it keeps the alt text form.
- A tiny image is a cached file of at most 2 by 2 pixels.
  The image goes, with its label and its link.
  A link, a paragraph and a block spacer that then hold nothing go too.
  A selection that was made before and lies after that place then moves by the length of the label.
  The owner accepted this, and it is a known gap.

### Part 7: Hide Images (step 5)

Files: `ui/main.slint`, `app.rs`, `rich_text.rs`, `ui_test.rs`.

- The View menu gets the item right after the filter item: "Hide Images" or "Show Images", with no shortcut, no check mark and always enabled.
  New window property `images-visible`, and callback `toggle-images`.
- The choice is saved at once with `session_save("images_visible", ..)`, and read at start as `restore_sidebar_visible` does.
  A missing or invalid value means on.
  No schema change.
- Off: raise the generation, send `Stop`, and set the body of `article_body_with_link`.
  An emoji image is then in its alt text form.
  A relative address goes to the full address, and nothing is fetched.
- While off, a select sets the same body, and sends no command and no build request.
  A select of the open article with the same stored text and link keeps the body.
- On: build again, and send `Open(addresses)`.

## Schema

No change.
The setting is a row of `ui_state`.

## API

- Core, new: `article_images` with `ImageFetcher`, `HttpImageFetcher`, `ImageCache`, `CachedImage`, `ImageCommand`, `ImageEvent`, `ImageError` and `spawn_image_loader`.
- Core, changed: `resolve_http` in `feed/parser.rs` becomes `pub`.
- App: `AppWindow.images-visible` and `toggle-images`.
- No public API, no command line option and no new environment variable.
  `XDG_CACHE_HOME` is now read on systems other than macOS.
- New setting: `images_visible` in `ui_state`, and the View menu item.
- No runbook: the project has none.
- Planning flags of the profile:
  - schema change: none;
  - Slint version change: yes, the checkout moves to `r2s2-text-images` (step 0 and step 1);
  - new tokio API: `JoinSet`, `Semaphore`, `spawn_blocking` and `time::timeout`, which the core features `rt`, `time` and `sync` cover.
    A build confirms it.
- New dependencies: `sha2` (core), `unicode-segmentation` and `emojis` (app), `tempfile` (dev, both crates), and the `gif` and `webp` features of `image`.

## Privacy

- With images on, an opened article sends a GET to each image host, so the host learns that the article was opened.
  Tracking pixels are fetched too, as the owner decided.
- A request carries the user agent only: no cookie, no `Referer` and no user info.
- LAN and loopback addresses are allowed, as the owner decided.
- A log line can hold the query string of an image address.
- The cache folder holds images of the articles that the owner read.
  "Hide Images" does not delete it.
- No step reads the owner's database or cache folder, runs the app, or reaches a real host.

## Tests that must exist

Each test is seen to fail first, against the old code or against a small break of the new code.
Scheduler tests use a fake `ImageFetcher` and paused tokio time.
Tests with a real socket use `127.0.0.1`, a `no_proxy` client, short limits and real time, as the icon tests do.
Each cache test uses a temporary folder.

| Rule or risk | Test | Kind | Step |
|---|---|---|---|
| New Slint: `StyledText` is `Send`, and a PNG loads from a folder | two tests in `rich_text.rs` | app | 1 |
| Only `http` and `https`, at every redirect; 5 redirects pass and 6 fail; `file:` and `ftp:` targets get no request | local server | core | 2 |
| No cookie, no `Referer` after a redirect, no `Authorization` from user info, also from a redirect target | local server that records headers | core | 2 |
| Loopback works | local server | core | 2 |
| 10 MiB passes and one byte more fails; a stall fails at the timeout; 404, 500 and a refused connection fail | local server | core | 2 |
| PNG and JPEG give one PNG, whatever the `Content-Type` says; a JPEG with the name `x.png` in the address works | `convert.rs`, local server | core | 2 |
| SVG, AVIF, BMP, ICO, TIFF, an HTML page, random bytes and a cut file fail | `convert.rs` | core | 2 |
| A side of 10001 is refused from the header alone; 10000 by 1 passes | `convert.rs` | core | 2 |
| A header of 10000 by 10000, and one of 9000 by 9000 RGBA, fail on the memory limit before the decode; a gray header that passes by its own bytes but not at four per pixel fails | `convert.rs`, header-only files | core | 2 |
| The EXIF orientation applies to JPEG and PNG | `convert.rs` | core | 2 |
| A transparent pixel becomes white | `convert.rs` | core | 2 |
| 2720 by 1000 gives 1360 by 500; 1000 by 16000 gives 500 by 8000; a small image is not enlarged | `convert.rs` | core | 2 |
| A stored file loads back with its size; the name is stable for one address and differs for two; user info and fragment do not change it | `cache.rs` | core | 2 |
| `store` works after the folder was removed | `cache.rs` | core | 2 |
| A partial temporary file is never returned by `lookup`; an old one is pruned, a new one stays | `cache.rs` | core | 2 |
| Prune removes the oldest first, keeps the total under a small test limit, and leaves a foreign file | `cache.rs` | core | 2 |
| Two caches on one folder store the same address at once, and the file is whole | `cache.rs` | core | 2 |
| At most 4 downloads run | loader | core, paused time | 2 |
| `Open` drops the waiting addresses of the old article; its running ones finish and are stored; the new ones start as slots free | loader | core, paused time | 2 |
| A shared address that is in flight is not requested twice, and its `Arrived` is sent | loader | core, paused time | 2 |
| After `Stop`, an `Open` of the same address requests it again, so an aborted download does not stay in flight | loader | core, paused time | 2 |
| A cached address is not requested, and sends no event | loader | core, paused time | 2 |
| `Stop` aborts the running downloads and stores nothing | loader | core, paused time | 2 |
| A failure sends no event, and the next `Open` tries again | loader | core, paused time | 2 |
| `image_addresses`: body order, a repeated address once, 50 at most, relative against an `https` link, protocol-relative, no usable link (none, relative, `mailto:`), `data:` dropped | `rich_text.rs` | app | 2 |
| Real client shapes, through `html_to_display_text`: a plain `<img>`, one with no alt, one in a link, in a figure with a caption, in a heading, in a list, a WordPress emoji, a 1 by 1 tracker, an address with spaces, parentheses or `&` | `rich_text.rs` | app | 2, 4 |
| A cached image gives the file name as source, the label as alt, and a link to the address; inside a link, the outer link only | `rich_text.rs` | app | 2 |
| With a cached file, the body differs from the alt text body; with the file removed or the folder gone, it equals it | `rich_text.rs` | app | 2 |
| The 51st address stays alt text, even when cached | `rich_text.rs` | app | 2 |
| With images on, a relative image with no cached file, and one past the first 50, link to the resolved address outside a link, and stay part of the outer link inside one | `rich_text.rs` | app | 2 |
| A feed source that names a cache file, or `../`, loads nothing | `rich_text.rs` | app | 2 |
| Opening an article sends `Open` with its addresses; closing it sends `Open([])` | `app.rs` | app | 2 |
| A select of the open article with the same stored text and link keeps the body, sends `Open` again and asks for a build; a changed stored text, or a changed link with the same text, sets a new body | `app.rs` | app | 2 |
| A click on the row of the open article keeps the scroll offset: the test applies a much taller body with `apply_built`, scrolls down, and selects the article again, so it needs no image layout | `ui_test.rs` | window | 2 |
| `apply_built` sets the body and leaves the read state (also after U), the selected row, the focused pane, the list scroll and the view scroll | `ui_test.rs` | window | 2 |
| A result with an old generation changes nothing; an `Arrived` for another article asks for no build | `app.rs` | app | 2 |
| Arrivals during a build give exactly one more build | `app.rs` | app | 2 |
| A list reload while the article is open does not lose the body on the next build | `app.rs` | app | 2 |
| `images_dir` for macOS, for `XDG_CACHE_HOME` and for no variable | `app.rs` | app | 2 |
| An image shows at its pixel size, and a wider one shrinks to the text width with its aspect kept | owner check 1; also a `ui_test.rs` test of the body size if the testing backend lays out images | owner | 2 |
| Core defaults, pinned by value: 10 MiB, 30 seconds, 5 redirects, 200,000,000 bytes and 4 downloads, as `icon.rs` pins its defaults | `fetch.rs`, `cache.rs`, loader | core | 2 |
| The default number of addresses is 50 | `rich_text.rs` | app | 2 |
| A click on a shown image opens its address, a linked one opens the outer link | `ui_test.rs` if the testing backend lays out the image; else the Markdown test above and an owner check | window | 2 |
| GIF gives its first frame; WebP works; WebP with EXIF turns; icons still refuse GIF and WebP | `convert.rs`, the kept `icon.rs` tests | core | 3 |
| Emoji: one, a skin tone, a ZWJ family, a flag, a keycap, several in a row, and U+2764 and U+263A without U+FE0F are plain text; a digit, `#`, a word with an emoji and an empty alt are not | `rich_text.rs` | app | 4 |
| An emoji image is not in `image_addresses` and does not count toward 50; in a link it is part of the link | `rich_text.rs` | app | 4 |
| 1 by 1 and 2 by 2 show nothing; 3 by 2 and 2 by 3 show; alone in a paragraph or a link, it leaves no empty link and no double spacer | `rich_text.rs` | app | 4 |
| A selection before an arrival copies the same text after it; after a tiny image goes, pin what the copy gives | `ui_test.rs` | window | 4 |
| The View menu holds the item after the filter item, with no shortcut, with the two titles, always enabled | `ui_test.rs` | window | 5 |
| Off sends `Stop`, shows the alt text form at once, and ignores a late build and a late `Arrived` | `app.rs` | app | 5 |
| Images off: a relative and a protocol-relative address link to the full address against a usable article link, past the first 50 too; an emoji image does the same; an image in a link keeps the outer link; with no link, a relative one or a `mailto:` one, the address stays as written; `data:` stays as written | `rich_text.rs` | app | 5 |
| Images off: a select and the toggle give the body with the full address, and send no `Open` | `app.rs` | app | 5 |
| While off, opening an article sends no `Open` and no build, and reads no file | `app.rs`, with a cached file in place | app | 5 |
| On again builds and sends `Open` for the open article | `app.rs` | app | 5 |
| The choice is saved and restored; a missing or invalid value means on | `app.rs`, in-memory store | app | 5 |

The test of the View menu shortcuts gets the new item in its expected list.
The new rule needs that, so it is not a loosening.

## Progress

Create these tasks.
Each has `metadata.stage` and `metadata.step`.

| Task | `metadata.stage` | `metadata.step` |
|---|---|---|
| Switch the Slint checkout (coordinator, step 0) | `build` | `s1` |
| Build step N, for N from 1 to 5 | `build` | `sN` |
| Verify step N (gate, owner checks listed) | `verify` | `sN` |
| Report step N | `report` | `sN` |
| Build step 6 (documentation agent) | `build` | `s6` |
| Report step 6 | `report` | `s6` |

The review loop creates its own review task, with `metadata.stage` `review`.
The coordinator then sets that task's `metadata.step` with one `TaskUpdate`.

Parallel strands: none is recommended.
Steps 1, 2, 4 and 5 each build on the one before, in `rich_text.rs` and `app.rs`.
Step 3 touches only `convert.rs` and one `Cargo.toml`, so it could run beside step 4 after step 2.
The gain is small, and both move lines in the spec file.

## Delivery

Each step is one commit on the branch `inline-images`.
Each passes the fast tier by itself: `cargo test --workspace`, then `cargo clippy --workspace --all-targets` with no warnings for r2s2.
Steps 1 and 2 also run `cargo build --release -p r2s2`, and so does the last code step before the owner merges.
Nobody runs `cargo run`, reaches a real host, or reads the owner's database or cache.
No step runs `cargo fmt`.

The spec move: each step moves the rules that it makes true from Planned to Behavior, in its own commit.

### Step 1: `build(deps): Build against the Slint with inline images`

- Needs step 0.
- Files and tests: Part 1.
- Spec move: none.
- Check: the release build passes against the new Slint.
  The fast tier keeps every test that passes on `master`.
- Owner check: the app looks as before.

### Step 2: `feat(slint): Show the PNG and JPEG images of the open article`

- Files: Parts 2, 3 and 4.
- Tests: the rows for step 2.
- Spec move, "Article view": the alt text form; the body shows each image; the pixel size; the click; the arrival.
- Spec move, "Article images": download at open; `http` and `https` only; the open article first; the cache folder.
- The relative address rule is one bullet that holds with images on or off, and this step builds the first half.
  It goes to Behavior in this wording:

  > A relative image address resolves against a usable article link.
  > A usable article link is a stored article link that is an absolute `http` or `https` address.
  > Outside a link, the alt text form links to the resolved address, so a click can open the image.
  > This holds for every image of the body, also past the first 50 addresses.
  > The download uses the resolved address, and so does a click on a shown image outside a link.
  > With no usable article link, the image stays in its alt text form, and a link to it keeps the address as written.

  This stays under Planned until step 5:

  > **Not built:** With images off too, a relative image address resolves against a usable article link.
  > The line "A relative image address resolves against a usable article link." in Behavior > Article images changes when this rule lands.
- The documentation agent amends the commit with "Network use" in `README.md`, the feature list and the cache folder.
  "Network use" names the image hosts, what a request carries, tracking pixels and local addresses.
- This is the largest step.
  No smaller cut leaves a service with a caller and a safe limit.
- Owner check: see "Checks on screen", items 1 to 6.

### Step 3: `feat(core): Show GIF and WebP images in articles`

- Files: Part 5.
- Tests: the rows for step 3.
- Spec move: the accepted formats and limits; the conversion to PNG; the failed image.
- The documentation agent amends the commit if `README.md` names the formats.

### Step 4: `feat(slint): Show emoji images as text and hide tiny images`

- Files: Part 6.
- Tests: the rows for step 4.
- Spec move: the emoji rule; the tiny image rule; the rule of the byte, time and number limits.
- Owner check: see "Checks on screen", item 9.

### Step 5: `feat(slint): Add Hide Images to the View menu`

- Files: Part 7.
- Tests: the rows for step 5.
- Spec move: "Menu bar", "Actions", "Images are on by default", and "With images off".
  The Planned line about relative addresses with images off goes too.
  The Behavior bullet then says "with images on or off", and "With images on" before its download sentence.
  Replace the Behavior lines that these rules name.
- The documentation agent amends the commit with the menu item in the feature list of `README.md`.
- Owner check: see "Checks on screen", items 7, 8 and 10.

### Step 6: `docs: Record the limits of inline images`

For the documentation agent.

- `docs/known-gaps.md`:
  - The body has no accessible text, and AccessKit is off, so no screen reader gets the text or an alt text.
  - An image shows at the pixel size of its file, not at the size of the web page.
  - The text below an image moves when it arrives.
  - A selection after a tiny image moves by a few characters when the image goes.
  - A GIF shows its first frame only.
  - A failed image gives no message.
  - The images of a removed feed stay in the cache until the size limit drops them.
  - An article with more than 200 MB of converted images loses the oldest ones.
  - The measured memory and time of a large article.
- `README.md`: check "Network use" and the feature list against the built app.
- The milestone table status is set when the milestone lands.

## Checks on screen (owner only)

1. An article with photos and small graphics: the images appear, and the text reflows.
   A small image shows at the pixel size of its file.
   A wider one shrinks to the column, with its aspect kept.
2. A transparent diagram in the dark theme has a white background.
3. An article with many tall images: scrolling stays smooth, the window does not freeze, and the memory in Activity Monitor stays acceptable.
4. Switching fast through articles with slow images: the open article gets its images.
5. The read state, the focus and the scroll position stay while images arrive.
6. A click on an image opens the right page, and a selection across an image copies its label.
7. The menu item in the native macOS menu, and its title after each use.
8. With images off, no image request leaves the machine (a proxy or a network monitor).
9. A WordPress feed with emoji, and a newsletter with a tracking pixel.
10. The bundle from `cargo bundle`, and Linux.
    No check ran on Linux.

## Risks

- **Size.**
  The plan adds a core module, two threads, and new dependencies for one visible feature.
  Most of it follows from the limits and the queue rules of the spec.
  A cheaper design builds the body on the UI thread and rebuilds once when all downloads end.
  It freezes the window on large articles and shows nothing until the slowest image ends, which breaks "shows when it arrives".
  So the plan does not take it.
- **Worst case memory and time.**
  50 images of 1360 by 8000 are about 2 GiB of decoded pixels.
  The builder keeps the check off the UI thread, but the renderer decodes on the UI thread when it draws.
  It is not checked whether the renderer draws images that are outside the view.
  Step 1 measures the decode, and owner check 3 covers the rest.
- **Rebuild cost.**
  Each rebuild decodes all cached images again, on the builder thread.
  A long article can keep one core busy while its images arrive.
  A Slint cache across calls would fix it, and is a Slint change.
- **Open then build.**
  A reopened article shows the alt text form for the time of one build, then its images.
- **Cache pressure.**
  Large PNG files can fill 200 MB with few articles.
  An article that alone passes the limit loses its first images, as the spec's "oldest first" says.
- **`Send`.**
  It is checked on macOS in a dev build only.
  The assertion of step 1 stays, so a release build or a Linux build that differs fails to compile.
- **Slint branch.**
  `r2s2-text-images` is local and not pushed.
  The merged `b546ac9502` was compared with commit `8e45ff2bb0` of `feat/styled-text-images-runtime`.
  The image code of the two differs in tests only: one line in `internal/core/styled_text/image_loader.rs`, and one in `internal/core/textlayout/sharedparley/tests.rs`.
- **Not checked by a compile:** the `Referer` default, the behavior of each `image` decoder with its limits, and the `emojis` crate with unqualified emoji.
  The tests of the table catch each one.

## Open questions

The plan builds option A until the owner answers, after the numbers of step 1 and owner check 3.

**Is there a total limit for the images of one article?**
The spec limits each image and the number, not the sum.

- A: keep the spec.
  The worst case is about 2 GiB of pixels.
- B: a total pixel budget for one article, past which images stay alt text.
  One spec rule, a small change in `image_addresses` or the build, and tests.

Recommendation: A, unless the check shows a freeze or too much memory.
