//! Đọc file .live_chat.json, xếp hàng tin nhắn, kiểm tra chat và video có cùng buổi live.
//! Chat parsing, message scheduling and the chat/video pairing check.
use crate::{pil::Rgba, util};
use regex::Regex;
use serde_json::Value;
use std::{collections::HashSet, path::Path, sync::OnceLock};
use unicode_normalization::UnicodeNormalization;

macro_rules! re { ($s:expr) => {{ static R: OnceLock<Regex> = OnceLock::new(); R.get_or_init(|| Regex::new($s).unwrap()) }}; }

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Kind { #[default] Text, Paid, Sticker, Member }
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Role { #[default] None, Member, Moderator, Owner }
#[derive(Clone, Debug)]
pub enum Run { Text(String), Emoji { url: String, alt: String, custom: bool } }

#[derive(Clone, Debug, Default)]
pub struct Msg {
    pub kind: Kind, pub id: String, pub t: f64, pub ts: i64, pub channel: String, pub author: String, pub avatar: String,
    pub role: Role, pub verified: bool, pub badge: String, pub runs: Vec<Run>, pub amount: String, pub sticker: String,
    pub header_bg: Rgba, pub body_bg: Rgba, pub header_fg: Rgba, pub amount_fg: Rgba, pub body_fg: Rgba, pub dim: bool, pub show: f64,
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
fn nfc(t: &str) -> String { t.nfc().collect() }
fn int(v: &Value) -> Option<i64> { v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())) }
fn color(v: &Value, d: Rgba) -> Rgba { match int(v) { Some(v) => [(v >> 16) as u8, (v >> 8) as u8, v as u8, (v >> 24) as u8], None => d } }
fn upsize(url: &str, px: i32) -> String {
    let u = if url.starts_with("//") { format!("https:{url}") } else { url.to_string() };
    let u = re!(r"=s\d+-").replace_all(&u, format!("=s{px}-"));
    re!(r"=w\d+-h\d+-").replace_all(&u, format!("=w{px}-h{px}-")).into_owned()
}
fn thumb(v: &Value, px: i32) -> String { v["thumbnails"].as_array().and_then(|a| a.last()).map(|t| upsize(s(t, "url"), px)).unwrap_or_default() }
fn alt(e: &Value) -> String { if e["isCustomEmoji"] == true { e["shortcuts"][0].as_str().unwrap_or("").into() } else { s(e, "emojiId").into() } }
fn runs(v: &Value) -> Vec<Run> {
    if let Some(t) = v["simpleText"].as_str() { return vec![Run::Text(nfc(t))]; }
    v["runs"].as_array().into_iter().flatten().filter_map(|r| {
        if let Some(t) = r["text"].as_str() { return Some(Run::Text(nfc(t))); }
        let e = &r["emoji"];
        e.is_object().then(|| Run::Emoji { url: thumb(&e["image"], 96), alt: alt(e), custom: e["isCustomEmoji"] == true })
    }).collect()
}
fn text(v: &Value) -> String {
    nfc(&runs(v).iter().map(|r| match r { Run::Text(t) => t.as_str(), Run::Emoji { alt, .. } => alt }).collect::<String>())
}
fn author(v: &Value, m: &mut Msg) {
    m.author = text(&v["authorName"]);
    m.avatar = thumb(&v["authorPhoto"], 128);
    m.channel = s(v, "authorExternalChannelId").into();
    for b in v["authorBadges"].as_array().into_iter().flatten() {
        let b = &b["liveChatAuthorBadgeRenderer"];
        match b["icon"]["iconType"].as_str().unwrap_or("") {
            "OWNER" => m.role = Role::Owner,
            "MODERATOR" => if m.role != Role::Owner { m.role = Role::Moderator },
            "VERIFIED" | "CHECK_CIRCLE_THICK" | "CHECK" => m.verified = true,
            _ if b["customThumbnail"].is_object() => {
                let u = thumb(&b["customThumbnail"], 64);
                if !u.is_empty() { m.badge = u; }
                if m.role == Role::None { m.role = Role::Member; }
            }
            _ => {}
        }
    }
}
fn item(v: &Value) -> Option<Msg> {
    let green = |m: &mut Msg| { m.header_bg = [15, 157, 88, 255]; m.body_bg = [11, 128, 67, 255]; m.header_fg = [255, 255, 255, 190]; };
    for (k, v) in v.as_object()? {
        if !v.is_object() { continue; }
        let mut m = Msg { header_bg: [208, 0, 0, 255], body_bg: [230, 33, 23, 255], header_fg: [255, 255, 255, 180], amount_fg: [255; 4], body_fg: [255; 4], ..Default::default() };
        match k.as_str() {
            "liveChatTextMessageRenderer" => { author(v, &mut m); m.runs = runs(&v["message"]); }
            "liveChatPaidMessageRenderer" => {
                m.kind = Kind::Paid;
                author(v, &mut m);
                m.runs = runs(&v["message"]);
                m.amount = text(&v["purchaseAmountText"]);
                m.header_bg = color(&v["headerBackgroundColor"], m.header_bg);
                m.body_bg = color(&v["bodyBackgroundColor"], m.body_bg);
                m.header_fg = color(&v["authorNameTextColor"], m.header_fg);
                m.amount_fg = color(&v["headerTextColor"], m.amount_fg);
                m.body_fg = color(&v["bodyTextColor"], m.body_fg);
            }
            "liveChatPaidStickerRenderer" => {
                m.kind = Kind::Sticker;
                author(v, &mut m);
                m.amount = text(&v["purchaseAmountText"]);
                m.sticker = thumb(&v["sticker"], 144);
                let b = if int(&v["backgroundColor"]).unwrap_or(0) != 0 { &v["backgroundColor"] } else { &v["moneyChipBackgroundColor"] };
                m.header_bg = color(b, [0, 184, 212, 255]);
                m.body_bg = m.header_bg;
                m.header_fg = color(&v["authorNameTextColor"], [255, 255, 255, 180]);
                m.amount_fg = color(&v["moneyChipTextColor"], [255; 4]);
            }
            "liveChatMembershipItemRenderer" => {
                m.kind = Kind::Member;
                author(v, &mut m);
                m.runs = runs(&v["message"]);
                m.amount = [text(&v["headerPrimaryText"]), text(&v["headerSubtext"]), "Thành viên mới".into()].into_iter().find(|s| !s.is_empty()).unwrap();
                green(&mut m);
            }
            "liveChatSponsorshipsGiftPurchaseAnnouncementRenderer" => {
                m.kind = Kind::Member;
                let h = &v["header"]["liveChatSponsorshipsHeaderRenderer"];
                author(h, &mut m);
                if m.channel.is_empty() { m.channel = s(v, "authorExternalChannelId").into(); }
                m.amount = text(&h["primaryText"]);
                if m.amount.is_empty() { m.amount = "Tặng thành viên".into(); }
                green(&mut m);
            }
            "liveChatSponsorshipsGiftRedemptionAnnouncementRenderer" => { author(v, &mut m); m.runs = runs(&v["message"]); m.dim = true; }
            _ => continue,
        }
        m.id = s(v, "id").into();
        m.ts = int(&v["timestampUsec"]).unwrap_or(0);
        return Some(m);
    }
    None
}
/// JSON có nửa cặp thay thế (\ud83d lẻ) thì serde từ chối, Python thì không: thay bằng U+FFFD rồi đọc lại
fn json(l: &str) -> Option<Value> {
    if let Ok(v) = serde_json::from_str(l) { return Some(v); }
    let f = re!(r"(?i)\\ud[89ab][0-9a-f]{2}\\ud[c-f][0-9a-f]{2}|\\ud[89a-f][0-9a-f]{2}").replace_all(l, |c: &regex::Captures| if c[0].len() > 6 { c[0].to_string() } else { "\\ufffd".into() });
    serde_json::from_str(&f).ok()
}
/// (tin theo thứ tự thời gian, số tin đã bị xoá) / messages in time order and how many were deleted
pub fn load(path: &Path, log: &dyn Fn(String)) -> Result<(Vec<Msg>, usize), String> {
    let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let body = String::from_utf8_lossy(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw));
    let mut objs = if body.trim_start().starts_with('[') { json(&body).and_then(|v| match v { Value::Array(a) => Some(a), _ => None }).unwrap_or_default() } else { vec![] };
    if objs.is_empty() {
        let mut bad = 0;
        for l in body.lines().map(str::trim).filter(|l| !l.is_empty()) { match json(l) { Some(v) => objs.push(v), None => bad += 1 } }
        if bad > 0 { log(t!("  ! Bỏ qua {} dòng JSON bị lỗi", "  ! Skipped {} malformed JSON lines"; bad)); }
    }
    let (mut msgs, mut gone, mut ban, mut none) = (vec![], HashSet::new(), HashSet::new(), vec![]);
    for o in &objs {
        let r = &o["replayChatItemAction"];
        let r = if r.is_object() { r } else { o };
        let acts = match r["actions"].as_array() { Some(a) if !a.is_empty() => &a[..], _ if std::ptr::eq(r, o) => std::slice::from_ref(o), _ => &[] };
        let off = int(&r["videoOffsetTimeMsec"]);
        for a in acts {
            if a["addChatItemAction"].is_object() {
                if let Some(mut m) = item(&a["addChatItemAction"]["item"]) {
                    match off { Some(v) => m.t = v as f64 / 1000.0, None => none.push(msgs.len()) }
                    msgs.push(m);
                }
            }
            for k in ["markChatItemAsDeletedAction", "removeChatItemAction"] { if let Some(i) = a[k]["targetItemId"].as_str() { gone.insert(i.to_string()); } }
            for k in ["markChatItemsByAuthorAsDeletedAction", "removeChatItemByAuthorAction"] { if let Some(i) = a[k]["externalChannelId"].as_str() { ban.insert(i.to_string()); } }
        }
    }
    if !none.is_empty() {
        let t0 = msgs.iter().filter(|m| m.ts != 0).map(|m| m.ts).min().unwrap_or(0);
        for &i in &none { let m: &mut Msg = &mut msgs[i]; m.t = if m.ts != 0 { (m.ts - t0) as f64 / 1e6 } else { 0.0 }; }
        log(t!("  ! {} tin không có videoOffsetTimeMsec, dùng timestampUsec thay thế", "  ! {} messages have no videoOffsetTimeMsec, using timestampUsec instead"; none.len()));
    }
    let n = msgs.len();
    msgs.retain(|m| !gone.contains(&m.id) && !(ban.contains(&m.channel) && !m.channel.is_empty()));
    msgs.sort_by(|a, b| a.t.total_cmp(&b.t));
    let d = n - msgs.len();
    Ok((msgs, d))
}

/// Mốc giây của từng tin, đọc lướt cho trục thời gian. Chỉ dò chữ nên nhanh và không tốn bộ nhớ như `load`.
pub fn beat(path: &Path) -> Vec<f32> {
    use std::io::BufRead;
    let Ok(f) = std::fs::File::open(path) else { return vec![] };
    let mut o = vec![];
    let (mut r, mut l) = (std::io::BufReader::with_capacity(1 << 18, f), vec![]);
    let find = |h: &[u8], n: &[u8]| h.windows(n.len()).position(|w| w == n);
    loop {
        l.clear();
        if r.read_until(b'\n', &mut l).unwrap_or(0) == 0 { break; }
        const K: &[u8] = b"\"videoOffsetTimeMsec\"";
        if find(&l, b"\"addChatItemAction\"").is_none() || !["TextMessage", "PaidMessage", "PaidSticker", "Membership", "SponsorshipsGift"].iter().any(|k| find(&l, format!("liveChat{k}").as_bytes()).is_some()) { continue; }
        // mốc nằm ở cuối dòng
        let Some(i) = l.windows(K.len()).rposition(|w| w == K) else { continue };
        let n: String = l[i + K.len()..].iter().skip_while(|c| !c.is_ascii_digit() && **c != b'-').take_while(|c| c.is_ascii_digit() || **c == b'-').map(|c| *c as char).collect();
        if let Ok(v) = n.parse::<f64>() { o.push((v / 1000.0) as f32); }
    }
    // khuôn khác (mảng JSON, thiếu mốc): đọc đủ như lúc xuất
    if o.is_empty() { o = load(path, &|_| {}).map(|m| m.0.iter().map(|m| m.t as f32).collect()).unwrap_or_default(); }
    o.sort_by(f32::total_cmp);
    o
}

/// Mỗi tin hiện sau tin trước ít nhất `gap` giây; đợt dồn được dàn đều quanh mốc thật (trung bình lượt xuôi và lượt ngược).
/// Returns (max late, max early).
pub fn schedule(m: &mut [Msg], min_gap: f64, anim: f64, max_lag: f64, offset: f64) -> (f64, f64) {
    let gap = min_gap.max(0.05);
    let fast = (gap.min(anim) / 2.5).max(0.06);
    let base: Vec<f64> = m.iter().map(|m| m.t + offset).collect();
    let mut prev = -1e18;
    let fwd: Vec<f64> = base.iter().map(|&b| { let g = if prev + gap - b <= max_lag { gap } else { fast }; prev = b.max(prev + g); prev }).collect();
    let mut nxt = 1e18;
    let (mut late, mut early) = (0f64, 0f64);
    for i in (0..m.len()).rev() {
        let g = if base[i] - (nxt - gap) <= max_lag { gap } else { fast };
        nxt = base[i].min(nxt - g);
        m[i].show = (fwd[i] + nxt) / 2.0;
        late = late.max(m[i].show - base[i]);
        early = early.max(base[i] - m[i].show);
    }
    (late, early)
}

// ---------------------------------------------------------------- ngày tháng
type Day = (i64, u32, u32);
/// số ngày từ 1970 -> (năm, tháng, ngày) (Howard Hinnant)
pub fn civil(z: i64) -> Day {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m as u32, (doy - (153 * mp + 2) / 5 + 1) as u32)
}
fn valid(y: i64, m: u32, d: u32) -> bool {
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    (1..=12).contains(&m) && d >= 1 && d <= [31, 28 + leap as u32, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m as usize - 1]
}
fn base_name(p: &str) -> &str { p.rsplit(['/', '\\']).next().unwrap_or(p) }
/// 230917, 2309111 (ngày + số phần), 20230917, 2023-09-17, 17⧸09⧸2023…
fn name_date(p: &str) -> Option<Day> {
    let n = re!(r"(\.live_chat)?\.[^.]+$").replace(base_name(p), "").into_owned();
    for (r, k) in [(re!(r"(?:^|\D)(20\d{2})[-_.]?(\d{2})[-_.]?(\d{2})(?:\D|$)"), 0), (re!(r"(?:^|\D)(\d{1,2})[⧸/._-](\d{1,2})[⧸/._-](20\d{2})(?:\D|$)"), 1), (re!(r"^(\d{2})(\d{2})(\d{2})(?:\d{1,2})?(?:\D|$)"), 2)] {
        let Some(c) = r.captures(&n) else { continue };
        let v = |i: usize| c[i].parse::<u32>().unwrap_or(0);
        let (y, m, d) = match k { 0 => (v(1), v(2), v(3)), 1 => (v(3), v(2), v(1)), _ => (2000 + v(1), v(2), v(3)) };
        if valid(y as i64, m, d) { return Some((y as i64, m, d)); }
    }
    None
}
fn name_id(p: &str) -> Option<String> { re!(r"\[([A-Za-z0-9_-]{11})\]").captures(base_name(p)).map(|c| c[1].to_string()) }
pub fn tenths(s: f64) -> String {
    let s = s.max(0.0);
    let (h, m, r) = ((s / 3600.0) as i64, (s % 3600.0 / 60.0) as i64, s % 60.0);
    if h > 0 { format!("{h}:{m:02}:{r:04.1}") } else { format!("{m}:{r:04.1}") }
}
/// Dấu hiệu chat và video thuộc hai buổi live khác nhau / signs that chat and video are from different streams
pub fn mismatch(chat: &str, video: &str, msgs: &[Msg], vdur: f64) -> Vec<String> {
    let mut why = vec![];
    let last = msgs.last().map(|m| m.t).unwrap_or(0.0);
    let (c, v) = (tenths(last), tenths(vdur));
    if vdur > 0.0 && last > vdur + 120.0 { why.push(t!("• Tin chat cuối ở mốc {}, nhưng video chỉ dài {}.", "• The last chat message is at {}, but the video is only {} long."; c, v)); }
    else if vdur > 1800.0 && last < vdur * 0.5 { why.push(t!("• Chat kết thúc ở mốc {} nhưng video dài {} (chat chỉ phủ {}% video).", "• The chat ends at {} but the video is {} long (chat covers only {}% of it)."; c, v, (last / vdur * 100.0) as i32)); }
    // giờ bắt đầu = giờ gửi thật − mốc trong video (trung vị); chưa biết múi giờ người phát nên nhận mọi ngày từ UTC−12 đến UTC+14
    let mut st: Vec<f64> = msgs.iter().filter(|m| m.ts != 0).map(|m| m.ts as f64 / 1e6 - m.t).collect();
    st.sort_by(|a, b| a.total_cmp(b));
    let show = |d: Day| format!("{:02}/{:02}/{}", d.2, d.1, d.0);
    let (vd, cd) = (name_date(video), name_date(chat));
    if !st.is_empty() {
        let t0 = (st[(st.len() - 1) / 2] + st[st.len() / 2]) / 2.0;
        let days: Vec<Day> = (-12..15).map(|h| civil(((t0 + h as f64 * 3600.0) / 86400.0).floor() as i64)).collect();
        let l = t0 as i64 + util::utc_offset(t0 as i64);
        let at = format!("{:02}:{:02} {}", l.rem_euclid(86400) / 3600, l.rem_euclid(3600) / 60, show(civil(l.div_euclid(86400))));
        if let Some(d) = vd.filter(|d| !days.contains(d)) { why.push(t!("• Chat là của buổi live bắt đầu lúc {} (giờ máy này), nhưng tên video ghi ngày {}.", "• The chat is from a stream that started at {} (this PC's time), but the video name says {}."; at, show(d))); }
        if let Some(d) = cd.filter(|d| !days.contains(d)) { why.push(t!("• Chat là của buổi live bắt đầu lúc {} (giờ máy này), nhưng tên file chat ghi ngày {}.", "• The chat is from a stream that started at {} (this PC's time), but the chat file name says {}."; at, show(d))); }
    }
    if let (Some(a), Some(b)) = (cd, vd) { if a != b { why.push(t!("• Tên file chat ghi ngày {}, tên video ghi ngày {}.", "• The chat file name says {}, the video name says {}."; show(a), show(b))); } }
    if let (Some(a), Some(b)) = (name_id(chat), name_id(video)) { if a != b { why.push(t!("• Mã video YouTube trong tên file khác nhau: chat [{}], video [{}].", "• Different YouTube video IDs in the file names: chat [{}], video [{}]."; a, b)); } }
    why
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ngay_trong_ten() {
        assert_eq!(name_date("230917 abc.mkv"), Some((2023, 9, 17)));
        assert_eq!(name_date("2309111.live_chat.json"), Some((2023, 9, 11)));
        assert_eq!(name_date("Live 17⧸09⧸2023 x.mp4"), Some((2023, 9, 17)));
        assert_eq!(name_date("x 2023-09-17.mp4"), Some((2023, 9, 17)));
        assert_eq!(name_date("231399 x.mp4"), None);
        assert_eq!(civil(19617), (2023, 9, 17));
    }
    #[test]
    fn nua_cap_thay_the() { assert_eq!(json(r#"{"a":"x\ud83dy\ud83d\ude00"}"#).unwrap()["a"], "x\u{fffd}y😀"); }
}
