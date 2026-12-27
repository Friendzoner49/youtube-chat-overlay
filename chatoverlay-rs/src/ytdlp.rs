//! Gọi yt-dlp (chương trình kèm theo). Đọc định dạng, tải live chat và các luồng m3u8.
use crate::cookies::{self, Temp};
use crate::proc::{self, Ctl};
use crate::settings as st;
use crate::util::*;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub fn update_dir() -> PathBuf { st::path().parent().map(|p| p.to_path_buf()).unwrap_or_else(app_dir).join("yt-dlp-update") }
pub fn vkey(v: &str) -> Vec<u32> { v.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect() }
const EXE: &str = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
/// Bản đã cập nhật trong yt-dlp-update/<phiên bản>/, rồi bản kèm app, rồi bản cài trên máy.
pub fn find() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("CHAT_OVERLAY_YTDLP") { return Some(p.into()); }
    let mut l: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir(update_dir()).into_iter().flatten().flatten().filter_map(|e| { let p = e.path().join(EXE); p.is_file().then(|| (vkey(&e.file_name().to_string_lossy()), p)) }).collect();
    l.sort();
    let b = app_dir().join("_internal").join("yt-dlp").join(EXE);
    l.pop().map(|x| x.1).or_else(|| b.is_file().then_some(b)).or_else(|| find_tool("yt-dlp"))
}
pub fn version() -> Option<String> { let o = proc::command(&find()?).arg("--version").output().ok()?; let s = String::from_utf8_lossy(&o.stdout).trim().to_string(); (!s.is_empty()).then_some(s) }

fn plugin_dir() -> PathBuf {
    let d = data_dir().join("yt-dlp-plugins");
    let f = d.join("chatoverlay").join("yt_dlp_plugins").join("extractor");
    let p = f.join("chatoverlay_retry.py");
    let want = include_str!("../plugin/chatoverlay_retry.py");
    if std::fs::read_to_string(&p).map(|s| s != want).unwrap_or(true) { let _ = std::fs::create_dir_all(&f); let _ = std::fs::write(&p, want); }
    d
}
fn base() -> Result<std::process::Command, String> {
    let exe = find().ok_or_else(|| t!("Không tìm thấy yt-dlp. Hãy giải nén TOÀN BỘ file zip và giữ thư mục _internal cạnh ChatOverlay.exe.", "yt-dlp not found. Extract the WHOLE zip and keep the _internal folder next to ChatOverlay.exe."))?;
    let mut c = proc::command(&exe);
    c.env("PYTHONIOENCODING", "utf-8").env("PYTHONUTF8", "1").args(["--ignore-config", "--no-playlist", "--no-colors", "--encoding", "utf-8", "--retries", "10", "--fragment-retries", "10", "--extractor-retries", "5", "--socket-timeout", "30", "--retry-sleep", "http:exp=1:30", "--retry-sleep", "fragment:exp=1:30", "--retry-sleep", "extractor:exp=1:30", "--cache-dir"]).arg(st::work().join("yt-dlp-cache")).arg("--plugin-dirs").arg(plugin_dir());
    if let Some(f) = find_tool("ffmpeg").and_then(|p| p.parent().map(|p| p.to_path_buf())) { c.arg("--ffmpeg-location").arg(f); }
    let js: Vec<(&str, PathBuf)> = ["deno", "node", "bun"].iter().filter_map(|n| find_tool(n).map(|p| (*n, p))).collect();
    for (n, p) in &js { c.arg("--js-runtimes").arg(format!("{n}:{}", p.display())); }
    if !js.is_empty() { c.args(["--remote-components", "ejs:github"]); }
    Ok(c)
}
pub fn has_js() -> bool { ["deno", "node", "bun"].iter().any(|n| find_tool(n).is_some()) }

fn re(s: &str, r: &str) -> bool { regex::RegexBuilder::new(r).case_insensitive(true).build().map(|x| x.is_match(s)).unwrap_or(false) }
pub fn is_net(s: &str) -> bool { re(s, r"\bssl|\beof\b|timed? ?out|connection|reset by|refused|unreachable|getaddrinfo|resolve host|remote end closed|incomplete ?read|temporarily|network|tunnel") }
pub fn is_login(s: &str) -> bool { re(s, r"sign in to confirm|members-only|join this channel|private video") }
fn is_cookie(s: &str) -> bool { re(s, "cookie|dpapi|decrypt") }
/// dòng lỗi cuối cùng của yt-dlp, gọn lại
pub fn last_error(err: &str) -> String {
    let l = err.lines().rev().find(|l| l.starts_with("ERROR")).or_else(|| err.lines().rev().find(|l| !l.trim().is_empty())).unwrap_or("yt-dlp");
    l.trim_start_matches("ERROR:").replace("[download] Got error:", "").trim().chars().take(400).collect()
}
pub fn explain(e: &str) -> String {
    let short: String = e.chars().take(200).collect();
    let mut o = if is_net(e) { t!("Mất kết nối tới YouTube ({short}). Phần đã tải được giữ lại, bấm Thử lại để tải tiếp. Nếu dùng VPN, kiểm tra VPN trước.", "The connection to YouTube dropped ({short}). The part already downloaded is kept, press Retry to continue. If you use a VPN, check it first.") }
        else if is_login(e) { t!("Video này cần đăng nhập đúng tài khoản YouTube (riêng tư, giới hạn tuổi hoặc dành cho hội viên). Hãy mở trình duyệt có tiện ích ChatOverlay, đăng nhập rồi thử lại. ({short})", "This video needs the right YouTube account (private, age-restricted or members-only). Open the browser with the ChatOverlay extension, sign in and try again. ({short})") }
        else { t!("yt-dlp báo lỗi: {short}. Nếu YouTube vừa thay đổi, thử cập nhật yt-dlp.", "yt-dlp failed: {short}. If YouTube changed something, try updating yt-dlp.") };
    if !is_net(e) && !has_js() { o += &t!(" Máy chưa có Node.js hoặc Deno nên có thể thiếu định dạng: cài Node.js bản LTS từ nodejs.org.", " Node.js or Deno is not installed, so formats may be missing: install Node.js LTS from nodejs.org."); }
    o
}

static NO_CHROME: AtomicBool = AtomicBool::new(false);
/// Thử lần lượt: cookie mới từ tiện ích hoặc cookies.txt, đọc thẳng Chrome (chỉ khi không có cookie nào), không cookie.
/// Lỗi khác lỗi đọc cookie thì dừng luôn.
fn with_cookies<T>(ctl: &Ctl, mut f: impl FnMut(&mut std::process::Command) -> Result<proc::Out, String>, ok: impl Fn(&proc::Out) -> Option<T>) -> Result<(T, Option<usize>), String> {
    let jars = cookies::all();
    let n = jars.len();
    let mut last = String::new();
    let tries: Vec<Option<usize>> = (0..n).map(Some).chain((n == 0 && !NO_CHROME.load(Relaxed)).then_some(Some(usize::MAX))).chain([None]).collect();
    for t in &tries {
        let mut c = base()?;
        let tmp = match t { Some(usize::MAX) => { c.args(["--cookies-from-browser", "chrome"]); None } Some(i) => { let x = Temp::new(&jars[*i]); if let Some(x) = &x { c.arg("--cookies").arg(&x.0); } x } None => None };
        let o = f(&mut c)?;
        drop(tmp);
        if ctl.stop() { return Err("stop".into()); }
        if let Some(v) = ok(&o) { return Ok((v, *t)); }
        let e = last_error(&o.err);
        let from_chrome = *t == Some(usize::MAX);
        if from_chrome && is_cookie(&e) { NO_CHROME.store(true, Relaxed); last = e; continue; }
        // hồ sơ trình duyệt này không vào được video thì thử hồ sơ kế
        if matches!(t, Some(i) if i + 1 < n) && is_login(&e) { last = e; continue; }
        if t.is_none() && !last.is_empty() && is_login(&last) { return Err(last); }
        return Err(e);
    }
    Err(last)
}

/// Bộ cookie đã dùng được cho một video, để các bước sau dùng lại
pub type Used = Option<usize>;
/// yt-dlp -J: mọi thông tin của một video. name: khuôn tên tệp.
pub fn info(url: &str, name: &str, ctl: &Ctl) -> Result<(Value, Used), String> {
    with_cookies(ctl, |c| proc::run(c.args(["-J", "--ignore-no-formats-error", "-o", name, "--", url]), ctl, true, &|_| {}), |o| {
        let v: Value = serde_json::from_str(o.out.trim()).ok()?;
        if !v.is_object() { return None; }
        // lỗi "cần đăng nhập" bị cờ ignore-no-formats-error đổi thành cảnh báo: vẫn coi là lỗi
        if v["formats"].as_array().map(|f| f.is_empty()).unwrap_or(true) && o.err.lines().any(is_login) { return None; }
        Some(v)
    }).map_err(|e| e.replace("WARNING:", "").trim().to_string())
}
/// Tải live chat về dir với tên name (không đuôi). Trả về đường dẫn tệp .live_chat.json.
pub fn chat(url: &str, dir: &Path, stem: &str, ctl: &Ctl, bytes: &(dyn Fn(f64) + Sync)) -> Result<PathBuf, String> {
    let out = dir.join(format!("{stem}.live_chat.json"));
    let tmpl = dir.join(format!("{}.%(ext)s", stem.replace('%', "%%")));
    let part = dir.join(format!("{stem}.live_chat.json.part"));
    // yt-dlp không tải tiếp chat dở được: để lại tệp dở thì lần sau nó ghi nối vào và chat bị lặp
    let _ = std::fs::remove_file(&part);
    let r = with_cookies(ctl, |c| {
        c.args(["--skip-download", "--write-subs", "--sub-langs", "live_chat", "--ignore-no-formats-error", "--newline", "--progress", "-q", "--progress-template", "download:CHATP %(progress.downloaded_bytes)s", "-o"]).arg(&tmpl).args(["--", url]);
        proc::run(c, ctl, false, &|l| {
            if let Some(b) = l.strip_prefix("CHATP ").and_then(|x| x.trim().parse::<f64>().ok()) { bytes(b); }
            if let Some(r) = l.strip_prefix("CHATRETRY ") { let p: Vec<&str> = r.split(' ').collect(); if p.len() == 3 { log(t!("   ⚠ Mất kết nối khi tải đoạn chat #{}, thử lại lần {}/{}…", "   ⚠ Connection lost on chat part #{}, retry {}/{}…"; p[0], p[1], p[2])); } }
        })
    }, |o| (o.ok || out.is_file()).then_some(()));
    if ctl.stop() && !out.is_file() { let _ = std::fs::remove_file(&part); return Err("stop".into()); }
    if out.is_file() { return Ok(out); }
    let _ = std::fs::remove_file(&part);
    match r { Ok(_) => Err(t!("Video này không có live chat replay (chỉ có ở video đã từng livestream và còn bật chat replay).", "This video has no live chat replay (only past livestreams with chat replay enabled have one).")), Err(e) => Err(explain(&e)) }
}
/// Tải một định dạng m3u8/dash bằng chính yt-dlp, từ thông tin đã đọc (không hỏi YouTube lại).
pub fn stream(info_file: &Path, id: &str, dst: &Path, ctl: &Ctl, prog: &(dyn Fn(f64, f64) + Sync)) -> Result<(), String> {
    let mut c = base()?;
    c.arg("--load-info-json").arg(info_file).args(["-f", id, "-N", "16", "--continue", "--no-overwrites", "--newline", "--progress", "-q", "--fixup", "never", "--progress-template", "download:VP %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s", "-o"]).arg(dst.to_string_lossy().replace('%', "%%"));
    let o = proc::run(&mut c, ctl, false, &|l| if let Some(r) = l.strip_prefix("VP ") {
        let p: Vec<f64> = r.split(' ').map(|x| x.parse().unwrap_or(0.0)).collect();
        if p.len() == 3 { prog(p[0], if p[1] > 0.0 { p[1] } else { p[2] }); }
    })?;
    if ctl.stop() { return Err("stop".into()); }
    if o.ok && dst.is_file() { Ok(()) } else { Err(last_error(&o.err)) }
}
