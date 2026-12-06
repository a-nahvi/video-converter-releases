<div align="center">
  <h1>Video Converter</h1>
  <p>Batch video conversion for Windows and Linux. Export encrypted HLS, MP4 and WebM on your device, with optional ZIP per video and an English or Persian interface.</p>
  <h2><a href="https://github.com/a-nahvi/video-converter-releases/releases/download/v1.9.2/VideoConverter-1.9.2-windows-x64-setup.exe">Download for Windows x64</a></h2>
  <p><a href="#linux-x64">Linux packages</a> · <a href="README.fa.md">راهنمای فارسی</a> · <a href="https://github.com/a-nahvi/video-converter-releases/releases/latest">Latest release</a></p>
</div>

## Install on Windows

1. Run the **Windows x64** installer above. For a new installation, select a folder in **Choose Install Location**. For an upgrade, close the app and run the installer to update the existing installation in place.
2. Open **Video Converter** from the Start menu. Setup downloads Microsoft Edge WebView2 if needed.

## Linux x64

| Download | Use on | Install or run |
| --- | --- | --- |
| [AppImage](https://github.com/a-nahvi/video-converter-releases/releases/download/v1.9.2/VideoConverter-1.9.2-linux-x64.AppImage) | Linux x64 with glibc 2.35 or later | `chmod +x VideoConverter-1.9.2-linux-x64.AppImage` then `./VideoConverter-1.9.2-linux-x64.AppImage` |
| [DEB](https://github.com/a-nahvi/video-converter-releases/releases/download/v1.9.2/VideoConverter-1.9.2-linux-x64.deb) | Ubuntu 22.04+, Debian 12+ | `sudo apt install ./VideoConverter-1.9.2-linux-x64.deb` |
| [RPM](https://github.com/a-nahvi/video-converter-releases/releases/download/v1.9.2/VideoConverter-1.9.2-linux-x64.rpm) | Fedora x64 | `sudo dnf install ./VideoConverter-1.9.2-linux-x64.rpm` |

On a system without FUSE 2, run the AppImage with `--appimage-extract-and-run`. The three packages include FFmpeg and FFprobe with the encoders used by the app. [Release notes and checksums](https://github.com/a-nahvi/video-converter-releases/releases/latest)

![Video Converter with a batch of sample videos and estimated output sizes](docs/video-converter.png)

## Convert a batch

1. Drop videos into the app or add them with the file picker.
2. Select the gear in a queue row to choose that video's format, ZIP packaging and name. The queue shows the output name and estimated size before conversion.
3. Use **Settings** (تنظیمات) to change the defaults, quality, resolution or destination for future jobs.
4. Start the batch. In **History** (تاریخچه), you can play a result, locate it in your file manager or remove its history entry.

## Language and appearance

Use the navigation bar below the window title to move between Convert videos, History, Settings and Updates. Under **Settings → Basic**, choose English or فارسی and set the appearance to Light, Dark or Match system. Changes apply and save automatically.

| Output | Saved files | Default destination beside the input |
| --- | --- | --- |
| HLS | `playlist.m3u8`, `.ts` segments and a `.key` file when AES-128 is on | `output_hls` |
| MP4 | H.264 video with AAC audio when present | `output_video` |
| WebM | VP9 video with Opus audio when present | `output_video` |

ZIP packaging and HLS are enabled by default, with 10-second segments, AES-128 encryption and a maximum width of 1024 px. Without ZIP, MP4 and WebM save as normal video files. HLS saves as a folder with its playlist, segments and matching key. Keep the HLS files together for playback or hosting.

## Updates and local processing

With automatic checks enabled, the app checks public GitHub release files at launch and every six hours while open and announces new versions. Use **Settings → Basic** to change this preference or **Updates** to check manually. On Windows and AppImage, choose **Download and install** to get the signed installer. The app verifies the signature and installs when the queue is idle. On DEB and RPM, the **Updates** page opens the matching package for installation with the system package manager. If an earlier Windows version asks for a GitHub token, run the current installer once to migrate. [Release history](https://github.com/a-nahvi/video-converter-releases/releases)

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

The build writes AppImage, DEB and RPM to `desktop/dist`. Official Windows and Linux packages include rendered Iconly assets and hover animations. A clean checkout uses text labels for controls when the publisher's artwork is unavailable. [Packaging guide](desktop/installer/README.md) · [Build and test workflow](.github/workflows/desktop.yml)

## License

The original project code is available under the [MIT License](LICENSE). Bundled components retain their own [licenses](docs/third-party.md).

## Support

Use GitHub Issues to report a problem or request a feature in Persian or English. Include the app version from **Updates** (به‌روزرسانی) and the steps to reproduce the problem. [Open an issue](https://github.com/a-nahvi/video-converter-releases/issues/new/choose)
