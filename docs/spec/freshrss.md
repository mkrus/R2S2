# FreshRSS source

A source that syncs with a FreshRSS server: its login, its sync and its marks.
Code: `crates/r2s2-core` and `crates/r2s2-slint`.

## Behavior

The app has at most one FreshRSS account, which adds a FreshRSS source.
The menu items, the dialogs, the source header and the disabled actions are in [main-window.md](main-window.md#add-freshrss-account-dialog).

- The app talks to FreshRSS over the Google Reader API.
- The app follows a redirect from the server address only to the same host, and never from `https` to `http`.
  The same host on another port counts as the same host.
  Every other redirect fails, also one to an address with a user name or password.
  A refused redirect counts as an answer that is not from FreshRSS.
  The [dialogs](main-window.md#add-freshrss-account-dialog) and the [message block](main-window.md#message-block) show their text for no FreshRSS API.
- The app keeps the sign-in token in its SQLite database.
  It does not store the API password.
- The Local source stays.

### Feeds and sources

- A feed URL is in one source only.
  A feed that goes to FreshRSS leaves the Local source.
- A server feed whose URL is in the Local source does not show in the FreshRSS source, unless the Local feed
  [moves](#moved-local-feeds) to it.
- Some server feeds are not stored and do not show.
  This holds for a server feed that the app does not have yet, when one of these is true:
  - it has no article on the server, and its URL matches a Local feed by rule 1 or 2 of the [URL rules](main-window.md#refresh);
  - it has no article on the server, and its title is the title of a Local feed;
  - it is one feed with a Local feed by the [move rules](#moved-local-feeds), and that Local feed cannot move yet.

  Every other server feed with articles shows, unless its URL is the same text as a Local URL.
  A Local feed that the user adds during a sync can hide a matched server feed with articles until the next sync.
- In the compare of a Local title with a server title, each of these wide forms counts as its plain character, in both titles:

  | Wide form | `＆` | `＜` | `＞` | `’` | `＂` | `＾` | `？` | `＼` | `／` | `，` | `；` |
  |---|---|---|---|---|---|---|---|---|---|---|---|
  | Plain character | `&` | `<` | `>` | `'` | `"` | `^` | `?` | `\` | `/` | `,` | `;` |

  A feed with no title matches no title.
- The URL of a FreshRSS feed can change on the server to the exact URL of a Local feed.
  The app then keeps the old URL for the FreshRSS feed while the Local feed has the new one.
  The Local feed stays, and no sync merges the two, so the user sees the feed twice.
  Another FreshRSS feed whose new URL is that old URL keeps its own old URL too.
  A new server feed with that old URL does not show while the Local feed has the new one.
- A FreshRSS sync tells which stored feed a server feed is by these rules, in this order:
  1. the same server id and the same title;
  2. the same URL;
  3. the same server id.
- So a feed keeps its articles when it changes its URL or its name on the server.
  With its name unchanged, it also keeps them when another feed takes its old URL, or when two feeds swap their URLs.
  A server that numbers its feeds anew changes no URL, so each feed keeps its articles by its URL.
  That does not hold for two feeds with the same name.
- A feed that changes both its URL and its name between two syncs keeps its articles by its server id.
  That does not hold in two cases, because the URL match comes first:
  - Another feed with a new name or a new server id takes its old URL.
    That feed gets its articles.
  - Its new URL is the old URL of a feed that the server dropped, or that changed its own URL and name.
    It gets the articles of that feed, and its own stored articles are deleted.
- The user manages the feeds and folders of the FreshRSS source in the FreshRSS web page.
  A FreshRSS sync brings those changes to the app.
  The app does not add, remove or move feeds on the server, and does not rename folders there.
  So a FreshRSS sync writes the folder of a FreshRSS feed, and the folders of that source do not come from an OPML import.
- A feed that is unsubscribed on the server is deleted from the app at the next FreshRSS sync, as Remove Feed does.
  Its starred articles go too, with no confirmation.
- A feed list that fails or is incomplete deletes no feed.
- A feed set to "Show in its feed" on the server syncs as the other feeds do, though the server's reading list leaves it out.
- A feed with the visibility "hidden" on the server leaves the app at the next FreshRSS sync, as an unsubscribed feed does.
  Its articles go too, the starred ones included.
  When every feed is hidden, the sync fails as for any empty feed list.
- An empty feed list while the app has FreshRSS feeds fails the sync, and deletes nothing.
  The [message block](main-window.md#message-block) then shows a server error.
- The feeds of the server category "Uncategorized" show in "Unfiled" of the FreshRSS source.

### Moved Local feeds

A FreshRSS sync can find a server feed that the app does not have yet.
When it is one feed with a Local feed, that Local feed moves, and becomes the FreshRSS feed.

- A Local feed and a server feed are one feed by these rules, in this order:
  1. the URLs match by rule 1 of the [URL rules](main-window.md#refresh);
  2. the URLs match by rule 2 of those rules;
  3. the title is the same, and at least one article link is the same, one that is unique in the feed on both sides.

  Rule 3 and its uniqueness check use all articles that the server has for the feed, of any age.
- A move compares a Local title with a server title by the [title compare rule](#feeds-and-sources).
- The app runs each of the three rules over all feeds before it runs the next one.
  - A Local feed moves only when a rule finds exactly one Local feed and exactly one server feed for each other.
  - A server feed with no article counts as a candidate.
  - A server feed that the app already has also counts as a candidate, and can block a move.
  - A Local feed moves only to a server feed that the app does not have yet.
  - When a rule finds more than one candidate, none of those feeds moves.
  - Each feed that a rule finds, moved or not, takes no part in a later rule.
  - A server feed with articles that does not move shows, unless its URL is the same text as a Local URL.
- A Local feed moves only when the server has at least one article for its server feed.
  With none, it stays in the Local source and keeps fetching, and a later sync can move it.
- A server feed with articles can match a Local feed by its title only.
  With no unique article link in common, it is another feed and shows.
- A moved feed keeps its articles and its icon.
  It takes the URL, the title and the folder of the server feed.
  A Local folder that the move empties stays.
- A sync moves no Local feed in these cases, and a later sync can move it:
  - a [Remove Source](main-window.md#remove-source) confirmation or send is open;
  - a Local feed was added or removed, or got another URL or title, while the sync ran.
- A selection of the moved feed stays on it.
  A [Remove Feed](main-window.md#actions) confirmation that is open while its feed moves stays open.
  When the user presses Remove, it closes and removes nothing.

For a moved feed, the app matches each Local article with a server article.

- It matches only by a link that is unique in the feed, on both sides.
  A matched pair is one article.
  The app keeps the Local article, and it takes the identity of the server article.
- For each matched article, the app sends a read mark when the Local article is read, and a star when it is starred.
  Each of these marks is pending from the moment of the move.
- A moved Local article with no match gets no mark, and stays, and may show beside the server copy.
- A later FreshRSS sync can bring a server article that matches an unmatched Local article of a moved feed.
  The two then become one article, as above.
  The app sends a read mark when the Local article is read, and a star when it is starred, each pending from that moment.
- The match also covers server articles older than 30 days.
  So a starred Local article gets its star on the server, however old it is.
  The app keeps the older server articles that it gets for this match, so they show in the feed.

### Feed icons

The [main-window.md](main-window.md#feed-icons) Feed icons lines hold for FreshRSS feeds, except where these rules differ.

- The icons of FreshRSS feeds come from their sites, as for Local feeds.
- The site link of a FreshRSS feed comes from the feed list of the server.
  A usable `http` or `https` link there is stored as `site_url`, and otherwise the stored `site_url` stays.
  With no stored site link, the home page is the origin of the feed URL.
- A FreshRSS feed has no feed image candidate.
- A FreshRSS feed with no attempt time gets an icon attempt at the next FreshRSS sync.
  The next attempt is at the first FreshRSS sync 7 days or more after the last one.
  Refresh Feed on the feed tries again at once.
  The attempt follows a FreshRSS sync that succeeds.
  After a failed one, there is no attempt and no attempt time.

### Sync

- A FreshRSS sync sends the pending marks to the server, and reads the feeds and articles from it.
  The server fetches the feeds from their sites.
- A FreshRSS sync runs at each of these times:
  - at the start of the app;
  - right after Add Account;
  - right after a successful "Enter API Password…";
  - after a [Remove Source](main-window.md#remove-source-dialog) send that stops and keeps the source, when the server took marks;
  - on the 15-minute timer of the sync loop;
  - on Refresh All;
  - on Refresh Feed for a FreshRSS feed.

  The fetch of a Local feed after Add Feed is not a FreshRSS sync.
- Every FreshRSS sync, from each time above, is a run of the sync loop, with the sync state "running".
- A FreshRSS sync brings all unread articles, all starred articles, and the read articles published in the last 30 days.
  A [moved feed](#moved-local-feeds) is an exception, and also gets older read articles.
- A FreshRSS sync writes only after the server answered each request in full.
  So a failed sync changes nothing of the feeds, folders and articles.
  The marks that the server accepted before the failure stay sent.
- The app keeps its copy of an article that the server purges.
- A FreshRSS sync does not change the title or content of an article that the app already stores.
  So a later change of them on the server does not reach the app.
  The read state and starred state rules hold for it.
- In the titles of FreshRSS articles and feeds, the app shows `＆`, `＜` and `＞` as `&`, `<` and `>`.
  The other characters that the server replaces stay as the server sends them.
- After a FreshRSS sync, each stored FreshRSS article with a server copy has the read state and the starred state of the server.
  This holds for every such article, also one older than the 30 days.
  An article with a pending mark keeps the state of the mark.

### Marks

- The app sends read, unread, starred and unstarred changes of FreshRSS articles to the server.
- A mark is pending from the click or key of the user until the server accepts it.
  A mark of a [moved feed](#moved-local-feeds) is pending from the move or the match that makes it.
  A pending mark wins over the state on the server.
- A pending mark goes out with the next FreshRSS sync, not at once.
  The [Remove Source dialog](main-window.md#remove-source-dialog) sends the pending marks at once.
  When it cannot be sent, such as while the server is unreachable, it stays pending, and a later FreshRSS sync tries again.
- All pending marks survive a restart of the app.
- An article with no server copy gets no mark, and keeps its read state and starred state in the app only.
  A pending mark for an article that the server has purged is dropped.

## Planned

The server of the owner is in [freshrss-server.md](freshrss-server.md).
