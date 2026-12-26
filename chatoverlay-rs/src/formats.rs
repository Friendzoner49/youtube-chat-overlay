//! Chọn định dạng hình và tiếng, đúng quy tắc của bản Python (choose_video_formats).
use serde_json::Value;

pub fn s<'a>(f: &'a Value, k: &str) -> &'a str { f[k].as_str().unwrap_or("") }
pub fn n(f: &Value, k: &str) -> f64 { f[k].as_f64().unwrap_or(0.0) }
fn none(f: &Value, k: &str) -> bool { matches!(f[k].as_str(), None | Some("none")) }
pub fn codec(f: &Value) -> &'static str {
    let v = s(f, "vcodec").to_lowercase();
    if v.starts_with("av01") { "av1" } else if v.starts_with("vp09") || v.starts_with("vp9") { "vp9" } else if v.starts_with("avc1") { "h264" } else { "" }
}
fn q(f: &Value) -> (f64, f64, f64) { (n(f, "height"), n(f, "fps"), n(f, "tbr")) }
pub fn premium(f: &Value) -> bool { s(f, "format_note").to_lowercase().contains("premium") }
pub fn desc(f: &Value) -> String {
    let fps = n(f, "fps").round() as i64;
    let h = if n(f, "height") > 0.0 { format!("{}", n(f, "height")) } else { "?".into() };
    format!("{h}p{} {}{} ({})", if fps > 30 { fps.to_string() } else { String::new() }, if codec(f).is_empty() { s(f, "vcodec") } else { codec(f) }, if premium(f) { " Premium" } else { "" }, s(f, "format_id"))
}
pub fn table(info: &Value) -> String {
    let mut o = String::from("  ID      EXT   RES        FPS  CODEC          SIZE / TBR");
    for f in info["formats"].as_array().into_iter().flatten() {
        if none(f, "vcodec") && none(f, "acodec") { continue; }
        let kind = if none(f, "acodec") { "video" } else if none(f, "vcodec") { "audio" } else { "v+a" };
        let res = if n(f, "height") > 0.0 { format!("{}x{}", n(f, "width"), n(f, "height")) } else { "audio only".into() };
        let sz = bytes(f);
        o += &format!("\n  {:<7} {:<5} {:<10} {:<4} {:<14} {} {}k {kind}", s(f, "format_id"), s(f, "ext"), res, if n(f, "fps") >= 1.0 { format!("{}", n(f, "fps") as i64) } else { String::new() }, s(f, if kind == "audio" { "acodec" } else { "vcodec" }), if sz > 0.0 { format!("{:.0}MB", sz / 1e6) } else { String::new() }, n(f, "tbr") as i64);
    }
    o
}
/// dung lượng YouTube ghi cho định dạng, 0 nếu không ghi
pub fn bytes(f: &Value) -> f64 { let a = n(f, "filesize"); if a > 0.0 { a } else { n(f, "filesize_approx") } }

#[derive(Clone, Debug, PartialEq)]
pub struct Choice { pub mode: &'static str, pub video: Option<Value>, pub audio: Option<Value>, pub container: &'static str, pub note: String }

/// phần tử lớn nhất đầu tiên, như max() của Python
fn best<'a, K: PartialOrd>(l: impl IntoIterator<Item = &'a Value>, k: impl Fn(&Value) -> K) -> Option<&'a Value> {
    let mut b: Option<(K, &Value)> = None;
    for f in l { let x = k(f); if b.as_ref().map(|b| x > b.0).unwrap_or(true) { b = Some((x, f)); } }
    b.map(|b| b.1)
}
/// kind: both | video | audio. Lỗi () nghĩa là không có định dạng nào tải được.
pub fn choose(info: &Value, max_h: f64, kind: &str, want_premium: bool) -> Result<Choice, ()> {
    let empty = vec![];
    let fmts = info["formats"].as_array().unwrap_or(&empty);
    let drm = |f: &Value| !matches!(f["has_drm"], Value::Null | Value::Bool(false));
    let ok = |f: &Value| !drm(f) && !premium(f) && s(f, "protocol") != "mhtml";
    let auds: Vec<&Value> = fmts.iter().filter(|f| ok(f) && none(f, "vcodec") && !none(f, "acodec") && !s(f, "format_id").contains("drc")).collect();
    let aq = |f: &Value| (n(f, "language_preference"), if n(f, "abr") != 0.0 { n(f, "abr") } else { n(f, "tbr") });
    let m4a: Vec<&Value> = auds.iter().copied().filter(|f| s(f, "ext") == "m4a").collect();
    if kind != "video" && auds.is_empty() { return Err(()); }
    if kind == "audio" {
        let a = best(if m4a.is_empty() { auds.clone() } else { m4a.clone() }, aq);
        let note = if m4a.is_empty() { t!("  ! Video này không có bản m4a (AAC), lấy bản tiếng tốt nhất còn lại; phần mềm dựng có thể không đọc được.", "  ! This video has no m4a (AAC) track, using the best other audio; some editors may not read it.") } else { String::new() };
        return Ok(Choice { mode: "audio", video: None, audio: a.cloned(), container: "", note });
    }
    let vonly = |f: &Value| !codec(f).is_empty() && none(f, "acodec") && n(f, "height") > 0.0 && !drm(f);
    fn capped(v: Vec<&Value>, max_h: f64) -> Vec<&Value> {
        let sdr: Vec<&Value> = v.iter().copied().filter(|f| matches!(f["dynamic_range"].as_str(), None | Some("") | Some("SDR"))).collect();
        let v = if sdr.is_empty() { v } else { sdr };
        if max_h <= 0.0 || v.is_empty() { return v; }
        let low: Vec<&Value> = v.iter().copied().filter(|f| n(f, "height") <= max_h).collect();
        if !low.is_empty() { return low; }
        let m = v.iter().map(|f| n(f, "height")).fold(f64::MAX, f64::min);
        v.into_iter().filter(|f| n(f, "height") == m).collect()
    }
    let prem = capped(fmts.iter().filter(|f| want_premium && vonly(f) && premium(f)).collect(), max_h);
    let vids = capped(fmts.iter().filter(|f| ok(f) && vonly(f)).collect(), max_h);
    if vids.is_empty() && prem.is_empty() { return Err(()); }
    let direct: Vec<&Value> = vids.iter().copied().filter(|f| !s(f, "protocol").contains("m3u8")).collect();
    let vids = if direct.is_empty() { vids } else { direct };
    let by: Vec<(&'static str, &Value)> = ["av1", "vp9", "h264"].into_iter().filter_map(|c| best(vids.iter().copied().filter(|f| codec(f) == c), q).map(|f| (c, f))).collect();
    let (mut mode, mut v, mut note) = ("", None, String::new());
    let top = by.iter().map(|b| q(b.1).0).fold(0.0, f64::max);
    if let Some(i) = by.iter().position(|b| q(b.1).0 == top) {
        (mode, v) = (by[i].0, Some(by[i].1));
        if i > 0 {
            let up = |c: &str| c.to_uppercase().replace("H264", "H.264");
            let (c, a, m, w) = (up(by[0].0), desc(by[0].1), up(mode), desc(by[i].1));
            note = t!("   Có {c} nhưng thấp hơn ({a} so với {w}) → chọn {m} để giữ độ nét.", "   {c} exists but is lower quality ({a} vs {w}) → using {m} to keep the sharpness.");
        }
    }
    if let Some(p) = best(prem, q) { if by.is_empty() || q(p).0 >= top { (mode, v, note) = ("premium", Some(p), String::new()); } }
    if kind == "video" { return Ok(Choice { mode, video: v.cloned(), audio: None, container: "", note }); }
    let (a, container) = if mode != "vp9" && mode != "premium" && !m4a.is_empty() { (best(m4a, aq), "mp4") } else { (best(auds, aq), "mkv") };
    Ok(Choice { mode, video: v.cloned(), audio: a.cloned(), container, note })
}
impl Choice {
    pub fn converts(&self) -> bool { matches!(self.mode, "vp9" | "premium") }
    pub fn line(&self, want: &str) -> String {
        let a = self.audio.as_ref().map(|a| format!("{} {}k ({})", s(a, "ext"), n(a, "abr") as i64, s(a, "format_id"))).unwrap_or_default();
        let v = self.video.as_ref().map(desc).unwrap_or_default();
        let mut o = match (self.mode, want) {
            ("audio", _) => t!("▶ Chỉ tiếng: {a} → giữ nguyên chất lượng gốc, không đổi mã.", "▶ Audio only: {a} → original quality, not re-encoded."),
            (_, "video") if self.converts() => t!("▶ Chỉ hình: {v} → sẽ đổi sang H.264 (_final.mp4)", "▶ Video only: {v} → will be converted to H.264 (_final.mp4)"),
            (_, "video") => t!("▶ Chỉ hình: {v} → giữ nguyên, không đổi mã", "▶ Video only: {v} → kept as is, not re-encoded"),
            ("av1", _) => t!("▶ Chọn AV1: {v} + tiếng {a} → ghép lại, giữ nguyên.", "▶ Picked AV1: {v} + audio {a} → merged, kept as is."),
            ("vp9", _) => t!("▶ Không có AV1 phù hợp, chọn VP9: {v} + tiếng {a} → sẽ đổi sang H.264.", "▶ No suitable AV1, picked VP9: {v} + audio {a} → will be converted to H.264."),
            ("premium", _) => t!("▶ Có bản Premium, chọn: {v} + tiếng {a} → sẽ đổi sang H.264 (_final.mp4) cho DaVinci.", "▶ Premium format found, picked: {v} + audio {a} → will be converted to H.264 (_final.mp4) for DaVinci."),
            _ => t!("▶ Chọn H.264 (nét nhất hiện có): {v} + tiếng {a} → ghép lại, không đổi mã.", "▶ Picked H.264 (the sharpest available): {v} + audio {a} → merged, not re-encoded."),
        };
        if !self.note.is_empty() { o += "\n"; o += &self.note; }
        o
    }
}
