# Self-Hosting & Deployment Guide — Salo

Salo runs as a single tiny Rust binary (~15–40 MB RAM) with an embedded PWA and a single SQLite database (`salo.db`).

---

## 0. One-Command Interactive Installer (Recommended)

Whether you are setting up a temporary local PC server or a dedicated Raspberry Pi 5 / Orange Pi 5 / ROCK 5C:

```bash
chmod +x install.sh uninstall.sh
./install.sh
```

- Chooses **Dedicated Server (`systemd` + nightly WAL backup timer)** or **Portable User Install** (`~/.local/share/salo`, no `sudo`).
- Always starts **factory-fresh (`0 accounts`)** unless you explicitly choose to keep an existing target DB (`--factory-reset` wipes & backs up any existing target DB first), or updates cleanly in-place with `./install.sh --update` (keeping all accounts, data, config, and Tailscale rules).
- Installs `sqlite3` (needed for backups and restores) if it is missing, or stops and says so.
- Optionally wires **Tailscale Funnel** so your family can connect via `https://<host>.<tailnet>.ts.net` without installing the Tailscale app.

To package a clean, account-free migration archive for another Linux PC or ARM64 SBC:

```bash
./deploy/pack-bundle.sh --include-binary
scp salo-server-bundle.tar.gz user@your-sbc:~/
```

On the target PC/SBC, extract and run `./install.sh` (it automatically uses the included binary on `x86_64` or compiles cleanly on `aarch64` SBCs using prebuilt `web/dist`). Use `./uninstall.sh` anytime to factory reset or cleanly remove Salo.

---

## Managing the Server: `salo`

`install.sh` also installs the `salo` command (`/usr/local/bin/salo` for a dedicated
install, `~/.local/bin/salo` for a portable one). It works over SSH:

```bash
salo --status        # running? version, addresses for your phone, last backup, disk
salo --start         # also: --stop, --restart
salo --logs 200      # add --follow to keep watching
salo --backup        # --backups lists them, --restore NAME puts one back
salo --tailscale private   # off | private | public
salo --reset-password NAME  # a new temporary password for an account
salo --control       # a menu with everything
salo --help          # the full guide
```

On a dedicated install, changes ask for your password through `sudo`; `salo --status`
never does. If a machine has more than one Salo install, `salo` acts on the running one,
or asks you to pick with `--install dedicated|portable|user`.

### Forgotten passwords

- **A member:** the admin resets it in the app, under **Profile → Settings → Admin →
  Members → Reset password**, and passes on the temporary password shown.
- **The admin** (or nobody can sign in): on the server, run `salo --reset-password <username>`.

Either way the person signs in with the temporary password, then chooses their own under
**Settings → Account → Password**.

---

## 1. Run Locally on Your Laptop (Today)

From your Salo checkout (needs Node.js with pnpm, and Rust):

```bash
pnpm --dir web install && pnpm --dir web run build
cargo build --release -p salo-server
./target/release/salo-server
```

Open **`http://127.0.0.1:8080`** in any browser:
1. Register your **first account** (automatically becomes Admin).
2. Complete the 4-step onboarding (colours; sex, age, height and weight; activity; goal).
3. Your data is stored in `data/salo.db`, inside the folder you started the server from.

Installed with `install.sh` instead? Then `salo --start` starts it and `salo --status`
shows where to reach it (see *Managing the Server* above).

---

## 2. Free Remote Access (Phone & Family Outside Home)

Browser/PWA camera barcode scanning requires **HTTPS** on mobile. Both options below give you free HTTPS with **zero router port forwarding**.

### Option A: Tailscale Serve *(Best for Solo / Privacy)*
1. Install Tailscale on your server (`sudo pacman -S tailscale` or `curl -fsSL https://tailscale.com/install.sh | sh`) and on your Android/Windows devices.
2. Start Tailscale HTTPS proxy in front of Salo:
   ```bash
   sudo tailscale serve --bg 8080
   ```
3. Open `https://<your-machine>.<your-tailnet>.ts.net` on your phone → tap **Install App** (PWA) or paste that URL into the Salo Android `.apk`.
4. Only devices signed into your Tailscale network can even reach the server.

### Option B: Cloudflare Tunnel *(Best When Adding Family Without Installing Tailscale)*
1. Install `cloudflared` and create a free tunnel in Cloudflare Zero Trust pointing to `http://127.0.0.1:8080`.
2. Share your HTTPS link with family members and generate invite codes inside **Profile → Settings → Admin → Family invite codes**.
3. Registration stays locked to people with an unused invite code.

---

## 3. Migrating to a Shelf Server (Raspberry Pi 5 / Orange Pi 3B / ROCK 5C / NanoPi / N100)

Recommended compact boards (Armbian / DietPi / Debian):
- **Budget**: Orange Pi 3B (4GB, NVMe) or FriendlyELEC NanoPi R3S/R5C (built-in eMMC)
- **Fast**: Radxa ROCK 5C, Raspberry Pi 5, or palm-sized Intel N100 Cube

### Bare-Metal `systemd` Setup (Lightest)

`./install.sh` on the board does all of this except moving your data. By hand:

1. Build the server on the board (there is no prebuilt ARM download) with the commands in
   section 1, then copy it into place:
   `sudo install -m 0755 target/release/salo-server /usr/local/bin/salo-server`
2. To move existing data, stop Salo on the old machine first (`salo --stop`), then copy
   these from its data folder: `salo.db`, `salo.db-wal` if there is one (it holds the newest
   changes) and `.jwt_secret` (keeps everyone signed in).
3. Create the service user, put the copied files in place and start the service:
   ```bash
   sudo useradd --system --home-dir /var/lib/salo --create-home salo
   sudo cp /path/to/copy/salo.db* /path/to/copy/.jwt_secret /var/lib/salo/
   sudo chown -R salo:salo /var/lib/salo
   sudo mkdir -p /etc/salo
   sudo cp deploy/salo.env.example /etc/salo/salo.env
   sudo cp deploy/salo.service /etc/systemd/system/salo.service
   sudo systemctl daemon-reload
   sudo systemctl enable --now salo
   ```
4. For the `salo` command, build it too and copy it, with the helper it uses for changes:
   ```bash
   cargo build --release --bin salo --manifest-path crates/salo-control/Cargo.toml
   sudo install -m 0755 crates/salo-control/target/release/salo /usr/local/bin/salo
   sudo install -m 0755 deploy/salo-admin.sh /usr/local/bin/salo-admin
   ```
   Check with `salo --status`; `salo --start` and `salo --stop` control the service.

### Docker Compose Setup (Great Alongside Other Self-Hosted Apps)
```bash
cd /path/to/salo/deploy
docker compose up -d --build
```
Your database lives in `../data/salo.db`. The server runs as whoever owns that folder, so
there is nothing to `chown`. To reset a forgotten admin password:
```bash
docker compose exec -u "$(stat -c %u:%g ../data/salo.db)" salo salo-server reset-password <username>
```

---

## 4. Automated Daily SQLite Backups

A dedicated install from `install.sh` already has a nightly timer (`salo-backup.timer`). For a
manual setup, install the script (it needs `sqlite3` and `gzip`):
```bash
sudo install -m 0755 deploy/backup.sh /usr/local/bin/salo-backup
```
then add a daily entry to the `salo` user's crontab (`sudo crontab -u salo -e`):
```cron
15 3 * * * SALO_DB_PATH=/var/lib/salo/salo.db /usr/local/bin/salo-backup
```
This uses SQLite's online `.backup` command so it never corrupts WAL transactions while Salo is running, compresses each snapshot with `gzip`, and prunes backups older than 30 days.
On a dedicated install, `sudo salo-admin db-check` prints a read-only JSON report on the live database (integrity check, migrations, row counts); backups and `salo-admin restore` refuse any copy that fails SQLite's integrity check.

---

## 5. Native Desktop & Android `.apk` Builds (Tauri v2)

- **Ready-made Android app**: the `.apk` attached to each GitHub release.
- **Via GitHub Actions**: `.github/workflows/release.yml` can be started by hand (Actions → Release → Run workflow). Pushing a tag no longer starts it, and it is not what makes the releases today.
- **Locally on Linux**: Install WebKitGTK (`sudo pacman -S webkit2gtk-4.1` on CachyOS/Arch), then run `cargo tauri build` inside your Salo checkout.
