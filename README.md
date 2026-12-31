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

Windows x64 is the primary tested platform. macOS and Linux code paths are implemented (including native reminders and local Whisper CLI detection/install), but bundles have not been validated from a Windows development host.

## Project layout

- `src/` — React UI (features, components, store, i18n, styles)
- `src-tauri/src/` — Rust backend (commands, db/migrations, media, render)
- `docs/` — plan and progress notes

## License

Apache-2.0. See `LICENSE` and `THIRD_PARTY_NOTICES.md`.
