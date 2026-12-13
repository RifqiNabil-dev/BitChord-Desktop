<div align="center">
  <img src="src-tauri/icons/icon.png" alt="BitChord Desktop Logo" width="110" />
  <h1>BitChord Desktop</h1>
  <p><strong>A modern, lightweight Windows music player with layered frosted-glass aesthetics inspired by Apple Music.</strong></p>
  <p>
    A clean-room <strong>Android-to-Rust</strong> desktop port of
    <a href="https://github.com/kushagrasinghx/BitChord"><strong>kushagrasinghx/BitChord</strong></a>,
    rebuilt from the ground up with <strong>Rust</strong> and <strong>Tauri v2</strong> for native Windows performance.
  </p>

  <p>
    <a href="https://github.com/RifqiNabil-dev/BitChord-Desktop/releases/latest">
      <img src="https://img.shields.io/github/v/release/RifqiNabil-dev/BitChord-Desktop?style=flat-square&color=fa2d48" alt="Latest Release" />
    </a>
    <a href="https://github.com/RifqiNabil-dev/BitChord-Desktop/releases/latest">
      <img src="https://img.shields.io/github/downloads/RifqiNabil-dev/BitChord-Desktop/total?style=flat-square&color=1d7afc" alt="Downloads" />
    </a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%20%2F%2011%20(x64)-0078D6?style=flat-square&logo=windows" alt="Platform Windows" />
    <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri%20v2-orange?style=flat-square&logo=rust" alt="Built with Rust & Tauri v2" />
    <a href="LICENSE">
      <img src="https://img.shields.io/github/license/RifqiNabil-dev/BitChord-Desktop?style=flat-square" alt="License GPL-3.0" />
    </a>
  </p>

  <p>
    <a href="https://github.com/RifqiNabil-dev/BitChord-Desktop/releases/latest"><strong>Download Latest Installer (.exe)</strong></a>
    ·
    <a href="#-features">Features</a>
    ·
    <a href="#-screenshots">Screenshots</a>
    ·
    <a href="#-building-from-source">Build from Source</a>
  </p>

  <br />
  <img src="docss/screenshots/hero-home.png" alt="BitChord Desktop Home View" width="100%" />
</div>

---

## ✨ Features

### 🎵 Native Audio Engine & DSP
- **Pure Rust Audio Pipeline:** Built on `Symphonia`, `Opus`, and native Windows **WASAPI** (`cpal`) with a lock-free ring buffer for gapless, glitch-free playback across **FLAC, ALAC, AAC, MP3, OGG, Opus, and PCM**.
- **Zero-Touch Bypass:** Bit-exact audio path when DSP processing is bypassed, plus real-time **Stats for Nerds / Audio Pipeline** telemetry.
- **Built-in DSP Suite:** Dynamic WASAPI output device switching without restarting, 7-band IIR biquad Equalizer with presets, equal-power crossfade, loudness normalization, skip silence, and stereo balance.

### 🌐 Streaming, Lossless Add-ons & Local Library
- **YouTube Music Integration:** Full catalog browsing (Home, New & Explore, Search, Albums, Artists, Playlists, Moods & Genres) with native incognito WebView2 sign-in and multi-account switching.
- **External Lossless Add-ons:** Compatible with the [kushagrasinghx/BitChord](https://github.com/kushagrasinghx/BitChord) remote Stremio-style HTTP/JSON `manifest.json` add-on ecosystem, featuring priority ordering, lossless stream verification, and seamless automatic fallback.
- **Spotify Library Sync:** Native sign-in (no browser extension required) to import and sync your Spotify playlists and Liked Songs locally.
- **Local & Network Music:** Index and play audio directly from local Windows folders, **SMB shares**, and **WebDAV** servers with embedded metadata and artwork extraction.

### 🎨 Visuals, Lyrics & Integrations
- **Layered Frosted-Glass UI:** Native Windows 11 Mica/Acrylic aesthetic with Dark, Light, and System themes, crisp WebView2 zoom scaling (70%–130%), and English / Indonesian localization.
- **Ambient Now Playing & Karaoke Lyrics:** Dynamic color palette mesh backdrop extracted from cover art, animated cover artwork support, and parallel multi-provider synced lyrics (word-synced TTML, Enhanced LRC, line-synced LRC, and plain lyrics) with live sync offset adjustment.
- **Listen Together:** Real-time synchronized listening rooms (`BC-XXXX`) over WebSocket (includes a standalone self-hostable `relay-server/`).
- **Windows & Discord Native:** Windows SMTC media controls, System Tray support, Discord Rich Presence (with Hi-Res/Lossless quality badge), yearly **Replay** listening stats, and structured JSON backup/restore.

---

## 📸 Screenshots

| Full-Screen Now Playing & Word-Synced Lyrics | Artist & Album Details |
| :---: | :---: |
| ![Now Playing & Lyrics](docss/screenshots/now-playing-lyrics.png) | ![Artist & Album View](docss/screenshots/album-or-artist.png) |

| Lossless Add-ons & Audio Pipeline | Audio DSP & Equalizer Settings |
| :---: | :---: |
| ![Add-on Manager](docss/screenshots/addons-and-stats.png) | ![DSP Settings](docss/screenshots/settings-dsp.png) |

---

## 📦 Installation

### Windows Installer (Recommended)
1. Download the latest **`BitChord_<version>_x64-setup.exe`** from the [Releases](https://github.com/RifqiNabil-dev/BitChord-Desktop/releases/latest) page.
2. Run the installer and follow the setup wizard.

### System Requirements
- **OS:** Windows 10 (1809+) or Windows 11 (64-bit / x64)
- **Runtime:** Microsoft Edge WebView2 Runtime (pre-installed on Windows 11)

---

## ⌨️ Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Space` | Play / Pause |
| `Ctrl + →` / `Ctrl + ←` | Next / Previous track |
| `Ctrl + ↑` / `Ctrl + ↓` | Volume Up / Down |
| `Ctrl + F` or `/` | Focus Search bar |
| `Ctrl + +` / `Ctrl + -` | Zoom UI In / Out |
| `Esc` | Close Now Playing, modal, or side panel |

---

## 🏗️ Architecture

BitChord Desktop is structured as a Cargo virtual workspace enforcing **Strict Core Isolation**:

- **`crates/bitchord-core/`** — 100% pure Rust library (UI- and OS-window-agnostic) handling InnerTube, remote add-ons, Spotify sync, Symphonia + WASAPI audio/DSP, SQLite + DPAPI storage, lyrics, palette extraction, Discord RPC, and Listen Together.
- **`crates/bitchord-cli/`** — Lightweight headless diagnostic CLI (`bitchord info`, `search`, `addon`, `lyrics`, `play`).
- **`src-tauri/`** — Thin Tauri v2 Windows adapter (IPC commands, SMTC, System Tray, frameless window vibrancy, and hardened Inno Setup auto-updater).
- **`ui/`** — React 19 + TypeScript + Vite + Tailwind CSS v4 frontend rendered in WebView2.
- **`relay-server/`** — Standalone ultra-light Rust (`axum`) WebSocket relay for **Listen Together** (Docker-ready).

---

## 🛠️ Building from Source

### Prerequisites
- [Rust](https://rustup.rs/) (1.82+) with MSVC toolchain (Visual Studio Build Tools)
- [Node.js](https://nodejs.org/) (20+)
- *(Optional, for building the installer)* [Inno Setup 6](https://jrsoftware.org/isinfo.php)

### Development & Release Build
```powershell
# 1. Clone the repository
git clone [https://github.com/RifqiNabil-dev/BitChord-Desktop.git](https://github.com/RifqiNabil-dev/BitChord-Desktop.git)
cd BitChord-Desktop

# 2. Install frontend dependencies
npm --prefix ui install

# 3. Run in development mode
npm --prefix ui run dev
# In another terminal (or via Tauri CLI):
npx --prefix ui tauri dev

# 4. Run Rust unit tests
cargo test --workspace

# 5. Build production binary
npx --prefix ui tauri build --no-bundle
```

---

## ⚠️ Disclaimer

BitChord Desktop is an independent, open-source project and is not affiliated with, endorsed by, or officially connected to Google (YouTube Music), Spotify, Apple (Apple Music), or Discord. All product names, trademarks, and registered trademarks are the property of their respective owners.

## 🙏 Credits & License

- **Upstream Project:** BitChord Desktop is a clean-room Android-to-Rust desktop port of [kushagrasinghx/BitChord](https://github.com/kushagrasinghx/BitChord), adapting its design language, add-on protocol, and feature set for native Windows desktop.
- **License:** Licensed under the **GNU General Public License v3.0 (GPL-3.0)** — see the [LICENSE](LICENSE) file for details.