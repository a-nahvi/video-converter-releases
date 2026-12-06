#!/usr/bin/env bash
set -euo pipefail

installer=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
desktop=$(cd "$installer/.." && pwd)
cd "$desktop/src-tauri"

if [[ $(uname -m) != x86_64 ]]; then
  printf 'Build the x64 Linux packages on an x86_64 Linux host.\n' >&2
  exit 1
fi
version=$(sed -n 's/^  "version": "\([0-9.]*\)",[[:space:]]*$/\1/p' tauri.conf.json)
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  printf 'Could not read a stable version from tauri.conf.json.\n' >&2
  exit 1
fi

mkdir -p icons "$desktop/dist"
if [[ ${VC_PUBLISHER_BUILD:-0} == 1 ]]; then
  for asset in icons/icon.png ../frontend/vendor/app-icon.png \
    ../frontend/vendor/iconly/{video,film,time,folder,settings,refresh}.png; do
    if [[ ! -s "$asset" ]]; then
      printf 'The publisher artwork is missing: %s\n' "$asset" >&2
      exit 1
    fi
  done
  if compgen -G '../frontend/vendor/iconly/*.svg' > /dev/null ||
     compgen -G '../frontend/vendor/iconly/*-motion.png' > /dev/null; then
    printf 'Render the static Iconly PNGs in a fresh packaging directory.\n' >&2
    exit 1
  fi
fi
if [[ ! -f icons/icon.png ]]; then
  # Generate a clean-checkout icon without depending on the publisher's artwork.
  rsvg-convert --width 256 --height 256 > icons/icon.png <<'SVG'
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">
  <rect x="16" y="16" width="224" height="224" rx="52" fill="#102c37"/>
  <rect x="57" y="77" width="142" height="102" rx="23" fill="#caeee7"/>
  <path d="M107 100v56l49-28z" fill="#106c65"/>
</svg>
SVG
fi
if [[ ! -f ../frontend/vendor/app-icon.png ]]; then
  cp -- icons/icon.png ../frontend/vendor/app-icon.png
fi

bash "$installer/prepare-ffmpeg-linux.sh"
cargo test --release --features tauri/custom-protocol --locked
cargo tauri build --ci --no-sign --config tauri.linux.bundle.json --bundles appimage,deb,rpm -- --locked

bundle="${CARGO_TARGET_DIR:-target}/release/bundle"
for package in appimage deb rpm; do
  case "$package" in
    appimage) extension=AppImage; pattern="*_${version}_*.AppImage" ;;
    deb) extension=deb; pattern="*_${version}_*.deb" ;;
    rpm) extension=rpm; pattern="*-${version}-*.rpm" ;;
  esac
  mapfile -t assets < <(find "$bundle/$package" -maxdepth 1 -type f -name "$pattern")
  if [[ ${#assets[@]} != 1 ]]; then
    printf 'Expected one %s bundle for version %s.\n' "$extension" "$version" >&2
    exit 1
  fi
  cp -p -- "${assets[0]}" "$desktop/dist/VideoConverter-$version-linux-x64.$extension"
done
