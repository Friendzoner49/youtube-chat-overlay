//! App tự cập nhật từ GitHub Releases, và cập nhật yt-dlp. Tệp nào cũng đối chiếu SHA-256 trước khi dùng.
//! Self-update from GitHub Releases, plus yt-dlp updates; every file is checked against its SHA-256 first.
use crate::{http, proc::Ctl, util::*, ytdlp::{self, vkey}};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{io::{Read, Write}, path::{Path, PathBuf}};

const REPO: &str = "Friendzoner49/youtube-chat-overlay";
const ASSET: &str = if cfg!(windows) { "ChatOverlay-windows.zip" } else { "ChatOverlay-macos.zip" };
#[derive(Clone, Debug, Default)]
pub struct Rel { pub tag: String, pub page: String, pub notes: String, url: String, size: u64, sha: String }
impl Rel { pub fn can_install(&self) -> bool { cfg!(windows) && !self.url.is_empty() && !self.sha.is_empty() && writable(&app_dir()) } }

fn api() -> String { std::env::var("CHAT_OVERLAY_TEST_GH").unwrap_or("https://api.github.com".into()) }
fn json(path: &str) -> Result<Value, String> { serde_json::from_slice(&http::get_bytes(&format!("{}{path}", api()), 30)?).map_err(|e| e.to_string()) }
pub fn latest() -> Result<Rel, String> {
    let own = |v: &Value| { let t = v["tag_name"].as_str().unwrap_or(""); t.starts_with('v') && t[1..].starts_with(|c: char| c.is_ascii_digit()) && v["draft"] != true && v["prerelease"] != true };
    let mut d = json(&format!("/repos/{REPO}/releases/latest"))?;
    if !own(&d) { d = json(&format!("/repos/{REPO}/releases?per_page=30"))?.as_array().into_iter().flatten().filter(|v| own(v)).max_by_key(|v| vkey(v["tag_name"].as_str().unwrap_or(""))).cloned().unwrap_or_default(); }
    let s = |k: &str| d[k].as_str().unwrap_or("").to_string();
    let a = d["assets"].as_array().into_iter().flatten().find(|a| a["name"] == ASSET).cloned().unwrap_or_default();
    let notes: Vec<String> = s("body").lines().map(|l| l.replace(['*', '`', '#', '>'], "").trim().to_string()).filter(|l| !l.is_empty() && !l.to_lowercase().starts_with("full changelog")).collect();
    Ok(Rel { tag: s("tag_name"), page: s("html_url"), notes: notes.join("\n").chars().take(600).collect(), url: a["browser_download_url"].as_str().unwrap_or("").into(), size: a["size"].as_u64().unwrap_or(0),
        sha: a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).unwrap_or("").to_lowercase() })
}
pub fn newer(tag: &str) -> bool { !tag.is_empty() && vkey(tag) > vkey(&std::env::var("CHAT_OVERLAY_PRETEND_VERSION").unwrap_or(VERSION.into())) }

/// Tải tệp lớn, rớt mạng thì tải tiếp chỗ dở. Trả về SHA-256.
fn fetch(url: &str, dst: &Path, size: u64, ctl: &Ctl, prog: &dyn Fn(f64)) -> Result<String, String> {
    let a = http::files();
    let mut f = std::fs::File::create(dst).map_err(|e| e.to_string())?;
    let (mut h, mut got, mut fails) = (Sha256::new(), 0u64, 0u64);
    loop {
        let before = got;
        let r = (|| -> Result<bool, String> {
            let mut q = a.get(url).header("User-Agent", "ChatOverlay");
            if got > 0 { q = q.header("Range", format!("bytes={got}-")); }
            let mut r = q.call().map_err(|e| e.to_string())?;
            if !r.status().is_success() { return Err(format!("HTTP {}", r.status().as_u16())); }
            if got > 0 && r.status().as_u16() != 206 { h = Sha256::new(); got = 0; f = std::fs::File::create(dst).map_err(|e| e.to_string())?; }
            let mut rd = r.body_mut().as_reader();
            let mut b = vec![0; 1 << 18];
            loop {
                if ctl.stop() { return Err("stop".into()); }
                let n = rd.read(&mut b).map_err(|e| e.to_string())?;
                if n == 0 { break; }
                f.write_all(&b[..n]).map_err(|e| e.to_string())?;
                h.update(&b[..n]);
                got += n as u64;
                if size > 0 { prog(got as f64 / size as f64); }
            }
            Ok(size == 0 || got >= size)
        })();
        match r {
            Ok(true) => return Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect()),
            _ if ctl.stop() => return Err("stop".into()),
            r => { fails = if got > before { 1 } else { fails + 1 }; if fails >= 6 { return Err(r.err().unwrap_or_else(|| format!("{got}/{size}"))); } ctl.sleep(3000 * fails); }
        }
    }
}
fn unzip(z: &Path, to: &Path) -> Result<(), String> { // extract() bỏ qua đường dẫn thoát ra ngoài thư mục đích
    zip::ZipArchive::new(std::fs::File::open(z).map_err(|e| e.to_string())?).and_then(|mut z| z.extract(to)).map_err(|e| e.to_string())
}
fn bad() -> String { t!("Tệp tải về không đúng mã kiểm tra nên không cài. Hãy thử lại sau.", "The downloaded file failed its checksum, so it was not installed. Try again later.") }
fn upd() -> PathBuf { app_dir().join("_update") }

/// Tải, kiểm tra rồi thay các tệp của app. Windows cho đổi tên tệp .exe đang chạy nên không cần chương trình phụ;
/// lỗi giữa chừng thì trả lại bản cũ. settings.json, work, fonts… không nằm trong bản mới nên giữ nguyên.
pub fn install(r: &Rel, ctl: &Ctl, prog: &dyn Fn(f64)) -> Result<(), String> {
    let d = upd();
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let z = d.join(ASSET);
    log(t!("Đang tải bản {} ({})…", "Downloading version {} ({})…"; r.tag, size(r.size as f64)));
    if fetch(&r.url, &z, r.size, ctl, prog)? != r.sha { let _ = std::fs::remove_dir_all(&d); return Err(bad()); }
    let new = d.join("new");
    unzip(&z, &new)?;
    let _ = std::fs::remove_file(&z);
    let src = [new.join("ChatOverlay"), new].into_iter().find(|p| p.join("ChatOverlay.exe").is_file() && p.join("_internal").is_dir()).ok_or_else(bad)?;
    swap(&src, &app_dir(), &d.join("cu"))
}
fn swap(src: &Path, dst: &Path, old: &Path) -> Result<(), String> {
    std::fs::create_dir_all(old).map_err(|e| e.to_string())?;
    let mv = |a: &Path, b: &Path| { let mut r = Ok(()); for _ in 0..20 { r = std::fs::rename(a, b); if r.is_ok() { break; } std::thread::sleep(std::time::Duration::from_millis(250)); } r.map_err(|e| format!("{}: {e}", b.display())) };
    let mut done: Vec<(PathBuf, PathBuf, bool)> = vec![];
    let r = (|| {
        for e in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
            let n = e.file_name();
            if ["settings.json", "desktop.ini", "_update"].iter().any(|k| n.eq_ignore_ascii_case(k)) { continue; }
            let (t, b) = (dst.join(&n), old.join(&n));
            let had = t.exists();
            if had { mv(&t, &b)?; }
            done.push((t.clone(), b, had));
            mv(&e.path(), &t)?;
        }
        Ok(())
    })();
    if r.is_err() { for (t, b, had) in done.iter().rev() { if t.exists() { let _ = if t.is_dir() { std::fs::remove_dir_all(t) } else { std::fs::remove_file(t) }; } if *had { let _ = mv(b, t); } } }
    r
}
/// mở bản mới rồi app này tự đóng
pub fn restart() { let _ = std::process::Command::new(app_dir().join("ChatOverlay.exe")).arg("--restarted").current_dir(app_dir()).spawn(); }
/// dọn bản cũ còn lại sau khi cập nhật (tệp .exe cũ có thể còn đang được Chrome dùng: để lần sau)
pub fn sweep() { let d = upd(); if d.is_dir() { let _ = std::fs::remove_dir_all(d); } }

// ---------------------------------------------------------------- yt-dlp
pub fn ytdlp_latest() -> Result<String, String> { json("/repos/yt-dlp/yt-dlp/releases/latest")?["tag_name"].as_str().map(String::from).ok_or_else(|| "tag_name".into()) }
pub fn ytdlp_install(tag: &str, ctl: &Ctl, prog: &dyn Fn(f64)) -> Result<(), String> {
    if tag.is_empty() || !tag.chars().all(|c| c.is_ascii_digit() || c == '.') { return Err("tag".into()); }
    let name = if cfg!(windows) { "yt-dlp_win.zip" } else if cfg!(target_os = "macos") { "yt-dlp_macos.zip" } else { "yt-dlp_linux.zip" };
    let base = format!("{}/yt-dlp/yt-dlp/releases/download/{tag}/", std::env::var("CHAT_OVERLAY_TEST_GH").unwrap_or("https://github.com".into()));
    let sums = String::from_utf8_lossy(&http::get_bytes(&format!("{base}SHA2-256SUMS"), 30)?).into_owned();
    let want = sums.lines().find_map(|l| { let mut p = l.split_whitespace(); let h = p.next()?; (p.next()?.trim_start_matches('*') == name).then(|| h.to_lowercase()) }).ok_or_else(bad)?;
    let d = ytdlp::update_dir();
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let (z, t) = (d.join("tai.zip"), d.join("tai"));
    let r = (|| {
        if fetch(&format!("{base}{name}"), &z, 0, ctl, prog)? != want { return Err(bad()); }
        let _ = std::fs::remove_dir_all(&t);
        unzip(&z, &t)?;
        let to = d.join(tag);
        let _ = std::fs::remove_dir_all(&to);
        std::fs::rename(&t, &to).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_file(&z);
    let _ = std::fs::remove_dir_all(&t);
    r?;
    for e in std::fs::read_dir(&d).into_iter().flatten().flatten() { let n = e.file_name().to_string_lossy().into_owned(); if n != tag && e.path().is_dir() && n.starts_with("20") { let _ = std::fs::remove_dir_all(e.path()); } }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thay_tep_va_tra_lai() {
        let d = std::env::temp_dir().join(format!("co-upd-{}", std::process::id()));
        let (s, t, o) = (d.join("new"), d.join("app"), d.join("cu"));
        for p in [s.join("_internal"), t.join("_internal"), t.join("work")] { std::fs::create_dir_all(p).unwrap(); }
        for (p, v) in [(s.join("a.exe"), "2"), (s.join("_internal/x"), "2"), (s.join("settings.json"), "2"), (t.join("a.exe"), "1"), (t.join("_internal/x"), "1"), (t.join("_internal/cu"), "1"), (t.join("settings.json"), "1")] { std::fs::write(p, v).unwrap(); }
        let rd = |p: &str| std::fs::read_to_string(t.join(p)).unwrap_or_default();
        swap(&s, &t, &o).unwrap();
        assert_eq!((rd("a.exe"), rd("_internal/x"), rd("_internal/cu"), rd("settings.json")), ("2".into(), "2".into(), "".into(), "1".into()));
        assert!(t.join("work").is_dir());
        assert!(swap(&d.join("khong-co"), &t, &o).is_err());
        assert_eq!(rd("a.exe"), "2");
        let _ = std::fs::remove_dir_all(d);
    }
}
