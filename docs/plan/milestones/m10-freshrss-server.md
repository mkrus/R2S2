# Milestone 10: FreshRSS server

Spec: `docs/spec/freshrss-server.md`, every **Not built** rule under "Planned" (`165f916`, `0fd7772`).
Design: none, because the server adds no R2S2 screen.
Issue: none, as the owner decided.
Decision record: none (the project has none).
Branch: `freshrss`, from `master`.

The app side is [Milestone 11](m11-freshrss-client.md).

## The request

Run a FreshRSS server for the owner on hupahup.com, reachable over Tailscale only.

## Why this is a milestone of its own

- It has its own spec file, and it changes no Rust code.
- Each of its steps on the server needs the owner's approval.
- It gives milestone 11 a real server, and the facts that the client depends on.
- It can land and stay useful without the client, through the FreshRSS web page.

## Scope

- The deployment files and the runbook in `deploy/freshrss/`.
- Podman, Tailscale, FreshRSS, the backup timer.
- A check of the FreshRSS API behavior against the deployed server.

## Not in this milestone

- A change to Apache, DNS, certbot or the public firewall.
- A backup on another host.
- An automatic image update.
- Feed management from R2S2.
- The import of the owner's real feeds.
  That needs "Export OPML…" from milestone 11.

## Facts that shape the plan

Given by the coordinator, not checked by the planner:

- The server runs Ubuntu 26.04.
- Apache serves other sites on ports 80 and 443.
- 20 GB of disk are free, and there is no swap.

These shape the design:

- The other sites run with the user id of the web server in the image.
  With no user id mapping, such a process can list the FreshRSS data through `/proc`.
- The web page offers no refresh time under 20 minutes.
- FreshRSS allows one account by default, and its setup page sets the base URL.
- The image tag is `1.31.1`.

Not recorded in the repo, so the plan does not count them as checked:

- the public sites beside Tailscale Serve on port 443;
- the backup and its restore on the server;
- the start at boot.

## Who does what

Each server action in the runbook has one of these marks.

- **[agent, approval]**: the coordinator, or an agent that it starts, shows the command, waits for the owner's yes, and runs it over ssh.
- **[owner]**: the owner does it, because it needs a login, a password or a web page.

No agent sees a password, an auth token or the tailnet name in an output that it keeps.
The committed files use `<server>`, `<name>` and `<tailnet>`, and no ssh alias and no IP address.

## Write paths

The Coding row of the profile's "Write paths" holds `deploy/`, as the owner decided (`17bbee1`).

## Design

### The files (step 1)

All in `deploy/freshrss/`.

| File | What it holds |
|---|---|
| `freshrss.container` | The Quadlet unit, installed to `/etc/containers/systemd/` |
| `freshrss-backup.sh` | The nightly backup |
| `freshrss-backup.service`, `freshrss-backup.timer` | The systemd units of the backup |
| `check.sh` | Static checks of these files, run on any machine |
| `probe.sh` | The API checks of step 3, run by the owner |
| `README.md` | The runbook |

**The container unit.**

- It is a rootful Quadlet unit, as the owner decided.
- The image is `docker.io/freshrss/freshrss` with a full release tag, never `latest` and never a major tag alone.
  Step 1 takes the newest release on that day.
- `PublishPort=127.0.0.1:8081:80`.
  The loopback address keeps the port off every public address.
  Step 2 checks that 8081 is free.
- One volume: `/srv/freshrss/data` to `/var/www/FreshRSS/data`.
  That is the one data folder of the spec.
- `UIDMap=` and `GIDMap=` give the container the user and group ids 1000000 to 1065535 of the server.
  No account of the server can hold one of them.
  `/srv/freshrss` is mode 0700, and the root of the container, id 1000000, owns the data folder.
- `CRON_MIN` runs the feed refresh every 15 minutes.
- `Restart=always`, and an `[Install]` section, so that it starts at boot.
- A `MemoryMax` of 512 MB, because the server has no swap.
  A leak then ends the container and not another site.
- No environment variable holds a secret or the tailnet name.

**The 15 minutes need two settings.**
The cron job starts the refresh every 15 minutes.
FreshRSS also has a per-user minimum time between two fetches of one feed.
The web page offers 20 minutes at the lowest, which gives a fetch every 30 minutes.
So an agent, with approval, sets `ttl_default` to 840 seconds in the user configuration.
That is below 15 minutes, so each cron run fetches.
The web page shows "840s", and another choice there undoes it.
The command prints no configuration file, because the file holds password hashes.
Step 2 checks a fetch time twice.

**Tailscale.**

- It comes from Tailscale's apt repository, with its signing key in a keyring file.
  No `curl | sh`.
- `tailscale up --accept-dns=false --hostname=<name>`.
  The server's own name lookup does not change.
  `<name>` is a neutral machine name that the owner picks, and not the host name.
  A certificate puts it in the public logs.
- `tailscale serve --bg http://127.0.0.1:8081` serves `https://<name>.<tailnet>.ts.net`.
  Funnel stays off.
- The owner turns on MagicDNS and HTTPS certificates in the tailnet, and turns off key expiry for this machine.
  Without the last one, the server leaves the tailnet after some months.

**The backup.**

- A timer runs it each night.
- It stops the container, writes one `tar` archive of the data folder, and starts the container again.
  A copy of a live SQLite file can be damaged, and this needs no other tool.
- A trap starts the container again when the archive fails.
- It writes to a temporary name, and renames the archive only after success.
- It keeps the 14 newest archives, and removes only names of its own pattern.
- The folder is `/srv/freshrss/backups`, mode 0700, owned by root.
  The archives hold password hashes.
- The data folder, the backup folder and the service name are variables with these defaults, so that `check.sh` can run the script on a temporary folder with a fake `systemctl`.

**The runbook** has these parts.

1. Preflight, with read-only commands.
2. Install, in the order of step 2 below.
3. The first setup in the web page.
4. Checks.
5. Backup and restore.
6. Update: change the tag, run the backup, copy the unit, `systemctl daemon-reload`, restart, check.
   A rollback is the old tag and the archive from before the update.
7. The monthly check for a newer version.
8. Removal: how to take FreshRSS, Serve and Tailscale off again.

### The deployment (step 2)

| # | Action | Who |
|---|---|---|
| D0 | Have a Tailscale account, the Mac in the tailnet, MagicDNS and HTTPS certificates on, and pick the neutral machine name | [owner] |
| D1 | Preflight: OS release, free disk, memory, listeners (`ss -tlnp`), firewall, `apache2ctl -S`, a free user id range, and the HTTP status of each public site from outside | [agent, approval] |
| D2 | Install Podman with apt | [agent, approval] |
| D3 | Add the Tailscale repository, and install Tailscale | [agent, approval] |
| D4 | Run `tailscale up` with the neutral name | [agent, approval] |
| D5 | Approve the login URL, and turn off key expiry | [owner] |
| D6 | Create the folders with their modes and owner, copy the container unit, reload systemd, start the service, and check that `www-data` cannot read the data through `/proc` | [agent, approval] |
| D7 | Turn on Tailscale Serve | [agent, approval] |
| D8 | Finish the FreshRSS setup page: SQLite, one user, its password | [owner] |
| D9 | Turn on API access, and set the API password | [owner] |
| D9a | Set the refresh time to 840 seconds; check that the account limit is 1 and that the base URL is right | [agent, approval] |
| D10 | Install the backup script and timer, run one backup, restore it into a temporary folder, and run `PRAGMA integrity_check` on the database there | [agent, approval] |
| D11 | Checks, below | [agent, approval] |
| D12 | Restart the server once, at a time that the owner picks, and check again | [agent, approval] |

The checks of D11:

- each public site of D1 gives the same status as before;
- no port of FreshRSS answers on the public address, from outside the tailnet;
- `ss -tlnp` shows 8081 on 127.0.0.1 only;
- `www-data` cannot read the data, by its path or through `/proc`;
- `tailscale serve status` shows the tailnet only, with no Funnel;
- the Mac gets the FreshRSS page at the `ts.net` address with a trusted certificate;
- a feed gets a new fetch time twice, 15 minutes apart;
- the timer is listed by `systemctl list-timers`;
- `df` and `free` show room left.

D7 is the risk for the other sites.
If a public site changes its answer, run `tailscale serve reset`, check again, stop, and report.

D12 reboots a live server, so the owner can skip it.
The start at boot is then not checked, and the report says so.

### The API checks (step 3)

The owner runs `probe.sh` on the Mac, because it needs the API password.
It reads the password with no echo, keeps the token in memory, and prints neither.
It replaces the server address with `https://<name>.<tailnet>.ts.net` in its output, so the output can go to an agent.
It uses `curl` and `python3 -I`, and stores no file with a secret.

Before it runs, the owner imports a test OPML file that `deploy/freshrss/` holds (`probe.opml`).
It has public feeds only, with these shapes: a folder, a feed in no folder, a URL with `&` in its query, a URL that redirects permanently, `http` and `https`, and a trailing slash.

| Check | What milestone 11 depends on |
|---|---|
| `ClientLogin` with the right and with a wrong password: status and body shape | The sign-in and its error texts |
| The API with "Allow API access" off: status and body. The owner turns it on again. | The 503 rule |
| A wrong path, and a plain web page: status and body | "No FreshRSS API" |
| `token` | Sending marks |
| `subscription/list`: the id, `url`, `htmlUrl`, the categories | Feeds, folders, site links |
| The default category: its label and id, also with another language in the web page | "Uncategorized" shows in "Unfiled" |
| Which requests answer with a redirect | The redirect rule |
| Each `url` against the imported OPML, byte for byte, `&` included | The move of a Local feed |
| `stream/items/ids` for unread, starred and read, with `ot`, `n` and `c` | The sync sets and paging |
| What `ot` compares: the publish time or the fetch time | The 30 days |
| `stream/items/contents`: `guid`, the link field, `published`, `origin`, escaping of `&` in links and titles | Matching and storing |
| `stream/items/contents` for an id that does not exist | Purged articles |
| `edit-tag` adds and removes read and star on one article, then puts them back | Marks |
| The same `edit-tag` sent twice: status and state | The send beside a sync |
| An `edit-tag` batch that holds one unknown id: status, and whether the known ids change | Marks of purged articles |
| `stream/items/ids` for one feed, with no time limit | The match of a moved feed |
| The same calls with `%2F` in a path, through Tailscale Serve | Whether the client must avoid encoded slashes |

The results go to `deploy/freshrss/api-facts.md`, with no name, no address and no token.
The run is done.
It skipped the default category with another language, and had no title or link with `&`.
Each fact that differs from the plan of milestone 11 goes back to planning before its step 2.

## Schema, API, privacy

- Schema: none. No R2S2 database changes.
- Public API: none in R2S2.
  The server offers the FreshRSS Google Reader API to the tailnet.
- Settings on the server: the refresh time and API access.
  The account limit and the base URL are only checked.
  The API password belongs to the owner.
- Runbook: new, `deploy/freshrss/README.md`.
  The profile says "Runbooks: none", and step 0 changes that.
- Environment variables: `CRON_MIN` and `TRUSTED_PROXY` in the container unit.
- Privacy: an HTTPS certificate puts the machine name and the tailnet name in the public certificate logs.
  The machine name is neutral, and the repo holds neither name.
- The server now holds the owner's subscriptions and read state, on an unencrypted local disk.

## Tests that must exist

`check.sh` is the test of step 1.
Each check is seen to fail once against a broken copy of the file.
The live checks are the test of steps 2 and 3.

| Rule | Test | Kind |
|---|---|---|
| Podman through Quadlet | the unit has a `[Container]` part; `quadlet` dry run on the server; the service is active | static, live |
| SQLite and one data folder | one `Volume=` line; after setup, the database is under that folder | static, live |
| Fixed image version | `check.sh` fails on `latest`, on no tag, and on a tag with one number | static |
| Fetch every 15 minutes | `CRON_MIN` value; `ttl_default` is 840; two fetch times | static, live |
| Tailscale only | `PublishPort` starts with `127.0.0.1:`; D11 checks | static, live |
| No Apache, DNS or certbot change | no such command in the files; public sites answer as before | static, live |
| One user, registration closed | the account limit is 1; the register page refuses | live, [owner] |
| API access on | `probe.sh` signs in | live |
| The owner types all passwords | no file or command holds a password | static |
| No secret, tailnet name or IP | `check.sh` scans `deploy/freshrss/` for `ts.net` names, IP addresses other than 127.0.0.1, and `password=` or `token=` values | static |
| Nightly backup, 14 copies, same server | `check.sh` runs the script on a temporary folder: 15 runs leave 14; a failed `tar` leaves no archive and starts the service; a foreign file stays | static |
| A backup restores | D10 | live |
| Version changes by hand, monthly check | the runbook has both parts; no `AutoUpdate=` line | static |

One design check has no spec rule: other sites cannot read the data.
`check.sh` fails without `UIDMap=` or `GIDMap=`, and without the owner of the data folder.
The `/proc` check tests it on the server.

The Rust gate (`cargo test --workspace`, clippy) does not change, and runs before the milestone lands.

## Progress

Create these tasks.
Each has `metadata.stage` and `metadata.step`.

| Task | `metadata.stage` | `metadata.step` |
|---|---|---|
| The profile's runbook path (coordinator) and D0 (owner), step 0 | `build` | `s0` |
| Build step 1 | `build` | `s1` |
| Verify step 1 (`check.sh`) | `verify` | `s1` |
| Report step 1 | `report` | `s1` |
| Deploy, D1 to D12 (step 2) | `build` | `s2` |
| Verify step 2 (D11) | `verify` | `s2` |
| Report step 2 | `report` | `s2` |
| Probe the API (step 3) | `verify` | `s3` |
| Report step 3 | `report` | `s3` |
| Build step 4 (documentation agent) | `build` | `s4` |
| Report step 4 | `report` | `s4` |

The review loop creates its own review task, with `metadata.stage` `review`.
The coordinator then sets that task's `metadata.step` with one `TaskUpdate`.

Parallel strands: none.
Each step needs the one before.
Milestone 11 step 1 (Export OPML) needs no server, and can run beside these steps.

## Delivery

### Step 0: before the first commit

- The coordinator sets "Runbooks" under "Paths" in the profile to `deploy/freshrss/README.md`.
- The owner does D0.

### Step 1: `build(deploy): Add the FreshRSS server files and runbook`

- Files: `deploy/freshrss/` as above, `probe.opml` included.
- Tests: `check.sh`.
- Spec move: the two file rules of "Files and runbook".
  The Behavior line "The repo has no deployment files." goes.
- No command reaches the server.

### Step 2: `docs(deploy): Record the deployment of FreshRSS`

- Actions D1 to D12.
- Files: fixes to `deploy/freshrss/` that the run shows.
- Spec move: "Container", "Access", the third file rule, and "Backups and updates".
  A rule moves only when its check passed.

### Step 3: `docs(deploy): Record what the FreshRSS API does`

- Files: `probe.sh` fixes and `api-facts.md`.
- Tests: the probe table.

### Step 4: `docs: Name the FreshRSS server`

For the documentation agent.

- `README.md`: one short part that points to `deploy/freshrss/README.md`.
- `docs/known-gaps.md`: the backups stay on the same host; the version check is manual.
- The milestone table status is set when the milestone lands.

## Risks

- **Other sites.**
  Tailscale takes port 443 on its own address, next to Apache.
  The plan did not check this.
  D1 and D11 compare the public sites, and `tailscale serve reset` undoes D7.
- **Tailscale changes the firewall** of the server.
  D11 checks the public sites again.
- **No swap.**
  A large feed refresh can use much memory.
  `MemoryMax` limits it.
  D11 reads the memory.
- **Same-host backups.**
  A lost disk loses the server data, as the owner decided.
  R2S2 keeps its own copies of the articles.
- **Root container.**
  A fault in FreshRSS has more reach than in a rootless container, as the owner accepted.
  The users of the container have their own ids on the server.
- **Runs on a live server.**
  Each action has an approval, and the runbook has a removal part.
- **Size.**
  Six small files and one manual run.
  A cheaper design is a runbook with no scripts.
  It gives no test for the backup, so the plan does not take it.

## Decisions of the owner

- The Coding role writes `deploy/`.
- Podman runs a rootful Quadlet unit.
- The server gets a neutral Tailscale machine name.
  The repo holds no tailnet name.

## Open questions

None.
