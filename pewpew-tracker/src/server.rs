//! Máy chủ HTTP nội bộ (chỉ 127.0.0.1) phục vụ giao diện và các lệnh.

use crate::{config, disk, store, tt, ui, update, web, youtube, ytdl};
use serde_json::{json, Value};
use std::io::Read;
use std::net::SocketAddr;
use tiny_http::{Header, Request, Response, Server, StatusCode};

const INDEX: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const APP_CSS: &str = include_str!("../web/app.css");
const SEED: &str = include_str!("../web/seed.json");

static PORT: std::sync::OnceLock<u16> = std::sync::OnceLock::new();

pub fn start() -> SocketAddr {
    let server = Server::http("127.0.0.1:0").expect("không mở được cổng nội bộ");
    let addr = server.server_addr().to_ip().expect("addr");
    let _ = PORT.set(addr.port());
    std::thread::spawn(move || {
        for req in server.incoming_requests() {
            std::thread::spawn(move || handle(req));
        }
    });
    addr
}

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap()
}

fn text(req: Request, status: u16, ctype: &str, body: &str) {
    let r = Response::from_string(body)
        .with_status_code(StatusCode(status))
        .with_header(header("Content-Type", ctype))
        .with_header(header("Cache-Control", "no-store"));
    let _ = req.respond(r);
}

fn send_json(req: Request, v: Value) {
    text(req, 200, "application/json; charset=utf-8", &v.to_string());
}

fn send_res(req: Request, r: Result<Value, String>) {
    match r {
        Ok(v) => send_json(req, v),
        Err(e) => text(req, 400, "application/json; charset=utf-8", &json!({ "error": e }).to_string()),
    }
}

fn body_json(req: &mut Request) -> Value {
    let mut s = String::new();
    let _ = req.as_reader().take(8 << 20).read_to_string(&mut s);
    serde_json::from_str(&s).unwrap_or(Value::Null)
}

fn token_ok(req: &Request, url: &str) -> bool {
    let t = &config().token;
    url.split_once('?').map(|(_, q)| q.split('&').any(|kv| kv == format!("t={t}"))).unwrap_or(false)
        || req.headers().iter().any(|h| h.field.equiv("X-Token") && h.value.as_str() == t)
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

fn handle(mut req: Request) {
    let url = req.url().to_string();
    let path = url.split('?').next().unwrap_or("/").to_string();
    match path.as_str() {
        "/" | "/index.html" => return text(req, 200, "text/html; charset=utf-8", INDEX),
        "/app.js" => return text(req, 200, "text/javascript; charset=utf-8", APP_JS),
        "/app.css" => return text(req, 200, "text/css; charset=utf-8", APP_CSS),
        // Google chuyển về đây sau khi bạn đồng ý kết nối (có kiểm tra mã state)
        "/oauth" if req.method().as_str() == "GET" => {
            let q = url.split_once('?').map(|(_, q)| q.to_string()).unwrap_or_default();
            let html = youtube::callback(&q);
            return text(req, 200, "text/html; charset=utf-8", &html);
        }
        _ => {}
    }
    // Mọi lệnh khác cần mã bí mật để trang web lạ không gọi được.
    if !token_ok(&req, &url) {
        return text(req, 403, "text/plain", "forbidden");
    }
    let b = if req.method().as_str() == "POST" { body_json(&mut req) } else { Value::Null };
    let r: Result<Value, String> = match path.as_str() {
        "/api/seed" => return text(req, 200, "application/json; charset=utf-8", SEED),
        "/api/state" => {
            let mut v = store::get();
            let s = v["settings"]["ytdlp"].as_str().map(String::from);
            v["ytdlpFound"] = json!(crate::util::find_ytdlp(s.as_deref()).map(|p| p.to_string_lossy().to_string()));
            v["dialogs"] = json!(ui::DIALOGS);
            v["dataDir"] = json!(crate::util::data_dir().to_string_lossy());
            v["youtube"] = youtube::status();
            v["web"] = web::status();
            v["appVersion"] = json!(update::VERSION);
            Ok(v)
        }
        "/api/save" => store::patch(&b).map(|_| json!({"ok": true})),
        "/api/job" => Ok(ytdl::job_json()),
        "/api/cancel" => {
            ytdl::cancel();
            Ok(json!({"ok": true}))
        }
        "/api/refresh" => match b["kind"].as_str().unwrap_or("") {
            "playlist" => ytdl::refresh_playlist(b["url"].as_str().unwrap_or("").to_string()),
            "channel" => ytdl::refresh_channel(b["url"].as_str().unwrap_or("").to_string()),
            "streams" => ytdl::refresh_streams(strings(&b["urls"])),
            "details" => ytdl::refresh_details(strings(&b["ids"])),
            "check" => ytdl::check_access(strings(&b["ids"])),
            "rescan" => ytdl::rescan(&b),
            _ => Err("Lệnh không hợp lệ".into()),
        }
        .map(|_| json!({"ok": true})),
        "/api/scan" => disk::scan(b["folder"].as_str().unwrap_or("")),
        "/api/import" => import_file(&b),
        "/api/pick" => ui::pick(b["kind"].as_str().unwrap_or("")).map(|p| json!({"path": p})),
        "/api/open" => {
            let u = b["url"].as_str().unwrap_or("");
            if ytdl::valid_yt_url(u) || (u.starts_with("https://youtu.be/") && ytdl::valid_yt_url(&u.replace("https://youtu.be/", "https://www.youtube.com/"))) {
                ui::open_url(u);
                Ok(json!({"ok": true}))
            } else {
                Err("Chỉ mở được link YouTube.".into())
            }
        }
        "/api/update/check" => update::check(&b),
        "/api/update/status" => update::status(),
        "/api/update/install" => update::install(),
        "/api/tt/status" => tt::status(),
        "/api/tt/read" => tt::read(&b),
        "/api/tt/srt" => tt::srt(&b),
        "/api/tt/open" => tt::open(&b),
        "/api/web/set" => web::set(&b),
        "/api/web/off" => web::off(),
        "/api/web/push" => web::push(&b),
        "/api/web/pull" => web::pull(),
        "/api/web/ack" => web::ack(&b),
        "/api/web/folder" => web::pages_folder(),
        "/api/yt/client" => youtube::set_client(&b),
        "/api/yt/connect" => youtube::connect(*PORT.get().unwrap_or(&0)),
        "/api/yt/sync" => youtube::sync(),
        "/api/yt/disconnect" => youtube::disconnect(),
        "/api/reveal" => {
            ui::reveal(b["path"].as_str().unwrap_or(""));
            Ok(json!({"ok": true}))
        }
        _ => return text(req, 404, "text/plain", "not found"),
    };
    send_res(req, r)
}

/// Nhập file dữ liệu (định dạng pewpew-tracker-import). Chỉ đọc tệp, không sửa hay xoá gì trên đĩa.
fn import_file(b: &Value) -> Result<Value, String> {
    let path = match b["path"].as_str().map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => p.trim_matches('"').to_string(),
        None => ui::pick("import")?,
    };
    if path.is_empty() {
        return Ok(json!({"cancelled": true}));
    }
    let meta = std::fs::metadata(&path).map_err(|e| format!("Không đọc được tệp: {e}"))?;
    if meta.len() > 10 << 20 {
        return Err("Tệp quá lớn (giới hạn 10 MB).".into());
    }
    let data = std::fs::read(&path).map_err(|e| format!("Không đọc được tệp: {e}"))?;
    let data = data.strip_prefix(b"\xEF\xBB\xBF".as_slice()).unwrap_or(&data);
    let v: Value = serde_json::from_slice(data).map_err(|_| "Tệp không phải JSON hợp lệ.".to_string())?;
    store::import(&v)
}
