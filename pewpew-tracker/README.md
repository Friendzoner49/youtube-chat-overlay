# PewPew Tracker

![Nền tảng](https://img.shields.io/badge/n%E1%BB%81n%20t%E1%BA%A3ng-Windows%2010%20%7C%2011-0078d4)
![Viết bằng Rust](https://img.shields.io/badge/vi%E1%BA%BFt%20b%E1%BA%B1ng-Rust-dea584)

<sub>[Về trang chính của repo](../README.vi.md) · App này nằm chung repo với [ChatOverlay](../README.vi.md).</sub>

App Windows nhỏ gọn giúp theo dõi tiến độ cắt lại các buổi livestream talkshow của PewPew: buổi nào đã có clip, buổi nào còn thiếu, hôm nào đăng gì, và người tải hộ cần lấy video nào.

App chỉ đọc. Không tải video, không xoá tệp, không sửa gì trên YouTube.

![Xem trước PewPew Tracker](docs/media/preview.gif)

<sub>Ảnh động dùng dữ liệu mẫu (tên kênh và tiêu đề đều là giả).</sub>

## Mục lục

- [Tính năng](#tính-năng)
- [Tải về và chạy](#tải-về-và-chạy)
- [Cập nhật](#cập-nhật)
- [Dùng nhanh](#dùng-nhanh)
- [Lịch trên web cho người tải hộ](#lịch-trên-web-cho-người-tải-hộ)
- [Quyền riêng tư và an toàn](#quyền-riêng-tư-và-an-toàn)
- [Dựng từ mã nguồn](#dựng-từ-mã-nguồn)
- [Cấu trúc thư mục](#cấu-trúc-thư-mục)
- [Ghi chú phiên bản](#ghi-chú-phiên-bản)
- [Phần mềm bên thứ ba](#phần-mềm-bên-thứ-ba)

## Tính năng

- **Hàng đợi theo ngày:** bắt đầu từ một video mốc rồi lùi dần về trước. Ngày nào đã có clip trên kênh của bạn thì tự gạch.
- **Khớp clip thông minh:** ngày tính theo giờ Việt Nam. Buổi live chỉ có ngày ước tính vẫn khớp với clip ghi lệch 1 đến 2 ngày, ưu tiên clip trùng thời lượng.
- **Cần làm:** xen kẽ Non-Talkshow (PewPew Show trước, rồi IRL) và Talkshow, kéo thả để đổi thứ tự, có ô theo dõi Thumbnail, Tiêu đề, Timeline.
- **Nhãn live-no-talkshow:** buổi bạn bỏ qua vì không có đoạn nói chuyện được tách riêng khỏi buổi đã làm xong.
- **Lịch đăng:** thứ 3 và thứ 5 cho Non-Talkshow, ngày khác cho talkshow cũ. Đọc lịch hẹn giờ từ YouTube nếu bạn nối kênh (chỉ đọc).
- **Dung lượng:** cộng dung lượng thư mục video nguồn và thành phẩm, chỉ ra video nguồn của ngày đã xong để bạn tự dọn.
- **Lịch trên web (tuỳ chọn):** một trang miễn phí trên Cloudflare Pages cho người tải hộ, có nút mở thư mục Google Drive để tải video lên.
- **Tab Timeline và tiêu đề:** mở Claude Code với yêu cầu gõ sẵn cho từng video, rồi hiện kết quả trong app.
- **Tự cập nhật:** kiểm tra GitHub Releases mỗi ngày một lần, đối chiếu SHA-256 trước khi thay tệp.
- **Giao diện sáng, tối** theo Windows, tìm kiếm nhanh (Ctrl+F), thu gọn từng mục.

## Tải về và chạy

1. Vào [các bản phát hành của PewPew Tracker](https://github.com/Friendzoner49/youtube-chat-overlay/releases?q=tracker&expanded=true) (thẻ dạng `tracker-v0.2.23`), tải `PewPewTracker-windows-x64.zip` của bản mới nhất.
2. Giải nén cả thư mục, mở `PewPewTracker.exe`. Không cần cài đặt.
3. Giữ `WebView2Loader.dll` và thư mục `yt-dlp` nằm cạnh `PewPewTracker.exe`.
4. Lần đầu Windows có thể hiện "Windows protected your PC" vì exe chưa ký số: bấm **More info** rồi **Run anyway**.

Yêu cầu: Windows 10 hoặc 11 bản 64 bit, có Microsoft Edge WebView2 Runtime (Windows 11 có sẵn).

## Cập nhật

Từ bản 0.2.23, app tự kiểm tra bản mới khi mở (mỗi ngày một lần). Có bản mới thì góc trên hiện nút **Có bản mới**.

1. Mở **Cài đặt**, mục **Phiên bản**, bấm **Cập nhật lên …**.
2. App tải gói từ trang Releases của repo này (chỉ xét các bản có thẻ `tracker-v…`, bỏ qua bản của ChatOverlay), đối chiếu mã SHA-256, thay tệp của app rồi tự mở lại.

Dữ liệu, lịch, kết nối YouTube và trang web của bạn giữ nguyên. Tệp cũ được đổi tên thành `.old` và tự xoá ở lần mở sau.

## Dùng nhanh

1. Mở **Cài đặt**, mục **Dữ liệu từ YouTube**, bấm **Nhập file dữ liệu…** nếu bạn có file dữ liệu dạng `PewPew-du-lieu-….json`. Hàng đợi hiện ngay, không cần VPN.
2. Bấm **Quét lại** ở góc trên: app đọc tiêu đề, ngày, thời lượng của các buổi live và clip trên kênh bạn.
3. Chọn **Thư mục nguồn** và **Thư mục thành phẩm** để app tính dung lượng.
4. Làm xong một ngày thì bấm **Đã làm xong ngày này**. Buổi không có talkshow thì bấm **Bỏ qua** (gắn nhãn live-no-talkshow).
5. Bấm ra ngoài hộp **Cài đặt** là tự lưu rồi đóng. Muốn bỏ thay đổi thì bấm **Đóng không lưu**.

Hướng dẫn đầy đủ bằng tiếng Việt nằm trong [docs/HUONG-DAN.txt](docs/HUONG-DAN.txt) (cũng có trong gói tải về).

## Lịch trên web cho người tải hộ

Phần này tuỳ chọn và miễn phí. App đẩy lịch lên một trang Cloudflare Pages của bạn:

- Ai có link xem đều xem được lịch và mục Cần làm.
- Người có **link người tải** đánh dấu được Đã tải, Bỏ qua, Đã làm ở thẻ **Cần tải**, và thấy nút **Mở Google Drive để tải lên**. Link Drive đặt trong Cài đặt của app, không nằm trong lịch công khai.
- Mỗi video ở thẻ Cần tải có nút **Mở trong ChatOverlay**: [ChatOverlay](../README.vi.md) (bản 1.3.1 trở lên) mở ra với link dán sẵn ở tab Tải video, người tải chỉ cần bấm Tải video.
- Thay đổi làm trên web được app trên máy kéo về và ghi lại.

Cách dựng trang: xem mục 15 trong [HUONG-DAN](docs/HUONG-DAN.txt). Mã trang nằm ở [web/worker.js](web/worker.js): một tệp `_worker.js` cùng một KV namespace tên `LICH`.

## Quyền riêng tư và an toàn

- App không tải video. `yt-dlp` chỉ được gọi với `--skip-download` để đọc thông tin.
- App không xoá tệp nào. Chỗ cần dọn chỉ được liệt kê để bạn tự xoá.
- Nối YouTube dùng OAuth của chính bạn với quyền `youtube.readonly`, chỉ đọc.
- Dữ liệu nằm ở `%LOCALAPPDATA%\PewPewTracker\data.json`. App không gửi dữ liệu đi đâu, trừ khi bạn tự bật Lịch trên web.
- Gói cập nhật chỉ được tải từ trang Releases của repo này và phải khớp mã SHA-256 mà GitHub công bố.

## Dựng từ mã nguồn

Cần [Rust](https://www.rust-lang.org/tools/install) bản ổn định.

Trên Windows, trong thư mục `pewpew-tracker` của repo:

```
cd pewpew-tracker
cargo build --release
```

Dựng chéo từ Linux:

```
rustup target add x86_64-pc-windows-gnu
sudo apt install mingw-w64
cargo build --release --target x86_64-pc-windows-gnu
```

Tệp chạy nằm ở `target/…/release/pewpew-tracker.exe`. Đổi tên thành `PewPewTracker.exe`, đặt cạnh `WebView2Loader.dll` (từ gói NuGet Microsoft.Web.WebView2) và thư mục `yt-dlp` chứa [yt-dlp.exe](https://github.com/yt-dlp/yt-dlp/releases).

Để tự cập nhật hoạt động, mỗi bản phát hành của Tracker cần:

- thẻ dạng `tracker-v0.2.23` (thẻ dạng `v1.3.1` là của ChatOverlay, và sẽ chạy quy trình dựng ChatOverlay);
- một tệp đính kèm có tên bắt đầu bằng `PewPewTracker`, kết thúc bằng `windows-x64.zip`;
- **bỏ tick "Set as the latest release"** khi phát hành, để nút tải "bản mới nhất" của ChatOverlay vẫn trỏ đúng.

## Cấu trúc thư mục

```
pewpew-tracker/
src/            mã Rust
  main.rs       khởi động
  server.rs     máy chủ nội bộ, các đường dẫn /api/… cho giao diện
  ui.rs         cửa sổ WebView2
  store.rs      lưu data.json, nhập file dữ liệu
  ytdl.rs       gọi yt-dlp (chỉ đọc)
  youtube.rs    nối YouTube Data API (chỉ đọc)
  disk.rs       tính dung lượng thư mục
  tt.rs         tab Timeline và tiêu đề
  web.rs        đồng bộ với Lịch trên web
  update.rs     tự cập nhật từ GitHub Releases
web/            giao diện (HTML, CSS, JS nhúng vào exe) và worker.js cho Cloudflare Pages
docs/           hướng dẫn, ghi chú bên thứ ba, ảnh xem trước
assets/         biểu tượng app
```

## Ghi chú phiên bản

Xem [các bản phát hành của PewPew Tracker](https://github.com/Friendzoner49/youtube-chat-overlay/releases?q=tracker&expanded=true). Thay đổi của từng bản cũng được ghi ở các mục cuối của [HUONG-DAN](docs/HUONG-DAN.txt).

## Phần mềm bên thứ ba

Gói tải về có kèm yt-dlp (Unlicense) và `WebView2Loader.dll` của Microsoft. Danh sách đầy đủ và giấy phép ở [docs/THIRD-PARTY-NOTICES.md](docs/THIRD-PARTY-NOTICES.md).

## Giấy phép

Mã nguồn nằm trong repo này nên theo [giấy phép của repo](../LICENSE).
