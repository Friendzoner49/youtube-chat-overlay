# Phần mềm bên thứ ba

## yt-dlp (đi kèm, thư mục `yt-dlp/`)
- Nguồn: <https://github.com/yt-dlp/yt-dlp>, tệp `yt-dlp.exe` chính thức. Giấy phép: Unlicense (`yt-dlp/LICENSE.txt`).
- PewPew Tracker chỉ gọi yt-dlp để đọc thông tin video, luôn kèm `--skip-download`.

## Microsoft WebView2 (`WebView2Loader.dll`)
- Từ gói NuGet Microsoft.Web.WebView2 (qua crate `webview2-com-sys`), theo giấy phép của Microsoft WebView2 SDK.

## Thư viện Rust
- `wry`, `tao` (Apache-2.0 / MIT), `rfd` (MIT), `tiny_http` (Apache-2.0 / MIT), `serde`, `serde_json` (Apache-2.0 / MIT), `winresource` (MIT), `sha2` cùng `digest`, `block-buffer`, `crypto-common`, `hybrid-array`, `cpufeatures`, `const-oid` (Apache-2.0 / MIT).

## curl (có sẵn trong Windows 10/11, không đi kèm)
- Khi bạn nối YouTube, app gọi `curl.exe` của Windows để đọc dữ liệu từ Google (chỉ đọc).

## tar (có sẵn trong Windows 10/11, không đi kèm)
- Khi cập nhật, app gọi `tar.exe` của Windows để giải nén gói tải từ GitHub.
