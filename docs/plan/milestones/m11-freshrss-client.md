# Milestone 11: FreshRSS source

Spec: `docs/spec/freshrss.md` and `docs/spec/main-window.md`, every **Not built** rule under "Planned" (`165f916`, `83a9f60`, `93a0c21`, `0fd7772`, `811a4bd`, `2cfb5d2`, and the commit "docs(spec): State the FreshRSS title characters and hidden feeds").
Design: [design B](../../design/freshrss/README.md#design-b-a-block-under-the-header) (`818732d`).
The owner chose another place for the message block: a fixed panel below the sidebar list.
Issue: none, as the owner decided.
Decision record: none (the project has none).
Branch: `freshrss`, from `master`.
Needs: [Milestone 10](m10-freshrss-server.md), for steps 2 to 6.

## The request

R2S2 gets a FreshRSS source that syncs with a FreshRSS server.

## The problem

The app has one source, Local, and fetches each feed itself.
The read and starred state stays on one machine.

## Scope

- "Export OPML…".
- The account: two dialogs, the token, one source named "FreshRSS".
- The sync of feeds, folders, articles and marks.
- The move of Local feeds that the server also has.
- The message block at the bottom of the sidebar.
- Remove Source with pending marks.

## Not in this milestone

- Add, remove, move or rename a feed or folder on the server.
- A second account, or another service.
- A button to accept an untrusted certificate, or to keep the source after a failed send.
- `greader_api`, which is GPL-3.0.
  R2S2 has its own small client.

## Facts that shape the plan

Checked in the code:

- `sources.kind` has a `CHECK` for `'local'` only (`migrate_v3`).
  No foreign key points at `sources`, so a table rebuild is safe.
- `sources.id` has no `AUTOINCREMENT`, so the id of a removed source comes back.
- `parse_opml` reads attributes line by line, and decodes no XML entity.
- `refresh_all` fetches every feed of every source.
  `AddFeed` and `RefreshFeed` do not look at the source.
- The sync loop takes no command while a run is open (`synced`).
- Sources list by id, so Local is first.
- `row-at` and the drop mark in `feed_list.slint` assume 32 pixels for each row.
  A drop target is always a row of the source of the dragged feed.
- `confirm_removal` replaces the open removal dialog, and hides the old one.
- `delete_source` runs three statements with no transaction.
- `insert_feed_in_source` returns the id of a feed that already has the URL.
- `reqwest` 0.13.5 with `rustls` brings `rustls-platform-verifier`, and has no `form` or `json` feature on.

From the real FreshRSS 1.31.1, in `deploy/freshrss/api-facts.md`:

- `ClientLogin` answers 200 with `name=value` lines, and `Auth` holds the token.
  A wrong password gives 401.
- `token` answers 200 with one line of text and a final newline.
  Its type is `text/html; charset=UTF-8`.
- A wrong path gives 404.
  An unknown call under `greader.php` gives 401, the same as a wrong password.
- With API access off, the sign-in and `token` give 503.
- A subscription has `id` (`feed/<number>`), `url`, `title`, `htmlUrl` and `categories`.
  `htmlUrl` can be empty.
  The one such probe feed also had no article, so it seems that the server had not fetched it.
  A feed in no folder has the category "Uncategorized".
- The server stores a new URL after a permanent redirect.
  Two of the probe feeds are listed with another URL than the imported one.
- A feed URL with `&` in its query is listed byte for byte.
- `stream/items/ids` gives decimal ids, and pages with `n` and `c`.
  It also lists one feed with no time limit.
- `ot` does not compare the publish time.
- An item has `id` (`tag:google.com,2005:reader/item/<hex>`), `title`, `canonical`, `alternate`, `published`, `origin` and `summary`.
  `origin.streamId` is the feed id.
  An item has **no `guid`**.
- An unknown id gives an empty item list.
- `edit-tag` answers 200 with the body `OK`, as `text/html; charset=UTF-8`.
  Sent twice, it does no harm.
  A batch with an unknown id changes the known ids.

From the FreshRSS 1.31.1 source (`greader.php`, `Entry.php`, and `lib_rss.php` as the coordinator read it):

- The API builds each item in its "compat" mode, so it sends no `guid`.
- `summary.content` is HTML.
  It can end with the enclosures of the article, such as a picture or an audio link.
- `canonical` and `alternate` hold the same link, with its HTML entities decoded.
  Feed `url`, `htmlUrl` and category names arrive decoded too.
- Titles and the author go through `escapeToUnicodeAlternative`.
  It decodes entities, trims, and sends `&`, `<` and `>` as `＆`, `＜` and `＞`.
  Feed titles, in `subscription/list` and in `origin`, also get `’ ＂ ＾ ？ ＼ ／ ， ；`
  for `' " ^ ? \ / , ;`.
- `ot` selects by the minimum date or the minimum modified date of the FreshRSS search.
  That the first is the fetch time is an inference.
- A feed with the visibility "hidden" is not in `subscription/list` or the reading list.
  Feeds with the visibility "important", "main" or "category" are in both.
  A feed with the visibility "feed" ("Show in its feed") is listed, with `frss:priority` "feed",
  but neither the reading list nor the read stream holds its articles.
  Its own stream `feed/<n>` does, and so does the starred stream.
- The source has the read stream and the starred stream.

Not checked:

- whether R2S2 and FreshRSS give the same link text for one article;
- a run of the read and starred streams with items, apart from the starred ids after a mark;
- the name of the default category when the web page has another language.

## Design, by part

### Export OPML (step 1)

- `crates/r2s2-core/src/feed/opml.rs` gets `write_opml`.
  It takes the Local folders and feeds, and escapes each attribute.
  It writes one outline on each line, as `parse_opml` needs.
  A feed with no folder goes at the top level.
  A folder with no feed is left out.
- `parse_opml` decodes `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;` and numeric references, once.
  The spec rule "Import OPML decodes the XML entities in attribute values" asks for this.
  A URL that is already stored with an entity stays as it is.
  So a second import of the same file adds the decoded URL beside it, as the owner accepted.
- The app writes to a temporary file in the target folder, and renames it.
  So a failed export leaves an old file as it was.
- A small "Done" dialog shows the failure.
- The File menu gets "Export OPML…" and the separator before "Quit".
  `actions.rs` disables it while the Local source has no feed.

### Schema (step 2): `migrate_v5`

One transaction, as `migrate_v3`.

- `sources` is built again: `id INTEGER PRIMARY KEY AUTOINCREMENT`, `kind` in `'local'` or `'freshrss'`, `name`, `expanded`.
  `AUTOINCREMENT` keeps the id of a removed source from a later account.
- A unique index allows one `freshrss` row.
- New table `freshrss_accounts`: `source_id` (primary key, foreign key with cascade), `server_url`, `username`, `auth_token`.
  There is no password column.
  It also has `removing INTEGER NOT NULL DEFAULT 0` (step 6).
- `feeds` gets `remote_id TEXT`.
- `articles` gets `remote_id INTEGER`, and an index on `(feed_id, remote_id)`.
- `articles` also gets `read_pending`, `star_pending` and `move_unmatched`, each `INTEGER NOT NULL DEFAULT 0`.
  `move_unmatched` marks a Local article of a moved feed that found no server article.
  Only such an article can match at a later sync.

Existing rows: each source, folder, feed and article keeps every value.
The new columns are `NULL` or 0.
A failed step leaves version 4, and the app stops with the error.

The pending state is two flags on the article.
The pending value is the stored `is_read` or `is_starred`, because a pending mark wins.

An older build cannot read a database that holds an account.
The owner copies the database before the first run of this branch on real data.

### The client (step 2 for sign-in, step 3 for the rest)

New folder `crates/r2s2-core/src/freshrss/`: `mod.rs`, `api.rs`, `sync.rs`, `account.rs`.

- A trait `FreshRssApi`, so that the loop tests use a fake on paused time.
  `HttpFreshRssApi` has its own client with the `r2s2/<version>` user agent, a 30 second timeout and no cookies.
- The server address: trim, add `https://` with no scheme, keep a path, drop a trailing slash, add `/api/greader.php`.
  An address that is not `http` or `https`, has no host, or holds a user name or password is "not a web address".
  The spec rule "An address that holds a user name or a password is refused" asks for this.
- Calls: `accounts/ClientLogin`, `reader/api/0/token`, `subscription/list`, `stream/items/ids`, `stream/items/contents`, `edit-tag`.
  Stream names go in the query or the body, never as `%2F` in the path.
  The unread ids are the reading list without the read state.
- The token is the `Auth` line of the sign-in answer, and the edit token loses its final newline.
  An item id in hex becomes the decimal id of `stream/items/ids`.
- The error cause comes from the status, and for a 200 from the body, never from `Content-Type` alone.
  A token is one line with no `<`.
  A list is JSON of the expected shape.
- The article link is `canonical[0].href`, used as sent.
  An empty `href` is stored as no link.
  The feed URL, `htmlUrl` and category names are used as sent too.
- Bodies are form encoded with `url::form_urlencoded`.
  New dependencies: `serde` and `serde_json`, which `Cargo.lock` already holds.
- One error type with these causes: sign-in refused, unreachable, certificate, not FreshRSS, server status (503 included), empty feed list.
  The dialogs, the block and the failed send all read it.
- A certificate that the system does not trust fails.
  The code never turns a check off.
  New dev-dependency for the test: a small TLS server (`rcgen` and `tokio-rustls`).
- The client turns off the redirects of `reqwest`, and follows them itself.
  It follows only to the same host, on any port, and never from `https` to `http`.
  Every other redirect is "not FreshRSS".
  It sends the same method, body and `Authorization` header again, with at most 5 redirects.
  `reqwest` alone turns a redirected `POST` into a `GET` for 301, 302 and 303, so a sign-in would fail.
- No log line holds the password, the token or the user info of an address.

### Sign-in and the dialogs (step 2)

- A thread of its own runs the sign-in, as the image loader does (`account.rs`).
  A run of the sync loop cannot delay it.
- Each request has a generation number.
  Cancel raises it and aborts the task.
  The UI thread saves only a result with the current number, so a late answer saves nothing.
- The UI thread writes the source and the account in one transaction, then sends `SyncCommand::SyncFreshRss` (step 3).
- New files `crates/r2s2-slint/ui/add_account_dialog.slint` and `api_password_dialog.slint`, from `docs/design/freshrss/forms.slint`.
  They use std `Dialog`, `LineEdit`, `Button` and `Spinner`, as design B shows.
- **Dialog growth comes first.**
  The first task of step 2 is a try on screen: an open `Dialog` whose content gets taller.
  The testing backend cannot show it.
  When Slint does not grow the window, the app sets the window height from Rust after a change.
  When that fails too, the step stops, and the owner decides.

### Source rules (step 2)

- `actions.rs` gets the inputs: account exists, selection is in FreshRSS, Local has a feed.
- Remove Feed, Move to Folder and Rename Folder are disabled for FreshRSS rows, in the Edit menu and the context menus.
  `FeedListItem` gets a flag for such rows, and a FreshRSS feed row does not drag.
- The source header has its context menu.
- Add Feed and Import OPML use a folder of Local only, else "Unfiled".
- Add Feed of a FreshRSS URL selects the feed and sends no `AddFeed`.
  The sync loop also drops an `AddFeed` for a FreshRSS feed, which covers the import.
- `refresh_all` and `RefreshFeed` never fetch a FreshRSS feed from its site.
- Remove Source deletes the source, the account, the feeds and the folders in one transaction.

### Sync (step 3)

The loop runs a FreshRSS sync inside `synced`, at start, on the timer, on Refresh All, on Refresh Feed of a FreshRSS feed, and on `SyncFreshRss`.
In a full refresh it runs after the Local fetches, so the two never write at the same time.

One sync does these in order.

1. Send the pending marks, grouped by action, in batches.
   A batch is accepted with status 200 and the body `OK`.
   An accepted batch clears a flag only while the article still has the sent value.
2. Read the whole feed list.
   An empty list while the source has feeds fails the sync.
3. Read the id lists: all unread, all starred, and read ids of the last 30 days.
   `ot` does not select by the publish time, so the app filters that time itself (item 4 below).
   That `ot` selects by the fetch time is an inference.
   For each feed with `frss:priority` "feed", also read its unread ids and its read ids from its stream `feed/<n>`.
   The starred list already holds its starred ids.
   For each feed that moves (step 4), also read all the ids of that feed, with no time limit.
4. Read the contents of the ids that the database does not hold.
   A read article with a publish time older than 30 days is dropped.
   An article of a moving feed is never dropped, so it can match, and it shows in the feed.
   An article whose `origin.streamId` is not a feed of the list from item 2 is dropped, as is one of a feed that does not show.
   The sync loop keeps the dropped ids in memory, and asks for one again only when its reason goes:
   the feed shows, or the old read article is unread or starred.
   Both titles are converted here, so the write converts nothing.
5. For a stored article that left the unread or starred list, ask the server for its contents.
   When it is gone, the article was purged.
   It keeps its state, loses its `remote_id` and its pending flags, and gets no more marks.
6. Write everything in one `IMMEDIATE` transaction.

**Nothing is deleted on a doubt.**
The app writes only after each request of steps 2 to 5 succeeded and parsed in full.
One entry with no id or no URL fails the whole list.
A failed or partial list deletes no feed and no folder.
An empty list while the source has FreshRSS feeds is the error "empty feed list", and writes nothing.
An empty list with no such feed is a good sync.

The write:

- The account row must still exist, else the results are dropped.
- A server feed matches a stored FreshRSS feed, one to one, in this order:
  1. the same `remote_id` and the same title, when the stored feed has a title;
  2. the same URL;
  3. the same `remote_id`.
- Rule 1 comes before the URL, so the articles follow the feed when feeds swap URLs or take each other's old URL.
  A URL change keeps the title, and a renumbered list does not give the same title to the same `remote_id`.
  The listed title is compared as it would be stored, after both title steps below.
- Each match writes the listed title, URL and `remote_id`, except a URL that is in Local.
- The write deletes the unlisted feeds before it writes a URL, because `url` is unique.
  Then each feed that changes its URL gets a temporary one, so that feeds can trade URLs.
- A server feed with no match is new.
  A new one whose URL is in Local is skipped (step 3), or moves (step 4).
- A stored FreshRSS feed whose new URL is in Local keeps its old URL.
  The Local feed stays, and no sync merges the two.
  When the Local feed goes, the next sync writes the new URL.
- Folders follow the server categories by name.
  The feeds of the category "Uncategorized" get no folder, so they show in "Unfiled".
  A folder of this source that no listed feed uses goes.
- A stored FreshRSS feed that the list does not have is deleted, its articles with it.
- A server article has `guid` set to its server id, so it cannot collide with a kept Local guid.
- A stored article is not read again, so a later change of its title or content does not arrive.
  Only its read and starred state change.
- Titles go through `title_to_plain_text`, and bodies (`summary.content`) through `html_to_display_text`.
- After `title_to_plain_text`, each title of an article or a feed gets `＆`, `＜` and `＞` back as `&`, `<` and `>`.
  The order matters: a `<` that comes back first can be read as a tag.
  The other replaced marks stay.
- A stored state takes the server state only where the flag is 0, in the SQL itself.
  The UI thread can make a mark while the sync reads the server.

The mark functions in `db/queries.rs` set the flag in the same statement as the state.
They do so only for a changed value, on an article with a `remote_id`.
That covers `mark_read`, `mark_read_ids`, `mark_unread`, `set_starred` and each `mark_all_read_*`.

The UI:

- A new `UiUpdate::SourceSynced` reloads the sidebar, the counts and the list.
- The reload keeps the kept read rows, the unstarred rows of the Starred list, the filter, the selection and the open article.
- A selected feed or folder that is gone clears the selection, as Remove Feed does.
- A changed state of the open article shows in its row, its Star button and the menu titles.
- The Starred list takes new starred rows at their place.

Icons: after a successful sync, each listed FreshRSS feed goes to `IconScheduler` with its `htmlUrl` and no feed image.
An empty `htmlUrl` counts as none, so the stored `site_url` stays.
Refresh Feed forces the attempt.

### Move of Local feeds (step 4)

Step 4 waits for the answers to open questions 1 and 2, and for step 3a.
The text here shows option A of both.

Inside the same transaction.
A feed moves only when step 3 of this sync read all its ids.
Only a new server feed moves a Local feed.
A Local feed that the user adds during the sync waits for the next one.

- The two URLs must be exactly the same text.
  No stored URL changes, in the move or in `migrate_v5`.
- The Local feed changes its source, folder, `remote_id` and title.
  It keeps its id, its articles and its icon.
- Matching is one to one.
  It matches by the link when the link is unique in the feed on both sides.
  The server gives no guid, so no other article matches.
  The Local link is the first link that `feed-rs` reads, as stored.
  The server link is `canonical[0].href`.
  The match compares the two texts exactly.
  "Unique" counts each stored article of the feed, and each server article that the app has or just read.
- A matched article keeps its row, takes the server id, and gets a flag for read when it is read, and for a star when it is starred.
- An unmatched article stays, with no `remote_id`, and gets `move_unmatched`.
- A later sync matches a new server article only against articles with `move_unmatched`, by the same rule.
  A match clears the column.
  A purged article never gets it, so a new article cannot merge into it.
- A selection of the moved feed or of its Local folder stays on a row that exists, or clears.
- A Local folder that the move empties stays.

### Message block (step 5)

- `UiUpdate::FreshRssStatus { source_id, error }` follows each FreshRSS sync.
  The app keeps the error in memory only, because a sync runs at each start.
- The block is a fixed panel at the bottom of the sidebar, below the list and outside it.
  The owner chose this place, and design B draws it under the header.
  So the rows keep one height, and selection, key steps, drags and scrolling stay as they are.
  A click on the panel selects nothing.
- The button is for the mouse and screen readers only, and takes no keyboard focus.
  Keyboard users use File > Enter API Password.
  So no focus can be lost when the panel goes.
- The FreshRSS header row keeps the label "FreshRSS", and gets the full sentence in its description.

### Remove Source with pending marks (step 6)

One dialog, `remove_account_dialog.slint`, with the states confirm, sending and failed.
The plain `ConfirmRemoveDialog` stays for feeds.

- The account thread sends one batch for each command.
  The UI thread reads the pending marks, sends a batch, and reads them again.
- One store function checks for pending marks and deletes the source, in one `IMMEDIATE` transaction.
  When it finds marks, it deletes nothing and returns them, and the send goes on.
  The sync thread sets pending marks too, in a move or a later match.
  So the event loop alone cannot close the gap.
- "Remove" with no pending mark uses the same function.
- The account row gets `removing` from the time the confirmation opens.
  The app sets it before it reads the name and the counts for the dialog.
  A sync write reads it inside its transaction, and then moves no Local feed.
- Each way out clears it: Cancel, Escape, the window close button, Quit, and a removal dialog that replaces this one.
  `confirm_removal` hides an old dialog with no close event, so it clears the column itself.
- The start of the app clears it, which covers a crash.
- The dialog of the FreshRSS source opens this way with no pending mark too.
- One 10 second timer covers the whole send.
- The send does not wait for the sync loop.
  Both can send the same mark.
  `edit-tag` twice does no harm.
  A batch with an unknown id still changes the known ids, so a purged article holds back no mark.
- A sync that ends after the delete finds no account, and writes nothing.
- Cancel, Escape, the window close button and Quit abort the send.
- While it runs, `actions.rs` disables Remove Feed and Remove Source, the context menus too.
  `confirm_removal` also refuses, so no second dialog can hide a running send.

## API, settings, documents

- Public API: none.
  The core crate has new public items: `freshrss`, `write_opml`, `SyncCommand::SyncFreshRss`, `UiUpdate::SourceSynced` and `FreshRssStatus`, `SourceKind::FreshRss`.
  `spawn_sync_loop` takes the FreshRSS client too.
- Migration: `migrate_v5`, a planning flag of the profile.
- Slint version change: none planned.
- New tokio API: none expected beyond what the core features cover (not checked by a compile).
- New settings in the app: the account.
  No `ui_state` key and no environment variable.
- Runbook: unchanged.

## Privacy

- The token is in the SQLite database, as the owner decided.
  Anyone who can read the file can use the account.
- The password is in memory only, during a sign-in.
- An `http://` address sends the password and the token in clear text, after a warning.
- The server learns what the owner reads and stars.
- "Export OPML…" writes feed URLs, with any private token in a query.
- No step reads the owner's database, or reaches a real host from a test.

## Tests that must exist

Each test is seen to fail first.
Store tests use `open_in_memory`.
Loop tests use a fake `FreshRssApi` on paused time.
Client tests use a local server on `127.0.0.1` with no proxy.
The recorded shapes of `api-facts.md` give the fixtures, with made-up data.
A fake server answers with the recorded content types, `text/html` for `token` and `edit-tag`.

| Rule or risk | Test | Kind | Step |
|---|---|---|---|
| Export holds each Local feed in its folder, and no FreshRSS feed | `opml.rs`, `app.rs` | core, app | 1 |
| Round trip with `&`, `<`, quotes and non-ASCII in URLs and folder names | `opml.rs` | core | 1 |
| Import decodes entities once: `&amp;amp;` gives `&amp;` | `opml.rs` | core | 1 |
| A stored URL with `&amp;` does not change at an import | `app.rs` | app | 1 |
| A failed export leaves the old file, and shows the dialog with the reason | `app.rs` | app | 1 |
| Export is disabled with no Local feed; the File menu order | `actions.rs`, `ui_test.rs` | app, window | 1, 2 |
| v5 keeps every value; a failed v5 stays at 4; a second run changes nothing; the id of a removed source does not come back | `schema.rs` | core | 2 |
| One account only; no password in any column | `schema.rs`, `app.rs` | core, app | 2 |
| Address: no scheme, a path, a trailing slash, spaces, user info, `ftp:`, `http:` | `api.rs` | core | 2 |
| Each cause: 401, 404, an HTML page, 500, 503, a refused connection, a stall, an untrusted certificate | local server | core | 2 |
| A redirect on the same host is followed, to another port and from `http` to `https`; a `POST` keeps its body and the token | local server, and a unit test of the rule | core | 2 |
| A redirect to another host, or from `https` to `http`, gets no request, password or token, and gives the no-API text | local server, and a unit test of the rule | core, app | 2 |
| No log line holds the password or the token | `api.rs` | core | 2 |
| A failed or cancelled sign-in saves nothing; a late result is dropped | `app.rs` | app | 2 |
| Dialogs: titles, labels, placeholder, hint, the Local feeds box, "Sign In" enable, initial focus, Enter, Escape, "Signing in…" | `ui_test.rs` | window | 2 |
| The `http://` warning, each error text, the focus after each failure, live regions, the accessible description | `ui_test.rs`, `app.rs` | window, app | 2 |
| Enter API Password keeps data and marks, and saves only on success | `app.rs` | app | 2 |
| Menu items and their enabled states; the header context menu; two headers with an account, none without | `actions.rs`, `ui_test.rs` | app, window | 2 |
| Remove, Move and Rename are disabled for FreshRSS in both menus; no drag | `ui_test.rs` | window | 2 |
| Add Feed with a FreshRSS selection goes to Local "Unfiled"; a FreshRSS URL selects and fetches nothing; OPML import fetches no FreshRSS feed | `app.rs`, loop | app, core | 2 |
| A refresh and Refresh Feed never fetch a FreshRSS feed from its site | loop | core | 2 |
| Remove Source deletes data and login, and sends nothing to delete on the server | `queries.rs` | core | 2 |
| Each sync time: start, after connect, after password, timer, Refresh All, Refresh Feed; each with `SyncStarted` and `SyncDone` | loop, `app.rs` | core, app | 3 |
| Paging; unread, starred and 30 days; an old read article is not stored | `sync.rs` | core | 3 |
| Sign-in lines, the edit token with a newline, a hex item id to decimal, a `tag:` id from the fixtures | `api.rs` | core | 2, 3 |
| A batch answer of 200 with another body keeps the marks pending | `sync.rs` | core | 3 |
| A feed with an empty `htmlUrl` keeps its `site_url` | `sync.rs` | core | 3 |
| Article and feed titles with `＆`, `＜` and `＞` are stored as `&`, `<` and `>`, also `＜b＞` as `<b>`; `／` stays; a link and a folder name with `&` are used as sent | `api.rs`, `sync.rs` | core | 3 |
| A dropped feed and a second feed that takes its URL, with the title `R&D` stored and `R＆D` sent: the second keeps its articles, and the dropped one goes (rule 1) | `sync.rs` | core | 3 |
| An article whose `origin.streamId` is not in the feed list is dropped, and the sync succeeds | `sync.rs` | core | 3 |
| A feed that leaves the list, as a hidden one does, goes with its starred articles | `sync.rs` | core | 3 |
| An empty `canonical` link is stored as no link | `sync.rs` | core | 3 |
| A `token` and an `OK` answer of type `text/html` are good; a 200 HTML page is "not FreshRSS" | `api.rs` | core | 2, 3 |
| The link comparison prints counts only, no URL, and refuses the database of the app | `check.sh` with `fake-api.py` | static | 3a |
| Server state wins with no flag, also on an article older than 30 days; a flag wins over the server | `sync.rs` | core | 3 |
| Each mark function sets the flag only for a changed value with a `remote_id` | `queries.rs` | core | 3 |
| A mark stays pending after a failed send, and after a reopen of the database; a later sync sends it | `sync.rs`, `queries.rs` | core | 3 |
| A mark that changes during a send stays pending | `sync.rs` | core | 3 |
| Marks go out at a sync, and not at the click | loop | core | 3 |
| A purged article stays, and its mark is dropped | `sync.rs` | core | 3 |
| A failed, cut, or half-parsed feed list deletes nothing; a failed later page writes nothing | `sync.rs` | core | 3 |
| An unsubscribed feed goes with its starred articles; server folders and moves arrive | `sync.rs` | core | 3 |
| An empty list with FreshRSS feeds fails and deletes nothing; with none, it succeeds | `sync.rs` | core | 3 |
| "Uncategorized" feeds show in "Unfiled", and no folder of that name shows | `sync.rs` | core | 3 |
| A changed title or content of a stored article does not arrive, and its state does | `sync.rs` | core | 3 |
| Results for a removed account are dropped | `sync.rs` | core | 3 |
| Site link: a usable `htmlUrl` is stored, else the old one stays; no feed image; icon attempt times and Refresh Feed | loop | core | 3 |
| The reload keeps selection, filter, kept rows and the open article; a gone selection clears; the Starred list rule | `app.rs`, `ui_test.rs` | app, window | 3 |
| A moved feed keeps its articles; match by a unique link; marks are pending; unmatched stay with no mark; a later match, also for a feed that had no article on the server at the move | `sync.rs` | core | 4 |
| Equal links, no link, and a purged stored article with the same link: the new article stays separate and unread | `sync.rs` | core | 4 |
| A later match takes only `move_unmatched` articles | `sync.rs` | core | 4 |
| A starred Local article older than 30 days matches a read server article, and gets its star; the other older articles of the feed stay | `sync.rs` | core | 4 |
| A `remote_id` match stores the changed URL | `sync.rs` | core | 3 |
| A feed rename on the server arrives at the next sync, and shows in the sidebar and the article rows | `sync.rs`, `app.rs` | core, app | 3 |
| A dropped feed and a second feed that takes its URL, with its title unchanged: the second keeps its articles, and the dropped one goes | `sync.rs` | core | 3 |
| A renumbered list with the same URLs keeps each feed's articles | `sync.rs` | core | 3 |
| A renumbered list that also drops a feed: the listed `remote_id` has another title, so the URL match keeps the articles with their feed | `sync.rs` | core | 3 |
| A dropped article is not asked for again, until its feed shows or it is unread or starred | `sync.rs`, loop | core | 3 |
| A changed URL that is a Local URL: the old URL stays, also after a second sync, both feeds keep their articles, and the new URL arrives when the Local feed goes | `sync.rs` | core | 3, 4 |
| Two feeds that swap URLs, or take each other's old URL, keep their own articles | `sync.rs` | core | 3 |
| A Local feed added during a sync moves at the next sync | `sync.rs` | core | 4 |
| A URL that differs by scheme, case or a trailing slash does not match, and nothing is lost | `sync.rs` | core | 4 |
| A selection and an open article survive the move | `app.rs` | app | 4 |
| Block: each cause with heading, sentence and full sentence, the empty list too; it goes after a success; it shows while collapsed; a certificate, a refused redirect and a not-FreshRSS answer map as the table says | `ui_test.rs` | window | 5 |
| A click on the block selects nothing and keeps the focused pane; it is not a drop target | `ui_test.rs` | window | 5 |
| The block sits below the list; in a low window the list shrinks and the block keeps its height | `ui_test.rs` | window | 5 |
| The last row and the selected row can be scrolled into view above the block | `ui_test.rs` | window | 5 |
| Button: click and screen reader action, never a Tab stop, no click in a hidden sidebar, keys work after the dialog and after the panel goes | `ui_test.rs` | window | 5 |
| 180 pixel sidebar: the text wraps and is not cut | `ui_test.rs` | window | 5 |
| Confirmation: the count line for 0, 1 and 3; Cancel has the focus | `ui_test.rs` | window | 6 |
| Remove checks again; no mark gives an immediate delete | `app.rs` | app | 6 |
| A mark during the send goes out before the delete | `app.rs` | app | 6 |
| A flag that a second connection sets after the last send stops the delete, and goes out | `queries.rs`, `app.rs` | core, app | 6 |
| A sync write moves no feed while `removing` is set | `sync.rs` | core | 6 |
| The column is set when the confirmation opens; Cancel, Escape, close, Quit, a replacing dialog and a start clear it | `app.rs`, `ui_test.rs` | app, window | 6 |
| Cancel, Escape, close and Quit keep the source and the unsent marks | `ui_test.rs`, `app.rs` | window, app | 6 |
| The 10 second limit; each failed send heading and cause; the source is gone | `app.rs`, `ui_test.rs` | app, window | 6 |
| No second removal dialog while it sends | `ui_test.rs` | window | 6 |
| A sync that runs beside the send writes nothing for the removed source | `sync.rs` | core | 6 |

Existing tests that expect schema version 4 get version 5.
Tests of the File menu get the new items.
The new rules need that, so it is not a loosening.

## Progress

Create these tasks.
Each has `metadata.stage` and `metadata.step`.

| Task | `metadata.stage` | `metadata.step` |
|---|---|---|
| Build step N, for N from 1 to 6 | `build` | `sN` |
| Build step 3a | `build` | `s3a` |
| Compare the links (owner runs the script) | `verify` | `s3a` |
| Report step 3a | `report` | `s3a` |
| Verify step N (gate, owner checks listed) | `verify` | `sN` |
| Report step N | `report` | `sN` |
| Build step 7 (documentation agent) | `build` | `s7` |
| Report step 7 | `report` | `s7` |

The review loop creates its own review task, with `metadata.stage` `review`.
The coordinator then sets that task's `metadata.step` with one `TaskUpdate`.

Parallel strands: step 1 only.
It needs no server, and can run while milestone 10 runs.
Steps 2 to 6 build on each other in `schema.rs`, `sync/mod.rs`, `app.rs` and `main.slint`.
Step 4 starts only after step 3a and after open questions 1 and 2 have answers.
Step 3a needs step 1 only.

## Delivery

Each step is one commit on the branch `freshrss`.
Each passes `cargo test --workspace` and clippy with no warning for r2s2.
Steps 2 and 6 also run `cargo build --release -p r2s2`.
The branch merges after step 7, because steps 2 and 3 leave the move for step 4.
Each step moves the rules that it makes true from Planned to Behavior, and replaces the Behavior lines that they name.
A rule that a step makes only in part stays in Planned until the last part.
No step runs `cargo fmt`.
Owner checks run the app with `HOME=<folder>`, not on the owner's data.

### Step 1: `feat(slint): Export the Local feeds as an OPML file`

- Files: `feed/opml.rs`, `app.rs`, `actions.rs`, `main.slint`, a small message dialog.
- Spec move: Export OPML and its failure, and the entity decoding of Import OPML.
- Owner check: the file dialog; import the file into FreshRSS.

### Step 2: `feat(slint): Sign in to a FreshRSS account`

- Files: `db/schema.rs`, `db/queries.rs`, `model/mod.rs`, `freshrss/api.rs`, `freshrss/account.rs`, `sync/mod.rs` (skip FreshRSS feeds), the two dialogs, `main.slint`, `feed_list.slint`, `actions.rs`, `app.rs`.
- The app gets an empty "FreshRSS" source with a working Remove Source.
- Seed data: none. The window tests insert an account in the in-memory store.
- Spec move: token and database, the dialogs, the source header, the disabled actions, Add Feed and Import OPML, "Local stays".
  The redirect rule names the message block, so it moves in step 5.
  The user name and password refusal moves here.
- Owner check: dialog growth, both themes; a real sign-in; a wrong password.

### Step 3: `feat(core): Sync feeds, articles and marks with FreshRSS`

- Files: `freshrss/api.rs`, `freshrss/sync.rs`, `sync/mod.rs`, `db/queries.rs`, `app.rs`.
- Seed data: a fake server answer set in the `freshrss` tests, also used by the window tests.
- Spec move: the sync rules, the marks rules, the Starred list, the icons, the refresh rules.
  That covers "A feed list that fails or is incomplete", "Uncategorized" and no second fetch of a stored article.
  The empty list rule names the message block, so it moves in step 5.
  The title rule and the hidden feed rule move too.
- A server feed whose URL is in Local does not show yet.
  A feed whose URL changed to a Local URL keeps its old URL.
- Owner check: sync against the server with test feeds; a mark in each direction; offline and back.

### Step 3a: `build(deploy): Compare the article links of R2S2 and FreshRSS`

The move rests on equal link text, so this runs on the owner's real feeds before step 4 is built.

- Files: `deploy/freshrss/compare-links.sh`, `check.sh`, `fake-api.py`, `README.md`.
- The owner quits R2S2, and copies its data folder into a test folder.
  The copy follows links, so the test folder holds no way to the real data.
- The owner runs the branch build with `HOME=<test folder>` only, and lets it fetch.
  The copy holds the Local feeds and articles.
- The owner exports the Local feeds there (step 1), and imports the file into FreshRSS.
- The owner then runs the script with the database of that test folder.
  It refuses the database of the real app, also as the results file.
  It signs in as `probe.sh` does.
- It prints no URL and no title: for each feed a number, and counts.
  The counts are Local links, exact matches, and near misses by kind: scheme, trailing slash, query, relative link, other.
  It also counts the Local feeds with no server feed of the same URL.
  For each matched feed, it counts the links that two or more articles share, the articles with no link,
  and the Local articles whose link no server article has.
  A near miss is a link that the server does not have, for an article whose publish time the server has in that feed.
- The owner marks one article read in the web page, and the script checks that the read stream holds one.
- The result goes to a file of its own, `deploy/freshrss/link-facts.md`, because `probe.sh` overwrites `api-facts.md`.
- A difference from this plan, a near miss included, goes back to planning before step 4.

### Step 4: `feat(core): Move Local feeds that FreshRSS has to FreshRSS`

- Files: `freshrss/sync.rs`, `db/queries.rs`, `app.rs`.
- Spec move: "A feed URL is in one source only" and the move rules, the exact URL text included.
  That covers the unique-link match, the older articles and the old URL that stays.
- Waits for step 3a, and for the answers to open questions 1 and 2.
  With option A of question 1, the specification agent first removes the guid from the match rule.
- Owner check: on a test home folder, export, import, connect, and look at one moved feed.

### Step 5: `feat(slint): Show FreshRSS errors below the sidebar list`

- Files: `sync/mod.rs`, `types.slint`, `feed_list.slint`, `main.slint`, `app.rs`, `ui_state.rs`.
- Spec move: the message block rules, the redirect rule and the empty list rule.
- Owner check: Tailscale off; a changed API password; light and dark.

### Step 6: `feat(slint): Send pending marks before Remove Source`

- Files: `freshrss/account.rs`, `remove_account_dialog.slint`, `app.rs`, `actions.rs`, `main.slint`.
- Spec move: "Remove Source".
- Owner check: with Tailscale off, mark articles, remove the source, and read the dialog.

### Step 7: `docs: Describe the FreshRSS source`

For the documentation agent.

- `README.md`: the features, the connection to FreshRSS, "Network use", the token in the database, the database copy before the first use.
  It says that a feed set to "hidden" on the server leaves R2S2, with its starred articles.
- `docs/known-gaps.md`: the field borders, large text, the screen reader, the limits under Risks.
  The "Add Feed" gap about a second source goes.
- The milestone table status is set when the milestone lands.

## Risks

- **Size.**
  This is the largest milestone so far: a client, a migration, a sync, three dialogs and a new header look.
  The rules drive it.
  The two costly rules are the move with its matching (step 4) and the send before Remove Source (step 6).
  Without them the owner loses history at the start, or marks at the end.
  The plan keeps each in its own step, so the owner can stop before either.
- **FreshRSS facts.**
  The client rests on `api-facts.md`, from one server with small probe feeds.
  The rest comes from the source of that version.
  No probed list had more than 44 ids, and paging ran with pages of 7 ids.
- **Link text.**
  R2S2 reads a link with `feed-rs`, and FreshRSS with its own parser.
  A difference leaves both copies, and the star stays in R2S2.
  Step 3a measures it on the real feeds.
- **Bodies.**
  A new FreshRSS article can show enclosures that the Local fetch does not show.
- **A cheaper move.**
  With no move, step 4 and its matching go, and so do step 3a and questions 1 and 2.
  The owner then removes each Local feed by hand, and loses its stars and read history.
- **The move cannot be undone.**
  A bad match mixes two articles.
  The database copy is the only way back.
- **URL text.**
  The match is exact.
  A feed that FreshRSS rewrites stays in Local, and shows twice.
  The owner then removes the Local one, and loses its articles, the starred ones too.
  This happens to each feed with a permanent redirect (open question 2).
- **Old `&amp;` URLs** from an earlier import stay as they are, and such a feed can fail on the server.
- **After the last unsubscribe** on the server, each sync fails until the owner uses Remove Source.
- **"Uncategorized" is found by its name.**
  A server that renames or translates it gives a folder of that name (not checked: the probe skipped another language).
- **Equal links.**
  Some feeds give each article the same link.
  The server gives no guid, so both copies of such an article stay (open question 1).
- **Older articles of moving feeds** can make the first sync large.
- **A changed URL onto a Local URL** shows the feed twice until the user removes the Local one.
- **Rule 1 of the feed match reads the title.**
  A feed that changes its URL and its title between two syncs, while another feed takes its old URL, loses its stored articles to that feed.
  A feed that changes its URL and its title, and takes the stored URL of a feed that rule 1 does not match, gets that feed's articles.
  Its own stored articles are deleted, as when B is unsubscribed while A moves to the URL of B and is renamed.
  A renumbered list can give articles to the wrong feed, when two feeds have the same title.
- **Dialog growth** in Slint is not checked.
- **No feeds at all:** the "No feeds yet" text can overlap two headers in a short window, more so with the block below the list.
- **A long mark session** during a send can use the 10 seconds, and the marks that are left are lost.
- **Old read ids.**
  Read articles that `ot` selects, with a publish date older than 30 days, are asked for once after each start of the app.
  When `ot` excludes nothing, the first sync asks for every old read article.
- **Dialogs are separate windows**, and the main window stays usable behind them.
  On macOS the menu bar shows the app menu only while a dialog has focus.
- **Not checked on Linux.**

## Decisions of the owner

The spec holds these rules (`93a0c21`, `0fd7772`, `811a4bd`, `2cfb5d2`, and the commit "docs(spec): State the FreshRSS title characters and hidden feeds").

- "Uncategorized" feeds show in "Unfiled".
- An empty feed list while the app has FreshRSS feeds is a failed sync.
- Redirects are followed on the same host only, another port included, and never from `https` to `http`.
- A stored article is not fetched again.
- A Local feed moves only on the exact URL, and only for a server feed that the app does not have yet.
- No stored URL changes for an entity.
- A match takes the link only when it is unique on both sides, and else the guid.
  The server gives no guid (open question 1).
- A server URL that changes to a Local URL leaves both feeds, and the FreshRSS feed keeps its old URL.
- No sync moves a Local feed from the time the Remove Source confirmation opens until the dialog closes or the send ends.
- Import OPML decodes XML entities.
- A server address with a user name or a password is refused.
- The older server articles that a move gets are kept.
- The app maps `＆`, `＜` and `＞` in titles of articles and feeds back to `&`, `<` and `>`.
- R2S2 follows the server: a feed set to "hidden" leaves R2S2, with its articles, the starred ones too.
  The documents say it.

## Open questions

### 1. The match of a moved feed with no guid

The spec matches by a unique link, "and else by the guid".
The FreshRSS API sends no guid, so the second part cannot be built.
The first part needs the same link text in R2S2 and in FreshRSS, and nothing checked that.
This blocks step 4.

- **A. Match by the unique link only.**
  An article with a shared link, or with none, stays unmatched.
  It shows beside the server copy, and its star stays in R2S2.
  A unique link gives no wrong merge.
  Cost: one spec line, and duplicates where a link is shared or differs.
- **B. Match the rest by title and publish time, unique on both sides.**
  Cost: a new rule, more tests, and a wrong merge is possible.
  The server changes some title characters, so the app must map them back to compare.

Recommendation: A, and read the result of step 3a before the build of step 4.

### 2. A feed that the server gets through a permanent redirect

FreshRSS stores the new URL, and Local keeps the old one.
The exact URL match then fails: the feed stays in Local, and shows twice.
This blocks step 4.
The answer is needed before step 4 reaches real data:
a move happens only for a server feed that the app does not have yet, so a later rule cannot move such a feed.

- **A. Keep the exact match.**
  The owner removes the Local copy with Remove Feed.
  That deletes its articles, the starred ones too, and no star or read state reaches the server.
  Cost: nothing to build.
- **B. A Local fetch stores the new URL after a permanent redirect.**
  The export and the match then agree.
  Cost: a new rule for every Local feed, a change of stored URLs, and a case for two feeds that end at one URL.
- **C. Also match a URL that differs only by `https` or `www`.**
  Cost: a new rule that covers these two redirects only, and can match two different feeds.

Recommendation: A, when the owner has few stars in such feeds.
Step 3a shows how many Local feeds have no server feed with their URL.
The owner checks the stars of those feeds in the real app.
