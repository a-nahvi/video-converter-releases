# Third-party notices

## FFmpeg

The Windows installer bundles the FFmpeg and FFprobe 9.1 essentials build for Windows x64 by Gyan Doshi. Its GNU GPL v3 license, build information and source references are installed in the `ffmpeg` subfolder. [Windows build](https://github.com/GyanD/codexffmpeg/releases/tag/9.1) · [FFmpeg source revision](https://github.com/FFmpeg/FFmpeg/commit/74e4393595) · [Source archive](https://github.com/FFmpeg/FFmpeg/archive/74e4393595.tar.gz)

The Linux packages bundle separate FFmpeg and FFprobe 9.1 executables built with libx264, libvpx and Opus. The corresponding source for the Linux executables and their build script are available as `VideoConverter-FFmpeg-linux-source.tar.xz` alongside the installers. The GPL version 2 license text, codec license notices and upstream source references are installed under `ffmpeg`. [Linux build script](../desktop/installer/prepare-ffmpeg-linux.sh) · [Release assets](https://github.com/a-nahvi/video-converter-releases/releases/latest)

## Interface

- The app uses Bootstrap under the MIT License. [Bootstrap license](https://github.com/twbs/bootstrap/blob/main/LICENSE)
- HLS playback uses hls.js under the Apache License 2.0. [hls.js license](https://github.com/video-dev/hls.js/blob/master/LICENSE)
- The Persian interface uses the Vazirmatn typeface under the SIL Open Font License 1.1. [Vazirmatn license](https://github.com/rastikerdar/vazirmatn/blob/master/OFL.txt)
- Official Windows and Linux packages embed rendered interface icons and animations from Iconly. Publisher artwork is prepared outside the source repository. [Iconly licensing guide](https://iconly.pro/pages/licensing-guide)
