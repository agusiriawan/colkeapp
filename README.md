# ColkeApp — Safe, Fast Android Debloater Desktop App

[![CI](https://github.com/agusiriawan/colkeapp/actions/workflows/ci.yml/badge.svg)](https://github.com/agusiriawan/colkeapp/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/agusiriawan/colkeapp?include_prereleases&label=Release)](https://github.com/agusiriawan/colkeapp/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-34d399.svg)](LICENSE)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust%20%2B%20egui-38bdf8.svg)](https://www.rust-lang.org/)

**ColkeApp (*Colke-Lepaskan*)** is a lightweight, 100% pure-Rust desktop application (**macOS, Windows, and Linux**) for safely debloating Android phones via ADB — **no root, no unlocked bootloader, and full 1-click restore**.

> **Bahasa Indonesia:** Aplikasi desktop ringan (100% Rust) untuk mengecek kesiapan debloat HP Android, menghapus game/iklan/bloatware bawaan secara aman tanpa root, lengkap dengan Quick Debloat Wizard 5-langkah, preset multi-brand, auto-backup `.apk`, history perangkat + 1-click restore, serta info **Supported Devices**, **Changelog**, dan **Cek Update** langsung di dalam aplikasi.

**Quick Links:** [Download Releases](https://github.com/agusiriawan/colkeapp/releases) • [Community Presets](community-presets/) • [Supported Devices](SUPPORTED_DEVICES.md) • [Changelog](CHANGELOG.md) • [Contributing](CONTRIBUTING.md) • [Report Bug / Request Preset](https://github.com/agusiriawan/colkeapp/issues)

---

## Screenshots

| Quick Debloat Wizard & Device Check | Quick Presets & Package Manager |
|---|---|
| ![ColkeApp Device Check & Wizard](docs/screenshots/overview.png) | ![ColkeApp Quick Presets](docs/screenshots/presets.png) |
| ![ColkeApp Package Manager & Sizes](docs/screenshots/packages.png) | ![ColkeApp Tools — Cache, RAM & Media Cleaner](docs/screenshots/tools.png) |
| ![ColkeApp History & Snapshot Diff](docs/screenshots/history.png) | |

---

## Core Highlights (6 Pillars)

1. **5-Step Top Quick Debloat Wizard & Zero-Friction ADB**
   - Guides you step by step: **ADB Engine → Detect Phone → USB Debugging → Support Check → Quick Debloat**.
   - **Auto-Download Official Google ADB (`platform-tools`)** in 1 click if ADB is not installed on your computer.
   - **Per-Brand USB Debugging Guide** built into Wizard Steps 2 & 3 (Xiaomi/HyperOS, Samsung, Oppo/Realme, Vivo/iQOO, Infinix/Tecno/Itel, Pixel + Windows USB Driver link).
   - **Real-Time USB Hotplug Auto-Detection**: Wizard automatically updates as soon as you plug in a USB cable or tap *Allow* on your phone.
   - **Wireless ADB (Wi-Fi Debugging)**: Built-in Android 11+ `adb pair` & `adb connect` modal — no USB data cable required.

2. **Device Debloat Support Scanner**
   - Checks ADB authorization, Android SDK/API & `install-existing` restore support, Package Manager (`pm`) access, MDM/Device Owner locks, Multi-User / Dual Apps (`XSpace`), ROM flavor, and internal storage health.

3. **Curated Multi-Brand Quick Presets + UAD-ng Community Sync**
   - Out-of-the-box safe presets for **Xiaomi / Redmi / POCO (HyperOS 2 & 3 / MIUI)**, **Infinix / Tecno / Itel (Transsion XOS/HiOS)**, **Samsung One UI**, **Oppo / Realme / OnePlus (ColorOS)**, **Vivo / iQOO (Funtouch OS)**, **Google & Microsoft Light Clean**, and **Universal Games & Partner Bloat**.
   - **1-Click UAD-ng Sync**: Optionally sync 1,500+ community package definitions from [Universal Android Debloater Next Generation](https://github.com/Universal-Debloater-Alliance/universal-android-debloater-next-generation).
   - **Shareable JSON Presets**: Export & import `.json` presets safely (bootloop-critical packages are stripped automatically).

4. **Bootloop Protection & Active-Usage Guard**
   - Critical OEM & Android packages are **hard-locked** against accidental removal (see [SUPPORTED_DEVICES.md](SUPPORTED_DEVICES.md)).
   - Reads Android usage stats (`usagestats`) and warns before removing apps you actively use, plus a **Dry Run (Simulation)** mode.

5. **APK Size Estimator, Snapshot Diff, Full `.zip` Backup & 1-Click Restore**
   - Displays **APK & native footprint (MB/GB)** per package with **Largest Size** sorting and **Estimated Space Freed** in the shareable completion card.
   - **Snapshot Diff (`Before vs Now`)** detects apps or games auto-installed silently after your first scan, with 1-click **Select in Packages**.
   - Every phone scanned or debloated is saved to persistent history (`history.json`), browsable even offline, with **Full Backup Export/Import (`.zip`)** for moving to a new computer.
   - Automatically pulls `.apk` backups (including split APKs) for 3rd-party apps before uninstalling, enabling **1-click restore for both system and 3rd-party apps**, plus Markdown report export.

6. **Device Tools Suite (Cache, Memory & Largest Media Cleaner)** *(New in v1.3.0!)*
   - **Cache Cleaner:** 1-click safe internal app cache purge (`pm trim-caches`) + external cache & `.thumbnails` cleaner with before/after storage reclaimed.
   - **Memory Cleaner (RAM):** Live RAM meter, 1-click `am kill-all` background optimizer, and top RAM-consuming app list for selective `am force-stop` with system process locks.
   - **Largest Media Cleaner (Photos / Images / Videos):** Lists your largest photos & videos with exact **Last Accessed** date & relative age, quick **Preview on PC**, **Auto-Backup to PC before delete**, and MediaStore rescan.

7. **Global UX, Community Presets, In-App Info & Update Checker**
   - Live **ID / EN** language switcher and **Dark / Light** theme switcher.
   - Ready-to-import community presets in [`community-presets/`](community-presets/) (`xiaomi-hyperos-antigame-id.json`, `xiaomi-hyperos-safe-clean.json`, `infinix-tecno-transsion-clean.json`, `samsung-oneui-safe-clean.json`).
   - Built-in **About & Credits**, searchable **Supported Devices** matrix, **In-App Changelog**, **Check for Updates**, and shareable completion summary card.

---

## Supported Devices

ColkeApp supports **any Android 5.0+ device** with USB Debugging enabled (Android 9.0+ recommended for 1-click system restore, Android 11+ for Wireless ADB). Dedicated presets and bootloop locks are included for **Xiaomi/HyperOS**, **Infinix/Tecno/Itel (Transsion)**, **Samsung One UI**, **Oppo/Realme/OnePlus**, **Vivo/iQOO**, and **Google Pixel/Stock**.

See the full compatibility table and verified hardware reports in **[SUPPORTED_DEVICES.md](SUPPORTED_DEVICES.md)**.

---

## Download & Installation

Download prebuilt binaries (~7–10 MB) + `SHA256SUMS.txt` from **[GitHub Releases](https://github.com/agusiriawan/colkeapp/releases)**:
- **macOS (Apple Silicon / Intel):** `ColkeApp-vX.Y.Z-macos-arm64.dmg` or `x64.dmg`
- **Windows (x64):** `ColkeApp-vX.Y.Z-windows-x64.zip`
- **Linux (x64):** `ColkeApp-vX.Y.Z-linux-x64.tar.gz`
- **Checksums:** `SHA256SUMS.txt` (verify integrity with `shasum -a 256 -c SHA256SUMS.txt` on macOS/Linux or `Get-FileHash` in Windows PowerShell)

> **macOS Gatekeeper Note (Unsigned Open-Source App):**
> Because this open-source build is ad-hoc signed rather than Apple-notarized, macOS may show *"ColkeApp cannot be verified"*. After dragging `ColkeApp.app` to Applications, run once in Terminal:
> ```bash
> xattr -cr /Applications/ColkeApp.app
> ```
> Then open `ColkeApp.app` normally.

> **Windows SmartScreen Note (Unsigned Open-Source Binary):**
> Windows Defender SmartScreen may show *"Windows protected your PC"* on a freshly built open-source `.exe`. Click **More info → Run anyway** (you can verify the SHA-256 hash against `SHA256SUMS.txt` or inspect the transparent GitHub Actions build log first). If your Android phone is not detected on Windows, install your brand's official [Android OEM USB Driver](https://developer.android.com/studio/run/oem-usb) or use **Wi-Fi ADB**.

---

## Build from Source

Requires Rust 1.85+ (`rustup` recommended):

```bash
git clone https://github.com/agusiriawan/colkeapp.git
cd colkeapp

# Run unit tests & lints
cargo test
cargo clippy --all-targets -- -D warnings

# Run GUI directly
cargo run --release

# Or run read-only CLI diagnostic check
cargo run --release -- --check
```

### Package macOS `.app` Bundle
```bash
chmod +x scripts/bundle_macos.sh
./scripts/bundle_macos.sh
open dist/ColkeApp.app
```

---

## Safety, Privacy & Emergency Recovery
- **Transparent Anonymous Bug Tracker (Opt-Out):** Official release builds include anonymous crash, ADB/debloat error, and ROM compatibility diagnostics powered by self-hosted **[Metri](https://metri.reatoz.com)**, plus an in-app **Report Bug / Feedback** dialog. ColkeApp **never** transmits ADB device serial numbers, IMEI, emails, phone files, LAN IPs, or local computer usernames (all scrubbed automatically with an opaque anonymous `install_id`), and you can disable telemetry anytime with 1 click in **About & Info → Privacy & Bug Tracker**. Self-compiled source builds have telemetry disabled unless `COLKEAPP_METRI_KEY` is provided at compile time (GitHub Releases inject `secrets.METRI_INGEST_KEY` automatically on every `v*` tag).
- **Optional Network Calls:** Automatic update checks query only GitHub's public Releases API (toggleable in About); other network calls happen *only* when you explicitly click **Download ADB**, **Sync UAD-ng**, or **Report Bug**.
- **Non-Root & Reversible:** Uses standard ADB `--user 0` commands without modifying read-only system partitions.
- **Manual Restore Command (if ever needed):**
  ```bash
  # Restore a system package
  adb shell cmd package install-existing <package.name>
  # Re-enable a disabled package
  adb shell pm enable --user 0 <package.name>
  ```

---

## Changelog

See **[CHANGELOG.md](CHANGELOG.md)** or view the **Changelog** tab directly inside ColkeApp.

## Credits & Acknowledgements
- **Author:** Agus Iriawan ([@agusiriawan](https://github.com/agusiriawan))
- Built with **[Rust](https://www.rust-lang.org/)** and **[eframe / egui](https://github.com/emilk/egui)** by Emil Ernerfeldt
- Optional community package database powered by **[Universal Android Debloater Next Generation (UAD-ng)](https://github.com/Universal-Debloater-Alliance/universal-android-debloater-next-generation)**
- ADB powered by **[Google Android Platform-Tools](https://developer.android.com/tools/releases/platform-tools)**
- Crates: `ureq`, `rustls` (`ring`), `zip`, `serde`, `chrono`, `dirs`

## Contributing & License
Pull requests for new brand presets, bootloop-safety rules, and translations are welcome! See **[CONTRIBUTING.md](CONTRIBUTING.md)**.

Licensed under the **[MIT License](LICENSE)**.
