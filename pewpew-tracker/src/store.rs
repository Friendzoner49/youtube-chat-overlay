//! Dữ liệu của app: một tệp data.json trong %LOCALAPPDATA%\PewPewTracker.
//! Gồm: settings, myClips (danh sách phát đã làm mới), streams, marks (trạng thái tự đánh dấu, ghi chú).

use crate::util::{data_dir, log};
use serde_json::{json, Map, Value};
use std::sync::Mutex;

static DATA: Mutex<Option<Value>> = Mutex::new(None);
static DIRTY: Mutex<bool> = Mutex::new(false);

fn path() -> std::path::PathBuf {
    data_dir().join("data.json")
}

pub fn load() {
    let v = std::fs::read(path())
        .ok()
        .and_then(|d| serde_json::from_slice::<Value>(&d).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| json!({}));
    let mut v = v;
    for k in ["settings", "streams", "marks"] {
        if !v[k].is_object() {
            v[k] = json!({});
        }
    }
    *DATA.lock().unwrap() = Some(v);
}

pub fn get() -> Value {
    DATA.lock().unwrap().clone().unwrap_or_else(|| json!({}))
}

pub fn with<R>(f: impl FnOnce(&mut Value) -> R) -> R {
    // nhả DATA trước khi khoá DIRTY: flush() khoá DIRTY rồi mới đọc DATA, khoá ngược thứ tự sẽ treo khi quét song song
    let r = {
        let mut g = DATA.lock().unwrap();
        let v = g.get_or_insert_with(|| json!({}));
        f(v)
    };
    *DIRTY.lock().unwrap() = true;
    r
}

/// Gộp từng khoá con: {"settings":{..}, "marks":{date: {..}|null}}
pub fn patch(p: &Value) -> Result<(), String> {
    let Some(obj) = p.as_object() else { return Err("Dữ liệu không hợp lệ".into()) };
    with(|v| {
        for (k, val) in obj {
            if !matches!(k.as_str(), "settings" | "marks" | "prog") {
                continue;
            }
            let Some(src) = val.as_object() else { continue };
            if !v[k].is_object() {
                v[k] = Value::Object(Map::new());
            }
            let dst = v[k].as_object_mut().unwrap();
            for (kk, vv) in src {
                if vv.is_null() {
                    dst.remove(kk);
                } else {
                    dst.insert(kk.clone(), vv.clone());
                }
            }
        }
    });
    flush();
    Ok(())
}

pub fn flush() {
    let mut d = DIRTY.lock().unwrap();
    if !*d {
        return;
    }
    let v = get();
    let p = path();
    let tmp = p.with_extension("json.tmp");
    let res = std::fs::write(&tmp, serde_json::to_vec(&v).unwrap()).and_then(|_| std::fs::rename(&tmp, &p));
    match res {
        Ok(_) => *d = false,
        Err(e) => log(&format!("save error: {e}")),
    }
}

const DEFAULT_SRC: &str = "https://www.youtube.com/@PewPew/streams";

fn valid_date(d: &str) -> bool {
    let b = d.as_bytes();
    b.len() == 10 && b[4] == b'-' && b[7] == b'-' && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

fn short(v: &Value, max: usize) -> Value {
    match v.as_str() {
        Some(s) if !s.is_empty() => json!(s.chars().take(max).collect::<String>()),
        _ => Value::Null,
    }
}

/// Nhập file dữ liệu "pewpew-tracker-import".
/// Không xoá gì, không ghi đè ngày giờ đã lấy được bằng yt-dlp (rts/ts/ud).
pub fn import(f: &Value) -> Result<Value, String> {
    if f["format"].as_str() != Some("pewpew-tracker-import") {
        return Err("Đây không phải file dữ liệu của PewPew Tracker.".into());
    }
    let streams = f["streams"].as_array().cloned().unwrap_or_default();
    let n = streams.len() as i64;
    let mut ns = 0usize;
    let mut episodes: Vec<Value> = Vec::new();
    for e in f["episodes"].as_array().cloned().unwrap_or_default() {
        let links: Vec<Value> = e["links"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter(|l| l["id"].as_str().map(crate::ytdl::valid_id).unwrap_or(false))
                    .map(|l| json!({"id": l["id"], "min": l["min"].as_f64().unwrap_or(0.0), "channel": short(&l["channel"], 80), "note": short(&l["note"], 300)}))
                    .collect()
            })
            .unwrap_or_default();
        if links.is_empty() {
            continue;
        }
        let date = e["date"].as_str().filter(|d| valid_date(d));
        episodes.push(json!({
            "show": short(&e["show"], 80), "label": short(&e["label"], 120), "guest": short(&e["guest"], 120),
            "date": date, "approx": e["approx"].as_bool().unwrap_or(false), "dateNote": short(&e["dateNote"], 300), "links": links
        }));
    }
    let ne = episodes.len();
    // video trên kênh của bạn (tính là đã làm theo ngày ghi trong tiêu đề)
    let mine: Vec<Value> = f["myVideos"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|x| x["id"].as_str().map(crate::ytdl::valid_id).unwrap_or(false))
                .map(|x| {
                    let mut o = json!({"id": x["id"], "title": short(&x["title"], 300), "date": x["date"].as_str().filter(|d| valid_date(d))});
                    // ngày bạn đã hẹn giờ đăng video (video riêng tư/hẹn giờ)
                    if let Some(p) = x["pub"].as_str().filter(|d| valid_date(d)) {
                        o["pub"] = json!(p);
                    }
                    o
                })
                .collect()
        })
        .unwrap_or_default();
    let nm = mine.len();
    with(|v| {
        if !v["streams"].is_object() {
            v["streams"] = json!({});
        }
        for s in &streams {
            let Some(id) = s["id"].as_str().filter(|i| crate::ytdl::valid_id(i)) else { continue };
            let d = &mut v["streams"][id];
            if !d.is_object() {
                *d = json!({});
            }
            if d["t"].as_str().map(str::is_empty).unwrap_or(true) {
                d["t"] = short(&s["t"], 300);
            }
            if d["d"].is_null() && s["d"].is_number() {
                d["d"] = s["d"].clone();
            }
            if d["src"].as_str().map(str::is_empty).unwrap_or(true) {
                let src = s["src"].as_str().filter(|u| crate::ytdl::valid_yt_url(u)).unwrap_or(DEFAULT_SRC);
                d["src"] = json!(src);
            }
            if d["pos"].is_null() {
                let order = s["order"].as_i64().unwrap_or(n);
                d["pos"] = json!(100000 + (n - order));
            }
            d["idate"] = match s["date"].as_str().filter(|x| valid_date(x)) {
                Some(x) => json!(x),
                None => Value::Null,
            };
            d["ik"] = short(&s["dateKind"], 20);
            if s["geo"].as_bool() == Some(true) {
                d["geo"] = json!(true);
            }
            d["inote"] = short(&s["note"], 300);
            ns += 1;
        }
        v["extra"] = Value::Array(episodes);
        // danh sách đọc bằng yt-dlp (mới hơn) thì giữ nguyên
        // danh sách đọc bằng yt-dlp (mới hơn) thì giữ nguyên, chỉ thêm video còn thiếu
        // (ví dụ video trong danh sách phát Reup Full IRL không hiện ở tab Video)
        if nm > 0 {
            let empty = !v["myVideos"].as_array().map(|a| !a.is_empty()).unwrap_or(false);
            if empty {
                v["myVideos"] = Value::Array(mine);
                v["myVideosUpdated"] = json!(crate::util::now_secs());
                v["myVideosFromFile"] = json!(true);
            } else if let Some(cur) = v["myVideos"].as_array_mut() {
                let have: std::collections::HashSet<String> =
                    cur.iter().filter_map(|x| x["id"].as_str().map(String::from)).collect();
                for m in mine {
                    if m["id"].as_str().map(|i| !have.contains(i)).unwrap_or(false) {
                        cur.push(m);
                    } else if m["pub"].is_string() {
                        // video đã có: chỉ cập nhật ngày hẹn giờ đăng
                        if let Some(o) = cur.iter_mut().find(|x| x["id"] == m["id"]) {
                            o["pub"] = m["pub"].clone();
                        }
                    }
                }
            }
        }
        // trạng thái bạn đã xác nhận (ví dụ "đã làm buổi sông Hồng"): chỉ thêm, không ghi đè cái bạn tự đánh dấu
        if let Some(mk) = f["marks"].as_object() {
            if !v["marks"].is_object() {
                v["marks"] = json!({});
            }
            for (k, m) in mk {
                let ok_key = valid_date(k) || (k.starts_with("show:") && k.len() < 140);
                let s = m["s"].as_str().unwrap_or("");
                if ok_key && matches!(s, "done" | "skip") && v["marks"][k.as_str()].is_null() {
                    v["marks"][k.as_str()] = json!({"s": s, "note": short(&m["note"], 200)});
                }
            }
        }
        v["importInfo"] = json!({"at": crate::util::now_secs(), "made": short(&f["made"], 20), "streams": ns, "episodes": ne, "myVideos": nm});
    });
    flush();
    Ok(json!({"ok": true, "streams": ns, "episodes": ne, "myVideos": nm}))
}
