<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/brand/salo-lockup-dark.svg" />
    <img src="docs/brand/salo-lockup-light.svg" alt="Salo" height="64" />
  </picture>
</h1>

**Salo** is a privacy-first, self-hosted companion for food, training and small daily habits—zero paywalls, zero third-party data harvesting, and complete data ownership. One household shares one server; each person has an account.

## What it does

- **Food**: log meals against calorie and macro targets, with barcode scanning, custom foods and recipes.
- **Water**: tap a glass, cup or bottle and see the day's total.
- **Workouts**: plan routines, run sessions, log cardio and rest days.
- **Quests**: habits, dailies and to-dos on a calendar, with reminders.
- **Weight**: weigh-ins and the trend over time.
- **Journal**: a few lines about the day, in Markdown.
- **Hero**: a small pixel character who levels up as you log, with a weekly boss and an evening recap. A nutrition-only mode hides quests and the hero.

## Highlights

- **Evidence-Based Nutrition Engine (`salo-core`)**: Mifflin-St Jeor BMR, TDEE activity multipliers, safe calorie floors, DRI fiber + WHO sugar/sodium limits, MET exercise calculator, and dynamic weight-based recalculation that preserves historical snapshots.
- **Self-Hosted Rust Server (`salo-server`)**: Single binary with SQLite (WAL + FTS5), Argon2id/JWT auth, Admin invite codes for family, privacy-proxied Open Food Facts & USDA FoodData Central caching, and **41 built-in Filipino, Japanese & everyday dishes**.
- **Home-Cooked Recipe Builder**: Enter raw ingredients + servings or cooked pot weight, then log by serving or grams anytime.
- **Unified Client (`web/` + `src-tauri/`)**: Calm, uncluttered Svelte 5 + TypeScript + Tailwind PWA embedded directly inside `salo-server` (installable on Linux, Windows, and Android), with IndexedDB offline logging/sync and Tauri v2 native builds (`.AppImage`, `.exe`/`.msi`, Android `.apk` with native barcode scanning).

## Quick Start

### 1. Guided Server Installer (PC, Raspberry Pi 5, Orange Pi 5, Rock 5C)

```bash
chmod +x install.sh uninstall.sh
./install.sh
```

The interactive installer sets up either a **Dedicated `systemd` Server** (`/var/lib/salo`) or a **Portable User Install** (`~/.local/share/salo`), configures ports and optional **Tailscale Funnel** HTTPS (so family members need zero VPN/Tailscale apps), and starts factory-fresh with **0 accounts**. Running `./install.sh --update` updates an existing installation in-place while preserving accounts, data, and settings.

### 2. Manage the server

`install.sh` also installs the `salo` command: `salo --status`, `salo --backup`, `salo --help`.

**Forgotten password?** A member asks the admin, who resets it in the app (Profile → Settings → Admin → Members → Reset password). If the admin's own password is lost, run `salo --reset-password <username>` on the server. Both give a temporary password to sign in with and then change.

### 3. Install on Another Machine

```bash
./deploy/pack-bundle.sh --include-binary
# Copy salo-server-bundle.tar.gz to your new PC or SBC, then:
tar -xzf salo-server-bundle.tar.gz && cd salo && ./install.sh
```

The bundle carries no accounts or data (to move yours, see [the guide](deploy/SELF_HOSTING_GUIDE.md#3-migrating-to-a-shelf-server-raspberry-pi-5--orange-pi-3b--rock-5c--nanopi--n100)). Open **`http://127.0.0.1:8080`** (or your Tailscale HTTPS URL) to create your first Admin account.

## Project Structure

- `crates/salo-core` — Shared pure-Rust science, unit conversions, and validation
- `crates/salo-server` — Axum REST API, SQLite migrations, seed catalog, and embedded UI
- `web/` — Svelte 5 + Vite + Tailwind PWA frontend with IndexedDB offline queue
- `src-tauri/` — Tauri v2 native desktop & Android wrapper
- `deploy/` — `Dockerfile`, `docker-compose.yml`, `systemd` unit, online backup script, and [SELF_HOSTING_GUIDE.md](deploy/SELF_HOSTING_GUIDE.md)
- `.github/workflows/release.yml` — Multi-platform build workflow, started by hand (releases are currently made by hand; on ARM boards build from source)

## License

[MIT](LICENSE)
