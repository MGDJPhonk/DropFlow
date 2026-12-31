# DropFlow

**Turn your music into promotional videos, effortlessly.**

DropFlow is a free, open-source desktop app that helps music producers
create promotional videos for their tracks. Import a song, add lyrics
and footage, customize your subtitles, and generate multiple videos
ready to share on social media.

Whether you're promoting a new release or creating content for your next
track, DropFlow makes the process faster and easier.

## ✨ Features

-   **Easy audio management** --- Import your tracks and create
    slowed-down, sped-up, or pitch-shifted versions.
-   **Automatic lyrics** --- Generate lyrics from your audio
    automatically, or add and edit them yourself.
-   **Custom subtitles** --- Choose your own subtitle styles, colors,
    animations, and karaoke effects. Save your favorite styles for
    later.
-   **Video footage** --- Find free footage through Pixabay or use your
    own video clips.
-   **Multiple video variations** --- Combine different clips and create
    up to 50 promotional videos from a single project.
-   **Built-in video rendering** --- Generate your finished videos
    directly inside DropFlow.
-   **Project management** --- Save your projects and pick up right
    where you left off.
-   **Missing file recovery** --- Easily reconnect audio and video files
    if they've been moved or deleted.
-   **Post scheduling** --- Plan your upcoming promotional posts with a
    built-in calendar and desktop reminders.

## 🔒 Free, private, and yours

DropFlow is designed to give you control over your projects.

-   Completely free and open-source.
-   No accounts or registration required.
-   No subscriptions or hidden fees.
-   Your projects and files stay on your computer.
-   No cloud storage or telemetry.
-   No watermarks on exported videos.

## 📥 Download

Download the latest version from [GitHub
Releases](https://github.com/MGDJPhonk/DropFlow/releases/latest).

### Supported platforms

  Platform                 Available downloads
  ------------------------ ----------------------------
  Windows 10/11 (64-bit)   `.exe` installer or `.msi`
  macOS (Apple Silicon)    `.dmg` installer
  macOS (Intel)            `.dmg` installer
  Linux (64-bit)           `.AppImage` or `.deb`

### Installation notes

**Windows** - Download and run the installer. - If Windows SmartScreen
displays a warning, select **More info → Run anyway**. - FFmpeg can be
installed through DropFlow's settings.

**macOS** - The current builds are not signed or notarized. You may need
to right-click the app and select **Open** on first launch. - Install
FFmpeg and Whisper using Homebrew:

``` bash
brew install ffmpeg
brew install whisper-cpp
```

**Linux** - For AppImage, make the file executable before launching:

``` bash
chmod +x DropFlow_*.AppImage
```

-   For Debian/Ubuntu:

    ``` bash
    sudo apt install ./dropflow_*.deb
    sudo apt install ffmpeg
    ```

Whisper downloads its required models locally, so you don't need to find
or install them manually on supported platforms.

## 🛠️ Building from source

Want to build DropFlow yourself or contribute to development?

You'll need:

-   Node.js and npm
-   Rust
-   Visual Studio Build Tools (Windows)
-   WebView2 (Windows)

On Windows, clone the repository and run:

``` bash
npm install
npm run tauri dev
```

To create a production build:

``` bash
npm run build
npm run tauri build
```

## ⚙️ Built with

DropFlow is powered by:

-   Tauri and Rust
-   React and TypeScript
-   SQLite
-   FFmpeg
-   Whisper for automatic lyric transcription

## 📂 Project structure

-   `src/` --- Application interface and features.
-   `src-tauri/` --- Desktop application backend.
-   `docs/` --- Development documentation.

## 📋 Project status

**Current version: v0.1.0**

DropFlow is actively being developed. Windows is currently the primary
tested platform, while macOS and Linux builds are also available but may
have some less-tested features.

## 📄 License

DropFlow is licensed under the **Apache License 2.0**.

See [LICENSE](LICENSE) and
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for more information.
