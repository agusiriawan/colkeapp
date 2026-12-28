# ColkeApp — Safe, Fast Android Debloater Desktop App

[![CI](https://github.com/agusiriawan/colkeapp/actions/workflows/ci.yml/badge.svg)](https://github.com/agusiriawan/colkeapp/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/agusiriawan/colkeapp?include_prereleases&label=Release)](https://github.com/agusiriawan/colkeapp/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-34d399.svg)](LICENSE)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust%20%2B%20egui-38bdf8.svg)](https://www.rust-lang.org/)

**ColkeApp** is a lightweight, 100% pure-Rust desktop application (**macOS, Windows, and Linux**) for safely debloating Android phones via ADB — **no root, no unlocked bootloader, and full 1-click restore**.

> **Bahasa Indonesia:** Aplikasi desktop ringan (100% Rust) untuk mengecek kesiapan debloat HP Android, menghapus game/iklan/bloatware bawaan secara aman tanpa root, lengkap dengan Quick Debloat Wizard 5-langkah, preset multi-brand, auto-backup `.apk`, dan history perangkat + 1-click restore.

---

## Core Highlights (6 Pillars)

1. **5-Step Top Quick Debloat Wizard & Zero-Friction ADB**
   - Guides you step by step: **ADB Engine → Detect Phone → USB Debugging → Support Check → Quick Debloat**.
   - **Auto-Download Official Google ADB (`platform-tools`)** in 1 click if ADB is not installed on your computer.
   - **Real-Time USB Hotplug Auto-Detection**: Wizard automatically updates as soon as you plug in a USB cable or tap *Allow* on your phone.
   - **Wireless ADB (Wi-Fi Debugging)**: Built-in Android 11+ `adb pair` & `adb connect` modal — no USB data cable required.

2. **Device Debloat Support Scanner**
   - Checks ADB authorization, Android SDK/API & `install-existing` restore support, Package Manager (`pm`) access, MDM/Device Owner locks, Multi-User / Dual Apps (`XSpace`), ROM flavor, and internal storage health.

3. **Curated Multi-Brand Quick Presets + UAD-ng Community Sync**
   - Out-of-the-box safe presets for:
     - **Xiaomi / Redmi / POCO (HyperOS 2 & 3 / MIUI)** — including **Anti-Game & Auto-Install Killer** (detects games silently installed by GetApps!) and **Safe Clean (MSA Ads, Analytics, Wallpaper Carousel/Glance)**
     - **Infinix / Tecno / Itel (Transsion XOS / HiOS)** — AHA Games, Phoenix Browser, Palm Store, Carlcare
     - **Samsung One UI**, **Oppo / Realme / OnePlus (ColorOS)**, **Vivo / iQOO (Funtouch OS)**
     - **Google & Microsoft Light Clean** & **Universal Games & Partner Bloat**
   - **1-Click UAD-ng Sync**: Optionally sync 1,500+ community package definitions from [Universal Android Debloater Next Generation](https://github.com/Universal-Debloater-Alliance/universal-android-debloater-next-generation).
   - **Shareable JSON Presets**: Export your custom preset to `.json` and share it with friends or the community, or import presets safely (critical packages are stripped automatically).

4. **Bootloop Protection & Active-Usage Guard**
   - Critical system packages (`com.miui.securitycenter`, `com.xiaomi.finddevice`, `com.miui.global.packageinstaller`, `com.xiaomi.ugd`, `com.miui.home`, `com.lbe.security.miui`, `com.miui.daemon`, `com.xiaomi.joyose`, OEM launchers, Play Services, Google Authenticator, etc.) are **hard-locked**.
   - Reads real Android usage stats (`usagestats`) and warns you before removing apps you actively use!
   - Includes **Dry Run (Simulation)** mode to test safely without modifying your phone.

5. **Auto-Backup `.apk` + Persistent Device History & 1-Click Restore**
   - Every phone scanned or debloated is saved to persistent history (`history.json`) — browse past devices even when offline.
   - Automatically pulls `.apk` backups (including split APKs) for 3rd-party packages before uninstalling, enabling **1-click restore for BOTH system and 3rd-party apps**.
   - Export clean Markdown reports (`.md`) with exact restore commands.

6. **Bilingual (ID / EN), Dark / Light Mode & Shareable Summary**
   - Switch between **Bahasa Indonesia / English** and **Dark / Light** theme live from the top bar.
   - Clean completion summary modal with 1-click clipboard copy.

---

## Download & Installation

### Prebuilt Releases (macOS, Windows, Linux)
Download the latest release for your OS from the **[GitHub Releases](https://github.com/agusiriawan/colkeapp/releases)** page:
- **macOS (Apple Silicon / Intel):** `ColkeApp-vX.Y.Z-macos-arm64.dmg` or `x64.dmg`
- **Windows (x64):** `ColkeApp-vX.Y.Z-windows-x64.zip`
- **Linux (x64):** `ColkeApp-vX.Y.Z-linux-x64.tar.gz`

> **macOS Gatekeeper Note (Unsigned Open-Source App):**
> Because this open-source build is ad-hoc signed rather than Apple-notarized, macOS may show *"ColkeApp cannot be verified"*. After dragging `ColkeApp.app` to Applications, run once in Terminal:
> ```bash
> xattr -cr /Applications/ColkeApp.app
> ```
> Then open `ColkeApp.app` normally.

---

## Build from Source

Requires Rust 1.85+ (`rustup` recommended):

```bash
git clone https://github.com/agusiriawan/colkeapp.git
cd colkeapp

# Run unit tests
cargo test

# Run GUI directly
cargo run --release

# Or run CLI diagnostic check against connected device
cargo run --release -- --check
```

### Package macOS `.app` Bundle
```bash
chmod +x scripts/bundle_macos.sh
./scripts/bundle_macos.sh
open dist/ColkeApp.app
```

---

## Safety & Transparency Disclaimer
- ColkeApp operates strictly over standard **ADB (`pm uninstall --user 0` / `pm disable-user`)** — it **never requires root**, **never unlocks your bootloader**, and **never modifies read-only system partitions** (`/system`, `/product`, `/vendor`).
- System apps removed for User 0 can be restored anytime via ColkeApp's **History → Restore** button (`cmd package install-existing`) or a factory reset.
- Always review the confirmation list before executing, and use **Dry Run** if you want to preview first.

## Contributing & License
Pull requests for new brand presets, bootloop-safety rules, and translations are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md).

Licensed under the [MIT License](LICENSE).
