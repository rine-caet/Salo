<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/brand/salo-lockup-dark.svg" />
    <img src="docs/brand/salo-lockup-light.svg" alt="Salo" height="64" />
  </picture>
</h1>

**Salo** is a privacy-first, self-hosted calorie, macro, and nutrition tracker inspired by Cronometer and MyFitnessPal—zero paywalls, zero third-party data harvesting, and complete data ownership.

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

### 2. Migrate to Another Machine

```bash
./deploy/pack-bundle.sh --include-binary
# Copy salo-server-bundle.tar.gz to your new PC or SBC, then:
tar -xzf salo-server-bundle.tar.gz && cd salo && ./install.sh
```

Open **`http://127.0.0.1:8080`** (or your Tailscale HTTPS URL) to create your first Admin account.

## Project Structure

- `crates/salo-core` — Shared pure-Rust science, unit conversions, and validation
- `crates/salo-server` — Axum REST API, SQLite migrations, seed catalog, and embedded UI
- `web/` — Svelte 5 + Vite + Tailwind PWA frontend with IndexedDB offline queue
- `src-tauri/` — Tauri v2 native desktop & Android wrapper
- `deploy/` — `Dockerfile`, `docker-compose.yml`, `systemd` unit, online backup script, and [SELF_HOSTING_GUIDE.md](deploy/SELF_HOSTING_GUIDE.md)
- `.github/workflows/release.yml` — Automated multi-platform builds (`x86_64`, `aarch64` ARM boards, Windows, Android `.apk`)
