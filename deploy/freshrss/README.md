# FreshRSS server

This folder holds the files of the FreshRSS server, and this runbook.
`docs/spec/freshrss-server.md` states what the server must do.

FreshRSS runs in a rootful Podman container, started by systemd through a Quadlet unit.
It listens on `127.0.0.1:8081` only.
Tailscale Serve makes it reachable at `https://<name>.<tailnet>.ts.net`, inside the tailnet only.

| File | What it holds |
|---|---|
| `freshrss.container` | The Quadlet unit |
| `freshrss-backup.sh` | The nightly backup |
| `freshrss-backup.service`, `freshrss-backup.timer` | The systemd units of the backup |
| `check.sh` | Static checks of these files |
| `probe.sh`, `probe.opml` | The checks of the FreshRSS API, and their test feeds |
| `compare-links.sh` | The comparison of the article links of R2S2 and FreshRSS |
| `fake-api.py` | A fake API on the loopback address, for `check.sh` |

Run `deploy/freshrss/check.sh` after each change to a file in this folder.

## Rules of this runbook

- Each action on the server has a mark.
  **[agent, approval]**: an agent shows the command, waits for the owner's yes, and runs it over ssh.
  **[owner]**: the owner does it, because it needs a login, a password or a web page.
- Server commands run as root, after `ssh <server>`.
  The `scp` commands need that login to be root too.
- Commands marked "on the Mac" run at the root of the repo.
- `<server>`, `<name>`, `<tailnet>`, `<user>` and `<site>` are placeholders.
  Never write their values into this repo.
  The repo is public.
- `<name>` is a neutral machine name, and not the host name of the server.
  An HTTPS certificate puts it in the public certificate logs, with the tailnet name.
- The deployment changes no Apache, DNS or certbot setup.

## Preflight

First the **[owner]**:

- Has a Tailscale account, with the Mac in the tailnet.
- Turns on MagicDNS and HTTPS certificates in the Tailscale admin console.
- Picks `<name>`.

Then, **[agent, approval]**, read the state of the server.
These commands change nothing.

```sh
cat /etc/os-release
df -h /
free -h
ss -tlnp
ufw status verbose
nft list ruleset
apache2ctl -S
```

Port 8081 must be free.

The container takes the user ids and group ids 1000000 to 1065535 of the server.
No account can hold one of them.
These commands must print nothing:

```sh
awk -F: '$2 < 1065536 && $2 + $3 > 1000000' /etc/subuid /etc/subgid
getent passwd | awk -F: '$3 >= 1000000 && $3 < 1065536'
getent group | awk -F: '$3 >= 1000000 && $3 < 1065536'
```

If one prints a line, stop and report.
On the Mac, record the HTTP status of each public site that `apache2ctl -S` lists:

```sh
curl -sS -o /dev/null -w '%{http_code}\n' https://<site>/
```

## Install

### Podman

**[agent, approval]**.
An install can make `needrestart` restart services, and some of them belong to the public sites.
`NEEDRESTART_MODE=l` makes it list them only.
First simulate the install, and read the list of packages:

```sh
apt-get update
apt-get -s install podman
```

Then install:

```sh
NEEDRESTART_MODE=l apt-get install -y podman
podman --version
```

### Tailscale

**[agent, approval]**, from Tailscale's apt repository:

```sh
. /etc/os-release
curl -fsSL -o /usr/share/keyrings/tailscale-archive-keyring.gpg \
    "https://pkgs.tailscale.com/stable/ubuntu/$VERSION_CODENAME.noarmor.gpg"
curl -fsSL -o /etc/apt/sources.list.d/tailscale.list \
    "https://pkgs.tailscale.com/stable/ubuntu/$VERSION_CODENAME.tailscale-keyring.list"
apt-get update
apt-get -s install tailscale
```

Read the list of packages, then install:

```sh
NEEDRESTART_MODE=l apt-get install -y tailscale
```

**[agent, approval]**, join the tailnet.
The server keeps its own name lookup.

```sh
tailscale up --accept-dns=false --hostname=<name>
```

The command prints a login URL.

**[owner]**: open the URL, approve the machine, and turn off its key expiry.
Without that, the server leaves the tailnet after some months.

### FreshRSS

On the Mac, **[agent, approval]**:

```sh
ssh <server> mkdir -p /etc/containers/systemd
scp deploy/freshrss/freshrss.container <server>:/etc/containers/systemd/
```

On the server, **[agent, approval]**:

```sh
mkdir -p /srv/freshrss/data /srv/freshrss/backups
chmod 700 /srv/freshrss /srv/freshrss/backups
chown 1000000:1000000 /srv/freshrss/data
/usr/libexec/podman/quadlet -dryrun
systemctl daemon-reload
systemctl start freshrss.service
systemctl is-active freshrss.service
curl -sS -o /dev/null -w '%{http_code}\n' http://127.0.0.1:8081/
```

The other sites run as `www-data`, which has the same user id as the web server in the image.
So only root can enter `/srv/freshrss`,
and the unit gives each user of the container another id on the server.
Root of the container is user 1000000, and it must own the data folder before the first start.
The dry run must show `freshrss.service` with no error.
The `[Install]` section of the unit starts the service at boot.
`systemctl enable` does not apply to a Quadlet unit.

A process of the container can give a way to the data through `/proc`, past the mode of `/srv/freshrss`.
Check this now, before the owner types a password.
**[agent, approval]**:

```sh
podman exec -d --user www-data freshrss sleep 60
pid=$(pgrep -n -x -f 'sleep 60')
echo "$pid"
sudo -u www-data ls "/proc/${pid:?}/root/var/www/FreshRSS/data"
```

`ls` must fail with "Permission denied".
An empty `pid`, or "No such file or directory", proves nothing: run the block again.
If `ls` lists files, stop, do not set up the web page, and report.
Then the container does not run with its own user ids:
check the `UIDMap=` and `GIDMap=` lines of the installed unit.

### Tailscale Serve

This step can disturb the public sites, because both use port 443.
**[agent, approval]**:

```sh
tailscale serve --bg http://127.0.0.1:8081
tailscale serve status
```

Check each public site again at once.
If a site gives another status than before, run `tailscale serve reset`, check again, stop, and report.
Never turn on Funnel.

## First setup in the web page

### In the web page

**[owner]**, at `https://<name>.<tailnet>.ts.net`.
No agent sees a password.

1. Finish the setup page.
   Select SQLite, and create one user with its password.
2. In the authentication configuration, turn on "Allow API access".
3. In the profile, set the API password.

### The refresh time

The cron job runs every 15 minutes, but FreshRSS also has a minimum time between two fetches of a feed.
The lowest value that the web page offers is 20 minutes, which gives a fetch every 30 minutes.
So set 14 minutes in the configuration of the user.
**[agent, approval]**, on the server:

```sh
podman exec -i --user www-data freshrss php <<'PHP'
<?php
foreach (glob('data/users/*/config.php') as $file) {
    if (basename(dirname($file))[0] === '_') {
        continue;
    }
    $text = preg_replace("/('ttl_default' => )\d+/", '${1}840', file_get_contents($file));
    file_put_contents($file, $text);
    $config = include $file;
    echo $config['ttl_default'], "\n";
}
PHP
```

It must print `840`.
The web page then shows "840s" in the archiving configuration.
Do not select another value there.
Never print a configuration file, because it holds password hashes.

### Account limit and base URL

There is nothing to set.
FreshRSS allows one account by default, which closes registration.
The setup page takes the base URL from the address that you used.
**[agent, approval]**, check both, on the server:

```sh
podman exec -i --user www-data freshrss php <<'PHP'
<?php
$config = include 'data/config.php';
echo $config['limits']['max_registrations'] ?? 1, "\n";
echo preg_match('#^https://[^/]+\.ts\.net(/|$)#', $config['base_url']) ? "base URL ok\n" : "base URL wrong\n";
PHP
```

It must print `1` and `base URL ok`.
The check does not print the address, so the tailnet name stays out of the output.
If the base URL is wrong, correct it, and run the check again.
**[owner]**, on the server:

```sh
podman exec --user www-data freshrss cli/reconfigure.php --base-url https://<name>.<tailnet>.ts.net
```

## Checks

**[agent, approval]**, after the setup, and after each restart of the server.

- Each public site gives the same status as before.
- No port of FreshRSS answers on the public address, from outside the tailnet.
  On a machine that is not in the tailnet, `curl -m 10 http://<server>:8081/` must fail.
- `ss -tlnp` shows 8081 on `127.0.0.1` only.
- `tailscale serve status` shows the tailnet only, with no Funnel.
- The Mac gets the FreshRSS page at the `ts.net` address, with a trusted certificate.
- The register page refuses a new account.
  **[owner]**
- A feed gets a new fetch time twice, 15 minutes apart.
- `sudo -u www-data ls /srv/freshrss/data` must fail.
- The `/proc` check in "Install" must fail too.
- `systemctl list-timers freshrss-backup.timer` lists the timer.
- `df -h /` and `free -h` show room left.

### Restart the server once

Do this after the install and the backup are complete, at a time that the owner picks.
The restart stops the public sites for a short time.
**[agent, approval]**:

```sh
systemctl reboot
```

Then, on the server:

```sh
systemctl is-active freshrss.service tailscaled
tailscale serve status
```

Do all the checks above again.
If the owner skips the restart, report that the start at boot is not checked.

## Backup and restore

A timer runs the backup each night.
It stops the container, writes one `tar` archive of `/srv/freshrss/data`, and starts the container again.
A container that was stopped before the backup stays stopped.
`/srv/freshrss/backups` keeps the 14 newest archives.
The archives hold password hashes, so only root reads that folder.
No copy goes to another host, so a lost disk loses the server data.

### Install the backup

On the Mac, **[agent, approval]**:

```sh
scp deploy/freshrss/freshrss-backup.sh <server>:/usr/local/sbin/freshrss-backup.sh
scp deploy/freshrss/freshrss-backup.service deploy/freshrss/freshrss-backup.timer \
    <server>:/etc/systemd/system/
```

On the server, **[agent, approval]**:

```sh
chmod 755 /usr/local/sbin/freshrss-backup.sh
systemctl daemon-reload
systemctl enable --now freshrss-backup.timer
systemctl start freshrss-backup.service
systemctl is-active freshrss.service
ls -l /srv/freshrss/backups
```

### Test a restore

**[agent, approval]**.
This restores into a temporary folder, and leaves the live data alone.

```sh
dir=$(mktemp -d)
archive=$(ls /srv/freshrss/backups/freshrss-data-*.tar.gz | tail -n 1)
tar -xzf "$archive" -C "$dir"
for db in "$dir"/data/users/*/db.sqlite; do
    python3 -I -c 'import sqlite3, sys; print(sqlite3.connect(sys.argv[1]).execute("PRAGMA integrity_check").fetchone()[0])' "$db"
done
rm -rf "${dir:?}"
```

Each database must give `ok`.

### Restore the live data

**[agent, approval]**.
Set `archive` to the archive to restore, and run the whole block.
The archive holds the user ids of the container, and the block keeps them.
It stops at the first error.
It does nothing when `data.old` exists, or when the archive cannot be read.

```sh
(
    set -eu
    archive=/srv/freshrss/backups/freshrss-data-<date>-<time>.tar.gz
    if [ -e /srv/freshrss/data.old ]; then
        echo "data.old exists, and can hold the only copy of the data: see \"Go back to the old data\"" >&2
        exit 1
    fi
    tar -tzf "$archive" > /dev/null
    systemctl stop freshrss.service
    mv /srv/freshrss/data /srv/freshrss/data.old
    tar --numeric-owner -xzpf "$archive" -C /srv/freshrss
    systemctl start freshrss.service
)
```

If the block fails after the `mv`, the service is stopped.
`data.old` can then hold the only copy of the data, so do not delete it.
Go back to it.
Delete `data.old` only after a restore that succeeded, when the web page shows the data.

### Go back to the old data

**[agent, approval]**.
This puts `data.old` back, and keeps the failed restore in `data.failed`.

```sh
(
    set -eu
    if [ ! -d /srv/freshrss/data.old ] || [ -e /srv/freshrss/data.failed ]; then
        echo "data.old must exist, and data.failed must not" >&2
        exit 1
    fi
    systemctl stop freshrss.service
    if [ -e /srv/freshrss/data ]; then
        mv /srv/freshrss/data /srv/freshrss/data.failed
    fi
    mv /srv/freshrss/data.old /srv/freshrss/data
    systemctl start freshrss.service
)
```

## Update

The image version changes by hand.

1. On the Mac, change the tag in the `Image=` line of `freshrss.container`.
   Read the release notes first.
   Run `deploy/freshrss/check.sh`, and commit.
2. On the server, **[agent, approval]**, run `systemctl start freshrss-backup.service`.
   Record the name of the new archive.
3. On the Mac, **[agent, approval]**:

   ```sh
   scp deploy/freshrss/freshrss.container <server>:/etc/containers/systemd/
   ```

4. On the server, **[agent, approval]**:

   ```sh
   systemctl daemon-reload
   systemctl restart freshrss.service
   systemctl is-active freshrss.service
   ```

5. Do the checks above.

To go back, put the old tag in the unit, and copy the unit again.
Then run `systemctl daemon-reload`, and restore the archive from before the update.

## Monthly check for a newer version

Once each month, **[owner]**:

1. Open `https://github.com/FreshRSS/FreshRSS/releases/latest`.
2. Compare that version with the tag in `freshrss.container`.
3. If the release is newer, do the steps in "Update".

## Removal

**[agent, approval]** for each command.
This takes FreshRSS, Serve and Tailscale off the server.

```sh
tailscale serve reset
tailscale logout
apt-get -s purge tailscale
NEEDRESTART_MODE=l apt-get purge -y tailscale
rm /etc/apt/sources.list.d/tailscale.list /usr/share/keyrings/tailscale-archive-keyring.gpg

systemctl disable --now freshrss-backup.timer
rm /etc/systemd/system/freshrss-backup.service /etc/systemd/system/freshrss-backup.timer
rm /usr/local/sbin/freshrss-backup.sh
systemctl stop freshrss.service
rm /etc/containers/systemd/freshrss.container
systemctl daemon-reload
podman image rm docker.io/freshrss/freshrss:<tag>
```

If nothing else uses Podman, remove it in the same way: simulate, then purge with `NEEDRESTART_MODE=l`.
`/srv/freshrss` still holds the data and the archives.
Delete it only when the owner says so.
**[owner]**: remove the machine in the Tailscale admin console.

## Check the API

**[owner]**, on the Mac.
FreshRSS has one account, so run this with that account, before you import your own feeds.

1. In the web page, import `deploy/freshrss/probe.opml`, and refresh the feeds.
2. Run `deploy/freshrss/probe.sh`.
   It asks for the server address, the user and the API password.
   It asks you to change two settings in the web page, and to change them back.
3. Read `deploy/freshrss/api-facts.md` before you share or commit it.
4. In the web page, delete the probe feeds and the folder "Probe folder".

The script marks some articles as read or starred, and then puts them back.

## Compare the article links

**[owner]**, on the Mac, after "Check the API".
A feed that moves to FreshRSS keeps all its articles.
An article matches its server article only when both give it the same link, one that no other article of the feed has.
Only a matched article gets its read mark and its star on the server.
This compares the links of your feeds.
It works on a copy of your data, in a test home folder, and prints counts only.

Never start this build of R2S2 without the `env` command of step 4.
Without it, the build changes your real database.

1. Quit R2S2.
2. Copy the data of R2S2 into the test home folder.
   The command stops when `~/r2s2-test` exists.
   `-L` copies the files behind a link, so the copy holds no way to the real data.

   ```sh
   mkdir "$HOME/r2s2-test" &&
       mkdir -p "$HOME/r2s2-test/Library/Application Support" &&
       cp -RL "$HOME/Library/Application Support/R2S2" "$HOME/r2s2-test/Library/Application Support/"
   ```

   If it stops, stop here: move or remove the old `~/r2s2-test` first.

3. Build R2S2:

   ```sh
   cargo build --release -p r2s2
   ```

4. Start it on the copy:

   ```sh
   links=$(find "$HOME/r2s2-test" -type l) && [ -z "$links" ] &&
       env -u XDG_DATA_HOME -u XDG_CACHE_HOME HOME="$HOME/r2s2-test" target/release/r2s2
   ```

   If R2S2 does not start, the test folder is missing or holds a link: stop.

5. Wait until all feeds are fetched.
   Do not add a FreshRSS account.
6. Select File > Export OPML…, and save the file as `r2s2-feeds.opml` in your home folder.
   Then quit this R2S2.
7. In the FreshRSS web page, import `r2s2-feeds.opml`, and refresh the feeds.
8. Run the comparison:

   ```sh
   deploy/freshrss/compare-links.sh "$HOME/r2s2-test/Library/Application Support/R2S2/r2s2.db"
   ```

   It asks for the server address, the user and the API password.
   Then it asks you to mark one article as read in the web page.
9. Read `deploy/freshrss/link-facts.md`, then share or commit it.
   The copy can hold older articles than the server has.
   They count as articles whose link no server article has, and not as near misses.
10. The [move rules](../../docs/spec/freshrss.md#moved-local-feeds) say which feeds move.
    A feed "with no server feed of the same URL" moves only when its URL differs by the scheme, a leading `www.`,
    a final slash or the letter case of the scheme or host,
    or when its server feed has the same title and a shared article link.
    The results say why, from the server feed with the same title.
    To see which feed a number is, put the number in place of `<number>`:

    ```sh
    sqlite3 "$HOME/r2s2-test/Library/Application Support/R2S2/r2s2.db" \
        "SELECT title, url FROM feeds WHERE id = <number>"
    ```

    Do not share this output.
    Then look in your own R2S2 for starred articles of those feeds.
11. Remove the test folder, which holds a copy of your data, and the OPML file, which holds your feed URLs:

    ```sh
    rm -rf "$HOME/r2s2-test"
    rm "$HOME/r2s2-feeds.opml"
    ```

Keep the feeds in FreshRSS.

On Linux, the data folder is `~/.local/share/R2S2`, or `$XDG_DATA_HOME/R2S2`.
Use this command in step 2:

```sh
mkdir "$HOME/r2s2-test" &&
    mkdir -p "$HOME/r2s2-test/.local/share" &&
    cp -RL "${XDG_DATA_HOME:-$HOME/.local/share}/R2S2" "$HOME/r2s2-test/.local/share/"
```

If it stops, stop here: move or remove the old `~/r2s2-test` first.
In steps 8 and 10, the database is `$HOME/r2s2-test/.local/share/R2S2/r2s2.db`.
In step 8:

```sh
deploy/freshrss/compare-links.sh "$HOME/r2s2-test/.local/share/R2S2/r2s2.db"
```
