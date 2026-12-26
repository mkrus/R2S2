#!/bin/bash
# Record how the FreshRSS API behaves.
# Usage: probe.sh [results file], by default api-facts.md in this folder.
here=$(cd "$(dirname "$0")" && pwd)
# The program comes on stdin, so the answers come on descriptor 3.
exec python3 -I - "$here/probe.opml" "${1:-$here/api-facts.md}" 3<&0 <<'PYTHON'
import getpass
import json
import os
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ElementTree
from urllib.parse import urlencode, urlsplit

OPML, RESULTS = sys.argv[1], sys.argv[2]
PUBLIC = "https://<name>.<tailnet>.ts.net"
API = "/api/greader.php"
READ = "user/-/state/com.google/read"
STARRED = "user/-/state/com.google/starred"
ALL = "user/-/state/com.google/reading-list"
# No item has this id: FreshRSS ids are times in microseconds.
UNKNOWN_ID = "1"

answers = os.fdopen(3)
report = []
secrets = []
names = []
redirects = []
requests = 0
base = login = edit_token = user = password = ""


class Stop(Exception):
    pass


def redact(text):
    for value, label in secrets + names:
        text = text.replace(value, label)
    text = re.sub(r"[A-Za-z0-9.-]+\.ts\.net", "<name>.<tailnet>.ts.net", text)
    text = re.sub(r"\b(?!127\.0\.0\.1\b)(?:\d{1,3}\.){3}\d{1,3}\b", "<address>", text)
    return re.sub(r"\b(?:[0-9a-fA-F]{1,4}:){4,}[0-9a-fA-F]{1,4}\b"
                  r"|\b(?:[0-9a-fA-F]{1,4}:)+:(?:[0-9a-fA-F]{1,4}(?::[0-9a-fA-F]{1,4})*)?",
                  "<address>", text)


def say(text=""):
    print(redact(text), flush=True)


def note(text=""):
    report.append(text)


def section(title):
    say("- " + title)
    note()
    note("## " + title)
    note()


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


class Reply:
    def __init__(self, status, headers, body):
        self.status = status
        self.headers = headers
        self.body = body

    def brief(self, body=True):
        text = "status %s" % self.status
        if "content-type" in self.headers:
            text += ", type `%s`" % self.headers["content-type"]
        if "location" in self.headers:
            text += ", location `%s`" % self.headers["location"]
        if body:
            # Redact first, so a cut cannot leave a part of a secret.
            text += ", body `%s`" % redact(" ".join(self.body.split()))[:200]
        return text

    def json(self):
        try:
            return json.loads(self.body)
        except ValueError:
            raise Stop("not JSON: " + self.brief())


def fetch(url, sign_in=None, form=None):
    # The config goes on stdin, so no secret shows in the process list.
    config = ["url = " + quoted(url)]
    if sign_in:
        config.append("header = " + quoted("Authorization: GoogleLogin auth=" + sign_in))
    for key, value in form or []:
        config.append("data-urlencode = " + quoted(key + "=" + value))
    command = ["curl", "-q", "--silent", "--show-error", "--include", "--globoff",
               "--path-as-is", "--max-time", "60", "--config", "-"]
    done = subprocess.run(command, input="\n".join(config).encode(), capture_output=True)
    if done.returncode != 0:
        raise Stop("curl failed: " + done.stderr.decode("utf-8", "replace").strip())
    rest = done.stdout
    while True:
        block, _, rest = rest.partition(b"\r\n\r\n")
        lines = block.decode("latin-1").split("\r\n")
        status = int(lines[0].split()[1])
        if status >= 200:
            break
    headers = {}
    for line in lines[1:]:
        key, _, value = line.partition(":")
        headers[key.strip().lower()] = value.strip()
    return Reply(status, headers, rest.decode("utf-8", "replace"))


def call(path, sign_in=None, form=None):
    global requests
    requests += 1
    reply = fetch(base + path, sign_in, form)
    if 300 <= reply.status < 400:
        redirects.append("`%s`: %s" % (path.split("?")[0], reply.brief(False)))
    return reply


def api(path, form=None, **query):
    url = API + "/reader/api/0/" + path
    if query:
        url += "?" + urlencode(query)
    return call(url, login, form)


def ids(stream, size=1000, pages=200, **query):
    """Return the item ids of a stream, and the number of pages."""
    found, count, more = [], 0, None
    while count < pages:
        args = dict(query, s=stream, n=size, output="json")
        if more:
            args["c"] = more
        data = api("stream/items/ids", **args).json()
        count += 1
        found += [ref["id"] for ref in data.get("itemRefs", [])]
        more = data.get("continuation")
        if not more:
            break
    return found, count


def unread_ids():
    return set(ids(ALL, xt=READ)[0])


def starred_ids():
    return set(ids(STARRED)[0])


def contents(wanted):
    form = [("T", edit_token)] + [("i", item) for item in wanted]
    return api("stream/items/contents", form=form, output="json")


def decimal(item):
    """Turn `tag:google.com,2005:reader/item/<hex>` into the decimal id."""
    tail = item.rsplit("/", 1)[-1]
    return str(int(tail, 16)) if item.startswith("tag:") else tail


def edit(wanted, add=None, remove=None):
    form = [("T", edit_token)] + [("i", item) for item in wanted]
    if add:
        form.append(("a", add))
    if remove:
        form.append(("r", remove))
    return api("edit-tag", form=form)


def state(item):
    return "read %s, starred %s" % (item not in unread_ids(), item in starred_ids())


def opml_feeds():
    feeds = []

    def walk(node, folder):
        for child in node.findall("outline"):
            if child.get("xmlUrl"):
                feeds.append((child.get("xmlUrl"), folder))
            else:
                walk(child, child.get("text"))

    walk(ElementTree.parse(OPML).getroot().find("body"), None)
    return feeds


def check_login():
    global login
    section("ClientLogin")
    path = API + "/accounts/ClientLogin"
    wrong = call(path, form=[("Email", user), ("Passwd", password + "-wrong")])
    note("- Wrong password: " + wrong.brief())
    right = call(path, form=[("Email", user), ("Passwd", password)])
    fields = dict(line.split("=", 1) for line in right.body.splitlines() if "=" in line)
    note("- Right password: %s, with the fields %s" % (right.brief(False), sorted(fields)))
    if right.status != 200 or not fields.get("Auth"):
        raise Stop("the sign-in failed with status %s" % right.status)
    login = fields["Auth"]
    secrets.insert(0, (login, "<redacted>"))
    secrets.append((login.rsplit("/", 1)[-1], "<redacted>"))


def check_token():
    global edit_token
    section("token")
    reply = api("token")
    edit_token = reply.body.strip()
    if reply.status != 200 or not edit_token:
        raise Stop("no token, status %s" % reply.status)
    secrets.insert(0, (edit_token, "<redacted>"))
    note("- %s, %d characters and a final newline: %s"
         % (reply.brief(False), len(edit_token), reply.body.endswith("\n")))


def check_wrong_places():
    section("Wrong path and plain web page")
    for path in ["/api/no-such-api.php/reader/api/0/token", API + "/reader/api/0/no-such-call",
                 API, "/", "/i/"]:
        note("- `%s`: %s" % (path, call(path).brief()))
    for path in ["/api/no-such-api.php/accounts/ClientLogin", "/accounts/ClientLogin"]:
        reply = call(path, form=[("Email", user), ("Passwd", "not-the-password")])
        note("- Sign-in at `%s`: %s" % (path, reply.brief()))


def check_path_shapes():
    section("Path shapes")
    for path in [API + "/", API + "//reader/api/0/token",
                 "//api/greader.php/reader/api/0/token", "/api", "/i"]:
        note("- `%s`: %s" % (path, call(path, login).brief(False)))


def show_subscriptions(urls):
    data = api("subscription/list", output="json").json()["subscriptions"]
    ours = [feed for feed in data if feed.get("url") in urls]
    for feed in ours:
        shown = {key: feed.get(key) for key in ["id", "url", "htmlUrl", "categories"]}
        note("- `%s`" % json.dumps(shown, ensure_ascii=False))
    note("- Fields of a subscription: %s" % sorted({key for feed in data for key in feed}))
    note("- Other feeds, not shown: %d" % (len(data) - len(ours)))
    return data, ours


def check_subscriptions(feeds):
    section("subscription/list")
    everything, ours = show_subscriptions({url for url, _ in feeds})
    section("Feed URLs against the OPML")
    listed = {feed.get("url") for feed in everything}
    for url, folder in feeds:
        try:
            direct = fetch(url)
            seen = "status %s from this Mac" % direct.status
            if "location" in direct.headers:
                seen += " to `%s`" % direct.headers["location"]
        except Stop as error:
            seen = str(error)
        labels = [c.get("label") for feed in ours if feed["url"] == url
                  for c in feed.get("categories", [])]
        note("- `%s`: listed byte for byte: %s; folder in the OPML: %s; categories: %s; %s"
             % (url, url in listed, folder, labels, seen))
        if url not in listed:
            host = urlsplit(url).netloc.replace("www.", "")
            near = [u for u in listed if host in urlsplit(u or "").netloc]
            note("  - Listed for the same host: %s" % near)
    return ours


def show_categories(urls):
    tags = api("tag/list", output="json").json().get("tags", [])
    note("- tag/list: `%s`" % json.dumps(tags, ensure_ascii=False))
    show_subscriptions(urls)


def check_default_category(urls):
    section("Default category")
    show_categories(urls)
    if ask("Optional: change the language of the web page, then press Enter."
           " Type s to skip: ") == "s":
        note("- Another language: skipped")
        return
    note()
    note("With another language in the web page:")
    note()
    show_categories(urls)
    ask("Set the language back, then press Enter. ")


def check_streams(ours):
    section("stream/items/ids")
    now = int(time.time())
    for label, stream, extra in [("unread", ALL, {"xt": READ}), ("starred", STARRED, {}),
                                 ("read", READ, {})]:
        first = api("stream/items/ids", s=stream, n=3, output="json", **extra)
        data = first.json()
        found, pages = ids(stream, **extra)
        paged, paged_pages = ids(stream, size=7, **extra)
        recent, _ = ids(stream, ot=now - 30 * 86400, **extra)
        note("- %s: %s; with n=3: %d ids, continuation `%s`; all: %d ids in %d pages;"
             " n=7 with c: %d ids, %d distinct, in %d pages; ot of 30 days: %d ids"
             % (label, first.brief(False), len(data.get("itemRefs", [])),
                data.get("continuation"), len(found), pages, len(paged),
                len(set(paged)), paged_pages, len(recent)))
    for feed in ours:
        found, pages = ids(feed["id"])
        note("- Feed `%s`, no time limit: %d ids in %d pages" % (feed["id"], len(found), pages))


def our_items(ours):
    found = []
    for feed in ours:
        found += ids(feed["id"], size=20, pages=1)[0]
    if not found:
        raise Stop("the probe feeds have no article: refresh them in the web page")
    return contents(found).json()["items"]


def check_ot(ours, items):
    section("What ot compares")
    now = int(time.time())
    for label, since in [("1 day ago", now - 86400), ("30 days ago", now - 30 * 86400)]:
        matched = set()
        for feed in ours:
            matched |= set(ids(feed["id"], ot=since)[0])
        sample = [item for item in items if decimal(item["id"]) in matched]
        old = sum(1 for item in sample if item.get("published", 0) < since)
        left = [item for item in items if decimal(item["id"]) not in matched]
        fresh = sum(1 for item in left if int(item.get("crawlTimeMsec", 0)) // 1000 >= since)
        note("- ot = %s: of %d sampled articles, %d match; %d of those were published before ot;"
             " %d that do not match were fetched after ot"
             % (label, len(items), len(sample), old, fresh))
    note("- A match with a publish time before ot shows that ot does not compare the publish time.")


def check_contents(items):
    section("stream/items/contents")
    note("- Fields of an item: %s" % sorted({key for item in items for key in item}))
    shown = {key: items[0].get(key) for key in
             ["id", "guid", "title", "canonical", "alternate", "published",
              "crawlTimeMsec", "timestampUsec", "origin", "categories"]}
    note("- One item: `%s`" % json.dumps(shown, ensure_ascii=False))
    titles = [item.get("title", "") for item in items]
    links = [link.get("href", "") for item in items
             for link in item.get("canonical", []) + item.get("alternate", [])]
    feed_urls = sorted({item.get("origin", {}).get("feedUrl", "") for item in items})
    for field, values in [("title", titles), ("link", links), ("origin feedUrl", feed_urls)]:
        hits = [value for value in values if "&" in value]
        note("- %s values with `&`: %d, of which with `&amp;`: %d; samples: `%s`"
             % (field, len(hits), sum(1 for v in hits if "&amp;" in v),
                json.dumps(hits[:3], ensure_ascii=False)))
    note("- Unknown id: " + contents([UNKNOWN_ID]).brief())


def check_marks(items):
    section("edit-tag")
    unread, starred = unread_ids(), starred_ids()
    spare = []
    for item in items:
        number = decimal(item["id"])
        marks = item.get("categories", [])
        # Only an unread article with no star, so the way back is certain.
        if number in unread and number not in starred and READ not in marks \
                and STARRED not in marks:
            spare.append(number)
    if len(spare) < 3:
        note("- Not run: fewer than 3 unread articles with no star")
        return
    one, batch = spare[0], spare[1:3]
    touched = [one] + batch
    try:
        for label, tag in [("read", READ), ("star", STARRED)]:
            for verb, args in [("add", {"add": tag}), ("remove", {"remove": tag})]:
                reply = edit([one], **args)
                note("- %s %s: %s; then %s" % (verb, label, reply.brief(), state(one)))
        for label, tag in [("read", READ), ("star", STARRED)]:
            for verb, args in [("add", {"add": tag}), ("remove", {"remove": tag})]:
                statuses = [edit([one], **args).status, edit([one], **args).status]
                note("- %s %s sent twice: status %s; then %s" % (verb, label, statuses, state(one)))
        for label, tag in [("read", READ), ("star", STARRED)]:
            reply = edit([batch[0], UNKNOWN_ID, batch[1]], add=tag)
            note("- add %s to a batch with an unknown id: %s; known ids: %s"
                 % (label, reply.brief(), [state(item) for item in batch]))
    finally:
        try:
            edit(touched, remove=READ)
            edit(touched, remove=STARRED)
            unread, starred = unread_ids(), starred_ids()
            wrong = [item for item in touched if item not in unread or item in starred]
        except BaseException:
            wrong = touched
            raise
        finally:
            note("- Marks put back: %s" % (not wrong))
            if wrong:
                say("CHECK BY HAND: mark these ids unread and remove their star: %s" % wrong)


def check_encoded_slash(ours):
    section("%2F in a path")
    for stream in [ALL, ours[0]["id"]]:
        for shape in [stream, stream.replace("/", "%2F")]:
            path = API + "/reader/api/0/stream/contents/" + shape + "?n=1&output=json"
            reply = call(path, login)
            try:
                result = "status %s, %d items" % (reply.status, len(reply.json()["items"]))
            except (Stop, KeyError, TypeError):
                result = reply.brief()
            note("- `%s`: %s" % (shape, result))


def check_api_off():
    section("API access off")
    if ask("Turn OFF \"Allow API access\", then press Enter. Type s to skip: ") == "s":
        note("- Skipped")
        return
    try:
        note("- token: " + api("token").brief())
        path = API + "/accounts/ClientLogin"
        reply = call(path, form=[("Email", user), ("Passwd", password)])
        note("- ClientLogin: " + reply.brief(reply.status != 200))
    finally:
        ask("Turn ON \"Allow API access\" again, then press Enter. ")
    note("- token after API access is on again: " + api("token").brief(False))


def read_answers():
    global base, user, password
    base = ask("Server address (https://...): ").strip().rstrip("/")
    parts = urlsplit(base)
    host = parts.hostname or ""
    if not host or (parts.scheme != "https" and host != "127.0.0.1"):
        raise Stop("the address must start with https://")
    secrets.append((base, PUBLIC))
    if host != "127.0.0.1":
        secrets.append((parts.netloc, "<name>.<tailnet>.ts.net"))
        secrets.append((host, "<name>.<tailnet>.ts.net"))
        labels = host.split(".")
        if len(labels) > 2:
            names.append((".".join(labels[1:]), "<tailnet>.ts.net"))
            names.append((labels[1], "<tailnet>"))
    user = ask("User: ")
    password = ask("API password (not shown): ", hidden=True)
    if not user or not password:
        raise Stop("the user and the password must not be empty")
    secrets.insert(0, (password, "<redacted>"))
    names.append(("user/%s/" % user, "user/<user>/"))


def write_results(complete):
    section("Requests that answer with a redirect")
    note("Of %d requests:" % requests)
    note()
    for line in redirects or ["none"]:
        note("- " + line)
    if not complete:
        note()
        note("**The run stopped early, so this file is not complete.**")
    text = redact("\n".join(report) + "\n")
    if len(user) > 2:
        text = re.sub(r"\b%s\b" % re.escape(user), "<user>", text)
    with open(RESULTS, "w", encoding="utf-8") as out:
        out.write(text)
    say("The results are in the results file. Read it before you share it.")


def main():
    read_answers()
    feeds = opml_feeds()
    urls = {url for url, _ in feeds}
    note("# FreshRSS API facts")
    note()
    note("`probe.sh` wrote this file on %s." % time.strftime("%Y-%m-%d"))
    complete = False
    try:
        check_login()
        check_token()
        check_wrong_places()
        ours = check_subscriptions(feeds)
        if not ours:
            raise Stop("no probe feed: import probe.opml first")
        items = our_items(ours)
        check_streams(ours)
        check_ot(ours, items)
        check_contents(items)
        check_marks(items)
        check_encoded_slash(ours)
        check_path_shapes()
        check_default_category(urls)
        check_api_off()
        complete = True
    finally:
        write_results(complete)


try:
    main()
except (Stop, KeyboardInterrupt) as error:
    say("\nStopped: %s" % (error or "interrupted"))
    sys.exit(1)
except Exception as error:
    say("\nStopped: %s: %s" % (type(error).__name__, error))
    sys.exit(1)
PYTHON
