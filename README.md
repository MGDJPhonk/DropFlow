# DropFlow

DropFlow is a free, open-source, local-first desktop app for turning a song into a batch of promotional videos. Built for independent music producers who want to spend less time editing and more time releasing.

> Status: **v0.1.0**. This repository contains the real Tauri + Rust + React application, not a mockup.

## What DropFlow does

- Import a song and manage per-project audio (original + slowed/sped-up variants that shift speed and pitch together, plus pitch-preserving variants via API).
- Transcribe lyrics locally with downloadable Whisper CLI/model binaries, or sync/edit SRT lyrics manually.
- Style subtitles (including karaoke ASS), render subtitle previews, and save reusable presets.
- Pull footage from Pixabay (with your own API key, with attribution) or import local clips.
- Build multi-clip timelines and generate batches of promo videos (up to 50 variants) with real FFmpeg rendering and a persistent, resumable queue.
- Recover/relink missing project media, export/regenerate individual videos, and plan posts on a local calendar with native OS reminders.
- Optional GitHub Releases update check with manual installer download (never silent installation).

No accounts. No subscriptions. No cloud backend. No telemetry. No watermarks.

## Download (installers)

Pre-built installers are published on [GitHub Releases](https://github.com/MGDJPhonk/DropFlow/releases/latest):

| Platform | Installer | Notes |
| --- | --- | --- |
| Windows x64 | `DropFlow_<version>_x64-setup.exe` (NSIS) or `DropFlow_<version>_x64_en-US.msi` (MSI) | Unsigned build: click **More info → Run anyway** if SmartScreen prompts. WebView2 is required (present on Windows 10/11). FFmpeg can be downloaded inside Settings or installed system-wide. |
| macOS Apple Silicon (M1–M4) | `DropFlow_<version>_aarch64.dmg` | Unsigned/unnotarized build: right-click **Open** on first launch, or run `xattr -cr /Applications/DropFlow.app`. Install FFmpeg (`brew install ffmpeg`) and `whisper-cli` (`brew install whisper-cpp`) via Homebrew. |
| macOS Intel | `DropFlow_<version>_x64.dmg` | Same notes as Apple Silicon above (unsigned build + Homebrew FFmpeg/`whisper-cli`). |
| Linux x86_64 | `DropFlow_<version>_amd64.AppImage` or `dropflow_<version>_amd64.deb` | AppImage: `chmod +x` then run (requires WebKitGTK 4.1; on Ubuntu 22.04+: `sudo apt install libwebkit2gtk-4.1-0`). `.deb`: `sudo apt install ./dropflow_<version>_amd64.deb`. Install FFmpeg via `sudo apt install ffmpeg`. |

Whisper models are downloaded locally by the app (managed `whisper-cli` auto-download is supported on Windows x64 and Linux x64; on macOS install `whisper-cpp` via Homebrew). Builds are produced by GitHub Actions in `.github/workflows/release.yml` when a `v*` tag is pushed.

## Tech stack

- **Desktop:** Tauri 2 (Rust backend, WebView frontend)
- **Frontend:** React + TypeScript + Vite
- **Data:** SQLite (local, migrated)
- **Media:** FFmpeg (managed binaries, hwaccel detection + CPU fallback)
- **Transcription:** local Whisper (whisper.cpp-compatible), downloadable models

## Development (Windows)

Prereqs: Node.js (npm), Rust stable (MSVC toolchain), Visual Studio Build Tools (C++), WebView2.

```powershell
npm install
npm run tauri dev
```

Build:

```powershell
npm run build          # frontend
npm run tauri build    # desktop bundle
```

Rust toolchain/data directories can be relocated (recommended on low-disk C: drives) via `CARGO_HOME`/`RUSTUP_HOME` and `src-tauri/.cargo/config.toml` `target-dir`.

Windows x64 is the primary tested platform. macOS (universal) and Linux (x86_64) bundles are built via GitHub Actions on native runners; macOS and Linux code paths (including native reminders and local Whisper CLI detection/install) are less battle-tested than Windows.

## Project layout

- `src/` — React UI (features, components, store, i18n, styles)
- `src-tauri/src/` — Rust backend (commands, db/migrations, media, render)
- `docs/` — plan and progress notes

## License

Apache-2.0. See `LICENSE` and `THIRD_PARTY_NOTICES.md`.
