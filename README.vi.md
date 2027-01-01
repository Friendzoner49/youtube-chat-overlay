<p align="center"><img src="assets/icon.png" alt="ChatOverlay" width="96"></p>

<h1 align="center">ChatOverlay 2.2</h1>

<p align="center">
  <b>Biến chat của buổi live YouTube thành video nền trong suốt khớp từng khung hình, và tải video, chat, phụ đề.</b><br>
  Bản viết bằng Rust: một cửa sổ, một hàng đợi cho mọi việc.
</p>

<p align="center">
  <img alt="Nền tảng" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-lightgrey">
  <img alt="Rust" src="https://img.shields.io/badge/built%20with-Rust-orange">
  <a href="LICENSE"><img alt="Giấy phép MIT" src="https://img.shields.io/badge/license-MIT-yellow"></a>
</p>

<p align="center"><a href="README.md">English</a> · <b>Tiếng Việt</b></p>

> Đây là nhánh `chat-overlay-rust`: bản 2.x, vẫn là bản thử nghiệm. Bản Python ổn định (1.3.x) nằm ở nhánh [`master`](https://github.com/Friendzoner49/youtube-chat-overlay/tree/master).

<p align="center"><img src="docs/app-vi.png" alt="ChatOverlay 2.2, tab Tải video" width="760"></p>

## Mục lục

[Tải về](#tải-về) · [App làm được gì](#app-làm-được-gì) · [Bắt đầu nhanh](#bắt-đầu-nhanh) · [VTVGo](#video-vtvgo) · [Tiện ích trình duyệt](#tiện-ích-trình-duyệt) · [Kiểu xuất](#chọn-kiểu-xuất-nào) · [Dòng lệnh](#dòng-lệnh) · [Tự build](#tự-build-từ-mã-nguồn) · [Xử lý lỗi](#xử-lý-lỗi) · [Riêng tư](#riêng-tư) · [Ghi công](#ghi-công)

## Tải về

| Bản | Cách lấy |
|---|---|
| **2.2 (nhánh này, bản thử nghiệm)** | [**ChatOverlay-windows.zip**](https://github.com/Friendzoner49/youtube-chat-overlay/releases/download/v2.2.0/ChatOverlay-windows.zip) cho Windows 10 / 11, 64-bit. Đã kèm FFmpeg, yt-dlp và N_m3u8DL-CLI |
| **1.3.x (Python, ổn định)** | [Bản phát hành mới nhất](https://github.com/Friendzoner49/youtube-chat-overlay/releases/latest), cho Windows và macOS. Bản này không có tải VTVGo, tab Phụ đề và hàng đợi |

Giải nén **toàn bộ file zip** vào một thư mục riêng rồi chạy `ChatOverlay.exe`. Đừng chạy ngay trong cửa sổ xem zip hay chép riêng file exe ra ngoài. App chưa có chữ ký số nên lần đầu Windows SmartScreen có thể cảnh báo: bấm **More info** (Thông tin thêm) rồi **Run anyway** (Vẫn chạy). Ghi chú và mã SHA-256 nằm ở [trang phát hành](https://github.com/Friendzoner49/youtube-chat-overlay/releases/tag/v2.2.0).

## App làm được gì

**Khung chat**
- Dựa trên mốc thời gian YouTube lưu cho từng tin nhắn. Tin hiện lần lượt; một đợt tin dồn được dàn đều quanh mốc thật.
- Xem thử ngay trong app: bấm một trong sáu chấm trên hình để dời khung chat, kéo trục thời gian để chọn đoạn cần xuất.
- Ba giao diện: chỉ chữ có viền, bong bóng mờ, khung nền kiểu YouTube. Có avatar, emoji, huy hiệu, Super Chat và hội viên.
- Mặc định chỉ xuất vùng khung chat nên file nhẹ. Có sáu [kiểu xuất](#chọn-kiểu-xuất-nào).
- Báo khi file chat và video có vẻ không cùng một buổi live.

**Tải về, chung một hàng đợi**
- **Video YouTube:** lấy bản nét nhất; cùng độ phân giải thì ưu tiên AV1, rồi VP9, rồi H.264. VP9 và Premium được đổi sang H.264 cho DaVinci Resolve và Premiere, có card NVIDIA thì dùng card.
- **Chat và phụ đề YouTube.** App hỏi phụ đề từ YouTube Studio của kênh bạn trước, nên lấy được cả video riêng tư, rồi lưu thành `.srt`.
- **Video [VTVGo](#video-vtvgo)** từ link `vtvgo.vn/watch/…`.
- Tạm dừng, huỷ, hoàn tác, tải tiếp cho từng video. Đóng app rồi mở lại vẫn còn hàng đợi.

**Ứng dụng**
- Chỉ mở một cửa sổ: mở app lần nữa thì cửa sổ đang chạy được đưa lên trước.
- Tiếng Việt và tiếng Anh, nền tối và sáng, đủ [dòng lệnh](#dòng-lệnh).
- Tự xem có bản mới của app và yt-dlp, kiểm mọi file bằng SHA-256, và chỉ cài khi bạn bấm.

## Bắt đầu nhanh

1. Mở tab **Khung chat**. Chọn file `.live_chat.json`, hoặc dán link YouTube rồi bấm **Tải chat**.
2. Chọn video gốc (không bắt buộc). App đọc kích thước, số khung hình và độ dài của video.
3. Chọn giao diện và vị trí. Chỉ cần một đoạn thì đặt **Bắt đầu** và **Kết thúc**.
4. Bấm **Xuất video**, rồi đặt clip lên track phía trên video của bạn. Trong DaVinci Resolve, đặt **Retime and Scaling → Scaling** là **Crop** để chữ nét.

Muốn tải video thì mở tab **Tải video**, dán mỗi dòng một link rồi bấm **Thêm vào hàng đợi**.

Chưa có file chat? Thử với [`examples/demo.live_chat.json`](examples/demo.live_chat.json).

## Video VTVGo

1. Dán link `https://vtvgo.vn/watch/…` vào tab **Tải video** rồi bấm **Thêm vào hàng đợi**. App tự chọn luồng `index.m3u8`.
2. Muốn tự chọn luồng: chỉ để lại link đó rồi bấm **Chọn luồng VTVGo**.
3. Nếu VTVGo không đưa luồng cho app: bấm **Bắt luồng trong trình duyệt** rồi phát video vài giây. Cần [tiện ích trình duyệt](#tiện-ích-trình-duyệt) bản 1.4.

Cần biết:
- Chỉ có trên Windows. App **không** tải kênh đang phát trực tiếp và video có khoá bản quyền (DRM).
- Trong lúc tải cần chỗ trống khoảng gấp đôi dung lượng video.
- App so độ dài file tải xong với danh sách phát. Bị ngắt giữa chừng thì chỉ tải tiếp các đoạn còn thiếu.
- Chưa thử với video bắt buộc đăng nhập.
- Chỉ tải nội dung bạn có quyền lưu và tuân theo điều khoản của VTVGo. Dự án này không liên quan tới VTV.

## Tiện ích trình duyệt

Tiện ích trong [`chatoverlay-rs/extension`](chatoverlay-rs/extension) cho app dùng đăng nhập YouTube của bạn (video giới hạn tuổi, dành cho hội viên, riêng tư), đọc phụ đề từ YouTube Studio và bắt địa chỉ luồng VTVGo.

1. Mở `chrome://extensions`, bật **Developer mode** (Chế độ dành cho nhà phát triển).
2. Đang có "ChatOverlay Cookie Export" bản cũ thì gỡ đi.
3. Bấm **Load unpacked** (Tải tiện ích đã giải nén), chọn thư mục `browser-extension` cạnh `ChatOverlay.exe` (hoặc `chatoverlay-rs/extension` trong mã nguồn).
4. Mở ChatOverlay một lần để app đăng ký với trình duyệt. Dùng nhiều hồ sơ Chrome thì làm bước 1 đến 3 ở từng hồ sơ.

## Chọn kiểu xuất nào?

| Kiểu xuất | Trong suốt | Hợp với |
|---|---|---|
| **ProRes 4444** (`prores`, mặc định) | có | DaVinci Resolve và hầu hết phần mềm dựng |
| **FFV1** (`ffv1`) | có | DaVinci Resolve, không mất nét và nhẹ hơn |
| **QuickTime Animation** (`mov`) | có | Premiere Pro, After Effects, Final Cut |
| **WebM VP9** (`webm`) | có | OBS, trình duyệt |
| **MP4 phông xanh** (`green`) | phải khử phông | mọi phần mềm dựng |
| **Ghép thẳng vào video** (`burn`) | không | ra luôn video hoàn chỉnh |

Phông xanh và ghép thẳng dùng GPU khi có thể (NVIDIA, Intel, AMD). Phần mềm dựng không đọc được file trong suốt thì tắt **Dùng chung khung trùng**.

## Dòng lệnh

```bat
:: Khung chat ProRes cho đoạn 1:02:00 đến 1:10:00, kích thước và fps lấy theo video
ChatOverlay.exe stream.live_chat.json --video stream.mp4 --start 1:02:00 --end 1:10:00

:: Một ảnh xem thử tại 25:30
ChatOverlay.exe stream.live_chat.json --video stream.mp4 --preview 25:30

:: Tải video (YouTube hoặc VTVGo)
ChatOverlay.exe --get LINK LINK --out D:\Videos --max-height 1080

:: Lấy phụ đề .srt
ChatOverlay.exe --subs LINK --sub-lang vi --out D:\Videos
```

`ChatOverlay.exe --help` liệt kê mọi tuỳ chọn.

## Tự build từ mã nguồn

Cần [Rust](https://rustup.rs) với toolchain `x86_64-pc-windows-gnu` và MinGW-w64 (`gcc`, `windres` nằm trong `PATH`).

```bat
git clone -b chat-overlay-rust https://github.com/Friendzoner49/youtube-chat-overlay
cd youtube-chat-overlay\chatoverlay-rs
cargo test
cargo build --release
```

- Đặt mã nguồn ở đường dẫn **không có dấu cách**, nếu không `windres` sẽ lỗi.
- Chạy `cargo` **ngay trong** `chatoverlay-rs`, nếu không sẽ báo thiếu `zlib.h` (thiết lập nằm ở `.cargo/config.toml`).

Sau đó đặt các chương trình đi kèm cạnh `ChatOverlay.exe` vừa build:

```text
ChatOverlay\
├─ ChatOverlay.exe
├─ ffmpeg\bin\                 ffmpeg.exe, ffprobe.exe
├─ _internal\yt-dlp\           các file trong yt-dlp_win.zip
├─ _internal\N_m3u8DL-CLI\     N_m3u8DL-CLI.exe (đổi tên từ N_m3u8DL-CLI_v3.0.2.exe)
└─ browser-extension\          bản chép của chatoverlay-rs\extension
```

Lấy ở [FFmpeg](https://ffmpeg.org/download.html), [yt-dlp](https://github.com/yt-dlp/yt-dlp/releases) và [N_m3u8DL-CLI 3.0.2](https://github.com/nilaoda/N_m3u8DL-CLI/releases/tag/3.0.2). `package.sh` tự xếp đúng thư mục này rồi nén lại (cần `bash` và `zip`).

Bản 2.2 mới được build và thử trên Windows 11. Chưa thử trên macOS.

| Thư mục | Bên trong |
|---|---|
| `chatoverlay-rs/src` | app |
| `chatoverlay-rs/extension` | tiện ích trình duyệt |
| `chatoverlay-rs/tests-py` | bộ thử cửa sổ với máy chủ giả (cần hệ kiểu Unix có màn hình) |
| `ffmpeg-build` | script build FFmpeg bản nhỏ |
| `chat_overlay.py`, `build_exe.py`, `browser-extension` | bản Python 1.3.x |

## Xử lý lỗi

- **Tải YouTube lỗi hoặc thiếu định dạng:** vào **Cài đặt**, bấm **Kiểm tra bản mới** ở dòng yt-dlp, và cài [Node.js](https://nodejs.org) bản LTS hoặc [Deno](https://deno.com).
- **Báo "Không tìm thấy N_m3u8DL-CLI" hoặc thiếu ffmpeg:** giữ nguyên cả thư mục, đừng chép riêng `ChatOverlay.exe` ra ngoài.
- **Đang tải thì dừng:** bấm **Thử lại**, phần đã tải vẫn còn. Có dùng VPN thì kiểm tra VPN.
- **Không bắt được luồng VTVGo:** tiện ích phải là bản 1.4. Nạp lại tiện ích rồi tải lại trang VTVGo.
- **Việc VTVGo biến mất khỏi hàng đợi:** đừng mở bản 2.1 hay bản 2.x cũ hơn cùng lúc với 2.2, vì chúng dùng chung hàng đợi.
- **Chat phản ứng chậm vài giây:** đặt **Dời thời gian** là số âm, ví dụ `-5`.
- **Lỗi khác:** bấm **Nhật ký**, **Chép nhật ký**, rồi gửi ở mục [Issues](https://github.com/Friendzoner49/youtube-chat-overlay/issues). Nhật ký không chứa cookie.

## Riêng tư

Mọi thứ chạy trên máy bạn. Cookie YouTube chỉ gửi tới YouTube. Trên vtvgo.vn, tiện ích chỉ ghi địa chỉ `.m3u8` của video đang phát và quên khi đóng trình duyệt. App chỉ đọc từ YouTube Studio, không sửa gì trên kênh.

## Ghi công

[yt-dlp](https://github.com/yt-dlp/yt-dlp), [FFmpeg](https://ffmpeg.org/), [N_m3u8DL-CLI](https://github.com/nilaoda/N_m3u8DL-CLI) của nilaoda (MIT), [egui](https://github.com/emilk/egui), [FreeType](https://freetype.org/), phông chữ [Inter](https://rsms.me/inter/) (OFL). Mỗi phần giữ giấy phép riêng.

## Giấy phép

[MIT](LICENSE)
