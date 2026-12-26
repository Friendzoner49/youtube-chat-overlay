//! Phụ đề từ YouTube Studio, của mọi tài khoản đang đăng nhập trong trình duyệt.
//! Chỉ dùng các lệnh ĐỌC của Studio (get_…). Không có lệnh nào ở đây sửa được video hay phụ đề.
use crate::cookies::{self, Jar};
use crate::srt::{ms, Seg};
use crate::util::*;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

const ORIGIN: &str = "https://studio.youtube.com";
/// Lệnh được phép gọi. Danh sách này là rào chắn: thêm lệnh ghi vào đây là sai.
const READS: [&str; 4] = ["creator/get_creator_videos", "globalization/get_video_translations", "globalization/get_captions_translation", "crowdsourcing/get_video_translations"];

/// Chỉ để thử với máy chủ giả trên chính máy này.
fn base(host: &str) -> String {
    match std::env::var("CHAT_OVERLAY_TEST_YT").ok().filter(|s| s.starts_with("http://127.0.0.1:")) { Some(b) => format!("{b}/{host}"), None => format!("https://{host}") }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Err_ { /// không có cookie nào
    NoCookies, /// cookie hết hạn hoặc đã đăng xuất
    SignedOut, /// không tài khoản nào quản lý video này
    NotMine, /// video của bạn nhưng chưa có phụ đề
    NoCaptions, /// Studio từ chối: (mã HTTP, lời của Studio)
    Http(u16, String), /// kênh đã chọn không còn trong danh sách
    NoChannel, Net(String), Other(String), Cancel }
use Err_ as E;

/// Một kênh mà cookie này vào được.
#[derive(Clone)]
pub struct Acc { jar: usize, pub user: u32, page: Option<String>, pub name: String, pub handle: String, chan: String, cfg: usize, /// trang Studio trong cfg đúng là của kênh này
    mine: bool, tried: bool }
impl Acc {
    /// tên cố định của kênh trong cài đặt; hai kênh trùng tên vẫn khác nhau
    pub fn key(&self) -> String { if !self.handle.is_empty() { self.handle.clone() } else if let Some(p) = &self.page { p.clone() } else { format!("{}#{}", self.name, self.user) } }
    fn is(&self, k: &str) -> bool { k == self.key() || k == self.chan || k.eq_ignore_ascii_case(&self.handle) || k == self.name }
    fn label(&self) -> String { if self.handle.is_empty() { self.name.clone() } else { format!("{} ({})", self.name, self.handle) } }
}
/// Dữ liệu trang Studio của một tài khoản Google.
struct Cfg { ctx: Value, key: String, eats: String, id: String }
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
fn page(j: &Jar, host: &str, path: &str, user: u32, pg: Option<&str>) -> Result<String, E> {
    let (mut host, mut path) = (host.to_string(), path.to_string());
    let a = crate::http::api();
    for _ in 0..6 {
        let u = format!("{}{path}", base(&host));
        let mut q = a.get(&u).header("Cookie", j.header(&host, path.split('?').next().unwrap_or("/"), true)).header("X-Goog-AuthUser", user.to_string()).header("Accept-Language", "en-US,en;q=0.9");
        if let Some(p) = pg { q = q.header("X-Goog-PageId", p); }
        let mut r = q.call().map_err(net)?;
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

/// Một kênh trong menu đổi tài khoản của YouTube. page: mã trang của kênh phụ.
#[derive(Debug, PartialEq, Clone, Default)]
struct Item { user: u32, page: Option<String>, name: String, handle: String, chan: String }
fn switcher(text: &str) -> Vec<Item> {
    let t = text.trim_start().trim_start_matches(")]}'").trim_start();
    let Ok(v) = serde_json::from_str::<Value>(t) else { return vec![] };
    let mut o: Vec<Item> = vec![];
    walk(&v, &mut |m| {
        let Some(a) = m.get("accountItem").or(m.get("accountItemRenderer")) else { return };
        let (mut user, mut pg, mut chan) = (None, None, String::new());
        walk(a, &mut |k| {
            if let Some(u) = k.get("signinUrl").and_then(Value::as_str) {
                let q = |n: &str| u.split(['?', '&']).find_map(|x| x.strip_prefix(n)).map(String::from);
                user = user.take().or_else(|| q("authuser=").and_then(|x| x.parse::<u32>().ok()));
                pg = pg.take().or_else(|| q("pageid=").filter(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit())));
            }
            if let Some(p) = k.get("pageId").and_then(Value::as_str) { pg = Some(p.to_string()); }
            // mã kênh có khi nằm ở đây, thiếu phần UC ở đầu; dạng khác thì bỏ qua
            if let Some(c) = k.get("clientCacheKey").and_then(Value::as_str).map(|c| format!("UC{c}")).filter(|c| is_chan(c)) { chan = c; }
        });
        if let Some(u) = user { if a["hasChannel"] != false && !o.iter().any(|x| x.user == u && x.page == pg) { o.push(Item { user: u, page: pg, name: label(&a["accountName"]), handle: Some(label(&a["channelHandle"])).filter(|h| h.starts_with('@')).unwrap_or_default(), chan }); } }
    });
    o
}
fn is_chan(c: &str) -> bool { c.len() == 24 && c.starts_with("UC") && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') }

fn open_state() -> Result<State, E> {
    SAID.lock().unwrap_or_else(|e| e.into_inner()).clear();
    let mut s = State { at: now(), jars: cookies::all(), ..Default::default() };
    if s.jars.is_empty() { return Err(E::NoCookies); }
    let mut nets = None;
    for ji in 0..s.jars.len() {
        let j = &s.jars[ji];
        if !j.signed_in() { continue; }
        let sw = page(j, "www.youtube.com", "/getAccountSwitcherEndpoint", 0, None).map(|t| switcher(&t)).unwrap_or_default();
        let mut users: Vec<u32> = sw.iter().map(|x| x.user).collect();
        users.sort(); users.dedup();
        let known = !users.is_empty();
        // không đọc được menu thì dò lần lượt 0, 1, 2… tới khi hết
        if !known { users = (0..10).collect(); }
        for u in users {
            let name = || sw.iter().find(|x| x.user == u && x.page.is_none()).map(|x| x.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| t!("tài khoản số {}", "account {}"; u + 1));
            let c = match page(j, "studio.youtube.com", &format!("/?authuser={u}"), u, None) {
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
            s.cfgs.push(Cfg { ctx: c["INNERTUBE_CONTEXT"].clone(), key: g("INNERTUBE_API_KEY"), eats: g("EATS"), id });
            let cfg = s.cfgs.len() - 1;
            let own = Some(g("DELEGATED_SESSION_ID")).filter(|x| !x.is_empty());
            let mut mine: Vec<Acc> = sw.iter().filter(|x| x.user == u).map(|x| { let m = x.page == own; Acc { jar: ji, user: u, page: x.page.clone(), name: x.name.clone(), handle: x.handle.clone(), chan: if m { g("CHANNEL_ID") } else { x.chan.clone() }, cfg, mine: m, tried: m } }).collect();
            if !mine.iter().any(|a| a.page == own) { mine.insert(0, Acc { jar: ji, user: u, page: own, name: name(), handle: String::new(), chan: g("CHANNEL_ID"), cfg, mine: true, tried: true }); }
            s.accs.extend(mine);
        }
    }
    if s.accs.is_empty() { return Err(nets.map(E::Net).unwrap_or(E::SignedOut)); }
    let names = s.accs.iter().map(Acc::label).collect::<Vec<_>>().join(", ");
    log(t!("Studio: vào được {} kênh ({names})", "Studio: {} channels available ({names})"; s.accs.len()));
    if !s.out.is_empty() { let l = s.out.join(", "); log(t!("  ! Đã bị đăng xuất, cần đăng nhập lại trong trình duyệt: {l}", "  ! Signed out, sign in again in the browser: {l}")); }
    Ok(s)
}

/// Kênh phụ dùng chung tài khoản Google với kênh chính nhưng Studio của nó có thông tin riêng:
/// mở đúng trang Studio của kênh đó một lần, trước khi hỏi lần đầu.
fn prepare(s: &mut State, i: usize) -> Result<(), E> {
    if s.accs[i].tried { return Ok(()); }
    s.accs[i].tried = true;
    let a = s.accs[i].clone();
    let j = &s.jars[a.jar];
    let mut chan = a.chan.clone();
    if chan.is_empty() && !a.handle.is_empty() {
        let h: String = a.handle.bytes().map(|b| if b.is_ascii_alphanumeric() || b"@-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
        match page(j, "www.youtube.com", &format!("/{h}"), a.user, None) { Ok(t) => chan = t.split("\"externalId\":\"").nth(1).and_then(|x| x.split('"').next()).filter(|c| is_chan(c)).unwrap_or("").into(), Err(e @ E::Net(_)) => return Err(e), Err(_) => {} }
    }
    let path = if chan.is_empty() { format!("/?authuser={}", a.user) } else { format!("/channel/{chan}?authuser={}", a.user) };
    let c = match page(j, "studio.youtube.com", &path, a.user, a.page.as_deref()) { Ok(h) => ytcfg(&h), Err(e @ E::Net(_)) => return Err(e), Err(_) => Value::Null };
    let g = |k: &str| c[k].as_str().unwrap_or("").to_string();
    let (got, pg) = (g("CHANNEL_ID"), g("DELEGATED_SESSION_ID"));
    if c["INNERTUBE_CONTEXT"].is_object() && c["LOGGED_IN"] != false && pg == a.page.as_deref().unwrap_or("") && !got.is_empty() && (chan.is_empty() || chan == got) {
        chan = got.clone();
        s.cfgs.push(Cfg { ctx: c["INNERTUBE_CONTEXT"].clone(), key: g("INNERTUBE_API_KEY"), eats: g("EATS"), id: format!("{}|{got}", g("DATASYNC_ID")) });
        (s.accs[i].cfg, s.accs[i].mine) = (s.cfgs.len() - 1, true);
    }
    s.accs[i].chan = chan;
    Ok(())
}
/// Mã uỷ quyền mà trang Studio gửi kèm: mã kênh và vai trò chủ kênh. Không phải mã bí mật.
fn delegation(chan: &str) -> String {
    let mut b = vec![0x12, chan.len() as u8];
    b.extend(chan.bytes());
    b.extend([0x2a, 2, 8, 8]);
    b64(&b)
}
fn b64(b: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    b.chunks(3).flat_map(|c| { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; (0..4).map(move |i| if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }) }).collect()
}
/// Phần "ai đang hỏi" của lệnh. Thông tin của kênh khác trên cùng tài khoản không được lẫn vào đây.
fn context(s: &State, a: &Acc, bare: bool) -> Value {
    let c = &s.cfgs[a.cfg];
    let mut x = c.ctx.clone();
    for k in ["user", "request"] { if !x[k].is_object() { x[k] = json!({}); } }
    let own = a.mine && !bare;
    if !own {
        for k in ["onBehalfOfUser", "delegationContext", "serializedDelegationContext"] { x["user"].as_object_mut().unwrap().remove(k); }
        for k in ["eats", "sessionInfo"] { x["request"].as_object_mut().unwrap().remove(k); }
    }
    if let Some(p) = &a.page { x["user"]["onBehalfOfUser"] = json!(p); }
    if !bare && !a.chan.is_empty() && x["user"]["delegationContext"].is_null() {
        x["user"]["delegationContext"] = json!({"externalChannelId": a.chan, "roleType": {"channelRoleType": "CREATOR_CHANNEL_ROLE_TYPE_OWNER"}});
        x["user"]["serializedDelegationContext"] = json!(delegation(&a.chan));
    }
    if own && !c.eats.is_empty() { x["request"]["eats"] = json!(c.eats); }
    x
}
/// Lời của Studio khi từ chối, bỏ mọi chuỗi dài trông như mã để không lọt vào nhật ký.
fn reason(v: &Value) -> String {
    let e = &v["error"];
    let mut l = vec![e["status"].as_str().unwrap_or("").to_string(), e["message"].as_str().unwrap_or("").to_string()];
    walk(&e["details"], &mut |m| for k in ["reason", "field", "description"] { if let Some(x) = m.get(k).and_then(Value::as_str) { l.push(x.into()); } });
    l.retain(|x| !x.is_empty()); l.dedup();
    let t: String = l.join(", ").split(' ').map(|w| if w.len() > 40 { "…" } else { w }).collect::<Vec<_>>().join(" ");
    t.chars().take(260).collect()
}
/// Một lệnh. Chỉ nhận lệnh đọc trong READS.
fn post(s: &State, a: &Acc, path: &str, mut body: Value, bare: bool) -> Result<Value, E> {
    assert!(READS.contains(&path));
    let (j, c) = (&s.jars[a.jar], &s.cfgs[a.cfg]);
    body["context"] = context(s, a, bare);
    let (cv, host) = (c.ctx["client"]["clientVersion"].as_str().unwrap_or("").to_string(), "studio.youtube.com");
    let p = format!("/youtubei/v1/{path}");
    let u = format!("{}{p}?alt=json{}", base(host), if c.key.is_empty() { String::new() } else { format!("&key={}", c.key) });
    std::thread::sleep(std::time::Duration::from_millis(350)); // đi từ từ, không dồn lệnh vào Studio
    let mut r = crate::http::api().post(&u).header("Cookie", j.header(host, &p, true)).header("Authorization", hash(j)).header("Origin", ORIGIN).header("X-Origin", ORIGIN).header("Referer", format!("{ORIGIN}/"))
        .header("X-Goog-AuthUser", a.user.to_string()).header("X-Youtube-Client-Name", "62").header("X-Youtube-Client-Version", cv).header("Content-Type", "application/json");
    if let Some(p) = &a.page { r = r.header("X-Goog-PageId", p); }
    if let Some(d) = body["context"]["user"]["serializedDelegationContext"].as_str() { r = r.header("X-Youtube-Delegation-Context", d); }
    let mut r = r.send(body.to_string()).map_err(net)?;
    let st = r.status().as_u16();
    let v: Value = r.body_mut().with_config().limit(60 << 20).read_to_string().map_err(net).map(|t| serde_json::from_str(&t).unwrap_or(Value::Null))?;
    answer(st, v)
}
fn answer(st: u16, v: Value) -> Result<Value, E> { match st { 200 => Ok(v), 401 => Err(E::SignedOut), _ => Err(E::Http(st, reason(&v))) } }

/// Cách viết lệnh đã được nhận lần trước, theo loại lệnh; lần sau hỏi cách đó trước.
static BEST: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
type Try = (&'static str, Value);
/// Hỏi Studio, lần lượt từng cách viết lệnh cho tới khi có cách được nhận. YouTube không công bố
/// khuôn của các lệnh này và từng đổi, nên không dựa vào một cách duy nhất.
/// tab: hỏi qua tiện ích, ngay trong trang Studio thật.
fn call(s: &State, a: &Acc, kind: usize, tries: Vec<Try>, tab: bool) -> Result<Value, E> {
    let n = tries.len();
    // thêm một cách cuối: lệnh đầu tiên với phần "ai đang hỏi" ít nhất
    let one = |i: usize| -> (Try, bool) { if i < n { (tries[i].clone(), false) } else { (tries[0].clone(), true) } };
    if tab {
        let r = s.jars[a.jar].relay.as_ref().ok_or(E::Other("relay".into()))?;
        let (st, v) = cookies::via_page(r, a.user, a.page.as_deref(), &a.chan, &tries.iter().map(|(p, b)| json!({"path": p, "body": b})).collect::<Vec<_>>()).ok_or(E::Other("relay".into()))?;
        return answer(st, v);
    }
    let b = BEST[kind].load(Relaxed).min(n);
    let mut last: Vec<(u16, String)> = vec![];
    for i in std::iter::once(b).chain((0..=n).filter(|i| *i != b)) {
        let ((p, body), bare) = one(i);
        match post(s, a, p, body, bare) {
            Ok(v) => { BEST[kind].store(i, Relaxed); return Ok(v); }
            Err(E::Http(c, m)) => { let cmd404 = c == 404 && p.starts_with("crowdsourcing"); if !cmd404 { if !last.contains(&(c, m.clone())) { last.push((c, m)); } if c != 400 && c != 404 { break; } } }
            Err(e) => return Err(e),
        }
    }
    // 400 nói được nhiều hơn 404
    let c = last.iter().map(|x| x.0).min().unwrap_or(404);
    Err(E::Http(c, last.into_iter().map(|(c, m)| format!("{c} {m}").trim().to_string()).collect::<Vec<_>>().join(" | ")))
}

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

/// Lỗi kèm: video này chắc chắn thuộc kênh đang hỏi.
type Miss = (E, bool);
/// Mỗi lời từ chối của một kênh chỉ ghi một lần, để nhật ký không dài lê thê khi có nhiều kênh, nhiều video.
static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());
fn refuse(a: &Acc, id: &str, cmd: &str, m: &str) {
    let k = format!("{}|{cmd}|{m}", a.key());
    let mut g = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if g.contains(&k) { return; }
    g.push(k);
    log(t!("  ! Studio ({}) từ chối lệnh {cmd} cho {id}: {m}", "  ! Studio ({}) refused {cmd} for {id}: {m}"; a.label()));
}
fn from_acc(s: &State, a: &Acc, id: &str, want: &str, tab: bool, mut sure: bool) -> Result<Found, Miss> {
    // may: có vẻ là chủ video nhưng chưa đối chiếu được mã kênh, nên vẫn hỏi tiếp các kênh khác
    let (mut title, mut may) = (String::new(), sure);
    if !sure {
        // video này có phải của kênh này không, luôn tiện lấy tên
        let ask = |m: Value| (READS[0], json!({"videoIds": [id], "failOnError": false, "mask": m}));
        match call(s, a, 0, vec![ask(json!({"videoId": true, "title": true, "channelId": true, "responseStatus": {"all": true}})), ask(json!({"videoId": true, "title": true, "channelId": true, "lengthSeconds": true})), ask(json!({"videoId": true, "title": true}))], tab) {
            Ok(v) => {
                // video của người khác vẫn có thể hiện trong câu trả lời, chỉ có mã mà không có thông tin
                let x = v["videos"].as_array().and_then(|l| l.iter().find(|x| x["videoId"] == id)).cloned().unwrap_or(Value::Null);
                let (t, c) = (x["title"].as_str().unwrap_or(""), x["channelId"].as_str().unwrap_or(""));
                if t.is_empty() && c.is_empty() || !c.is_empty() && !a.chan.is_empty() && c != a.chan { return Err((E::NotMine, false)); }
                (title, may, sure) = (t.into(), true, !c.is_empty() && c == a.chan);
            }
            Err(E::Http(403 | 404, _)) => return Err((E::NotMine, false)),
            Err(E::Http(_, m)) => refuse(a, id, "get_creator_videos", &m), // lệnh này hỏng thì vẫn thử hỏi thẳng phụ đề
            Err(e) => return Err((e, false)),
        }
    }
    let list = call(s, a, 1, vec![(READS[1], json!({"videoIds": [id]})), (READS[3], json!({"videoIds": [id]})), (READS[1], json!({"videoId": id}))], tab);
    let mut l = match &list {
        Ok(v) => tracks(v),
        Err(E::Http(c, m)) => { if may || *c != 403 && *c != 404 { refuse(a, id, "get_video_translations", m); } vec![] }
        Err(e) => return Err((e.clone(), sure)),
    };
    let listed = !l.is_empty();
    if may && !listed { if let Ok(v) = &list {
        // chỉ ghi tên các mục, để biết Studio có đổi khuôn câu trả lời không
        let mut k = vec![]; walk(v, &mut |m| for x in m.keys() { if k.len() < 24 && !k.contains(x) && !x.contains("racking") && x.len() < 40 { k.push(x.clone()); } });
        log(t!("  Studio ({}) trả về danh sách phụ đề trống cho {id} [{}]", "  Studio ({}) returned an empty caption list for {id} [{}]"; a.label(), k.join(" ")));
    } }
    if !listed {
        // Studio không cho danh sách: hỏi thẳng những phụ đề hay gặp
        for lang in [want, "vi", "en"].iter().take(if list.is_ok() && !want.is_empty() { 1 } else { 3 }).filter(|x| !x.is_empty()) { for kind in ["asr", ""] { if !l.iter().any(|t| t.lang == *lang && t.kind == kind) { l.push(Track { lang: lang.to_string(), kind: kind.into(), name: String::new(), segs: vec![] }); } } }
    }
    l.sort_by_key(|t| rank(t, want));
    let mut no: Option<(u16, String)> = None;
    for t in l {
        let mut sg = t.segs;
        if sg.is_empty() {
            let k = json!({"lang": t.lang, "kind": t.kind, "name": t.name});
            let tries = vec![(READS[2], json!({"videoId": id, "ttsTrackId": k, "userIntent": "USER_INTENT_EDIT_LATEST_DRAFT"})), (READS[2], json!({"videoId": id, "ttsTrackId": k})), (READS[2], json!({"videoId": id, "channelId": a.chan, "ttsTrackId": k}))];
            let read = |v: &Value| { let mut o = tracks(v).into_iter().map(|x| x.segs).find(|x| !x.is_empty()).unwrap_or_default(); walk(v, &mut |m| if o.is_empty() { if let Some(c) = m.get("captionSegments") { o = segs(&c["segments"]); } }); o };
            let plain = tries[1].clone();
            match call(s, a, 2, tries, tab) {
                Ok(v) => { sg = read(&v); if sg.is_empty() && listed { if let Ok(v) = call(s, a, 2, vec![plain], tab) { sg = read(&v); } } }
                Err(E::Http(c, m)) => { if no.as_ref().map(|n| n.0 != 400).unwrap_or(true) { no = Some((c, m)); } }
                Err(e) => return Err((e, sure)),
            }
        }
        if !sg.is_empty() { return Ok(Found { title, lang: t.lang, auto: t.kind.eq_ignore_ascii_case("asr"), segs: sg, who: a.name.clone() }); }
    }
    if let Some((c, m)) = &no { if (listed || list.is_err()) && (may || *c != 403 && *c != 404) { refuse(a, id, "get_captions_translation", m); } }
    Err((match (list, no) {
        // danh sách đọc được và thật sự không có gì
        (Ok(_), None) => if may { E::NoCaptions } else { E::NotMine },
        (Ok(_), Some(_)) if !listed => if may { E::NoCaptions } else { E::NotMine },
        (_, Some((c, m))) | (Err(E::Http(c, m)), None) => if may || c != 403 && c != 404 { E::Http(c, m) } else { E::NotMine },
        (Err(e), None) => e,
    }, sure))
}

/// Phụ đề của một video. keys: các kênh được chọn, trống là mọi kênh. Kênh vừa trúng lần trước được hỏi trước.
pub fn captions(id: &str, want: &str, keys: &[String], stop: &dyn Fn() -> bool) -> Result<Found, E> {
    let mut g = ST.lock().unwrap_or_else(|e| e.into_inner());
    for round in 0..2 {
        if g.as_ref().map(|s| now().saturating_sub(s.at) > 600).unwrap_or(true) { *g = None; *g = Some(open_state()?); }
        let s = g.as_mut().unwrap();
        let mut order: Vec<usize> = (0..s.accs.len()).filter(|i| keys.is_empty() || keys.iter().any(|k| s.accs[*i].is(k))).collect();
        if order.is_empty() { return Err(E::NoChannel); }
        if let Some(l) = s.last.filter(|l| order.contains(l)) { order.retain(|x| *x != l); order.insert(0, l); }
        // (kênh, lý do, chắc chắn là chủ video)
        let (mut bad, mut out): (Vec<(usize, E, bool)>, usize) = (vec![], 0);
        let mut told = vec![];
        for i in order.iter().copied() {
            if stop() { return Err(E::Cancel); }
            prepare(s, i)?;
            let r = from_acc(s, &s.accs[i], id, want, false, false);
            if let Err((e, _)) = &r {
                let why = match e { E::NotMine => t!("không có video này", "not its video"), E::NoCaptions => t!("có video, chưa có phụ đề", "has the video, no captions yet"), E::SignedOut => t!("đã đăng xuất", "signed out"), E::Http(c, _) => t!("từ chối, HTTP {c}", "refused, HTTP {c}"), _ => t!("lỗi mạng", "network error") };
                told.push(format!("{}: {why}", s.accs[i].label()));
            }
            match r {
                Ok(f) => { s.last = Some(i); return Ok(f); }
                Err((E::Net(e), _)) => return Err(E::Net(e)),
                Err((E::SignedOut, _)) => out += 1,
                Err((E::NotMine, _)) => {}
                Err((e, true)) => { s.last = Some(i); bad = vec![(i, e, true)]; break; }
                Err((e, _)) => bad.push((i, e, false)),
            }
        }
        let l = told.join("; ");
        log(t!("  {id}: đã hỏi {} kênh. {l}", "  {id}: asked {} channels. {l}"; told.len()));
        // Studio từ chối app: nhờ tiện ích hỏi ngay trong trang Studio thật, tối đa hai kênh
        for (i, e, sure) in bad.iter().take(2) {
            if !matches!(e, E::Http(..)) || s.jars[s.accs[*i].jar].relay.as_ref().is_none_or(|r| !cookies::can_page(r)) { continue; }
            if stop() { return Err(E::Cancel); }
            log(t!("  Hỏi lại qua tiện ích, trong trang Studio của {}", "  Asking again through the extension, in {}'s Studio page"; s.accs[*i].label()));
            if let Ok(f) = from_acc(s, &s.accs[*i], id, want, true, *sure) { s.last = Some(*i); return Ok(f); }
        }
        if let Some((_, e, _)) = bad.into_iter().next() { return Err(e); }
        // cookie đổi trong lúc chạy: lấy cookie mới từ tiện ích rồi thử lại đúng một lần
        if out > 0 && round == 0 { *g = None; continue; }
        return Err(if out == order.len() { E::SignedOut } else { E::NotMine });
    }
    Err(E::SignedOut)
}
/// Danh sách kênh của lần đọc gần nhất, nhớ trong cài đặt: (tên cố định, chữ hiện ra).
pub fn known() -> Vec<(String, String)> { crate::settings::get("sub_known").as_array().into_iter().flatten().filter_map(|x| Some((x[0].as_str()?.into(), x[1].as_str()?.into()))).collect() }
/// Nút Kiểm tra tài khoản: số kênh vào được, hoặc lời giải thích.
pub fn accounts() -> Result<usize, String> {
    let r = open_state();
    let n = r.as_ref().map(|s| s.accs.len()).unwrap_or(0);
    match r {
        Ok(s) => {
            let l: Vec<Value> = s.accs.iter().map(|a| json!([a.key(), if a.handle.is_empty() && s.accs.iter().filter(|b| b.name == a.name).count() > 1 { format!("{} (#{})", a.name, a.user + 1) } else { a.label() }])).collect();
            crate::settings::set("sub_known", json!(l));
            *ST.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
            Ok(n)
        }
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
        let l: Vec<_> = switcher(&format!(")]}}'\n{v}")).into_iter().map(|x| (x.user, x.page, x.name)).collect();
        assert_eq!(l, [(0, None, "Kênh A".to_string()), (0, Some("123".into()), "Kênh phụ".into()), (1, None, "Kênh B".into())]);
        assert!(switcher("<html>").is_empty());
    }
    #[test]
    fn ma_uy_quyen() { assert_eq!(delegation("UCKdiEhba7eAdFWCr4eZLDTQ"), "EhhVQ0tkaUVoYmE3ZUFkRldDcjRlWkxEVFEqAggI"); } // chuỗi Studio thật từng gửi
    #[test]
    fn ly_do_khong_lo_ma() { assert_eq!(reason(&json!({"error": {"status": "INVALID_ARGUMENT", "message": format!("bad {}", "x".repeat(60)), "details": [{"fieldViolations": [{"field": "video_id"}]}]}})), "INVALID_ARGUMENT, bad … video_id"); }
    #[test]
    fn khong_lan_kenh() {
        let mut a = Acc { jar: 0, user: 0, page: Some("777".into()), name: "P".into(), handle: "@p".into(), chan: "UCp".into(), cfg: 0, mine: false, tried: true };
        let s = State { cfgs: vec![Cfg { ctx: json!({"client": {}, "user": {"delegationContext": {"externalChannelId": "UCa"}, "serializedDelegationContext": "a"}, "request": {"sessionInfo": {"token": "t"}}}), key: String::new(), eats: "e".into(), id: String::new() }], ..Default::default() };
        let x = context(&s, &a, false);
        assert_eq!((x["user"]["delegationContext"]["externalChannelId"].as_str(), x["user"]["onBehalfOfUser"].as_str(), x["request"].to_string().as_str()), (Some("UCp"), Some("777"), "{}"));
        a.mine = true;
        assert_eq!(context(&s, &a, false)["request"]["eats"], "e");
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
