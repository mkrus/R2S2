# FreshRSS source

A source that syncs with a FreshRSS server: its login, its sync and its marks.
Code: `crates/r2s2-core` and `crates/r2s2-slint`.

## Behavior

The app has no FreshRSS source.

## Planned

The menu items, the dialog, the source header, the disabled actions and Remove Source are in [main-window.md](main-window.md#planned).
The server of the owner is in [freshrss-server.md](freshrss-server.md).

### Client and login

- **Not built** The app talks to FreshRSS over the Google Reader API.
- **Not built** The app follows a redirect from the server address only to the same host, and never from `https` to `http`.
  The same host on another port counts as the same host.
  Every other redirect fails.
  A refused redirect counts as an answer that is not from FreshRSS.
  The dialogs and the message block show the [main-window.md](main-window.md#planned) texts for no FreshRSS API.
- **Not built** The app keeps the sign-in token in its SQLite database.
  It does not store the API password.
  This changes the [main-window.md](main-window.md#database) Database lines "The database has schema version 4." and "When the app opens a database with an older version, it updates the database step by step to version 4."
  A source can then also be a FreshRSS source.
  The step to version 3 does not change, so its line "After it, `sources` has only the columns `id`, `kind`, `name` and `expanded`, and `kind` can only be `local`." stays true for that step.

### Feeds and sources

- **Not built** The Local source stays.
- **Not built** A feed URL is in one source only.
  A feed that goes to FreshRSS leaves the Local source.
- **Not built** When a FreshRSS sync finds a server feed that the app does not have yet, and its URL is in the Local source,
  that Local feed becomes the FreshRSS feed.
  It keeps its articles.
  The two URLs must be exactly the same text.
- **Not built** For such a feed, the app matches each Local article with a server article.
  It matches by the link when the link is unique in the feed, on both sides, and else by the guid.
  A matched pair is one article.
  The app keeps the Local article, and it takes the identity of the server article.
- **Not built** For each matched article, the app sends a read mark when the Local article is read, and a star when it is starred.
  Each of these marks is pending from the moment of the move.
- **Not built** A later FreshRSS sync can bring a server article that matches an unmatched Local article of a moved feed.
  The two then become one article, as above.
  The app sends a read mark when the Local article is read, and a star when it is starred, each pending from that moment.
- **Not built** For a moved feed, the match also covers server articles older than 30 days.
  So a starred Local article gets its star on the server, however old it is.
  The app keeps the older server articles that it gets for this match, so they show in the feed.
  This is an exception to the rule below on the read articles of the last 30 days.
- **Not built** The URL of a FreshRSS feed can change on the server to the exact URL of a Local feed.
  The app then keeps the old URL for the FreshRSS feed while the Local feed has the new one.
  The Local feed stays, and no sync merges the two, so the user sees the feed twice.
- **Not built** The user manages the feeds and folders of the FreshRSS source in the FreshRSS web page.
  A FreshRSS sync brings those changes to the app.
  The app does not add, remove or move feeds on the server, and does not rename folders there.
  So a FreshRSS sync writes the folder of a FreshRSS feed, and the folders of that source do not come from an OPML import.
  This changes the [main-window.md](main-window.md#sidebar) Sidebar lines "The sync does not write a feed's folder, so a sync keeps the move, and so does a restart." and "Folders still come only from OPML import, and the app has no New Folder action."
- **Not built** A feed that is unsubscribed on the server is deleted from the app at the next FreshRSS sync, as Remove Feed does.
  Its starred articles go too, with no confirmation.
- **Not built** A feed list that fails or is incomplete deletes no feed.
- **Not built** An empty feed list while the app has FreshRSS feeds counts as a failed FreshRSS sync.
  It deletes nothing, and the message block shows a server error.
  This limits the rule above that starts "A feed that is unsubscribed on the server is deleted from the app".
- **Not built** A feed with the visibility "hidden" on the server leaves the app at the next FreshRSS sync, as an unsubscribed feed does.
  Its articles go too, the starred ones included.
  When every feed is hidden, the rule above on an empty feed list holds.
- **Not built** The feeds of the server category "Uncategorized" show in "Unfiled" of the FreshRSS source.

### Feed icons

These rules change some [main-window.md](main-window.md#feed-icons) Feed icons lines for FreshRSS feeds.
The other lines of that section hold for them.

- **Not built** The icons of FreshRSS feeds come from their sites, as for Local feeds.
- **Not built** The site link of a FreshRSS feed comes from the feed list of the server.
  A usable `http` or `https` link there is stored as `site_url`, and otherwise the stored `site_url` stays.
  With no stored site link, the home page is the origin of the feed URL.
  This changes the lines "After a fresh download (200), it uses the `site_url` as stored after that 200, and the parsed feed image." and "After \"not modified\" (304), it uses the stored site link, or the origin of the feed URL when there is none."
- **Not built** A FreshRSS feed has no feed image candidate.
  This changes the line "They are the declared `apple-touch-icon` links, the declared `rel=icon` links, `/favicon.ico`, and the image of the feed."
- **Not built** A FreshRSS feed with no attempt time gets an icon attempt at the next FreshRSS sync.
  The next attempt is at the first FreshRSS sync 7 days or more after the last one.
  Refresh Feed on the feed tries again at once.
  The attempt follows a FreshRSS sync that succeeds.
  After a failed one, there is no attempt and no attempt time.
  This changes the lines "The icon attempt for a feed follows that feed's article fetch in the same sync, and does not block the article sync." and "Both hold for Refresh Feed too, so the next sync tries again."
  It also changes the line "Refresh All, the refresh at start and the 15-minute refresh keep the 7-day wait.", which then also covers the sync after Add Account and after "Enter API Password…".

### Sync

- **Not built** A FreshRSS sync sends the pending marks to the server, and reads the feeds and articles from it.
  The server fetches the feeds from their sites.
- **Not built** A FreshRSS sync runs at each of these times:
  - at the start of the app;
  - right after Add Account;
  - right after a successful "Enter API Password…";
  - on the 15-minute timer of the sync loop;
  - on Refresh All;
  - on Refresh Feed for a FreshRSS feed.

  The fetch of a Local feed after Add Feed is not a FreshRSS sync.
  This changes the [main-window.md](main-window.md#refresh) Refresh line "The sync loop refreshes every feed at start and every 15 minutes.", for FreshRSS feeds.
- **Not built** Every FreshRSS sync, from each time above, is a run of the sync loop, with the sync state "running".
  This changes the [main-window.md](main-window.md#sync-status) Sync status lines "A sync is each fetch run of the sync loop." and "The runs are the first refresh at start, the timed refresh, Refresh All, Refresh Feed, and the fetch of a newly added feed (`SyncCommand::AddFeed`)."
- **Not built** A FreshRSS sync brings all unread articles, all starred articles, and the read articles published in the last 30 days.
- **Not built** The app keeps its copy of an article that the server purges.
- **Not built** A FreshRSS sync does not fetch again an article that the app already stores.
  So a later change of its title or content on the server does not reach the app.
  The read state and starred state rules hold for it.
- **Not built** In the titles of FreshRSS articles and feeds, the app shows `＆`, `＜` and `＞` as `&`, `<` and `>`.
  The other characters that the server replaces stay as the server sends them.
- **Not built** After a FreshRSS sync, each stored FreshRSS article with a server copy has the read state and the starred state of the server.
  This holds for every such article, also one older than the 30 days.
  An article with a pending mark keeps the state of the mark.
  This changes the [main-window.md](main-window.md#saving-a-fetch) Saving a fetch lines "A sync keeps `is_read` and `is_starred` of an article that it updates." and "A new article is unread and unstarred.", for FreshRSS articles.

### Marks

- **Not built** The app sends read, unread, starred and unstarred changes of FreshRSS articles to the server.
- **Not built** A mark is pending from the click or key of the user until the server accepts it.
  A pending mark wins over the state on the server.
- **Not built** A pending mark goes out with the next FreshRSS sync, not at once.
  When it cannot be sent, such as while the server is unreachable, it stays pending, and a later FreshRSS sync tries again.
- **Not built** All pending marks survive a restart of the app.
- **Not built** An article with no server copy gets no mark, and keeps its read state and starred state in the app only.
  That covers a moved Local article with no match, which stays and may show beside the server copy.
  A pending mark for an article that the server has purged is dropped.
