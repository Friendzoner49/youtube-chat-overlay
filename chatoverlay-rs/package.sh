#!/bin/bash
# Gói bản Windows: package.sh <ChatOverlay.exe> <thư mục ffmpeg có bin/> <yt-dlp_win đã giải nén> <N_m3u8DL-CLI_v3.0.2.exe> <thư mục ra>
# The zip must hold ChatOverlay.exe next to _internal/: the updater of ChatOverlay 1.3.x looks for both.
set -euo pipefail
exe=$1 ff=$2 yt=$3 nm=$4 out=$5; here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$out"; out=$(cd "$out" && pwd); d=$(mktemp -d)/ChatOverlay; mkdir -p "$d/_internal"
cp "$exe" "$d/ChatOverlay.exe"; cp -r "$yt" "$d/_internal/yt-dlp"; cp -r "$ff" "$d/ffmpeg"
mkdir -p "$d/_internal/N_m3u8DL-CLI"; cp "$nm" "$d/_internal/N_m3u8DL-CLI/N_m3u8DL-CLI.exe"; cp "$here/vendor/N_m3u8DL-CLI/LICENSE.txt" "$d/_internal/N_m3u8DL-CLI/"
cp -r "$here/extension" "$d/browser-extension"; cp "$here/../LICENSE" "$d/LICENSE.txt"; cp "$here/HUONG-DAN.txt" "$d/"; cp "$here/src/phong/Inter-OFL.txt" "$d/_internal/"
rm -f "$out/ChatOverlay-windows.zip"; (cd "$(dirname "$d")" && zip -qr -9 -X "$out/ChatOverlay-windows.zip" ChatOverlay)
rm -rf "$(dirname "$d")"; ls -la "$out/ChatOverlay-windows.zip"
