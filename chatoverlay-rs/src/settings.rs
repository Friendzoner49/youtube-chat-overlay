//! settings.json dùng chung khuôn với bản Python: cạnh app, hoặc %APPDATA%\ChatOverlay khi thư mục app không ghi được.
//! Mục nào app này không biết thì giữ nguyên, để quay lại bản cũ vẫn dùng được.
use crate::util::*;
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::sync::Mutex;

static S: Mutex<Option<Map<String, Value>>> = Mutex::new(None);

fn legacy() -> PathBuf {
    let b = if cfg!(windows) { std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(home) } else { home().join(".config") };
    b.join("ChatOverlay").join("settings.json")
}
pub fn path() -> PathBuf {
    let p = app_dir().join("settings.json");
    if p.is_file() || writable(&app_dir()) { p } else { legacy() }
}
/// Bản ChatOverlay cũ đã đăng ký chatoverlay:// ở đâu thì settings.json của nó nằm cạnh đó.
#[cfg(windows)]
fn old_app() -> Option<PathBuf> {
    let c = crate::win::reg_get("Software\\Classes\\chatoverlay\\shell\\open\\command", "")?;
    let exe = PathBuf::from(c.trim().strip_prefix('"')?.split('"').next()?);
    let d = exe.parent()?.to_path_buf();
    (d != app_dir()).then(|| d.join("settings.json"))
}
#[cfg(not(windows))]
fn old_app() -> Option<PathBuf> { std::env::var_os("CHAT_OVERLAY_TEST_OLD").map(PathBuf::from) }

pub fn load() {
    let p = path();
    let mut m = Map::new();
    let mut add = |f: &PathBuf| if let Value::Object(o) = read_json(f) { m.extend(o); true } else { false };
    if legacy() != p { add(&legacy()); }
    if !add(&p) {
        if let Some(o) = old_app() {
            if add(&o) {
                // đường dẫn tương đối "work" của app cũ được đổi thành đường dẫn đủ, để dùng lại ảnh đã tải
                if m.get("work_dir").and_then(Value::as_str).unwrap_or("").is_empty() {
                    if let Some(w) = o.parent().map(|d| d.join("work")).filter(|w| w.is_dir()) { m.insert("work_dir".into(), json!(w.to_string_lossy())); }
                }
                m.remove("app_pending");
                log(t!("Đã lấy cài đặt của bản ChatOverlay cũ: {}", "Settings taken from the old ChatOverlay: {}"; o.display()));
            }
        }
    }
    *S.lock().unwrap() = Some(m);
}
pub fn get(k: &str) -> Value { S.lock().unwrap().as_ref().and_then(|m| m.get(k).cloned()).unwrap_or(Value::Null) }
pub fn text(k: &str, d: &str) -> String { match get(k) { Value::String(s) => s, Value::Number(n) => n.to_string(), _ => d.into() } }
pub fn flag(k: &str, d: bool) -> bool { get(k).as_bool().unwrap_or(d) }
pub fn set(k: &str, v: Value) {
    let mut g = S.lock().unwrap();
    let m = g.get_or_insert_with(Map::new);
    if m.get(k) == Some(&v) { return; }
    m.insert(k.into(), v);
    let p = path();
    if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
    let _ = write_atomic(&p, serde_json::to_string_pretty(&*m).unwrap_or_default().as_bytes());
}
pub fn dir(k: &str) -> PathBuf { let s = text(k, ""); if s.trim().is_empty() { downloads() } else { expand(&s) } }
/// dòng lệnh: --work-dir chỉ dùng cho lần chạy này, không ghi vào cài đặt
static WORK: Mutex<String> = Mutex::new(String::new());
pub fn override_work(s: &str) { *WORK.lock().unwrap() = s.into(); }
/// thư mục làm việc (file tạm + cache)
pub fn work() -> PathBuf {
    let mut s = WORK.lock().unwrap().clone();
    if s.trim().is_empty() { s = text("work_dir", ""); }
    let d = if !s.trim().is_empty() { expand(&s) } else if cfg!(target_os = "macos") { home().join("Library/Application Support/ChatOverlay/work") } else { app_dir().join("work") };
    if std::fs::create_dir_all(d.join("temp")).is_ok() && writable(&d.join("temp")) { d } else { let d = data_dir().join("work"); let _ = std::fs::create_dir_all(d.join("temp")); d }
}
