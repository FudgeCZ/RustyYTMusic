<div align="center">

# 🎵 RustyYTMusic

**A fast, native Windows desktop client for YouTube Music — built in pure Rust with Iced.**

Clean Material 3 / Spotify-inspired layout, dynamic album-art theming, centered synced lyrics, optional music video playback, built-in 5-band EQ, offline downloads, and deep Windows integration — native Rust/Iced UI with no Electron bundle (uses the system WebView2 Runtime ephemerally only for optional Google Sign-In).

[![Release](https://img.shields.io/github/v/release/FudgeCZ/RustyYTMusic?style=flat-square&color=ff4e6a)](https://github.com/FudgeCZ/RustyYTMusic/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/FudgeCZ/RustyYTMusic/ci.yml?branch=main&style=flat-square&label=tests)](https://github.com/FudgeCZ/RustyYTMusic/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-2024%20edition-orange?style=flat-square)](https://www.rust-lang.org/)

</div>

---

## Screenshots

| Home & Material 3 Sidebar | Synced Centered Lyrics | Similar Tracks & Tabs |
| :---: | :---: | :---: |
| ![Home](assets/home.png) | ![Now Playing Lyrics](assets/now-playing-lyrics.png) | ![Similar Tracks](assets/now-playing-similar.png) |

---

## Features

- **Native Rust Performance** — Pure Rust audio decoding (`symphonia` + `cpal`) and GPU-accelerated UI (`iced 0.14` / `wgpu`). Fast startup, tiny memory footprint.
- **YouTube Music Account Sync** — Sign in via an ephemeral **WebView2** popup window (uses the system Microsoft Edge WebView2 Runtime; no persistent Chromium runtime bundled), import from YouTube Music Desktop App, or paste a `Cookie` header if WebView2 isn't installed. Credentials are encrypted locally with **Windows DPAPI** (`%LOCALAPPDATA%\RustyYTMusic\auth.dpapi`).
- **Material 3 Dynamic Colors** — Extracts dominant hues from each album cover and smoothly generates tonal palettes (plus presets like Dark, OLED, Material You, and custom hex accents).
- **Centered Synced Lyrics** — Smoothly animated 60fps scrolling that keeps the active line centered, with per-track and global timing offset controls (`-0.25s` / `Reset` / `+0.25s`).
- **Real-Time Audio-Reactive Visualizer** — Pure-Rust 512-point radix-2 FFT with customizable styles (`Bars`, `Mirror`, `Glow Wave`, `LED Blocks`, `Waveform`), color modes (`Album M3`, `App Accent`, `Rainbow`, `Monochrome`), bar count, height, sensitivity, peak-hold caps, decay speed, and an optional mini strip in the bottom player bar — plus a live preview right in Settings.
- **Apple Music-Style Atmosphere, Motion Presets & Zen Mode (`F11`)** — GPU-cached drifting album-color mesh backdrop, live bass-reactive aura glow, contiguous preload/buffer bar with shimmer on every timeline, selectable `Crisp` / `Snappy` / `Lush` motion presets with a live visual preview in Settings, fixed glass-sheet Now Playing open/close transitions, route/toast/modal glides, heart & play micro-bounces, distraction-free fullscreen **Zen Theater** mode, inertial smooth scrolling, and critically damped spring lyrics.
- **3-Mode Floating Mini Player** — Always-on-top blurred-art glass widget with live mini FFT bars and instant switching between `Compact`, `Expanded` (with synced lyrics), and sleek `Lyric Pill` bar modes.
- **Personal Listening Recap & Stats** — Dedicated **Recap** tab computed 100% locally from your SQLite play history with `7 Days` / `30 Days` / `All Time` filters, KPI streak cards, timezone-aware 7-day & 24-hour listening charts, Top Artists, and Top Tracks.
- **Redesigned Search, Artist & Library** — Spotify-style split Top Result hero + Songs list with shimmer loading skeletons, blurred-banner Artist pages with numbered Popular rows & filterable discography, and Library stats strip with Grid/List toggle.
- **Smart Playback & Auto Song/Video Switching** — Priority queue vs. context queue, smart shuffle/unshuffle, repeat modes, radio autoplay, automatic background discovery of matching `Song ↔ Video` audio variants, and prefetching of the next 2 tracks' streams and artwork.
- **Built-in Audio DSP** — 5-band biquad EQ with presets, crossfade, gapless preloading, loudness normalization (LUFS), playback speed, and sleep timer.
- **Music Video Playback (Optional FFmpeg)** — Plays official music video streams inside Now Playing and Zen Theater. The first time you open a music video without FFmpeg installed, a prompt offers a one-time automatic download of **FFmpeg (~80 MB)** into `%LOCALAPPDATA%\RustyYTMusic\bin\ffmpeg.exe` (or you can continue with audio only).
- **Fast Parallel Stream Resolution** — 20-minute in-memory URL cache plus concurrent multi-client race (`ANDROID_VR`, `IOS`, `TV_EMBEDDED`) with automatic **`yt-dlp`** fallback (checks `PATH` first, then downloads the official `yt-dlp.exe` binary from GitHub Releases to `%LOCALAPPDATA%\RustyYTMusic\bin\` only if direct clients fail).
- **Offline Library & LRU Cache** — Download tracks/playlists locally and cap cache size automatically.
- **Windows Integration** — System tray (minimize-to-tray), global media hotkeys, SMTC media controls, Discord Rich Presence, FluentFlyout-compatible local HTTP bridge (`127.0.0.1:26539`), mini-player window, and custom frameless titlebar.
- **Bilingual UI (Partial)** — English and Czech (Čeština). Core navigation, Home, Explore, Search, and Recap screens are localized; several secondary views, settings, modals, tray labels, and notifications remain partially English.
- **Automatic Background Updates** — Checks GitHub Releases on startup, downloads new installers silently in the background, verifies SHA-256 checksums, and surfaces a one-click **`Restart • vX.Y.Z`** pill in the top bar.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Space` | Play / Pause |
| `←` / `→` | Seek −5s / +5s |
| `↑` / `↓` | Volume +5% / −5% |
| `M` | Mute / Unmute |
| `L` | Like / Unlike current track |
| `Ctrl+K` / `Ctrl+F` | Focus search bar |
| `Ctrl+←` / `Ctrl+→` | Previous / Next track |
| `F11` | Toggle Zen Theater (fullscreen lyrics & visualizer) |
| `Esc` | Exit Zen Theater, or close context menu / popover / Now Playing |

---

## Installation

### Windows Installer (Recommended)
1. Download the latest **`RustyYTMusic-Setup-vX.Y.Z.exe`** from [GitHub Releases](https://github.com/FudgeCZ/RustyYTMusic/releases/latest).
2. Run the installer (Windows 10 1809 / build 17763+ or Windows 11 x64, per-user install — no administrator rights required). If Microsoft Edge WebView2 Runtime is missing, the installer displays a non-blocking hint with the download link (cookie sign-in still works without it).
3. Launch **Rusty YouTube Music** from the Start Menu or Desktop shortcut.
4. On uninstall, an interactive prompt optionally asks whether to delete `%LOCALAPPDATA%\RustyYTMusic\` (defaults to **No**, preserving your data and downloads).

### Portable ZIP
Download **`RustyYTMusic-Portable-vX.Y.Z-x64.zip`**, extract anywhere, and run `rusty-ytmusic.exe`. Note that the portable build currently stores its database, settings, DPAPI credentials, cache, offline downloads, and downloaded helper binaries (`ffmpeg.exe` / `yt-dlp.exe`) in `%LOCALAPPDATA%\RustyYTMusic\` — the same location as the installed build — rather than next to the `.exe`.

---

## Building from Source

### Prerequisites
- Windows 10 (version 1809 / build 17763+) or Windows 11 (x64)
- [Rust](https://rustup.rs/) (stable, edition 2024)
- Optional: [Inno Setup 6](https://jrsoftware.org/isinfo.php) (to build the `.exe` installer)
- Optional runtime tools: Microsoft Edge WebView2 Runtime (for interactive Google Sign-In popup), FFmpeg (~80 MB one-time auto-download on first music video), and `yt-dlp` (auto-downloaded fallback only if direct stream resolution fails)

```powershell
git clone https://github.com/FudgeCZ/RustyYTMusic.git
cd RustyYTMusic

# Run unit tests
cargo test --workspace

# Build release executable
cargo build --release -p rytm-app

# Run
.\target\release\rusty-ytmusic.exe
```

### Build the Windows Installer Locally
```powershell
& "$env:ProgramFiles(x86)\Inno Setup 6\ISCC.exe" /DMyAppVersion=0.7.0 installer\RustyYTMusic.iss
```
The compiled installer is written to `dist\RustyYTMusic-Setup-v0.7.0.exe`.

---

## Automated Releases & Updates

Releases are automated via GitHub Actions ([`.github/workflows/release.yml`](.github/workflows/release.yml)):

1. Bump `version` in `Cargo.toml` (`[workspace.package]`).
2. Commit and push a matching version tag (the workflow verifies the tag matches `Cargo.toml` and fails immediately on mismatch):
   ```powershell
   git tag v0.7.0
   git push origin v0.7.0
   ```
3. GitHub Actions automatically runs tests, builds the release binary, compiles the Inno Setup `.exe` installer + portable `.zip`, and publishes a GitHub Release with generated release notes.
4. Installed copies of RustyYTMusic automatically download the new installer in the background, verify its SHA-256 checksum, and show a **`Restart • vX.Y.Z`** pill in the top bar to apply the update.

---

## Workspace Architecture

| Crate | Purpose |
| :--- | :--- |
| `rytm-core` | Domain models, settings, SQLite database, LRU cache, 2-tier playback queue |
| `rytm-innertube` | YouTube Music InnerTube API client, `SAPISIDHASH` auth, parsers, lyrics, parallel stream resolver |
| `rytm-audio` | Audio playback engine (`symphonia`, `cpal`, `biquad` 5-band EQ, crossfade, normalization) |
| `rytm-windows` | DPAPI credential storage, WebView2 sign-in dialog, tray icon, hotkeys, SMTC, Discord RPC, local HTTP bridge |
| `rytm-app` | Iced 0.14 desktop UI, dynamic Material 3 theming, animations, i18n, update checker, built-in self-test harness |

---

## License

Released under the [MIT License](LICENSE).

> **Disclaimer:** RustyYTMusic is an independent open-source project and is not affiliated with, endorsed by, or sponsored by YouTube or Google LLC.
