//! Gọi yt-dlp để đọc THÔNG TIN video (tiêu đề, ngày, thời lượng). Luôn kèm --skip-download:
//! app không bao giờ tải video về.

use crate::store;
use crate::util::{command, find_ytdlp, log, now_secs};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Job {
    pub state: String, // idle | running | done | error | cancelled
    pub kind: String,
    pub done: usize,
    pub total: usize,
    pub failed: usize,
    pub msg: String,
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);
static CHILDREN: Mutex<Vec<(u64, Child)>> = Mutex::new(Vec::new());
static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
static CANCEL: AtomicBool = AtomicBool::new(false);

pub fn job_json() -> Value {
    let j = JOB.lock().unwrap().clone();
    match j {
        None => json!({"state": "idle"}),
        Some(j) => json!({"state": j.state, "kind": j.kind, "done": j.done, "total": j.total, "failed": j.failed, "msg": j.msg}),
    }
}

fn set(f: impl FnOnce(&mut Job)) {
    if let Some(j) = JOB.lock().unwrap().as_mut() {
        f(j)
    }
}

pub fn cancel() {
    CANCEL.store(true, Ordering::SeqCst);
    for (_, c) in CHILDREN.lock().unwrap().iter_mut() {
        let _ = c.kill();
    }
}

/// Chỉ nhận link YouTube (không cho truyền tham số lạ vào yt-dlp).
pub fn valid_yt_url(u: &str) -> bool {
    let ok_prefix = ["https://www.youtube.com/", "https://youtube.com/", "https://m.youtube.com/"].iter().any(|p| u.starts_with(p));
    ok_prefix && u.len() < 300 && u.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:?=&%@".contains(c))
}

pub fn valid_id(id: &str) -> bool {
    id.len() == 11 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn ytdlp() -> Result<std::path::PathBuf, String> {
    let s = store::get();
    find_ytdlp(s["settings"]["ytdlp"].as_str())
        .ok_or_else(|| "Chưa tìm thấy yt-dlp.exe. Bấm \"Chọn yt-dlp.exe\" trong phần Cài đặt.".to_string())
}

fn base_cmd(exe: &std::path::Path) -> std::process::Command {
    let mut c = command(exe);
    c.args(["--ignore-config", "--skip-download", "--no-warnings", "--ignore-errors", "--no-progress", "--encoding", "utf-8", "--socket-timeout", "20"])
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c
}

fn start_job(kind: &str, total: usize) -> Result<(), String> {
    let mut g = JOB.lock().unwrap();
    if g.as_ref().map(|j| j.state == "running").unwrap_or(false) {
        return Err("Đang chạy một lần cập nhật khác, đợi xong rồi thử lại.".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    *g = Some(Job { state: "running".into(), kind: kind.into(), done: 0, total, failed: 0, msg: String::new() });
    Ok(())
}

fn finish(err: Option<String>) {
    let cancelled = CANCEL.load(Ordering::SeqCst);
    set(|j| {
        j.state = if cancelled {
            "cancelled".into()
        } else if err.is_some() && j.done == 0 {
            "error".into()
        } else {
            "done".into()
        };
        if let Some(e) = err {
            j.msg = e;
        }
    });
    store::flush();
}

/// Chạy một tiến trình yt-dlp, gọi on_line cho từng dòng stdout, trả về lỗi cuối cùng (nếu có).
fn run(cmd: std::process::Command, on_line: impl FnMut(&str)) -> Option<String> {
    run_mode(cmd, false, on_line)
}

/// Lý do ngắn, dễ hiểu cho thanh trạng thái.
fn reason(e: &str) -> &'static str {
    match classify(e) {
        "region" | "unavailable" => "bị chặn vùng, cần VPN",
        "net" => "lỗi mạng",
        "bot" => "YouTube đòi xác minh, thử lại sau",
        "private" => "riêng tư",
        _ => "yt-dlp báo lỗi",
    }
}

/// Phân loại lỗi yt-dlp thành trạng thái dễ hiểu.
pub fn classify(msg: &str) -> &'static str {
    let m = msg.to_lowercase();
    let has = |xs: &[&str]| xs.iter().any(|x| m.contains(x));
    if has(&["in your country", "not available in your country", "blocked it in your country", "geo restrict", "geo-restrict", "from your location"]) {
        "region"
    } else if has(&["private video"]) {
        "private"
    } else if has(&["confirm your age", "age-restricted", "age restricted", "inappropriate for some users"]) {
        "age"
    } else if has(&["members-only", "join this channel"]) {
        "members"
    } else if has(&["not a bot"]) {
        "bot"
    } else if has(&["has been removed", "no longer available", "account associated with this video has been terminated", "video has been removed"]) {
        "removed"
    } else if has(&["premieres in", "live event will begin", "this live event"]) {
        "upcoming"
    } else if has(&["requested format is not available", "no video formats"]) {
        "noformat"
    } else if has(&["unable to download", "timed out", "connection", "getaddrinfo", "network is unreachable", "ssl"]) {
        "net"
    } else if has(&["video unavailable"]) {
        // YouTube chỉ ghi "Video unavailable" cho video bị chặn theo vùng mà không nói rõ
        "unavailable"
    } else {
        "error"
    }
}

fn run_mode(mut cmd: std::process::Command, access: bool, mut on_line: impl FnMut(&str)) -> Option<String> {
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Some(format!("Không chạy được yt-dlp: {e}")),
    };
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let last_err: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let le = last_err.clone();
    let errs = std::thread::spawn(move || {
        for l in lossy_lines(err) {
            if l.starts_with("ERROR") {
                log(&l);
                *le.lock().unwrap() = Some(l.chars().take(300).collect());
                // "ERROR: [youtube] VIDEOID: lý do"
                if let Some(rest) = l.strip_prefix("ERROR: [youtube] ") {
                    let id: String = rest.chars().take(11).collect();
                    if valid_id(&id) && rest.get(11..).map(|r| r.starts_with(':')).unwrap_or(false) {
                        let kind = classify(&rest[12..]);
                        store::with(|v| {
                            if access {
                                let msg: String = rest[12..].trim().chars().take(200).collect();
                                v["access"][&id] = json!({"s": kind, "msg": msg, "at": now_secs()});
                            }
                            if v["streams"][&id].is_object() {
                                if kind == "region" || (access && kind == "unavailable" && v["streams"][&id]["geo"].as_bool() == Some(true)) {
                                    // bị chặn theo vùng: video vẫn còn, chỉ cần VPN
                                    v["streams"][&id]["geo"] = json!(true);
                                } else if !access && kind != "net" && kind != "bot" {
                                    v["streams"][&id]["err"] = json!(true);
                                }
                            }
                        });
                        if access {
                            set(|j| {
                                if j.kind == "check" {
                                    j.done += 1
                                }
                            });
                        }
                    }
                }
                if !access {
                    set(|j| j.failed += 1);
                }
            }
        }
    });
    let key = NEXT.fetch_add(1, Ordering::SeqCst);
    CHILDREN.lock().unwrap().push((key, child));
    if CANCEL.load(Ordering::SeqCst) {
        cancel();
    }
    for line in lossy_lines(out) {
        if CANCEL.load(Ordering::SeqCst) {
            break;
        }
        on_line(&line);
    }
    let mine = {
        let mut g = CHILDREN.lock().unwrap();
        g.iter().position(|(k, _)| *k == key).map(|i| g.remove(i).1)
    };
    if let Some(mut c) = mine {
        if CANCEL.load(Ordering::SeqCst) {
            let _ = c.kill();
        }
        let _ = c.wait();
    }
    let _ = errs.join();
    let e = last_err.lock().unwrap().clone();
    e
}

/// Đọc từng dòng, không dừng giữa chừng nếu gặp byte không phải UTF-8.
fn lossy_lines(r: impl std::io::Read) -> impl Iterator<Item = String> {
    let mut br = BufReader::new(r);
    std::iter::from_fn(move || {
        let mut buf = Vec::new();
        match br.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string()),
        }
    })
}

fn num(s: &str) -> Value {
    s.trim().parse::<f64>().map(|f| json!(f as i64)).unwrap_or(Value::Null)
}

fn field(s: &str) -> Value {
    if s == "NA" || s.is_empty() {
        Value::Null
    } else {
        json!(s)
    }
}

/// Đọc danh sách phát của bạn (chỉ tiêu đề, id, thời lượng).
pub fn refresh_playlist(url: String) -> Result<(), String> {
    refresh_list(url, "playlist", "myClips")
}

/// Đọc danh sách video trên kênh của bạn (cũng tính là đã làm).
pub fn refresh_channel(url: String) -> Result<(), String> {
    refresh_list(url, "channel", "myVideos")
}

fn refresh_list(url: String, kind: &'static str, key: &'static str) -> Result<(), String> {
    if !valid_yt_url(&url) {
        return Err(if kind == "channel" { "Link kênh của bạn không hợp lệ." } else { "Link danh sách phát không hợp lệ." }.into());
    }
    let exe = ytdlp()?;
    start_job(kind, 0)?;
    std::thread::spawn(move || {
        let (n, err) = list_into(&exe, &url, key, None, true);
        finish(if n == 0 { Some(err.unwrap_or_else(|| "Không đọc được video nào.".into())) } else { None });
    });
    Ok(())
}

/// Đọc danh sách video (kênh hoặc danh sách phát) vào store[key].
/// limit = Some(n): chỉ đọc n video mới nhất rồi gộp theo id (nhanh); None: đọc hết rồi thay.
fn list_into(exe: &std::path::Path, url: &str, key: &str, limit: Option<usize>, progress: bool) -> (usize, Option<String>) {
    let mut c = base_cmd(exe);
    // approximate_date: YouTube chỉ cho ngày đăng gần đúng ("2 ngày trước"), đủ để biết đăng vào thứ mấy
    c.args(["--flat-playlist", "--extractor-args", "youtubetab:approximate_date"]);
    if let Some(n) = limit {
        c.args(["--playlist-end", &n.to_string()]);
    }
    c.args(["--print", "%(id)s\t%(duration)s\t%(timestamp)s\t%(title)s", url]);
    let mut items = Vec::new();
    let err = run(c, |l| {
        let p: Vec<&str> = l.splitn(4, '\t').collect();
        if p.len() == 4 && valid_id(p[0]) {
            // video riêng tư/hẹn giờ trong danh sách phát công khai: yt-dlp ghi tiêu đề "NA"
            let title = if p[3] == "NA" { "" } else { p[3] };
            items.push(json!({"id": p[0], "dur": num(p[1]), "ts": num(p[2]), "title": title}));
            if progress {
                set(|j| j.done = items.len());
            }
        }
    });
    let n = items.len();
    if CANCEL.load(Ordering::SeqCst) || items.is_empty() {
        return (n, err);
    }
    store::with(|v| {
        let old: Vec<Value> = v[key].as_array().cloned().unwrap_or_default();
        let have: std::collections::HashSet<String> = items.iter().filter_map(|x| x["id"].as_str().map(String::from)).collect();
        if limit.is_some() && !old.is_empty() {
            // đọc nhanh: cập nhật video đã biết, thêm video mới lên đầu, giữ nguyên phần còn lại
            let mut fresh: std::collections::HashMap<String, Value> = items.iter().map(|x| (x["id"].as_str().unwrap_or("").to_string(), x.clone())).collect();
            let mut merged: Vec<Value> = Vec::new();
            let known: std::collections::HashSet<String> = old.iter().filter_map(|o| o["id"].as_str().map(String::from)).collect();
            for it in &items {
                if !known.contains(it["id"].as_str().unwrap_or("")) {
                    merged.push(it.clone());
                }
            }
            for o in old {
                let mut o = o;
                if let Some(f) = o["id"].as_str().and_then(|i| fresh.remove(i)) {
                    for k in ["dur", "ts", "title"] {
                        if !f[k].is_null() && f[k] != json!("") {
                            o[k] = f[k].clone();
                        }
                    }
                }
                merged.push(o);
            }
            v[key] = json!(merged);
        } else {
            if key == "myVideos" {
                // video riêng tư/hẹn giờ không hiện khi đọc kênh: giữ lại, không làm mất
                for o in &old {
                    if o["id"].as_str().map(|i| !have.contains(i)).unwrap_or(false) {
                        let mut o = o.clone();
                        o["kept"] = json!(true);
                        items.push(o);
                    }
                }
            }
            v[key] = json!(items);
        }
        v[format!("{key}Updated").as_str()] = json!(now_secs());
        if key == "myVideos" {
            v["myVideosFromFile"] = json!(false);
        }
    });
    (n, err.filter(|_| false))
}

/// Đọc danh sách stream của các kênh nguồn (nhanh, ngày chỉ là ước lượng).
pub fn refresh_streams(urls: Vec<String>) -> Result<(), String> {
    if urls.is_empty() || !urls.iter().all(|u| valid_yt_url(u)) {
        return Err("Có link kênh không hợp lệ (chỉ nhận link https://www.youtube.com/...).".into());
    }
    let exe = ytdlp()?;
    start_job("streams", 0)?;
    std::thread::spawn(move || {
        let mut count = 0usize;
        let mut last_err = None;
        for url in urls {
            if CANCEL.load(Ordering::SeqCst) {
                break;
            }
            let (n, _, e) = streams_into(&exe, &url, None, true);
            count += n;
            if e.is_some() {
                last_err = e;
            }
        }
        store::with(|v| v["streamsUpdated"] = json!(now_secs()));
        finish(if count == 0 { Some(last_err.unwrap_or_else(|| "Không đọc được stream nào.".into())) } else { None });
    });
    Ok(())
}

/// Đọc stream của một kênh nguồn vào store. limit = Some(n): chỉ n stream mới nhất (nhanh),
/// nếu cả n đều mới (lâu chưa quét) thì đọc lại toàn bộ. Trả về (số đã đọc, id mới, lỗi).
fn streams_into(exe: &std::path::Path, url: &str, limit: Option<usize>, progress: bool) -> (usize, Vec<String>, Option<String>) {
    let min_pos = store::with(|v| {
        v["streams"].as_object().map(|m| m.values().filter(|s| s["src"].as_str() == Some(url)).filter_map(|s| s["pos"].as_i64()).min()).flatten()
    });
    let limit = if min_pos.is_some() { limit } else { None };
    let mut c = base_cmd(exe);
    c.arg("--flat-playlist");
    if let Some(n) = limit {
        c.args(["--playlist-end", &n.to_string()]);
    }
    c.args(["--print", "%(id)s\t%(timestamp)s\t%(duration)s\t%(live_status)s\t%(title)s", url]);
    let mut batch: Vec<Vec<String>> = Vec::new();
    let e = run(c, |l| {
        let p: Vec<String> = l.splitn(5, '\t').map(String::from).collect();
        if p.len() == 5 && valid_id(&p[0]) {
            batch.push(p);
            if progress {
                set(|j| j.done += 1);
            }
        }
    });
    if CANCEL.load(Ordering::SeqCst) {
        return (batch.len(), vec![], e);
    }
    let new_ids: Vec<String> = store::with(|v| batch.iter().filter(|p| !v["streams"][&p[0]].is_object()).map(|p| p[0].clone()).collect());
    if let Some(n) = limit {
        if !batch.is_empty() && new_ids.len() >= batch.len() && batch.len() >= n {
            // lâu chưa quét: 40 stream mới nhất đều mới, đọc lại toàn bộ cho đủ
            return streams_into(exe, url, None, progress);
        }
    }
    // stream mới nằm ở đầu danh sách: xếp trên cùng; stream lạ nằm giữa (hiếm) thì xếp cạnh stream đã biết phía trên nó
    let n_lead = store::with(|v| batch.iter().take_while(|p| !v["streams"][&p[0]].is_object()).count()) as i64;
    store::with(|v| {
        let mut rank = 0i64;
        let mut prev_pos: Option<i64> = None;
        for (i, p) in batch.iter().enumerate() {
            let s = &mut v["streams"][&p[0]];
            let is_new = !s.is_object();
            if !is_new {
                prev_pos = s["pos"].as_i64().or(prev_pos);
            }
            if is_new {
                *s = json!({});
            }
            s["t"] = json!(p[4]);
            if !num(&p[2]).is_null() {
                s["d"] = num(&p[2]);
            }
            s["src"] = json!(url);
            s["ats"] = num(&p[1]);
            s["ls"] = field(&p[3]);
            match (limit, min_pos) {
                (None, _) => s["pos"] = json!(i),
                (Some(_), Some(m)) if is_new => {
                    s["pos"] = json!(match prev_pos {
                        None => m - n_lead + rank,
                        Some(pp) => pp,
                    });
                    rank += 1;
                }
                _ => {}
            }
        }
    });
    store::flush();
    (batch.len(), new_ids, e)
}

/// Lấy ngày giờ bắt đầu chính xác cho từng stream (mỗi video một lần, có lưu lại).
pub fn refresh_details(ids: Vec<String>) -> Result<(), String> {
    let ids: Vec<String> = ids.into_iter().filter(|i| valid_id(i)).collect();
    if ids.is_empty() {
        return Err("Không có stream nào cần lấy ngày.".into());
    }
    let exe = ytdlp()?;
    start_job("details", ids.len())?;
    std::thread::spawn(move || {
        let last = details_into(&exe, &ids, true);
        // lỗi từng video (video bị ẩn…) không làm hỏng cả lần chạy
        set(|j| {
            if j.failed > 0 {
                j.msg = format!("{} video không đọc được (chưa bật VPN, hoặc video đã bị ẩn/xoá).", j.failed);
            }
        });
        let done = JOB.lock().unwrap().as_ref().map(|j| j.done).unwrap_or(0);
        finish(if done == 0 { last } else { None });
    });
    Ok(())
}

/// Đọc ngày giờ chính xác cho các id, 2 tiến trình song song. Trả về lỗi cuối (nếu có).
fn details_into(exe: &std::path::Path, ids: &[String], progress: bool) -> Option<String> {
    const WORKERS: usize = 2;
    let dir = crate::util::data_dir();
    let tag = NEXT.fetch_add(1, Ordering::SeqCst);
    let mut handles = Vec::new();
    for w in 0..WORKERS {
        let part: Vec<&String> = ids.iter().skip(w).step_by(WORKERS).collect();
        if part.is_empty() {
            continue;
        }
        let batch = dir.join(format!("batch-{tag}-{w}.txt"));
        let text: String = part.iter().map(|i| format!("https://www.youtube.com/watch?v={i}\n")).collect();
        if std::fs::write(&batch, text).is_err() {
            continue;
        }
        let exe = exe.to_path_buf();
        handles.push(std::thread::spawn(move || {
            let mut c = base_cmd(&exe);
            c.args([
                "--ignore-no-formats-error",
                "--no-playlist",
                "--print",
                "%(id)s\t%(release_timestamp)s\t%(timestamp)s\t%(upload_date)s\t%(duration)s\t%(live_status)s\t%(title)s",
                "-a",
            ])
            .arg(&batch);
            let mut n = 0usize;
            let e = run(c, |l| {
                let p: Vec<&str> = l.splitn(7, '\t').collect();
                if p.len() == 7 && valid_id(p[0]) {
                    store::with(|v| {
                        let s = &mut v["streams"][p[0]];
                        if !s.is_object() {
                            *s = json!({});
                        }
                        s["rts"] = num(p[1]);
                        s["ts"] = num(p[2]);
                        s["ud"] = field(p[3]);
                        if !num(p[4]).is_null() {
                            s["d"] = num(p[4]);
                        }
                        s["ls"] = field(p[5]);
                        s["t"] = json!(p[6]);
                        s["ok"] = json!(true);
                        if let Some(o) = s.as_object_mut() {
                            o.remove("err");
                        }
                    });
                    n += 1;
                    if n % 20 == 0 {
                        store::flush();
                    }
                }
                if progress {
                    set(|j| j.done += 1);
                }
            });
            let _ = std::fs::remove_file(&batch);
            e
        }));
    }
    let mut last = None;
    for h in handles {
        if let Ok(Some(e)) = h.join() {
            last = Some(e);
        }
    }
    last
}

/// Kiểm tra (chỉ đọc) xem video có xem/tải được từ mạng hiện tại không, ví dụ để biết VPN có đang chạy.
/// Không tải video: yt-dlp chỉ đọc thông tin và chọn định dạng (--skip-download).
pub fn check_access(ids: Vec<String>) -> Result<(), String> {
    let mut ids: Vec<String> = ids.into_iter().filter(|i| valid_id(i)).collect();
    ids.dedup();
    if ids.is_empty() {
        return Err("Không có video nào để kiểm tra.".into());
    }
    let exe = ytdlp()?;
    start_job("check", ids.len())?;
    std::thread::spawn(move || {
        match check_into(&exe, &ids, true) {
            Ok(msg) => {
                if !msg.is_empty() {
                    set(|j| j.msg = msg);
                }
                finish(None)
            }
            Err(e) => finish(Some(e)),
        }
    });
    Ok(())
}

/// Thử đọc thông tin để biết video tải được không. Trả về câu tóm tắt.
fn check_into(exe: &std::path::Path, ids: &[String], progress: bool) -> Result<String, String> {
    let start = now_secs();
    let tag = NEXT.fetch_add(1, Ordering::SeqCst);
    let batch = crate::util::data_dir().join(format!("check-{tag}.txt"));
    let text: String = ids.iter().map(|i| format!("https://www.youtube.com/watch?v={i}\n")).collect();
    if std::fs::write(&batch, text).is_err() {
        return Err("Không ghi được tệp tạm.".into());
    }
    let mut c = base_cmd(exe);
    c.args(["--no-playlist", "--socket-timeout", "20", "--extractor-retries", "1", "--print", "%(id)s\t%(format_id)s", "-a"]).arg(&batch);
    let _ = run_mode(c, true, |l| {
        let p: Vec<&str> = l.splitn(2, '\t').collect();
        if p.len() == 2 && valid_id(p[0]) {
            store::with(|v| v["access"][p[0]] = json!({"s": "ok", "msg": "", "at": now_secs()}));
            if progress {
                set(|j| j.done += 1);
            }
        }
    });
    let _ = std::fs::remove_file(&batch);
    if CANCEL.load(Ordering::SeqCst) {
        return Ok(String::new());
    }
    Ok(store::with(|v| {
        for i in ids {
            if v["access"][i]["at"].as_u64().unwrap_or(0) < start {
                v["access"][i] = json!({"s": "error", "msg": "yt-dlp không trả kết quả", "at": now_secs()});
            }
        }
        let (mut ok, mut blocked, mut other) = (0, 0, 0);
        for i in ids {
            match v["access"][i]["s"].as_str().unwrap_or("") {
                "ok" => ok += 1,
                "region" | "unavailable" => blocked += 1,
                _ => other += 1,
            }
        }
        if ids.len() == 1 {
            match v["access"][&ids[0]]["s"].as_str().unwrap_or("") {
                "ok" => "Kiểm tra xong: video tải được từ mạng hiện tại.".to_string(),
                "region" | "unavailable" => "Kiểm tra xong: video đang bị chặn theo vùng (VPN chưa chạy hoặc chưa đúng nước).".to_string(),
                _ => "Kiểm tra xong: video chưa tải được, xem lý do bên cạnh video.".to_string(),
            }
        } else {
            format!("Kiểm tra xong {} video: {} tải được, {} bị chặn theo vùng, {} lỗi khác.", ids.len(), ok, blocked, other)
        }
    }))
}

/// "Quét lại": một nút đọc tất cả, song song, chỉ đọc phần mới (không tải video, không xoá gì).
/// Đọc stream mới của các kênh nguồn, danh sách phát, kênh của bạn (khi chưa nối YouTube),
/// lịch hẹn giờ trên YouTube (khi đã nối), rồi lấy ngày cho stream mới và kiểm tra VPN.
pub fn rescan(b: &Value) -> Result<(), String> {
    let strs = |k: &str| -> Vec<String> { b[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() };
    let sources: Vec<String> = strs("urls").into_iter().filter(|u| valid_yt_url(u)).collect();
    let playlist = b["playlist"].as_str().filter(|u| valid_yt_url(u)).map(String::from);
    let channel = b["channel"].as_str().filter(|u| valid_yt_url(u)).map(String::from);
    let vpn = b["vpnId"].as_str().filter(|i| valid_id(i)).map(String::from);
    let yt = crate::youtube::status()["connected"].as_bool().unwrap_or(false);
    let exe = ytdlp().ok();
    if exe.is_none() && !yt {
        return Err("Chưa tìm thấy yt-dlp.exe. Bấm \"Chọn yt-dlp.exe\" trong phần Cài đặt.".into());
    }
    let parts = if exe.is_some() { sources.len() + playlist.is_some() as usize + (channel.is_some() && !yt) as usize + 2 } else { 0 } + yt as usize;
    start_job("rescan", parts)?;
    std::thread::spawn(move || {
        // phần nào chạy được thì vẫn chạy và lưu; phần nào không được thì ghi vào "Chưa làm được"
        let ok: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let miss: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let short = |e: Option<String>| e.map(|e| format!(" ({})", reason(&e))).unwrap_or_default();
        let mut hs = Vec::new();
        if yt {
            let (ok, miss) = (ok.clone(), miss.clone());
            hs.push(std::thread::spawn(move || {
                match crate::youtube::sync() {
                    Ok(s) => ok.lock().unwrap().push(format!("YouTube {} video hẹn giờ", s["scheduled"].as_u64().unwrap_or(0))),
                    Err(e) => miss.lock().unwrap().push(format!("lịch YouTube ({})", e.chars().take(120).collect::<String>())),
                }
                set(|j| j.done += 1);
            }));
        }
        if let Some(exe) = exe.clone() {
            for url in sources {
                let (exe, ok, miss) = (exe.clone(), ok.clone(), miss.clone());
                hs.push(std::thread::spawn(move || {
                    let (n, ids, e) = streams_into(&exe, &url, Some(40), false);
                    let name = if url.to_lowercase().contains("pewpewgame") { "PewPewGame" } else { "PewPew" };
                    if n == 0 {
                        miss.lock().unwrap().push(format!("live của {name}{}", short(e)));
                    } else if !ids.is_empty() {
                        store::with(|v| {
                            for i in &ids {
                                v["streams"][i]["nw"] = json!(true);
                            }
                        });
                        ok.lock().unwrap().push(format!("{} live mới bên {name}", ids.len()));
                    }
                    set(|j| j.done += 1);
                }));
            }
            if let Some(url) = playlist {
                let (exe, miss) = (exe.clone(), miss.clone());
                hs.push(std::thread::spawn(move || {
                    let (n, e) = list_into(&exe, &url, "myClips", None, false);
                    if n == 0 {
                        miss.lock().unwrap().push(format!("danh sách phát{}", short(e)));
                    }
                    set(|j| j.done += 1);
                }));
            }
            if let (Some(url), false) = (channel, yt) {
                let (exe, miss) = (exe.clone(), miss.clone());
                hs.push(std::thread::spawn(move || {
                    let (n, e) = list_into(&exe, &url, "myVideos", Some(60), false);
                    if n == 0 {
                        miss.lock().unwrap().push(format!("video trên kênh của bạn{}", short(e)));
                    }
                    set(|j| j.done += 1);
                }));
            }
        }
        for h in hs {
            let _ = h.join();
        }
        store::with(|v| v["streamsUpdated"] = json!(now_secs()));
        store::flush();
        if let (Some(exe), false) = (exe, CANCEL.load(Ordering::SeqCst)) {
            // ngày giờ cho live mới (kể cả live mới của lần quét trước chưa lấy được, thử tối đa 3 lần)
            let ids: Vec<String> = store::with(|v| {
                let mut c: Vec<(i64, String)> = v["streams"]
                    .as_object()
                    .map(|m| m.iter().filter(|(_, s)| s["nw"] == json!(true) && s["ok"] != json!(true)).map(|(i, s)| (s["pos"].as_i64().unwrap_or(0), i.clone())).collect())
                    .unwrap_or_default();
                c.sort();
                c.into_iter().take(40).map(|(_, i)| i).collect()
            });
            let exe2 = exe.clone();
            let ids2 = ids.clone();
            let h = std::thread::spawn(move || {
                if !ids2.is_empty() {
                    details_into(&exe2, &ids2, false);
                }
                set(|j| j.done += 1);
            });
            if let Some(id) = vpn {
                let st = check_into(&exe, &[id.clone()], false).ok().map(|_| store::with(|v| v["access"][&id]["s"].as_str().unwrap_or("").to_string())).unwrap_or_default();
                match st.as_str() {
                    "ok" => ok.lock().unwrap().push("VPN đang chạy".into()),
                    "region" | "unavailable" => miss.lock().unwrap().push("VPN chưa chạy (video bị chặn vùng chưa mở được)".into()),
                    _ => miss.lock().unwrap().push("chưa kiểm tra được VPN".into()),
                }
            }
            set(|j| j.done += 1);
            let _ = h.join();
            let left = store::with(|v| {
                let mut left = 0;
                for i in &ids {
                    let s = &mut v["streams"][i];
                    if s["ok"] == json!(true) {
                        if let Some(o) = s.as_object_mut() {
                            o.remove("nw");
                            o.remove("nwTry");
                        }
                    } else {
                        let t = s["nwTry"].as_u64().unwrap_or(0) + 1;
                        if t >= 3 {
                            if let Some(o) = s.as_object_mut() {
                                o.remove("nw");
                                o.remove("nwTry");
                            }
                        } else {
                            s["nwTry"] = json!(t);
                        }
                        left += 1;
                    }
                }
                left
            });
            if left > 0 {
                miss.lock().unwrap().push(format!("ngày giờ của {left} live mới (thường do VPN, bấm Quét lại khi VPN chạy)"));
            }
            store::flush();
        }
        let (ok, miss) = (ok.lock().unwrap().clone(), miss.lock().unwrap().clone());
        set(|j| {
            j.failed = 0;
            let mut m = if ok.is_empty() { "Đã quét xong".to_string() } else { format!("Đã quét xong: {}", ok.join(", ")) };
            m += if miss.is_empty() { "." } else { ". " };
            if !miss.is_empty() {
                m += &format!("Chưa làm được: {}.", miss.join("; "));
            }
            j.msg = m;
        });
        finish(None);
    });
    Ok(())
}
