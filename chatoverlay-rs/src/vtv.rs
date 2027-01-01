//! VTVGo: hỏi thẳng VTVGo danh sách luồng của một video (không cần trình duyệt), rồi tải HLS bằng N_m3u8DL-CLI.
//! Video mà VTVGo không trả luồng cho app thì dùng link .m3u8 tiện ích bắt được khi bạn bấm phát trong Chrome.
//! Luồng có khoá DRM thì không tải.
use crate::proc::{self, Ctl};
use crate::{cookies, ffmpeg, util::*};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{atomic::Ordering::Relaxed, Mutex};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";
const EXE: &str = "N_m3u8DL-CLI.exe";

#[derive(Clone, Debug, PartialEq)]
pub struct Stream { pub url: String, /// hls | dash…
    pub kind: String, pub drm: bool, /// bắt được trong trình duyệt
    pub caught: bool }
#[derive(Clone, Debug, Default)]
pub struct Info { pub id: String, pub title: String, pub dur: f64, pub live: bool, pub login: bool, pub streams: Vec<Stream>, /// câu VTVGo trả lời khi không đưa luồng
    pub why: String }

fn rx(s: &'static str, c: &'static std::sync::OnceLock<regex::Regex>) -> &'static regex::Regex { c.get_or_init(|| regex::Regex::new(s).unwrap()) }
pub fn valid(id: &str) -> bool { (2..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') }
/// Mã video trong link https://vtvgo.vn/watch/<mã>
pub fn id(s: &str) -> Option<String> {
    static R: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    rx(r"^(?i:(?:https?://)?(?:www\.)?vtvgo\.vn/watch/)([A-Za-z0-9_-]{2,64})/?(?:[?#].*)?$", &R).captures(s.trim()).map(|c| c[1].to_string())
}
pub fn ids(text: &str) -> Vec<String> {
    let mut o: Vec<String> = vec![];
    for w in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';') { if let Some(v) = id(w) { if !o.contains(&v) { o.push(v); } } }
    o
}
pub fn page(id: &str) -> String { format!("https://vtvgo.vn/watch/{id}") }
fn bare(u: &str) -> &str { u.split(['?', '#']).next().unwrap_or(u) }
/// tên luồng cho người dùng nhìn: "index.m3u8"
pub fn name(u: &str) -> &str { bare(u).rsplit('/').next().unwrap_or(u) }
pub fn host(u: &str) -> &str { u.strip_prefix("https://").and_then(|x| x.split('/').next()).unwrap_or("") }
/// Link từ bên ngoài đưa vào: chỉ nhận https tới một tệp .m3u8, không có ký tự lạ.
pub fn good(u: &str) -> bool {
    #[cfg(debug_assertions)] // bộ thử dùng máy chủ giả trên máy này
    if std::env::var_os("CHAT_OVERLAY_TEST_VTV").is_some() && u.starts_with("http://127.0.0.1:") { return true; }
    u.len() < 4000 && u.starts_with("https://") && host(u).contains('.') && !host(u).contains('@') && bare(u).to_ascii_lowercase().ends_with(".m3u8") && u.bytes().all(|b| b > 0x20 && b < 0x7f && !b"\"'<>\\^`{|}".contains(&b))
}
impl Stream { pub fn usable(&self) -> bool { !self.drm && self.kind == "hls" && good(&self.url) } }
/// Luồng nên tải: index.m3u8 trước, không có thì luồng tải được đầu tiên.
pub fn best(l: &[Stream]) -> Option<usize> { l.iter().position(|s| s.usable() && name(&s.url).eq_ignore_ascii_case("index.m3u8")).or_else(|| l.iter().position(Stream::usable)) }

fn api() -> String { std::env::var("CHAT_OVERLAY_TEST_VTV").unwrap_or("https://api.vtvdigital.org".into()) }
fn net(e: impl std::fmt::Display) -> String { t!("Không nối được tới VTVGo ({e}). Kiểm tra mạng hoặc VPN rồi bấm Thử lại.", "Could not reach VTVGo ({e}). Check the network or VPN, then press Retry.") }
fn call(path: &str, id: &str, body: Option<Value>) -> Result<(u16, Value), String> {
    let (a, u) = (crate::http::api(), format!("{}{path}", api()));
    let mut last = String::new();
    for n in 0..3u64 {
        if n > 0 { std::thread::sleep(std::time::Duration::from_secs(n * 2)); }
        let h = [("Accept", "application/json"), ("Origin", "https://vtvgo.vn"), ("Referer", &page(id))];
        let r = match &body {
            Some(b) => { let mut q = a.post(&u).header("Content-Type", "application/json"); for (k, v) in h { q = q.header(k, v); } q.send(b.to_string()) }
            None => { let mut q = a.get(&u); for (k, v) in h { q = q.header(k, v); } q.call() }
        };
        match r {
            Ok(mut r) => {
                let s = r.status().as_u16();
                if s >= 500 { last = format!("HTTP {s}"); continue; }
                let b = r.body_mut().with_config().limit(8 << 20).read_to_vec().map_err(net)?;
                return Ok((s, serde_json::from_slice(&b).unwrap_or(Value::Null)));
            }
            Err(e) => last = e.to_string(),
        }
    }
    Err(net(last))
}
/// Câu trả lời của hai lệnh hỏi VTVGo -> thông tin video. Mã phiên trong câu trả lời không được giữ lại hay ghi nhật ký.
fn read(id: &str, d: &Value, s: &Value) -> Info {
    let (d, e, s) = (&d["data"], &s["error"], &s["data"]);
    let text = |v: &Value| v.as_str().unwrap_or("").trim().to_string();
    let mut i = Info { id: id.into(), title: text(&d["title"]), dur: d["durationSecond"].as_f64().or(s["durationSecond"].as_f64()).unwrap_or(0.0), live: d["isLive"] == true || s["isLive"] == true, login: d["requireLogin"] == true, streams: vec![], why: text(&e["message"]) };
    if i.title.is_empty() { i.title = text(&s["channelName"]); }
    for m in s["sourceModes"].as_array().into_iter().flatten() {
        let drm = !matches!(m["drmInfo"]["drmType"].as_str(), None | Some("" | "none"));
        for u in m["sources"].as_array().into_iter().flatten().filter_map(|x| x["url"].as_str()) {
            if i.streams.iter().all(|x| x.url != u) { i.streams.push(Stream { url: u.into(), kind: text(&m["manifestType"]).to_lowercase(), drm, caught: false }); }
        }
    }
    i
}
/// Thêm các link tiện ích bắt được, bỏ link trùng với link VTVGo đã đưa.
pub fn join(l: &mut Vec<Stream>, urls: Vec<String>) {
    // video VTVGo đã ghi là có khoá thì link bắt được trong trình duyệt cũng có khoá
    let drm = l.iter().any(|x| x.drm);
    for u in urls { if good(&u) && l.iter().all(|x| bare(&x.url) != bare(&u)) { l.push(Stream { url: u, kind: "hls".into(), drm, caught: true }); } }
}
pub fn lookup(id: &str) -> Result<Info, String> {
    let (c, d) = call(&format!("/content/v21.0/get-detail-vod?id={id}"), id, None)?;
    if c == 404 { return Err(t!("VTVGo không có video này, hoặc đây là kênh đang phát trực tiếp. Hãy dán link của một video xem lại.", "VTVGo has no such video, or this is a live channel. Paste the link of a recorded video.")); }
    let (_, s) = call("/live-channel/v21.0/playback/source", id, Some(json!({"id": id, "isVOD": true, "platform": "web", "appVersion": "20270101"})))?;
    let mut i = read(id, &d, &s);
    join(&mut i.streams, cookies::captures(id));
    Ok(i)
}
/// Vì sao chưa tải được video này; None là tải được.
/// boxed: câu hiện trong hộp chọn luồng, nơi có nút bắt luồng; ngoài ra là câu lỗi của hàng đợi.
pub fn blocked(i: &Info, boxed: bool) -> Option<String> {
    if i.live { return Some(t!("Video này đang phát trực tiếp, hãy đợi có bản xem lại rồi tải.", "This is live right now, wait for the recording, then download.")); }
    if best(&i.streams).is_some() { return None; }
    if i.streams.iter().any(|s| s.drm) { return Some(t!("Video này có khoá bản quyền (DRM) nên app không tải được.", "This video is copy-protected (DRM), so the app cannot download it.")); }
    let w = if !i.why.is_empty() { format!(" ({})", i.why) } else if i.login { t!(" (video cần đăng nhập)", " (sign-in required)") } else { String::new() };
    if boxed { return Some(t!("VTVGo không đưa luồng phát cho app{w}. Bấm Bắt luồng trong trình duyệt, đăng nhập nếu cần rồi phát video vài giây.", "VTVGo gave the app no stream{w}. Press Catch in the browser, sign in if needed and play the video for a few seconds.")); }
    Some(t!("VTVGo không đưa luồng phát cho app{w}. Mở video trong Chrome có tiện ích ChatOverlay 1.4, đăng nhập nếu cần, bấm phát vài giây rồi bấm Thử lại.", "VTVGo gave the app no stream{w}. Open the video in Chrome with the ChatOverlay 1.4 extension, sign in if needed, play it for a few seconds, then press Retry."))
}

// ---------------------------------------------------------------- tải
pub fn tool() -> Result<PathBuf, String> {
    if !cfg!(windows) { return Err(t!("Tải VTVGo hiện chỉ có trên Windows.", "VTVGo downloads are only available on Windows for now.")); }
    std::env::var_os("CHAT_OVERLAY_NM3U8").map(PathBuf::from).into_iter().chain([app_dir().join("_internal").join("N_m3u8DL-CLI").join(EXE), app_dir().join(EXE)]).find(|p| p.is_file())
        .ok_or_else(|| t!("Không tìm thấy N_m3u8DL-CLI. Hãy giải nén TOÀN BỘ file zip và giữ thư mục _internal cạnh ChatOverlay.exe.", "N_m3u8DL-CLI not found. Extract the WHOLE zip and keep the _internal folder next to ChatOverlay.exe."))
}
fn tag(id: &str) -> String { format!(".co-vtv-{id}-") }
/// Thư mục tải dở, riêng cho từng luồng (bỏ phần ?… vì mỗi lần xin lại một khác).
pub fn temp(dir: &Path, id: &str, url: &str) -> PathBuf {
    use sha1::{Digest, Sha1};
    let h: String = Sha1::digest(bare(url).as_bytes()).iter().take(4).map(|b| format!("{b:02x}")).collect();
    dir.join(format!("{}{h}", tag(id)))
}
/// Xoá phần tải dở của một video, chỉ những thư mục do app đặt tên.
pub fn clean(dir: &Path, id: &str) {
    if !valid(id) { return; }
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.strip_prefix(&tag(id)).is_some_and(|h| h.len() == 8 && h.bytes().all(|b| b.is_ascii_hexdigit())) && e.file_type().map(|t| t.is_dir()).unwrap_or(false) { let _ = std::fs::remove_dir_all(e.path()); }
    }
}
#[derive(Debug, PartialEq)]
pub struct Prog { pub pct: f64, pub got: f64, pub total: f64, n: usize, all: usize }
/// Đếm các đoạn đã có trong thư mục tạm. Không dùng dòng tiến độ của N_m3u8DL-CLI vì nó in ra trễ cả phút.
fn progress(tmp: &Path) -> Option<Prog> {
    let d = tmp.join("v");
    let all = std::fs::read_to_string(d.join("raw.m3u8")).ok()?.lines().filter(|l| l.starts_with("#EXTINF")).count();
    let (mut n, mut done, mut got) = (0usize, 0u64, 0u64);
    for p in std::fs::read_dir(&d).ok()?.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("Part_")) {
        for f in std::fs::read_dir(p.path()).into_iter().flatten().flatten() {
            let b = f.metadata().map(|m| m.len()).unwrap_or(0);
            got += b;
            if f.path().extension().is_some_and(|e| e == "ts") { n += 1; done += b; }
        }
    }
    (all > 0).then(|| Prog { pct: (n as f64 / all as f64).min(1.0), got: got as f64, total: if n > 0 { done as f64 / n as f64 * all as f64 } else { 0.0 }, n, all })
}
/// Tổng #EXTINF trong playlist mà N_m3u8DL-CLI đã lưu: độ dài đúng của video.
fn length(tmp: &Path) -> Option<f64> {
    let s: f64 = std::fs::read_to_string(tmp.join("v").join("raw.m3u8")).ok()?.lines().filter_map(|l| l.strip_prefix("#EXTINF:")?.split(',').next()?.trim().parse::<f64>().ok()).sum();
    (s > 0.0).then_some(s)
}
/// (số đoạn đang có, số đoạn trong playlist)
fn count(tmp: &Path) -> Option<(usize, usize)> { progress(tmp).map(|p| (p.n, p.all)) }
pub enum Step { Get(Prog), Join }
/// Tải một luồng vào tmp rồi trả về tệp mp4 đã ghép và đã kiểm độ dài. Dừng giữa chừng thì lần sau tải tiếp các đoạn còn thiếu.
pub fn fetch(url: &str, tmp: &Path, dur: f64, ctl: &Ctl, step: &(dyn Fn(Step) + Sync)) -> Result<PathBuf, String> {
    let (exe, ff) = (tool()?, ffmpeg::exe()?);
    if !good(url) { return Err("url".into()); }
    std::fs::create_dir_all(tmp).map_err(|e| t!("Không ghi được vào thư mục {}: {e}", "Cannot write to the folder {}: {e}"; tmp.display()))?;
    let (out, mark) = (tmp.join("v.mp4"), tmp.join("dang-ghep"));
    // N_m3u8DL-CLI tự tìm ffmpeg trong PATH
    let path = std::env::join_paths(ff.parent().map(Path::to_path_buf).into_iter().chain(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()))).unwrap_or_default();
    let mut why = String::new();
    for n in 0..4u64 {
        if n > 0 { log(t!("  ! Tải chưa trọn ({why}), thử lại lần {n}…", "  ! Incomplete download ({why}), retry {n}…")); ctl.sleep(n * 4000); }
        if ctl.stop() { return Err("stop".into()); }
        // bản ghép dở của lần trước thì ghép lại. Video trên 1800 đoạn, N_m3u8DL-CLI gộp trước từng cụm và xoá đoạn gốc:
        // bị ngắt đúng lúc đó thì các đoạn còn lại không dùng tiếp được ("Downloaded 2626 / 2600", lỗi mãi), phải tải lại
        let _ = std::fs::remove_file(&out);
        if mark.is_file() {
            if count(tmp).is_none_or(|(n, all)| n != all) { log(t!("  ! Lần trước bị ngắt khi đang ghép, phải tải lại từ đầu.", "  ! The last run was cut off while joining, so the download starts over.")); let _ = std::fs::remove_dir_all(tmp.join("v")); }
            let _ = std::fs::remove_file(&mark);
        }
        let (joining, tail) = (std::sync::atomic::AtomicBool::new(false), Mutex::new(String::new()));
        let mut c = proc::command(&exe);
        c.env("PATH", &path).current_dir(tmp).arg(url).arg("--workDir").arg(tmp).args(["--saveName", "v", "--headers", &format!("Referer:https://vtvgo.vn/|Origin:https://vtvgo.vn|User-Agent:{UA}"), "--maxThreads", "16", "--minThreads", "8", "--retryCount", "15", "--timeOut", "20", "--disableDateInfo"]);
        let over = std::sync::atomic::AtomicBool::new(false);
        let r = std::thread::scope(|s| {
            s.spawn(|| while !over.load(Relaxed) && !ctl.stop() { if !joining.load(Relaxed) { if let Some(p) = progress(tmp) { step(Step::Get(p)); } } for _ in 0..10 { if over.load(Relaxed) { break; } ctl.sleep(100); } });
            let r = proc::run_tree(&mut c, ctl, &joining, &|l| {
                let l = l.trim();
                if l.contains("Start Merging") { let _ = std::fs::write(&mark, b""); joining.store(true, Relaxed); step(Step::Join); }
                // giữ lại câu lỗi cuối, bỏ địa chỉ vì có thể kèm mã phiên
                else if l.len() > 14 && !l.contains("://") && ["error", "failed", "invalid", "closed", "unable"].iter().any(|k| l.to_lowercase().contains(k)) { *tail.lock().unwrap() = l.chars().skip(13).take(200).collect::<String>().trim().into(); }
            });
            over.store(true, Relaxed);
            r
        });
        r?;
        // bấm Tạm dừng lúc đang ghép: để ghép cho xong rồi coi như xong
        if ctl.why() == 2 || ctl.stop() && !joining.load(Relaxed) { return Err("stop".into()); }
        if out.is_file() {
            let got = ffmpeg::probe(&out).map(|p| p.3).unwrap_or(0.0);
            // so với tổng độ dài ghi trong playlist; không đọc được playlist mới dùng số VTVGo báo (làm tròn hơn)
            let (want, slack) = match length(tmp) { Some(s) => (s, 4.0), None => (dur, (dur * 0.01).max(5.0)) };
            if got > 0.0 && got + slack >= want { return Ok(out); }
            why = t!("mới có {:.0}/{:.0} giây", "{:.0}/{:.0} seconds"; got, want);
        } else { why = tail.into_inner().unwrap(); if why.is_empty() { why = "N_m3u8DL-CLI".into(); } }
    }
    Err(t!("Tải từ VTVGo chưa trọn ({why}). Phần đã tải được giữ lại, bấm Thử lại để tải tiếp. Nếu dùng VPN, kiểm tra VPN trước.", "The VTVGo download is incomplete ({why}). What was downloaded is kept, press Retry to continue. If you use a VPN, check it first."))
}
/// N_m3u8DL-CLI ghi nhật ký cạnh nó; dọn khi mở app.
pub fn sweep() { let _ = std::fs::remove_dir_all(app_dir().join("_internal").join("N_m3u8DL-CLI").join("Logs")); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn link() {
        for s in ["https://vtvgo.vn/watch/58zS", "http://www.vtvgo.vn/watch/58zS/?a=1#x", "vtvgo.vn/watch/58zS", " HTTPS://VTVGo.vn/watch/58zS "] { assert_eq!(id(s).as_deref(), Some("58zS"), "{s}"); }
        for s in ["https://evil.com/vtvgo.vn/watch/58zS", "https://vtvgo.vn.evil.com/watch/58zS", "https://vtvgo.vn/watch/", "https://vtvgo.vn/watch/../x", "https://vtvgo.vn/watch/a%20b", "58zS", "https://www.youtube.com/watch?v=abcdefghijk"] { assert_eq!(id(s), None, "{s}"); }
        assert_eq!(ids("https://vtvgo.vn/watch/58zS\nhttps://youtu.be/abcdefghijk, https://vtvgo.vn/watch/59Vs https://vtvgo.vn/watch/58zS"), ["58zS", "59Vs"]);
        assert!(video_ids("https://vtvgo.vn/watch/abcdefghijk").is_empty());
    }
    #[test]
    fn luong() {
        let d = json!({"data": {"title": "Phim thử", "durationSecond": 3048, "requireLogin": false, "isLive": false}});
        let s = |t: &str| json!({"data": {"multiScreenToken": "bi-mat", "sourceModes": [{"manifestType": "dash", "drmInfo": {"drmType": "none"}, "sources": [{"url": "https://a.example.net/x/manifest.mpd"}]}, {"manifestType": "hls", "drmInfo": {"drmType": t}, "sources": [{"url": "https://a.example.net/x/master.m3u8"}, {"url": "https://a.example.net/x/index.m3u8"}]}]}});
        let i = read("58zS", &d, &s("none"));
        assert!(i.title == "Phim thử" && i.dur == 3048.0 && i.streams.len() == 3 && best(&i.streams) == Some(2) && blocked(&i, false).is_none());
        assert!(!format!("{i:?}").contains("bi-mat"));
        let k = read("58zS", &d, &s("widevine"));
        assert!(best(&k.streams).is_none() && blocked(&k, false).unwrap().contains("DRM"));
        let mut k = k;
        join(&mut k.streams, vec!["https://b.example.net/y/index.m3u8".into()]);
        assert!(best(&k.streams).is_none());
        // VTVGo không đưa luồng, tiện ích bắt được
        let mut n = read("58zS", &d, &json!({"error": {"message": "Cần đăng nhập"}}));
        assert!(blocked(&n, true).unwrap().contains("Cần đăng nhập"));
        join(&mut n.streams, vec!["https://b.example.net/y/index.m3u8?t=1".into(), "https://b.example.net/y/index.m3u8?t=2".into(), "http://b.example.net/z.m3u8".into(), "file:///c:/a.m3u8".into(), "https://b.example.net/a.ts".into()]);
        assert!(n.streams.len() == 1 && n.streams[0].caught && blocked(&n, false).is_none());
    }
    #[test]
    fn tien_do() {
        let d = std::env::temp_dir().join(format!("co-vtvp-{}", std::process::id()));
        assert!(progress(&d).is_none());
        std::fs::create_dir_all(d.join("v/Part_0")).unwrap();
        std::fs::write(d.join("v/raw.m3u8"), "#EXTM3U\n#EXTINF:2,\na.ts\n#EXTINF:2,\nb.ts\n#EXTINF:2,\nc.ts\n#EXTINF:2,\nd.ts\n").unwrap();
        for (n, l) in [("0000.ts", 100), ("0001.tsdownloading", 40)] { std::fs::write(d.join("v/Part_0").join(n), vec![0u8; l]).unwrap(); }
        assert_eq!(progress(&d).unwrap(), Prog { pct: 0.25, got: 140.0, total: 400.0, n: 1, all: 4 });
        assert_eq!(length(&d), Some(8.0));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn don_phan_do() {
        let d = std::env::temp_dir().join(format!("co-vtv-{}", std::process::id()));
        let (a, b) = (temp(&d, "58zS", "https://a.example.net/index.m3u8?t=1"), temp(&d, "58zS2", "https://a.example.net/index.m3u8"));
        assert_eq!(a, temp(&d, "58zS", "https://a.example.net/index.m3u8?t=2"));
        let c = d.join(".co-vtv-58zS-cua-toi");
        for p in [&a, &b, &c] { std::fs::create_dir_all(p).unwrap(); }
        clean(&d, "58zS");
        assert!(!a.exists() && b.exists() && c.exists());
        std::fs::remove_dir_all(d).unwrap();
    }
}
