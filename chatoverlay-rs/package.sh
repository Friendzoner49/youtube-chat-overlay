#!/bin/bash
# Gói bản Windows: package.sh <ChatOverlay.exe> <thư mục ffmpeg có bin/> <yt-dlp_win đã giải nén> <thư mục ra>
# The zip must hold ChatOverlay.exe next to _internal/: the updater of ChatOverlay 1.3.x looks for both.
set -euo pipefail
exe=$1 ff=$2 yt=$3 out=$4; here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$out"; out=$(cd "$out" && pwd); d=$(mktemp -d)/ChatOverlay; mkdir -p "$d/_internal"
cp "$exe" "$d/ChatOverlay.exe"; cp -r "$yt" "$d/_internal/yt-dlp"; cp -r "$ff" "$d/ffmpeg"
cp -r "$here/extension" "$d/browser-extension"; cp "$here/../LICENSE" "$d/LICENSE.txt"; cp "$here/HUONG-DAN.txt" "$d/"; cp "$here/src/phong/Inter-OFL.txt" "$d/_internal/"
rm -f "$out/ChatOverlay-windows.zip"; (cd "$(dirname "$d")" && zip -qr -9 -X "$out/ChatOverlay-windows.zip" ChatOverlay)
rm -rf "$(dirname "$d")"; ls -la "$out/ChatOverlay-windows.zip"
