//! Nối với bên ngoài: địa chỉ chatoverlay:// từ trang web, và cầu nối với tiện ích trình duyệt (native messaging).
use crate::util::*;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const HOST: &str = "com.chatoverlay.native_host";
const EXT: &str = "chrome-extension://kmmooalecgnnejbbmniogbljiikjcnoh/";

fn yt(u: &str) -> Option<String> {
    static R: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let r = R.get_or_init(|| regex::Regex::new(r#"^https://(?:(?:www|m)\.)?(?:youtube\.com/(?:watch\?v=|live/|shorts/)|youtu\.be/)[A-Za-z0-9_-]{11}(?:[?&#][^\s"'<>]*)?$"#).unwrap());
    (u.len() < 300 && r.is_match(u)).then(|| u.to_string())
}
/// chatoverlay://download?url=<link YouTube> -> link, hoặc None nếu không đúng
pub fn from_uri(s: &str) -> Option<String> {
    let s = s.trim();
    if !s.get(..15)?.eq_ignore_ascii_case("chatoverlay://d") { return None; }
    let r = &s[14..];
    let (h, q) = r.split_once('?')?;
    if !h.trim_end_matches('/').eq_ignore_ascii_case("download") { return None; }
    let v = q.split('#').next()?.split('&').find_map(|x| x.strip_prefix("url="))?;
    let b = v.as_bytes();
    let (mut o, mut i) = (vec![], 0);
    while i < b.len() {
        if b[i] == b'%' { if let Some(x) = v.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) { o.push(x); i += 3; continue; } }
        o.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    yt(String::from_utf8(o).ok()?.trim())
}
fn file() -> std::path::PathBuf { data_dir().join("link.json") }
/// đưa link sang cửa sổ đang mở
pub fn send(url: &str) -> bool {
    let v = read_json(&file());
    let (Some(p), Some(t)) = (v["port"].as_u64().filter(|p| *p < 65536), v["token"].as_str()) else { return false };
    let go = || -> std::io::Result<bool> {
        let mut c = TcpStream::connect_timeout(&([127, 0, 0, 1], p as u16).into(), Duration::from_secs(2))?;
        c.set_read_timeout(Some(Duration::from_secs(3)))?;
        c.write_all(format!("{}\n", json!({"token": t, "url": url})).as_bytes())?;
        let mut b = [0u8; 2];
        c.read_exact(&mut b)?;
        Ok(&b == b"ok")
    };
    go().unwrap_or(false)
}
static MINE: Mutex<String> = Mutex::new(String::new());
pub fn listen(on: impl Fn(String) + Send + 'static) {
    let Ok(l) = TcpListener::bind("127.0.0.1:0") else { return };
    let (Ok(a), t) = (l.local_addr(), token()) else { return };
    let _ = write_atomic(&file(), json!({"port": a.port(), "token": t, "pid": std::process::id()}).to_string().as_bytes());
    *MINE.lock().unwrap() = t.clone();
    std::thread::spawn(move || for c in l.incoming().flatten() {
        let _ = c.set_read_timeout(Some(Duration::from_secs(3)));
        let mut s = String::new();
        let _ = BufReader::new((&c).take(4096)).read_line(&mut s);
        let v: Value = serde_json::from_str(&s).unwrap_or(Value::Null);
        let ok = same(v["token"].as_str().unwrap_or(""), &t);
        // url trống: app vừa được mở lần nữa, chỉ cần đưa cửa sổ này lên
        let _ = match v["url"].as_str().and_then(|u| if u.is_empty() { Some(String::new()) } else { yt(u) }).filter(|_| ok) { Some(u) => { on(u); (&c).write_all(b"ok\n") } None => (&c).write_all(b"no\n") };
    });
}
pub fn close() { if read_json(&file())["token"].as_str() == Some(MINE.lock().unwrap().as_str()) { let _ = std::fs::remove_file(file()); } }

/// Mỗi tài khoản chỉ mở một cửa sổ app. Trả về true nếu lần mở này được chạy tiếp; không thì đã đưa cửa sổ đang mở lên
/// (kèm link nếu có). Khoá là khoá tệp của hệ điều hành nên app tắt kiểu gì cũng tự nhả.
/// restarted: app tự mở lại sau khi cập nhật, phải đợi bản cũ đóng chứ không nhường cho nó.
/// One window per user: a second start hands over to the open window and quits.
pub fn only(url: Option<&str>, restarted: bool) -> bool {
    static HELD: std::sync::OnceLock<std::fs::File> = std::sync::OnceLock::new();
    let Ok(f) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(data_dir().join("app.lock")) else { return true };
    for _ in 0..80 {
        match f.try_lock() {
            Ok(()) => { let _ = HELD.set(f); return true; }
            Err(std::fs::TryLockError::Error(_)) => return true, // ổ không hỗ trợ khoá: thà mở được app
            Err(std::fs::TryLockError::WouldBlock) => {}
        }
        // cửa sổ kia có thể còn đang khởi động hoặc đang đóng: thử lại tới 20 giây
        if !restarted && send(url.unwrap_or("")) {
            #[cfg(windows)]
            crate::win::raise(read_json(&file())["pid"].as_u64().unwrap_or(0) as u32);
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    #[cfg(windows)]
    crate::win::tell(&t!("ChatOverlay đang mở nhưng không phản hồi. Hãy đợi một lát, hoặc tắt nó trong Task Manager rồi mở lại.", "ChatOverlay is already open but not responding. Wait a moment, or end it in Task Manager and open it again."));
    false
}

/// Đăng ký với Windows, chỉ cho tài khoản đang dùng (HKCU). chatoverlay:// đang thuộc bản ChatOverlay khác còn trên máy
/// thì để nguyên; cầu nối tiện ích thì luôn trỏ về bản mở sau cùng (bản này trả lời được cả app cũ).
pub fn register() {
    #[cfg(windows)]
    {
        use crate::win::{reg_get, reg_set};
        if std::env::var_os("CHAT_OVERLAY_TEST_NOREG").is_some() { return; } // chạy thử: không giành tiện ích của app đang dùng
        let Ok(exe) = std::env::current_exe() else { return };
        let e = exe.to_string_lossy().into_owned();
        let k = "Software\\Classes\\chatoverlay";
        let cur = reg_get(&format!("{k}\\shell\\open\\command"), "").unwrap_or_default();
        let owner = cur.trim().strip_prefix('"').and_then(|x| x.split('"').next()).map(std::path::PathBuf::from);
        if owner.map(|p| p == exe || !p.is_file()).unwrap_or(true) {
            reg_set(k, "", "URL:ChatOverlay");
            reg_set(k, "URL Protocol", "");
            reg_set(&format!("{k}\\shell\\open\\command"), "", &format!("\"{e}\" \"%1\""));
        }
        let m = data_dir().join("native_host.json");
        let _ = write_atomic(&m, serde_json::to_string_pretty(&json!({"name": HOST, "description": "ChatOverlay native messaging host (cookie export)", "path": e, "type": "stdio", "allowed_origins": [EXT]})).unwrap_or_default().as_bytes());
        for b in ["Google\\Chrome", "Microsoft\\Edge", "BraveSoftware\\Brave-Browser", "Chromium", "Vivaldi"] { reg_set(&format!("Software\\{b}\\NativeMessagingHosts\\{HOST}"), "", &m.to_string_lossy()); }
    }
    #[cfg(not(windows))]
    { let _ = (HOST, EXT); }
}

/// Chế độ cầu nối: Chrome tự chạy app này, stdin/stdout nối với tiện ích (4 byte độ dài + JSON).
/// App chính nối vào cổng 127.0.0.1 ghi trong relay.json / relays\<pid>.json để hỏi cookie.
pub fn native_host() {
    let d = data_dir();
    let _ = std::fs::create_dir_all(d.join("relays"));
    let files = [d.join("relay.json"), d.join("relays").join(format!("{}.json", std::process::id()))];
    let Ok(l) = TcpListener::bind("127.0.0.1:0") else { return };
    let t = token();
    let j = json!({"port": l.local_addr().map(|a| a.port()).unwrap_or(0), "token": t}).to_string();
    for f in &files { let _ = write_atomic(f, j.as_bytes()); }
    let (tx, rx) = channel::<Value>();
    let reader = std::thread::spawn(move || {
        let mut i = std::io::stdin().lock();
        loop {
            let mut n = [0u8; 4];
            if i.read_exact(&mut n).is_err() { break; }
            let mut b = vec![0u8; (u32::from_le_bytes(n) as usize).min(64 << 20)];
            if i.read_exact(&mut b).is_err() { break; }
            if let Ok(v) = serde_json::from_slice(&b) { if tx.send(v).is_err() { break; } }
        }
    });
    let x = Arc::new(Mutex::new(Ext { rx, ver: String::new() }));
    // hỏi thăm ngay để biết phiên bản tiện ích, rồi 25 giây một lần để Chrome không tắt tiện ích
    let y = x.clone();
    std::thread::spawn(move || loop { { let mut e = y.lock().unwrap(); if let Some(v) = e.ask(&json!({"cmd": "ping"}), 5) { e.ver = v["version"].as_str().unwrap_or("").into(); } } std::thread::sleep(Duration::from_secs(25)); });
    std::thread::spawn(move || for c in l.incoming().flatten() {
        let _ = c.set_read_timeout(Some(Duration::from_secs(5)));
        let mut s = String::new();
        let _ = BufReader::new((&c).take(4 << 20)).read_line(&mut s);
        let v: Value = serde_json::from_str(&s).unwrap_or(Value::Null);
        let no = |e: &str| json!({"ok": false, "error": e});
        let r = if !same(v["token"].as_str().unwrap_or(""), &t) { no("unauthorized") } else {
            let mut e = x.lock().unwrap();
            let (new, catch) = (crate::ytdlp::vkey(&e.ver) >= vec![1, 3], crate::ytdlp::vkey(&e.ver) >= vec![1, 4]);
            match v["cmd"].as_str() {
                Some("hello") => json!({"ok": true, "ext": e.ver, "studio": new, "catch": catch}),
                // tiện ích cũ không trả lời lệnh lạ, nên chỉ hỏi từ bản 1.4
                Some("captures") if catch => e.ask(&json!({"cmd": "captures", "id": v["id"]}), 6).unwrap_or_else(|| no("extension disconnected")),
                Some("export") => e.ask(&json!({"cmd": "export"}), 10).unwrap_or_else(|| no("extension disconnected")),
                Some("studio") if new => e.ask(&json!({"cmd": "studio", "authuser": v["authuser"], "page": v["page"], "channel": v["channel"], "tries": v["tries"]}), 55).unwrap_or_else(|| no("extension disconnected")),
                _ => no("unauthorized"),
            }
        };
        let _ = (&c).write_all(format!("{r}\n").as_bytes());
    });
    let _ = reader.join(); // trình duyệt đóng ống: hết việc
    for f in &files { if read_json(f)["token"].as_str().map(|x| j.contains(x)).unwrap_or(false) { let _ = std::fs::remove_file(f); } }
    std::process::exit(0);
}
struct Ext { rx: Receiver<Value>, ver: String }
impl Ext {
    fn ask(&mut self, m: &Value, secs: u64) -> Option<Value> {
        while self.rx.try_recv().is_ok() {} // bỏ câu trả lời muộn của lần trước
        let b = m.to_string();
        let mut o = std::io::stdout().lock();
        o.write_all(&(b.len() as u32).to_le_bytes()).and_then(|_| o.write_all(b.as_bytes())).and_then(|_| o.flush()).ok()?;
        match self.rx.recv_timeout(Duration::from_secs(secs)) { Ok(v) => Some(v), Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => None }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dia_chi() {
        assert_eq!(from_uri("chatoverlay://download?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3Dabcdefghijk").as_deref(), Some("https://www.youtube.com/watch?v=abcdefghijk"));
        assert_eq!(from_uri("ChatOverlay://download/?url=https://youtu.be/abcdefghijk&x=1").as_deref(), Some("https://youtu.be/abcdefghijk"));
        for s in ["chatoverlay://download?url=https://evil.com/watch?v=abcdefghijk", "chatoverlay://delete?url=https://youtu.be/abcdefghijk", "chatoverlay://", "", "chatoverlay://download?url=https://youtu.be/abcdefghijk%22%20--exec", "chatoverlay://d"] { assert_eq!(from_uri(s), None, "{s}"); }
    }
}
