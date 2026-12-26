#!/bin/bash
# Static checks of the FreshRSS server files, and a run of the backup script.
# Usage: check.sh [folder], by default the folder of this script.
# It needs no server, runs on macOS and on Linux, and reaches no other host.
set -u
export LC_ALL=C

dir=$(cd "${1:-$(dirname "$0")}" && pwd) || exit 1
failures=0
work=$(mktemp -d) || exit 1
fake=
links_fake=
cleanup() {
    if [ -n "$links_fake" ]; then
        kill "$links_fake" 2>/dev/null
        wait "$links_fake" 2>/dev/null
    fi
    if [ -n "$fake" ]; then
        kill "$fake" 2>/dev/null
        wait "$fake" 2>/dev/null
    fi
    rm -rf "${work:?}"
}
trap cleanup EXIT

fail() {
    echo "FAIL: $*"
    failures=$((failures + 1))
}

# has FILE LINE MESSAGE: FILE holds LINE as a whole line.
has() {
    grep -qxF -- "$2" "$dir/$1" 2>/dev/null || fail "$1: $3"
}

# count FILE PREFIX
count() {
    grep -c "^$2" "$dir/$1" 2>/dev/null
}

# forbid REGEX MESSAGE FILE...: no file holds a match.
forbid() {
    local regex=$1 message=$2 found
    shift 2
    found=$(grep -nEi -- "$regex" "$@" 2>/dev/null)
    [ -z "$found" ] || fail "$message: $found"
}

for file in freshrss.container freshrss-backup.sh freshrss-backup.service \
    freshrss-backup.timer probe.sh probe.opml compare-links.sh fake-api.py README.md check.sh; do
    [ -f "$dir/$file" ] || fail "$file is missing"
done
for file in freshrss-backup.sh probe.sh compare-links.sh check.sh; do
    [ -x "$dir/$file" ] || fail "$file is not executable"
    bash -n "$dir/$file" || fail "$file has a syntax error"
done

# The container unit.
unit=freshrss.container
has $unit '[Container]' "no [Container] part"
[ "$(count $unit 'Image=')" = 1 ] &&
    grep -qE '^Image=docker\.io/freshrss/freshrss:[0-9]+\.[0-9]+\.[0-9]+$' "$dir/$unit" ||
    fail "$unit: the image needs one full release tag"
[ "$(count $unit 'PublishPort=')" = 1 ] || fail "$unit: it needs one PublishPort= line"
has $unit 'PublishPort=127.0.0.1:8081:80' "the port must be on 127.0.0.1:8081"
forbid '^(Network|PodmanArgs|Exec)=' "$unit: a line can get past the loopback port" "$dir/$unit"
[ "$(count $unit 'Volume=')" = 1 ] || fail "$unit: it needs one Volume= line"
has $unit 'Volume=/srv/freshrss/data:/var/www/FreshRSS/data' "wrong data folder"
for map in UIDMap GIDMap; do
    [ "$(count $unit "$map=")" = 1 ] || fail "$unit: it needs one $map= line"
    has $unit "$map=0:1000000:65536" "no own user ID range in $map="
done
awk '/^systemctl start freshrss\.service$/ { exit }
    /^chown 1000000:1000000 \/srv\/freshrss\/data$/ { found = 1 }
    END { exit !found }' "$dir/README.md" 2>/dev/null ||
    fail "README.md: the data folder needs its owner before the first start"
has $unit 'Environment=CRON_MIN=*/15' "the feeds must refresh every 15 minutes"
found=$(grep -E '^(Environment|EnvironmentFile|Secret)=' "$dir/$unit" 2>/dev/null |
    grep -vE '^Environment=(CRON_MIN|TRUSTED_PROXY)=[^ ]*$')
[ -z "$found" ] || fail "$unit: only CRON_MIN and TRUSTED_PROXY: $found"
has $unit 'Restart=always' "no Restart=always"
has $unit 'MemoryMax=512M' "no memory limit of 512 MB"
has $unit '[Install]' "no [Install] part, so no start at boot"
has $unit 'WantedBy=multi-user.target' "no start at boot"
forbid '^AutoUpdate=' "$unit: the version changes by hand" "$dir/$unit"

# systemd accepts spaces around "=", which the line checks would miss.
for file in $unit freshrss-backup.service freshrss-backup.timer; do
    forbid '^[[:space:]]+[a-z]|^[a-z]+[[:space:]]+=|^[a-z]+=[[:space:]]' \
        "$file: a line with extra spaces" "$dir/$file"
done

# The backup units.
has freshrss-backup.service 'Type=oneshot' "not a oneshot service"
has freshrss-backup.service 'ExecStart=/usr/local/sbin/freshrss-backup.sh' "wrong script path"
grep -qF '<server>:/usr/local/sbin/freshrss-backup.sh' "$dir/README.md" 2>/dev/null ||
    fail "README.md: it does not install the script where the service runs it"
grep -qE '^OnCalendar=\*-\*-\* [0-9]{2}:[0-9]{2}:00$' "$dir/freshrss-backup.timer" 2>/dev/null ||
    fail "freshrss-backup.timer: it must run once each night"
has freshrss-backup.timer 'Persistent=true' "a missed run is lost"
has freshrss-backup.timer 'WantedBy=timers.target' "the timer cannot be enabled"

# The runbook.
for heading in Preflight Install 'First setup in the web page' Checks 'Backup and restore' \
    Update 'Monthly check for a newer version' Removal; do
    has README.md "## $heading" "no part \"$heading\""
done
has README.md '### Restart the server once' "no restart check"
grep -qE '^chmod 700 (.* )?/srv/freshrss( |$)' "$dir/README.md" 2>/dev/null ||
    fail "README.md: other users of the server can enter /srv/freshrss"
grep -qF 'sudo -u www-data ls /srv/freshrss/data' "$dir/README.md" 2>/dev/null ||
    fail "README.md: no check that www-data cannot read the data"
awk '/^## First setup in the web page$/ { exit }
    /^podman exec -d --user www-data freshrss sleep 60$/ { started = 1 }
    started && /^sudo -u www-data ls "\/proc\/.*\/root\/var\/www\/FreshRSS\/data"$/ { found = 1 }
    END { exit !found }' "$dir/README.md" 2>/dev/null ||
    fail "README.md: no /proc check before the first setup"

# Each apt change has a simulation first, and lets needrestart only list services.
while IFS= read -r line; do
    if [[ $line =~ ^NEEDRESTART_MODE=l\ apt-get\ (install|purge)\ -y\ ([a-z0-9-]+)$ ]]; then
        has README.md "apt-get -s ${BASH_REMATCH[1]} ${BASH_REMATCH[2]}" \
            "no simulation before: $line"
    else
        fail "README.md: use NEEDRESTART_MODE=l and -y: $line"
    fi
done < <(grep -E '^[^`]*apt-get (-y )?(install|purge|upgrade)' "$dir/README.md" 2>/dev/null)

# Public repo: no secret, no tailnet name, no address.
files=()
while IFS= read -r file; do
    files[${#files[@]}]=$file
done < <(find "$dir" -type f)
forbid '[a-z0-9-]+\.ts\.net' "a tailnet name" "${files[@]}"
forbid 'tskey-[a-z0-9]' "a Tailscale key" "${files[@]}"
forbid '(password|passwd|token|secret|api_?key|auth)=["'\'']?[a-z0-9]' \
    "a password or token value" "${files[@]}"
forbid '--(api[-_])?(password|auth-?key)[= ]' "a command that takes a secret" "${files[@]}"
found=$(grep -noE '([0-9]{1,3}\.){3}[0-9]{1,3}' "${files[@]}" /dev/null | grep -v ':127\.0\.0\.1$')
[ -z "$found" ] || fail "an IP address: $found"
forbid '[0-9a-f]{1,4}::[0-9a-f]{1,4}|([0-9a-f]{1,4}:){4,}[0-9a-f]{1,4}' \
    "an IPv6 address" "${files[@]}"

# No change to Apache, DNS or certbot, and no Funnel. This file holds the patterns.
others=()
for file in "${files[@]}"; do
    [ "$(basename "$file")" = check.sh ] || others[${#others[@]}]=$file
done
forbid 'a2(en|dis)(site|mod|conf)|/etc/(apache2|letsencrypt|hosts|resolv\.conf|bind)' \
    "a change to Apache, DNS or certbot" "${others[@]}"
forbid '(systemctl|service) .*(reload|restart|stop|start) .*(apache|httpd)|apache2ctl (start|stop|restart|graceful)|service (apache2|httpd) ' \
    "a change to the Apache service" "${others[@]}"
forbid 'certbot (run|certonly|renew|delete|install|--)' "a certbot command" "${others[@]}"
forbid 'tailscale funnel' "a Funnel command" "${others[@]}"
found=$(grep -E '^[[:space:]]*tailscale up' "${others[@]}" /dev/null | grep -v -- '--accept-dns=false')
[ -z "$found" ] || fail "tailscale up changes the name lookup: $found"

# Run the backup script on a temporary folder, with a fake systemctl and clock.
script=$dir/freshrss-backup.sh
bin=$work/bin
data=$work/srv/data
backups=$work/srv/backups
log=$work/systemctl.log
mkdir -p "$bin" "$data/users/probe"
echo content >"$data/users/probe/db.sqlite"

cat >"$bin/systemctl" <<FAKE
#!/bin/bash
echo "\$*" >>"$log"
if [ "\$1" = is-active ]; then
    state=\$(cat "$work/state" 2>/dev/null || echo active)
    echo "\$state"
    [ "\$state" = active ]
    exit
fi
[ ! -e "$work/fail-\$1" ]
FAKE
# Each run gets a later second.
cat >"$bin/date" <<FAKE
#!/bin/bash
n=\$(cat "$work/clock" 2>/dev/null || echo 10)
echo \$((n + 1)) >"$work/clock"
echo "20260101-0000\$n"
FAKE
chmod +x "$bin/systemctl" "$bin/date"

backup() {
    : >"$log"
    PATH="$bin:$PATH" DATA_DIR="$data" BACKUP_DIR="$backups" SERVICE=probe.service \
        "$script" >"$work/out" 2>&1
}

archives() {
    ls "$backups" 2>/dev/null | grep -cE '^freshrss-data-[0-9]{8}-[0-9]{6}\.tar\.gz$'
}

stopped_then_started() {
    [ "$(cat "$log")" = "is-active probe.service
stop probe.service
start probe.service" ]
}

mkdir -p "$backups"
chmod 755 "$backups"
foreign="notes.txt freshrss-data-manual.tar.gz freshrss-data-20200101-000000.tar.gz.old"
for file in $foreign; do
    echo keep >"$backups/$file"
done
echo stale >"$backups/freshrss-data-20200101-000000.tar.gz.partial"

backup || fail "backup: the first run failed: $(cat "$work/out")"
stopped_then_started || fail "backup: it must stop the service, then start it: $(cat "$log")"
first=$backups/freshrss-data-20260101-000010.tar.gz
tar -xOzf "$first" data/users/probe/db.sqlite 2>/dev/null | grep -qx content ||
    fail "backup: the archive does not hold the data folder"
[ "$(ls -ld "$backups" | cut -c1-10)" = drwx------ ] || fail "backup: the folder is not mode 0700"
[ "$(ls -l "$first" 2>/dev/null | cut -c1-10)" = -rw------- ] || fail "backup: the archive is not mode 0600"
[ ! -e "$backups/freshrss-data-20200101-000000.tar.gz.partial" ] ||
    fail "backup: an old partial archive stays"

for _ in 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do
    backup || fail "backup: a run failed: $(cat "$work/out")"
done
[ "$(archives)" = 14 ] || fail "backup: 15 runs left $(archives) archives, not 14"
[ ! -e "$first" ] || fail "backup: the oldest archive stays"
[ -e "$backups/freshrss-data-20260101-000024.tar.gz" ] || fail "backup: the newest archive is gone"
for file in $foreign; do
    [ -e "$backups/$file" ] || fail "backup: it removed the foreign file $file"
done

before=$(ls "$backups")
# A tar that writes a part of the archive, then fails.
cat >"$bin/tar" <<'FAKE'
#!/bin/bash
echo partial >"$2"
exit 1
FAKE
chmod +x "$bin/tar"
backup && fail "backup: a failed tar gives no error"
[ "$(ls "$backups")" = "$before" ] || fail "backup: a failed tar changes the archives"
stopped_then_started || fail "backup: a failed tar leaves the service stopped: $(cat "$log")"
rm "${bin:?}/tar"

touch "$work/fail-stop"
backup && fail "backup: a failed stop gives no error"
[ "$(ls "$backups")" = "$before" ] || fail "backup: a failed stop changes the archives"
stopped_then_started || fail "backup: a failed stop does not start the service: $(cat "$log")"
rm "${work:?}/fail-stop"

touch "$work/fail-start"
backup && fail "backup: a failed start gives no error"
rm "${work:?}/fail-start"

for state in inactive failed; do
    echo "$state" >"$work/state"
    backup || fail "backup: a run with a $state service failed: $(cat "$work/out")"
    grep -q '^start ' "$log" && fail "backup: it starts a $state service"
done
echo activating >"$work/state"
backup || fail "backup: a run with an activating service failed: $(cat "$work/out")"
stopped_then_started || fail "backup: it does not start a service that was restarting"
rm "${work:?}/state"

# Run the restore block of the runbook on a temporary folder.
root=$work/restore
mkdir -p "$root/backups" "$root/data"
echo old >"$root/data/marker"
tar -czf "$root/backups/good.tar.gz" -C "$root" data
echo new >"$root/data/marker"
echo damaged >"$root/backups/damaged.tar.gz"
# block HEADING: the shell block of that part of the runbook.
block() {
    awk -v heading="### $1" '$0 == heading { part = 1 }
        part && /^```$/ { exit }
        code { print }
        part && /^```sh$/ { code = 1 }' "$dir/README.md" 2>/dev/null
}

# run_block HEADING ARCHIVE: run the block of HEADING on the temporary folder.
run_block() {
    : >"$log"
    block "$1" |
        sed -e "s#/srv/freshrss/backups/freshrss-data-<date>-<time>#$root/backups/$2#" \
            -e "s#/srv/freshrss#$root#g" |
        PATH="$bin:$PATH" bash >"$work/out" 2>&1
}

# restore NAME: run the restore block on the archive NAME.
restore() {
    run_block 'Restore the live data' "$1"
}

# refused WHAT: the last restore changed nothing.
refused() {
    [ ! -s "$log" ] || fail "restore: $1, and it still touches the service"
    [ "$(cat "$root/data/marker" 2>/dev/null)" = new ] || fail "restore: $1, and the data changes"
}

for heading in 'Restore the live data' 'Go back to the old data'; do
    case $(block "$heading") in
        *'set -eu'*) ;;
        *) fail "$heading: the block does not stop on an error" ;;
    esac
done
restore damaged && fail "restore: a damaged archive gives no error"
refused "the archive is damaged"
mkdir "$root/data.old"
restore good && fail "restore: an existing data.old gives no error"
refused "data.old exists"
grep -q 'only copy' "$work/out" || fail "restore: it does not say that data.old can hold the only copy"
rmdir "$root/data.old" 2>/dev/null
touch "$work/fail-stop"
restore good && fail "restore: a failed stop gives no error"
[ "$(cat "$root/data/marker" 2>/dev/null)" = new ] || fail "restore: the data moves after a failed stop"
rm "${work:?}/fail-stop"
restore good || fail "restore: a good archive fails: $(cat "$work/out")"
[ "$(cat "$root/data/marker" 2>/dev/null)" = old ] || fail "restore: the archive is not restored"
[ "$(cat "$root/data.old/marker" 2>/dev/null)" = new ] || fail "restore: the old data is lost"
[ "$(cat "$log")" = "stop freshrss.service
start freshrss.service" ] || fail "restore: it must stop the service, then start it: $(cat "$log")"

go_back() {
    run_block 'Go back to the old data' none
}

# went_back WHAT: the old data is in place, and the service runs again.
went_back() {
    [ "$(cat "$root/data/marker" 2>/dev/null)" = new ] || fail "go back: $1, and the old data is not back"
    [ "$(cat "$log")" = "stop freshrss.service
start freshrss.service" ] || fail "go back: $1, and the service is not stopped, then started"
}

go_back || fail "go back: it fails: $(cat "$work/out")"
went_back "after a restore"
[ "$(cat "$root/data.failed/marker" 2>/dev/null)" = old ] || fail "go back: the failed restore is lost"

go_back && fail "go back: no data.old gives no error"
[ ! -s "$log" ] || fail "go back: no data.old, and it still touches the service"
mkdir "$root/data.old"
go_back && fail "go back: an existing data.failed gives no error"
[ ! -s "$log" ] || fail "go back: data.failed exists, and it still touches the service"

# A restore that stopped before it made the data folder.
rm -f "${root:?}/data.failed/marker"
rmdir "$root/data.failed" "$root/data.old"
mv "$root/data" "$root/data.old"
go_back || fail "go back: it fails with no data folder: $(cat "$work/out")"
went_back "with no data folder"

# The probe feeds have the shapes that the API checks need.
python3 -I - "$dir/probe.opml" <<'PYTHON' || fail "probe.opml: see above"
import sys
import xml.etree.ElementTree as ElementTree

body = ElementTree.parse(sys.argv[1]).getroot().find("body")
urls = [node.get("xmlUrl") for node in body.iter("outline") if node.get("xmlUrl")]
shapes = {
    "a folder": any(node.find("outline") is not None for node in body.findall("outline")),
    "a feed in no folder": any(node.get("xmlUrl") for node in body.findall("outline")),
    "a query with &": any("?" in url and "&" in url for url in urls),
    "an http feed": any(url.startswith("http://") for url in urls),
    "an https feed": any(url.startswith("https://") for url in urls),
    "a trailing slash": any(url.endswith("/") for url in urls),
}
missing = [name for name, there in shapes.items() if not there]
if missing:
    sys.exit("missing: " + ", ".join(missing))
PYTHON

# Run the probe against the fake API.
run=$work/probe
mkdir -p "$run"
cp "$dir/probe.sh" "$run/"
# The copy of the test feeds points at the fake server, so no request leaves this machine.
# A proxy that does not exist stops any request that is not for the loopback address.
export http_proxy=http://127.0.0.1:9 https_proxy=http://127.0.0.1:9
export HTTPS_PROXY=http://127.0.0.1:9 ALL_PROXY=http://127.0.0.1:9
export no_proxy=127.0.0.1 NO_PROXY=127.0.0.1

python3 -I "$dir/fake-api.py" "$dir/probe.opml" "$run/probe.opml" "$run/port" >"$work/fake.out" 2>&1 &
fake=$!
for _ in $(seq 50); do
    [ -s "$run/port" ] && break
    sleep 0.1
done
if [ ! -s "$run/port" ]; then
    fail "the fake API does not start: $(cat "$work/fake.out")"
else
    api=http://127.0.0.1:$(cat "$run/port")
    # Address, user, password, then an empty line at each question.
    printf '%s\nzquser\nzqpass-9137\n\n\n\n\n' "$api" |
        "$run/probe.sh" "$run/facts.md" >"$work/out" 2>&1 ||
        fail "probe: it fails against the fake API: $(cat "$work/out")"
    for value in zqpass-9137 zqsignin zqedit zquser; do
        grep -q "$value" "$run/facts.md" 2>/dev/null && fail "probe: the results hold $value"
        grep -q "$value" "$work/out" && fail "probe: the terminal shows $value"
    done
    grep -qxF -- '- Marks put back: True' "$run/facts.md" 2>/dev/null ||
        fail "probe: the results do not say that the marks are back"
    [ "$(curl -q -s "$api/changed")" = '[]' ] || fail "probe: it leaves marks changed"
fi

# Run the copy and start blocks of the runbook, with data that is behind symbolic links.
owner=$work/owner
repo=$work/repo
copy="$owner/r2s2-test/Library/Application Support/R2S2"
mkdir -p "$owner/Library/Application Support" "$owner/elsewhere" "$repo/target/release"
echo real >"$owner/elsewhere/database"
mkdir "$owner/folder"
ln -s "$owner/elsewhere/database" "$owner/folder/r2s2.db"
ln -s "$owner/folder" "$owner/Library/Application Support/R2S2"
cat >"$repo/target/release/r2s2" <<FAKE
#!/bin/bash
echo "\$HOME" >"$work/started"
FAKE
chmod +x "$repo/target/release/r2s2"

# links_block NUMBER: run that shell block of the comparison part of the runbook.
links_block() {
    awk -v wanted="$1" '/^## / { part = $0 == "## Compare the article links" }
        part && /^ *```$/ { code = 0 }
        code && number == wanted { sub(/^ +/, ""); print }
        part && /^ *```sh$/ { code = 1; number++ }' "$dir/README.md" >"$work/block"
    [ -s "$work/block" ] || fail "README.md: no block $1 to compare the links"
    (cd "$repo" && HOME="$owner" bash "$work/block") >"$work/out" 2>&1
}

links_block 1 || fail "runbook: the copy fails: $(cat "$work/out")"
[ "$(cat "$copy/r2s2.db" 2>/dev/null)" = real ] || fail "runbook: the copy does not hold the database"
[ -z "$(find "$owner/r2s2-test" -type l)" ] || fail "runbook: the copy holds a link to the real data"
echo later >"$owner/elsewhere/database"
links_block 1 && fail "runbook: a second copy gives no error"
[ "$(cat "$copy/r2s2.db" 2>/dev/null)" = real ] && [ ! -e "$copy/R2S2" ] ||
    fail "runbook: a second copy changes the test folder"
links_block 3 || fail "runbook: R2S2 does not start on the copy: $(cat "$work/out")"
[ "$(cat "$work/started" 2>/dev/null)" = "$owner/r2s2-test" ] || fail "runbook: R2S2 does not get the test home"
rm -f "${work:?}/started"
ln -s "$owner/elsewhere/database" "$copy/link"
links_block 3 && fail "runbook: a link in the test folder gives no error"
[ ! -e "$work/started" ] || fail "runbook: R2S2 starts with a link in the test folder"

# Run the link comparison on a made-up database, against a fake API.
run=$work/links
home=$run/home
# A copy of the data folder in a test home folder, as the runbook makes it.
db="$home/r2s2-test/Library/Application Support/R2S2/r2s2.db"
mkdir -p "$run" "$(dirname "$db")"
cp "$dir/compare-links.sh" "$run/"

# The database of the test app, the server data and the expected report.
# The database keeps its write-ahead log, as after a crash.
python3 -I - "$db" "$run/server.json" "$run/expected" <<'PYTHON' || fail "links: no test data"
import json
import os
import sqlite3
import sys
from datetime import datetime, timezone

path, server_file, expected_file = sys.argv[1:]
site = "https://zqlink.example/"


def url(name):
    return "https://zqfeed.example/%s?a=1&b=2" % name


# Each pair is the Local link and the server link of one publish time.
pairs = [
    (site + "exact", site + "exact"),
    ("http://zqlink.example/scheme", site + "scheme"),
    (site + "slash", site + "slash/"),
    (site + "query?from=rss", site + "query"),
    ("/relative", site + "relative"),
    (site + "old-name", site + "new-name"),
    # A difference that is no scheme, slash or query.
    (site + "newline\n", site + "newline"),
    (site + "space ", site + "space"),
    ("HTTPS://zqlink.example/upper", site + "upper"),
    (site + "question?", site + "question"),
    (site + "hash#", site + "hash"),
]
local = [(link, 1000 + n) for n, (link, _) in enumerate(pairs)]
server = [(link, 1000 + n) for n, (_, link) in enumerate(pairs)]
# Two server links of one time: the kind of the second one counts.
local += [("http://zqlink.example/two", 6000)]
server += [(site + "unrelated", 6000), (site + "two", 6000)]
local += [(site + "no-time-on-server", 5000), (site + "no-date", None),
          (site + "twice", 2000), (site + "twice", 2001), (None, 3000),
          (site + "server-twice", 4000)]
server += [(site + "twice", 2000), ("", 3000),
           (site + "server-twice", 4000), (site + "server-twice", 4001)]
# More than one page of ids, and more than one request of contents.
many = [(site + "many/%d" % n, 10000 + n) for n in range(1001)]
feeds = [(3, 1, url("first"), local), (5, 1, url("gone"), [(site + "exact", 1)]),
         (8, 1, url("many"), many), (9, 2, url("freshrss"), []), (10, 1, url("empty"), [])]
titles = {number: "zqtitle %d" % number for number, _, _, _ in feeds}
# The Local URL, the server URLs, the Local title and the server title of feeds that do not match.
base = "https://zqfeed.example/"
www = "https://www.zqfeed.example/"
# The marks of a title, and the wide ones that FreshRSS sends for them.
marks = "zq & < > ' \" ^ ? \\ / , ; end"
wide = "zq \uff06 \uff1c \uff1e \u2019 \uff02 \uff3e \uff1f \uff3c \uff0f \uff0c \uff1b end"
unmatched = [
    (20, "http://zqfeed.example/s", [base + "s"], marks, wide),
    (21, base + "slash", [base + "slash/"], "zq 21", " zq 21 "),
    (22, base + "w", [www + "w"], "zq 22", "zq 22"),
    (23, "http://www.zqfeed.example/m/", [base + "m"], "zq 23", "zq 23"),
    (24, base + "old", [base + "new"], "zq 24", "zq 24"),
    (25, "http://zqfeed.example/q?a=1", [base + "q?a=2"], "zq 25", "zq 25"),
    (26, base + "h", ["https://zqother.example/h"], "zq 26", "zq 26"),
    (27, base + "n", [], "zq 27", None),
    (28, base + "two-server", [base + "one", base + "other"], "zq 28", "zq 28"),
    (29, base + "two-local", [base + "local"], "zq 29", "zq 29"),
    (30, base + "two-local-also", [], "zq 29", None),
    (31, base + "no-title", [], None, None),
    # No Local title: the server has the URL as the title, with wide marks.
    (32, base + "untitled?a;b", [base + "untitled/?a;b"], None,
     "https:\uff0f\uff0fzqfeed.example\uff0funtitled\uff1fa\uff1bb"),
    (33, "HTTPS://zqfeed.example/case", [base + "case"], "zq 33", "zq 33"),
    (34, "https://WWW.zqfeed.example/case-www", [www + "case-www"], "zq 34", "zq 34"),
    (35, "https://ZQfeed.example/case-slash", [base + "case-slash/"], "zq 35", "zq 35"),
    (36, "https://ZQFeed.example/case-host", [base + "case-host"], "zq 36", "zq 36"),
    # An empty title matches no server feed with an empty title.
    (37, base + "empty-title", [], "", None),
]
for number, address, _, title, _ in unmatched:
    feeds.append((number, 1, address, []))
    titles[number] = title
with open(server_file, "w") as out:
    served = [(url("first"), "zqtitle 3", server),
              (url("gone") + "/", "zqtitle 5", [(site + "exact", 1)]),
              (url("many"), "zqtitle 8", many), (url("freshrss"), "zqtitle 9", []),
              (url("empty"), "zqtitle 10", [])]
    served += [(address, title, []) for _, _, addresses, _, title in unmatched
               for address in addresses]
    # Server feeds with no title, which no Local feed matches by its title.
    served += [(base + "untitled", "", []), (base + "untitled-also", "", []), (base + "untitled-third", "", [])]
    json.dump([{"url": address, "title": title, "articles": articles}
               for address, title, articles in served], out)


# A date can have a fraction of 9 digits.
def date(seconds):
    if seconds is None:
        return None
    text = datetime.fromtimestamp(seconds, timezone.utc).strftime("%Y-%m-%dT%H:%M:%S")
    return text + (".123456789" if seconds == 1001 else "") + "+00:00"


db = sqlite3.connect(path)
db.executescript("""
    PRAGMA journal_mode = WAL;
    CREATE TABLE sources (id INTEGER PRIMARY KEY, kind TEXT, name TEXT);
    CREATE TABLE feeds (id INTEGER PRIMARY KEY, source_id INTEGER, url TEXT, title TEXT);
    CREATE TABLE articles (id INTEGER PRIMARY KEY, feed_id INTEGER, title TEXT, link TEXT,
                           published_at TEXT);
    INSERT INTO sources VALUES (1, 'local', 'Local'), (2, 'freshrss', 'FreshRSS');
    PRAGMA wal_checkpoint(TRUNCATE);
""")
for number, source, address, articles in feeds:
    db.execute("INSERT INTO feeds VALUES (?, ?, ?, ?)", (number, source, address, titles[number]))
    db.executemany("INSERT INTO articles (feed_id, title, link, published_at)"
                   " VALUES (?, 'zqtitle', ?, ?)",
                   [(number, link, date(published)) for link, published in articles])
db.commit()


def counts(local, server, links, exact, absent, near, shared, without):
    return [
        "- Articles: Local %d, server %d" % (local, server),
        "- Local links: %d" % links,
        "- Exact matches: %d" % exact,
        "- Local articles whose link no server article has: %d" % absent,
        "- Near misses: scheme %d, trailing slash %d, query %d, relative link %d, other %d" % near,
        "- Links that two or more articles share: Local %d, server %d" % shared,
        "- Articles with no link: Local %d, server %d" % without,
    ]


expected = [
    "# Article links in R2S2 and FreshRSS", "",
    "A feed number is the id of the feed in the test database.", "",
    "## Feeds", "",
    "- Local feeds: 22",
    "- Local feeds with no article: 19",
    "- Server feeds: 23",
    "- With a server feed of the same URL: 3",
    "- With no server feed of the same URL: 19",
    "- Their numbers: 5, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37",
    "- Feeds with a server feed that has no article: 10",
    "- The read stream holds an article: no", "",
    "## Why a Local feed has no server feed of the same URL", "",
    "- Same title, URL differs by scheme only: 1, numbers: 20",
    "- Same title, URL differs by trailing slash only: 2, numbers: 21, 32",
    "- Same title, URL differs by www only: 1, numbers: 22",
    "- Same title, URL differs by the letter case of the scheme or host only: 3, numbers: 33, 34, 36",
    "- Same title, URL differs by a mix of those: 2, numbers: 23, 35",
    "- Same title, another path or query on the same host: 3, numbers: 5, 24, 25",
    "- Same title, another host: 1, numbers: 26",
    "- No server feed with that title: 3, numbers: 27, 31, 37",
    "- A title that two server feeds or two Local feeds share: 3, numbers: 28, 29, 30", "",
    "## All feeds with a server feed", "",
] + counts(1019, 1018, 1018, 1005, 13, (2, 1, 1, 1, 6), (1, 1), (1, 1)) + [
    "", "## Feed 3", "",
] + counts(18, 17, 17, 4, 13, (2, 1, 1, 1, 6), (1, 1), (1, 1)) + [
    "", "## Feed 8", "",
] + counts(1001, 1001, 1001, 1001, 0, (0, 0, 0, 0, 0), (0, 0), (0, 0)) + [
    "", "## Feed 10", "",
] + counts(0, 0, 0, 0, 0, (0, 0, 0, 0, 0), (0, 0), (0, 0))
with open(expected_file, "w") as out:
    out.write("\n".join(expected) + "\n")
sys.stdout.flush()
# No close, so the write-ahead log stays.
os._exit(0)
PYTHON

# links DATABASE: run the comparison, with a home folder and a data folder of its own.
links() {
    printf '%s\nzquser\nzqpass-9137\n\n' "$links_api" |
        HOME="$home" XDG_DATA_HOME="$run/xdg" "$run/compare-links.sh" "$1" "$run/facts.md" \
            >"$work/out" 2>&1
}

# report: the results file without its date line.
report() {
    grep -v '^`compare-links.sh` wrote' "$run/facts.md" 2>/dev/null
}

# no_value WHERE FILE: FILE holds no value of the owner.
no_value() {
    grep -qE 'zqpass|zquser|zqsignin|zqtitle|zq |zqlink|zqfeed|zqother|127\.0\.0\.1' "$2" 2>/dev/null &&
        fail "links: $1 holds a value: $(grep -E 'zq|127' "$2" | head -n 3)"
}

python3 -I "$dir/fake-api.py" "$run/server.json" "$run/port" >"$work/fake.out" 2>&1 &
links_fake=$!
for _ in $(seq 50); do
    [ -s "$run/port" ] && break
    sleep 0.1
done
if [ ! -s "$run/port" ]; then
    fail "the fake API for the links does not start: $(cat "$work/fake.out")"
else
    links_api=http://127.0.0.1:$(cat "$run/port")

    # refused DATABASE WHAT: the comparison stops before it opens the database or asks anything.
    refused() {
        rm -f "${run:?}/facts.md"
        links "$1" && fail "links: it accepts $2"
        grep -qF 'database of the real app' "$work/out" || fail "links: it does not refuse $2: $(cat "$work/out")"
        grep -qF 'Server address' "$work/out" && fail "links: it goes on with $2"
    }
    # The files in the home folder of this account do not exist, so no run can read the real data.
    account=$(python3 -I -c 'import os, pwd; print(pwd.getpwuid(os.getuid()).pw_dir)')
    refused "$account/Library/Application Support/R2S2/zq-none.db" "the macOS folder of the account"
    refused "$account/.local/share/R2S2/zq-none.db" "the Linux folder of the account"
    for folder in "$home/Library/Application Support" "$home/.local/share" "$run/xdg"; do
        mkdir -p "$folder/R2S2"
        cp "$db" "$folder/R2S2/r2s2.db"
        cp "$db-wal" "$folder/R2S2/r2s2.db-wal"
        refused "$folder/R2S2/r2s2.db" "$folder"
    done
    ln -s "$run/xdg/R2S2/r2s2.db" "$run/symbolic.db"
    refused "$run/symbolic.db" "a symbolic link to the real database"
    ln "$run/xdg/R2S2/r2s2.db" "$run/hard.db"
    refused "$run/hard.db" "a hard link to the real database"
    cp "$db" "$run/xdg/R2S2/older.db"
    ln -s "$run/xdg/R2S2/older.db" "$run/other.db"
    refused "$run/other.db" "a symbolic link to another file of the real folder"
    mkdir "$run/copy"
    ln -s "$run/xdg/R2S2" "$run/copy/folder"
    refused "$run/copy/folder/r2s2.db" "a link to the real folder"

    # refused_results FILE WHAT: the comparison does not write FILE.
    refused_results() {
        local old
        old=$(cksum "$1" 2>/dev/null)
        printf '%s\nzquser\nzqpass-9137\n\n' "$links_api" |
            HOME="$home" XDG_DATA_HOME="$run/xdg" "$run/compare-links.sh" "$db" "$1" >"$work/out" 2>&1 &&
            fail "links: it writes its results to $2"
        grep -qF 'the results file must' "$work/out" || fail "links: it does not refuse $2: $(cat "$work/out")"
        [ "$(cksum "$1" 2>/dev/null)" = "$old" ] || fail "links: it changes $2"
    }
    refused_results "$run/xdg/R2S2/r2s2.db" "the real database"
    refused_results "$run/xdg/R2S2/notes.md" "a .md file in the real folder"
    refused_results "$db" "the test database"
    ln "$db" "$run/database.md"
    refused_results "$run/database.md" "a .md name of the test database"
    rm "${run:?}/database.md"
    refused_results "$run/results.txt" "a file that is not .md"

    python3 -I -c 'import sqlite3, sys
sqlite3.connect(sys.argv[1]).executescript("""CREATE TABLE sources (id, kind);
    CREATE TABLE feeds (id, source_id, url, title);""")' "$run/empty.db"
    links "$run/empty.db" && fail "links: a database with no Local feed gives no error"
    grep -qF 'copy the data folder into the test folder first' "$work/out" ||
        fail "links: wrong text for no Local feed: $(cat "$work/out")"

    before=$(cksum <"$db")
    links "$db" || fail "links: it fails against the fake API: $(cat "$work/out")"
    [ "$(report)" = "$(cat "$run/expected")" ] ||
        fail "links: wrong report: $(report | diff "$run/expected" -)"
    no_value "the results file" "$run/facts.md"
    no_value "the terminal" "$work/out"
    [ "$(cksum <"$db")" = "$before" ] && [ -s "$db-wal" ] ||
        fail "links: it writes to the database"

    # A database that the app closed has no write-ahead log.
    # The SQLite of macOS keeps the log at a close, so the check removes it.
    python3 -I -c 'import sqlite3, sys
db = sqlite3.connect(sys.argv[1])
db.execute("PRAGMA wal_checkpoint(TRUNCATE)")
db.close()' "$db"
    rm -f "${db:?}-wal" "${db:?}-shm"
    typed=zqpass-9137
    sign_in=$(curl -q -s --data-urlencode "Email=zquser" --data-urlencode "Passwd=$typed" \
        "$links_api/api/greader.php/accounts/ClientLogin" | sed -n 's/^Auth=//p')
    first=$(curl -q -s -H "Authorization: GoogleLogin auth=$sign_in" \
        "$links_api/api/greader.php/reader/api/0/stream/items/ids?s=feed/1&n=1" |
        python3 -I -c 'import json, sys; print(json.load(sys.stdin)["itemRefs"][0]["id"])')
    curl -q -s -o /dev/null -H "Authorization: GoogleLogin auth=$sign_in" \
        --data-urlencode "i=$first" --data-urlencode "a=user/-/state/com.google/read" \
        --data-urlencode "T=zqedit0123456789" "$links_api/api/greader.php/reader/api/0/edit-tag"
    # It goes first, because a run can leave a log beside the database.
    # The Python of macOS has another SQLite than a Python from Homebrew.
    if [ -x /usr/bin/python3 ]; then
        PATH="/usr/bin:$PATH" links "$db" ||
            fail "links: it fails with /usr/bin/python3: $(cat "$work/out")"
    fi
    links "$db" || fail "links: it fails on a closed database: $(cat "$work/out")"
    grep -qxF -- '- The read stream holds an article: yes' "$run/facts.md" 2>/dev/null ||
        fail "links: it does not see the read article"

    # A wrong password, and a server that is not there.
    rm -f "${run:?}/facts.md"
    printf '%s\nzquser\nzqpass-wrong\n' "$links_api" |
        HOME="$home" "$run/compare-links.sh" "$db" "$run/facts.md" >"$work/out" 2>&1 &&
        fail "links: a wrong password gives no error"
    grep -qxF 'Stopped: the server answered with status 401' "$work/out" ||
        fail "links: wrong text for a wrong password: $(cat "$work/out")"
    no_value "the terminal after a wrong password" "$work/out"
    printf 'https://zqhost.example.invalid\nzquser\nzqpass-9137\n' |
        HOME="$home" "$run/compare-links.sh" "$db" "$run/facts.md" >"$work/out" 2>&1 &&
        fail "links: a server that is not there gives no error"
    grep -q 'zqhost' "$work/out" && fail "links: the error names the server"
    [ ! -e "$run/facts.md" ] || fail "links: a failed run writes a results file"
    printf 'http://zqhost.example.invalid\nzquser\nzqpass-9137\n' |
        HOME="$home" "$run/compare-links.sh" "$db" "$run/facts.md" >"$work/out" 2>&1 &&
        fail "links: it accepts an http address"
    grep -qF 'Stopped: the address must start with https://' "$work/out" ||
        fail "links: it does not refuse an http address: $(cat "$work/out")"
fi

if [ "$failures" -ne 0 ]; then
    echo "$failures check(s) failed"
    exit 1
fi
echo "All checks passed"
