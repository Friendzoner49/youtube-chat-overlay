<p align="center"><img src="assets/icon.png" alt="ChatOverlay" width="96"></p>

<h1 align="center">ChatOverlay 2.2</h1>

<p align="center">
  <b>Turn a YouTube live-chat replay into a transparent, frame-accurate video, and download videos, chat and captions.</b><br>
  The Rust version: one native window, one queue for everything.
</p>

<p align="center">
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-lightgrey">
  <img alt="Rust" src="https://img.shields.io/badge/built%20with-Rust-orange">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-yellow"></a>
</p>

<p align="center"><b>English</b> · <a href="README.vi.md">Tiếng Việt</a></p>

> This is the `chat-overlay-rust` branch: version 2.x, still marked as a test version. The stable Python version (1.3.x) is on [`master`](https://github.com/Friendzoner49/youtube-chat-overlay/tree/master).

<p align="center"><img src="docs/app-en.png" alt="ChatOverlay 2.2, Download video tab" width="760"></p>

## Contents

[Download](#download) · [What it does](#what-it-does) · [Quick start](#quick-start) · [VTVGo](#vtvgo-videos) · [Browser extension](#browser-extension) · [Output formats](#which-output-format) · [Command line](#command-line) · [Build](#build-from-source) · [Troubleshooting](#troubleshooting) · [Privacy](#privacy) · [Credits](#credits)

## Download

| Version | How to get it |
|---|---|
| **2.2 (this branch, test version)** | [**ChatOverlay-windows.zip**](https://github.com/Friendzoner49/youtube-chat-overlay/releases/download/v2.2.0/ChatOverlay-windows.zip) for Windows 10 / 11, 64-bit. FFmpeg, yt-dlp and N_m3u8DL-CLI are included |
| **1.3.x (Python, stable)** | [Latest release](https://github.com/Friendzoner49/youtube-chat-overlay/releases/latest), for Windows and macOS. It has no VTVGo downloads, captions tab or queue |

Extract the **whole zip** into its own folder, then run `ChatOverlay.exe`. Do not run it from inside the zip viewer or copy the exe out on its own. The app is not signed, so Windows SmartScreen may warn on first launch: press **More info**, then **Run anyway**. Release notes and the SHA-256 are on the [release page](https://github.com/Friendzoner49/youtube-chat-overlay/releases/tag/v2.2.0).

## What it does

**Chat overlay**
- Uses the timestamp YouTube stores for every message. Messages appear one at a time; a burst is spread around its real time.
- Live preview: press one of six dots on the picture to move the chat, drag the timeline to choose the part to export.
- Three styles: outlined text, translucent bubbles, YouTube-style panel. Avatars, emoji, badges, Super Chats and memberships are drawn.
- Exports only the chat area by default, so files stay small. Six [output formats](#which-output-format).
- Warns when the chat file and the video do not seem to be from the same stream.

**Downloads, all in one queue**
- **YouTube video:** the sharpest stream wins; at equal resolution AV1, then VP9, then H.264. VP9 and Premium are converted to H.264 for DaVinci Resolve and Premiere, on an NVIDIA GPU when there is one.
- **YouTube chat and captions.** Captions are asked from YouTube Studio for your own channels first, so private videos work too, and are saved as `.srt`.
- **[VTVGo](#vtvgo-videos) videos** from a `vtvgo.vn/watch/…` link.
- Pause, cancel, undo and resume for each item. The queue is still there after you close and reopen the app.

**The app**
- One window only: opening the app again brings the running window to the front.
- English and Vietnamese, dark and light, full [command line](#command-line).
- Checks for new versions of itself and of yt-dlp, verifies every file with SHA-256, and installs only when you press the button.

## Quick start

1. Open the **Chat overlay** tab. Pick a `.live_chat.json` file, or paste a YouTube link and press **Download chat**.
2. Pick the source video (optional). The app reads its size, frame rate and length.
3. Choose the style and position. Set **Start** and **End** if you only need a part.
4. Press **Export video**, then put the clip on the track above your footage. In DaVinci Resolve, set **Retime and Scaling → Scaling** to **Crop** to keep the text sharp.

To download videos, open the **Download video** tab, paste one link per line and press **Add to queue**.

No chat file at hand? Try [`examples/demo.live_chat.json`](examples/demo.live_chat.json).

## VTVGo videos

1. Paste a `https://vtvgo.vn/watch/…` link in the **Download video** tab and press **Add to queue**. The app picks the `index.m3u8` stream.
2. To choose the stream yourself, leave only that link and press **Choose VTVGo stream**.
3. If VTVGo gives the app no stream, press **Catch in the browser** and play the video for a few seconds. This needs the [browser extension](#browser-extension) 1.4.

Good to know:
- Windows only. Live broadcasts and DRM-protected videos are **not** downloaded.
- Keep free space of about twice the video size while it downloads.
- The length of the finished file is checked against the playlist, and an interrupted download continues with the missing pieces.
- Videos that require signing in have not been tested yet.
- Download only what you have the right to keep, and follow VTVGo's terms. This project is not affiliated with VTV.

## Browser extension

The extension in [`chatoverlay-rs/extension`](chatoverlay-rs/extension) gives the app your YouTube login for age-restricted, members-only or private videos, reads captions from YouTube Studio, and catches VTVGo stream addresses.

1. Open `chrome://extensions` and turn on **Developer mode**.
2. Remove the older "ChatOverlay Cookie Export" if you have it.
3. Press **Load unpacked** and choose the `browser-extension` folder next to `ChatOverlay.exe` (or `chatoverlay-rs/extension` from the source).
4. Open ChatOverlay once, so it can register with the browser. Repeat steps 1 to 3 in each Chrome profile you use.

## Which output format?

| Output | Transparent | Best for |
|---|---|---|
| **ProRes 4444** (`prores`, default) | yes | DaVinci Resolve and most editors |
| **FFV1** (`ffv1`) | yes | DaVinci Resolve, lossless and smaller |
| **QuickTime Animation** (`mov`) | yes | Premiere Pro, After Effects, Final Cut |
| **VP9 WebM** (`webm`) | yes | OBS, browsers |
| **Green screen MP4** (`green`) | with a chroma key | any editor |
| **Burn-in MP4** (`burn`) | no | a finished video in one step |

Green screen and burn-in use the GPU when possible (NVIDIA, Intel, AMD). If an editor cannot read a transparent file, turn off **Share identical frames**.

## Command line

```bat
:: ProRes overlay for 1:02:00 to 1:10:00, size and frame rate taken from the video
ChatOverlay.exe stream.live_chat.json --video stream.mp4 --start 1:02:00 --end 1:10:00

:: One preview picture at 25:30
ChatOverlay.exe stream.live_chat.json --video stream.mp4 --preview 25:30

:: Download videos (YouTube or VTVGo)
ChatOverlay.exe --get LINK LINK --out D:\Videos --max-height 1080

:: Captions as .srt
ChatOverlay.exe --subs LINK --sub-lang en --out D:\Videos
```

`ChatOverlay.exe --help` lists every option.

## Build from source

You need [Rust](https://rustup.rs) with the `x86_64-pc-windows-gnu` toolchain and MinGW-w64 (`gcc` and `windres` on `PATH`).

```bat
git clone -b chat-overlay-rust https://github.com/Friendzoner49/youtube-chat-overlay
cd youtube-chat-overlay\chatoverlay-rs
cargo test
cargo build --release
```

- Clone into a path **without spaces**, otherwise `windres` fails.
- Run `cargo` **inside** `chatoverlay-rs`, otherwise `zlib.h` is not found (the setting is in `.cargo/config.toml`).

Then put the helper programs next to the built `ChatOverlay.exe`:

```text
ChatOverlay\
├─ ChatOverlay.exe
├─ ffmpeg\bin\                 ffmpeg.exe, ffprobe.exe
├─ _internal\yt-dlp\           contents of yt-dlp_win.zip
├─ _internal\N_m3u8DL-CLI\     N_m3u8DL-CLI.exe (rename N_m3u8DL-CLI_v3.0.2.exe)
└─ browser-extension\          copy of chatoverlay-rs\extension
```

Get them from [FFmpeg](https://ffmpeg.org/download.html), [yt-dlp](https://github.com/yt-dlp/yt-dlp/releases) and [N_m3u8DL-CLI 3.0.2](https://github.com/nilaoda/N_m3u8DL-CLI/releases/tag/3.0.2). `package.sh` arranges the same folder and zips it (it needs `bash` and `zip`).

Version 2.2 is built and tested on Windows 11 only. macOS is untested.

| Folder | Contents |
|---|---|
| `chatoverlay-rs/src` | the app |
| `chatoverlay-rs/extension` | the browser extension |
| `chatoverlay-rs/tests-py` | window tests with fake servers (need a Unix-like system with a display) |
| `ffmpeg-build` | script for the small FFmpeg build |
| `chat_overlay.py`, `build_exe.py`, `browser-extension` | the Python version 1.3.x |

## Troubleshooting

- **A YouTube download fails or formats are missing:** press **Check for updates** next to yt-dlp in **Settings**, and install [Node.js](https://nodejs.org) LTS or [Deno](https://deno.com).
- **"N_m3u8DL-CLI not found" or ffmpeg is missing:** keep the whole folder together; do not move `ChatOverlay.exe` out of it.
- **The download stops halfway:** press **Retry**. What was downloaded is kept. Check the VPN if you use one.
- **Nothing is caught on VTVGo:** the extension must be version 1.4. Reload it, then reload the VTVGo page.
- **VTVGo items disappear from the queue:** do not open version 2.1 or older 2.x alongside 2.2; they share one queue.
- **Chat reacts a few seconds late:** set a negative **Time offset**, for example `-5`.
- **Anything else:** press **Log**, then **Copy log**, and open an [issue](https://github.com/Friendzoner49/youtube-chat-overlay/issues). The log does not contain cookies.

## Privacy

Everything runs on your PC. YouTube cookies are sent only to YouTube. On vtvgo.vn the extension notes only the `.m3u8` address of the video being played and forgets it when the browser closes. The app only reads from YouTube Studio and changes nothing on your channel.

## Credits

[yt-dlp](https://github.com/yt-dlp/yt-dlp), [FFmpeg](https://ffmpeg.org/), [N_m3u8DL-CLI](https://github.com/nilaoda/N_m3u8DL-CLI) by nilaoda (MIT), [egui](https://github.com/emilk/egui), [FreeType](https://freetype.org/), the [Inter](https://rsms.me/inter/) typeface (OFL). Each keeps its own license.

## License

[MIT](LICENSE)
