//! Phụ đề từ YouTube Studio, của mọi tài khoản đang đăng nhập trong trình duyệt.
//! Chỉ dùng các lệnh ĐỌC của Studio (get_…). Không có lệnh nào ở đây sửa được video hay phụ đề.
use crate::cookies::{self, Jar, Relay};
use crate::srt::{ms, Seg};
use crate::util::*;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::sync::Mutex;

const ORIGIN: &str = "https://studio.youtube.com";
/// Lệnh được phép gọi. Danh sách này là rào chắn: thêm lệnh ghi vào đây là sai.
const READS: [&str; 3] = ["creator/get_creator_videos", "globalization/get_video_translations", "globalization/get_captions_translation"];

/// Chỉ để thử với máy chủ giả trên chính máy này.
fn base(host: &str) -> String {
    match std::env::var("CHAT_OVERLAY_TEST_YT").ok().filter(|s| s.starts_with("http://127.0.0.1:")) { Some(b) => format!("{b}/{host}"), None => format!("https://{host}") }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Err_ { /// không có cookie nào
    NoCookies, /// cookie hết hạn hoặc đã đăng xuất
    SignedOut, /// không tài khoản nào quản lý video này
    NotMine, /// video của bạn nhưng chưa có phụ đề
    NoCaptions, Net(String), Other(String), Cancel }
use Err_ as E;

/// Một kênh mà cookie này vào được.
#[derive(Clone)]
pub struct Acc { jar: usize, pub user: u32, page: Option<String>, pub name: String, cfg: usize }
/// Dữ liệu trang Studio của một tài khoản Google.
struct Cfg { ctx: Value, key: String, eats: String, channel: String, id: String }
#[derive(Default)]
struct State { at: u64, jars: Vec<Jar>, cfgs: Vec<Cfg>, accs: Vec<Acc>, out: Vec<String>, last: Option<usize> }
static ST: Mutex<Option<State>> = Mutex::new(None);

pub struct Found { pub title: String, pub lang: String, pub auto: bool, pub segs: Vec<Seg>, pub who: String }

fn hash(j: &Jar) -> String {
    let t = now();
    let one = |tag: &str, v: Option<&str>| v.map(|v| { let h: String = Sha1::digest(format!("{t} {v} {ORIGIN}")).iter().map(|b| format!("{b:02x}")).collect(); format!("{tag} {t}_{h}") });
    [one("SAPISIDHASH", j.get("SAPISID").or(j.get("__Secure-3PAPISID"))), one("SAPISID1PHASH", j.get("__Secure-1PAPISID")), one("SAPISID3PHASH", j.get("__Secure-3PAPISID"))].into_iter().flatten().collect::<Vec<_>>().join(" ")
}
/// Mở một trang YouTube. Cookie chỉ gửi cho youtube.com; bị chuyển sang trang khác (đăng nhập Google) nghĩa là hết phiên.
fn page(j: &Jar, host: &str, path: &str, user: u32) -> Result<String, E> {
    let (mut host, mut path) = (host.to_string(), path.to_string());
    let a = crate::http::api();
    for _ in 0..6 {
        let u = format!("{}{path}", base(&host));
        let mut r = a.get(&u).header("Cookie", j.header(&host, path.split('?').next().unwrap_or("/"), true)).header("X-Goog-AuthUser", user.to_string()).header("Accept-Language", "en-US,en;q=0.9").call().map_err(net)?;
        let s = r.status().as_u16();
        if (300..400).contains(&s) {
            let l = r.headers().get("location").and_then(|l| l.to_str().ok()).unwrap_or("").to_string();
            if let Some(p) = l.strip_prefix('/').filter(|p| !p.starts_with('/')) { path = format!("/{p}"); continue; }
            let Some((h, p)) = l.strip_prefix("https://").map(|x| x.split_once('/').map(|(h, p)| (h.to_string(), format!("/{p}"))).unwrap_or((x.to_string(), "/".into()))) else { return Err(E::SignedOut) };
            if h != "youtube.com" && !h.ends_with(".youtube.com") { return Err(E::SignedOut); }
            (host, path) = (h, p);
            continue;
        }
        if s == 401 || s == 403 { return Err(E::SignedOut); }
        if s >= 400 { return Err(E::Other(format!("HTTP {s}"))); }
        return r.body_mut().with_config().limit(30 << 20).read_to_string().map_err(net);
    }
    Err(E::SignedOut)
}
fn net(e: ureq::Error) -> E { E::Net(e.to_string()) }

/// Gộp mọi khối ytcfg.set({...}) trong trang.
fn ytcfg(html: &str) -> Value {
    let mut o = json!({});
    for (i, _) in html.match_indices("ytcfg.set(") {
        let r = html[i + 10..].trim_start();
        if !r.starts_with('{') { continue; }
        if let Some(Ok(Value::Object(m))) = serde_json::Deserializer::from_str(r).into_iter::<Value>().next() { for (k, v) in m { o[k] = v; } }
    }
    o
}
fn walk<'a>(v: &'a Value, f: &mut dyn FnMut(&'a serde_json::Map<String, Value>)) {
    match v { Value::Object(m) => { f(m); for x in m.values() { walk(x, f); } } Value::Array(a) => for x in a { walk(x, f); }, _ => {} }
}
fn label(v: &Value) -> String { v["simpleText"].as_str().map(String::from).unwrap_or_else(|| v["runs"].as_array().into_iter().flatten().filter_map(|r| r["text"].as_str()).collect()) }

/// Danh sách kênh trong menu đổi tài khoản của YouTube: (số tài khoản, mã trang của kênh phụ, tên).
fn switcher(text: &str) -> Vec<(u32, Option<String>, String)> {
    let t = text.trim_start().trim_start_matches(")]}'").trim_start();
    let Ok(v) = serde_json::from_str::<Value>(t) else { return vec![] };
    let mut o: Vec<(u32, Option<String>, String)> = vec![];
    walk(&v, &mut |m| {
        let Some(a) = m.get("accountItem").or(m.get("accountItemRenderer")) else { return };
        let (mut user, mut pg) = (None, None);
        walk(a, &mut |k| {
            if let Some(u) = k.get("signinUrl").and_then(Value::as_str) {
                let q = |n: &str| u.split(['?', '&']).find_map(|x| x.strip_prefix(n)).map(String::from);
                user = user.take().or_else(|| q("authuser=").and_then(|x| x.parse::<u32>().ok()));
                pg = pg.take().or_else(|| q("pageid=").filter(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit())));
            }
            if let Some(p) = k.get("pageId").and_then(Value::as_str) { pg = Some(p.to_string()); }
        });
        if let Some(u) = user { if a["hasChannel"] != false && !o.iter().any(|x| x.0 == u && x.1 == pg) { o.push((u, pg, label(&a["accountName"]))); } }
    });
    o
}

fn open_state() -> Result<State, E> {
    let mut s = State { at: now(), jars: cookies::all(), ..Default::default() };
    if s.jars.is_empty() { return Err(E::NoCookies); }
    let mut nets = None;
    for ji in 0..s.jars.len() {
        let j = &s.jars[ji];
        if !j.signed_in() { continue; }
        let sw = page(j, "www.youtube.com", "/getAccountSwitcherEndpoint", 0).map(|t| switcher(&t)).unwrap_or_default();
        let mut users: Vec<u32> = sw.iter().map(|x| x.0).collect();
        users.sort(); users.dedup();
        let known = !users.is_empty();
        // không đọc được menu thì dò lần lượt 0, 1, 2… tới khi hết
        if !known { users = (0..10).collect(); }
        for u in users {
            let name = || sw.iter().find(|x| x.0 == u && x.1.is_none()).map(|x| x.2.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| t!("tài khoản số {}", "account {}"; u + 1));
            let c = match page(j, "studio.youtube.com", &format!("/?authuser={u}"), u) {
                Ok(h) => ytcfg(&h),
                Err(E::Net(e)) => { nets = Some(e); break; }
                Err(_) => { if known || u == 0 { s.out.push(name()); } if known { continue; } else { break; } }
            };
            let g = |k: &str| c[k].as_str().unwrap_or("").to_string();
            if c["INNERTUBE_CONTEXT"].is_null() || c["LOGGED_IN"] == false { if known || u == 0 { s.out.push(name()); } if known { continue; } else { break; } }
            let real = c["SESSION_INDEX"].as_u64().or_else(|| g("SESSION_INDEX").parse().ok());
            // Google trả về tài khoản khác khi số này không có: đã đi hết danh sách
            if real.map(|r| r != u as u64).unwrap_or(false) { if known { continue; } else { break; } }
            let id = format!("{}|{}", g("DATASYNC_ID"), g("CHANNEL_ID"));
            if id != "|" && s.cfgs.iter().any(|x| x.id == id) { continue; }
            s.cfgs.push(Cfg { ctx: c["INNERTUBE_CONTEXT"].clone(), key: g("INNERTUBE_API_KEY"), eats: g("EATS"), channel: g("CHANNEL_ID"), id });
            let cfg = s.cfgs.len() - 1;
            let own = Some(g("DELEGATED_SESSION_ID")).filter(|x| !x.is_empty());
            let mut mine: Vec<Acc> = sw.iter().filter(|x| x.0 == u).map(|x| Acc { jar: ji, user: u, page: x.1.clone(), name: x.2.clone(), cfg }).collect();
            if !mine.iter().any(|a| a.page == own) { mine.insert(0, Acc { jar: ji, user: u, page: own, name: name(), cfg }); }
            s.accs.extend(mine);
        }
    }
    if s.accs.is_empty() { return Err(nets.map(E::Net).unwrap_or(E::SignedOut)); }
    let names = s.accs.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
    log(t!("Studio: vào được {} kênh ({names})", "Studio: {} channels available ({names})"; s.accs.len()));
    if !s.out.is_empty() { let l = s.out.join(", "); log(t!("  ! Đã bị đăng xuất, cần đăng nhập lại trong trình duyệt: {l}", "  ! Signed out, sign in again in the browser: {l}")); }
    Ok(s)
}

/// (mã HTTP, nội dung). Chỉ nhận lệnh đọc trong READS.
fn post(s: &State, a: &Acc, path: &str, mut body: Value) -> Result<Value, E> {
    assert!(READS.contains(&path));
    let (j, c) = (&s.jars[a.jar], &s.cfgs[a.cfg]);
    let plain = body.clone();
    let mut ctx = c.ctx.clone();
    if let Some(p) = &a.page { ctx["user"]["onBehalfOfUser"] = json!(p); }
    if !c.eats.is_empty() { ctx["request"]["eats"] = json!(c.eats); }
    body["context"] = ctx;
    let (cv, host) = (c.ctx["client"]["clientVersion"].as_str().unwrap_or("").to_string(), "studio.youtube.com");
    let p = format!("/youtubei/v1/{path}");
    let u = format!("{}{p}?alt=json{}", base(host), if c.key.is_empty() { String::new() } else { format!("&key={}", c.key) });
    std::thread::sleep(std::time::Duration::from_millis(350)); // đi từ từ, không dồn lệnh vào Studio
    let mut r = crate::http::api().post(&u).header("Cookie", j.header(host, &p, true)).header("Authorization", hash(j)).header("Origin", ORIGIN).header("X-Origin", ORIGIN).header("Referer", format!("{ORIGIN}/"))
        .header("X-Goog-AuthUser", a.user.to_string()).header("X-Youtube-Client-Name", "62").header("X-Youtube-Client-Version", cv).header("Content-Type", "application/json");
    if let Some(p) = &a.page { r = r.header("X-Goog-PageId", p); }
    let mut r = r.send(body.to_string()).map_err(net)?;
    let mut st = r.status().as_u16();
    let mut v: Value = r.body_mut().with_config().limit(60 << 20).read_to_string().map_err(net).map(|t| serde_json::from_str(&t).unwrap_or(Value::Null))?;
    if st != 200 && st != 404 { if let Some(rl) = &j.relay { if let Some((s2, v2)) = in_page(rl, a, path, &plain) { (st, v) = (s2, v2); } } }
    let msg = v["error"]["message"].as_str().unwrap_or("").chars().take(160).collect::<String>();
    match st { 200 => Ok(v), 401 => Err(E::SignedOut), 403 | 404 => Err(E::NotMine), _ => Err(E::Other(format!("HTTP {st} {msg}").trim().into())) }
}
/// Đường dự phòng: tiện ích gọi đúng lệnh đó trong trang Studio thật, khi Studio không nhận lệnh gọi từ app.
fn in_page(r: &Relay, a: &Acc, path: &str, body: &Value) -> Option<(u16, Value)> { cookies::via_page(r, a.user, a.page.as_deref(), path, body) }

struct Track { lang: String, kind: String, name: String, segs: Vec<Seg> }
fn segs(v: &Value) -> Vec<Seg> { v.as_array().into_iter().flatten().filter_map(|x| Some(Seg { at: ms(&x["startTimeMs"]).unwrap_or(0), dur: ms(&x["durationMs"]).unwrap_or(0), text: x["text"].as_str()?.into() })).collect() }
/// Mọi phụ đề trong câu trả lời, dù Studio xếp chúng ở tầng nào.
fn tracks(v: &Value) -> Vec<Track> {
    let mut o: Vec<Track> = vec![];
    walk(v, &mut |m| {
        let Some(id) = m.get("ttsTrackId").filter(|x| x["lang"].is_string()) else { return };
        let g = |k: &str| id[k].as_str().unwrap_or("").to_string();
        let sg = m.get("captionSegments").map(|c| segs(&c["segments"])).unwrap_or_default();
        let (lang, kind, name) = (g("lang"), g("kind"), g("name"));
        match o.iter_mut().find(|t| t.lang == lang && t.kind == kind && t.name == name) { Some(t) => if t.segs.is_empty() { t.segs = sg; }, None => o.push(Track { lang, kind, name, segs: sg }) }
    });
    o
}
/// Thứ tự ưu tiên: tự động đúng ngôn ngữ, tự tải lên đúng ngôn ngữ, tự động khác, còn lại. want rỗng: ngôn ngữ gốc.
fn rank(t: &Track, want: &str) -> u8 {
    let auto = t.kind.eq_ignore_ascii_case("asr");
    let is = want.is_empty() || t.lang == want || t.lang.starts_with(&format!("{want}-"));
    match (auto, is) { (true, true) => 0, (false, true) => 1, (true, false) => 2, _ => 3 }
}

fn from_acc(s: &State, a: &Acc, id: &str, want: &str) -> Result<Found, E> {
    // video này có phải của kênh này không, luôn tiện lấy tên
    let own = post(s, a, READS[0], json!({"videoIds": [id], "failOnError": false, "mask": {"videoId": true, "title": true, "channelId": true, "lengthSeconds": true}}));
    let (mut title, mut chan, mut sure) = (String::new(), s.cfgs[a.cfg].channel.clone(), false);
    match own {
        Ok(v) => match v["videos"].as_array().and_then(|l| l.iter().find(|x| x["videoId"] == id)) {
            Some(x) => { title = x["title"].as_str().unwrap_or("").into(); if let Some(c) = x["channelId"].as_str() { chan = c.into(); } sure = true; }
            None => return Err(E::NotMine),
        },
        Err(E::Other(_)) => {} // lệnh này hỏng thì vẫn thử hỏi thẳng phụ đề
        Err(e) => return Err(e),
    }
    let list = post(s, a, READS[1], json!({"videoId": id, "channelId": chan}));
    let mut l = match &list { Ok(v) => tracks(v), Err(e @ (E::Net(_) | E::SignedOut)) => return Err(e.clone()), Err(_) => vec![] };
    let listed = list.is_ok() && !l.is_empty();
    if !listed {
        // Studio không cho danh sách: hỏi thẳng những phụ đề hay gặp
        let langs: &[&str] = if list.is_ok() { &[if want.is_empty() { "vi" } else { want }] } else { &[want, "vi", "en"] };
        for lang in langs.iter().filter(|x| !x.is_empty()) { for kind in ["asr", ""] { if !l.iter().any(|t| t.lang == *lang && t.kind == kind) { l.push(Track { lang: lang.to_string(), kind: kind.into(), name: String::new(), segs: vec![] }); } } }
    }
    l.sort_by_key(|t| rank(t, want));
    let mut last = None;
    for t in l {
        let mut sg = t.segs;
        for intent in [None, Some("USER_INTENT_EDIT_LATEST_DRAFT")] {
            if !sg.is_empty() || intent.is_some() && !listed && list.is_ok() { break; }
            let mut b = json!({"videoId": id, "channelId": chan, "ttsTrackId": {"lang": t.lang, "kind": t.kind, "name": t.name}});
            if let Some(i) = intent { b["userIntent"] = json!(i); }
            match post(s, a, READS[2], b) {
                Ok(v) => { let x = tracks(&v); sg = x.into_iter().map(|x| x.segs).find(|x| !x.is_empty()).unwrap_or_default(); if sg.is_empty() { walk(&v, &mut |m| if let Some(c) = m.get("captionSegments") { if sg.is_empty() { sg = segs(&c["segments"]); } }); } }
                Err(e @ (E::Net(_) | E::SignedOut)) => return Err(e),
                Err(e) => last = Some(e),
            }
        }
        if !sg.is_empty() { return Ok(Found { title, lang: t.lang, auto: t.kind.eq_ignore_ascii_case("asr"), segs: sg, who: a.name.clone() }); }
    }
    match (last, list) { (Some(E::Other(m)), _) | (_, Err(E::Other(m))) => Err(E::Other(m)), _ if sure || listed => Err(E::NoCaptions), _ => Err(E::NotMine) }
}

/// Phụ đề của một video, dò qua mọi kênh; kênh vừa trúng lần trước được hỏi trước.
pub fn captions(id: &str, want: &str, stop: &dyn Fn() -> bool) -> Result<Found, E> {
    let mut g = ST.lock().unwrap_or_else(|e| e.into_inner());
    for round in 0..2 {
        if g.as_ref().map(|s| now().saturating_sub(s.at) > 600).unwrap_or(true) { *g = None; *g = Some(open_state()?); }
        let s = g.as_mut().unwrap();
        let mut order: Vec<usize> = (0..s.accs.len()).collect();
        if let Some(l) = s.last { order.retain(|x| *x != l); order.insert(0, l); }
        let (mut other, mut out, mut own_none) = (None, 0, false);
        for i in order.iter().copied() {
            if stop() { return Err(E::Cancel); }
            match from_acc(s, &s.accs[i], id, want) {
                Ok(f) => { s.last = Some(i); return Ok(f); }
                Err(E::NoCaptions) => { own_none = true; s.last = Some(i); break; }
                Err(E::Net(e)) => return Err(E::Net(e)),
                Err(E::SignedOut) => out += 1,
                Err(E::Other(m)) => { log(t!("  ! Studio ({}) trả lời lạ cho {id}: {m}", "  ! Studio ({}) gave an odd answer for {id}: {m}"; s.accs[i].name)); other = Some(m); }
                Err(_) => {}
            }
        }
        if own_none { return Err(E::NoCaptions); }
        // cookie đổi trong lúc chạy: lấy cookie mới từ tiện ích rồi thử lại đúng một lần
        if out > 0 && round == 0 { *g = None; continue; }
        if out == order.len() { return Err(E::SignedOut); }
        return Err(other.map(E::Other).unwrap_or(E::NotMine));
    }
    Err(E::SignedOut)
}
/// Nút Kiểm tra tài khoản: số kênh vào được, hoặc lời giải thích.
pub fn accounts() -> Result<usize, String> {
    let r = open_state();
    let n = r.as_ref().map(|s| s.accs.len()).unwrap_or(0);
    match r {
        Ok(s) => { *ST.lock().unwrap_or_else(|e| e.into_inner()) = Some(s); Ok(n) }
        Err(E::NoCookies) if cookies::connected() => Err(t!("Tiện ích đang nối nhưng không có cookie YouTube. Hãy đăng nhập YouTube trong Chrome.", "The extension is connected but has no YouTube cookies. Sign in to YouTube in Chrome.")),
        Err(E::NoCookies) => Err(t!("Chưa nối được tiện ích ChatOverlay trong Chrome. Mở Chrome, chờ khoảng một phút rồi thử lại.", "The ChatOverlay extension in Chrome is not connected. Open Chrome, wait about a minute and try again.")),
        Err(E::Net(e)) => Err(t!("Không nối được YouTube Studio: {e}", "Could not reach YouTube Studio: {e}")),
        Err(_) => Err(t!("Phiên đăng nhập YouTube đã hết hạn. Hãy đăng nhập lại trong Chrome.", "The YouTube sign-in has expired. Sign in again in Chrome.")),
    }
}
pub fn forget() { *ST.lock().unwrap_or_else(|e| e.into_inner()) = None; }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chi_doc() { for r in READS { assert!(r.contains("/get_"), "{r}"); } }
    #[test]
    fn doc_ytcfg() {
        let c = ytcfg(r#"<script>ytcfg.set({"A":1,"EATS":"x\"});"});</script><script>ytcfg.set("k", 2); ytcfg.set({"SESSION_INDEX":"1"});</script>"#);
        assert_eq!((c["A"].as_i64(), c["EATS"].as_str(), c["SESSION_INDEX"].as_str()), (Some(1), Some("x\"});"), Some("1")));
    }
    #[test]
    fn menu_tai_khoan() {
        let it = |n: &str, u: &str, p: Value| json!({"accountItem": {"accountName": {"simpleText": n}, "hasChannel": true, "serviceEndpoint": {"selectActiveIdentityEndpoint": {"supportedTokens": [{"accountSigninToken": {"signinUrl": u}}, p]}}}});
        let v = json!({"data": {"actions": [{"x": [{"contents": [it("Kênh A", "/signin?action_handle_signin=true&authuser=0", json!({})), it("Kênh phụ", "/signin?authuser=0&pageid=123", json!({"pageIdToken": {"pageId": "123"}}))]}, {"contents": [it("Kênh B", "/signin?authuser=1", json!({}))]}]}]}});
        assert_eq!(switcher(&format!(")]}}'\n{v}")), [(0, None, "Kênh A".to_string()), (0, Some("123".into()), "Kênh phụ".into()), (1, None, "Kênh B".into())]);
        assert!(switcher("<html>").is_empty());
    }
    #[test]
    fn chon() {
        let v = json!({"translations": [{"languageCode": "en", "captionsTranslations": [{"ttsTrackId": {"lang": "en", "kind": "", "name": ""}}]}, {"captionsTranslations": [{"ttsTrackId": {"lang": "vi", "kind": "asr"}, "captionSegments": {"segments": [{"startTimeMs": "480", "durationMs": "5760", "text": "xin chào"}]}}, {"ttsTrackId": {"lang": "vi", "kind": "", "name": ""}}]}]});
        let mut l = tracks(&v);
        l.sort_by_key(|t| rank(t, "vi"));
        assert_eq!(l.iter().map(|t| format!("{}{}", t.lang, t.kind)).collect::<Vec<_>>(), ["viasr", "vi", "en"]);
        assert_eq!(l[0].segs, [Seg { at: 480, dur: 5760, text: "xin chào".into() }]);
    }
}
