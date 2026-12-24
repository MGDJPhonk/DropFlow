# Third-Party Notices

DropFlow is licensed under Apache-2.0 (see `LICENSE`). It depends on third-party open-source components which remain under their own licenses.

## Core runtime / build dependencies
- **Tauri** (MIT/Apache-2.0) — desktop framework. https://tauri.app
- **React** (MIT) — UI library. https://react.dev
- **Vite** (MIT) — frontend build tool. https://vite.dev
- **rusqlite** (MIT) — SQLite bindings for Rust (bundled SQLite is public domain). https://github.com/rusqlite/rusqlite
- **serde / serde_json** (MIT/Apache-2.0) — serialization.
- **chrono**, **uuid**, **dirs**, **tokio**, **thiserror** — Rust utilities (MIT/Apache-2.0; see each crate).

## Media / transcription (managed at runtime, not all bundled in-repo)
- **FFmpeg** — used for media processing. DropFlow is designed to use **LGPL-compatible** FFmpeg builds (no GPL-only/nonfree components) to remain compatible with Apache-2.0 distribution. The exact build, version, and license text for any bundled/distributed FFmpeg binary MUST be included alongside that binary in releases. https://ffmpeg.org/legal.html
- **whisper.cpp** (MIT) - local speech-to-text CLI and models, downloaded on demand by the user (Windows x64, Linux x64/arm64; macOS and other platforms require a locally installed `whisper-cli`). https://github.com/ggerganov/whisper.cpp
- **Whisper models** — model weights are distributed under their upstream licenses/terms (OpenAI Whisper model card); users choose/download models explicitly.

## Assets / APIs
- **Pixabay API** — optional, user-supplied API key; usage subject to Pixabay Terms/License. https://pixabay.com/api/docs/
- **Icons/fonts** included in-repo must be permissively licensed; do not add proprietary fonts/assets without redistribution permission.

This file is a summary. For authoritative license terms, consult each upstream project. Release artifacts must include the applicable third-party license texts for bundled components (especially FFmpeg).
