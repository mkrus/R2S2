# R2S2

R2S2 is a desktop feed reader, written in Rust with the [Slint](https://slint.dev) UI toolkit.
It fetches feeds itself, and can also sync with a [FreshRSS](#freshrss) server.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/main-window-dark.png">
  <img alt="The R2S2 window on macOS: the sidebar with the Starred row and two folders of feeds with their icons, the articles of one feed, and the open article." src="docs/screenshots/main-window-light.png">
</picture>

## Features

- Reads RSS, Atom and JSON feeds.
- Groups feeds in folders, and imports OPML files, and exports the Local feeds as one.
- Syncs the feeds, folders, articles, and read and starred marks of one FreshRSS account.
- [Moves a Local feed to FreshRSS](#local-feeds-that-are-also-on-the-server) when the server has the same feed.
  This move cannot be undone.
- Moves a Local feed to another folder, by dragging its row onto a folder, or with Move to Folder in the Edit menu and in the context menu of a feed.
- Removes a Local folder with Remove Folder, in the Edit menu and in the context menu of a folder.
  It asks first, and the feeds of the folder move to "Unfiled".
- Copies the URL of a feed with Copy Feed URL, in the Edit menu and in the context menu of a feed.
- Shows three panes: the sidebar with folders and feeds, the article list, and the article view.
- Stars the open article with the Star button in the article view, the Article menu, or S.
- Opens a context menu on a right-click of an article row.
  It has these actions, and the Article menu has the same ones for the open article:
  - Mark the article read or unread.
  - Star or unstar it.
  - Mark the articles below it as read.
  - Select its feed in the sidebar.
  - Mark all articles of its feed as read.
  - Open it in the browser.
  - Copy its URL.
- Lists the starred articles of all feeds under the Starred row at the top of the sidebar.
  An article that you unstar there keeps its row until the next filter use or sidebar selection.
- Fetches the Local feeds and syncs FreshRSS at start, every 15 minutes, and on demand.
- Shows the icon of each feed in the sidebar.
  The article list shows it while a folder, "Unfiled", a source header or the Starred row is selected, and not while one feed is.
  The app fetches each icon in the background, and keeps it with the feed.
  A feed with no icon shows a generic feed glyph.
- Shows PNG, JPEG, GIF and WebP images in the article body.
  An animated image shows its first frame.
  They download when the article opens, and stay in a cache.
  An image whose alt text holds only emoji shows as that text.
  A View item hides the images of all articles, and shows them again.
  While images are hidden, each one shows as its alt text, which links to the image unless it is already in a link.
- Keeps unread counts, and marks an article read when it opens.
- Shows only the unread articles of a folder or a source, and all the articles of a feed or the Starred row.
  A button in the header of the list, and a View item, switch it.
- Works with the keyboard as well as with the mouse.

## Build and run

You need Rust 1.96 or later.

The `[patch.crates-io]` section of `Cargo.toml` builds Slint from a local checkout.
Its three paths are on the author's machine.
Point them at your own Slint checkout before you build.
R2S2 is built and tested against that checkout, which is a Slint development branch.
The article view needs the `default-style` property of `StyledText` and the function `StyledText::from_markdown_with_images`.
Your checkout must have both.
Slint `master` and the published releases do not have them, so the build fails with them.

```sh
cargo run --release -p r2s2
```

Set `RUST_LOG=info` to see the log.

The app keeps its data in one SQLite file:

- macOS: `~/Library/Application Support/R2S2/r2s2.db`
- Other systems: `$XDG_DATA_HOME/R2S2/r2s2.db`, or `~/.local/share/R2S2/r2s2.db`

With a FreshRSS account, this file also holds the sign-in token, with no encryption.
Anyone who can read the file can use the account.
The API password is not stored.

**A FreshRSS sync can [move Local feeds](#local-feeds-that-are-also-on-the-server) to FreshRSS, and no command undoes that.**
Copy the database before you add an account.
With an account already in the database, copy it before you first start this version.

The first start of this version moves an older database to a new schema, version 5.
Copy the database before that start.
Quit the app, then copy `r2s2.db`, and also `r2s2.db-wal` when that file exists.
An older build cannot use a database that holds a FreshRSS account.

The downloaded article images are in a cache folder:

- macOS: `~/Library/Caches/R2S2/images`
- Other systems: `$XDG_CACHE_HOME/R2S2/images`, or `~/.cache/R2S2/images`

The images take 200 MB at most.
The oldest downloads go first.
The View item that hides the images keeps this folder.

### macOS app

The commands above make a plain binary.
These commands make an app bundle with a name and an icon, `R2S2.app`.
Install cargo-bundle once.
Version 0.11.0 is the one that was tested.

```sh
cargo install cargo-bundle --version 0.11.0
cargo bundle --release -p r2s2 --format osx
codesign --force --sign - target/release/bundle/osx/R2S2.app
```

Run both build commands from the workspace root.
The icon path in `crates/r2s2-slint/Cargo.toml` starts at the workspace root.
From another folder, the path does not resolve, and cargo-bundle makes a bundle with no icon and gives no error.
Without `--format osx`, cargo-bundle also makes a `.dmg` file.

The signature is ad-hoc.
The bundle is for the Macs of the one who builds it.
It has no Developer ID signature and no notarization, so a copy from a download or a chat may not open on another Mac.
Copy the bundle to `/Applications`, or to another place.
The bundle uses the same database as the plain binary.

The icon is `crates/r2s2-slint/icon/R2S2.icns`.
The three SVG drawings in that folder are its source.
To change a drawing, run `crates/r2s2-slint/icon/make-icns.sh`, and commit the new `.icns` file.
The script needs `rsvg-convert` and `iconutil`.

## FreshRSS

R2S2 syncs with a FreshRSS server over the Google Reader API.
It was built against FreshRSS 1.31.1.
The rules are in [docs/spec/freshrss.md](docs/spec/freshrss.md).

### Connect

Before you connect, read [which Local feeds move](#local-feeds-that-are-also-on-the-server), and copy the database.

1. In FreshRSS, allow API access, and set an API password in your profile.
2. In R2S2, choose File > Add FreshRSS Account….
3. Enter the server URL, the user and the API password, then press "Sign In".

The server URL is the web address of FreshRSS.
R2S2 adds the API path, and adds `https://` to an address with no scheme.
The app has one FreshRSS account at most.
It adds a "FreshRSS" source to the sidebar, next to the Local source.
File > Enter API Password… signs in again, and keeps the local data.

### Sync

- A sync runs at start, after a sign-in, every 15 minutes, and on Refresh All or on Refresh Feed of a FreshRSS feed.
- It brings all unread articles, all starred articles, and the read articles published in the last 30 days.
  For a feed that moves from Local, it also brings older read articles.
- A read, unread, star or unstar change goes to the server at the next sync, not at once.
  Until the server takes it, it stays pending, also after a restart, and it wins over the server state.
- You manage the feeds and folders of the FreshRSS source in the FreshRSS web page.
  R2S2 cannot add, remove or move them, or rename or remove their folders.
  Add Feed and Import OPML put feeds in the Local source.
- A feed that you unsubscribe on the server leaves R2S2 at the next sync, with its starred articles.
- **A feed that you set to "hidden" on the server also leaves R2S2, with its starred articles.**
  In both cases there is one exception.
  When the server then lists no feed at all, each sync fails, and R2S2 keeps its feeds.
- After a failed sync, a panel at the bottom of the sidebar names the cause, until a sync succeeds.
  For a sign-in error, the panel has an "Enter API Password…" button.
  It takes no keyboard focus, so from the keyboard use File > Enter API Password….

### Local feeds that are also on the server

File > Export OPML… writes the Local feeds to a file, which you can import in the FreshRSS web page.

**The move cannot be undone.**
Copy [the database](#build-and-run) before the first sync with your feeds on the server.
That copy is the only way back.

A FreshRSS sync moves a Local feed to the FreshRSS source when the server has the same feed.
A Local feed and a server feed are the same by these rules, in this order:

1. The URL is the same.
2. The URLs differ only in `http` or `https`, `www.`, a final slash, or the letter case of the scheme and host.
3. The title is the same, and at least one article link is the same, one that only one article of the feed has on each side.

The feed moves only when all of these are true:

- A rule finds exactly one Local feed and exactly one server feed for each other.
  In every unclear case, no Local feed moves.
- R2S2 does not store that server feed yet.
- The server has at least one article for it.
  While the site refuses the server, for example, the Local feed stays and keeps fetching.
  A later sync can move it.
- No Remove Source confirmation or send is open, and the Local feeds do not change during the sync.

A moved feed keeps its articles and its icon.
It takes the URL, the title and the folder of the server feed.
A Local folder that the move empties stays.

R2S2 matches the articles of a moved feed with the server articles, by a link that is unique on both sides.
The read state and the star of a matched article go to the server at the next sync.
An article with no match stays in R2S2, gets no mark, and may show beside the server copy.

These server feeds do not show in the FreshRSS source:

- one with the exact URL of a Local feed that stays;
- a new one with no article on the server, when its title or a near URL (rule 2) matches a Local feed;
- a new one that is the same feed as a Local feed which cannot move yet.

Every other server feed with articles shows, also beside a Local feed of the same title.
A feed that shows in the FreshRSS source takes no Local feed at a later sync.
Do not remove a Local feed whose server feed has no article, because it holds the only copy of its articles.

**A moved feed is a FreshRSS feed.**
Remove Source, an unsubscribe on the server, or "hidden" on the server deletes it from R2S2,
with its old articles, the starred ones too.
The old articles with no server copy then exist nowhere else.

#### An account that already has server feeds

A server feed that R2S2 already stores takes no Local feed.
This can be so in a database whose account was added before R2S2 moved Local feeds.
For those feeds to take Local feeds, copy the database, use Remove Source, and add the account again.

Remove Source deletes all feeds, folders and articles of the FreshRSS source from R2S2, moved feeds included.
The new sync brings back only what the server holds: unread articles, starred articles, and recent read articles.
So you lose the older read articles of the source, and the articles that the server purged.
**For a feed that already moved from Local, you also lose every article that the server does not hold.**
That includes unread and starred articles.
The stars of the articles with no server match never reached the server, so no copy of them is left.
Unsent marks are lost when their send fails.
A feed that is still Local stays, a moved feed does not go back to Local, and you enter the API password again.

### Remove the account

Remove Source on the FreshRSS source deletes its data and the login from R2S2, and nothing on the server.
That includes each feed that moved from Local, with its old articles.
It first tries to send the pending marks, for 10 seconds at most.
Cancel keeps the source.
When the send fails, the app removes the source, and the marks that were not sent are lost.

### The owner's server

`deploy/freshrss/` holds the files of the owner's FreshRSS server.
That server is reachable over Tailscale only.
Its runbook is [deploy/freshrss/README.md](deploy/freshrss/README.md).

## Network use

The app fetches each Local feed.
It does not fetch the feeds of the FreshRSS source from their sites, because the server does that.
It does fetch their icons and article images, as for Local feeds.
The site link of a FreshRSS feed comes from the server, and such a feed declares no image.

To get the icon of a feed, it also fetches the home page of the feed.
The home page is the site link of the feed.
When the feed has no site link, the home page is the root of the host of the feed URL.
The app contacts the icon URLs that the home page declares, and `/favicon.ico` at the origin of the home page.
It also contacts the image URLs that the feed declares.
A declared icon or image URL can name any host.
The app follows redirects, which can also lead to another host.
It uses no outside icon service.

While images are hidden, the app downloads no article image.
While images show, the app downloads the images of an article when you open it, at most 50 of them.
A sync does not download them.
An image that is in the cache is not downloaded again.
The host of each image learns that you opened the article.
The app fetches tracking pixels too, and shows nothing in their place.
It does not fetch an image whose alt text holds only emoji.
An image address can name any host.
The app fetches only `http` and `https` addresses, and follows redirects.
A request for an image carries no cookies and no `Referer`.
It drops the user name and password of the address.
The log can hold the query string of an image address.

A feed, a home page or an article can point the app at an address on your own network or machine.
The app fetches that address.

With an account, the app also connects to the FreshRSS server.
It sends the API password at a sign-in only, and the token with each later request.
The server gets your read and starred marks.
An `http://` address sends the password, the token and the articles with no encryption, and the dialog warns.
The app refuses a certificate that the system does not trust.
It follows a redirect of the server only to the same host, and never from `https` to `http`.
The log holds no password and no token.

## Keyboard

| Key | Action |
|---|---|
| N | Go to the next unread article |
| L | Mark all read, then go to the next row of the same kind with unread articles; the Starred row stays selected |
| O | Open the article's link in the browser |
| S | Star or unstar the open article |
| U | Mark the open article as unread, or as read |
| Return | Open the article's link in the browser, in the list and the view |
| J, K, Down, Up | Go to the next or the previous row |
| Left, Right | Move between the panes; Right from the sidebar also opens the first article when none is open |
| Control+N | Add a feed |
| Control+R | Refresh all feeds |
| Control+Alt+S | Hide or show the sidebar |
| Control+Shift+H | Hide or show the read articles |

On macOS, Control is Command.
The menus show the other shortcuts.

## Project layout

- `crates/r2s2-core`: the store, the feed fetch and parse code, the FreshRSS client, the sync loop, and the article images.
- `crates/r2s2-slint`: the app and its `.slint` files.
- `docs/spec/`: what the app does.
- `docs/known-gaps.md`: the known open problems.
  For example, the accessible names reach no assistive technology.

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
```

The tests use an in-memory store and the Slint testing backend.
They reach no real host, and they need no display.
`AGENTS.md` holds the project rules.

## License

R2S2 is under the MIT license, in `LICENSE`.
The icons in the window come from [Lucide](https://lucide.dev), under the ISC license in `crates/r2s2-slint/ui/icons/lucide/LICENSE`.
The app icon of the bundle is drawn for this project.
