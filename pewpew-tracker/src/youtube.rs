//! Kết nối YouTube (tuỳ chọn, CHỈ ĐỌC).
//! Dùng OAuth của chính bạn (Google Cloud, loại "Desktop app", quyền youtube.readonly).
//! App chỉ đọc danh sách video trên kênh của bạn, kể cả video riêng tư/hẹn giờ, để tự điền lịch đăng.
//! App KHÔNG tải lên, KHÔNG sửa, KHÔNG xoá gì trên YouTube.
//! Gọi mạng bằng curl có sẵn trong Windows 10/11 (thông số đưa qua stdin, không lộ trên dòng lệnh).

use crate::util::{data_dir, log, now_secs, random_token};
use crate::{store, ui};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::process::Stdio;
use std::sync::Mutex;

const SCOPE: &str = "https://www.googleapis.com/auth/youtube.readonly";
const MAX_PAGES: usize = 6; // 300 video mới nhất trên kênh

struct Pending {
    state: String,
    verifier: String,
    redirect: String,
    at: u64,
}
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);
static SYNCING: Mutex<bool> = Mutex::new(false);

fn file() -> std::path::PathBuf {
    data_dir().join("youtube.json")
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

// Địa chỉ Google (chỉ để thử nghiệm mới đổi được bằng biến môi trường)
fn base(kind: &str) -> String {
    if let Ok(b) = std::env::var("PPT_GOOGLE_TEST_BASE") {
        return format!("{b}/{kind}");
    }
    match kind {
        "auth" => "https://accounts.google.com/o/oauth2/v2/auth".into(),
        "token" => "https://oauth2.googleapis.com/token".into(),
        "revoke" => "https://oauth2.googleapis.com/revoke".into(),
        _ => "https://www.googleapis.com/youtube/v3".into(),
    }
}

/// Trạng thái để hiện trên giao diện (không có mã bí mật).
pub fn status() -> Value {
    let v = load();
    json!({
        "configured": v["clientId"].as_str().map(|s| !s.is_empty()).unwrap_or(false),
        "clientId": v["clientId"].as_str().map(|s| s.chars().take(12).collect::<String>() + "…"),
        "connected": v["refresh"].as_str().map(|s| !s.is_empty()).unwrap_or(false),
        "channel": v["channel"], "lastSync": v["lastSync"], "lastErr": v["lastErr"], "count": v["count"],
        "scheduled": v["scheduled"], "syncing": *SYNCING.lock().unwrap(),
        // hết hạn (dự án Google ở chế độ Testing chỉ giữ quyền 7 ngày): app tự hiện bảng xác nhận lại
        "expired": v["expired"].as_bool().unwrap_or(false) && v["clientId"].as_str().map(|s| !s.is_empty()).unwrap_or(false),
    })
}

fn valid_client_id(s: &str) -> bool {
    s.ends_with(".apps.googleusercontent.com") && s.len() < 200 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}
fn valid_secret(s: &str) -> bool {
    !s.is_empty() && s.len() < 200 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
}

/// Lưu Client ID và Client secret (gõ tay, hoặc từ file client_secret_….json tải về từ Google Cloud).
pub fn set_client(b: &Value) -> Result<Value, String> {
    let (id, secret) = if b["file"].as_bool().unwrap_or(false) {
        let p = ui::pick("client")?;
        if p.is_empty() {
            return Ok(json!({"cancelled": true}));
        }
        let d = std::fs::read(&p).map_err(|e| format!("Không đọc được tệp: {e}"))?;
        let f: Value = serde_json::from_slice(d.strip_prefix(b"\xEF\xBB\xBF".as_slice()).unwrap_or(&d)).map_err(|_| "Tệp không phải JSON hợp lệ.".to_string())?;
        let c = if f["installed"].is_object() { &f["installed"] } else { &f["web"] };
        (c["client_id"].as_str().unwrap_or("").to_string(), c["client_secret"].as_str().unwrap_or("").to_string())
    } else {
        (b["clientId"].as_str().unwrap_or("").trim().to_string(), b["clientSecret"].as_str().unwrap_or("").trim().to_string())
    };
    if !valid_client_id(&id) {
        return Err("Client ID phải có dạng ….apps.googleusercontent.com".into());
    }
    if !valid_secret(&secret) {
        return Err("Thiếu Client secret (dạng GOCSPX-…).".into());
    }
    let mut v = load();
    if v["clientId"].as_str() != Some(&id) {
        v = json!({}); // đổi client thì phải kết nối lại
    }
    v["clientId"] = json!(id);
    v["clientSecret"] = json!(secret);
    save(&v);
    Ok(status())
}

fn b64url(d: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::new();
    for ch in d.chunks(3) {
        let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
        for i in 0..=ch.len() {
            s.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    s
}

pub fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}
fn dec(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(x) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(x);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Bắt đầu kết nối: mở trang đăng nhập Google trong trình duyệt của bạn.
pub fn connect(port: u16) -> Result<Value, String> {
    let v = load();
    let id = v["clientId"].as_str().filter(|s| !s.is_empty()).ok_or("Chưa nhập Client ID và Client secret.")?;
    let state = random_token();
    let verifier = random_token() + &random_token();
    let challenge = b64url(&Sha256::digest(verifier.as_bytes()));
    let redirect = format!("http://127.0.0.1:{port}/oauth");
    let url = format!(
        "{}?client_id={}&redirect_uri={}&response_type=code&scope={}&state={}&code_challenge={}&code_challenge_method=S256&access_type=offline&prompt=consent",
        base("auth"), enc(id), enc(&redirect), enc(SCOPE), state, challenge
    );
    *PENDING.lock().unwrap() = Some(Pending { state, verifier, redirect, at: now_secs() });
    ui::open_url(&url);
    Ok(json!({"ok": true, "url": url}))
}

/// Google chuyển về đây sau khi bạn đồng ý. Trả về trang HTML ngắn.
pub fn callback(query: &str) -> String {
    let q = |k: &str| query.split('&').find_map(|kv| kv.split_once('=').filter(|(a, _)| *a == k).map(|(_, b)| dec(b)));
    let page = |ok: bool, msg: &str| {
        format!(
            "<!doctype html><meta charset=utf-8><title>PewPew Tracker</title><body style=\"font-family:Segoe UI,sans-serif;background:#111;color:#eee;padding:40px\"><h2 style=\"color:{}\">{}</h2><p>Bạn có thể đóng tab này và quay lại PewPew Tracker.</p></body>",
            if ok { "#5ad18a" } else { "#ff7a7a" },
            msg.replace('<', "&lt;")
        )
    };
    let pend = PENDING.lock().unwrap().take();
    let Some(p) = pend.filter(|p| now_secs() - p.at < 900) else {
        return page(false, "Phiên kết nối đã hết hạn. Bấm Kết nối YouTube trong app để thử lại.");
    };
    if q("state").as_deref() != Some(p.state.as_str()) {
        return page(false, "Yêu cầu không khớp. Bấm Kết nối YouTube trong app để thử lại.");
    }
    if let Some(e) = q("error") {
        return page(false, if e == "access_denied" { "Bạn đã không cho phép. App chưa kết nối YouTube." } else { "Google báo lỗi khi kết nối." });
    }
    let Some(code) = q("code") else { return page(false, "Không nhận được mã từ Google.") };
    let mut v = load();
    let form = format!(
        "grant_type=authorization_code&code={}&client_id={}&client_secret={}&redirect_uri={}&code_verifier={}",
        enc(&code),
        enc(v["clientId"].as_str().unwrap_or("")),
        enc(v["clientSecret"].as_str().unwrap_or("")),
        enc(&p.redirect),
        p.verifier
    );
    match http("POST", &base("token"), Some(&form), None) {
        Ok(t) if t["refresh_token"].is_string() => {
            v["refresh"] = t["refresh_token"].clone();
            v["lastErr"] = Value::Null;
            v["expired"] = Value::Null;
            save(&v);
            std::thread::spawn(|| {
                let _ = sync();
            });
            page(true, "Đã kết nối YouTube (chỉ đọc).")
        }
        Ok(_) => page(false, "Google không trả mã dùng lâu dài. Thử kết nối lại."),
        Err(e) => page(false, &format!("Không đổi được mã: {e}")),
    }
}

pub fn disconnect() -> Result<Value, String> {
    let mut v = load();
    if let Some(r) = v["refresh"].as_str().filter(|s| !s.is_empty()) {
        let _ = http("POST", &base("revoke"), Some(&format!("token={}", enc(r))), None);
    }
    for k in ["refresh", "channel", "lastSync", "lastErr", "count", "scheduled", "expired"] {
        v[k] = Value::Null;
    }
    save(&v);
    Ok(status())
}

/// Gọi HTTPS bằng curl. Mọi thông số đi qua stdin (cấu hình curl), không nằm trên dòng lệnh.
fn http(method: &str, url: &str, form: Option<&str>, bearer: Option<&str>) -> Result<Value, String> {
    let q = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let mut cfg = format!("url = \"{}\"\nrequest = \"{}\"\nsilent\nshow-error\nmax-time = 40\nwrite-out = \"\\n%{{http_code}}\"\n", q(url), method);
    if let Some(t) = bearer {
        cfg += &format!("header = \"Authorization: Bearer {}\"\n", q(t));
    }
    if let Some(f) = form {
        cfg += &format!("data = \"{}\"\nheader = \"Content-Type: application/x-www-form-urlencoded\"\n", q(f));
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
    let body = String::from_utf8_lossy(&out.stdout).to_string();
    let (json_part, code) = body.rsplit_once('\n').unwrap_or(("", body.as_str()));
    let code: u16 = code.trim().parse().unwrap_or(0);
    if code == 0 {
        let e = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Không kết nối được tới Google ({})", e.trim().chars().take(120).collect::<String>()));
    }
    let v: Value = serde_json::from_str(json_part).unwrap_or(Value::Null);
    if code >= 400 {
        let msg = v["error"]["message"].as_str().or(v["error_description"].as_str()).or(v["error"].as_str()).unwrap_or("lỗi");
        return Err(format!("{code}: {}", msg.chars().take(160).collect::<String>()));
    }
    Ok(v)
}

// ---- ngày giờ ----
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
/// "2026-12-15T12:00:00Z" (hoặc có +07:00) → giây.
pub fn parse_time(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let days = days_from_civil(n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let mut t = days * 86400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?;
    let rest = s.get(19..)?.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    if let Some(sign) = rest.chars().next().filter(|c| *c == '+' || *c == '-') {
        let off = rest[1..3].parse::<i64>().ok()? * 3600 + rest.get(4..6).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0) * 60;
        t -= if sign == '+' { off } else { -off };
    }
    Some(t)
}
/// Ngày theo giờ Việt Nam.
pub fn vn_date(t: i64) -> String {
    let (y, m, d) = civil_from_days((t + 7 * 3600).div_euclid(86400));
    format!("{y:04}-{m:02}-{d:02}")
}

fn access_token(v: &mut Value) -> Result<String, String> {
    let r = v["refresh"].as_str().filter(|s| !s.is_empty()).ok_or("Chưa kết nối YouTube.")?.to_string();
    let form = format!(
        "grant_type=refresh_token&refresh_token={}&client_id={}&client_secret={}",
        enc(&r),
        enc(v["clientId"].as_str().unwrap_or("")),
        enc(v["clientSecret"].as_str().unwrap_or(""))
    );
    match http("POST", &base("token"), Some(&form), None) {
        Ok(t) => t["access_token"].as_str().map(String::from).ok_or("Google không trả mã truy cập.".into()),
        Err(e) if e.contains("invalid_grant") || e.contains("expired") || e.contains("revoked") => {
            v["refresh"] = Value::Null;
            v["expired"] = json!(true);
            Err("Quyền đọc YouTube đã hết hạn hoặc bị thu hồi. Bấm Kết nối lại để xác nhận.".into())
        }
        Err(e) => Err(e),
    }
}

/// Đọc video trên kênh của bạn (kể cả riêng tư, hẹn giờ) và cập nhật lịch. Chỉ đọc.
pub fn sync() -> Result<Value, String> {
    {
        let mut s = SYNCING.lock().unwrap();
        if *s {
            return Err("Đang đọc YouTube, chờ chút.".into());
        }
        *s = true;
    }
    sync_locked()
}

/// Phần chạy khi đã giữ cờ SYNCING (cờ được bật trước, để giao diện không lỡ trạng thái "đang đọc").
fn sync_locked() -> Result<Value, String> {
    let mut v = load();
    let r = sync_inner(&mut v);
    match &r {
        Ok(_) => v["lastErr"] = Value::Null,
        Err(e) => {
            v["lastErr"] = json!(e);
            log(&format!("youtube sync: {e}"));
        }
    }
    save(&v);
    *SYNCING.lock().unwrap() = false;
    r.map(|_| status())
}

fn sync_inner(v: &mut Value) -> Result<(), String> {
    let tok = access_token(v)?;
    let api = base("api");
    let ch = http("GET", &format!("{api}/channels?part=snippet,contentDetails&mine=true"), None, Some(&tok))?;
    let c = &ch["items"][0];
    let uploads = c["contentDetails"]["relatedPlaylists"]["uploads"].as_str().ok_or("Tài khoản này không có kênh YouTube.")?.to_string();
    v["channel"] = json!(c["snippet"]["title"].as_str().unwrap_or(""));
    // id video, mới nhất trước
    let mut ids: Vec<String> = Vec::new();
    let mut page = String::new();
    for _ in 0..MAX_PAGES {
        let u = format!("{api}/playlistItems?part=contentDetails&maxResults=50&playlistId={}{}", enc(&uploads), if page.is_empty() { String::new() } else { format!("&pageToken={}", enc(&page)) });
        let p = http("GET", &u, None, Some(&tok))?;
        for it in p["items"].as_array().into_iter().flatten() {
            if let Some(id) = it["contentDetails"]["videoId"].as_str().filter(|i| crate::ytdl::valid_id(i)) {
                ids.push(id.to_string());
            }
        }
        match p["nextPageToken"].as_str() {
            Some(n) => page = n.to_string(),
            None => break,
        }
    }
    // chi tiết: tiêu đề, trạng thái, ngày đăng hoặc ngày hẹn
    let mut vids: Vec<Value> = Vec::new();
    for chunk in ids.chunks(50) {
        let p = http("GET", &format!("{api}/videos?part=snippet,status&maxResults=50&id={}", chunk.join(",")), None, Some(&tok))?;
        for it in p["items"].as_array().into_iter().flatten() {
            let id = it["id"].as_str().unwrap_or("");
            let privacy = it["status"]["privacyStatus"].as_str().unwrap_or("");
            let publish_at = it["status"]["publishAt"].as_str().and_then(parse_time);
            let published = it["snippet"]["publishedAt"].as_str().and_then(parse_time);
            let mut o = json!({"id": id, "title": it["snippet"]["title"].as_str().unwrap_or("").chars().take(300).collect::<String>(), "yt": privacy});
            if let (Some(t), true) = (publish_at, privacy == "private") {
                o["pub"] = json!(vn_date(t)); // đã hẹn giờ
                o["pubTs"] = json!(t);
            } else if privacy == "public" || privacy == "unlisted" {
                if let Some(t) = published {
                    o["ts"] = json!(t);
                }
            }
            vids.push(o);
        }
    }
    let n = vids.len();
    let sched = vids.iter().filter(|o| o["pub"].is_string()).count();
    store::with(|d| {
        if !d["myVideos"].is_array() {
            d["myVideos"] = json!([]);
        }
        let mut drop_marks = Vec::new();
        let arr = d["myVideos"].as_array_mut().unwrap();
        for o in vids {
            let id = o["id"].as_str().unwrap_or("").to_string();
            drop_marks.push(format!("pub:{id}"));
            if let Some(cur) = arr.iter_mut().find(|x| x["id"].as_str() == Some(&id)) {
                for k in ["title", "yt", "pub", "pubTs", "ts"] {
                    if o[k].is_null() {
                        if k != "title" {
                            cur.as_object_mut().map(|m| m.remove(k));
                        }
                    } else {
                        cur[k] = o[k].clone();
                    }
                }
                cur.as_object_mut().map(|m| m.remove("kept"));
            } else {
                arr.push(o);
            }
        }
        // ngày trên YouTube là đúng nhất: bỏ ngày dời ghi tay của các video này
        if let Some(m) = d["marks"].as_object_mut() {
            for k in drop_marks {
                m.remove(&k);
            }
        }
        d["ytSync"] = json!(now_secs());
    });
    store::flush();
    v["lastSync"] = json!(now_secs());
    v["count"] = json!(n);
    v["scheduled"] = json!(sched);
    Ok(())
}

/// Lúc mở app: đã kết nối thì đọc lịch một lần.
pub fn sync_on_start() {
    if load()["refresh"].as_str().map(|s| !s.is_empty()).unwrap_or(false) {
        *SYNCING.lock().unwrap() = true;
        std::thread::spawn(|| {
            let _ = sync_locked();
        });
    }
}
