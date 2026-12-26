//! Đường dẫn, ghi tệp, giờ, ổ đĩa, mở thư mục.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;

static VI: AtomicBool = AtomicBool::new(true);
pub fn set_lang(code: &str) { VI.store(code == "vi", Relaxed); }
pub fn vi() -> bool { VI.load(Relaxed) }
pub fn lang() -> &'static str { if vi() { "vi" } else { "en" } }
/// t!("tiếng Việt {}", "English {}"; giá_trị): chọn câu theo ngôn ngữ đang dùng, cả hai câu được kiểm lúc biên dịch
#[macro_export]
macro_rules! t {
    ($v:literal, $e:literal) => { if $crate::util::vi() { format!($v) } else { format!($e) } };
    ($v:literal, $e:literal; $($a:tt)+) => { if $crate::util::vi() { format!($v, $($a)+) } else { format!($e, $($a)+) } };
}

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
#[cfg(windows)]
pub fn guess_lang() -> &'static str {
    use windows_sys::Win32::Globalization::*;
    if unsafe { GetUserDefaultUILanguage() } & 0x3ff == 0x2a || unsafe { GetUserGeoID(16) } == 251 { "vi" } else { "en" }
}
#[cfg(not(windows))]
pub fn guess_lang() -> &'static str { if std::env::var("LANG").unwrap_or_default().starts_with("vi") { "vi" } else { "en" } }

/// Thư mục trao đổi với tiện ích và app khác, giống bản Python: %LOCALAPPDATA%\ChatOverlay
pub fn data_dir() -> PathBuf {
    let b = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(home);
    let d = b.join("ChatOverlay");
    let _ = std::fs::create_dir_all(&d);
    d
}
pub fn home() -> PathBuf { std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_else(|| ".".into()) }
pub fn app_dir() -> PathBuf { std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_else(|| ".".into()) }
pub fn downloads() -> PathBuf { let d = home().join("Downloads"); if d.is_dir() { d } else { home() } }
/// "~/x" và dấu ngoặc kép quanh đường dẫn
pub fn expand(p: &str) -> PathBuf {
    let p = p.trim().trim_matches('"');
    match p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) { Some(r) => home().join(r), None => PathBuf::from(p) }
}
pub fn writable(d: &Path) -> bool {
    let p = d.join(format!(".w_{}_{}", std::process::id(), now_ms()));
    std::fs::write(&p, b"").map(|_| { let _ = std::fs::remove_file(&p); }).is_ok()
}
pub fn write_atomic(p: &Path, b: &[u8]) -> std::io::Result<()> {
    let mut t = p.as_os_str().to_os_string();
    t.push(".tmp");
    std::fs::write(&t, b)?;
    std::fs::rename(&t, p)
}
pub fn read_json(p: &Path) -> serde_json::Value { std::fs::read(p).ok().and_then(|b| serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)).ok()).unwrap_or(serde_json::Value::Null) }
pub fn now() -> u64 { now_ms() / 1000 }
pub fn now_ms() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0) }
/// chuỗi ngẫu nhiên 32 ký tự hex, lấy từ bộ sinh số của hệ điều hành (RandomState)
pub fn token() -> String {
    use std::hash::{BuildHasher, Hasher};
    (0..2).map(|i| { let mut h = std::collections::hash_map::RandomState::new().build_hasher(); h.write_u64(now_ms() + i); format!("{:016x}", h.finish()) }).collect()
}
pub fn same(a: &str, b: &str) -> bool { !a.is_empty() && a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |x, (p, q)| x | (p ^ q)) == 0 }

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Nhật ký hiện trong app, tối đa 1000 dòng. Không bao giờ đưa cookie hay mã đăng nhập vào đây.
pub fn log(s: impl Into<String>) {
    let mut l = LOG.lock().unwrap();
    for x in s.into().lines() { l.push(x.to_string()); }
    let n = l.len();
    if n > 1000 { l.drain(..n - 1000); }
}
pub fn log_lines() -> Vec<String> { LOG.lock().unwrap().clone() }
pub fn log_len() -> usize { LOG.lock().unwrap().len() }
pub fn clear_log() { LOG.lock().unwrap().clear() }

pub fn size(b: f64) -> String { if b >= 1e9 { format!("{:.1} GB", b / 1e9) } else { format!("{:.0} MB", b / 1e6) } }
pub fn speed(b: f64) -> String {
    for (u, k) in [("GB/s", 1e9), ("MB/s", 1e6), ("KB/s", 1e3)] { if b >= k { return format!("{:.1} {u}", b / k); } }
    if b > 0.0 { format!("{b:.0} B/s") } else { String::new() }
}
#[cfg(windows)]
fn wide(p: &Path) -> Vec<u16> { use std::os::windows::ffi::OsStrExt; p.as_os_str().encode_wide().chain([0]).collect() }
#[cfg(windows)]
pub fn free_space(d: &Path) -> Option<u64> {
    let mut f = 0u64;
    let r = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(wide(d).as_ptr(), &mut f, std::ptr::null_mut(), std::ptr::null_mut()) };
    (r != 0).then_some(f)
}
#[cfg(not(windows))]
pub fn free_space(d: &Path) -> Option<u64> {
    if let Ok(v) = std::env::var("CHAT_OVERLAY_TEST_FREE") { return v.parse().ok(); }
    let o = std::process::Command::new("df").args(["-Pk"]).arg(d).output().ok()?;
    String::from_utf8_lossy(&o.stdout).lines().nth(1)?.split_whitespace().nth(3)?.parse::<u64>().ok().map(|k| k * 1024)
}
/// phần đầu đường dẫn đủ để biết hai thư mục có chung ổ không
pub fn volume(d: &Path) -> String { let s = d.to_string_lossy().to_uppercase(); if s.as_bytes().get(1) == Some(&b':') { s[..2].into() } else { "/".into() } }
pub fn open_path(p: &str) {
    #[cfg(windows)]
    {
        let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        unsafe { windows_sys::Win32::UI::Shell::ShellExecuteW(std::ptr::null_mut(), w("open").as_ptr(), w(p).as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
    }
    #[cfg(not(windows))]
    { let _ = std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" }).arg(p).stderr(std::process::Stdio::null()).spawn(); }
}
/// Tìm chương trình: cạnh app, ffmpeg/bin cạnh app, trong PATH.
pub fn find_tool(name: &str) -> Option<PathBuf> {
    let exe = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let d = app_dir();
    let mut c = vec![];
    if let Some(p) = std::env::var_os("CHAT_OVERLAY_FFMPEG").filter(|_| name.starts_with("ff")) { let p = PathBuf::from(p); c.push(if p.is_dir() { p.join(&exe) } else { p.with_file_name(&exe) }); }
    c.extend([d.join(&exe), d.join("ffmpeg").join("bin").join(&exe)]);
    if let Some(p) = std::env::var_os("PATH") { c.extend(std::env::split_paths(&p).map(|x| x.join(&exe))); }
    if cfg!(target_os = "macos") { c.push(format!("/opt/homebrew/bin/{name}").into()); c.push(format!("/usr/local/bin/{name}").into()); }
    c.into_iter().find(|p| p.is_file())
}
/// Mã video trong một link YouTube, hoặc mã 11 ký tự đứng riêng.
pub fn video_id(s: &str) -> Option<String> {
    static R: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let r = R.get_or_init(|| regex::Regex::new(r#"(?:youtube(?:-nocookie)?\.com/(?:watch\?(?:[^\s"'<>]*&)?v=|live/|shorts/|embed/|video/)|youtu\.be/|studio\.youtube\.com/video/)([A-Za-z0-9_-]{11})(?:[^A-Za-z0-9_-]|$)"#).unwrap());
    let s = s.trim();
    r.captures(s).map(|c| c[1].to_string()).or_else(|| (s.len() == 11 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')).then(|| s.to_string()))
}
/// Mọi mã video trong đoạn chữ dán vào, bỏ trùng, giữ thứ tự.
pub fn video_ids(text: &str) -> Vec<String> {
    let mut o: Vec<String> = vec![];
    for w in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';') { if let Some(v) = video_id(w) { if !o.contains(&v) { o.push(v); } } }
    o
}
/// Tên tệp hợp lệ, thay ký tự cấm đúng như yt-dlp để trùng tên với tệp tải bằng bản cũ. Luôn được nối " [mã]" phía sau.
pub fn file_name(title: &str) -> String {
    static R: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let r = R.get_or_init(|| regex::Regex::new(r"[0-9]+(?::[0-9]+)+").unwrap());
    let t = r.replace_all(title, |c: &regex::Captures| c[0].replace(':', "_"));
    let t: String = t.chars().filter_map(|c| Some(match c {
        '\n' => ' ', '\0'..='\x1f' | '\x7f' => return None, '"' => '＂', '*' => '＊', ':' => '：', '<' => '＜', '>' => '＞', '?' => '？', '|' => '｜', '/' => '⧸', '\\' => '⧹', c => c,
    })).take(90).collect();
    if t.trim().is_empty() { "_".into() } else { t }
}
/// "1:02:03" từ số giây
/// lệch múi giờ của máy tại thời điểm đó (giây) / this PC's UTC offset at that moment
#[cfg(unix)]
pub fn utc_offset(t: i64) -> i64 { unsafe { let mut tm = std::mem::zeroed(); let t = t as libc::time_t; if libc::localtime_r(&t, &mut tm).is_null() { 0 } else { tm.tm_gmtoff as i64 } } }
#[cfg(windows)]
pub fn utc_offset(t: i64) -> i64 {
    use windows_sys::Win32::{Foundation::FILETIME, System::Time::*};
    let v = (t + 11644473600) * 10_000_000;
    unsafe {
        let (f, mut g) = (FILETIME { dwLowDateTime: v as u32, dwHighDateTime: (v >> 32) as u32 }, FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 });
        let (mut a, mut b) = (std::mem::zeroed(), std::mem::zeroed());
        if FileTimeToSystemTime(&f, &mut a) == 0 || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &a, &mut b) == 0 || SystemTimeToFileTime(&b, &mut g) == 0 { return 0; }
        ((g.dwHighDateTime as i64) << 32 | g.dwLowDateTime as i64) / 10_000_000 - 11644473600 - t
    }
}
pub fn hms(s: f64) -> String { let s = s.max(0.0) as u64; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ma_video() {
        let t = "https://www.youtube.com/watch?v=abcdefghi_1&t=5s, https://youtu.be/ABCDEFGHI-2?si=x\nhttps://studio.youtube.com/video/zzzzzzzzzz3/translations\nhttps://www.youtube.com/watch?list=PL1&v=abcdefghi_1 zzzzzzzzzz4 xin-chao";
        assert_eq!(video_ids(t), ["abcdefghi_1", "ABCDEFGHI-2", "zzzzzzzzzz3", "zzzzzzzzzz4"]);
        assert!(video_ids("https://www.youtube.com/playlist?list=PLabcdefghijk https://evil.com/watch?v=abc").is_empty());
    }
    #[test]
    fn ten_tep() { for (a, b) in [("Tâm sự 26/12: \"A?\" .", "Tâm sự 26⧸12： ＂A？＂ ."), ("...", "..."), ("a\nb\tc", "a bc"), ("Live 0:12:30 vui", "Live 0_12_30 vui"), ("x*<>|\\y", "x＊＜＞｜⧹y"), ("", "_")] { assert_eq!(file_name(a), b); } }
}
