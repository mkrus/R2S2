# Milestone 11: FreshRSS source

Spec: `docs/spec/freshrss.md` and `docs/spec/main-window.md`, every **Not built** rule under "Planned" (`165f916`, `83a9f60`, `93a0c21`, `0fd7772`, `811a4bd`, `2cfb5d2`).
Design: [design B](../../design/freshrss/README.md#design-b-a-block-under-the-header) (`818732d`).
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
- The message block under the source header.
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

Not checked, and settled by milestone 10 step 3 (`deploy/freshrss/api-facts.md`):
each FreshRSS behavior that the client uses.
Step 2 starts by reading that file.
A fact that differs from this plan goes back to planning.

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
   An accepted batch clears a flag only while the article still has the sent value.
2. Read the whole feed list.
   An empty list while the source has feeds fails the sync.
3. Read the id lists: all unread, all starred, and read ids of the last 30 days.
   For each feed that moves (step 4), also read all the ids of that feed, with no time limit.
4. Read the contents of the ids that the database does not hold.
   A read article with a publish time older than 30 days is dropped.
   An article of a moving feed is never dropped, so it can match, and it shows in the feed.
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
  1. the same URL and the same `remote_id`;
  2. the same `remote_id` and the same title, when its stored URL is not in the list,
     and the stored feed that has the listed URL has a `remote_id` that is not in the list;
  3. the same URL;
  4. the same `remote_id`.
- Rule 2 covers a dropped feed whose URL another feed takes.
  The feed that changed keeps its articles, and the dropped one goes.
  A URL change keeps the title, and a renumbered list does not give the same title to the same `remote_id`.
  The listed title is compared after `title_to_plain_text`, as it is stored.
- Each match writes the listed title, URL and `remote_id`, except a URL that is in Local.
- The write deletes the unlisted feeds before it writes a URL, because `url` is unique.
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
- Titles go through `title_to_plain_text`, and bodies through `html_to_display_text`.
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
Refresh Feed forces the attempt.

### Move of Local feeds (step 4)

Inside the same transaction.
A feed moves only when step 3 of this sync read all its ids.
Only a new server feed moves a Local feed.
A Local feed that the user adds during the sync waits for the next one.

- The two URLs must be exactly the same text.
  No stored URL changes, in the move or in `migrate_v5`.
- The Local feed changes its source, folder, `remote_id` and title.
  It keeps its id, its articles and its icon.
- Matching is one to one.
  It matches by the link when the link is unique in the feed on both sides, and else by the guid.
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
- The block is a part of the source header row, under its 32 pixel line, and not a model item.
  So selection, key steps and drags cannot reach it.
  The click area, the selection shape and the tooltip stay on the first 32 pixels.
  This is cheaper than the new row kind that the design page expects.
- `row-at` and the drop mark stay as they are.
  Drop targets are Local rows, above the block.
  A test proves it.
- The button uses a std `Button`, inside the key scope, with the header button rules.
- The header row gets the label "FreshRSS" and the full sentence in its description.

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
  The plan needs `edit-tag` twice to do no harm, and milestone 10 step 3 checks it.
  It also checks a batch with an unknown id.
  When such a batch fails, a purged article could hold back other marks, and step 3 goes back to planning.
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
| A moved feed keeps its articles; match by a unique link, else by guid; marks are pending; unmatched stay with no mark; a later match | `sync.rs` | core | 4 |
| Equal links, a new server article with a new guid, and a purged stored article with that link: the new article stays separate and unread | `sync.rs` | core | 4 |
| A later match takes only `move_unmatched` articles | `sync.rs` | core | 4 |
| A starred Local article older than 30 days matches a read server article, and gets its star; the other older articles of the feed stay | `sync.rs` | core | 4 |
| A `remote_id` match stores the changed URL | `sync.rs` | core | 3 |
| A feed rename on the server arrives at the next sync, and shows in the sidebar and the article rows | `sync.rs`, `app.rs` | core, app | 3 |
| A dropped feed and a second feed that takes its URL, with its title unchanged: the second keeps its articles, and the dropped one goes | `sync.rs` | core | 3 |
| A renumbered list with the same URLs keeps each feed's articles | `sync.rs` | core | 3 |
| A renumbered list that also drops a feed: the listed `remote_id` has another title, so the URL match keeps the articles with their feed | `sync.rs` | core | 3 |
| A changed URL that is a Local URL: the old URL stays, also after a second sync, both feeds keep their articles, and the new URL arrives when the Local feed goes | `sync.rs` | core | 3, 4 |
| Two feeds that swap URLs write with no unique error | `sync.rs` | core | 3 |
| A Local feed added during a sync moves at the next sync | `sync.rs` | core | 4 |
| A URL that differs by scheme, case or a trailing slash does not match, and nothing is lost | `sync.rs` | core | 4 |
| A selection and an open article survive the move | `app.rs` | app | 4 |
| Block: each cause with heading, sentence and full sentence, the empty list too; it goes after a success; it shows while collapsed; a certificate, a refused redirect and a not-FreshRSS answer map as the table says | `ui_test.rs` | window | 5 |
| Selection, key steps, Next Unread and drags skip the block; a click on it selects nothing and keeps the focused pane | `ui_test.rs` | window | 5 |
| A Local drop and its mark land on the same rows with the block shown, also after a scroll to the end | `ui_test.rs` | window | 5 |
| The last row and the selected row can be scrolled into view with the block | `ui_test.rs` | window | 5 |
| Button: Tab order, Enter, Space, Return without Open in Browser, keys while focused, hidden sidebar, focus back when it goes | `ui_test.rs` | window | 5 |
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
| Verify step N (gate, owner checks listed) | `verify` | `sN` |
| Report step N | `report` | `sN` |
| Build step 7 (documentation agent) | `build` | `s7` |
| Report step 7 | `report` | `s7` |

The review loop creates its own review task, with `metadata.stage` `review`.
The coordinator then sets that task's `metadata.step` with one `TaskUpdate`.

Parallel strands: step 1 only.
It needs no server, and can run while milestone 10 runs.
Steps 2 to 6 build on each other in `schema.rs`, `sync/mod.rs`, `app.rs` and `main.slint`.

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
- A server feed whose URL is in Local does not show yet.
  A feed whose URL changed to a Local URL keeps its old URL.
- Owner check: sync against the server with test feeds; a mark in each direction; offline and back.

### Step 4: `feat(core): Move Local feeds that FreshRSS has to FreshRSS`

- Files: `freshrss/sync.rs`, `db/queries.rs`, `app.rs`.
- Spec move: "A feed URL is in one source only" and the move rules, the exact URL text included.
  That covers the unique-link match, the older articles and the old URL that stays.
- Owner check: on a test home folder, export, import, connect, and look at one moved feed.

### Step 5: `feat(slint): Show FreshRSS errors under the source header`

- Files: `sync/mod.rs`, `types.slint`, `feed_list.slint`, `app.rs`.
- Spec move: the message block rules, the redirect rule and the empty list rule.
- Owner check: Tailscale off; a changed API password; light and dark.

### Step 6: `feat(slint): Send pending marks before Remove Source`

- Files: `freshrss/account.rs`, `remove_account_dialog.slint`, `app.rs`, `actions.rs`, `main.slint`.
- Spec move: "Remove Source".
- Owner check: with Tailscale off, mark articles, remove the source, and read the dialog.

### Step 7: `docs: Describe the FreshRSS source`

For the documentation agent.

- `README.md`: the features, the connection to FreshRSS, "Network use", the token in the database, the database copy before the first use.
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
  The whole client rests on milestone 10 step 3.
- **The move cannot be undone.**
  A bad match mixes two articles.
  The database copy is the only way back.
- **URL text.**
  The match is exact.
  A feed that FreshRSS rewrites stays in Local, and shows twice.
  The owner then removes the Local one.
  Milestone 10 step 3 says how often this can happen.
- **Old `&amp;` URLs** from an earlier import stay as they are, and such a feed can fail on the server.
- **After the last unsubscribe** on the server, each sync fails until the owner uses Remove Source.
- **"Uncategorized" is found by its name.**
  A server that renames or translates it gives a folder of that name (not checked).
- **Equal links.**
  Some feeds give each article the same link, so only the guid can match them.
  When the two guids differ, both copies stay.
- **Older articles of moving feeds** can make the first sync large.
- **A changed URL onto a Local URL** shows the feed twice until the user removes the Local one.
- **Two swapped URLs** on the server keep the stored articles with the URL, not with the server feed.
- **Rule 2 of the feed match reads the title.**
  A renumbered list with a dropped feed can still give articles to the wrong feed, when the two feeds have the same title.
  A feed that takes a dropped feed's URL and gets a new title between two syncs loses its stored articles.
  The URL match then keeps those of the dropped feed.
- **Dialog growth** in Slint is not checked.
- **Rows of two heights** in the Slint `ListView` are not checked: scroll size, `ensure-row-visible`, and the button when its row scrolls out of view.
  A row out of view can lose its button from the Tab order.
- **No feeds at all:** the "No feeds yet" text can overlap two headers and a block in a short window.
- **A long mark session** during a send can use the 10 seconds, and the marks that are left are lost.
- **Old read ids.**
  Read articles that the server fetched in the last 30 days, with an older publish date, are asked for at each sync.
- **The message can be out of view** below a long Local list.
- **Dialogs are separate windows**, and the main window stays usable behind them.
  On macOS the menu bar shows the app menu only while a dialog has focus.
- **Not checked on Linux.**

## Decisions of the owner

The spec holds these rules (`93a0c21`, `0fd7772`, `811a4bd`, `2cfb5d2`).

- "Uncategorized" feeds show in "Unfiled".
- An empty feed list while the app has FreshRSS feeds is a failed sync.
- Redirects are followed on the same host only, another port included, and never from `https` to `http`.
- A stored article is not fetched again.
- A Local feed moves only on the exact URL, and only for a server feed that the app does not have yet.
- No stored URL changes for an entity.
- A match takes the link only when it is unique on both sides, and else the guid.
- A server URL that changes to a Local URL leaves both feeds, and the FreshRSS feed keeps its old URL.
- No sync moves a Local feed from the time the Remove Source confirmation opens until the dialog closes or the send ends.
- Import OPML decodes XML entities.
- A server address with a user name or a password is refused.
- The older server articles that a move gets are kept.

## Open questions

None.
