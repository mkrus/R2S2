#!/bin/bash
# Compare the article links of the Local feeds of a test database with those of FreshRSS.
# Usage: compare-links.sh <test database> [results file], by default link-facts.md in this folder.
# The results file is a .md file.
# It refuses the database of the real app.
# It prints and writes counts only.
here=$(cd "$(dirname "$0")" && pwd)
if [ $# -lt 1 ]; then
    echo "Usage: compare-links.sh <test database> [results file]" >&2
    exit 1
fi
# The program comes on stdin, so the answers come on descriptor 3.
exec python3 -I - "$1" "${2:-$here/link-facts.md}" 3<&0 <<'PYTHON'
import getpass
import json
import math
import os
import pwd
import re
import sqlite3
import subprocess
import sys
import time
from collections import Counter
from datetime import datetime
from urllib.parse import quote, urlencode, urlsplit

DATABASE, RESULTS = sys.argv[1], sys.argv[2]
API = "/api/greader.php"
READ = "user/-/state/com.google/read"
# The kinds of near miss, in the order in which one is picked.
KINDS = ["scheme", "trailing slash", "query", "relative link", "other"]
# Why a Local feed has no server feed of the same URL.
CLASSES = [
    "Same title, URL differs by scheme only",
    "Same title, URL differs by trailing slash only",
    "Same title, URL differs by www only",
    "Same title, URL differs by the letter case of the scheme or host only",
    "Same title, URL differs by a mix of those",
    "Same title, another path or query on the same host",
    "Same title, another host",
    "No server feed with that title",
    "A title that two server feeds or two Local feeds share",
]
SCHEME, SLASH, WWW, CASE, MIX, PATH, HOST, NO_TITLE, SHARED = CLASSES
# FreshRSS sends these marks in place of the ASCII ones in a title.
WIDE = str.maketrans("\uff06\uff1c\uff1e\u2019\uff02\uff3e\uff1f\uff3c\uff0f\uff0c\uff1b", "&<>'\"^?\\/,;")

answers = os.fdopen(3)
base = login = ""


class Stop(Exception):
    """An error whose text holds no value of the owner."""


def is_real(path):
    """Whether `path` is in a data folder of the real app."""
    # `HOME` can differ from the home folder of the account, so both count.
    homes = {pwd.getpwuid(os.getuid()).pw_dir, os.path.expanduser("~")}
    roots = [os.path.join(home, *parts) for home in homes
             for parts in (("Library", "Application Support"), (".local", "share"))]
    if os.environ.get("XDG_DATA_HOME"):
        roots.append(os.environ["XDG_DATA_HOME"])
    folders = [os.path.join(root, "R2S2") for root in roots]

    def same(one, other):
        # By name for a path that does not exist, else by file, which ignores case on macOS.
        if os.path.realpath(one) == os.path.realpath(other):
            return True
        try:
            return os.path.samefile(one, other)
        except OSError:
            return False

    current = os.path.realpath(path)
    # A hard link to the database is the database.
    if any(same(current, os.path.join(folder, "r2s2.db")) for folder in folders):
        return True
    while True:
        if any(same(current, folder) for folder in folders):
            return True
        parent = os.path.dirname(current)
        if parent == current:
            return False
        current = parent


def check_results():
    """Refuse a results file whose write can destroy a database."""
    if is_real(RESULTS):
        raise Stop("the results file must not be in a data folder of the real app")
    if os.path.exists(RESULTS) and os.path.exists(DATABASE) and os.path.samefile(RESULTS, DATABASE):
        raise Stop("the results file must not be the database")
    if not os.path.realpath(RESULTS).endswith(".md"):
        raise Stop("the results file must be a .md file")


def local_feeds():
    """The number, the URL, the title and the articles of each Local feed."""
    if is_real(DATABASE):
        raise Stop("this is the database of the real app: give the one of the test folder")
    full = os.path.realpath(DATABASE)
    if not os.path.isfile(full):
        raise Stop("there is no database at that path")
    mode = "?mode=ro"
    # The SQLite of macOS cannot open a closed database read-only without this.
    # With no write-ahead log, no app has the database open.
    if not os.path.exists(full + "-wal"):
        mode += "&immutable=1"
    db = sqlite3.connect("file:" + quote(full) + mode, uri=True)
    feeds = db.execute("SELECT f.id, f.url, f.title FROM feeds f JOIN sources s ON s.id = f.source_id"
                       " WHERE s.kind = 'local' ORDER BY f.id").fetchall()
    found = []
    for number, url, title in feeds:
        rows = db.execute("SELECT link, published_at FROM articles WHERE feed_id = ?", (number,))
        found.append((number, url, title, [(link or "", seconds(date)) for link, date in rows]))
    db.close()
    if not found:
        raise Stop("the database has no Local feed: copy the data folder into the test folder first")
    return found


def seconds(date):
    if not date:
        return None
    # Python 3.9 takes no fraction of 9 digits, and the whole seconds are enough.
    date = re.sub(r"\.\d+", "", date.replace("Z", "+00:00"))
    return math.floor(datetime.fromisoformat(date).timestamp())


def ask(prompt, hidden=False):
    if hidden and answers.isatty():
        return getpass.getpass(prompt)
    print(prompt, end="", flush=True)
    line = answers.readline()
    if not line:
        raise Stop("no more input")
    return line.rstrip("\r\n")


def quoted(value):
    return '"' + value.replace("\\", "\\\\").replace('"', '\\"') + '"'


def fetch(path, form=None):
    """The body of a 200."""
    # The config goes on stdin, so no secret shows in the process list.
    config = ["url = " + quoted(base + path)]
    if login:
        config.append("header = " + quoted("Authorization: GoogleLogin auth=" + login))
    for key, value in form or []:
        config.append("data-urlencode = " + quoted(key + "=" + value))
    command = ["curl", "-q", "--silent", "--include", "--globoff", "--path-as-is",
               "--max-time", "60", "--config", "-"]
    done = subprocess.run(command, input="\n".join(config).encode(), capture_output=True)
    # The error text of curl can name the server, so only its code shows.
    if done.returncode != 0:
        raise Stop("curl failed with code %d" % done.returncode)
    rest = done.stdout
    while True:
        block, _, rest = rest.partition(b"\r\n\r\n")
        status = int(block.split()[1])
        if status >= 200:
            break
    if status != 200:
        raise Stop("the server answered with status %d" % status)
    return rest.decode("utf-8", "replace")


def api(path, form=None, **query):
    url = API + "/reader/api/0/" + path
    if query:
        url += "?" + urlencode(query)
    return json.loads(fetch(url, form))


def sign_in():
    global base, login
    base = ask("Server address (https://...): ").strip().rstrip("/")
    parts = urlsplit(base)
    host = parts.hostname or ""
    if not host or (parts.scheme != "https" and host != "127.0.0.1"):
        raise Stop("the address must start with https://")
    user = ask("User: ")
    password = ask("API password (not shown): ", hidden=True)
    body = fetch(API + "/accounts/ClientLogin", [("Email", user), ("Passwd", password)])
    login = dict(line.split("=", 1) for line in body.splitlines() if "=" in line).get("Auth", "")
    if not login:
        raise Stop("the sign-in gave no token")


def server_articles(feed):
    """The link and the publish time of every article of a server feed."""
    ids, more = [], None
    while True:
        query = {"s": feed, "n": 1000, "output": "json"}
        if more:
            query["c"] = more
        data = api("stream/items/ids", **query)
        ids += [ref["id"] for ref in data.get("itemRefs", [])]
        following = data.get("continuation")
        if not following:
            break
        if following == more:
            raise Stop("the server repeats a page of ids")
        more = following
    found = []
    for start in range(0, len(ids), 250):
        form = [("i", item) for item in ids[start:start + 250]]
        for item in api("stream/items/contents", form=form)["items"]:
            canonical = item.get("canonical") or [{}]
            found.append((canonical[0].get("href", ""), item.get("published")))
    return found


def kind(local, server):
    """How two different links of one publish time differ."""
    try:
        one, two = urlsplit(local), urlsplit(server)
    except ValueError:
        return "other"
    if not server:
        return "other"
    if not one.scheme or not two.scheme:
        return "relative link"
    if one.scheme != two.scheme and local.split(":", 1)[1] == server.split(":", 1)[1]:
        return "scheme"
    # The raw texts, because `urlsplit` drops an empty `?` or `#`, and some white space.
    def without_slash(link):
        path, mark, rest = re.match(r"([^?#]*)([?#]?)(.*)", link, re.DOTALL).groups()
        return path.rstrip("/") + mark + rest

    if without_slash(local) == without_slash(server):
        return "trailing slash"
    query = r"\?([^#]*)"
    if one.query != two.query and re.sub(query, "", local) == re.sub(query, "", server):
        return "query"
    return "other"


def plain_title(title):
    """A title in the form in which a Local and a server title compare."""
    return " ".join((title or "").translate(WIDE).split())


def url_class(local, server):
    """How the URL of a Local feed differs from that of the server feed with its title."""
    parts = []
    for url in (local, server):
        found = re.match(r"(?i)(https?)://([^/?#]*)([^?#]*)(.*)", url, re.DOTALL)
        if not found:
            return HOST
        scheme, host, path, rest = found.groups()
        prefix = host[:4] if host[:4].lower() == "www." else ""
        parts.append((scheme, prefix, host[len(prefix):], path, rest))
    (scheme, www, host, path, rest), (scheme2, www2, host2, path2, rest2) = parts
    if host.lower() != host2.lower():
        return HOST
    if path.rstrip("/") != path2.rstrip("/") or rest != rest2:
        return PATH
    case = (host != host2 or (scheme != scheme2 and scheme.lower() == scheme2.lower())
            or bool(www and www2 and www != www2))
    differs = [name for name, there in [(SCHEME, scheme.lower() != scheme2.lower()),
                                        (SLASH, path != path2),
                                        (WWW, bool(www) != bool(www2)), (CASE, case)] if there]
    return differs[0] if len(differs) == 1 else MIX


def classify(feeds, subscriptions):
    """The numbers of the unmatched Local feeds of each class."""
    listed = {feed["url"] for feed in subscriptions}
    urls = {}
    for feed in subscriptions:
        urls.setdefault(plain_title(feed.get("title")), []).append(feed["url"])
    # The OPML export gives the URL as the title of a feed with no title.
    feeds = [(number, url, plain_title(url if title is None else title)) for number, url, title, _ in feeds]
    titles = Counter(title for _, _, title in feeds)
    found = {name: [] for name in CLASSES}
    for number, url, title in feeds:
        if url in listed:
            continue
        if not title or title not in urls:
            name = NO_TITLE
        elif len(urls[title]) > 1 or titles[title] > 1:
            name = SHARED
        else:
            name = url_class(url, urls[title][0])
        found[name].append(number)
    return found


def numbers(found):
    return ", ".join(map(str, found)) or "none"


def compare(local, server):
    """The counts of one feed that both have."""
    counts = Counter()
    counts["local"], counts["server"] = len(local), len(server)
    for side, articles in [("local", local), ("server", server)]:
        links = Counter(link for link, _ in articles if link)
        counts[side + " shared"] = sum(1 for times in links.values() if times > 1)
        counts[side + " no link"] = sum(1 for link, _ in articles if not link)
    held = {link for link, _ in server if link}
    by_time = {}
    for link, published in server:
        by_time.setdefault(published, []).append(link)
    for link, published in local:
        if not link:
            continue
        counts["links"] += 1
        if link in held:
            counts["exact"] += 1
            continue
        counts["absent"] += 1
        if published is not None and published in by_time:
            kinds = [kind(link, other) for other in by_time[published]]
            counts[min(kinds, key=KINDS.index)] += 1
    return counts


def shown(counts):
    return [
        "- Articles: Local %d, server %d" % (counts["local"], counts["server"]),
        "- Local links: %d" % counts["links"],
        "- Exact matches: %d" % counts["exact"],
        "- Local articles whose link no server article has: %d" % counts["absent"],
        "- Near misses: " + ", ".join("%s %d" % (name, counts[name]) for name in KINDS),
        "- Links that two or more articles share: Local %d, server %d"
        % (counts["local shared"], counts["server shared"]),
        "- Articles with no link: Local %d, server %d"
        % (counts["local no link"], counts["server no link"]),
    ]


def main():
    check_results()
    feeds = local_feeds()
    sign_in()
    subscriptions = api("subscription/list", output="json")["subscriptions"]
    listed = {feed["url"]: feed["id"] for feed in subscriptions}
    ask("Mark one article as read in the web page, then press Enter. ")
    read = api("stream/items/ids", s=READ, n=1, output="json").get("itemRefs")

    total, sections, missing, bare = Counter(), [], [], []
    for number, url, _, articles in feeds:
        if url not in listed:
            missing.append(number)
            continue
        counts = compare(articles, server_articles(listed[url]))
        total.update(counts)
        if not counts["server"]:
            bare.append(number)
        sections += ["", "## Feed %d" % number, ""] + shown(counts)

    report = [
        "# Article links in R2S2 and FreshRSS",
        "",
        "`compare-links.sh` wrote this file on %s." % time.strftime("%Y-%m-%d"),
        "A feed number is the id of the feed in the test database.",
        "",
        "## Feeds",
        "",
        "- Local feeds: %d" % len(feeds),
        "- Local feeds with no article: %d" % sum(1 for feed in feeds if not feed[3]),
        "- Server feeds: %d" % len(subscriptions),
        "- With a server feed of the same URL: %d" % (len(feeds) - len(missing)),
        "- With no server feed of the same URL: %d" % len(missing),
        "- Their numbers: %s" % numbers(missing),
        "- Feeds with a server feed that has no article: %s" % numbers(bare),
        "- The read stream holds an article: %s" % ("yes" if read else "no"),
        "",
        "## Why a Local feed has no server feed of the same URL",
        "",
    ] + ["- %s: %d, numbers: %s" % (name, len(found), numbers(found))
         for name, found in classify(feeds, subscriptions).items()] + [
        "",
        "## All feeds with a server feed",
        "",
    ] + shown(total) + sections
    text = "\n".join(report) + "\n"
    with open(RESULTS, "w", encoding="utf-8") as out:
        out.write(text)
    print("\n" + text)
    print("The results are in the results file.")


try:
    main()
except (Stop, KeyboardInterrupt) as error:
    print("\nStopped: %s" % (error or "interrupted"), flush=True)
    sys.exit(1)
except Exception as error:
    # The text of an unknown error can hold a URL or a title.
    print("\nStopped: %s" % type(error).__name__, flush=True)
    sys.exit(1)
PYTHON
