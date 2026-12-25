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
cleanup() {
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
    freshrss-backup.timer probe.sh probe.opml fake-api.py README.md check.sh; do
    [ -f "$dir/$file" ] || fail "$file is missing"
done
for file in freshrss-backup.sh probe.sh check.sh; do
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

if [ "$failures" -ne 0 ]; then
    echo "$failures check(s) failed"
    exit 1
fi
echo "All checks passed"
