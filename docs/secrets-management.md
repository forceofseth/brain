# Secrets Management Concept

Status: **adopted 2026-12-22** (option B — Bitwarden personal vault + `bw` CLI).
This document is the inventory, threat model, and target architecture for all
secrets of the brain project. It contains **no secret values** — only metadata.

## 1. Principles

1. **One master inventory**: the Bitwarden vault is the single source of truth
   for every secret. No loose secret files on the Mac.
2. **Vault = master for humans, files = derived artifacts for machines.**
   Server-side services (cron, app container) are unattended and cannot unlock
   a vault, so they consume root-only files that the Ansible playbook
   *re-provisions from the vault* at deploy time. Server files are disposable:
   rebuild the VPS, re-run the playbook, everything is recreated.
3. **No secrets in code, scripts, cron lines, or logs** — only references
   (remote names, env var names, file paths).
4. **The age private key never touches the server** — backups stay
   undecryptable even under full VPS compromise.
5. **Honest limitations are documented, not hidden** (section 4).

## 2. Inventory (verified 2026-12-22)

| # | Secret | Protects | Master copy | Active copy (server) | Notes |
|---|---|---|---|---|---|
| 1 | App token (`BRAIN_TOKEN`) | API access | Bitwarden item `brain-app-token` | `/opt/brain/.env` (0600 root) | injected into app container via compose `env_file` |
| 2 | SOS access + secret key | backup bucket read/write | Bitwarden item `brain-sos-credentials` | `/root/.config/rclone/rclone.conf` (0600 root) | read by rclone via remote name `sos` |
| 3 | **age private key** | decrypts **all** backups | Bitwarden item `brain-age-private-key` | **nowhere — by design** | the crown jewel |
| 4 | age public key | encrypts backups | Bitwarden item (reference) | `/etc/brain/age-recipient.txt` (0644) | public by design |
| 5 | SSH private key | server admin access | Bitwarden item `brain-ssh-key` | nowhere (public key only in `authorized_keys`) | fetched on demand to a 0600 temp file |
| 6 | Ansible vault password | decrypts `secrets.yml` | Bitwarden item `brain-vault-pass` | nowhere | `secrets.yml` itself is being retired (see 5) |
| 7 | TLS private key | HTTPS | Caddy-managed | Caddy docker volume (root-only) | auto-renewed |
| 8 | *CD deploy key (future)* | GitHub Actions deploys | *to be decided with the CD workflow* | — | planned; likely Secrets Manager machine token |

Public-by-design material (age public key, SSH public key, TLS cert) is not
treated as secret.

## 3. Key chains (how a secret reaches its consumer)

```
Backup:   vault → Ansible playbook → rclone.conf (server, root-only)
          → cron runs backup.sh as root → rclone reads config → signs S3 requests
App:      vault → playbook → .env (server) → compose env_file → app compares header
SSH:      vault → 0600 temp file (seconds of lifetime) → ssh -i → deleted on exit
age:      public key on server encrypts → private key (vault, Mac) decrypts
```

Scripts and cron lines reference only names/paths, never values.

## 4. Threat model (honest)

| Threat | Outcome |
|---|---|
| VPS root compromise | Live DB readable (accepted limitation); **backups NOT decryptable** (age private key off-server); SOS keys readable → backups could be deleted but not read |
| Exoscale compromise | backup files are age-encrypted — useless without the private key |
| Network interception | TLS everywhere (Caddy auto-HTTPS, HSTS) |
| Token brute-force | fail2ban `caddy-401` jail |
| Mac compromise | vault session env var (`BW_SESSION`) is the weak point — treat it like a password; `bw lock` when done |
| Bitwarden account loss | **user-managed recovery plan** (personal records); encrypted offline export deliberately declined by user decision 2026-12-22 |
| Accidental exposure | lessons learned, see section 6 |

## 5. Target architecture & migration status

**Adopted: option B** — Bitwarden personal vault + `bw` CLI (free tier).
Rationale: every secret is used *by the human on the Mac* (ssh, ansible,
restore drills); machine/CI access (the future CD deploy Action) may later
add Secrets Manager (`bws`) machine tokens — decided with that workflow.

Migration status (2026-12-22):

- [x] 5 secrets imported into the vault as secure notes, round-trip verified
      (`brain-ssh-key`, `brain-age-private-key`, `brain-vault-pass`,
      `brain-app-token`, `brain-sos-credentials`)
- [x] Retrieval workflows built and tested: ssh wrapper (`~/bin/brain-ssh`),
      `mise run restore` (`scripts/restore.sh`), ansible vault password via
      stdin pipe into the controller container, API token via `bw get`
- [x] Usages switched over to vault retrieval (ssh-agent load +
      `~/bin/brain-ssh`, `~/.ssh/config` no longer references a key file)
- [x] Local files deleted after move-aside verification (2026-12-22):
      `~/brain-secrets/` and `~/.ssh/netcup_secondbrain` gone; plain
      `ssh brain-server` (agent), wrapper, API token, restore drill and
      ansible decrypt all re-verified without the files
- [ ] `secrets.yml` retired — playbook pulls values from the vault at deploy
- [ ] CD deploy key strategy decided with the deployment Action

## 6. Operational rules (lessons learned the hard way)

1. **Editors create files with the default umask** — a nano-created credentials
   file was world-readable (0644) and a vim swap file leaked it. Rule: create
   secret files with `install -m 600` / explicit `chmod`, never trust defaults.
2. **`age` writes warnings to stderr** (e.g. the pq-warning) — never redirect
   `2>&1` into a decrypt output file; it corrupts the output.
3. **Never print secrets** — not in chat, terminal output, or logs; verify
   round-trips by comparison, not by display.
4. **Temp files for key material**: `mktemp` + `chmod 600` + `trap rm EXIT`;
   `ssh -i` requires a real file, so keys materialize only for seconds.
5. **`BW_SESSION` is a password**: never store it in files or scripts,
   `bw lock` / `unset BW_SESSION` when done.

## 7. Daily usage (cheat sheet)

```bash
# ssh to the server — agent (re-load after reboot) or wrapper (always):
bw get notes "brain-ssh-key" | ssh-add -     # once per boot
ssh brain-server
~/bin/brain-ssh 'sudo docker ps'             # vault -> temp key -> ssh -> delete

# restore drill:
cd ~/Documents/dev/brain && mise run restore

# API token for curl:
export BW_SESSION=$(cat ~/.bw-session)       # once per terminal
TOKEN=$(bw get notes "brain-app-token")

# ansible vault password (piped into the container, never touches disk):
bw get notes "brain-vault-pass" | docker run --rm -i ... # see runbook/scripts

# session hygiene:
unset BW_SESSION; bw lock                    # when done
# re-hand session to automation (me):
printenv BW_SESSION > ~/.bw-session && chmod 600 ~/.bw-session
```

## 8. Open decisions

- CD deploy key storage (with the GitHub Actions deployment workflow)
- Whether `secrets.yml` is retired fully or kept as a deploy-time intermediate
- Vault timeout / session policy for daily use
