//! Cookie YouTube: lấy mới từ tiện ích trình duyệt mỗi lần cần, hoặc đọc cookies.txt.
//! Cookie chỉ nằm trong bộ nhớ và trong một tệp tạm riêng cho yt-dlp (xoá ngay khi xong). Không ghi vào nhật ký.
use crate::util::*;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::Duration;

struct Cookie { domain: String, sub: bool, path: String, secure: bool, name: String, value: String }
/// Một bộ cookie = một hồ sơ trình duyệt. Cố ý không in ra được (không có Debug).
pub struct Jar { c: Vec<Cookie>, pub raw: String, /// cổng của tiện ích đã đưa bộ này
    pub relay: Option<Relay> }
#[derive(Clone)]
pub struct Relay { port: u16, token: String, file: PathBuf }

impl Jar {
    pub fn parse(t: &str, relay: Option<Relay>) -> Jar {
        let mut c = vec![];
        for l in t.lines() {
            let l = l.strip_prefix("#HttpOnly_").unwrap_or(l);
            if l.starts_with('#') { continue; }
            let p: Vec<&str> = l.trim_end_matches(['\r', '\n']).split('\t').collect();
            if p.len() != 7 { continue; }
            let exp = p[4].parse::<f64>().unwrap_or(0.0);
            if exp > 0.0 && exp < now() as f64 { continue; }
            // ký tự xuống dòng hay chấm phẩy trong giá trị sẽ làm hỏng phần đầu yêu cầu
            if p[6].bytes().any(|b| b < 0x20 || b == b';' || b > 0x7e) { continue; }
            c.push(Cookie { domain: p[0].trim_start_matches('.').to_lowercase(), sub: p[1] == "TRUE" || p[0].starts_with('.'), path: p[2].into(), secure: p[3] == "TRUE", name: p[5].into(), value: p[6].into() });
        }
        Jar { c, raw: t.into(), relay }
    }
    pub fn get(&self, name: &str) -> Option<&str> { self.c.iter().find(|c| c.name == name && c.domain == "youtube.com").map(|c| c.value.as_str()) }
    /// có phiên đăng nhập không
    pub fn signed_in(&self) -> bool { self.get("SAPISID").or(self.get("__Secure-3PAPISID")).is_some() && self.get("LOGIN_INFO").is_some() }
    pub fn header(&self, host: &str, path: &str, https: bool) -> String {
        self.c.iter().filter(|c| (host == c.domain || c.sub && host.ends_with(&format!(".{}", c.domain))) && path.starts_with(&c.path) && (https || !c.secure)).map(|c| format!("{}={}", c.name, c.value)).collect::<Vec<_>>().join("; ")
    }
    pub fn len(&self) -> usize { self.c.len() }
}

fn ask(r: &Relay, msg: Value, secs: u64) -> std::io::Result<Value> {
    let a = std::net::SocketAddr::from(([127, 0, 0, 1], r.port));
    let mut s = TcpStream::connect_timeout(&a, Duration::from_secs(2))?;
    s.set_read_timeout(Some(Duration::from_secs(secs)))?;
    let mut m = msg;
    m["token"] = json!(r.token);
    s.write_all(format!("{m}\n").as_bytes())?;
    let mut l = String::new();
    BufReader::new(s).read_line(&mut l)?;
    serde_json::from_str(&l).map_err(|_| std::io::ErrorKind::InvalidData.into())
}
/// Các tiện ích đang nối: relay.json (khuôn cũ, một cái) và relays/*.json (mỗi hồ sơ Chrome một tệp).
fn relays() -> Vec<Relay> {
    let d = data_dir();
    let mut f = vec![];
    if let Ok(l) = std::fs::read_dir(d.join("relays")) { f.extend(l.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "json").unwrap_or(false))); }
    f.sort();
    f.push(d.join("relay.json"));
    let mut o: Vec<Relay> = vec![];
    for p in f {
        let v = read_json(&p);
        if let (Some(port), Some(t)) = (v["port"].as_u64().filter(|x| *x < 65536), v["token"].as_str()) { if !o.iter().any(|r| r.port == port as u16) { o.push(Relay { port: port as u16, token: t.into(), file: p }); } }
    }
    o
}
/// Hỏi mọi tiện ích đang nối. Tệp của tiện ích đã tắt thì dọn đi.
pub fn from_extensions() -> Vec<Jar> {
    let mut o = vec![];
    for r in relays() {
        match ask(&r, json!({"cmd": "export"}), 12) {
            Ok(v) => if v["ok"] == true { if let Some(t) = v["cookies"].as_str() { let j = Jar::parse(t, Some(r)); if j.len() > 0 { o.push(j); } } },
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => { let _ = std::fs::remove_file(&r.file); }
            Err(_) => {}
        }
    }
    o
}
/// Các link .m3u8 tiện ích (từ 1.4) bắt được khi trang vtvgo.vn/watch/<id> đang phát, mới nhất trước.
pub fn captures(id: &str) -> Vec<String> {
    let mut l: Vec<(f64, String)> = vec![];
    for r in relays() {
        let Ok(v) = ask(&r, json!({"cmd": "captures", "id": id}), 8) else { continue };
        l.extend(v["items"].as_array().into_iter().flatten().filter(|i| i["id"] == id).filter_map(|i| Some((i["at"].as_f64().unwrap_or(0.0), i["url"].as_str()?.to_string()))));
    }
    l.sort_by(|a, b| b.0.total_cmp(&a.0));
    l.into_iter().map(|x| x.1).collect()
}
/// Có trình duyệt nào đang nối với tiện ích biết bắt link không.
pub fn can_catch() -> bool { relays().iter().any(|r| ask(r, json!({"cmd": "hello"}), 5).map(|h| h["catch"] == true).unwrap_or(false)) }
pub fn connected() -> bool { !relays().is_empty() }
/// Tiện ích có hỏi được Studio trong trang thật không (từ 1.3).
pub fn can_page(r: &Relay) -> bool { ask(r, json!({"cmd": "hello"}), 5).map(|h| h["studio"] == true).unwrap_or(false) }
/// Nhờ tiện ích hỏi Studio ngay trong trang studio.youtube.com: thử lần lượt các cách viết lệnh trong cùng một thẻ.
pub fn via_page(r: &Relay, authuser: u32, page: Option<&str>, chan: &str, tries: &[Value]) -> Option<(u16, Value)> {
    let v = ask(r, json!({"cmd": "studio", "authuser": authuser, "page": page, "channel": chan, "tries": tries}), 60).ok()?;
    Some((v["status"].as_u64()? as u16, v["json"].clone()))
}
/// cookies.txt mới nhất trong các thư mục mà bản cũ vẫn tìm
pub fn file() -> Option<PathBuf> {
    use crate::settings as st;
    let mut l: Vec<PathBuf> = vec![downloads(), st::work(), app_dir()];
    for k in ["download_dir", "video_dir", "sub_dir"] { let s = st::text(k, ""); if !s.trim().is_empty() { l.push(expand(&s)); } }
    l.into_iter().map(|d| d.join("cookies.txt")).filter(|p| p.is_file()).max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
}
/// Mọi bộ cookie dùng được: tiện ích trước, không có thì cookies.txt.
pub fn all() -> Vec<Jar> {
    let mut o = from_extensions();
    if o.is_empty() { if let Some(j) = file().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Jar::parse(&t, None)) { if j.len() > 0 { o.push(j); } } }
    o
}
/// Tệp cookie tạm cho một lần chạy yt-dlp; tự xoá khi xong, kể cả khi lỗi.
pub struct Temp(pub PathBuf);
impl Temp {
    pub fn new(j: &Jar) -> Option<Temp> {
        let d = data_dir().join("tam");
        std::fs::create_dir_all(&d).ok()?;
        let p = d.join(format!("c-{}.txt", token()));
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); }
        o.open(&p).and_then(|mut f| f.write_all(j.raw.as_bytes())).ok()?;
        Some(Temp(p))
    }
}
impl Drop for Temp { fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); } }
/// dọn tệp cookie tạm còn sót khi app bị tắt ngang
pub fn sweep() { let _ = std::fs::remove_dir_all(data_dir().join("tam")); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loc_cookie() {
        let j = Jar::parse("# x\n.youtube.com\tTRUE\t/\tTRUE\t0\tSAPISID\tabc/1\n#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t99999999999\tLOGIN_INFO\tzz\n.youtube.com\tTRUE\t/\tTRUE\t5\tOLD\tx\nstudio.youtube.com\tFALSE\t/a\tTRUE\t0\tS\t1\n.youtube.com\tTRUE\t/\tTRUE\t0\tBAD\ta;b\n", None);
        assert!(j.signed_in() && j.len() == 3);
        assert_eq!(j.header("studio.youtube.com", "/", true), "SAPISID=abc/1; LOGIN_INFO=zz");
        assert_eq!(j.header("studio.youtube.com", "/abc", true), "SAPISID=abc/1; LOGIN_INFO=zz; S=1");
        for h in ["evilyoutube.com", "youtube.com.evil.com", "accounts.google.com"] { assert_eq!(j.header(h, "/", true), ""); }
        assert_eq!(j.header("www.youtube.com", "/", false), "");
    }
}
