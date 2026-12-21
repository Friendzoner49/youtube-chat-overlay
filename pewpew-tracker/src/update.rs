//! Cập nhật bản mới (0.2.23). Xem bản phát hành mới nhất của PewPew Tracker trên GitHub
//! (repo chung Friendzoner49/youtube-chat-overlay, thẻ dạng tracker-v0.2.23; bản phát hành của ChatOverlay
//! có thẻ dạng v1.3.1 nên bị bỏ qua), hỏi bạn trước khi cài. Khi bạn đồng ý: tải gói .zip, đối chiếu mã SHA-256
//! mà GitHub ghi cho gói đó, giải nén vào thư mục tạm, thay tệp của app (tệp cũ đổi tên thành .old để trả lại
//! nếu có lỗi), rồi mở lại app. Dữ liệu của bạn nằm ở %LOCALAPPDATA%\PewPewTracker nên không bị đụng tới.
//! Gọi mạng bằng curl có sẵn trong Windows 10/11.

use crate::util::{data_dir, log, now_secs};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "Friendzoner49/youtube-chat-overlay";
/// Thẻ bản phát hành của Tracker trong repo chung. Repo này còn có bản phát hành của ChatOverlay (thẻ v…).
const TAG_PREFIX: &str = "tracker-v";
const ASSET_SUFFIX: &str = "windows-x64.zip";
const CHECK_EVERY: u64 = 20 * 3600;

#[derive(Clone, Default)]
struct St {
    state: String, // idle | downloading | installing | restarting | error
    done: u64,
    total: u64,
    err: String,
}
static ST: Mutex<Option<St>> = Mutex::new(None);

fn file() -> PathBuf {
    data_dir().join("update.json")
}
fn load() -> Value {
    std::fs::read(file()).ok().and_then(|d| serde_json::from_slice(&d).ok()).filter(Value::is_object).unwrap_or_else(|| json!({}))
}
fn save(v: &Value) {
    let _ = std::fs::write(file(), serde_json::to_vec_pretty(v).unwrap_or_default());
}
fn api_base() -> String {
    std::env::var("PPT_UPDATE_TEST_BASE").unwrap_or_else(|_| "https://api.github.com".into())
}
fn dl_prefix() -> String {
    match std::env::var("PPT_UPDATE_TEST_BASE") {
        Ok(b) => format!("{b}/{REPO}/releases/download/"),
        Err(_) => format!("https://github.com/{REPO}/releases/download/"),
    }
}

/// "v0.2.23" hoặc "tracker-v0.2.23" → (0, 2, 23)
fn ver(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim();
    let s = s.strip_prefix(TAG_PREFIX).unwrap_or(s).trim_start_matches(['v', 'V']);
    let mut it = s.split(['.', '-']).map(|x| x.parse::<u64>().ok());
    Some((it.next()??, it.next()??, it.next().flatten().unwrap_or(0)))
}
fn newer(latest: &str) -> bool {
    match (ver(latest), ver(VERSION)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

fn curl_path() -> PathBuf {
    if cfg!(windows) {
        let sys = std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32").join("curl.exe"));
        sys.filter(|p| p.is_file()).unwrap_or_else(|| "curl.exe".into())
    } else {
        "curl".into()
    }
}

/// Đọc JSON từ GitHub. Thông số đưa qua stdin (cấu hình curl), không nằm trên dòng lệnh.
fn get_json(url: &str) -> Result<Value, String> {
    let q = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let cfg = format!(
        "url = \"{}\"\nsilent\nshow-error\nlocation\nmax-time = 30\nwrite-out = \"\\n%{{http_code}}\"\nheader = \"Accept: application/vnd.github+json\"\nuser-agent = \"PewPewTracker/{VERSION}\"\n",
        q(url)
    );
    let mut child = crate::util::command(&curl_path())
        .args(["-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "Không chạy được curl (cần Windows 10 bản 1803 trở lên).".to_string())?;
    use std::io::Write;
    child.stdin.take().unwrap().write_all(cfg.as_bytes()).map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", text.as_str()));
    let code: u16 = code.trim().parse().unwrap_or(0);
    if code == 0 {
        return Err("Không kết nối được tới GitHub.".into());
    }
    if code == 404 {
        return Err("Chưa có bản phát hành nào trên GitHub.".into());
    }
    if code >= 400 {
        return Err(format!("GitHub trả lỗi {code}."));
    }
    serde_json::from_str(body).map_err(|_| "GitHub trả về dữ liệu lạ.".to_string())
}

fn status_json(info: &Value) -> Value {
    let st = ST.lock().unwrap().clone().unwrap_or_default();
    let latest = info["latest"].as_str().unwrap_or("").to_string();
    json!({
        "current": VERSION, "latest": latest, "newer": !latest.is_empty() && newer(&latest),
        "checkedAt": info["checkedAt"], "notes": info["notes"], "size": info["size"], "err": if st.state == "error" { json!(st.err) } else { info["err"].clone() },
        "state": if st.state.is_empty() { "idle".to_string() } else { st.state }, "done": st.done, "total": st.total,
    })
}

pub fn status() -> Result<Value, String> {
    Ok(status_json(&load()))
}

/// Kiểm tra bản mới. force = false: dùng kết quả cũ nếu đã kiểm tra trong 20 giờ qua.
pub fn check(b: &Value) -> Result<Value, String> {
    let mut v = load();
    let force = b["force"].as_bool().unwrap_or(false);
    let fresh = now_secs().saturating_sub(v["checkedAt"].as_u64().unwrap_or(0)) < CHECK_EVERY;
    if !force && fresh && v["checkedFor"].as_str() == Some(VERSION) {
        return Ok(status_json(&v));
    }
    // repo chung: đọc danh sách bản phát hành, lấy bản mới nhất của Tracker (không phải nháp, không phải bản thử)
    let r = get_json(&format!("{}/repos/{REPO}/releases?per_page=30", api_base())).and_then(|list| {
        list.as_array()
            .and_then(|a| {
                a.iter()
                    .filter(|x| !x["draft"].as_bool().unwrap_or(false) && !x["prerelease"].as_bool().unwrap_or(false))
                    .filter(|x| x["tag_name"].as_str().map(|t| t.starts_with(TAG_PREFIX) && ver(t).is_some()).unwrap_or(false))
                    .max_by_key(|x| ver(x["tag_name"].as_str().unwrap_or("")))
                    .cloned()
            })
            .ok_or_else(|| "Chưa có bản phát hành nào của PewPew Tracker trên GitHub.".to_string())
    });
    v["checkedAt"] = json!(now_secs());
    v["checkedFor"] = json!(VERSION);
    match r {
        Ok(rel) => {
            let tag = rel["tag_name"].as_str().unwrap_or("").chars().take(30).collect::<String>();
            let asset = rel["assets"].as_array().and_then(|a| {
                a.iter().find(|x| x["name"].as_str().map(|n| n.ends_with(ASSET_SUFFIX) && n.starts_with("PewPewTracker")).unwrap_or(false))
            });
            v["latest"] = json!(tag.strip_prefix("tracker-").unwrap_or(&tag)); // hiện "v0.2.24" cho gọn
            v["notes"] = json!(rel["body"].as_str().unwrap_or("").chars().take(3000).collect::<String>());
            v["err"] = Value::Null;
            match asset {
                Some(a) => {
                    v["url"] = a["browser_download_url"].clone();
                    v["size"] = a["size"].clone();
                    v["name"] = a["name"].clone();
                    // GitHub ghi mã SHA-256 cho từng tệp đính kèm ("sha256:…"); nếu thiếu thì đọc tệp .sha256 đi kèm
                    let mut sha = a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).unwrap_or("").to_string();
                    if sha.is_empty() {
                        let side = format!("{}.sha256", a["name"].as_str().unwrap_or(""));
                        if let Some(s) = rel["assets"].as_array().and_then(|x| x.iter().find(|y| y["name"].as_str() == Some(&side))) {
                            sha = s["browser_download_url"].as_str().map(read_sha_file).unwrap_or_default();
                        }
                    }
                    v["sha256"] = json!(sha.to_lowercase());
                }
                None => {
                    v["url"] = Value::Null;
                    if newer(&tag) {
                        v["err"] = json!(format!("Bản {tag} chưa có gói cho Windows."));
                    }
                }
            }
        }
        Err(e) => v["err"] = json!(e),
    }
    save(&v);
    Ok(status_json(&v))
}

fn read_sha_file(url: &str) -> String {
    if !url.starts_with(&dl_prefix()) {
        return String::new();
    }
    let out = crate::util::command(&curl_path()).args(["-sSL", "--max-time", "30", "-A", "PewPewTracker", url]).stdin(Stdio::null()).output();
    out.ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().next().unwrap_or("").to_string())
        .filter(|s| s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit()))
        .unwrap_or_default()
}

fn set(f: impl FnOnce(&mut St)) {
    let mut g = ST.lock().unwrap();
    f(g.get_or_insert_with(St::default));
}
fn fail(e: String) {
    log(&format!("update: {e}"));
    set(|s| {
        s.state = "error".into();
        s.err = e;
    });
}

/// Bắt đầu cài bản mới (bạn đã bấm đồng ý trong app).
pub fn install() -> Result<Value, String> {
    let v = load();
    let latest = v["latest"].as_str().unwrap_or("").to_string();
    if !newer(&latest) {
        return Err("Không có bản nào mới hơn bản đang dùng.".into());
    }
    let url = v["url"].as_str().unwrap_or("").to_string();
    if !url.starts_with(&dl_prefix()) || url.contains("..") {
        return Err("Link tải bản mới không đúng chỗ, app không tải.".into());
    }
    let sha = v["sha256"].as_str().unwrap_or("").to_string();
    if sha.len() != 64 {
        return Err("GitHub không ghi mã SHA-256 cho gói này, app không cài để tránh tệp hỏng.".into());
    }
    {
        let mut g = ST.lock().unwrap();
        let s = g.get_or_insert_with(St::default);
        if matches!(s.state.as_str(), "downloading" | "installing" | "restarting") {
            return Err("Đang cập nhật rồi.".into());
        }
        *s = St { state: "downloading".into(), done: 0, total: v["size"].as_u64().unwrap_or(0), err: String::new() };
    }
    std::thread::spawn(move || {
        if let Err(e) = run_install(&url, &sha) {
            fail(e);
        }
    });
    Ok(status_json(&v))
}

fn sha256_file(p: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn run_install(url: &str, sha: &str) -> Result<(), String> {
    let dir = data_dir().join("update");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được thư mục tạm: {e}"))?;
    let zip = dir.join("goi.zip");
    // tải (curl tự theo chuyển hướng của GitHub); đếm tiến độ bằng kích thước tệp
    let mut child = crate::util::command(&curl_path())
        .args(["-sSL", "--fail", "--retry", "3", "--max-time", "1800", "-A", "PewPewTracker", "-o"])
        .arg(&zip)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "Không chạy được curl.".to_string())?;
    loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            if !st.success() {
                let mut e = String::new();
                if let Some(mut s) = child.stderr.take() {
                    let _ = s.read_to_string(&mut e);
                }
                return Err(format!("Tải gói lỗi: {}", e.trim().chars().take(160).collect::<String>()));
            }
            break;
        }
        let n = std::fs::metadata(&zip).map(|m| m.len()).unwrap_or(0);
        set(|s| s.done = n);
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    set(|s| {
        s.state = "installing".into();
        s.done = s.total.max(s.done);
    });
    let got = sha256_file(&zip)?;
    if got != sha {
        return Err("Gói tải về không khớp mã SHA-256 (tệp hỏng hoặc bị đổi). Bản cũ giữ nguyên.".into());
    }
    let new = dir.join("moi");
    std::fs::create_dir_all(&new).map_err(|e| e.to_string())?;
    extract(&zip, &new)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_name = exe.file_name().ok_or("exe")?.to_os_string();
    let src = find_root(&new, &exe_name, 0).ok_or("Gói không có tệp chạy của app.")?;
    let dst = crate::config().exe_dir.clone();
    replace_all(&src, &dst)?;
    let _ = std::fs::remove_dir_all(&dir);
    log("update: installed, restarting");
    set(|s| s.state = "restarting".into());
    if std::env::var_os("PPT_UPDATE_NO_RESTART").is_some() {
        return Ok(());
    }
    std::thread::sleep(std::time::Duration::from_millis(1500)); // để giao diện kịp hiện "đang mở lại"
    let _ = std::process::Command::new(dst.join(&exe_name)).current_dir(&dst).spawn();
    crate::shutdown();
    std::process::exit(0);
}

fn extract(zip: &Path, to: &Path) -> Result<(), String> {
    // Windows 10 bản 1803 trở lên có sẵn tar.exe (giải nén được .zip)
    let out = if cfg!(windows) {
        let tar = std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32").join("tar.exe")).unwrap_or_else(|| "tar.exe".into());
        crate::util::command(&tar).arg("-xf").arg(zip).arg("-C").arg(to).stdin(Stdio::null()).output()
    } else {
        crate::util::command(Path::new("unzip")).arg("-q").arg("-o").arg(zip).arg("-d").arg(to).stdin(Stdio::null()).output()
    };
    match out {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(format!("Giải nén lỗi: {}", String::from_utf8_lossy(&o.stderr).trim().chars().take(160).collect::<String>())),
        Err(_) => Err("Không chạy được trình giải nén của Windows (tar.exe).".into()),
    }
}

fn find_root(dir: &Path, exe: &std::ffi::OsStr, depth: usize) -> Option<PathBuf> {
    if dir.join(exe).is_file() {
        return Some(dir.to_path_buf());
    }
    if depth >= 2 {
        return None;
    }
    std::fs::read_dir(dir).ok()?.flatten().filter(|e| e.path().is_dir()).find_map(|e| find_root(&e.path(), exe, depth + 1))
}

fn files(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                files(&p, base, out);
            } else if let Ok(r) = p.strip_prefix(base) {
                out.push(r.to_path_buf());
            }
        }
    }
}

fn old_of(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_os_string();
    s.push(".old");
    PathBuf::from(s)
}

/// Thay từng tệp: tệp cũ đổi tên thành .old (Windows cho đổi tên cả exe đang chạy), chép tệp mới vào.
/// Lỗi giữa chừng thì trả lại các tệp cũ.
fn replace_all(src: &Path, dst: &Path) -> Result<(), String> {
    let mut list = Vec::new();
    files(src, src, &mut list);
    let mut done: Vec<(PathBuf, bool)> = Vec::new();
    let undo = |done: &Vec<(PathBuf, bool)>| {
        for (t, had) in done.iter().rev() {
            let _ = std::fs::remove_file(t);
            if *had {
                let _ = std::fs::rename(old_of(t), t);
            }
        }
    };
    for rel in &list {
        let s = src.join(rel);
        let t = dst.join(rel);
        if let Some(parent) = t.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                undo(&done);
                return Err(format!("Không ghi được vào thư mục app ({e}). Hãy để app ở thư mục bạn có quyền ghi, ví dụ trong Documents."));
            }
        }
        let had = t.exists();
        if had {
            let o = old_of(&t);
            let _ = std::fs::remove_file(&o);
            if let Err(e) = std::fs::rename(&t, &o) {
                undo(&done);
                return Err(format!("Không thay được {} ({e}). Đóng các cửa sổ khác của app rồi thử lại.", rel.display()));
            }
        }
        if let Err(e) = std::fs::copy(&s, &t) {
            if had {
                let _ = std::fs::rename(old_of(&t), &t);
            }
            undo(&done);
            return Err(format!("Không chép được {} ({e}).", rel.display()));
        }
        done.push((t, had));
    }
    Ok(())
}

/// Lúc mở app: xoá các tệp .old còn lại từ lần cập nhật trước (không đụng tệp nào khác).
pub fn cleanup_old() {
    let dir = crate::config().exe_dir.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        for d in [dir.clone(), dir.join("yt-dlp")] {
            if let Ok(rd) = std::fs::read_dir(&d) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_file() && p.extension().map(|x| x == "old").unwrap_or(false) {
                        let _ = std::fs::remove_file(&p);
                    }
                }
            }
        }
    });
}
