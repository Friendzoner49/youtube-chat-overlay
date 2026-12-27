//! App khác trên máy giao video qua auto-queue.json, app báo tiến độ qua auto-status.json (khuôn của bản 1.3.3).
use crate::jobs::{self, Job};
use crate::util::*;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;

const MAX: u32 = 2;
static ONE: Mutex<u64> = Mutex::new(0);
fn status() -> Value { let v = read_json(&data_dir().join("auto-status.json")); if v["items"].is_object() { v } else { json!({"items": {}}) } }
fn put(vid: &str, f: impl FnOnce(&mut Value)) {
    let _g = ONE.lock().unwrap();
    let mut s = status();
    let mut c = s["items"].get(vid).cloned().filter(Value::is_object).unwrap_or_else(|| json!({}));
    f(&mut c);
    c["at"] = json!(now());
    s["items"][vid] = c;
    s["at"] = json!(now());
    s["app"] = json!(VERSION);
    let _ = write_atomic(&data_dir().join("auto-status.json"), s.to_string().as_bytes());
}
/// Cửa sổ ChatOverlay bản cũ đang mở thì để nó tải, tránh hai app cùng tải một video.
fn old_open() -> bool {
    let v = read_json(&data_dir().join("link.json"));
    let (Some(p), Some(pid)) = (v["port"].as_u64().filter(|p| *p > 0 && *p < 65536), v["pid"].as_u64()) else { return false };
    pid != std::process::id() as u64 && std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], p as u16).into(), std::time::Duration::from_millis(400)).is_ok()
}
/// Danh sách app khác giao, đã kiểm: (mã, tên, thư mục, lần bấm thử lại)
fn queue() -> Option<Vec<(String, String, std::path::PathBuf, u64)>> {
    let v = read_json(&data_dir().join("auto-queue.json"));
    if v["enabled"] != true { return None; }
    Some(v["items"].as_array().into_iter().flatten().take(50).filter_map(|i| {
        let id = i["id"].as_str().filter(|s| s.len() == 11).and_then(video_id)?;
        let d = std::path::PathBuf::from(i["dir"].as_str()?);
        (d.is_absolute() && d.is_dir()).then(|| (id.clone(), i["title"].as_str().filter(|t| !t.is_empty()).unwrap_or(&id).chars().take(200).collect(), d, i["retry"].as_u64().unwrap_or(0)))
    }).collect())
}
/// mỗi 5 giây
pub fn tick() {
    static ON: AtomicBool = AtomicBool::new(false);
    let l = if old_open() { None } else { queue() };
    let Some(l) = l else {
        if ON.swap(false, Relaxed) && jobs::drop_auto(&[]) { log(t!("App giao việc đã tắt tự tải: dừng video đang tải, phần đã tải giữ lại để lần sau tải tiếp.", "The other app turned automatic download off: stopped the current video; the part kept resumes next time.")); }
        return;
    };
    ON.store(true, Relaxed);
    jobs::drop_auto(&l.iter().map(|x| x.0.clone()).collect::<Vec<_>>());
    let s = status();
    for (id, title, dir, retry) in l {
        let c = &s["items"][&id];
        let (state, at) = (c["state"].as_str().unwrap_or(""), c["at"].as_u64().unwrap_or(0));
        let fresh = matches!(state, "failed" | "retry") && retry > at;
        if !fresh && (matches!(state, "done" | "failed") || state == "retry" && now().saturating_sub(at) < 600) { continue; }
        jobs::add_auto(&id, &title, &dir, if fresh { 0 } else { c["tries"].as_u64().unwrap_or(0) as u32 });
    }
}
pub fn progress(j: &Job) {
    static LAST: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());
    let mut l = LAST.lock().unwrap();
    l.retain(|x| now() - x.1 < 2);
    if l.iter().any(|x| x.0 == j.id) { return; }
    l.push((j.id, now()));
    drop(l);
    let (t, p, ph) = (j.title.clone(), (j.pct.max(0.0) * 1000.0).round() / 10.0, j.phase.clone());
    put(&j.vid, |c| { c["state"] = json!("running"); c["pct"] = json!(p); c["phase"] = json!(ph); c["title"] = json!(t); c["err"] = json!(""); });
}
pub fn done(j: &Job) { let (f, m) = (j.files.clone(), j.msg.clone()); put(&j.vid, |c| { c["state"] = json!("done"); c["pct"] = json!(100); c["files"] = json!(f); c["chat_err"] = json!(m); }); }
/// true nếu còn được thử lại
pub fn failed(j: &Job, n: u32) -> bool { let e: String = j.msg.chars().take(300).collect(); put(&j.vid, |c| { c["state"] = json!(if n >= MAX { "failed" } else { "retry" }); c["tries"] = json!(n); c["err"] = json!(e); }); n < MAX }
/// Huỷ trong ChatOverlay: báo là lỗi hết lượt, để không tự nhận lại; app kia bấm thử lại thì vẫn được.
pub fn cancelled(j: &Job) { put(&j.vid, |c| { c["state"] = json!("failed"); c["tries"] = json!(MAX); c["err"] = json!(t!("Đã huỷ trong ChatOverlay", "Cancelled in ChatOverlay")); }); }
pub fn queued(j: &Job) { put(&j.vid, |c| { c["state"] = json!("queued"); }); }
