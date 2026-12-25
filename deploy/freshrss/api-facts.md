# FreshRSS API facts

`probe.sh` wrote this file on 2026-12-25.

## ClientLogin

- Wrong password: status 401, type `text/plain; charset=UTF-8`, body `Unauthorized!`
- Right password: status 200, type `text/plain; charset=UTF-8`, with the fields ['Auth', 'LSID', 'SID']

## token

- status 200, type `text/html; charset=UTF-8`, 57 characters and a final newline: True

## Wrong path and plain web page

- `/api/no-such-api.php/reader/api/0/token`: status 404, type `text/html; charset=iso-8859-1`, body `<!DOCTYPE HTML PUBLIC "-//W3C//DTD HTML 4.01//EN" "http://www.w3.org/TR/html4/strict.dtd"> <html><head> <title>404 Not Found</title> </head><body> <h1>Not Found</h1> <p>The requested URL was not found`
- `/api/greader.php/reader/api/0/no-such-call`: status 401, type `text/plain; charset=UTF-8`, body `Unauthorized!`
- `/api/greader.php`: status 200, type `text/html; charset=UTF-8`, body `OK`
- `/`: status 302, type `text/html; charset=UTF-8`, location `/i/?rid=6b2eb07c6b3df`, body ``
- `/i/`: status 200, type `text/html; charset=UTF-8`, body `<!DOCTYPE html> <html lang="en" xml:lang="en" class="controller_auth theme_Origine darkMode_auto"> <head> <meta charset="UTF-8" /> <meta name="viewport" content="width=device-width, initial-scale=1.0,`
- Sign-in at `/api/no-such-api.php/accounts/ClientLogin`: status 404, type `text/html; charset=iso-8859-1`, body `<!DOCTYPE HTML PUBLIC "-//W3C//DTD HTML 4.01//EN" "http://www.w3.org/TR/html4/strict.dtd"> <html><head> <title>404 Not Found</title> </head><body> <h1>Not Found</h1> <p>The requested URL was not found`
- Sign-in at `/accounts/ClientLogin`: status 404, type `text/html; charset=iso-8859-1`, body `<!DOCTYPE HTML PUBLIC "-//W3C//DTD HTML 4.01//EN" "http://www.w3.org/TR/html4/strict.dtd"> <html><head> <title>404 Not Found</title> </head><body> <h1>Not Found</h1> <p>The requested URL was not found`

## subscription/list

- `{"id": "feed/2", "url": "https://hnrss.org/newest?points=100&count=20", "htmlUrl": "", "categories": [{"id": "user/-/label/Probe folder", "label": "Probe folder"}]}`
- `{"id": "feed/5", "url": "https://wordpress.org/news/feed/", "htmlUrl": "https://wordpress.org/news", "categories": [{"id": "user/-/label/Probe folder", "label": "Probe folder"}]}`
- `{"id": "feed/6", "url": "https://blog.rust-lang.org/feed.xml", "htmlUrl": "https://blog.rust-lang.org/", "categories": [{"id": "user/-/label/Uncategorized", "label": "Uncategorized"}]}`
- Fields of a subscription: ['categories', 'frss:priority', 'htmlUrl', 'iconUrl', 'id', 'title', 'url']
- Other feeds, not shown: 3

## Feed URLs against the OPML

- `https://hnrss.org/newest?points=100&count=20`: listed byte for byte: True; folder in the OPML: Probe folder; categories: ['Probe folder']; status 200 from this Mac
- `https://www.github.com/slint-ui/slint/releases.atom`: listed byte for byte: False; folder in the OPML: Probe folder; categories: []; status 301 from this Mac to `https://github.com/slint-ui/slint/releases.atom`
  - Listed for the same host: ['https://github.com/slint-ui/slint/releases.atom', 'https://github.com/FreshRSS/FreshRSS/releases.atom']
- `http://xkcd.com/rss.xml`: listed byte for byte: False; folder in the OPML: Probe folder; categories: []; status 301 from this Mac to `https://xkcd.com/rss.xml`
  - Listed for the same host: ['https://xkcd.com/rss.xml']
- `https://wordpress.org/news/feed/`: listed byte for byte: True; folder in the OPML: Probe folder; categories: ['Probe folder']; status 200 from this Mac
- `https://blog.rust-lang.org/feed.xml`: listed byte for byte: True; folder in the OPML: None; categories: ['Uncategorized']; status 200 from this Mac

## stream/items/ids

- unread: status 200, type `application/json; charset=UTF-8`; with n=3: 3 ids, continuation `1798221623995279`; all: 44 ids in 1 pages; n=7 with c: 44 ids, 44 distinct, in 7 pages; ot of 30 days: 44 ids
- starred: status 200, type `application/json; charset=UTF-8`; with n=3: 0 ids, continuation `None`; all: 0 ids in 1 pages; n=7 with c: 0 ids, 0 distinct, in 1 pages; ot of 30 days: 0 ids
- read: status 200, type `application/json; charset=UTF-8`; with n=3: 0 ids, continuation `None`; all: 0 ids in 1 pages; n=7 with c: 0 ids, 0 distinct, in 1 pages; ot of 30 days: 0 ids
- Feed `feed/2`, no time limit: 0 ids in 1 pages
- Feed `feed/5`, no time limit: 10 ids in 1 pages
- Feed `feed/6`, no time limit: 10 ids in 1 pages

## What ot compares

- ot = 1 day ago: of 20 sampled articles, 20 match; 20 of those were published before ot; 0 that do not match were fetched after ot
- ot = 30 days ago: of 20 sampled articles, 20 match; 11 of those were published before ot; 0 that do not match were fetched after ot
- A match with a publish time before ot shows that ot does not compare the publish time.

## stream/items/contents

- Fields of an item: ['alternate', 'author', 'canonical', 'categories', 'crawlTimeMsec', 'id', 'origin', 'published', 'summary', 'timestampUsec', 'title']
- One item: `{"id": "tag:google.com,2005:reader/item/0006637919202b90", "guid": null, "title": "Announcing Rust 1.101.0", "canonical": [{"href": "https://blog.rust-lang.org/2026/12/24/Rust-1.101.0/"}], "alternate": [{"href": "https://blog.rust-lang.org/2026/12/24/Rust-1.101.0/"}], "published": 1798070400, "crawlTimeMsec": "1798221623995", "timestampUsec": "1798221623995280", "origin": {"streamId": "feed/6", "htmlUrl": "https://blog.rust-lang.org/", "title": "No folder"}, "categories": ["user/-/state/com.google/reading-list", "user/-/label/Uncategorized", "user/-/state/org.freshrss/main"]}`
- title values with `&`: 0, of which with `&amp;`: 0; samples: `[]`
- link values with `&`: 0, of which with `&amp;`: 0; samples: `[]`
- origin feedUrl values with `&`: 0, of which with `&amp;`: 0; samples: `[]`
- Unknown id: status 200, type `application/json; charset=UTF-8`, body `{ "id": "user/-/state/com.google/reading-list", "updated": 1798221961, "items": [ ] }`

## edit-tag

- add read: status 200, type `text/html; charset=UTF-8`, body `OK`; then read True, starred False
- remove read: status 200, type `text/html; charset=UTF-8`, body `OK`; then read False, starred False
- add star: status 200, type `text/html; charset=UTF-8`, body `OK`; then read False, starred True
- remove star: status 200, type `text/html; charset=UTF-8`, body `OK`; then read False, starred False
- add read sent twice: status [200, 200]; then read True, starred False
- remove read sent twice: status [200, 200]; then read False, starred False
- add star sent twice: status [200, 200]; then read False, starred True
- remove star sent twice: status [200, 200]; then read False, starred False
- add read to a batch with an unknown id: status 200, type `text/html; charset=UTF-8`, body `OK`; known ids: ['read True, starred False', 'read True, starred False']
- add star to a batch with an unknown id: status 200, type `text/html; charset=UTF-8`, body `OK`; known ids: ['read True, starred True', 'read True, starred True']
- Marks put back: True

## %2F in a path

- `user/-/state/com.google/reading-list`: status 200, 1 items
- `user%2F-%2Fstate%2Fcom.google%2Freading-list`: status 200, 1 items
- `feed/2`: status 200, 0 items
- `feed%2F2`: status 200, 0 items

## Path shapes

- `/api/greader.php/`: status 400, type `text/plain; charset=UTF-8`
- `/api/greader.php//reader/api/0/token`: status 200, type `text/html; charset=UTF-8`
- `//api/greader.php/reader/api/0/token`: status 200, type `text/html; charset=UTF-8`
- `/api`: status 301, type `text/html; charset=iso-8859-1`, location `http://<name>.<tailnet>.ts.net/api/`
- `/i`: status 301, type `text/html; charset=iso-8859-1`, location `http://<name>.<tailnet>.ts.net/i/`

## Default category

- tag/list: `[{"id": "user/-/state/com.google/starred"}, {"id": "user/-/state/com.google/reading-list"}, {"id": "user/-/state/org.freshrss/main"}, {"id": "user/-/state/org.freshrss/important"}, {"id": "user/-/label/Probe folder", "type": "folder"}, {"id": "user/-/label/Uncategorized", "type": "folder"}]`
- `{"id": "feed/2", "url": "https://hnrss.org/newest?points=100&count=20", "htmlUrl": "", "categories": [{"id": "user/-/label/Probe folder", "label": "Probe folder"}]}`
- `{"id": "feed/5", "url": "https://wordpress.org/news/feed/", "htmlUrl": "https://wordpress.org/news", "categories": [{"id": "user/-/label/Probe folder", "label": "Probe folder"}]}`
- `{"id": "feed/6", "url": "https://blog.rust-lang.org/feed.xml", "htmlUrl": "https://blog.rust-lang.org/", "categories": [{"id": "user/-/label/Uncategorized", "label": "Uncategorized"}]}`
- Fields of a subscription: ['categories', 'frss:priority', 'htmlUrl', 'iconUrl', 'id', 'title', 'url']
- Other feeds, not shown: 3
- Another language: skipped

## API access off

- token: status 503, type `text/plain; charset=UTF-8`, body `Service Unavailable!`
- ClientLogin: status 503, type `text/plain; charset=UTF-8`, body `Service Unavailable!`
- token after API access is on again: status 200, type `text/html; charset=UTF-8`

## Requests that answer with a redirect

Of 101 requests:

- `/`: status 302, type `text/html; charset=UTF-8`, location `/i/?rid=6b2eb07c6b3df`
- `/api`: status 301, type `text/html; charset=iso-8859-1`, location `http://<name>.<tailnet>.ts.net/api/`
- `/i`: status 301, type `text/html; charset=iso-8859-1`, location `http://<name>.<tailnet>.ts.net/i/`
