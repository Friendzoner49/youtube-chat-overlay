//! Tab Timeline & tiêu đề: đọc thư mục cài skill timeline-tieude-pewpew (thư mục có scripts\, vao\, lam\,
//! cau-hinh.json, MO-CLAUDE.bat) và thư mục production\timeline-tieu-de trong secondbrain, để hiện tình trạng
//! từng video. App chỉ đọc các tệp đó; việc duy nhất app ghi là chép file .srt bạn chọn vào vao\<mã>.srt.
//! Mở Claude Code: một cửa sổ lệnh riêng trong thư mục cài, đã gõ sẵn yêu cầu cho video.

use crate::store;
use crate::ytdl::valid_id;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_TEXT: u64 = 200 * 1024;

fn root() -> Result<PathBuf, String> {
    let s = store::get();
    let d = s["settings"]["ttDir"].as_str().unwrap_or("").trim().to_string();
    if d.is_empty() {
        return Err("Chưa chọn thư mục cài skill timeline.".into());
    }
    let p = PathBuf::from(&d);
    if !p.join("scripts").join("lay-transcript.mjs").is_file() {
        return Err("Thư mục này không phải thư mục cài skill timeline (không thấy scripts\\lay-transcript.mjs).".into());
    }
    Ok(p)
}

fn read_json(p: &Path) -> Value {
    fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or(Value::Null)
}

fn read_text(p: &Path) -> Option<String> {
    let m = fs::metadata(p).ok()?;
    if !m.is_file() || m.len() > MAX_TEXT {
        return None;
    }
    fs::read_to_string(p).ok().map(|t| t.trim_start_matches('\u{feff}').to_string())
}

fn secondbrain(root: &Path) -> Option<PathBuf> {
    let c = read_json(&root.join("cau-hinh.json"));
    c["secondbrain"].as_str().map(PathBuf::from)
}

fn prod_dir(root: &Path) -> Option<PathBuf> {
    secondbrain(root).map(|s| s.join("production").join("timeline-tieu-de"))
}

/// Tìm Claude Code trên máy: trong PATH, hoặc chỗ trình cài chính thức đặt (%USERPROFILE%\.local\bin).
pub fn find_claude() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd", "claude.bat"] } else { &["claude"] };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    for v in ["USERPROFILE", "HOME"] {
        if let Some(h) = std::env::var_os(v) {
            dirs.push(PathBuf::from(&h).join(".local").join("bin"));
        }
    }
    if let Some(a) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(a).join("npm"));
    }
    for d in dirs {
        for n in names {
            let f = d.join(n);
            if f.is_file() {
                return Some(f);
            }
        }
    }
    None
}

/// Mã video từ link hoặc mã.
pub fn video_id(s: &str) -> Option<String> {
    let s = s.trim();
    if valid_id(s) {
        return Some(s.to_string());
    }
    for k in ["v=", "youtu.be/", "/shorts/", "/live/", "/embed/"] {
        if let Some(i) = s.find(k) {
            let id: String = s[i + k.len()..].chars().take(11).collect();
            if valid_id(&id) {
                return Some(id);
            }
        }
    }
    None
}

pub fn status() -> Result<Value, String> {
    let s = store::get();
    let dir = s["settings"]["ttDir"].as_str().unwrap_or("").to_string();
    let claude = find_claude().map(|p| p.to_string_lossy().to_string());
    let r = match root() {
        Ok(r) => r,
        Err(e) => return Ok(json!({ "ok": false, "dir": dir, "err": e, "claude": claude })),
    };
    let sb = secondbrain(&r);
    let sb_ok = sb.as_ref().map(|p| p.join("production").is_dir()).unwrap_or(false);
    let mut vids: Map<String, Value> = Map::new();
    fn ent<'a>(vids: &'a mut Map<String, Value>, id: &str) -> &'a mut Value {
        vids.entry(id.to_string()).or_insert_with(|| json!({ "id": id }))
    }
    // lam\<mã>: đang làm hoặc có bản nháp
    if let Ok(rd) = fs::read_dir(r.join("lam")) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !valid_id(&name) || !e.path().is_dir() {
                continue;
            }
            let p = e.path();
            let info = read_json(&p.join("info.json"));
            let v = read_json(&p.join("video.json"));
            let modified = fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
            let x = ent(&mut vids, &name);
            x["work"] = json!(true);
            x["title"] = info["tieuDe"].clone();
            x["draft"] = json!(p.join("ban-nhap.md").is_file());
            x["transcript"] = json!(p.join("transcript.txt").is_file());
            x["updated"] = v["capNhat"].clone();
            x["mtime"] = json!(modified);
        }
    }
    // vao\<mã>.srt
    if let Ok(rd) = fs::read_dir(r.join("vao")) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let low = name.to_ascii_lowercase();
            if let Some(id) = low.strip_suffix(".srt").or_else(|| low.strip_suffix(".vtt")).map(|_| &name[..name.len() - 4]) {
                if valid_id(id) {
                    ent(&mut vids, id)["srt"] = json!(name);
                }
            }
        }
    }
    // secondbrain\production\timeline-tieu-de\<ngày>-<mã>: đã lưu bản chốt
    if let Some(pd) = prod_dir(&r) {
        if let Ok(rd) = fs::read_dir(&pd) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.len() == 22 && e.path().is_dir() {
                    let (d, id) = (&name[..10], &name[11..]);
                    if valid_id(id) && d.chars().all(|c| c.is_ascii_digit() || c == '-') {
                        let x = ent(&mut vids, id);
                        if x["saved"].as_str().map(|o| o < d).unwrap_or(true) {
                            x["saved"] = json!(d);
                        }
                    }
                }
            }
        }
    }
    Ok(json!({
        "ok": true, "dir": r.to_string_lossy(), "secondbrain": sb.map(|p| p.to_string_lossy().to_string()), "sbOk": sb_ok,
        "claude": claude, "videos": Value::Array(vids.into_iter().map(|(_, v)| v).collect()),
    }))
}

/// Đọc kết quả của một video: bản chốt trong secondbrain (nếu có) và bản nháp trong lam\<mã>.
pub fn read(b: &Value) -> Result<Value, String> {
    let r = root()?;
    let id = video_id(b["id"].as_str().unwrap_or("")).ok_or("Mã video không hợp lệ.")?;
    let w = r.join("lam").join(&id);
    let mut saved = Value::Null;
    if let Some(pd) = prod_dir(&r) {
        let mut best: Option<String> = None;
        if let Ok(rd) = fs::read_dir(&pd) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n.len() == 22 && n.ends_with(&id) && best.as_ref().map(|b| &n > b).unwrap_or(true) {
                    best = Some(n);
                }
            }
        }
        if let Some(n) = best {
            let p = pd.join(&n);
            saved = json!({ "date": &n[..10], "path": p.to_string_lossy(), "title": read_text(&p.join("tieu-de.txt")), "timeline": read_text(&p.join("timeline.txt")) });
        }
    }
    let info = read_json(&w.join("info.json"));
    Ok(json!({
        "id": id, "title": info["tieuDe"], "work": w.to_string_lossy(), "saved": saved,
        "draft": { "md": read_text(&w.join("ban-nhap.md")), "timeline": read_text(&w.join("timeline.txt")), "titles": read_text(&w.join("tieu-de.txt")) },
    }))
}

/// Chép file .srt (hoặc .vtt) bạn chọn vào vao\<mã>.srt để skill tự dùng.
pub fn srt(b: &Value) -> Result<Value, String> {
    let r = root()?;
    let id = video_id(b["id"].as_str().unwrap_or("")).ok_or("Nhập link hoặc mã video trước.")?;
    let src = PathBuf::from(b["src"].as_str().unwrap_or(""));
    let ext = src.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if ext != "srt" && ext != "vtt" {
        return Err("Chỉ nhận file .srt hoặc .vtt.".into());
    }
    let m = fs::metadata(&src).map_err(|_| "Không đọc được file đã chọn.".to_string())?;
    if !m.is_file() || m.len() > 20 * 1024 * 1024 {
        return Err("File phụ đề không hợp lệ hoặc quá lớn.".into());
    }
    let vao = r.join("vao");
    fs::create_dir_all(&vao).map_err(|e| e.to_string())?;
    let dst = vao.join(format!("{id}.{ext}"));
    // bỏ bản đuôi kia nếu có, để skill không dùng nhầm file cũ: đổi tên thành .cu, không xoá
    let other = vao.join(format!("{id}.{}", if ext == "srt" { "vtt" } else { "srt" }));
    // tên dự phòng chưa ai dùng, để không ghi đè bản cũ hơn
    fn keep(p: &Path) -> Result<(), String> {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        for i in 1..1000 {
            let to = p.with_file_name(if i == 1 { format!("{name}.cu") } else { format!("{name}.cu{i}") });
            if !to.exists() {
                return fs::rename(p, &to).map_err(|e| format!("Không đổi tên được file cũ: {e}"));
            }
        }
        Err("Quá nhiều bản cũ trong thư mục vao.".into())
    }
    if other.is_file() {
        keep(&other)?;
    }
    let replaced = dst.is_file();
    if replaced {
        keep(&dst)?;
    }
    fs::copy(&src, &dst).map_err(|e| format!("Không chép được file: {e}"))?;
    Ok(json!({ "ok": true, "path": dst.to_string_lossy(), "replaced": replaced }))
}

/// Lệnh gõ sẵn cho Claude Code (chỉ chữ không dấu để cửa sổ lệnh nào cũng hiểu đúng).
pub fn prompt(id: Option<&str>) -> Option<String> {
    id.map(|id| format!("Dung skill timeline-tieude-pewpew: lam timeline, noi dung chinh va tieu de cho video https://www.youtube.com/watch?v={id}"))
}

pub fn open(b: &Value) -> Result<Value, String> {
    let r = root()?;
    let raw = b["id"].as_str().unwrap_or("").trim();
    let id = if raw.is_empty() { None } else { Some(video_id(raw).ok_or("Link hoặc mã video không hợp lệ.")?) };
    let claude = find_claude().ok_or("Chưa thấy Claude Code trên máy. Xem mục 23 trong HUONG-DAN để cài.")?;
    let p = prompt(id.as_deref());
    launch(&r, &claude, p.as_deref(), id.as_deref().unwrap_or(""))?;
    Ok(json!({ "ok": true, "dir": r.to_string_lossy(), "claude": claude.to_string_lossy(), "prompt": p }))
}

#[cfg(windows)]
fn launch(dir: &Path, claude: &Path, prompt: Option<&str>, id: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let cl = claude.to_string_lossy();
    if cl.contains('"') || prompt.map(|p| p.contains('"')).unwrap_or(false) {
        return Err("Đường dẫn không hợp lệ.".into());
    }
    // mở một cửa sổ lệnh mới (CREATE_NEW_CONSOLE) trong thư mục cài; cmd /k giữ cửa sổ khi Claude Code thoát
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let title = if id.is_empty() { "Claude Code PewPew".to_string() } else { format!("Claude Code {id}") };
    let inner = match prompt {
        Some(p) => format!("\"{cl}\" \"{p}\""),
        None => format!("\"{cl}\""),
    };
    std::process::Command::new("cmd")
        .current_dir(dir)
        .creation_flags(CREATE_NEW_CONSOLE)
        .raw_arg(format!("/k \"title {title} & chcp 65001 >nul & {inner}\""))
        .spawn()
        .map_err(|e| format!("Không mở được cửa sổ lệnh: {e}"))?;
    Ok(())
}

#[cfg(not(windows))]
fn launch(dir: &Path, claude: &Path, prompt: Option<&str>, _id: &str) -> Result<(), String> {
    // chỉ để thử trên máy không phải Windows: ghi lại lệnh, không chạy
    crate::util::log(&format!("tt launch dir={} claude={} prompt={:?}", dir.display(), claude.display(), prompt));
    Ok(())
}
