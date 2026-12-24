# DropFlow Build Plan (living)

## Confirmed decisions (from spec + user go-ahead)
- Stack: Tauri 2 + Rust + React/TS + Vite + SQLite. Local-first, Apache-2.0.
- JS pkg mgr: npm. Toolchain and Cargo target directory may be relocated via `CARGO_HOME`/`RUSTUP_HOME` and `.cargo/config.toml`.
- DB: rusqlite in Rust (source of truth) + migrations; Tauri commands expose domain ops.
- FFmpeg: managed binaries (LGPL-compatible build), safe arg lists, hwaccel detect + CPU fallback.
- Transcription: local whisper.cpp-compatible CLI behind `TranscriptionProvider` interface; downloadable models; progress/cancel.
- No cloud backend/telemetry/accounts. Pixabay key user-supplied, stored via OS credential store.
- Project media: copy or reference; missing-file relink. `.dropflow` package = zip w/ manifest, safe extraction.
- Rendering: persistent queue, bounded parallelism, per-job state/progress, never fake outputs.

## Milestones (execute in order, real features)
1. Foundation: app shell, design system, nav, settings, SQLite+migrations, project CRUD, autosave.
2. Audio: import/playback/waveform/variants/slowed + timestamp scaling.
3. Lyrics: whisper transcription+model mgmt, manual sync workspace, SRT import/export, subtitle styling.
4. Footage: Pixabay search/download/cache, local import/library, crop/preview.
5. Rendering: FFmpeg pipeline, hwaccel, effects, queue, batch up to 50.
6. Editing: preview, simple+advanced timeline editor, per-video regenerate.
7. Publishing: local calendar, native notifications/scheduling.
8. Finalization: packages/templates/i18n/recovery/updates/diagnostics/security/tests/packaging.

## Current status
- [x] Milestones 1–8 implemented (v0.1.0): app shell, SQLite, audio variants, local Whisper, subtitles/karaoke, Pixabay + local footage, real FFmpeg rendering and persistent queue, timeline editor, batch up to 50, calendar/native reminders, templates/i18n/recovery/updater/diagnostics.
- [x] Verified on Windows x64: frontend build, Rust unit tests + real FFmpeg smokes, `cargo check`, `tauri dev` startup.
- [ ] Platform bundles and native reminders on macOS/Linux require validation on those hosts.
