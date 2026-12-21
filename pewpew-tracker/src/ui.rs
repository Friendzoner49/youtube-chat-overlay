//! Cửa sổ ứng dụng (WebView2 trên Windows), hộp thoại chọn thư mục, mở link.

#[cfg(windows)]
pub use win::*;
#[cfg(not(windows))]
pub use other::*;

#[cfg(windows)]
mod win {
    use crate::util::log;
    use raw_window_handle::{
        DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
    };
    use std::num::NonZeroIsize;
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::Mutex;
    use tao::dpi::LogicalSize;
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoop};
    use tao::platform::windows::{IconExtWindows, WindowExtWindows};
    use tao::window::{Icon, WindowBuilder};
    use wry::{WebContext, WebViewBuilder};

    pub const DIALOGS: bool = true;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    static HWND: AtomicIsize = AtomicIsize::new(0);
    static DIALOG_LOCK: Mutex<()> = Mutex::new(());

    struct Parent(isize);
    impl HasWindowHandle for Parent {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            let h = Win32WindowHandle::new(NonZeroIsize::new(self.0).ok_or(HandleError::Unavailable)?);
            Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(h)) })
        }
    }
    impl HasDisplayHandle for Parent {
        fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
            Ok(DisplayHandle::windows())
        }
    }

    pub fn pick(kind: &str) -> Result<String, String> {
        let _g = DIALOG_LOCK.try_lock().map_err(|_| "Hộp thoại đang mở.".to_string())?;
        let mut d = rfd::FileDialog::new();
        let hwnd = HWND.load(Ordering::SeqCst);
        if hwnd != 0 {
            d = d.set_parent(&Parent(hwnd));
        }
        let r: Option<PathBuf> = match kind {
            "folder" | "src" => d.set_title("Chọn thư mục chứa video nguồn (stream đã tải)").pick_folder(),
            "out" => d.set_title("Chọn thư mục chứa video thành phẩm").pick_folder(),
            "ytdlp" => d.set_title("Chọn tệp yt-dlp.exe").add_filter("yt-dlp", &["exe"]).pick_file(),
            "import" => d.set_title("Chọn file dữ liệu PewPew (.json)").add_filter("Dữ liệu PewPew", &["json"]).pick_file(),
            "tt" => d.set_title("Chọn thư mục cài skill timeline (có MO-CLAUDE.bat)").pick_folder(),
            "srt" => d.set_title("Chọn file phụ đề .srt của video").add_filter("Phụ đề", &["srt", "vtt"]).pick_file(),
            "client" => d.set_title("Chọn file client_secret….json tải từ Google Cloud").add_filter("Tệp JSON", &["json"]).pick_file(),
            _ => return Err("Loại không hợp lệ".into()),
        };
        Ok(r.map(|p| p.to_string_lossy().to_string()).unwrap_or_default())
    }

    /// Mở link bằng trình duyệt mặc định (link đã được kiểm tra là YouTube).
    pub fn open_url(url: &str) {
        let _ = std::process::Command::new("rundll32")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
    }

    /// Mở Explorer và chọn sẵn tệp. Chỉ hiện, không đụng vào tệp.
    pub fn reveal(path: &str) {
        if path.is_empty() || path.contains('"') {
            return;
        }
        let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path)).spawn();
    }

    pub fn run(url: &str) {
        let event_loop = EventLoop::new();
        let window = match WindowBuilder::new()
            .with_title("PewPew Tracker")
            .with_inner_size(LogicalSize::new(1360.0, 900.0))
            .with_min_inner_size(LogicalSize::new(960.0, 620.0))
            .with_window_icon(Icon::from_resource(1, None).ok())
            .build(&event_loop)
        {
            Ok(w) => w,
            Err(e) => {
                log(&format!("window error: {e}"));
                return fallback(url);
            }
        };
        HWND.store(window.hwnd(), Ordering::SeqCst);
        let data_dir = crate::util::data_dir().join("WebView2");
        let _ = std::fs::create_dir_all(&data_dir);
        let mut ctx = WebContext::new(Some(data_dir));
        let built = WebViewBuilder::new_with_web_context(&mut ctx)
            .with_url(url)
            .with_background_color((16, 16, 20, 255))
            // link mở cửa sổ mới (target=_blank) thì chuyển sang trình duyệt mặc định
            .with_new_window_req_handler(|u, _| {
                if crate::ytdl::valid_yt_url(&u) || u.starts_with("https://youtu.be/") {
                    open_url(&u);
                }
                wry::NewWindowResponse::Deny
            })
            // không cho cửa sổ app rời khỏi trang nội bộ
            .with_navigation_handler(|u| {
                if u.starts_with("http://127.0.0.1:") || u.starts_with("about:") {
                    return true;
                }
                if crate::ytdl::valid_yt_url(&u) {
                    open_url(&u);
                }
                false
            })
            .build(&window);
        let _webview = match built {
            Ok(w) => w,
            Err(e) => {
                log(&format!("webview error: {e}"));
                drop(window);
                let _ = rfd::MessageDialog::new()
                    .set_title("PewPew Tracker")
                    .set_description(
                        "Máy chưa có Microsoft Edge WebView2 Runtime nên không mở được cửa sổ riêng. \
                         App sẽ mở trong trình duyệt thay thế.",
                    )
                    .show();
                return fallback(url);
            }
        };
        event_loop.run(move |event, _, cf| {
            *cf = ControlFlow::Wait;
            let _keep = (&ctx, &window, &_webview);
            if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
                crate::shutdown();
                *cf = ControlFlow::Exit;
            }
        });
    }

    fn fallback(url: &str) {
        let _ = std::process::Command::new("cmd")
            .creation_flags(CREATE_NO_WINDOW)
            .raw_arg(format!("/C start \"\" \"{url}\""))
            .spawn();
        // giữ app chạy trong lúc dùng bằng trình duyệt
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
}

#[cfg(not(windows))]
mod other {
    pub const DIALOGS: bool = false;
    pub fn pick(_kind: &str) -> Result<String, String> {
        Err("Hộp thoại chỉ có trên Windows. Gõ đường dẫn vào ô.".into())
    }
    pub fn open_url(u: &str) {
        println!("open {u}");
    }
    pub fn reveal(_p: &str) {}
    pub fn run(url: &str) {
        println!("PewPew Tracker đang chạy: {url}");
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
}
