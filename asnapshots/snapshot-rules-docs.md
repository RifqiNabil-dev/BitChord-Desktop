This file is a merged representation of a subset of the codebase, containing specifically included files and files not matching ignore patterns, combined into a single document by Repomix.

<file_summary>
This section contains a summary of this file.

<purpose>
This file contains a packed representation of a subset of the repository's contents that is considered the most important context.
It is designed to be easily consumable by AI systems for analysis, code review,
or other automated processes.
</purpose>

<file_format>
The content is organized as follows:
1. This summary section
2. Repository information
3. Directory structure
4. Repository files (if enabled)
5. Multiple file entries, each consisting of:
  - File path as an attribute
  - Full contents of the file
</file_format>

<usage_guidelines>
- This file should be treated as read-only. Any changes should be made to the
  original repository files, not this packed version.
- When processing this file, use the file path to distinguish
  between different files in the repository.
- Be aware that this file may contain sensitive information. Handle it with
  the same level of security as you would the original repository.
</usage_guidelines>

<notes>
- Some files may have been excluded based on .gitignore rules and Repomix's configuration
- Binary files are not included in this packed representation. Please refer to the Repository Structure section for a complete list of file paths, including binary files
- Only files matching these patterns are included: AGENTS.md, .agents/**, docs/**, Cargo.toml, .github/**, installer/**
- Files matching these patterns are excluded: .env, .env.*, **/.env, **/.env.*, target/**, **/target/**, reference/**, Cargo.lock, **/Cargo.lock, LICENSE, *.db, *.db-wal, *.db-shm, bitchord-snapshot.md, snapshot-*.md
- Files matching default ignore patterns are excluded
- Files are sorted by Git change count (files with more changes are at the bottom)
</notes>

</file_summary>

<directory_structure>
.agents/
  rules/
    rust-core.md
    tauri-windows.md
    ui-apple-music.md
.github/
  workflows/
    release.yml
docs/
  ADDON_PROTOCOL.md
  ARCHITECTURE.md
  DESIGN_SYSTEM.md
  INNERTUBE_ENDPOINTS.md
installer/
  assets/
    wizard-sidebar-100.bmp
    wizard-sidebar-125.bmp
    wizard-sidebar-150.bmp
    wizard-sidebar-200.bmp
    wizard-small-100.bmp
    wizard-small-125.bmp
    wizard-small-150.bmp
    wizard-small-200.bmp
  bitchord.iss
AGENTS.md
Cargo.toml
</directory_structure>

<files>
This section contains the contents of the repository's files.

<file path=".agents/rules/rust-core.md">
---
trigger: glob
globs: crates/bitchord-core/**/*
description: Architectural and implementation rules for the pure Rust core engine (InnerTube, Add-ons, Audio, SQLite, Lyrics)
---

# `bitchord-core` Implementation Rules

## Approved Crate Stack
- **Async & HTTP:** `tokio`, `reqwest` (with `rustls-tls`), `serde`, `serde_json`.
- **Audio Pipeline:** `symphonia` (`flac`, `isomp4` for ALAC, `aac`, `mp3`, `ogg`, `pcm`) + `cpal` (WASAPI host on Windows).
- **Persistence:** `rusqlite` (`bundled` feature) for playlists, playback history, offline metadata cache, and installed add-ons.
- **Visual & Lyrics:** `image` + `color-thief` for extracting 3-4 dominant colors from album artwork; async HTTP fetchers for LRCLIB, KuGou, and Genius lyrics (`.lrc` and word-synced `.ttml`).

## External Add-on Protocol (`src/addons/`)
- Users install add-ons via URL (e.g., `https://example.com/p/.../manifest.json`). Strip `/manifest.json` to store the `base_url` in SQLite alongside `enabled` state and priority order.
- Parse manifest capability flags flexibly (supporting both JSON booleans and `0`/`1` integers):
  - `allowDownloads`: Controls whether tracks resolved by this add-on can be saved offline.
  - `checkValidLossless`: When enabled, inspect the stream container/codec header via `symphonia` before playback to verify genuine lossless audio (FLAC/ALAC) rather than lossy audio wrapped in a lossless container.
- Query installed add-ons in priority order (`/search` and `/stream`) using track metadata (title, artist, duration, ISRC) with a strict HTTP timeout (5-8 seconds). On miss or error, fall back automatically to `src/innertube/`.

## Audio Engine (`src/audio/`)
- Support gapless playback by pre-buffering the next track in the queue before the current track finishes.
- Support configurable equal-power crossfade (0 to 12 seconds) on decoded PCM samples.
- Expose thread-safe playback state (`Playing`, `Paused`, `Buffering`, `Stopped`), current position timestamp, and active audio format metadata (codec, sample rate, bit depth) so the UI can display lossless badges accurately.
</file>

<file path=".agents/rules/tauri-windows.md">
---
trigger: glob
globs: src-tauri/**/*
description: Rules for Tauri v2 IPC commands, Windows 11 Mica/Acrylic vibrancy, and Windows SMTC integration
---

# `src-tauri` Windows Native Layer Rules

## Thin Adapter Principle
- Keep `src-tauri` minimal. Do not put InnerTube parsing, SQLite queries, or audio decoding logic here; delegate everything to `bitchord_core::PlayerEngine` stored inside Tauri's managed `AppState`.
- Emit lightweight Tauri events (e.g., `player://state-changed`, `player://track-changed`, `player://progress`) so the frontend updates smoothly without polling aggressively.

## Windows 11 Window & Vibrancy Setup
- Configure the main window in `tauri.conf.json` with `"decorations": false` and `"transparent": true` to support custom titlebar window controls and layered glass surfaces.
- In `src-tauri/src/lib.rs`, apply `window_vibrancy::apply_mica(&window, Some(true))` on Windows 11, falling back gracefully to `apply_acrylic` on older builds.

## Windows OS Ecosystem Integration
- Implement Windows **System Media Transport Controls (SMTC)** via the official `windows` crate (`Windows::Media::SystemMediaTransportControls`) so hardware media keys, lock screen controls, and the Windows 11 volume flyout display track title, artist, album art thumbnail, and play/pause/next/previous state.
- Support minimizing to the Windows System Tray without interrupting active audio playback.
</file>

<file path=".agents/rules/ui-apple-music.md">
---
trigger: glob
globs: ui/**/*
description: Visual design system and interaction guidelines for BitChord's Apple Music-inspired frosted-glass UI
---

# BitChord UI & Visual Design Guidelines

## Aesthetic Direction
Replicate the clean, translucent aesthetic of `kushagrasinghx/BitChord` (inspired by Apple Music) adapted naturally for a wide Windows desktop layout:
- **Layered Frosted Glass:** Use translucent surfaces (`backdrop-filter: blur(24px) saturate(180%)`) with subtle `1px solid rgba(255, 255, 255, 0.08)` borders for the left navigation sidebar, floating bottom player bar, and modals—allowing the underlying Windows Mica/Acrylic backdrop to bleed through softly.
- **Custom Window Titlebar:** Include clean native-feeling minimize, maximize/restore, and close buttons integrated into the top bar (`data-tauri-drag-region`).

## Core Views & Components
1. **Sidebar & Main Library:** Clean navigation (Home, Search, Library, Playlists, Add-ons) with generous whitespace, rounded album artwork cards (`border-radius: 10px`), and subtle hover elevation.
2. **Floating Bottom Player Bar:** Displays active track cover art, title, artist, lossless/codec quality pill badge (e.g., `FLAC 24-bit/96kHz` or `AAC 256kbps`), playback controls, scrubbable progress bar, volume slider, and triggers for Lyrics and Queue.
3. **Full-Screen Now Playing View:**
   - **Dynamic Album Mesh Background:** Render a slow-moving, softly blurred multi-color mesh gradient derived from the 3-4 dominant colors extracted by `bitchord-core` from the current cover art, transitioning smoothly (`800ms ease`) on track changes.
   - **Karaoke Word-Synced Lyrics:** Render time-synced lyrics on the right side of the Now Playing view. Active lines scale up slightly with crisp high-contrast white text while inactive lines remain softly dimmed and blurred. Pause auto-scroll temporarily when the user scrolls manually.
4. **Add-on Manager Modal (`AddonManagerModal`):**
   - Provide an input box to paste a `manifest.json` URL and install it with one click.
   - Display installed add-ons with their name, version, description, capability badges (`Lossless`, `Downloads`), enable/disable toggle, priority reorder controls, and remove button.
</file>

<file path="docs/ADDON_PROTOCOL.md">
# BitChord External Add-on Protocol Specification

Dokumen ini mendefinisikan protokol HTTP/JSON untuk ekstensi sumber audio jarak jauh (*remote add-ons*) di **BitChord Desktop**, kompatibel dengan ekosistem add-on `kushagrasinghx/BitChord` dan disusun berdasarkan spesifikasi perilaku pada `reference/BitChord-android/` (`AddonModels.kt`, `AddonClient.kt`, `SourceFormats.kt`, `SourceResolver.kt`, `SourceRegistry.kt`, dan `TrackMatcher.kt`).

---

## 1. Siklus Hidup & Alur Resolusi Audio

```text
[Katalog YouTube Music (InnerTube)]
                │
                ▼ (Metadata: title, artist, album, duration, isrc)
   ┌─────────────────────────┐
   │  AddonManager (SQLite)  │ ──► Cek daftar add-on aktif sesuai urutan prioritas
   └────────────┬────────────┘
                │
                ▼ (Timeout 5–8 detik per add-on)
   1. GET <base_url>/search  ──► Cocokkan judul, artis & toleransi durasi (±4 detik)
                │
                ▼
   2. GET <base_url>/stream  ──► Ambil direct audio URL + custom HTTP headers
                │
                ▼
   3. Validasi Lossless      ──► Cek output device & probe header via Symphonia
                │
       ┌────────┴────────┐
       ▼ (Valid)         ▼ (Gagal / Timeout / Tidak Ditemukan)
[Putar Stream FLAC]   [Fallback Otomatis ke InnerTube Stream]
```

**Catatan Penting:** Add-on sepenuhnya berbasis HTTP/JSON (*Stremio-style*). Tidak ada runtime JavaScript/Lua tertanam yang mengeksekusi kode dari server add-on.

---

## 2. Normalisasi URL & Penemuan (*Discovery*)

Ketika pengguna menempelkan URL add-on di UI (`AddonManagerModal`), `AddonClient::normalize_base_url` menormalisasi masukan sebagai berikut:
1. Hapus spasi tepi dan trailing slash (`/`).
2. Jika segmen path terakhir berakhiran `.json` (case-insensitive, mis. `/manifest.json` atau `/addon.json`) dan URL mengandung `://`, hapus segmen nama file `.json` tersebut beserta trailing slash-nya.
3. **Pertahankan segmen path token!** Jika add-on menyematkan token privat pada path (`https://host/<token>/manifest.json`), hasil `base_url` adalah `https://host/<token>`.
4. **Urutan Identifikasi (`SourceFormats.identify`):**
   - Jika URL berakhiran `.json`, fetch URL tersebut terlebih dahulu dan validasi sebagai `AddonManifest`.
   - Jika tidak, fetch `GET {base_url}/manifest.json`.
   - Jika `manifest.json` tidak ada (HTTP 404), lakukan fallback probe `GET {base_url}/search?q=music`: jika mengembalikan JSON berbentuk `AddonSearchResponse` (memiliki array `tracks`), sintesiskan manifest default agar add-on tanpa file manifest tetap dapat berjalan.

---

## 3. Skema `AddonManifest` (`GET {base_url}/manifest.json`)

```json
{
  "id": "com.example.hires",
  "name": "Example Hi-Res Addon",
  "version": "1.2.0",
  "description": "Lossless audio resolver",
  "resources": ["search", "stream"],
  "settings": [
    {
      "key": "quality",
      "default": "LOSSLESS",
      "options": [
        { "value": "HI_RES_LOSSLESS", "label": "Hi-Res FLAC (24-bit)" },
        { "value": "LOSSLESS", "label": "Lossless FLAC (16-bit)" },
        { "value": "HIGH", "label": "High (320 kbps)" }
      ]
    }
  ],
  "allowDownloads": true,
  "checkValidLossless": 1,
  "bitchordAuth": false
}
```

### Aturan Parsing & Kapabilitas
- **Validasi Playable (`isPlayable`):** Add-on layak dipakai bila `id` tidak kosong dan (`resources` kosong **atau** mengandung `"search"`). Resource `"stream"` bersifat opsional karena baris `/search` boleh membawa `streamURL` langsung.
- **Parsing Flag Fleksibel (`asFlag`):** Field `allowDownloads`, `checkValidLossless`, dan `bitchordAuth` dapat berupa JSON boolean (`true`/`false`), angka (`1`/`0`), atau string (`"true"`/`"false"`, `"1"`/`"0"`, `"yes"`/`"no"`, `"on"`/`"off"`):
  - `allowDownloads` (default: `true`): Jika `false`/`0`, add-on dilewati saat unduhan offline.
  - `checkValidLossless` (default: `false`): Jika `true`/`1`, add-on **tidak dihubungi sama sekali** kecuali output perangkat mendukung lossless dan header stream lolos verifikasi dekoder `symphonia` (bukan audio lossy yang dibungkus kontainer FLAC/ALAC).
  - `bitchordAuth` (default: `false`): Menandakan add-on meminta header autentikasi BitChord (atau merespons HTTP `401` dengan `WWW-Authenticate: BitChord`).
- **Passthrough `settings[]`:**
  - Setiap setting dengan `default` non-null dikirim sebagai query parameter pada setiap request `/search` dan `/stream`.
  - Setting dengan `key == "quality"` yang memiliki `>= 2` `options` memunculkan pemilih kualitas per add-on (`pickedQuality`).
  - Saat meminta tier `LOSSLESS`, gunakan `pickedQuality` (jika masih ada di `options`) atau opsi pertama di `options` (atau `"LOSSLESS"` jika `options` kosong). Untuk tier `HIGH`/`LOW`, cocokkan kata kunci `["high", "320", "normal", "standard"]` / `["low", "96", "128", "min"]`.
  - Jika spatial/Atmos diaktifkan perangkat dan `stereoOnly == false`, sisipkan `?atmos=auto` hanya bila add-on belum mendeklarasikan setting `atmos` sendiri.

---

## 4. Skema Pencarian (`GET {base_url}/search`)

### Query Parameters
- `q` *(wajib)*: Kueri pencarian yang sudah dibersihkan.
- `title` *(opsional)*: Judul lagu target terpisah.
- `artist` *(opsional)*: Nama artis utama target terpisah.
- Seluruh parameter dari `settingsFor(tier)` (`quality`, `atmos`, dan default setting manifest lainnya).

### Bentuk JSON Respons (`AddonSearchResponse`)
```json
{
  "tracks": [
    {
      "id": "tidal:58990515",
      "title": "Let Down",
      "artist": "Radiohead",
      "album": "OK Computer",
      "duration": 299.0,
      "artworkURL": "https://...",
      "albumArtworkURL": "https://...",
      "format": "flac",
      "audioQuality": "LOSSLESS",
      "audioMode": "STEREO",
      "audioModes": ["STEREO"],
      "atmos": false,
      "streamURL": "https://..."
    }
  ]
}
```

- **`duration`:** Dalam satuan **detik** (`f64` opsional; beberapa server mengirim `240.0`).
- **Deteksi Atmos (`isDolbyAtmos`):** `true` jika `atmos == true` atau regex `(?i)atmos|dolby|eac3[_-]?joc|ec-?3` cocok pada gabungan `audioQuality`, `audioMode`, `audioModes`, dan `format`.
- **Deteksi Hi-Res (`isHiRes`):** Regex `(?i)hi[-_ ]?res|24[-_ ]?bit` cocok pada `audioQuality` / `format`.
- **Short-circuit `streamURL`:** Jika `streamURL` tersedia dan valid, host dapat melewati pemanggilan `/stream/{id}`.

---

## 5. Skema Stream (`GET {base_url}/stream/{encodedTrackId}`)

`{trackId}` **WAJIB** di-encode sebagai satu segmen path URL tunggal (karena ID add-on sering mengandung `:`, `/`, atau `?`). Query parameter mengikuti `settingsFor(tier)`.

### Bentuk JSON Respons (`AddonStream`)
```json
{
  "url": "https://...",
  "format": "flac",
  "quality": "Tidal · Hi-Res FLAC (24-bit/96 kHz)",
  "streamQuality": "[Tidal] HI_RES_LOSSLESS",
  "audioQuality": "HI_RES_LOSSLESS",
  "codec": "flac",
  "fileCodec": null,
  "container": "flac",
  "containerFormat": null,
  "manifest": "none",
  "mediaType": null,
  "mimeType": "audio/flac",
  "encrypted": false,
  "sampleRate": 96000,
  "bitDepth": 24,
  "bitrate": 1411,
  "audioMode": "STEREO",
  "audioModes": ["STEREO"],
  "error": null
}
```

### Aturan Penolakan & Normalisasi Stream
1. **Penolakan DRM (`isEncrypted`):** Jika `encrypted` bernilai `true` atau string selain `"false"`/`"none"`/`""`, stream **WAJIB ditolak**.
2. **Penolakan URL & Error:** Jika `url` kosong, bukan HTTP(S) valid, atau `error` non-empty tanpa `url`, anggap sebagai *miss* (catat `error` di log diagnostik) dan lanjutkan ke sumber berikutnya (atau fallback ke `streamURL` dari baris `/search`).
3. **Deteksi Transport (`transport`):** Periksa `manifest` → `mediaType` → `format`:
   - `"hls"`, `"m3u8"`, `"application/x-mpegurl"`, `"application/vnd.apple.mpegurl"` → **HLS**
   - `"dash"`, `"mpd"`, `"application/dash+xml"` → **DASH**
   - `"none"` atau nilai codec (`"flac"`, `"mp3"`, `"mp4"`, `"aac"`) → **Progressive file stream**
4. **Normalisasi Satuan:**
   - `sampleRate`: Jika `< 1000` (mis. `44.1` atau `96` dalam kHz), kalikan `1000` menjadi Hz (`44100`, `96000`). Jika null, ekstrak pola `([\d.]+)\s*kHz` dari teks `quality`/`streamQuality`/`audioQuality`/`format`.
   - `bitDepth`: Jika null, ekstrak pola `(\d{1,2})\s*-?\s*bit` (rentang `8..=32`).
   - `bitrate`: Jika `> 3000` (berarti dalam bps, mis. `320000`), bagi `1000` menjadi kbps (`320`). Jika null, ekstrak pola `(\d{2,4})\s*kbps`.

---

## 6. Algoritma Pencocokan & Penilaian (`TrackMatcher`)

Agar add-on tidak memutar rekaman yang salah (mis. cover, remix, atau versi live) di balik judul yang mirip:

1. **Generasi Kueri Pencarian (`queries`):**
   - Kueri 1: `"<searchableTitle> <primaryArtist>"` (kemasan seperti `(From "...")`, `[Official Audio]`, `(feat. ...)` dilepas, tetapi penanda versi tetap dipertahankan).
   - Kueri 2: `"<searchableTitle>"` (fallback tanpa artis bila katalog mengkreditkan komposer/film).
   - Kueri 3 (opsional): Transliterasi Hepburn romaji untuk judul kana Jepang.
2. **Normalisasi Judul (`parseTitle`):**
   - Lakukan normalisasi Unicode **NFKC** + lowercase, lipat `&` menjadi ` and `, konversi kurung CJK `「...」` ke `(...)`, lepas `feat.` / `part.`, dan pisahkan segmen menjadi:
     - `words` / `core` (judul inti),
     - `versions` (penanda take: `remix`, `live`, `acoustic`, `instrumental`, `karaoke`, `sped`, `slowed`, `reverb`, `nightcore`, `cover`, `acapella`),
     - `context` (label kemasan netral; tidak memveto kecocokan, hanya *tie-breaker*).
3. **Gerbang Keras (*Hard Gates*):**
   - `core` harus cocok (eksak, romaji-sama, terjemahan lintas aksara CJK↔Latin dalam kurung, atau containment bila panjang `> 3`).
   - **`versions` wajib identik dua arah** (mengabaikan label netral seperti `Album Version`, `Radio Edit`, `Deluxe Version`). Lagu `Live` tidak boleh cocok dengan versi studio, dan sebaliknya.
   - **Artis:** Harus berbagi minimal satu nama artis utuh (pengecualian *credits disagree* hanya diizinkan bila `!isVideo` dan durasi cocok dalam `±2 detik`).
   - **Durasi:** Toleransi default untuk substitusi otomatis add-on adalah **`±4 detik`** (batas keras maksimal `30 detik`, atau `90 detik` untuk video dengan artis cocok).
   - **Explicit Flag:** Jika kedua sisi menyatakan `isExplicit`, nilainya tidak boleh bertentangan.
4. **Bobot Skor Kecocokan (`score`):**

| Komponen | Nilai Skor | Syarat |
|---|---|---|
| `BASE` | `100` | Lolos gerbang judul & versi |
| `ARTIST_EXACT` / `ARTIST_SHARED` / `CREDITS_DISAGREE` | `+25` / `+10` / `-30` | Kredit identik / parsial / beda tapi durasi `±2s` |
| `DURATION_TIGHT` / `DURATION_LOOSE` | `+40` / `+15` | Selisih `<= 3 detik` / `<= 30 detik` |
| `ALBUM_EXACT` | `+35` | Nama album setelah normalisasi cocok |
| `EXPLICIT_EXACT` | `+20` | Status explicit cocok |
| `CONTEXT_SHARED` | `+20` | Kata konteks kemasan cocok |

---

## 7. Transport HTTP, Timeout, Retry, Cache TTL & Validasi Lossless

- **Headers Wajib:** `Accept: application/json`, `User-Agent: BitChord/v<VERSION>`. Jangan pernah meneruskan kredensial atau cookie milik layanan lain ke host add-on.
- **Timeout:** Gunakan timeout ketat **5–8 detik** untuk pencarian agar pemutaran tidak terasa lambat (dengan opsi ceiling lebih longgar untuk server *cold-cache* bila dikonfigurasi).
- **Rate Limit (`HTTP 429`):** Terapkan *per-addon backoff* (`quietUntilMs`) menghormati header `Retry-After` atau exponential backoff `500ms << attempt` (maksimal `8 detik`, hingga `2` retry).
- **Status Lain:** `HTTP 404` = *clean miss* (lanjut ke add-on berikutnya / YouTube); `HTTP >= 500` = *unavailable* sementara.
- **Redirect:** Ikuti maksimal `3` redirect secara manual; **hapus header autentikasi** jika scheme, host, atau port tujuan berubah.
- **Cache TTL:**
  - `manifest.json`: **10 menit**
  - `/search`: **10 menit**
  - `/stream/{id}`: **5 menit**
- **Validasi `checkValidLossless`:** Saat flag ini aktif pada manifest, `bitchord-core` memverifikasi bahwa:
  1. Perangkat output WASAPI mendukung playback lossless, dan
  2. Probe awal melalui `symphonia` mengonfirmasi codec/kontainer asli adalah lossless (`FLAC`, `ALAC`, `PCM`/`WAV`), bukan file lossy yang dikemas ulang.
- **Fallback Otomatis:** Jika tidak ada add-on yang cocok, timeout, gagal probe, atau ditolak DRM, `SourceResolver` wajib langsung memutar stream dari `innertube` (YouTube Music) tanpa mengganggu pengalaman pengguna.
</file>

<file path="docs/ARCHITECTURE.md">
# BitChord Desktop — Software & Workspace Architecture

Dokumen ini merupakan cetak biru arsitektur resmi untuk **BitChord Desktop (Windows Native)** — penulisan ulang *clean-room* dalam **Rust** dan **Tauri v2** yang mengadaptasi perilaku protokol, model domain, manajemen antrean, dan kualitas audio dari `reference/BitChord-android/`.

- **Target Pengalaman:** Playback bit-perfect & gapless, konsumsi memori rendah (`<80 MB RAM`), dan antarmuka *layered frosted glass* native Windows 11.
- **Lisensi:** GPL-3.0.

---

## 1. Prinsip & Aturan Arsitektur Ketat

Merujuk pada `AGENTS.md` dan `.agents/rules/*`:

1. **Strict Core Isolation:** `crates/bitchord-core` adalah 100% pure Rust library yang agnostik terhadap UI dan OS window. Crate ini **DILARANG** bergantung pada `tauri`, `window-vibrancy`, `windows`, atau crate DOM/GUI apa pun.
2. **External Add-on Protocol (`manifest.json`):** Sumber lossless (FLAC/ALAC) dan audio eksternal diselesaikan lewat add-on HTTP/JSON jarak jauh (protokol bergaya Stremio, **bukan** runtime JS/Lua tertanam). Jika seluruh add-on gagal, timeout, atau tidak cocok, pemutaran **WAJIB** otomatis fallback ke YouTube Music (`innertube`).
3. **Real-Time Audio Thread Safety:** Callback output audio `cpal` (WASAPI) **TIDAK BOLEH** melakukan network I/O, pembacaan disk, blocking mutex lock, atau alokasi heap. Komunikasi dari decoder/DSP thread ke audio callback wajib memakai **lock-free SPSC ring buffer**.
4. **Unified Structured Error Handling:** Definisikan error terstruktur dengan `thiserror` (`CoreError`) di `bitchord-core`, lalu petakan ke payload serializable (`IpcError`) pada batas IPC `src-tauri`.

---

## 2. Arsitektur Cargo Virtual Workspace

```mermaid
flowchart TD
    UI["ui/ (TypeScript + React 19 + Vite in WebView2)"]
    TAURI["src-tauri/ (Thin Windows Adapter: IPC, Mica/Acrylic, SMTC, Tray)"]
    CORE["crates/bitchord-core/ (100% Pure Rust Library)"]
    CLI["crates/bitchord-cli/ (Headless Test & Playback CLI)"]

    UI <-->|"#[tauri::command] & Tauri Events"| TAURI
    TAURI -->|"Arc&lt;PlayerEngine&gt;"| CORE
    CLI -->|"Direct Rust API"| CORE
```

### Matriks Tanggung Jawab Member Workspace

| Member | Peran | Dependensi Utama yang Disetujui |
|---|---|---|
| `crates/bitchord-core` | Seluruh logika bisnis, jaringan, database, DSP, dekoding, lirik, & palet | `tokio`, `reqwest` (`rustls-tls`), `serde`, `serde_json`, `thiserror`, `rusqlite` (`bundled`), `symphonia`, `cpal`, `ringbuf`, `image`, `color-thief` |
| `crates/bitchord-cli` | Biner CLI ringan untuk menguji InnerTube, add-on `manifest.json`, lirik, & audio tanpa GUI | `bitchord-core`, `tokio`, `clap`, `tracing`, `serde_json` |
| `src-tauri` | Adapter Windows 11 tipis: vibrancy, SMTC, tray, & bridge IPC | `tauri` v2, `bitchord-core`, `window-vibrancy`, `windows` (SMTC), `tokio`, `serde` |
| `ui` | Frontend Apple Music-inspired dirender di WebView2 | React 19, TypeScript, Vite, Tailwind CSS v4, `@tauri-apps/api`, `zustand`, `@tanstack/react-query`, `lucide-react` |

---

## 3. Desain Internal `crates/bitchord-core`

```text
crates/bitchord-core/src/
├── lib.rs             # Ekspor API publik & batas isolasi modul
├── error.rs           # CoreError (thiserror) & CoreResult<T>
├── models.rs          # Track, QueueTier, QueueTimeline, PlaybackState, AudioFormatInfo, Addon*, Lyric*
├── engine.rs          # PlayerEngine (fasad utama + tokio::sync::broadcast::Sender<EngineEvent>)
├── innertube/         # InnerTubeClient, autentikasi SAPISIDHASH, parser browse/search/next, StreamResolver
├── addons/            # AddonClient, AddonManager, TrackMatcher, SourceResolver (fallback ke innertube)
├── audio/             # Symphonia decoder thread, Dual-Deck gapless/crossfade, DspChain, ringbuf, cpal WASAPI
├── storage/           # rusqlite (bundled) WAL database & migrasi skema
├── lyrics/            # Orchestrator race multi-provider + parser LRC / Enhanced LRC / TTML
└── palette/           # Ekstraktor 3-4 warna dominan & BackdropTrio (image + color-thief)
```

### 3.1 Model Domain & 3-Tier Queue (`models.rs`)
Mengadaptasi struktur teruji dari `Models.kt`, `QueueTimeline.kt`, `StreamFormat.kt`, dan `NerdStats.kt`:
- **`Track`:** `video_id` (atau source key `src:{config_id}::{track_id}`), `title`, `artist`, `artists: Vec<ArtistRef>`, `album_id`, `album_name`, `duration_ms`, `thumbnail_url`, `is_video`, `is_explicit`, `queue_tier`, `queue_entry_id` (UUID immutable saat masuk queue), `playback_source`.
- **`QueueTier` & `QueueTimeline`:**
  - Tiga tier tetap: `UserQueue` (*Play Next* di kepala / *Add to Queue* di ekor), `Context` (Album/Playlist/Artist/One-off), dan `Autoplay` (Radio `RDAMVM<id>`).
  - Mengimplementasikan invariant lompatan (*jump order*), shuffle per-seksi tanpa mengacak `UserQueue`, serta pemangkasan `UserQueue` yang sudah diputar saat mode *Repeat All*.
- **`AudioFormatInfo` (Telemetry Terukur):**
  - Menyimpan angka **aktual hasil pengukuran dekoder** (`codec`, `sample_rate_hz`, `bit_depth`, `channels`, `bitrate_kbps`, `source_name`), ditambah format yang diklaim source (`claimed_format`) untuk mendeteksi downgrade diam-diam.
  - Klasifikasi: `is_lossless` (`FLAC`, `ALAC`, `PCM`/`WAV`), `is_hi_res` (`bit_depth > 16 || sample_rate_hz > 48_000`), `is_hi_quality` (`>= 256 kbps` lossy).

### 3.2 Penanganan Error Terpadu (`error.rs`)
```rust
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("Network request failed: {0}")]
    Network(#[from] reqwest::Error),
    #[error("InnerTube API error: {0}")]
    InnerTube(String),
    #[error("Add-on error: {0}")]
    Addon(String),
    #[error("Audio decode error: {0}")]
    AudioDecode(String),
    #[error("Audio output device error: {0}")]
    AudioOutput(String),
    #[error("Storage error: {0}")]
    Storage(#[from] rusqlite::Error),
    #[error("Lyrics error: {0}")]
    Lyrics(String),
    #[error("Invalid input: {0}")]
    InvalidInput(String),
}
```
Di `src-tauri`, `IpcError { code: String, message: String }` mengimplementasikan `From<CoreError>` dan `serde::Serialize` sehingga UI menerima kode error yang deterministik tanpa membocorkan detail stack internal.

### 3.3 Resolusi Sumber & Protokol Add-on (`addons/` & `innertube/`)
1. User menempel URL `.../manifest.json` (atau base URL). `AddonClient::normalize_base_url` menghapus suffix `/*.json` & trailing slash sambil mempertahankan path token, lalu menyimpan `base_url`, `enabled`, dan `priority` ke SQLite.
2. Flag kapabilitas `allowDownloads` dan `checkValidLossless` diparse secara fleksibel (mendukung JSON boolean maupun integer `0`/`1` atau string).
3. Saat `SourceResolver` me-resolve sebuah track:
   - Memeriksa add-on aktif sesuai urutan prioritas. Add-on dengan `checkValidLossless == true` hanya dihubungi jika perangkat output mendukung lossless, dan stream hasilnya diverifikasi header container/codec-nya via `symphonia` sebelum diputar.
   - `TrackMatcher` memvalidasi kesamaan judul inti, penanda versi (`live`/`remix`/`acoustic`/`instrumental` harus identik dua arah), artis bersama, dan toleransi durasi (default `±4 detik` ketat untuk auto-substitusi).
   - Timeout ketat **5–8 detik** per kueri agar pemutaran responsif.
   - Jika seluruh add-on gagal, timeout, atau tidak cocok, alur otomatis jatuh ke `innertube::StreamResolver` (yang menjalankan fallback klien + *1 MiB byte probe*).

### 3.4 Pipeline Audio Real-Time (`audio/`)

```mermaid
flowchart LR
    SRC["Buffered HTTP / File Reader"] --> DEC["Symphonia Decoder Thread<br/>(Active Deck + Standby Pre-buffer Deck)"]
    DEC -->|"f32 PCM Frames"| DSP["Float32 DSP Chain<br/>(Equal-Power Crossfade 0-12s, EQ, Limiter)"]
    DSP -->|"Lock-Free Producer"| RB["ringbuf::HeapRb&lt;f32&gt;<br/>(SPSC Lock-Free Ring Buffer)"]
    RB -->|"Lock-Free Consumer<br/>(Zero-Alloc, Zero-Mutex, No I/O)"| CPAL["cpal WASAPI Output Callback"]
    CPAL --> DAC["Windows Audio / DAC"]
```

- **Gapless Playback:** *Standby Deck* melakukan pre-buffering & probe header pada track berikutnya di `QueueTimeline` sebelum track aktif berakhir, sehingga transisi sampel antar-lagu berlangsung tanpa jeda.
- **Equal-Power Crossfade (0–12 detik):** Menggunakan hukum daya konstan (`gain_out = cos(t * π/2)`, `gain_in = sin(t * π/2)` dengan `sin² + cos² = 1`) dan *headroom trim* `1 / sqrt(gain_out + gain_in)` agar puncak sinyal campuran tidak mengalami clipping.
- **Zero-Touch Bypass:** Saat EQ/crossfade/limiter tidak aktif, sampel `f32` melewati `DspChain` tanpa modifikasi untuk menjaga integritas bit-exact.
- **Sample-Accurate Clock:** Callback `cpal` menaikkan `AtomicU64` jumlah frame yang telah diputar. Nilai ini menjadi sumber kebenaran untuk event `player://progress` dan *steered lyric clock* di UI.

### 3.5 Skema Basis Data Lokal (`storage/` — `rusqlite` `bundled`)
Database dibuka di `%LOCALAPPDATA%\BitChord\bitchord.db` dengan `PRAGMA journal_mode = WAL;`, `PRAGMA foreign_keys = ON;`, dan versi skema dikelola melalui `PRAGMA user_version`:

```sql
-- 1. Installed HTTP/JSON Add-ons
CREATE TABLE IF NOT EXISTS addons (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    base_url TEXT NOT NULL UNIQUE,
    version TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    enabled INTEGER NOT NULL DEFAULT 1,
    priority INTEGER NOT NULL DEFAULT 0,
    allow_downloads INTEGER NOT NULL DEFAULT 1,
    check_valid_lossless INTEGER NOT NULL DEFAULT 0,
    quality_options_json TEXT NOT NULL DEFAULT '[]',
    picked_quality TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

-- 2. Local Playlists & Imported Metadata
CREATE TABLE IF NOT EXISTS playlists (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    remote_browse_id TEXT,
    thumbnail_url TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS playlist_tracks (
    playlist_id TEXT NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    video_id TEXT NOT NULL,
    title TEXT NOT NULL,
    artist TEXT NOT NULL,
    album TEXT,
    duration_ms INTEGER,
    thumbnail_url TEXT,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, position)
);

-- 3. Playback History
CREATE TABLE IF NOT EXISTS playback_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    video_id TEXT NOT NULL,
    title TEXT NOT NULL,
    artist TEXT NOT NULL,
    album TEXT,
    duration_ms INTEGER,
    thumbnail_url TEXT,
    source_name TEXT,
    played_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_history_played_at ON playback_history(played_at DESC);

-- 4. Offline Metadata & Palette Cache
CREATE TABLE IF NOT EXISTS track_cache (
    video_id TEXT PRIMARY KEY,
    metadata_json TEXT NOT NULL,
    palette_json TEXT,
    updated_at INTEGER NOT NULL
);

-- 5. Synced Lyrics Cache (TTL 12 jam)
CREATE TABLE IF NOT EXISTS lyrics_cache (
    cache_key TEXT PRIMARY KEY,
    provider TEXT NOT NULL,
    sync_type TEXT NOT NULL,
    content TEXT NOT NULL,
    fetched_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);

-- 6. App Settings Key-Value Store
CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
```

---

## 4. Desain `crates/bitchord-cli`

CLI headless berfungsi sebagai harness verifikasi cepat sesuai alur kerja pengembangan (`cargo test` / `bitchord-cli` sebelum menyambung UI):
- `bitchord info` — Memverifikasi inisialisasi `PlayerEngine` & SQLite.
- `bitchord search <query> [--filter songs|videos|albums|artists|playlists]` — Menguji query `InnerTubeClient`.
- `bitchord addon inspect <manifest_url>` — Menguji normalisasi URL & parsing `manifest.json`.
- `bitchord lyrics <title> <artist>` — Menguji race multi-provider lirik.
- `bitchord play <video_id>` — Menguji resolusi add-on → fallback InnerTube serta dekoding `symphonia` + output `cpal`.

---

## 5. Adapter Native Windows (`src-tauri`)

`src-tauri` bertindak strictly sebagai adapter tipis terhadap `AppState { pub engine: Arc<PlayerEngine> }`:

### 5.1 Kontrak IPC (`#[tauri::command]` & Events)
- **Commands awal:** `get_app_info`, `get_playback_state`, `search_tracks`, `get_home_feed`, `play_track`, `toggle_playback`, `seek_to`, `set_volume`, `list_addons`, `install_addon`, `toggle_addon`, `reorder_addons`, `remove_addon`, `fetch_lyrics`.
- **Tauri Events (Push dari `EngineEvent` broadcast):**
  - `player://state-changed` (`Playing` / `Paused` / `Buffering` / `Stopped`)
  - `player://track-changed` (metadata lagu aktif + `PaletteColors`)
  - `player://progress` (posisi ms & durasi ms)
  - `player://audio-format-changed` (`AudioFormatInfo` untuk pill Lossless/Hi-Res)

### 5.2 Integrasi Ekosistem Windows 11
- **Vibrancy:** Jendela dikonfigurasi `"decorations": false` dan `"transparent": true`. Pada setup, memanggil `window_vibrancy::apply_mica(&window, Some(true))` untuk Windows 11 dan fallback ke `apply_acrylic` pada build lebih lama.
- **Windows SMTC (`windows::Media::SystemMediaTransportControls`):** Menghubungkan tombol media hardware keyboard/headset, lock screen Windows, dan flyout volume Windows 11 untuk menampilkan judul, artis, thumbnail cover art, serta mengendalikan Play/Pause/Next/Previous.
- **System Tray:** Ikon tray dengan menu *Show/Hide* dan *Quit*; menutup jendela utama dapat me-minimize aplikasi ke tray tanpa memutus thread pemutaran audio.

---

## 6. Desain Frontend (`ui/`) & Target Memori `<80 MB RAM`

- **Struktur Modul `ui/src/`:**
  - `styles/{tokens.css, global.css}` — Token warna, tipografi, glass utility, dan kurva motion.
  - `lib/tauri.ts` — Wrapper IPC bertipe (`invoke` & `listen`) dengan fallback aman saat preview di browser.
  - `stores/` — **Zustand** untuk state sinkron UI & playback (*Now Playing*, progress lokal yang di-steer, panel samping aktif, modal); **TanStack Query** untuk fetch asinkron InnerTube & Library dengan deduplikasi serta caching.
  - `components/` — `TitleBar`, `Sidebar`, `PlayerBar`, `NowPlayingView`, `LyricsView`, `QueuePanel`, `AddonManagerModal`.
- **Strategi Efisiensi Memori (`<80 MB RAM`):**
  - Seluruh caching audio, HTTP pool, parsing JSON besar, ekstraksi warna gambar, dan SQLite dikelola oleh `bitchord-core` di Rust (tidak menyimpan payload InnerTube mentah di heap JS).
  - *Lazy-loaded routes*, virtualisasi daftar lagu panjang, permintaan ukuran thumbnail tepat guna (`160px` untuk baris, `480px` untuk kartu, `1200px` hanya saat layar penuh), serta menghentikan loop animasi mesh saat aplikasi jeda/di-minimize ke tray.
</file>

<file path="docs/DESIGN_SYSTEM.md">
# BitChord Desktop — Design System & Visual Guidelines

Dokumen ini mendefinisikan sistem desain visual, token CSS, tata letak responsif, material kaca buram (*layered frosted glass*), ekstraksi palet dinamis, dan animasi interaksi untuk **BitChord Desktop (Windows Native)**.

Spesifikasi disusun dari perpaduan pengukuran langsung gaya *Apple Music Liquid Glass* di `reference/BitChord-android/web/docs/apple-music-dom.md` & `web/app/src/styles/`, detail *artwork mesh* serta lirik karaoke di `reference/BitChord-android/sharedUi/` & `app/`, serta aturan Windows 11 di `.agents/rules/ui-apple-music.md` dan `.agents/rules/tauri-windows.md`.

> **Motto Desain:** *"A modern YouTube Music client with clean aesthetics inspired from Apple Music."*

---

## 1. Arah Estetika & Arsitektur Frosted Glass (Windows 11)

BitChord Desktop mengadopsi hirarki permukaan berlapis (*layered translucency*) agar efek Mica/Acrylic bawaan Windows 11 menyatu mulus dengan komponen UI bergaya Apple Music:

| Lapisan | Pemilik | Konfigurasi Visual |
|---|---|---|
| **Layer 0: OS Backdrop** | `src-tauri` (`window-vibrancy`) | Jendela *frameless* (`"decorations": false`, `"transparent": true`). Windows 11 memakai `apply_mica(&window, Some(true))`; Windows 10/build lama fallback ke `apply_acrylic`. |
| **Layer 1: Chrome Surfaces** | Left Sidebar, Floating Bottom Player Pill, Right Side Panel | `background: var(--glassMaterialBackground)` + `backdrop-filter: blur(24px) saturate(180%)` (atau `saturate(220%) blur(16px)`) + `border: 1px solid rgba(255, 255, 255, 0.08)` + *inner specular rim* `0.5px` + `box-shadow: 0 10px 40px var(--glassMaterialShadowColor)`. |
| **Layer 2: Floating Controls & Popovers** | Shelf Arrows, Platter Play Buttons, Context Menus, Modals | `--systemStandardThinMaterialSover`, `--systemStandardThickMaterialSover`, dan utilitas `.liquid-glass` (*specular dome gradient* di tepi atas). |
| **Layer 3: Full-Screen Ambient Canvas** | Full-Screen Now Playing Backdrop | WebGL/CSS Mesh Gradient 3-pool + luminous ribbon dari palet cover art (`bitchord-core::palette`) dengan crossfade halus (`800ms ease`–`1400ms`). |

- **Aksesibilitas Kontras Tinggi (`@media (prefers-contrast: more)`):** Menonaktifkan `backdrop-filter: none` dan mengganti permukaan kaca menjadi solid kontras tinggi (`#0e0e0e` / `#141414` pada dark mode, `#f2f2f2` / `#ffffff` pada light mode).
- **Aksesibilitas Gerak (`@media (prefers-reduced-motion: reduce)`):** Menyetel durasi animasi/transisi ke `0.01ms` dan menghentikan animasi pergerakan mesh gradient.

---

## 2. Token Warna (`tokens.css`)

Mode tema mendukung `dark` (default desktop Windows 11), `light`, dan `system`. Karena desktop menggunakan font non-Apple (**DM Sans**), seluruh alpha teks dan warna aksen mengikuti varian kontras non-Apple dari pengukuran Apple Music:

| CSS Custom Property | Light (`:root`) | Dark (`[data-theme="dark"]`) | Penggunaan |
|---|---|---|---|
| `--pageBG` | `#ffffff` (atau transparan Mica tint) | `#1f1f1f` (atau `rgba(22, 22, 24, 0.72)` di atas Mica) | Kanvas area konten utama |
| `--systemPrimary` | `#000000e0` (88%) | `#ffffffeb` (92%) | Teks utama, judul lagu, ikon aktif |
| `--systemSecondary` | `#0000008f` (56%) | `#ffffffa3` (64%) | Nama artis, metadata sekunder, label nav |
| `--systemTertiary` | `#0000007a` (48%) | `#ffffff66` (40%) | Teks non-aktif, placeholder, durasi |
| `--systemQuaternary` | `#0000001a` (10%) | `#ffffff1a` (10%) | Track slider non-aktif, divider halus |
| `--systemQuinary` | `#0000000d` (5%) | `#ffffff0d` (5%) | Latar belakang card grup settings, hover pill |
| `--keyColor` | `#d60017` | `#fa586a` | Aksen utama Apple Music (link, ikon aktif, Repeat/Shuffle aktif, Clear) |
| `--keyColorBG` | `#d60017` | `#fa233b` | Tombol penuh aksen, badge `+` Add-on |
| `--selectionColor` | `#d60017` | `#c11b2e` | Baris lagu terpilih |
| `--systemRed` | `#ff3b30` | `#ff453a` | Status error, aksi hapus, kesehatan add-on gagal |
| `--systemGreen` | `#28cd41` | `#32d74b` | Toggle aktif, indikator add-on sehat |
| `--systemBlue` | `#007aff` | `#0a84ff` | Informasi, badge netral |
| `--labelDivider` | `#00000026` | `#ffffff1a` | Garis pemisah tipis `0.5px` |
| `--vibrantDivider` | `#3c3c434a` | `#ebebf530` | Pemisah pada menu konteks |
| `--glassMaterialBackground` | `#f5f5f78c` | `#26262899` | Sidebar, Floating Player Bar, Side Panel |
| `--glassMaterialShadowColor` | `#0000001a` | `#00000033` | Bayangan melayang `0 10px 40px` |
| `--glassMaterialInnerStroke` | `rgba(0, 0, 0, 0.05)` | `rgba(255, 255, 255, 0.25)` | *Inner hairline* 0.5px |
| `--systemStandardThinMaterialSover` | `#f6f6f67a` | `#28282880` | Panah gulir rak, tombol play platter |
| `--systemStandardThickMaterialSover` | `#f6f6f6b8` | `#282828b3` | Context menu & popover |
| `--navSidebarSelectedState` | `#3c3c431a` | `#ffffff0d` | Item navigasi sidebar aktif |
| `--tracklistHoverColor` | `#0000000f` | `#ffffff0f` | Hover baris tracklist |
| `--lockupHoverBGColor` | `#3333334d` | `#3333334d` | Scrim gelap saat hover cover album |
| `--modalScrimColor` | `#00000073` | `#00000073` | Backdrop gelap di belakang modal |
| `--button-pill-color` / `-bg` | `#ffffff` / `#000000` | `#000000` / `#ffffff` | Tombol pill utama (Play / Shuffle) |

*(Referensi Android AMOLED opsional: `#000000` background, `#0D0D0F` surface, `#1C1C1E` surfaceVariant, `#FA2D48` accent red.)*

---

## 3. Ekstraksi Palet Dinamis & Ambient Mesh Background

### 3.1 Ekstraksi Warna di `bitchord-core::palette`
1. `bitchord-core` men-decode artwork pada ukuran ringkas (`~60–128px`) via crate `image` + `color-thief` dan mengembalikan:
   - **3–4 warna dominan** (`PaletteColors`) dalam format RGB & Hex untuk styling dinamis UI/page tinting (`260ms` crossfade pada header Album/Playlist).
   - **`BackdropTrio`** (`deep`, `prim`, `acc`) untuk kanvas mesh *Now Playing*.
2. **Aturan Koreksi Warna (dari `ArtworkPalette.kt` & `meshPalette.ts`):**
   - **Achromatic Guard:** Sampel dengan saturasi `< 0.12` (atau rasio kromatik rata-rata `< 0.08`) **tidak pernah di-boost** saturasinya agar sampul hitam-putih/abu-abu tetap bernuansa arang netral, bukan berubah menjadi merah marun.
   - **Luminance Clamping (Rec.709):** Target kecerahan dibatasi (`deep` L `0.07–0.12`, `prim` L `0.17–0.27`, `acc` L `0.28–0.40`, dengan *soft-knee ceiling* di shader di atas luminance `0.44`) agar teks lirik putih selalu memiliki rasio kontras yang nyaman dibaca.
   - **Fallback Netral:** `deep: #121216`, `prim: #292930`, `acc: #474754`.

### 3.2 Ambient Mesh Background (*Full-Screen Now Playing*)
- **Mode Utama (Dynamic Album Mesh):**
  - Merender 3 *Gaussian ambient color pools* berukuran besar yang bergerak perlahan (siklus ~45–90 detik) + 1 *luminous ribbon* melengkung di atas shader/CSS GPU layer.
  - Dibatasi maksimal **30 FPS**; otomatis **berhenti** saat playback dijeda (*paused*), jendela diminimize/tersembunyi, atau `prefers-reduced-motion: reduce` aktif.
  - Transisi antar lagu menggunakan crossfade halus **`800ms ease` – `1400ms` cubic ease-out**.
- **Mode Alternatif (*Glassy Blurred Cover*):**
  - Cover artwork di-blur (`blur(52px) saturate(1.22)`), crossfade `300ms`, dilapisi vertical legibility scrim (`rgba(0,0,0,0.34)` → `0.48` → `0.64`).

---

## 4. Tipografi

- **Font Antarmuka Utama:** `'DM Sans', system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif` (bobot `400`, `500`, `600`, `700`, `800`).
- **Font Lirik Layar Penuh:** `'SF Pro Display', 'DM Sans', system-ui, sans-serif`.
- **Angka Monospace:** Gunakan `font-variant-numeric: tabular-nums` pada seluruh timestamp scrubber, durasi lagu, bitrate, dan sample rate.

| Token Tipografi | Weight | Ukuran / Line-Height | Penggunaan |
|---|---|---|---|
| `--header-emphasized` | 700 | `34px / 40px` | Judul halaman (`h1`) |
| `--large-title-emphasized` | 700 | `26px / 32px` | Judul Album / Playlist |
| `--large-title` | 400 | `26px / 32px` | Link nama Artis di header Album |
| `--title-1-emphasized` | 700 | `22px / 26px` | Judul state kosong Full-Screen |
| `--title-2-emphasized` | 700 | `17px / 22px` | Judul section rak (`h2`), header panel Up Next |
| `--title-3-emphasized` | 600 | `15px / 20px` | Tombol Play pill, judul unduhan |
| `--title-3` | 400 | `15px / 20px` | Subjudul artis/album Full-Screen, aksi "Clear" |
| `--body-reduced` | 400 | `14px / 20px` | Item navigasi sidebar |
| `--body-emphasized` | 600 | `13px / 16px` | Judul lagu pada Mini Player LCD |
| `--body` | 400 | `13px / 16px` | Baris tracklist, baris antrean, teks dasar |
| `--body-tall` | 400 | `13px / 18px` | Deskripsi album, footer tracklist |
| `--callout-emphasized` | 600 | `12px / 15px` | Header grup sidebar ("Library", "Playlists"), metadata album |
| `--callout-medium` | 500 | `12px / 15px` | Artis pada Mini Player LCD |
| `--callout` | 400 | `12px / 15px` | Judul & subjudul kartu rak |
| `--subhead-emphasized` | 600 | `11px / 14px` | Eyebrow, header kategori Settings (`tracking: 0.12em`), timestamp scrubber |
| `--caption-2` | 500 | `10px / 13px` | Badge kecil (`E`, `Lossless`, codec pill) |

**Skala Lirik Full-Screen Responsif:**
- `<980px`: `26px` → `≥980px`: `30px` → `≥1320px`: `36px` → `≥1680px`: `42px` (`line-height: 1.2`).
- Vokal latar (*backing vocals*): `0.54×` ukuran baris utama; baris terjemahan/romanisasi: `0.64×`.

---

## 5. Tata Letak Desktop, Spasi & Corner Radii

### 5.1 Geometri Shell Jendela Windows 11
- **Unit Spasi Dasar:** `4px`.
- **Custom Frameless Titlebar:** Tinggi **`36px`**, seluruh area kosong memakai `data-tauri-drag-region`, dengan tombol kontrol Windows 11 (*Minimize*, *Maximize/Restore*, *Close*) di kanan atas (`46×36px`, hover merah `#c42b1c` khusus Close).
- **Left Navigation Sidebar:** Lebar **`260px`** (`≥768px`), **`33.884vw`** (`484–767px`), kolaps menjadi drawer di `<484px`.
- **Page Gutter (`--body-gutter`):** **`40px`** (`≥1000px`), **`25px`** (`<1000px`).
- **Right Side Panel (Lyrics / Up Next):** Lebar **`300px`** overlay di sisi kanan; saat terbuka, Floating Bottom Player Bar bergeser ke kiri secara mulus (`0.3s cubic-bezier(0.215, 0.61, 0.355, 1)`) agar tetap terpusat terhadap area konten.
- **Floating Bottom Player Bar:** Lebar maks **`668px`**, tinggi **`56px`**, jarak bawah **`20px`**, `border-radius: 1000px`.

### 5.2 Tabel Corner Radii

| Komponen | Radius |
|---|---|
| Artwork baris lagu / antrean (`40×40px`) | `5px` |
| Artwork Mini Player LCD (`34×34px`) & hover baris tracklist | `6px` |
| Kartu rak persegi & video (`square` / `video`) | `7px` |
| Item navigasi sidebar | `8px`–`11px` |
| Artwork Album Header, Kartu Editorial, Cover Full-Screen Now Playing | `10px` |
| Modal (`AddonManagerModal`, konfirmasi), grup Settings | `14px` |
| Avatar artis | `50%` (lingkaran penuh) |
| Floating Player Pill, Search Input, Pill Buttons, Switch | `1000px` |

### 5.3 Grid Rak Beranda (*Home Feed Shelves*)

| Tipe Rak | Layout | Baris | Kolom (S / M / L / XL) | Rasio / Ukuran 1440px |
|---|---|---|---|---|
| `editorial` | Kartu editorial | 1 | `2 / 2 / 3 / 3` | 16:9 (`540×309px`) |
| `square` | Album / Playlist | 1 | `4 / 5 / 6 / 6` | 1:1 (`204×204px`) |
| `tracks` | Daftar lagu cepat (*Quick Picks* / *Listen Again*) | 4 | `2 / 3 / 4 / 4` | Baris `55px` (art `40×40px`) |
| `horizontal` | Kartu horizontal | 2 | `2 / 3 / 4 / 4` | `97×97px` art |
| `video` | Video musik | 1 | `3 / 4 / 5 / 5` | 16:9 (`260×146px`) |
| `circle` | Daftar artis | 1 | `6 / 8 / 10 / 10` | `118×118px` bulat |

Breakpoints kolom rak: **Small** `1000–1259px`, **Medium** `1260–1579px`, **Large** `1580–1939px`, **XLarge** `≥1940px`. Saat hover pada rak (`>=1000px`), tampil tombol navigasi kaca `28×52px` di kiri/kanan.

---

## 6. Spesifikasi Komponen Inti

### 6.1 Sidebar & Main Library
- Bagian navigasi utama: **Home**, **Search**, **Explore/New**, grup **Library** (Recently Added, Artists, Albums, Songs), grup **Playlists**, serta tombol **Add-ons** dan **Settings** di footer sidebar bersama status akun.
- Kartu album menggunakan `border-radius: 10px` (atau `7px` pada rak padat) dengan elevasi lembut dan tombol platter kaca *Play* (kiri bawah) & `⋯` (kanan atas) saat hover.

### 6.2 Floating Bottom Player Bar (`PlayerBar`)
- **Kolom Kiri (`184px`):** Shuffle, Previous, Play/Pause, Next, Repeat (off → all → one). Ikon Shuffle/Repeat aktif memakai warna `--keyColor`.
- **Kolom Tengah (LCD, `minmax(180px, 427px)`):**
  - Cover art `34×34px` (`radius 6px`); hover menampilkan ikon *Maximize* untuk membuka Full-Screen Now Playing.
  - Judul lagu (`13px 600`), Explicit badge, dan **Quality Pill Badge** dinamis berdasarkan pengukuran dekoder aktual di `bitchord-core` (mis. `FLAC 24-bit/96kHz`, `Hi-Res Lossless`, `Lossless`, `AAC 256kbps`, `Opus 160kbps`) — dapat diklik untuk membuka dialog *Audio Pipeline / Stats for Nerds*.
  - Nama artis (`12px 500`, klikable) dan scrubber `2px` di tepi bawah (melebar menjadi `4px` saat hover sambil memunculkan timestamp `tabular-nums`).
- **Kolom Kanan:** Tombol Favorite, Lyrics panel toggle, Queue (`Up Next`) panel toggle, dan Volume slider (muncul saat hover/scroll pada ikon speaker).

### 6.3 Full-Screen Now Playing View
- Terbuka dengan transisi *morph/FLIP* dari thumbnail Player Bar.
- Saat panel samping tertutup: 1 kolom terpusat; saat **Lyrics** atau **Up Next** aktif: bergeser mulus (`620ms`) menjadi **2 kolom** (`Artwork + Controls` di kiri, `Lyrics / Queue` di kanan).
- **Animasi Cover Art Play/Pause:** Skala `1.0` saat memutar → **`0.92`** saat jeda (`450ms cubic-bezier(0.34, 1.3, 0.64, 1)`), lengkap dengan bayangan *radiosity glow* lembut di belakang artwork.
- **Scrubber & Transport:** Track `4px` → `8px` saat hover/drag, *Quality Pill Badge* penuh di bawah progress bar, serta tombol transport (`315×52px`).

### 6.4 Karaoke Word-Synced Lyrics (`LyricsView`)
- **Sorotan Baris & Kata:**
  - Baris aktif berskala `1.0`–`1.05` dengan teks putih tegas kontras tinggi; bagian kata yang belum dinyanyikan berada di opacity `0.45` lalu terisi dengan *feathered wipe* + sedikit angkatan vertikal (`2px`) dan glow lembut pada suku kata panjang.
  - Baris non-aktif mengalami penurunan bertahap: opacity `[1.0, 0.80, 0.70, 0.58, 0.46]` dan blur `[0, 1px, 1px, 1.7px, 2.4px]`.
  - Jeda instrumental menampilkan 3 titik beranimasi (*interlude dots*).
  - Vokal duet dapat disejajarkan ke kanan; vokal latar tampil di bawah dengan ukuran `0.54×`.
  - Top/bottom area memiliki *vertical fade mask* agar baris keluar memudar halus.
- **Jeda Auto-Scroll Saat Scroll Manual:**
  - Begitu pengguna menggulir daftar lirik secara manual, seluruh baris dibuat jelas (`opacity 0.8`, `blur 0`) dan auto-scroll dijeda sementara.
  - Auto-scroll otomatis aktif kembali setelah **`600 ms`** jika baris aktif masih berada di viewport, atau **`5.000 ms`** jika pengguna menggulir jauh (selama status playback tetap *Playing*; saat *Paused*, posisi scroll dipertahankan).
- **Kontrol Mengambang:** Tombol kaca `.liquid-glass` di sudut atas/bawah untuk memilih penyedia lirik dan mengaktifkan Terjemahan/Romanisasi.

### 6.5 Add-on Manager Modal (`AddonManagerModal`)
- **Input Instalasi:** Kolom teks untuk menempel URL `https://.../manifest.json` (atau base URL) dengan tombol *Install* satu klik, pengecekan duplikasi, serta probe langsung ke `bitchord-core`.
- **Daftar Add-on Terpasang:**
  - Titik status `8px` (hijau = aktif & sehat, merah = ditolak/gagal manifest, abu-abu = nonaktif/menunggu).
  - Nama add-on, versi, host/deskripsi, serta **Capability Badges** (`Lossless`, `Downloads`, dan peringatan bila `checkValidLossless` menuntut output lossless).
  - Dropdown pemilihan kualitas dari `manifest.settings` (jika tersedia), tombol urut prioritas (`↑` / `↓`), toggle *Enable/Disable*, dan tombol *Remove* dengan dialog konfirmasi.

---

## 7. Token Motion & Pintasan Keyboard

### 7.1 Kurva & Durasi Standar
- `--global-transition`: `opacity 0.1s ease-in`
- `--ease-out-panel`: `cubic-bezier(0.215, 0.61, 0.355, 1)` (slide panel `300ms`, geser Player Bar `300ms`)
- `--spring-hero`: CSS `linear()` spring (~2% overshoot) — FLIP artwork Full-Screen (`520ms`), transisi 2-kolom (`620ms`)
- `--spring-soft`: CSS `linear()` spring (~0.77% overshoot) — tekan Player Pill (`240ms`, skala `0.986`), masuknya kontrol & lirik (`620ms`)
- `--spring-close`: CSS `linear()` spring — tutup Full-Screen (`360ms`)
- Modal: fade backdrop `150ms` + zoom card `200ms`

### 7.2 Pintasan Keyboard Desktop
- `Space`: Play / Pause (di luar input teks)
- `Ctrl + ArrowRight` / `Ctrl + ArrowLeft`: Next / Previous track
- `Ctrl + ArrowUp` / `Ctrl + ArrowDown`: Naikkan / Turunkan volume
- `Ctrl + F` atau `/`: Fokus ke kolom Search
- `Escape`: Tutup Full-Screen Now Playing, modal, atau side panel aktif
</file>

<file path="docs/INNERTUBE_ENDPOINTS.md">
# Spesifikasi Endpoint YouTube Music InnerTube & Penyedia Lirik

Dokumen ini mendefinisikan kontrak protokol YouTube Music InnerTube, resolusi *stream* audio, autentikasi sesi, serta rantai penyedia lirik tersinkronisasi (*synced lyrics*) untuk **BitChord Desktop**, disusun secara *clean-room* berdasarkan analisis perilaku dan payload pada repositori referensi `reference/BitChord-android/` (`Innertube.kt`, `PlayerClient.kt`, `StreamResolver.kt`, `InnerTubeXResolver.kt`, `PoTokenGenerator.kt`, `YtMusicRepository.kt`, `Models.kt`, `LocaleTags.kt`, dan `data/lyrics/*`).

---

## 1. Base URL, Origin & Parameter Kueri Standar

| Konstanta | Nilai | Keterangan |
|---|---|---|
| `MUSIC_BASE` | `https://music.youtube.com/youtubei/v1` | Endpoint utama seluruh operasi YouTube Music |
| `MUSIC_ORIGIN` | `https://music.youtube.com` | Origin & `X-Origin` untuk request `WEB_REMIX` |
| `YOUTUBE_ORIGIN` | `https://www.youtube.com` | Origin untuk `webNext`, `sw.js_data`, dan `getAccountSwitcherEndpoint` |

- **Tanpa API Key:** Tidak ada parameter `?key=` yang dikirim pada panggilan `youtubei/v1`.
- **Query Parameters Wajib (`postMusic` / `postMusicAnonymous`):**
  - `prettyPrint=false`
  - `hl=<currentLanguage>` (mis. `en`, `id`, `zh-TW`, `zh-CN`; dapat di-override per request).
- **Query Parameters Paginasi (`browseContinuation` / `searchContinuation`):**
  - Selain body `{"continuation": "<token>"}`, sertakan juga query string:
    `ctoken=<token>&continuation=<token>&type=next`

---

## 2. Profil Klien InnerTube & Payload `context`

### 2.1 `WEB_REMIX` (Metadata, Browse, Search, Library, Write Actions)
Digunakan sebagai klien utama untuk sebagian besar endpoint YouTube Music:
- **Headers:**
  - `X-YouTube-Client-Name`: `"67"`
  - `X-YouTube-Client-Version`: Versi live `INNERTUBE_CLIENT_VERSION` hasil parsing shell `https://music.youtube.com/`, dengan fallback `"1.20250101.01.00"` (atau `"1.20260707.12.00"` untuk profil media fetch).
  - `Origin`: `"https://music.youtube.com"`
  - `X-Origin`: `"https://music.youtube.com"`
  - `Referer`: `"https://music.youtube.com/"`
  - `X-Goog-Visitor-Id`: `<visitorData>` (jika tersedia)
  - `Accept-Language`: Dihasilkan sesuai locale aktif (mis. `"en-US,en;q=0.9"`).
  - `User-Agent`: `"Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36"` (`WEB_USER_AGENT`).
- **Struktur JSON `context`:**
  ```json
  {
    "context": {
      "client": {
        "clientName": "WEB_REMIX",
        "clientVersion": "1.20250101.01.00",
        "hl": "en",
        "gl": "US",
        "visitorData": "<visitorData>"
      },
      "user": {
        "lockedSafetyMode": false,
        "onBehalfOfUser": "<dataSyncId>"
      },
      "request": {
        "useSsl": true
      }
    }
  }
  ```
- **Aturan Locale (`hl` & `gl`):**
  - `hl`: `"zh-TW"` / `"zh-CN"` untuk Tionghoa Tradisional/Sederhana, atau kode ISO-639-1 dua huruf (`"en"`, `"id"`, dsb.).
  - `gl`: `"TW"` / `"SG"` / `"US"`, kecuali pada `search`, `searchSuggestions`, dan `searchTypeahead` di mana `gl` **dikosongkan (`null`)** untuk locale non-Tionghoa agar YouTube melakukan geolokasi berbasis IP pengguna.

### 2.2 `ANDROID_MUSIC` (Browse Lirik & Media Fetch)
- **Browse Lirik (`browseMobile`):** Selalu **anonim** (tanpa cookie/auth), dipakai khusus mengambil tab lirik bertimestamp:
  - `X-YouTube-Client-Name`: `"21"`
  - `X-YouTube-Client-Version`: `"7.21.50"`
  - `client.clientName`: `"ANDROID_MUSIC"`, `client.clientVersion`: `"7.21.50"`.
- **Media Fetch Profile (`PlayerClient`):**
  - `clientVersion`: `"8.39.42"`
  - `User-Agent`: `"com.google.android.apps.youtube.music/8.39.42 (Linux; U; Android 15; en_US; Pixel 9 Pro; Build/AP4A.250205.002) gzip"`

### 2.3 `WEB` (Heat Markers / Most Replayed)
Digunakan khusus untuk `webNext` (`https://www.youtube.com/youtubei/v1/next?prettyPrint=false`), selalu **anonim**:
- `X-YouTube-Client-Name`: `"1"`
- `X-YouTube-Client-Version`: `"2.20260708.00.00"`
- `Origin`: `"https://www.youtube.com"`, `Referer`: `"https://www.youtube.com/"`

### 2.4 Profil Klien Pengambilan Media (`googlevideo.com`)
Saat mengunduh segmen audio dari URL CDN `googlevideo.com` (dicocokkan lewat parameter URL `c=` dan `cver=`):

| Klien | `clientVersion` | `Origin` | Catatan Header & Range Chunk |
|---|---|---|---|
| `VISIONOS` | `0.1` / `1.02` | `null` (jangan kirim Origin/Referer) | Direct URL Opus (`itag 251`), tanpa PO Token, chunk `1 MiB` |
| `IOS` / `IOS_RECENT` | `21.26.4` / `21.29.1` | `null` | `iPhone16,2; iOS 18_3_2` / `18_5`, chunk `1 MiB` |
| `ANDROID` | `21.26.364` | `null` | `Android 15; Pixel 9 Pro`, chunk `1 MiB` |
| `ANDROID_MUSIC` | `8.39.42` | `null` | `Android 15; Pixel 9 Pro`, chunk `1 MiB` |
| `ANDROID_VR` / `_LEGACY` | `1.65.10` / `1.43.32` | `null` | `oculus`, chunk **`512 KiB`** (`NARROW_RANGE_BYTES`) |
| `TVHTML5` | `7.20260707.07.00` | `https://www.youtube.com` | Smart-TV Tizen UA; `TVHTML5_SIMPLY*` memakai chunk **`512 KiB`** |
| `WEB_REMIX` | `1.20260707.12.00` | `https://music.youtube.com` | Memakai `WEB_USER_AGENT`, mendukung cookie + PO Token, chunk `1 MiB` |
| `WEB` | `2.20260708.00.00` | `https://www.youtube.com` | Memakai `WEB_USER_AGENT`, chunk `1 MiB` |

---

## 3. Matriks Endpoint Lengkap

| Operasi | HTTP | URL Lengkap | Klien / Auth | Ekstra Payload Body |
|---|---|---|---|---|
| **Browse** | `POST` | `https://music.youtube.com/youtubei/v1/browse` | `WEB_REMIX` (Signed-in jika ada cookie) | `browseId`, opsional `params` |
| **Browse Lirik Mobile** | `POST` | `https://music.youtube.com/youtubei/v1/browse` | `ANDROID_MUSIC` (Anonim) | `browseId` (`MPLYt...`), opsional `params` |
| **Browse Continuation** | `POST` | `https://music.youtube.com/youtubei/v1/browse` | `WEB_REMIX` (+ query `ctoken`, `continuation`, `type=next`) | `continuation` |
| **Search** | `POST` | `https://music.youtube.com/youtubei/v1/search` | `WEB_REMIX` (Anonim default; `gl=null` non-CJK) | `query`, opsional `params` |
| **Search Continuation** | `POST` | `https://music.youtube.com/youtubei/v1/search` | `WEB_REMIX` (+ query `ctoken`, `continuation`, `type=next`) | `continuation` |
| **Search Suggestions** | `POST` | `https://music.youtube.com/youtubei/v1/music/get_search_suggestions` | `WEB_REMIX` (Signed-in jika ada cookie) | `input` |
| **Watch Queue / Radio (`next`)** | `POST` | `https://music.youtube.com/youtubei/v1/next` | `WEB_REMIX` | `videoId`, `playlistId: "RDAMVM<videoId>"`, `isAudioOnly: true` |
| **Playlist Queue (`nextPlaylist`)** | `POST` | `https://music.youtube.com/youtubei/v1/next` | `WEB_REMIX` | opsional `videoId`, `playlistId`, opsional `params`, `isAudioOnly: true` |
| **Heat Markers (`webNext`)** | `POST` | `https://www.youtube.com/youtubei/v1/next?prettyPrint=false` | `WEB` (Anonim) | `videoId` |
| **Transcript / Captions** | `POST` | `https://music.youtube.com/youtubei/v1/get_transcript` | `WEB_REMIX` | `params`: Base64 dari byte protobuf `[10, videoId.len] + videoId.utf8` |
| **Player / Playback Tracking** | `POST` | `https://music.youtube.com/youtubei/v1/player` | `WEB_REMIX` | `videoId`, `contentCheckOk: true`, `racyCheckOk: true`, `playbackContext.contentPlaybackContext: { html5Preference: "HTML5_PREF_WANTS", referer: "https://music.youtube.com/watch?v=<videoId>", signatureTimestamp }` |
| **Account Menu** | `POST` | `https://music.youtube.com/youtubei/v1/account/account_menu` | `WEB_REMIX` (Signed-in) | `{}` |
| **Accounts List** | `POST` | `https://music.youtube.com/youtubei/v1/account/accounts_list` | `WEB_REMIX` (Signed-in) | `{}` |
| **Account Switcher** | `GET` | `https://www.youtube.com/getAccountSwitcherEndpoint` | `YOUTUBE_ORIGIN` (`SAPISIDHASH`) | Respons diawali guard XSSI `)]}'` |
| **Visitor Data Bootstrap** | `GET` | `https://www.youtube.com/sw.js_data` | Anonim (`WEB_USER_AGENT`) | Strip prefix 5 karakter; ekstrak regex `Cg[A-Za-z0-9_%-]{40,}` |
| **Session Scope (`ytcfg`)** | `GET` | `https://music.youtube.com/` | Signed-in Cookie + `SAPISIDHASH` | Parse regex `ytcfg` dari HTML |
| **Like / Dislike / Clear** | `POST` | `.../like/like`, `.../like/dislike`, `.../like/removelike` | `WEB_REMIX` (Signed-in) | `target: { videoId }` |
| **Save / Unsave Album/Playlist** | `POST` | `.../like/like`, `.../like/removelike` | `WEB_REMIX` (Signed-in) | `target: { playlistId }` |
| **Subscribe / Unsubscribe** | `POST` | `.../subscription/subscribe`, `.../subscription/unsubscribe` | `WEB_REMIX` (Signed-in) | `channelIds: [channelId]` |
| **Feedback (Hapus History)** | `POST` | `https://music.youtube.com/youtubei/v1/feedback` | `WEB_REMIX` (Signed-in) | `feedbackTokens: [token]` |
| **Create Playlist** | `POST` | `https://music.youtube.com/youtubei/v1/playlist/create` | `WEB_REMIX` (Signed-in) | `title`, `description`, `privacyStatus` (`PRIVATE`/`UNLISTED`/`PUBLIC`), opsional `videoIds` |
| **Delete Playlist** | `POST` | `https://music.youtube.com/youtubei/v1/playlist/delete` | `WEB_REMIX` (Signed-in) | `playlistId` (tanpa prefix `VL`) |
| **Edit Playlist** | `POST` | `https://music.youtube.com/youtubei/v1/browse/edit_playlist` | `WEB_REMIX` (Signed-in) | `playlistId` (tanpa prefix `VL`), `actions`: `ACTION_ADD_VIDEO`, `ACTION_REMOVE_VIDEO`, `ACTION_MOVE_VIDEO_BEFORE`, `ACTION_SET_PLAYLIST_NAME` |
| **Playback Stats Pings** | `GET` | `videostatsPlaybackUrl`, `atrUrl`, `videostatsWatchtimeUrl` | Signed-in (`statsHeaders`) | `ver=2`, `c=WEB_REMIX`, `cver=<ver>`, `cpn=<16-char nonce>`, `cplayer=UNIPLAYER`, `cbr=Chrome`, `cbrver=141.0.0.0`, `cos=Windows`, `cosver=10.0`, `hl`, `cr`; watchtime tambah `st=0`, `et`, `cmt`, `state=playing\|paused`, opsional `final=1`; `atr` hanya kirim `cpn` |

---

## 4. Daftar `browseId`, `SearchFilter.params` & Aturan Thumbnail

### 4.1 `browseId` Terverifikasi

| Tujuan Halaman | `browseId` | Catatan |
|---|---|---|
| Home Feed (mendukung *continuation*) | `FEmusic_home` | Rak beranda & rekomendasi personal |
| Explore | `FEmusic_explore` | Halaman jelajah |
| New Releases | `FEmusic_new_releases` | Rilisan album & single terbaru |
| Moods & Genres Index | `FEmusic_moods_and_genres` | Daftar kategori mood & genre |
| Mood / Genre Category | `FEmusic_moods_and_genres_category` | Memerlukan `params` kategori |
| Mixed for You | `FEmusic_mixed_for_you` | Supermix & My Mixes |
| Listening History | `FEmusic_history` | Riwayat pemutaran akun |
| Liked Music Playlist | `VLLM` | Auto-playlist lagu disukai |
| Library Songs | `FEmusic_liked_videos` | Lagu yang disimpan ke Library |
| Library Playlists | `FEmusic_liked_playlists` | Koleksi playlist pengguna |
| Library Albums | `FEmusic_liked_albums` | Koleksi album tersimpan |
| Library Artists (dari lagu) | `FEmusic_library_corpus_track_artists` | Artis dari lagu di Library |
| Library Subscriptions | `FEmusic_library_corpus_artists` | Artis yang di-subscribe |
| Library Podcasts | `FEmusic_library_non_music_audio_list` | Daftar podcast tersimpan |
| Song Credits | `MPTC<videoId>` | Detail kredit lagu |
| Album Page | `MPREb...` | Album disukai via backing playlist `OLAK5uy_...` / `VL...` |
| Playlist Page | `VL<playlistId>` | Prefix `VL` dihapus saat `edit_playlist` / `delete` |
| Artist Page | `UC...` | Channel ID artis |
| Lyrics Tab | `MPLYt...` | Diambil dari `next` → `tabRenderer.browseEndpoint` |

### 4.2 Filter Pencarian (`SearchFilter.params`)

| Filter | Nilai `params` | Wajib Login |
|---|---|---|
| `ALL` | `null` (tidak dikirim) | Tidak |
| `SONGS` | `EgWKAQIIAWoKEAkQChAFEAMQBA==` | Tidak |
| `VIDEOS` | `EgWKAQIQAWoKEAkQChAFEAMQBA==` | Tidak |
| `ALBUMS` | `EgWKAQIYAWoKEAkQChAFEAMQBA==` | Tidak |
| `ARTISTS` | `EgWKAQIgAWoKEAkQChAFEAMQBA==` | Tidak |
| `PLAYLISTS` | `EgWKAQIoAWoKEAkQChAFEAMQBA==` | Tidak |
| `LIBRARY` | `agIYBA==` | Ya (`requiresAuth = true`) |

### 4.3 Aturan Resolusi Thumbnail (`artworkAt(px)`)
- **Host Google (`*.ggpht.com`, `*.googleusercontent.com`):** Ganti pola regex `w\d+-h\d+` menjadi `w{px}-h{px}` dan `=s\d+` menjadi `=s{px}`.
- **Tangga Resolusi Standar:**
  - `ROW_ART_PX = 160` (baris lagu / antrean)
  - `CARD_ART_PX = 480` (kartu rak beranda)
  - `NOTIFICATION_ART_PX = 544` (SMTC / kontrol media OS)
  - `HEADER_ART_PX = 720` (header album/playlist)
  - `PLAYER_ART_PX = 1200` (layar penuh *Now Playing*)
- **Host YouTube (`i.ytimg.com`, `img.youtube.com`):** Gunakan `maxresdefault` (`>=480px`), `sddefault` (`>=240px`), atau `hqdefault` (fallback wajib jika `maxresdefault`/`sddefault` menjawab HTTP 404 pada unggahan lama).

---

## 5. Autentikasi, `SAPISIDHASH` & Brand Channel

1. **Ekstraksi Cookie SAPISID:** Periksa cookie dengan urutan prioritas tetap:
   `SAPISID` → `__Secure-3PAPISID` → `__Secure-1PAPISID`
2. **Penandatanganan Header `Authorization`:**
   ```text
   Authorization: SAPISIDHASH <unix_timestamp_detik>_<sha1_hex("<timestamp> <sapisid> <origin>")>
   ```
   `<origin>` adalah `https://music.youtube.com` (atau `https://www.youtube.com` untuk `getAccountSwitcherEndpoint`).
3. **Scoping Akun & Brand Channel (`ytcfg` / `account/accounts_list`):**
   - Ambil dari HTML `https://music.youtube.com/` atau hasil `accounts_list`:
     - `LOGGED_IN == "true"` (jika tidak true, abaikan field identitas untuk menghindari 401).
     - `DELEGATED_SESSION_ID` (`pageIdToken`) → kirim pada header `X-Goog-PageId` (hanya untuk brand channel; akun utama tidak memakai header ini).
     - `SESSION_INDEX` → kirim pada header `X-Goog-AuthUser` (default `"0"`).
     - `VISITOR_DATA` → tandai sebagai *session-bound*, kirim di `X-Goog-Visitor-Id` dan `context.client.visitorData`.
     - `DATASYNC_ID` → normalisasi jika mengandung `"||"` (ambil substring setelah `"||"`, fallback sebelum `"||"`); gunakan untuk `context.user.onBehalfOfUser`. *(Catatan desktop: `dataSyncId` yang kedaluwarsa dapat menyebabkan HTTP 400; lakukan refresh `ytcfg` saat HTTP 401/403 atau andalkan `X-Goog-AuthUser` + `X-Goog-PageId`.)*

---

## 6. Strategi Resolusi Stream, Byte Probe & PO Token

1. **Prioritas Format Audio:**
   - Utama: **Opus (`itag 251`)** (~160 kbps; atau **YouTube Premium Opus `itag 774`** `>=256 kbps` bila akun Premium tersedia).
   - Fallback: **AAC/MP4 (`itag 140`)** (~128 kbps).
2. **Peringatan Penting `adPlaybackContext`:**
   - **JANGAN** mengirim `adPlaybackContext: { pyv: true }` di body `/player`. Terukur di klien referensi bahwa flag tersebut menyebabkan `googlevideo.com` menolak seluruh range request melewati ~1,3–1,4 MB (~70 detik audio).
3. **Rantai Fallback Klien (`StreamResolver`):**
   - Urutan percobaan hingga maksimal **3 klien** per track: utamakan klien dengan direct URL tanpa PO Token (`VISIONOS` / `IOS` / `ANDROID_VR`), lalu jatuh ke `WEB_REMIX` / `WEB` (dengan cookie + PO Token untuk track *age-restricted* atau wajib login).
   - Setiap klien yang menolak stream (`403`, `404`, `410`) dimasukkan ke daftar eksklusi selama **10 menit** (`EXCLUDE_MS`).
   - Penolakan permanen (*age-gate* tanpa login, *geo-block*, *private*, *premium-only*) di-cache selama **10 menit** (`UNPLAYABLE_TTL_MS`).
   - URL stream valid di-cache maksimal **20 menit** (`URL_TTL_MS`, LRU 32 entri).
4. **Validasi Byte Probe Batas 1 MiB (`AUTH_BOUNDARY_BYTES`):**
   - Sebelum menandai stream valid dan memutarnya, lakukan HTTP `GET` ber-header `Range` (timeout **6 detik**) menggunakan profil header klien pembuat URL.
   - Jika `clen > 1 MiB + 16 KiB`, mulai `Range` dari offset `1048576` (1 MiB) untuk mendeteksi skenario CDN YouTube yang mengembalikan `403` setelah 1 MiB pertama.
   - Verifikasi status HTTP `2xx`, header `Content-Type: audio/*`, dan baca minimal `16 KiB` byte payload.
5. **Protokol BotGuard / PO Token (untuk klien web):**
   - Endpoint Google BotGuard:
     1. `POST https://www.youtube.com/api/jnn/v1/Create` dengan body `["O43z0dpjhgX20SCx4KAo"]`
     2. `POST https://www.youtube.com/api/jnn/v1/GenerateIT` dengan body `["O43z0dpjhgX20SCx4KAo", "<botguardResponse>"]`
     - Header: `Content-Type: application/json+protobuf`, `x-user-agent: grpc-web-javascript/0.1`.
   - `playerRequestPoToken` diikat ke `visitorData` (disimpan di `serviceIntegrityDimensions.poToken` pada request `/player`); `streamingDataPoToken` diikat ke `videoId` (disisipkan sebagai query parameter `&pot=` pada URL stream web).

---

## 7. Spesifikasi Penyedia Lirik Multi-Provider (`LyricsRepository`)

Seluruh provider dijalankan secara paralel (race) dengan timeout jaringan **6 detik** (`connectTimeout = 3 detik`) dan cache hasil **12 jam** per track. Kueri judul dibersihkan terlebih dahulu dari tag kemasan (`[Official Video]`, `(feat. ...)`, dll.) sambil mempertahankan penanda versi (`Remix`, `Live`, `Acoustic`) serta menghapus `" - Topic"` pada nama artis.

### 7.1 Urutan Prioritas Default (`LyricsSource`)

1. **`LRC_RED`** *(Word/Syllable-synced Apple TTML)*
   - Langsung via ISRC: `GET https://lrc.red/s/{ISRC}.ttml` (format ISRC: `[A-Z]{2}[A-Z0-9]{3}\d{7}`).
   - Fallback cari: `GET https://lrc.red/search.json?q={title} {artist}` → cocokkan judul, versi, artis, & durasi (`<= 3.0 detik`) → ambil `/s/{isrc}.ttml`.
2. **`BINI_LYRICS`** *(Word/Syllable-synced Apple TTML + Pre-race ISRC ≤2.5 detik)*
   - `GET https://lyrics-api.binimum.org/?isrc={isrc}` atau `?track={title}&artist={artist}&album={album}&duration={seconds}`.
   - Juga dipanggil sebelum race (`IDENTIFY_TIMEOUT_MS = 2500ms`) jika ISRC belum diketahui agar `LRC_RED` dapat menembak langsung via ISRC.
3. **`BETTER_LYRICS`** *(Word/Syllable-synced Apple TTML)*
   - `GET https://lyrics-api.boidu.dev/getLyrics?s={title}&a={artist}&d={seconds}&al={album}`
4. **`BETTER_LYRICS_PORTATO`** *(Word-synced QQ Music)*
   - `GET https://lyrics-api.boidu.dev/qq/getLyrics?s={title}&a={artist}&d={seconds}&al={album}`
5. **`LYRICS_PLUS`** *(Syllable-synced aggregator)*
   - Race mirror aktif:
     - `https://lyricsplus.prjktla.my.id/v2/lyrics/get`
     - `https://lyricsplus.binimum.org/v2/lyrics/get`
   - Query params: `title`, `artist`, opsional `duration` (detik), `album`, `isrc`.
6. **`UNISON`** *(TTML / LRC / Plain komunitas)*
   - `GET https://unison.boidu.dev/lyrics?song={title}&artist={artist}&album={album}&duration={seconds}`
7. **`YOUTUBE_TRANSCRIPT`** *(Line-synced captions)*
   - `POST https://music.youtube.com/youtubei/v1/get_transcript` dengan protobuf base64 `params`.
8. **`YOUTUBE_MUSIC`** *(Line-synced atau teks polos)*
   - Panggil `Innertube.next(videoId)` → temukan `tabRenderer` bertajuk `"Lyrics"` → ambil `browseEndpoint.{browseId, params}` (`MPLYt...`) → panggil `Innertube.browseMobile(browseId, params)` menggunakan **`ANDROID_MUSIC`** anonim → parse `timedLyricsData` (`lyricLine`, `startTimeMilliseconds`, `endTimeMilliseconds`), fallback ke `musicDescriptionShelfRenderer`.
9. **`KUGOU`** *(Line-synced LRC)*
   - Cari lagu: `GET https://mobileservice.kugou.com/api/v3/search/song?version=9108&plat=0&pagesize=8&showtype=0&keyword={title} - {artist} {album}` (toleransi durasi `<= 8 detik`) → ambil `hash`.
   - Cari kandidat lirik: `GET https://lyrics.kugou.com/search?ver=1&man=yes&client=pc&hash={hash}` → ambil `id` & `accesskey`.
   - Unduh LRC: `GET https://lyrics.kugou.com/download?fmt=lrc&charset=utf8&client=pc&ver=1&id={id}&accesskey={accesskey}` → decode Base64 UTF-8, bersihkan header kredit & filter pemberitahuan instrumental (`纯音乐.*欣赏`).
10. **`LRCLIB`** *(Line-synced LRC)*
    - Eksak: `GET https://lrclib.net/api/get?track_name={title}&artist_name={artist}&duration={seconds}` → baca `syncedLyrics`.
    - Fuzzy fallback: `GET https://lrclib.net/api/search?track_name={title}&artist_name={artist}` → pilih hasil dengan `syncedLyrics` paling mendekati durasi target. *(Penting: jangan kirim `duration = 0` pada exact get karena fuzzy match akan keliru memilih edit terpendek.)*
11. **`GENIUS`** *(Plain-text lazy fallback; hanya dipanggil jika seluruh provider synced di atas gagal)*
    - `User-Agent`: `"BitChord"` (non-browser untuk menghindari tantangan Cloudflare TLS/UA; timeout `8s` call / `4s` connect).
    - Cari: `GET https://genius.com/api/search/multi?q={query}` → ambil `sections[type="song"].hits[].result.url`.
    - Scrape HTML: `GET {result.url}` → ekstrak `div[data-lyrics-container=true]` (fallback `div.lyrics`).

*(Catatan: Provider `SimpMusic` dan `Megalobiz` bersifat `hidden = true` / dinonaktifkan secara default sesuai perilaku referensi.)*

### 7.2 Aturan Pemilihan Pemenang Race
- **Word/Syllable-synced** (TTML / Enhanced LRC / LyricsPlus) selalu menang atas *line-synced*.
- Jika fitur *Prefer Syllable Sync* aktif, race menunggu provider word-synced hingga selesai atau timeout sebelum menerima hasil *line-synced*.
- **Plain-text** (`Genius` atau deskripsi YouTube Music) hanya dipakai jika tidak ada lirik bertimestamp sama sekali.
</file>

<file path="AGENTS.md">
# Project: BitChord Desktop (Windows Native)

## Vision & Core Identity
Clean-room rewrite of the Android music client `kushagrasinghx/BitChord` into a lightweight native Windows desktop application using **Rust** and **Tauri v2**.
- **Design Motto:** "A modern YouTube Music client with clean aesthetics inspired from Apple Music."
- **Target Experience:** Bit-perfect/gapless audio playback, low memory footprint (<80 MB RAM), and a responsive layered frosted-glass UI native to Windows 11.
- **License:** GPL-3.0 (compatible with upstream BitChord; use `reference/BitChord-android` solely as a behavioral/protocol reference).

## Cargo Virtual Workspace Architecture
- `crates/bitchord-core`: 100% pure Rust library (completely UI- and OS-window-agnostic). Handles YouTube Music InnerTube API, remote `manifest.json` add-on resolution, `symphonia` decoding, `cpal` WASAPI output, `rusqlite` storage, multi-provider synced lyrics, and cover-art color palette extraction.
- `crates/bitchord-cli`: Lightweight CLI binary for testing InnerTube queries, add-on `manifest.json` resolution, and audio playback without launching the GUI.
- `src-tauri`: Thin Tauri v2 adapter for Windows 11 (`window-vibrancy` Mica/Acrylic effects), Windows SMTC (`windows` crate), system tray, and `#[tauri::command]` IPC bridges.
- `ui`: TypeScript + React frontend rendered in WebView2, replicating BitChord Android's Apple Music-inspired layout and animations.
- `reference/BitChord-android`: Local clone of the original Android repository (git-ignored). Inspect this folder when verifying InnerTube payloads, add-on query parameters, or UI proportions.

## Strict Architectural Rules
1. **Strict Core Isolation:** `crates/bitchord-core` MUST NEVER depend on `tauri`, `window-vibrancy`, `windows`, or any GUI/DOM crate. All state flows through clean Rust structs and traits.
2. **External Add-on Architecture (`manifest.json`):** Lossless (FLAC/ALAC) and external audio sources are resolved via remote HTTP/JSON add-ons installed by pasting a `.../manifest.json` URL (Stremio-style protocol, NOT an embedded JS/Lua runtime). If all installed add-ons fail, time out, or lack a match, playback MUST seamlessly fall back to YouTube Music (InnerTube).
3. **Real-Time Audio Thread Safety:** Never perform network I/O, disk reads, mutex locks that block, or heap allocations inside the `cpal` audio output callback. Use lock-free ring buffers between the decoder thread and audio output stream.
4. **Unified Error Handling:** Define structured errors with `thiserror` in `bitchord-core` and map them cleanly to serializable error payloads at the `src-tauri` IPC boundary.

## Development Workflow
- Before implementing protocol-sensitive modules (`innertube`, `addons`, `lyrics`), inspect `reference/BitChord-android` and document findings in `docs/`.
- Build and verify `bitchord-core` via `cargo test` or `bitchord-cli` before wiring UI components.
</file>

<file path=".github/workflows/release.yml">
name: Release Windows (Inno Setup)

on:
  push:
    tags:
      - "v*"
  workflow_dispatch:

permissions:
  contents: write

jobs:
  build-windows:
    runs-on: windows-latest
    defaults:
      run:
        shell: pwsh

    steps:
      - name: Checkout repository
        uses: actions/checkout@v4

      - name: Determine and validate release version
        id: version
        run: |
          if ($env:GITHUB_REF -like "refs/tags/v*") {
            $ver = $env:GITHUB_REF_NAME.Substring(1)
          } else {
            $conf = Get-Content "src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json
            $ver = [string]$conf.version
          }
          # Strict SemVer: blocks PowerShell / ISCC argument injection via crafted tag names.
          if ($ver -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') {
            throw "Invalid version '$ver': must match SemVer (e.g. 1.2.3 or 1.2.3-beta.1)."
          }
          "app_version=$ver" >> $env:GITHUB_OUTPUT
          Write-Host "Building BitChord v$ver"

      - name: Setup Node.js
        uses: actions/setup-node@v4
        with:
          node-version: 22
          cache: npm
          cache-dependency-path: ui/package-lock.json

      - name: Install UI dependencies
        working-directory: ui
        run: npm ci

      - name: Setup Rust toolchain
        uses: dtolnay/rust-toolchain@stable

      - name: Cache Rust build artifacts
        uses: Swatinem/rust-cache@v2

      - name: Build BitChord desktop binary (Tauri --no-bundle)
        env:
          # Embedded at compile time by crates/bitchord-core/build.rs. Never echo/log this value.
          BITCHORD_DEFAULT_RELAY_URL: ${{ secrets.BITCHORD_DEFAULT_RELAY_URL }}
        run: |
          .\ui\node_modules\.bin\tauri build --no-bundle

      - name: Compile Inno Setup installer
        env:
          APP_VERSION: ${{ steps.version.outputs.app_version }}
        run: |
          function Find-Iscc {
            @(
              (Get-Command iscc -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source),
              "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
              "C:\Program Files\Inno Setup 6\ISCC.exe",
              "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
            ) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
          }

          $iscc = Find-Iscc
          if (-not $iscc) {
            choco install innosetup -y --no-progress
            $iscc = Find-Iscc
          }

          if (-not $iscc) { throw "ISCC.exe not found after installation." }
          if ($env:APP_VERSION -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') { throw "Invalid version." }
          & $iscc "/DMyAppVersion=$env:APP_VERSION" ".\installer\bitchord.iss"
          if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE" }

      - name: Generate SHA-256 checksum
        env:
          APP_VERSION: ${{ steps.version.outputs.app_version }}
        run: |
          $dir = "target\release\bundle\inno"
          $installer = "BitChord_${env:APP_VERSION}_x64-setup.exe"
          $hash = (Get-FileHash (Join-Path $dir $installer) -Algorithm SHA256).Hash.ToLower()
          "$hash  $installer" | Out-File -FilePath (Join-Path $dir "SHA256SUMS.txt") -Encoding ascii
          Get-Content (Join-Path $dir "SHA256SUMS.txt")

      - name: Upload build artifact (for manual runs)
        uses: actions/upload-artifact@v4
        with:
          name: BitChord-${{ steps.version.outputs.app_version }}-windows-x64
          path: |
            target/release/bundle/inno/BitChord_${{ steps.version.outputs.app_version }}_x64-setup.exe
            target/release/bundle/inno/SHA256SUMS.txt

      - name: Publish GitHub Release
        if: startsWith(github.ref, 'refs/tags/v')
        uses: softprops/action-gh-release@v2
        with:
          draft: true
          generate_release_notes: true
          files: |
            target/release/bundle/inno/BitChord_${{ steps.version.outputs.app_version }}_x64-setup.exe
            target/release/bundle/inno/SHA256SUMS.txt
</file>

<file path="installer/bitchord.iss">
#define MyAppName "BitChord"
#ifndef MyAppVersion
  #define MyAppVersion "0.1.0"
#endif
#define MyAppPublisher "RifqiNabil-dev"
#define MyAppURL "https://github.com/RifqiNabil-dev"
#define MyAppExeName "bitchord-desktop.exe"

[Setup]
; ID unik aplikasi — jangan diubah setelah rilis agar update menimpa instalasi lama
AppId={{8F3B9C1A-4D2E-4A7B-9E15-6C0A2F8B1D44}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE
; Install per-user (tanpa popup Admin/UAC), sama seperti currentUser di NSIS
PrivilegesRequired=lowest
CloseApplications=yes
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\target\release\bundle\inno
OutputBaseFilename=BitChord_{#MyAppVersion}_x64-setup
SetupIconFile=..\src-tauri\icons\icon.ico
; Tampilan modern & dukungan DPI tajam
WizardStyle=modern
WizardImageFile=assets\wizard-sidebar-100.bmp,assets\wizard-sidebar-125.bmp,assets\wizard-sidebar-150.bmp,assets\wizard-sidebar-200.bmp
WizardSmallImageFile=assets\wizard-small-100.bmp,assets\wizard-small-125.bmp,assets\wizard-small-150.bmp,assets\wizard-small-200.bmp
Compression=lzma2/max
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\{#MyAppExeName}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#MyAppExeName}"; Flags: nowait postinstall skipifnotsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM {#MyAppExeName}"; Flags: runhidden; RunOnceId: "KillBitChord"

[UninstallDelete]
Type: filesandordirs; Name: "{app}"

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if (CurUninstallStep = usPostUninstall) and (not UninstallSilent) then
  begin
    if MsgBox('Do you also want to remove all BitChord user data (database, playback history, sign-in sessions, and cache)?',
              mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DelTree(ExpandConstant('{localappdata}\com.bitchord.desktop'), True, True, True);
      DelTree(ExpandConstant('{localappdata}\BitChord'), True, True, True);
    end;
  end;
end;
</file>

<file path="Cargo.toml">
[workspace]
resolver = "2"
members = [
    "crates/bitchord-core",
    "crates/bitchord-cli",
    "src-tauri",
]

[workspace.package]
version = "0.1.0"
edition = "2021"
license = "GPL-3.0-only"
rust-version = "1.82"

[workspace.dependencies]
bitchord-core = { path = "crates/bitchord-core" }
tokio = { version = "1", features = ["full"] }
reqwest = { version = "0.12", default-features = false, features = ["rustls-tls", "json", "stream", "gzip", "brotli"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
thiserror = "2"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
rusqlite = { version = "0.44", features = ["bundled"] }
symphonia = { version = "0.5", default-features = false, features = ["flac", "isomp4", "mkv", "aac", "mp3", "ogg", "pcm"] }
opuscule = "0.2"
cpal = "0.15"
ringbuf = "0.5"
image = { version = "0.25", default-features = false, features = ["jpeg", "png", "webp"] }
color-thief = "0.2"
url = "2"
sha1 = "0.10"
hex = "0.4"
sha2 = "0.10"
uuid = { version = "1", features = ["v4", "serde"] }
rand = "0.10"
chrono = { version = "0.4", features = ["serde"] }
clap = { version = "4", features = ["derive"] }
tokio-tungstenite = { version = "0.24", features = ["rustls-tls-webpki-roots"] }
futures-util = { version = "0.3", features = ["sink"] }

[profile.dev.package.opuscule]
opt-level = 3
</file>

</files>
