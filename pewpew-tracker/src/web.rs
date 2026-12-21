//! Lịch trên web (tuỳ chọn): app đẩy Lịch đăng và mục Cần làm lên trang Cloudflare Pages của bạn
//! (gói miễn phí, địa chỉ ….pages.dev), và lấy về các thay đổi bạn làm từ xa trên trang đó.
//! App không cần mã API Cloudflare: app tạo thư mục cloudflare-pages (tệp _worker.js), bạn kéo thả
//! thư mục đó lên Cloudflare Pages trong trang quản lý, rồi dán địa chỉ trang vào app. App tạo một mã chủ riêng, lưu trong web.json ở thư mục dữ liệu trên máy bạn.
//! Không có mã Google hay YouTube nào được gửi lên trang.

use crate::util::{data_dir, now_secs, random_token};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::process::Stdio;

pub const WORKER_JS: &str = include_str!("../web/worker.js");
pub const WORKER_VERSION: u64 = 7;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn file() -> std::path::PathBuf {
    data_dir().join("web.json")
}
fn load() -> Value {
    std::fs::read(file()).ok().and_then(|d| serde_json::from_slice(&d).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}))
}
fn save(v: &Value) {
    let p = file();
    let tmp = p.with_extension("json.tmp");
    if std::fs::write(&tmp, serde_json::to_vec_pretty(v).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(&tmp, &p);
    }
}

/// Trạng thái cho giao diện. ownerLink chứa mã chủ: chỉ hiện trong app trên máy bạn.
pub fn status() -> Value {
    let v = load();
    let url = v["url"].as_str().unwrap_or("").to_string();
    let key = v["key"].as_str().unwrap_or("");
    json!({
        "configured": !url.is_empty(),
        "url": url,
        "ownerLink": if url.is_empty() || key.is_empty() { Value::Null } else { json!(format!("{url}/#k={key}")) },
        "helperLink": match v["helperKey"].as_str() { Some(h) if !url.is_empty() => json!(format!("{url}/#h={h}")), _ => Value::Null },
        "lastPush": v["lastPush"], "lastPull": v["lastPull"], "lastErr": v["lastErr"],
        "remoteVersion": v["remoteVersion"], "appWorkerVersion": WORKER_VERSION,
    })
}

fn valid_url(u: &str) -> bool {
    let rest = if let Some(r) = u.strip_prefix("https://") {
        r
    } else if std::env::var_os("PPT_WEB_TEST").is_some() {
        match u.strip_prefix("http://127.0.0.1:") {
            Some(r) => return r.chars().all(|c| c.is_ascii_digit()) && !r.is_empty(),
            None => return false,
        }
    } else {
        return false;
    };
    !rest.is_empty() && rest.len() < 200 && rest.contains('.') && rest.chars().all(|c| c.is_ascii_alphanumeric() || "-.".contains(c))
}

/// Gọi trang của bạn bằng curl có sẵn trong Windows. Mã chủ và nội dung đi qua stdin/tệp tạm, không nằm trên dòng lệnh.
fn call(method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let v = load();
    let url = v["url"].as_str().unwrap_or("");
    let key = v["key"].as_str().unwrap_or("");
    if url.is_empty() || key.is_empty() {
        return Err("Chưa nối Lịch trên web.".into());
    }
    call_with(url, key, method, path, body)
}

fn call_with(url: &str, key: &str, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let q = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let mut cfg = format!(
        "url = \"{}{}\"\nrequest = \"{}\"\nsilent\nshow-error\nmax-time = 40\nwrite-out = \"\\n%{{http_code}}\"\nheader = \"Authorization: Bearer {}\"\n",
        q(url), q(path), method, q(key)
    );
    let tmp = data_dir().join("web-send.json.tmp");
    if let Some(b) = body {
        std::fs::write(&tmp, serde_json::to_vec(b).unwrap_or_default()).map_err(|e| e.to_string())?;
        cfg += &format!("data-binary = \"@{}\"\nheader = \"Content-Type: application/json\"\n", q(&tmp.to_string_lossy()));
    }
    let curl = if cfg!(windows) {
        let sys = std::env::var_os("SystemRoot").map(|r| std::path::PathBuf::from(r).join("System32").join("curl.exe"));
        sys.filter(|p| p.is_file()).unwrap_or_else(|| "curl.exe".into())
    } else {
        "curl".into()
    };
    let mut child = crate::util::command(&curl)
        .args(["-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "Không chạy được curl (cần Windows 10 bản 1803 trở lên).".to_string())?;
    child.stdin.take().unwrap().write_all(cfg.as_bytes()).map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if body.is_some() {
        let _ = std::fs::write(&tmp, b""); // để trống tệp tạm sau khi gửi
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (json_part, code) = text.rsplit_once('\n').unwrap_or(("", text.as_str()));
    let code: u16 = code.trim().parse().unwrap_or(0);
    if code == 0 {
        let e = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Không kết nối được tới trang web ({})", e.trim().chars().take(120).collect::<String>()));
    }
    let v: Value = serde_json::from_str(json_part).unwrap_or(Value::Null);
    if code >= 400 {
        let msg = v["error"].as_str().map(String::from).unwrap_or_else(|| json_part.trim().chars().take(160).collect());
        let hint = if code == 404 && v.is_null() { " (trang chưa có mã của app: hãy tải thư mục cloudflare-pages lên lại)" } else { "" };
        return Err(format!("{code}: {msg}{hint}"));
    }
    if v.is_null() {
        return Err("Trang trả về không đúng định dạng: hãy kiểm tra đã tải thư mục cloudflare-pages lên và gắn KV tên LICH.".into());
    }
    Ok(v)
}

fn note(ok: Result<&Value, &str>, field: &str) {
    let mut v = load();
    // app kéo thay đổi 20 giây một lần: chỉ ghi web.json khi có gì đáng ghi, tránh ghi đĩa liên tục
    if field == "lastPull" {
        if let Ok(r) = ok {
            let fresh = now_secs().saturating_sub(v["lastPull"].as_u64().unwrap_or(0)) < 300;
            if fresh && v["lastErr"].is_null() && r["version"] == v["remoteVersion"] {
                return;
            }
        }
    }
    match ok {
        Ok(r) => {
            v[field] = json!(now_secs());
            v["lastErr"] = Value::Null;
            if let Some(n) = r["version"].as_u64() {
                v["remoteVersion"] = json!(n);
            }
        }
        Err(e) => v["lastErr"] = json!(e),
    }
    save(&v);
}

/// Lưu địa chỉ trang và nhận chủ trang bằng mã chủ của app.
pub fn set(b: &Value) -> Result<Value, String> {
    let url = b["url"].as_str().unwrap_or("").trim().trim_end_matches('/').to_lowercase();
    if !valid_url(&url) {
        return Err("Địa chỉ phải có dạng https://pewpew-lich.pages.dev".into());
    }
    let mut v = load();
    let key = match v["key"].as_str().filter(|k| k.len() >= 32) {
        Some(k) => k.to_string(),
        None => random_token() + &random_token(),
    };
    let r = call_with(&url, &key, "POST", "/api/claim", None)?;
    v["url"] = json!(url);
    v["key"] = json!(key);
    v["lastErr"] = Value::Null;
    v["remoteVersion"] = r["version"].clone();
    save(&v);
    Ok(status())
}

/// Thôi nối (giữ mã chủ để nối lại đúng trang cũ).
pub fn off() -> Result<Value, String> {
    let v = load();
    save(&json!({ "key": v["key"], "helperKey": v["helperKey"] }));
    Ok(status())
}

pub fn push(b: &Value) -> Result<Value, String> {
    let snap = &b["snap"];
    if !snap["days"].is_array() || !snap["need"].is_array() {
        return Err("Lịch chưa sẵn sàng.".into());
    }
    // mã cho người tải (chỉ được đánh dấu Đã tải, Đã làm xong): app tạo, trang chỉ giữ bản băm
    let mut v = load();
    let hk = match v["helperKey"].as_str().filter(|k| k.len() >= 32) {
        Some(k) => k.to_string(),
        None => {
            let k = random_token() + &random_token();
            v["helperKey"] = json!(k);
            save(&v);
            k
        }
    };
    let mut snap = snap.clone();
    snap["helperHash"] = json!(hex(&Sha256::digest(hk.as_bytes())));
    let r = call("POST", "/api/push", Some(&snap));
    note(r.as_ref().map_err(|e| e.as_str()), "lastPush");
    r.map(|_| status())
}

pub fn pull() -> Result<Value, String> {
    let r = call("GET", "/api/ops", None);
    note(r.as_ref().map_err(|e| e.as_str()), "lastPull");
    r
}

pub fn ack(b: &Value) -> Result<Value, String> {
    call("POST", "/api/ack", Some(&json!({ "ids": b["ids"] })))
}

/// Tạo (hoặc làm mới) thư mục cloudflare-pages để kéo thả lên Cloudflare Pages, rồi mở nó trong Explorer.
pub fn pages_folder() -> Result<Value, String> {
    let dir = data_dir().join("cloudflare-pages");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("_worker.js"), WORKER_JS).map_err(|e| format!("Không ghi được tệp: {e}"))?;
    std::fs::write(dir.join("index.html"), "<!doctype html><meta charset=\"utf-8\"><title>Lịch đăng PewPew</title><p>Trang chưa có mã của app.</p>\n")
        .map_err(|e| format!("Không ghi được tệp: {e}"))?;
    let p = dir.to_string_lossy().to_string();
    crate::ui::reveal(&p);
    Ok(json!({ "path": p }))
}
