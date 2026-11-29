<div align="center">
  <h1>Video Converter</h1>
  <p>Batch video conversion for Windows and Linux. Create encrypted HLS packages or MP4 and WebM archives on your device, in English or Persian.</p>
  <h2><a href="https://github.com/a-nahvi/video-converter-releases/releases/download/v1.8.0/VideoConverter-1.8.0-windows-x64-setup.exe">Download for Windows x64</a></h2>
  <p><a href="#linux-x64">Linux packages</a> · <a href="README.fa.md">راهنمای فارسی</a> · <a href="https://github.com/a-nahvi/video-converter-releases/releases/latest">Latest release</a></p>
</div>

## Install on Windows

1. Run the **Windows x64** installer above. For a new installation, select a folder in **Choose Install Location**. For an upgrade, close the app and run the installer to update the existing installation in place.
2. Open **Video Converter** from the Start menu. Setup downloads Microsoft Edge WebView2 if needed.

## Linux x64

| Download | Use on | Install or run |
| --- | --- | --- |
| [AppImage](https://github.com/a-nahvi/video-converter-releases/releases/download/v1.8.0/VideoConverter-1.8.0-linux-x64.AppImage) | Linux x64 with glibc 2.35 or later | `chmod +x VideoConverter-1.8.0-linux-x64.AppImage` then `./VideoConverter-1.8.0-linux-x64.AppImage` |
| [DEB](https://github.com/a-nahvi/video-converter-releases/releases/download/v1.8.0/VideoConverter-1.8.0-linux-x64.deb) | Ubuntu 22.04+, Debian 12+ | `sudo apt install ./VideoConverter-1.8.0-linux-x64.deb` |
| [RPM](https://github.com/a-nahvi/video-converter-releases/releases/download/v1.8.0/VideoConverter-1.8.0-linux-x64.rpm) | Fedora x64 | `sudo dnf install ./VideoConverter-1.8.0-linux-x64.rpm` |

On a system without FUSE 2, run the AppImage with `--appimage-extract-and-run`. The three packages include FFmpeg and FFprobe with the encoders used by the app. [Release notes and checksums](https://github.com/a-nahvi/video-converter-releases/releases/latest)

![Video Converter with a batch of sample videos and estimated ZIP sizes](docs/video-converter.png)

## Convert a batch

1. Drop videos into the app or add them with the file picker.
2. In **Settings** (تنظیمات), choose the output format, quality, resolution and destination. The queue shows an estimated size range for each output before you start.
3. Review or edit the suggested Finglish filenames. Start the batch, then use **History** (تاریخچه) to play the result, locate its ZIP in your file manager or remove the history entry.

## App language

In **Settings → App language** (تنظیمات ← زبان برنامه), choose English for a left-to-right layout or فارسی for a right-to-left layout. The app applies the change immediately and remembers it when you reopen it.

| Output | Contents of each ZIP | Default destination beside the input |
| --- | --- | --- |
| HLS | `playlist.m3u8`, `.ts` segments and a `.key` file when AES-128 is on | `output_hls` |
| MP4 | H.264 video with AAC audio when present | `output_video` |
| WebM | VP9 video with Opus audio when present | `output_video` |

HLS is selected by default, with 10-second segments, AES-128 encryption and a maximum width of 1024 px. The app keeps the original aspect ratio. For `session-01.zip`, the encryption key is named `session-01.key`. The playlist references that key by its relative path. Extract and keep the HLS files together for playback or hosting.

## Updates and local processing

The app checks public GitHub release files at launch and every six hours while open. Windows and AppImage verify the signed update and install it when the queue is idle. On DEB and RPM, the **Updates** page links to the matching package for installation with the system package manager. If an earlier Windows version asks for a GitHub token, run the current installer once to migrate. [Release history](https://github.com/a-nahvi/video-converter-releases/releases)

Conversion, filename transliteration, playback and history run on your device. The updater connects to GitHub over HTTPS. Video Converter is built with Rust and Tauri and uses FFmpeg for encoding. Bundled libraries and FFmpeg source information are listed in the [third-party notices](docs/third-party.md).

## Build from source

### Windows

Use Windows x64, PowerShell 7, the Rust MSVC toolchain, Visual Studio Build Tools with Desktop development with C++, WebView2 and Tauri CLI 2. Place FFmpeg and FFprobe on your `PATH` to convert videos in a development build.

```powershell
.\desktop\installer\prepare-development.ps1
Set-Location desktop/src-tauri
cargo test --locked
cargo tauri build --no-bundle --ci
```

### Linux

The packaging guide lists the Tauri libraries and FFmpeg build dependencies for Ubuntu 22.04 x64. Run the build from the repository root.

```bash
bash desktop/installer/build-linux.sh
```

The build writes AppImage, DEB and RPM to `desktop/dist`. A clean checkout generates its own application icon and uses text labels for controls when the publisher's icon set is unavailable. [Packaging guide](desktop/installer/README.md) · [Build and test workflow](.github/workflows/desktop.yml)

## License

The original project code is available under the [MIT License](LICENSE). Bundled components retain their own [licenses](docs/third-party.md).

## Support

Use GitHub Issues to report a problem or request a feature in Persian or English. Include the app version from **Updates** (به‌روزرسانی) and the steps to reproduce the problem. [Open an issue](https://github.com/a-nahvi/video-converter-releases/issues/new/choose)
