# FreshRSS server

The FreshRSS server of the owner on hupahup.com: its deployment, access, backups and updates.
Code: `deploy/freshrss/`.

## Behavior

The repo has no deployment files.

## Planned

The app side is in [freshrss.md](freshrss.md).

### Container

- **Not built** FreshRSS runs on hupahup.com in a Podman container, started by systemd through Quadlet units.
- **Not built** FreshRSS uses SQLite, and keeps its data in one folder on the server.
- **Not built** The container image has a fixed version.
- **Not built** The server fetches the feeds every 15 minutes.

### Access

- **Not built** FreshRSS is reachable over Tailscale only, through Tailscale Serve, at `https://<name>.<tailnet>.ts.net`.
  `<name>` is a neutral machine name that the owner picks, and not the host name of the server.
  No port of FreshRSS is open on a public address.
  The deployment installs Tailscale on the server.
- **Not built** The deployment changes no Apache, DNS or certbot setup.
- **Not built** FreshRSS has one user, and registration is closed.
- **Not built** API access is on, so the app can sign in with the API password.
- **Not built** The owner types all passwords.

### Files and runbook

- **Not built** The deployment files and a runbook are in `deploy/freshrss/`.
- **Not built** Those files hold no secret, no tailnet name and no IP address, because the repo is public.
- **Not built** An agent runs the deployment over ssh, and the owner approves each step.

### Backups and updates

- **Not built** A nightly backup of the data stays on the same server.
  The server keeps 14 copies.
  No copy goes to another host.
- **Not built** The image version changes by hand, with the steps in the runbook.
  The runbook has a monthly check for a newer version.
