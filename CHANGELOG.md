# Changelog

All notable changes to **ColkeApp** are documented in this file.

## [1.1.0] - 2026-12-28

### Added
- **About & Info Tab (`src/ui/about_view.rs`)** with 3 clean sub-tabs directly inside the desktop app:
  - **About & Credits**: App branding (*Colke-Lepaskan*), author info (`Agus Iriawan / @agusiriawan`), MIT license, GitHub links, privacy/safety guarantees, and full open-source acknowledgements (Rust, `eframe`/`egui`, UAD-ng, Google Platform-Tools, `ureq`/`rustls`/`zip`).
  - **Supported Devices**: Interactive searchable brand & ROM compatibility matrix (Xiaomi/HyperOS, Infinix/Tecno/Itel Transsion, Samsung One UI, Oppo/Realme ColorOS, Vivo Funtouch OS, Pixel/Stock, Motorola/Nothing, ASUS/Sony/Honor) with Android API requirements and transparent bootloop-lock lists.
  - **In-App Changelog (*What's New*)**: Built-in release history timeline visible to users without leaving the app.
- **Check for Updates (`Check Updates`)**: Queries GitHub Releases API (`releases/latest`) to notify users whenever a newer ColkeApp release is available.
- Added [SUPPORTED_DEVICES.md](SUPPORTED_DEVICES.md) and linked Supported Devices, Changelog, Credits, and Emergency Recovery FAQ in [README.md](README.md).

## [1.0.0] - 2026-12-28

### Added (6-Pillar Open-Source Foundation)
- **Zero-Friction ADB & Connectivity:**
  - Auto-download official Google Android Platform-Tools (`adb`) directly from Step 1 of the Wizard (macOS, Windows, Linux).
  - Real-time USB hotplug auto-detection watcher (wizard advances automatically when plugging in a phone or tapping Allow).
  - Wireless ADB modal supporting Android 11+ pairing (`adb pair`) and wireless connect (`adb connect`).
- **Multi-Brand Safety & Preset Ecosystem:**
  - Added **Infinix / Tecno / Itel (Transsion XOS/HiOS)** preset and launcher bootloop protection.
  - Added 1-click **UAD-ng Community Database Sync** (1,500+ community package definitions) while strictly preserving ColkeApp bootloop locks.
  - Added **JSON Preset Export & Import** with automatic critical-package sanitization.
- **Bulletproof Backup & Full Restore:**
  - Added automatic `.apk` backup (`adb pull`, including split APKs) before uninstalling 3rd-party packages, enabling **1-click restore** for both system and 3rd-party apps.
- **Global UI/UX Polish:**
  - Live **ID / EN** bilingual switcher and **Dark / Light** theme switcher (persisted in `settings.json`).
  - Shareable **Debloat Complete Summary** dialog with one-click clipboard copy.
- **Cross-Platform CI & Release Infrastructure:**
  - GitHub Actions CI (`ci.yml`) and multi-OS release workflow (`release.yml`) for macOS Apple Silicon, macOS Intel, Windows, and Linux.

## [0.2.0] - 2026-12-28
- Added 5-step **Top Quick Debloat Wizard** (`ADB Engine -> Detect Phone -> USB Debugging -> Support Check -> Quick Debloat`).
- Redesigned UI with refined dark slate palette, vector `Painter` icons, 4-card KPI strip, 2-column preset cards, package sorting, preset caching, and dimmed modal backdrop.

## [0.1.0] - 2026-12-28
- Initial pure-Rust (`eframe`/`egui`) macOS desktop debloater with device compatibility diagnostics, HyperOS 3 bootloop protection, GetApps auto-install game detection, presets, and persistent device history + restore.
