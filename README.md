# ColkeApp — Safe, Fast Android Debloater Desktop App

[![CI](https://github.com/agusiriawan/colkeapp/actions/workflows/ci.yml/badge.svg)](https://github.com/agusiriawan/colkeapp/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/agusiriawan/colkeapp?include_prereleases&label=Release)](https://github.com/agusiriawan/colkeapp/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-34d399.svg)](LICENSE)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust%20%2B%20egui-38bdf8.svg)](https://www.rust-lang.org/)

**ColkeApp (*Colke-Lepaskan*)** is a lightweight, 100% pure-Rust desktop studio (**macOS, Windows, and Linux**) for safely debloating, optimizing, and controlling Android **Smartphones, Tablets, STB / Android TV boxes, and Car Head Units** via ADB — **no root, no unlocked bootloader, and full 1-click restore**.

> **Bahasa Indonesia:** Aplikasi desktop ringan (100% Rust) untuk mengecek kesiapan debloat **HP Android, Tablet, STB / Android TV, hingga Car Head Unit (Android 14 · 9"/10")**, menghapus iklan/game/bloatware secara aman tanpa root, dilengkapi **Adaptive Device Preview + Live Remote & `scrcpy`**, **Car Head Unit Critical Shield**, menu **`Help / Panduan`**, **7 Tools Performa**, **Victory KPI *"Anda Menang Banyak!!"***, auto-backup `.apk`, dan **1-click restore**.

**Quick Links:** [Download Releases (v1.8.2)](https://github.com/agusiriawan/colkeapp/releases) • [AppX Storefront](https://appx.reatoz.com/apps/colkeapp) • [Community Presets](community-presets/) • [Supported Devices](SUPPORTED_DEVICES.md) • [Changelog](CHANGELOG.md) • [Contributing](CONTRIBUTING.md) • [Report Bug / Request Preset](https://github.com/agusiriawan/colkeapp/issues)

---

## Screenshots (v1.7.0 Studio UI)

| Device Diagnostics, Victory KPI & Smartphone Stage | Car Head Unit Debloater, 9"/10" Frame & Critical Shield |
|---|---|
| ![ColkeApp v1.7.0 Device Diagnostics & Victory KPI](docs/screenshots/overview.png) | ![ColkeApp v1.7.0 Car Head Unit Debloater & Critical Shield](docs/screenshots/car_head_unit.png) |
| **Multi-Brand Quick Presets, UAD-ng Sync & Tablet Stage** | **Package Manager, Bootloop Guard & Live Remote (Forest Dark)** |
| ![ColkeApp v1.7.0 Quick Presets & Tablet Stage](docs/screenshots/presets.png) | ![ColkeApp v1.7.0 Package Manager & Live Remote](docs/screenshots/packages.png) |
| **7-Tool Performance Suite & STB / Android TV Stage** | **Dedicated Help / Panduan Setup Guide & Standby Preview** |
| ![ColkeApp v1.7.0 Performance Suite & STB Stage](docs/screenshots/tools.png) | ![ColkeApp v1.7.0 Help & Panduan Setup Guide](docs/screenshots/help.png) |
| **Victory KPI ("Anda Menang Banyak!!"), Snapshot Diff & 1-Click Restore** | |
| ![ColkeApp v1.7.0 History, Victory KPI & 1-Click Restore](docs/screenshots/history.png) | |

---

## Core Highlights (v1.7.0)

1. **Adaptive Hardware Stage, Live Remote & 1-Click `scrcpy`**
   - Persistent left hardware preview automatically adapts its vector chassis, labels, and layout to the connected device: **Smartphone**, **Landscape/Portrait Tablet**, **9"/10" Double-DIN Car Head Unit** (with interactive left capacitive touch strip `⏻` / `⌂` / `◀` / `+` / `−`), and **16:9 TV + HDMI + Physical STB Box**.
   - Built-in **Live Remote** screen mirror with direct mouse tap/click, drag/swipe, hardware navigation dock (`Back`, `Home`, `Recents`, `Power`, `Rotate`, `PNG` snapshot), keyboard text send, and 1-click **`scrcpy` (60fps)** launch.
   - **Auto-Download Official Google ADB (`platform-tools`)**, real-time USB hotplug watcher, and built-in Android 11–15 **Wireless ADB (Wi-Fi Pair & Connect)**.

2. **Car Head Unit Debloater & Critical Hardware Shield** *(New in v1.7.0!)*
   - Dedicated presets and diagnostics for Android Automotive / Car Head Units (Pioneer, FYT, TS10, 9"/10" Android 14 units with 8GB/128GB, dual USB, and video out).
   - **Car Head Unit Critical Shield** hard-locks essential driving and hardware packages so they can never be removed accidentally: **Apple CarPlay / ZLink / CarLink / TLink / SpeedPlay**, **Android Auto**, **FM Radio & DSP**, **Bluetooth Hands-Free**, **Steering Wheel Control (SWC)**, **CANBUS**, **GPS & Offline Maps**, and **Video Out**.

3. **Dedicated `Help / Panduan` Setup Menu** *(New in v1.7.0!)*
   - Top-level guided onboarding tab with **3 live readiness cards** (Computer ADB Engine, Device Connection, Safety & Auto-Backup), **7 brand & Car Head Unit setup tabs** (including in-car **Phone Hotspot Wi-Fi ADB** and **Dual-USB OTG** mode instructions), plus a 4-step workflow checklist.

4. **Curated Multi-Brand Quick Presets + UAD-ng Community Sync**
   - Safe presets out of the box for **Xiaomi / Redmi / POCO (HyperOS 2 & 3 / MIUI)**, **Infinix / Tecno / Itel (Transsion XOS/HiOS)**, **Samsung One UI**, **Oppo / Realme / OnePlus (ColorOS)**, **Vivo / iQOO (Funtouch OS)**, **Car Head Units**, **Google & Microsoft Light Clean**, and **Universal Games & Partner Bloat**.
   - **1-Click UAD-ng Sync** loads 1,500+ community package definitions from [Universal Android Debloater Next Generation](https://github.com/Universal-Debloater-Alliance/universal-android-debloater-next-generation), plus shareable auto-sanitized `.json` presets.

5. **7-Tool Android Performance & Maintenance Suite (Non-Root)**
   - **Quick Boost:** Animation Speed Tuner (`0.0x` / `0.5x` / `1.0x`), 1-click **Private DNS Ad-Blocker** (`AdGuard DNS`, `Cloudflare`, `Quad9`), and **ART App Booster (`bg-dexopt-job`)**.
   - **App Hibernate**, **Thermal & CPU Health Monitor**, **Cache Cleaner (`pm trim-caches` + external caches)**, **Memory / RAM Optimizer**, **Largest Media Cleaner** (with PC preview & auto-backup), and **Deep Junk Cleaner**.

6. **"Anda Menang Banyak!!" Victory KPI Dashboard, Snapshot Diff & 1-Click Restore**
   - Tracks cumulative storage reclaimed, bloatware packages removed, cache/junk purged, and RAM freed per device or across all saved devices, complete with rank tiers, real-world photo/video equivalents, and shareable summary cards.
   - **Bootloop Guard & Active-Usage Warning** (`usagestats`), **Dry Run (Simulation)** mode, **Snapshot Diff (`Before vs Now`)**, persistent offline device history, **Full `.zip` Backup Export/Import**, and **Auto-Backup `.apk` + 1-click restore** for both system and 3rd-party apps.

7. **Studio UI Themes, Bilingual UX & Smart Update Notifications**
   - Instant **Sage Light / Forest Dark** studio theme toggle and **ID / EN** language switcher.
   - Built-in **What's New / Changelog**, **Supported Devices** matrix, **Automatic Update Notifications** (supporting optional and mandatory update policies), and privacy-respecting bug reporting.

---

## Supported Devices

ColkeApp supports **any Android 5.0+ device** with USB Debugging or Wireless ADB enabled (Android 9.0+ recommended for 1-click system restore, Android 11+ for Wireless ADB Pairing) across **Smartphones, Tablets, Android TV / STB boxes, and Car Head Units**. Dedicated presets and bootloop locks are included for **Xiaomi/HyperOS**, **Infinix/Tecno/Itel (Transsion)**, **Samsung One UI**, **Oppo/Realme/OnePlus**, **Vivo/iQOO**, **Car Head Units (Pioneer/FYT/TS10)**, and **Google Pixel/Stock**.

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
> Windows Defender SmartScreen may show *"Windows protected your PC"* on a freshly built open-source `.exe`. Click **More info → Run anyway** (you can verify the SHA-256 hash against `SHA256SUMS.txt` or inspect the transparent GitHub Actions build log first). If your Android device is not detected on Windows, install your brand's official [Android OEM USB Driver](https://developer.android.com/studio/run/oem-usb) or use **Wi-Fi ADB**.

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
- **Transparent Anonymous Bug Tracker (Opt-Out):** Official release builds include anonymous crash, ADB/debloat error, and ROM compatibility diagnostics powered by self-hosted **[Metri](https://metri.reatoz.com)**, plus an in-app **Report Bug / Feedback** dialog. ColkeApp **never** transmits ADB device serial numbers, IMEI, emails, phone files, LAN IPs, or local computer usernames (all scrubbed automatically with an opaque anonymous `install_id`), and you can disable telemetry anytime with 1 click in **What's New → Privacy & Bug Tracker**. Self-compiled source builds have telemetry disabled unless `COLKEAPP_METRI_KEY` is provided at compile time (GitHub Releases inject `secrets.METRI_INGEST_KEY` automatically on every `v*` tag).
- **Optional Network Calls:** Automatic update checks query GitHub's public Releases API (and Metri update policy when enabled); other network calls happen *only* when you explicitly click **Download ADB**, **Sync UAD-ng**, or **Report Bug**.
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

See **[CHANGELOG.md](CHANGELOG.md)** or view the **What's New** tab directly inside ColkeApp.

## Credits & Acknowledgements
- **Author:** Agus Iriawan ([@agusiriawan](https://github.com/agusiriawan))
- Built with **[Rust](https://www.rust-lang.org/)** and **[eframe / egui](https://github.com/emilk/egui)** by Emil Ernerfeldt
- Optional community package database powered by **[Universal Android Debloater Next Generation (UAD-ng)](https://github.com/Universal-Debloater-Alliance/universal-android-debloater-next-generation)**
- ADB powered by **[Google Android Platform-Tools](https://developer.android.com/tools/releases/platform-tools)**
- Crates: `ureq`, `rustls` (`ring`), `zip`, `serde`, `chrono`, `dirs`

## Contributing & License
Pull requests for new brand presets, Car Head Unit safety rules, and translations are welcome! See **[CONTRIBUTING.md](CONTRIBUTING.md)**.

Licensed under the **[MIT License](LICENSE)**.
