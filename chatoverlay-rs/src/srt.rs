//! Phụ đề có giờ -> .srt, và đọc json3 của YouTube.
use serde_json::Value;
#[derive(Clone, Debug, PartialEq)]
pub struct Seg { pub at: i64, pub dur: i64, pub text: String }

fn tc(ms: i64) -> String { let ms = ms.max(0); format!("{:02}:{:02}:{:02},{:03}", ms / 3600000, ms / 60000 % 60, ms / 1000 % 60, ms % 1000) }
/// Dòng sau hiện ra thì dòng trước tắt, để phần mềm dựng và PewHauKy không thấy hai dòng chồng nhau.
pub fn write(l: &[Seg]) -> String {
    let mut l: Vec<Seg> = l.iter().filter_map(|s| { let t = clean(&s.text); (!t.is_empty()).then(|| Seg { text: t, ..s.clone() }) }).collect();
    l.sort_by_key(|s| s.at);
    let mut o = String::new();
    for i in 0..l.len() {
        let mut end = l[i].at + if l[i].dur > 0 { l[i].dur } else { 3000 };
        if let Some(n) = l.get(i + 1) { if n.at > l[i].at { end = end.min(n.at); } }
        o += &format!("{}\n{} --> {}\n{}\n\n", i + 1, tc(l[i].at), tc(end.max(l[i].at + 1)), l[i].text);
    }
    o
}
fn clean(t: &str) -> String { t.lines().map(|x| x.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n").replace("-->", "→") }
pub fn ms(v: &Value) -> Option<i64> { v.as_i64().or_else(|| v.as_f64().map(|x| x as i64)).or_else(|| v.as_str()?.parse::<f64>().ok().map(|x| x as i64)) }
pub fn json3(v: &Value) -> Vec<Seg> {
    v["events"].as_array().into_iter().flatten().filter(|e| e["aAppend"].is_null()).filter_map(|e| {
        let text: String = e["segs"].as_array()?.iter().filter_map(|s| s["utf8"].as_str()).collect();
        Some(Seg { at: ms(&e["tStartMs"])?, dur: ms(&e["dDurationMs"]).unwrap_or(0), text })
    }).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ra_srt() {
        let v: Value = serde_json::from_str(r#"{"events":[{"tStartMs":0,"dDurationMs":5000},{"tStartMs":1000,"dDurationMs":4000,"segs":[{"utf8":"xin"},{"utf8":" chào "}]},{"tStartMs":3000,"dDurationMs":10,"aAppend":1,"segs":[{"utf8":"\n"}]},{"tStartMs":3000,"dDurationMs":4000,"segs":[{"utf8":"dòng  hai\n\nba"}]}]}"#).unwrap();
        assert_eq!(write(&json3(&v)), "1\n00:00:01,000 --> 00:00:03,000\nxin chào\n\n2\n00:00:03,000 --> 00:00:07,000\ndòng hai\nba\n\n");
    }
}
