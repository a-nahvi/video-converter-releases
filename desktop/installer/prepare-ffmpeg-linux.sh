#!/usr/bin/env bash
set -euo pipefail

installer=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
destination="$installer/../src-tauri/ffmpeg"
archives="$installer/.cache/linux-sources"
mkdir -p "$archives" "$destination/licenses"

ffmpeg=ffmpeg-9.1.tar.xz
x264=x264_0.165.3223+git20250910.0480cb0.orig.tar.xz
vpx=libvpx-1.15.2.tar.gz
opus=opus-1.6.1.tar.gz

download() {
  local filename=$1 url=$2 sha256=$3
  if [[ ! -f "$archives/$filename" ]]; then
    curl --fail --location --retry 3 --connect-timeout 15 --max-time 180 \
      --output "$archives/$filename.part" "$url"
    printf '%s  %s\n' "$sha256" "$archives/$filename.part" | sha256sum --check --strict
    mv -- "$archives/$filename.part" "$archives/$filename"
  fi
  printf '%s  %s\n' "$sha256" "$archives/$filename" | sha256sum --check --strict
}

download "$ffmpeg" "https://ffmpeg.org/releases/$ffmpeg" \
  1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433
download "$x264" "https://deb.debian.org/debian/pool/main/x/x264/$x264" \
  de68ca43d0c6e09baeb86a38ed5cde86b0a84a21d6babcc569804201dc9df133
download "$vpx" https://codeload.github.com/webmproject/libvpx/tar.gz/refs/tags/v1.15.2 \
  26fcd3db88045dee380e581862a6ef106f49b74b6396ee95c2993a260b4636aa
download "$opus" "https://downloads.xiph.org/releases/opus/$opus" \
  6ffcb593207be92584df15b32466ed64bbec99109f007c82205f0194572411a1

sources="$installer/../dist/VideoConverter-FFmpeg-linux-source.tar.xz"
mkdir -p -- "$(dirname -- "$sources")"
tar -cJf "$sources" -C "$archives" "$ffmpeg" "$x264" "$vpx" "$opus" \
  -C "$installer" prepare-ffmpeg-linux.sh

build_id=$(sha256sum -- "${BASH_SOURCE[0]}" | cut -d ' ' -f 1)
if [[ -x "$destination/ffmpeg" && -x "$destination/ffprobe" && \
      -f "$destination/.linux-build-id" && $(cat "$destination/.linux-build-id") == "$build_id" ]]; then
  exit 0
fi

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
prefix="$work/prefix"
jobs=${VC_BUILD_JOBS:-$(nproc)}
export PKG_CONFIG_PATH="$prefix/lib/pkgconfig"

extract() {
  mkdir -- "$work/$2"
  tar -xf "$archives/$1" -C "$work/$2" --strip-components=1
}

extract "$ffmpeg" ffmpeg
extract "$x264" x264
extract "$vpx" vpx
extract "$opus" opus

(
  cd "$work/x264"
  ./configure --prefix="$prefix" --enable-static --enable-pic --disable-cli --disable-opencl
  make -j"$jobs"
  make install
)
(
  cd "$work/vpx"
  ./configure --prefix="$prefix" --target=x86_64-linux-gcc --enable-pic \
    --enable-vp9-highbitdepth --disable-examples --disable-unit-tests --disable-docs --disable-tools
  make -j"$jobs"
  make install
)
(
  cd "$work/opus"
  ./configure --prefix="$prefix" --enable-static --disable-shared --disable-doc --disable-extra-programs
  make -j"$jobs"
  make install
)
(
  cd "$work/ffmpeg"
  ./configure --pkg-config-flags=--static --disable-autodetect --disable-doc --disable-ffplay \
    --disable-network --disable-debug --enable-gpl --enable-libx264 --enable-libvpx --enable-libopus
  make -j"$jobs" ffmpeg ffprobe
  strip ffmpeg ffprobe
  install -m 755 ffmpeg ffprobe "$destination/"
  install -m 644 COPYING.GPLv2 "$destination/LICENSE"
)

install -m 644 "$work/x264/COPYING" "$destination/licenses/x264.txt"
install -m 644 "$work/vpx/LICENSE" "$destination/licenses/libvpx.txt"
install -m 644 "$work/vpx/PATENTS" "$destination/licenses/libvpx-patents.txt"
install -m 644 "$work/opus/COPYING" "$destination/licenses/opus.txt"
cat > "$destination/SOURCE.txt" <<EOF
The bundled FFmpeg and FFprobe are separate programs under the GNU GPL version 2 or later.
Complete corresponding source and the build script are provided with the Video Converter release in:
VideoConverter-FFmpeg-linux-source.tar.xz

FFmpeg: https://ffmpeg.org/releases/$ffmpeg
x264: https://deb.debian.org/debian/pool/main/x/x264/$x264
libvpx: https://github.com/webmproject/libvpx/tree/v1.15.2
Opus: https://downloads.xiph.org/releases/opus/$opus
EOF
printf '%s\n' "$build_id" > "$destination/.linux-build-id"
