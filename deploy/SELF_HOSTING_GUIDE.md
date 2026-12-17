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
salo --control       # a menu with everything
salo --help          # the full guide
```

On a dedicated install, changes ask for your password through `sudo`; `salo --status`
never does. If a machine has more than one Salo install, `salo` acts on the running one,
or asks you to pick with `--install dedicated|portable|user`.

---

## 1. Run Locally on Your Laptop (Today)

```bash
cd /home/rine/Projects/salo
./target/release/salo-server
```

Open **`http://127.0.0.1:8080`** in any browser:
1. Register your **first account** (automatically becomes Admin).
2. Complete the 3-step onboarding (sex, age, height, weight, lifestyle, goal).
3. Your runtime state is stored cleanly inside `/home/rine/Projects/salo/data/salo.db`.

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
2. Share your HTTPS link with family members and generate invite codes inside **Profile → Server & Backup → Family Invite Codes**.
3. Registration stays locked to people with an unused invite code.

---

## 3. Migrating to a Shelf Server (Raspberry Pi 5 / Orange Pi 3B / ROCK 5C / NanoPi / N100)

Recommended compact boards (Armbian / DietPi / Debian):
- **Budget**: Orange Pi 3B (4GB, NVMe) or FriendlyELEC NanoPi R3S/R5C (built-in eMMC)
- **Fast**: Radxa ROCK 5C, Raspberry Pi 5, or palm-sized Intel N100 Cube

### Bare-Metal `systemd` Setup (Lightest)
1. Copy the matching release binary (`salo-server-linux-aarch64` or `x86_64`) to `/usr/local/bin/salo-server` (`chmod +x`).
2. Create the service user and copy your existing `data/salo.db` from your laptop:
   ```bash
   sudo useradd --system --home-dir /var/lib/salo --create-home salo
   sudo cp /path/to/your/laptop/data/salo.db /var/lib/salo/salo.db
   sudo chown -R salo:salo /var/lib/salo
   sudo mkdir -p /etc/salo
   sudo cp deploy/salo.env.example /etc/salo/salo.env
   sudo cp deploy/salo.service /etc/systemd/system/salo.service
   sudo systemctl daemon-reload
   sudo systemctl enable --now salo
   ```
3. Check it with `salo --status` (for this manual setup, copy `salo` from the bundle to
   `/usr/local/bin/salo` first; `install.sh` does that for you). `salo --start` and
   `salo --stop` control the service from then on.

### Docker Compose Setup (Great Alongside Other Self-Hosted Apps)
```bash
cd /path/to/salo/deploy
docker compose up -d --build
```
Your database lives in `../data/salo.db`.

---

## 4. Automated Daily SQLite Backups

Make `deploy/backup.sh` executable and add a daily cron entry (`crontab -e`):
```cron
15 3 * * * SALO_DB_PATH=/var/lib/salo/salo.db /usr/local/bin/salo-backup.sh
```
This uses SQLite's online `.backup` command so it never corrupts WAL transactions while Salo is running, compresses each snapshot with `gzip`, and prunes backups older than 30 days.
On a dedicated install, `sudo salo-admin db-check` prints a read-only JSON report on the live database (integrity check, migrations, row counts); backups and `salo-admin restore` refuse any copy that fails SQLite's integrity check.

---

## 5. Native Desktop & Android `.apk` Builds (Tauri v2)

- **Via GitHub Actions (Recommended — Zero Local SDKs)**: Push a version tag (`git tag v0.1.0 && git push --tags`) to build Linux, Windows (`.msi`/`.exe`), Android (`.apk`), and `aarch64` ARM server binaries automatically via `.github/workflows/release.yml`.
- **Locally on Linux**: Install WebKitGTK (`sudo pacman -S webkit2gtk-4.1` on CachyOS/Arch), then run `cargo tauri build` inside `/home/rine/Projects/salo`.
