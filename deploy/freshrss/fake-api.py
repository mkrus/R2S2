"""A fake FreshRSS API on the loopback address, for `check.sh`.

Usage: fake-api.py <OPML file> <OPML file to write> <file that gets the port>
       fake-api.py <JSON file> <file that gets the port>

With an OPML file, it writes a copy whose feeds are on this server, so the probe reaches no other host.
A JSON file gives the feeds and their articles for the link comparison, as a list of
`{"url": ..., "title": ..., "articles": [[link, publish time], ...]}`.
No article of it is read or starred.
"""
import json
import sys
import time
import xml.etree.ElementTree as ElementTree
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit

# `check.sh` searches the probe results for these values.
USER = "zquser"
PASSWORD = "zqpass-9137"
SIGN_IN = USER + "/zqsignin0123456789"
TOKEN = "zqedit0123456789"

READ = "user/-/state/com.google/read"
STARRED = "user/-/state/com.google/starred"
API = "/api/greader.php"

urls = []
titles = {}
now = int(time.time())
items = {}
if sys.argv[1].endswith(".json"):
    with open(sys.argv[1]) as source:
        for feed, data in enumerate(json.load(source), 1):
            urls.append(data["url"])
            titles[data["url"]] = data["title"]
            for number, (link, published) in enumerate(data["articles"]):
                items[now * 1000000 + feed * 100000 + number] = {
                    "feed": feed, "read": False, "star": False,
                    "link": link, "published": published}
else:
    tree = ElementTree.parse(sys.argv[1])
    feeds = [node for node in tree.iter("outline") if node.get("xmlUrl")]
    for feed in range(1, len(feeds) + 1):
        for number in range(4):
            items[now * 1000000 + feed * 100 + number] = {
                "feed": feed, "read": number == 3, "star": number == 2}
initial = {key: (item["read"], item["star"]) for key, item in items.items()}


def select(stream, query):
    found = [key for key, item in items.items()
             if stream.endswith("reading-list")
             or (stream == READ and item["read"])
             or (stream == STARRED and item["star"])
             or stream == "feed/%d" % item["feed"]]
    if query.get("xt") == READ:
        found = [key for key in found if not items[key]["read"]]
    return found


def content(key):
    item = items[key]
    return {"id": "tag:google.com,2005:reader/item/%016x" % key, "title": "A &amp; B",
            "published": item.get("published", now - 90 * 86400),
            "crawlTimeMsec": str(now * 1000),
            "canonical": [{"href": item.get("link", "https://example.org/?a=1&b=2")}],
            "categories": [tag for tag, on in ((READ, item["read"]), (STARRED, item["star"]))
                           if on],
            "origin": {"streamId": "feed/%d" % item["feed"]}}


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def send(self, code, body, kind="text/plain"):
        data = body.encode()
        self.send_response(code)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def reply(self, value):
        self.send(200, json.dumps(value), "application/json")

    def do_GET(self):
        self.answer({})

    def do_POST(self):
        length = int(self.headers["Content-Length"] or 0)
        self.answer(parse_qs(self.rfile.read(length).decode()))

    def answer(self, form):
        parts = urlsplit(self.path)
        query = {key: values[0] for key, values in parse_qs(parts.query).items()}
        path = parts.path
        if path == "/changed":
            return self.reply([key for key, item in items.items()
                               if (item["read"], item["star"]) != initial[key]])
        if path.startswith("/feed/"):
            return self.send(200, "<rss/>", "application/rss+xml")
        if path == API + "/accounts/ClientLogin":
            if form["Passwd"][0] != PASSWORD:
                return self.send(401, "Unauthorized!")
            return self.send(200, "SID=%s\nLSID=null\nAuth=%s\n" % (SIGN_IN, SIGN_IN))
        if not path.startswith(API + "/reader/api/0/"):
            # An error page that repeats secrets, which the probe must redact.
            return self.send(404, "no page for %s with %s, %s, %s"
                             % (USER, PASSWORD, SIGN_IN, TOKEN), "text/html")
        if self.headers.get("Authorization") != "GoogleLogin auth=" + SIGN_IN:
            return self.send(401, "Unauthorized!")
        call = path[len(API + "/reader/api/0/"):]
        if call == "token":
            return self.send(200, TOKEN + "\n")
        if call == "tag/list":
            return self.reply({"tags": [{"id": "user/-/label/Uncategorized"}]})
        if call == "subscription/list":
            return self.reply({"subscriptions": [
                {"id": "feed/%d" % number, "url": url, "title": titles.get(url, "t"),
                 "categories": [{"id": "user/%s/label/C" % USER, "label": "C"}]}
                for number, url in enumerate(urls, 1)]})
        if call == "stream/items/ids":
            found = select(query["s"], query)
            start, size = int(query.get("c", 0)), int(query["n"])
            data = {"itemRefs": [{"id": str(key)} for key in found[start:start + size]]}
            if start + size < len(found):
                data["continuation"] = str(start + size)
            return self.reply(data)
        if call.startswith("stream/contents/"):
            found = select(call[len("stream/contents/"):], query)
            return self.reply({"items": [content(key) for key in found[:int(query["n"])]]})
        if call == "stream/items/contents":
            return self.reply({"items": [content(int(key)) for key in form["i"]
                                         if int(key) in items]})
        if call == "edit-tag" and form["T"][0] == TOKEN:
            for key in form["i"]:
                if int(key) in items:
                    for field, on in (("a", True), ("r", False)):
                        for tag in form.get(field, []):
                            items[int(key)]["read" if tag == READ else "star"] = on
            return self.send(200, "OK")
        return self.send(400, "Bad Request!")


server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
if not sys.argv[1].endswith(".json"):
    for number, node in enumerate(feeds):
        urls.append("http://127.0.0.1:%d/feed/%d?a=1&b=2" % (server.server_address[1], number))
        node.set("xmlUrl", urls[-1])
    tree.write(sys.argv[2])
with open(sys.argv[-1], "w") as out:
    out.write("%d\n" % server.server_address[1])
server.serve_forever()
