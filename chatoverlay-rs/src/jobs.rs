//! Hàng đợi tải: nhiều video cùng lúc, mỗi video có tiến độ, tạm dừng, huỷ, thử lại riêng.
//! Lưu trong hang-doi.json nên đóng app rồi mở lại vẫn còn. Một video lỗi không ảnh hưởng video khác.
use crate::proc::Ctl;
use crate::{cookies, dl, ffmpeg, formats, settings as st, srt, studio, vtv, ytdlp};
use crate::util::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State { Wait, Run, Paused, Done, Failed }
impl State {
    fn code(self) -> &'static str { match self { State::Wait => "wait", State::Run => "run", State::Paused => "paused", State::Done => "done", State::Failed => "failed" } }
    fn of(s: &str) -> State { match s { "paused" => State::Paused, "done" => State::Done, "failed" => State::Failed, _ => State::Wait } }
}
#[derive(Clone)]
pub struct Job {
    pub id: u64, pub vid: String, pub title: String,
    /// subs | both | video | audio | all | all_sep | chat | vtv (video của VTVGo, vid là mã trên vtvgo.vn)
    pub kind: String, pub dir: PathBuf, pub max_h: u32, pub lang: String, /// kênh được chọn để hỏi Studio, trống là mọi kênh
    pub chans: Vec<String>, pub del_src: bool, /// luồng VTVGo người dùng đã chọn, trống là app tự chọn index.m3u8
    pub link: String,
    pub state: State, pub phase: String, /// 0..1, âm là chưa biết
    pub pct: f64, pub speed: f64, pub total: f64, pub msg: String, pub files: Vec<String>,
    /// tệp do chính việc này tạo ra; hoàn tác chỉ được đụng tới những tệp này
    pub made: Vec<String>, /// xong thì điền vào ô File chat
    pub fill: bool, /// chạy dù hàng đợi đang dừng
    go: bool,
    /// do app khác giao qua auto-queue.json
    pub auto: bool, tries: u32, not_before: u64, ctl: Arc<Ctl>,
}
impl Job {
    pub fn new(vid: &str, kind: &str, dir: PathBuf, max_h: u32, lang: &str, del_src: bool) -> Job {
        static N: AtomicU64 = AtomicU64::new(0);
        Job { id: now_ms() * 1000 + N.fetch_add(1, Relaxed) % 1000, vid: vid.into(), title: String::new(), kind: kind.into(), dir, max_h, lang: lang.into(), chans: vec![], del_src, link: String::new(), state: State::Wait, phase: String::new(), pct: -1.0, speed: 0.0, total: 0.0, msg: String::new(), files: vec![], made: vec![], fill: true, go: false, auto: false, tries: 0, not_before: 0, ctl: Default::default() }
    }
    pub fn url(&self) -> String { if self.kind == "vtv" { return vtv::page(&self.vid); } format!("https://www.youtube.com/watch?v={}", self.vid) }
    pub fn name(&self) -> &str { if self.title.is_empty() { &self.vid } else { &self.title } }
    fn save(&self) -> Value { json!({"id": self.id, "vid": self.vid, "title": self.title, "kind": self.kind, "dir": self.dir.to_string_lossy(), "maxH": self.max_h, "lang": self.lang, "chans": self.chans, "delSrc": self.del_src, "link": self.link, "state": self.state.code(), "msg": self.msg, "files": self.files, "made": self.made, "fill": self.fill, "auto": self.auto, "total": self.total}) }
    fn load(v: &Value) -> Option<Job> {
        let vid = if v["kind"] == "vtv" { v["vid"].as_str().filter(|s| vtv::valid(s))?.to_string() } else { v["vid"].as_str().and_then(video_id)? };
        let g = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let mut j = Job::new(&vid, &g("kind"), g("dir").into(), v["maxH"].as_u64().unwrap_or(0) as u32, &g("lang"), v["delSrc"] == true);
        if !["subs", "both", "video", "audio", "all", "all_sep", "chat", "vtv"].contains(&j.kind.as_str()) || !j.dir.is_absolute() { return None; }
        (j.id, j.title, j.state, j.msg, j.total) = (v["id"].as_u64()?, g("title"), State::of(&g("state")), g("msg"), v["total"].as_f64().unwrap_or(0.0));
        j.chans = v["chans"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
        j.files = v["files"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
        j.made = v["made"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
        (j.fill, j.auto) = (v["fill"] != false, v["auto"] == true);
        j.link = Some(g("link")).filter(|u| vtv::good(u)).unwrap_or_default();
        Some(j)
    }
}
static Q: Mutex<Vec<Job>> = Mutex::new(Vec::new());
/// cả hàng đợi đang dừng (mở lại app còn việc dở thì dừng sẵn, chờ bấm Chạy tiếp)
static HOLD: AtomicBool = AtomicBool::new(false);
/// người dùng tự bấm Tạm dừng tất cả: giữ cả việc app khác giao, và nhớ qua lần mở sau
static HELD: AtomicBool = AtomicBool::new(false);
/// các lần thêm việc gần đây (mã việc), để hoàn tác từ lần mới nhất
static ORDERS: Mutex<Vec<Vec<u64>>> = Mutex::new(Vec::new());
/// các việc vừa huỷ, để lấy lại khi huỷ nhầm
static BACK: Mutex<Vec<Job>> = Mutex::new(Vec::new());
/// tệp đã tải xong của các việc vừa huỷ: cửa sổ hỏi giữ hay bỏ, không tự xoá
static LEFT: Mutex<Vec<String>> = Mutex::new(Vec::new());
static DIRTY: AtomicBool = AtomicBool::new(false);
static CLOSING: AtomicBool = AtomicBool::new(false);
/// video vừa xong có đủ hình và chat, để điền sẵn tab Khung chat
pub static FILL: Mutex<Option<(String, String)>> = Mutex::new(None);

fn q() -> MutexGuard<'static, Vec<Job>> { Q.lock().unwrap_or_else(|e| e.into_inner()) }
fn file() -> PathBuf { data_dir().join("hang-doi.json") }
pub fn list() -> Vec<Job> { q().clone() }
pub fn hold() -> bool { HOLD.load(Relaxed) }
/// Tạm dừng tất cả hoặc chạy tiếp. Việc đang chạy quay về chờ, phần đã tải giữ lại.
pub fn set_hold(h: bool) {
    HOLD.store(h, Relaxed);
    HELD.store(h, Relaxed);
    if h { for j in q().iter_mut() { j.go = false; if j.state == State::Run { j.ctl.set(3); } } }
    DIRTY.store(true, Relaxed);
}
fn edit<R>(id: u64, f: impl FnOnce(&mut Job) -> R) -> Option<R> { let r = q().iter_mut().find(|j| j.id == id).map(f); DIRTY.store(true, Relaxed); r }
/// chạy từ dòng lệnh: không đọc và không ghi hàng đợi của cửa sổ app
static CLI: AtomicBool = AtomicBool::new(false);
fn save() {
    if CLI.load(Relaxed) { return; }
    let v: Vec<Value> = q().iter().filter(|j| !j.auto || j.state == State::Paused).map(Job::save).collect();
    let o = ORDERS.lock().unwrap().clone();
    let _ = write_atomic(&file(), serde_json::to_string_pretty(&json!({"v": 1, "jobs": v, "orders": o, "hold": HELD.load(Relaxed)})).unwrap_or_default().as_bytes());
}
pub fn limit() -> usize { st::get("jobs_max").as_u64().unwrap_or(2).clamp(1, 6) as usize }

/// Thêm vào hàng đợi. Trả về số việc mới (việc y hệt đang chờ hoặc đang chạy thì bỏ qua).
pub fn add(l: Vec<Job>) -> usize {
    let mut g = q();
    let mut new = vec![];
    for mut j in l {
        if g.iter().any(|x| x.vid == j.vid && x.kind == j.kind && x.dir == j.dir && x.lang == j.lang && x.chans == j.chans && matches!(x.state, State::Wait | State::Run | State::Paused)) { continue; }
        g.retain(|x| !(x.vid == j.vid && x.kind == j.kind && x.dir == j.dir && x.state == State::Failed));
        // mở lại app còn việc cũ đang dừng: việc mới vẫn chạy ngay, việc cũ chờ bấm Chạy tiếp
        j.go = !HELD.load(Relaxed);
        new.push(j.id);
        g.push(j);
    }
    drop(g);
    let n = new.len();
    if n > 0 { studio::forget(); let mut o = ORDERS.lock().unwrap(); o.push(new); if o.len() > 20 { o.remove(0); } }
    save();
    n
}
pub fn pause(id: u64) { edit(id, |j| match j.state { State::Run => j.ctl.set(1), State::Wait => j.state = State::Paused, _ => {} }); }
pub fn resume(id: u64) { edit(id, |j| if matches!(j.state, State::Paused | State::Failed) { { reset(j); j.go = true; } }); studio::forget(); }
fn reset(j: &mut Job) { j.ctl = Default::default(); j.go = false; (j.state, j.pct, j.speed, j.not_before) = (State::Wait, -1.0, 0.0, 0); j.msg.clear(); j.phase.clear(); }
/// Bỏ khỏi hàng đợi. Phần tải dở bị xoá, tệp đã xong thì không tự xoá.
pub fn remove(id: u64) { cancel(&[id], false); }
/// undo: hoàn tác một lần thêm, nên hỏi cả về tệp của việc đã xong.
fn cancel(ids: &[u64], undo: bool) {
    let (mut g, mut back, mut gone) = (q(), vec![], vec![]);
    for id in ids {
        let Some(i) = g.iter().position(|j| j.id == *id) else { continue };
        if g[i].state == State::Run { if g[i].ctl.why() == 2 { continue; } g[i].ctl.set(2); back.push(g[i].clone()); } else { let j = g.remove(i); back.push(j.clone()); gone.push(j); }
    }
    drop(g);
    for j in &gone {
        if j.state != State::Done { clean(j); if j.auto { crate::feed::cancelled(j); } }
        if j.state != State::Done || undo { leave(j); }
    }
    if !back.is_empty() { *BACK.lock().unwrap() = back; }
    DIRTY.store(true, Relaxed);
}
fn leave(j: &Job) { let mut l = LEFT.lock().unwrap(); for f in &j.made { if Path::new(f).is_file() && !l.contains(f) { l.push(f.clone()); } } }
/// Tệp đã xong của các việc vừa huỷ, đang chờ người dùng quyết định.
pub fn leftover() -> Vec<String> { LEFT.lock().unwrap().clone() }
/// trash: chuyển vào Thùng rác; không thì giữ nguyên. Trả về các tệp không chuyển được.
pub fn settle(trash: bool) -> Vec<String> {
    let l = std::mem::take(&mut *LEFT.lock().unwrap());
    if !trash { return vec![]; }
    l.into_iter().filter(|f| { let p = Path::new(f); if !p.is_file() { return false; } let ok = to_trash(p); log(if ok { t!("Đã chuyển vào Thùng rác: {f}", "Moved to the Recycle Bin: {f}") } else { t!("  ! Không chuyển được vào Thùng rác, vẫn giữ: {f}", "  ! Could not move to the Recycle Bin, kept: {f}") }); !ok }).collect()
}
#[cfg(windows)]
fn to_trash(p: &Path) -> bool { crate::win::recycle(p) && !p.exists() }
#[cfg(not(windows))]
fn to_trash(p: &Path) -> bool {
    let d = home().join(if cfg!(target_os = "macos") { ".Trash" } else { ".local/share/Trash/files" });
    let _ = std::fs::create_dir_all(&d);
    let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let to = std::iter::once(d.join(&n)).chain((2..99).map(|i| d.join(format!("{i} {n}")))).find(|x| !x.exists());
    to.is_some_and(|t| std::fs::rename(p, t).is_ok())
}
/// Lần thêm gần nhất còn trong hàng đợi: (số việc, tên việc đầu).
pub fn last_order() -> Option<(usize, String)> {
    let (g, mut o) = (q(), ORDERS.lock().unwrap());
    while let Some(l) = o.last() {
        let mut h = g.iter().filter(|j| l.contains(&j.id) && j.ctl.why() != 2);
        if let Some(f) = h.next() { return Some((1 + h.count(), f.name().into())); }
        o.pop();
    }
    None
}
pub fn undo() { let l = ORDERS.lock().unwrap().pop(); if let Some(l) = l { cancel(&l, true); } }
/// Số việc vừa huỷ có thể lấy lại.
pub fn dropped() -> (usize, String) { let b = BACK.lock().unwrap(); (b.len(), b.first().map(|j| j.name().to_string()).unwrap_or_default()) }
pub fn restore() {
    let l: Vec<Job> = std::mem::take(&mut *BACK.lock().unwrap());
    let mut mine = vec![];
    let mut g = q();
    for mut j in l {
        j.id = Job::new(&j.vid, &j.kind, PathBuf::new(), 0, "", false).id;
        // việc đã xong mà tệp đã vào Thùng rác thì phải tải lại
        if j.state != State::Done || j.files.iter().any(|f| !Path::new(f).is_file()) { reset(&mut j); j.go = true; j.files.clear(); }
        j.made.retain(|f| Path::new(f).is_file());
        if j.auto && j.state != State::Done { crate::feed::queued(&j); }
        if !j.auto { mine.push(j.id); }
        g.push(j);
    }
    drop(g);
    if !mine.is_empty() { ORDERS.lock().unwrap().push(mine); }
    DIRTY.store(true, Relaxed);
}
pub fn clear_done() { q().retain(|j| j.state != State::Done); DIRTY.store(true, Relaxed); }
pub fn retry_failed() { for j in q().iter_mut() { if j.state == State::Failed { reset(j); j.go = true; } } studio::forget(); DIRTY.store(true, Relaxed); }
fn clean(j: &Job) {
    if j.state == State::Done { return; }
    // việc khác của cùng video còn cần phần tải dở
    if q().iter().any(|x| x.id != j.id && x.vid == j.vid && x.dir == j.dir && !matches!(x.state, State::Done | State::Failed)) { return; }
    if j.kind == "vtv" { vtv::clean(&j.dir, &j.vid); return; }
    let tag = format!("[{}]", j.vid);
    for e in std::fs::read_dir(&j.dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.contains(&tag) && n.contains(".co-") || n.contains(&format!("{tag}.live_chat.json.part")) { let _ = std::fs::remove_file(e.path()); }
    }
}
/// tiến độ chung cho thanh taskbar: (đang chạy, phần đã xong 0..1)
pub fn overall() -> (usize, f64) {
    let g = q();
    let r: Vec<f64> = g.iter().filter(|j| j.state == State::Run).map(|j| j.pct).collect();
    (r.len(), if r.is_empty() { 0.0 } else { r.iter().map(|p| p.max(0.0)).sum::<f64>() / r.len() as f64 })
}

pub fn start(wake: impl Fn() + Send + Sync + 'static) {
    let v = read_json(&file());
    let old: Vec<Job> = v["jobs"].as_array().into_iter().flatten().filter_map(Job::load).collect();
    if old.iter().any(|j| j.state == State::Wait) { HOLD.store(true, Relaxed); }
    if v["hold"] == true { HOLD.store(true, Relaxed); HELD.store(true, Relaxed); }
    *ORDERS.lock().unwrap() = v["orders"].as_array().into_iter().flatten().map(|l| l.as_array().into_iter().flatten().filter_map(Value::as_u64).collect()).collect();
    *q() = old;
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(wake);
    std::thread::Builder::new().name("hang-doi".into()).spawn(move || {
        let mut n = 0u64;
        while !CLOSING.load(Relaxed) {
            if n % 25 == 10 { crate::feed::tick(); }
            pump(&wake);
            if n % 5 == 0 && DIRTY.swap(false, Relaxed) { save(); }
            n += 1;
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }).expect("thread");
}
/// Dòng lệnh: chạy hết danh sách rồi trả về số việc lỗi.
pub fn batch(l: Vec<Job>) -> usize {
    CLI.store(true, Relaxed);
    add(l);
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
    let mut shown = 0;
    loop {
        pump(&wake);
        let l = log_lines();
        for x in l.iter().skip(shown) { println!("{x}"); }
        shown = l.len();
        if !q().iter().any(|j| matches!(j.state, State::Wait | State::Run)) { break; }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    for x in log_lines().iter().skip(shown) { println!("{x}"); }
    let n = q().iter().filter(|j| j.state == State::Failed).count();
    n
}
fn pump(wake: &Arc<dyn Fn() + Send + Sync>) {
    let mut g = q();
    let run = g.iter().filter(|j| j.state == State::Run).count();
    let t = now();
    for _ in run..limit() {
        let (h, held) = (hold(), HELD.load(Relaxed));
        // bản cũ của cùng video đang dừng dở: chờ nó dọn xong đã
        let busy: Vec<(String, PathBuf)> = g.iter().filter(|j| j.state == State::Run && j.ctl.stop()).map(|j| (j.vid.clone(), j.dir.clone())).collect();
        let Some(j) = g.iter_mut().find(|j| j.state == State::Wait && j.not_before <= t && (!h || j.go || j.auto && !held) && !busy.iter().any(|b| b.0 == j.vid && b.1 == j.dir)) else { break };
        j.state = State::Run;
        j.ctl = Default::default();
        (j.pct, j.speed, j.phase) = (-1.0, 0.0, t!("Đang chuẩn bị", "Preparing"));
        let (j, w) = (j.clone(), wake.clone());
        std::thread::spawn(move || { let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&j))).unwrap_or_else(|_| Err("panic".into())); finish(&j, r); w(); });
    }
}
fn finish(j: &Job, r: Result<Vec<PathBuf>, String>) {
    let why = j.ctl.why();
    let mut g = q();
    let Some(i) = g.iter().position(|x| x.id == j.id) else { return };
    let x = &mut g[i];
    x.speed = 0.0;
    x.phase.clear();
    match r {
        // huỷ đúng lúc vừa xong: vẫn là huỷ, tệp thì hỏi
        _ if why == 2 => { let mut y = g.remove(i); y.state = State::Failed; drop(g); clean(&y); leave(&y); if y.auto { crate::feed::cancelled(&y); } DIRTY.store(true, Relaxed); return; }
        Ok(f) => {
            (x.state, x.pct) = (State::Done, 1.0);
            x.files = f.iter().map(|p| p.to_string_lossy().into_owned()).collect();
            log(t!("✔ Xong: {}", "✔ Done: {}"; x.name()));
            if x.auto { crate::feed::done(x); }
        }
        Err(_) if why == 1 => { x.state = State::Paused; if x.auto { crate::feed::queued(x); } }
        Err(_) if why == 3 => { x.state = State::Wait; if x.auto { crate::feed::queued(x); } }
        Err(e) => {
            log(t!("✘ Lỗi: {}: {e}", "✘ Failed: {}: {e}"; x.name()));
            (x.state, x.msg) = (State::Failed, e);
            x.tries += 1;
            if x.auto && crate::feed::failed(x, x.tries) { (x.state, x.not_before) = (State::Wait, now() + 600); }
        }
    }
    DIRTY.store(true, Relaxed);
}
/// Đóng app: dừng mọi việc, giữ phần đã tải, lưu hàng đợi.
pub fn close() {
    CLOSING.store(true, Relaxed);
    for j in q().iter() { if j.state == State::Run { j.ctl.set(3); } }
    let t = std::time::Instant::now();
    while q().iter().any(|j| j.state == State::Run) && t.elapsed().as_secs() < 6 { std::thread::sleep(std::time::Duration::from_millis(50)); }
    save();
    cookies::sweep();
}
/// dừng các việc do app khác giao mà không còn trong danh sách của nó
pub fn drop_auto(keep: &[String]) -> bool {
    let mut g = q();
    let mut any = false;
    for j in g.iter_mut().filter(|j| j.auto && j.state == State::Run && !keep.contains(&j.vid)) { j.ctl.set(3); any = true; }
    g.retain(|j| !j.auto || j.state == State::Run || j.state == State::Done || keep.contains(&j.vid));
    any
}
pub fn add_auto(vid: &str, title: &str, dir: &Path, tries: u32) {
    let mut g = q();
    if g.iter().any(|j| j.auto && j.vid == vid && matches!(j.state, State::Wait | State::Run | State::Paused)) { return; }
    g.retain(|j| !(j.auto && j.vid == vid));
    let k = st::text("vkind", "all");
    let mut j = Job::new(vid, if k == "all_sep" { "all_sep" } else { "all" }, dir.into(), 0, "", false);
    (j.auto, j.title, j.tries) = (true, title.into(), tries);
    log(t!("App khác giao tải: {title}", "Another app asked to download: {title}"));
    g.push(j);
}

// ---------------------------------------------------------------- việc của từng video
fn phase(j: &Job, s: String, pct: f64) { edit(j.id, |x| { x.phase = s; x.pct = pct; x.speed = 0.0; if x.auto { crate::feed::progress(x); } }); }
fn work(j: &Job) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(&j.dir).map_err(|e| t!("Không ghi được vào thư mục {}: {e}", "Cannot write to the folder {}: {e}"; j.dir.display()))?;
    if !writable(&j.dir) { return Err(t!("Không ghi được vào thư mục {}.", "Cannot write to the folder {}."; j.dir.display())); }
    match j.kind.as_str() { "subs" => subs(j).map(|p| vec![p]), "vtv" => vtvgo(j).map(|p| vec![p]), _ => video(j) }
}
/// ghi nhớ tệp do việc này tạo ra
fn made(j: &Job, p: &Path) { let s = p.to_string_lossy().into_owned(); edit(j.id, |x| if !x.made.contains(&s) { x.made.push(s) }); }
fn stopped(j: &Job) -> Result<(), String> { if j.ctl.stop() { Err("stop".into()) } else { Ok(()) } }

fn put_srt(j: &Job, title: &str, segs: &[srt::Seg]) -> Result<PathBuf, String> {
    let p = j.dir.join(format!("{} [{}].srt", file_name(if title.is_empty() { &j.vid } else { title }), j.vid));
    let had = p.is_file(); // ghi đè phụ đề cũ thì không coi là tệp của việc này
    write_atomic(&p, srt::write(segs).as_bytes()).map_err(|e| t!("Không ghi được {}: {e}", "Cannot write {}: {e}"; p.display()))?;
    if !had { made(j, &p); }
    Ok(p)
}
/// Phụ đề: hỏi Studio của mọi tài khoản trước (có cả phụ đề chưa hiện ở trang xem), rồi tới trang xem.
fn subs(j: &Job) -> Result<PathBuf, String> {
    use studio::Err_ as E;
    phase(j, t!("Đang hỏi YouTube Studio", "Asking YouTube Studio"), -1.0);
    let c = j.ctl.clone();
    let s = match studio::captions(&j.vid, &j.lang, &j.chans, &|| c.stop()) {
        Ok(f) => {
            if !f.title.is_empty() { edit(j.id, |x| x.title = f.title.clone()); }
            let title = if f.title.is_empty() { j.title.clone() } else { f.title };
            let p = put_srt(j, &title, &f.segs)?;
            let k = if f.auto { t!("tự động", "automatic") } else { t!("tự tải lên", "uploaded") };
            log(t!("Phụ đề {} ({k}), {} dòng, từ Studio của {}: {}", "Captions {} ({k}), {} lines, from {}'s Studio: {}"; f.lang, f.segs.len(), f.who, p.display()));
            return Ok(p);
        }
        Err(E::Cancel) => return Err("stop".into()),
        Err(e) => e,
    };
    stopped(j)?;
    match &s {
        E::NoChannel => log(t!("  ! {}: không thấy kênh đã chọn, chuyển sang trang xem", "  ! {}: the chosen channel was not found, trying the watch page"; j.vid)),
        E::NotMine if !j.chans.is_empty() => log(t!("  {}: không thuộc kênh đã chọn, chuyển sang trang xem", "  {}: not in the chosen channels, trying the watch page"; j.vid)),
        E::NoCaptions => log(t!("  {}: Studio chưa có phụ đề, thử trang xem", "  {}: Studio has no captions yet, trying the watch page"; j.vid)),
        _ => {}
    }
    phase(j, t!("Đang hỏi trang xem video", "Asking the watch page"), -1.0);
    match watch_subs(j) {
        Ok(p) => Ok(p),
        Err(_) if j.ctl.stop() => Err("stop".into()),
        Err(e) => Err(match s {
            E::NoCookies => t!("{e} App chưa lấy được cookie: mở Chrome có tiện ích ChatOverlay và đăng nhập YouTube, hoặc đặt cookies.txt trong thư mục lưu.", "{e} No cookies available: open Chrome with the ChatOverlay extension signed in to YouTube, or put cookies.txt in the save folder."),
            E::SignedOut => t!("Phiên đăng nhập YouTube đã hết hạn. Hãy mở YouTube Studio trong trình duyệt, đăng nhập lại rồi bấm Thử lại. ({e})", "The YouTube sign-in has expired. Open YouTube Studio in the browser, sign in again, then press Retry. ({e})"),
            E::NoCaptions => t!("Studio chưa có phụ đề cho video này. YouTube thường cần thêm thời gian sau khi tải lên, bấm Thử lại sau.", "Studio has no captions for this video yet. YouTube often needs more time after the upload, press Retry later."),
            E::NoChannel => t!("Không thấy kênh đã chọn. Bấm Cập nhật kênh rồi chọn lại. ({e})", "The chosen channel was not found. Press Update channels and choose again. ({e})"),
            E::Http(..) => t!("Studio từ chối lệnh lấy phụ đề của app, xem lý do ở Nhật ký. Không phải do video thiếu phụ đề. ({e})", "Studio refused the app's caption request, see the reason in the Log. It does not mean the video has no captions. ({e})"),
            E::Other(m) => t!("Studio không trả phụ đề ({m}). {e}", "Studio did not return captions ({m}). {e}"),
            E::Net(m) => t!("Không nối được Studio ({m}). {e}", "Could not reach Studio ({m}). {e}"),
            _ if !j.chans.is_empty() => t!("Video này không thuộc kênh đã chọn. {e}", "This video does not belong to the chosen channels. {e}"),
            _ => t!("Không tài khoản nào đang đăng nhập quản lý video này. {e}", "None of the signed-in accounts manages this video. {e}"),
        }),
    }
}
/// Video của VTVGo: xin danh sách luồng mới, chọn luồng, tải bằng N_m3u8DL-CLI, đặt lại tên.
fn vtvgo(j: &Job) -> Result<PathBuf, String> {
    vtv::tool()?;
    phase(j, t!("Đang hỏi VTVGo", "Asking VTVGo"), -1.0);
    // đã có luồng người dùng chọn thì vẫn tải được dù VTVGo không trả lời
    let i = match vtv::lookup(&j.vid) { Ok(i) => i, Err(_) if !j.link.is_empty() => vtv::Info { id: j.vid.clone(), title: j.title.clone(), ..Default::default() }, Err(e) => return Err(e) };
    stopped(j)?;
    if !i.title.is_empty() { edit(j.id, |x| x.title = i.title.clone()); }
    let out = j.dir.join(format!("{} [{}].mp4", file_name(if i.title.is_empty() { &j.vid } else { &i.title }), j.vid));
    if out.is_file() { log(t!("Video này đã có sẵn: {}", "This video is already here: {}"; out.display())); return Ok(out); }
    let same = |u: &str| i.streams.iter().find(|s| s.usable() && s.url.split('?').next() == u.split('?').next()).map(|s| s.url.clone());
    // luồng đã chọn: lấy link mới nhất của đúng luồng đó; VTVGo không còn đưa nó thì vẫn thử link cũ
    let url = if j.link.is_empty() || i.live { if let Some(w) = vtv::blocked(&i, false) { return Err(w); } i.streams[vtv::best(&i.streams).ok_or("stream")?].url.clone() } else { same(&j.link).unwrap_or_else(|| j.link.clone()) };
    log(t!("── {} (VTVGo)\n   Luồng: {}, từ {}", "── {} (VTVGo)\n   Stream: {}, from {}"; if i.title.is_empty() { &j.vid } else { &i.title }, vtv::name(&url), vtv::host(&url)));
    // chưa biết dung lượng: ước theo 4,4 Mbit/s, tính cả các đoạn rời lẫn tệp ghép
    let _r = reserve(j, i.dur.max(600.0) * 550e3 * 2.0)?;
    let tmp = vtv::temp(&j.dir, &j.vid, &url);
    phase(j, t!("Đang tải", "Downloading"), -1.0);
    let tick = Mutex::new((0u64, 0.0f64, 0.0f64));
    let f = vtv::fetch(&url, &tmp, i.dur, &j.ctl, &|s| match s {
        vtv::Step::Get(p) => {
            let (mut t, ms) = (tick.lock().unwrap(), now_ms());
            // lần đầu chỉ lấy mốc: phần đã có từ trước không tính vào tốc độ
            if t.0 > 0 && ms > t.0 { let v = (p.got - t.1).max(0.0) * 1000.0 / (ms - t.0) as f64; t.2 = if t.2 == 0.0 { v } else { 0.6 * t.2 + 0.4 * v }; }
            (t.0, t.1) = (ms, p.got);
            let v = t.2;
            edit(j.id, |x| { x.phase = t!("Đang tải", "Downloading"); x.pct = p.pct.min(0.999); x.speed = v; if p.total > 0.0 { x.total = p.total; } });
        }
        vtv::Step::Join => phase(j, t!("Đang ghép các đoạn", "Joining the pieces"), -1.0),
    })?;
    if j.ctl.why() == 2 { return Err("stop".into()); }
    std::fs::rename(&f, &out).map_err(|e| t!("Không ghi được {}: {e}", "Cannot write {}: {e}"; out.display()))?;
    made(j, &out);
    edit(j.id, |x| x.total = std::fs::metadata(&out).map(|m| m.len() as f64).unwrap_or(x.total));
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(out)
}
/// (có phải tự động, địa chỉ json3, ngôn ngữ)
fn pick_sub(info: &Value, want: &str) -> Option<(bool, String, String)> {
    let hit = |l: &str| want.is_empty() || l == want || l.starts_with(&format!("{want}-"));
    let url = |v: &Value| v.as_array()?.iter().find(|f| f["ext"] == "json3").and_then(|f| f["url"].as_str()).map(String::from);
    let mut c: Vec<(u8, bool, String, String)> = vec![];
    for (auto, k) in [(true, "automatic_captions"), (false, "subtitles")] {
        for (l, v) in info[k].as_object().into_iter().flatten() {
            if l == "live_chat" { continue; }
            let Some(u) = url(v) else { continue };
            // bản dịch máy (có tlang) không phải phụ đề gốc
            if auto && u.contains("tlang=") { continue; }
            c.push((match (auto, hit(l)) { (true, true) => 0, (false, true) => 1, (true, false) => 2, _ => 3 }, auto, u, l.clone()));
        }
    }
    c.into_iter().min_by_key(|x| x.0).map(|x| (x.1, x.2, x.3))
}
fn watch_subs(j: &Job) -> Result<PathBuf, String> {
    let (info, used) = ytdlp::info(&j.url(), "%(title)s", &j.ctl).map_err(|e| ytdlp::explain(&e))?;
    let title = info["title"].as_str().unwrap_or("").to_string();
    edit(j.id, |x| x.title = title.clone());
    let (auto, u, lang) = pick_sub(&info, &j.lang).ok_or_else(|| t!("Trang xem cũng chưa có phụ đề.", "The watch page has no captions yet either."))?;
    let host = u.strip_prefix("https://").and_then(|x| x.split('/').next()).unwrap_or("").to_string();
    if host != "youtube.com" && !host.ends_with(".youtube.com") && !cfg!(debug_assertions) && std::env::var_os("CHAT_OVERLAY_TEST_YT").is_none() { return Err("host".into()); }
    let mut r = crate::http::api().get(&u);
    if let Some(c) = used.and_then(|i| cookies::all().into_iter().nth(i)).map(|c| c.header(&host, "/api/timedtext", true)).filter(|c| !c.is_empty()) { r = r.header("Cookie", c); }
    let mut r = r.call().map_err(|e| ytdlp::explain(&e.to_string()))?;
    let s = r.status().as_u16();
    if s == 429 { return Err(t!("YouTube tạm chặn vì hỏi phụ đề quá nhiều (429). Chờ một lúc rồi thử lại.", "YouTube is limiting caption requests (429). Wait a while, then retry.")); }
    let b = r.body_mut().with_config().limit(60 << 20).read_to_vec().map_err(|e| e.to_string())?;
    let segs = srt::json3(&serde_json::from_slice(&b).unwrap_or(Value::Null));
    if segs.is_empty() { return Err(t!("YouTube trả về phụ đề trống (HTTP {s}).", "YouTube returned empty captions (HTTP {s}).")); }
    let p = put_srt(j, &title, &segs)?;
    log(t!("Phụ đề {lang} ({}), {} dòng, từ trang xem: {}", "Captions {lang} ({}), {} lines, from the watch page: {}"; if auto { t!("tự động", "automatic") } else { t!("tự tải lên", "uploaded") }, segs.len(), p.display()));
    Ok(p)
}

/// số kết nối cho mỗi video, để tải nhiều video không mở quá nhiều kết nối tới YouTube
fn conns() -> usize { match overall().0 { 0 | 1 => 8, 2 => 6, 3 => 4, _ => 3 } }
/// chỗ trống ổ đĩa mà các việc đang chạy còn cần
static NEED: Mutex<Vec<(u64, String, f64)>> = Mutex::new(Vec::new());
struct Reserve(u64);
impl Drop for Reserve { fn drop(&mut self) { NEED.lock().unwrap().retain(|x| x.0 != self.0); } }
fn reserve(j: &Job, need: f64) -> Result<Reserve, String> {
    let v = volume(&j.dir);
    let mut g = NEED.lock().unwrap();
    let used: f64 = g.iter().filter(|x| x.1 == v && x.0 != j.id).map(|x| x.2).sum();
    if let Some(f) = free_space(&j.dir) {
        if (f as f64) < need + used + 500e6 {
            return Err(t!("Ổ đĩa không đủ chỗ: cần khoảng {} cho video này và {} cho các video đang tải, còn trống {}. Dọn bớt hoặc đổi thư mục rồi bấm Thử lại.", "Not enough disk space: this video needs about {} and the running ones {}, {} is free. Free some space or change the folder, then press Retry."; size(need), size(used), size(f as f64)));
        }
    }
    g.push((j.id, v, need));
    Ok(Reserve(j.id))
}
fn left(j: &Job, need: f64) { if let Some(x) = NEED.lock().unwrap().iter_mut().find(|x| x.0 == j.id) { x.2 = need.max(0.0); } }

fn video(j: &Job) -> Result<Vec<PathBuf>, String> {
    let mut out = vec![];
    let parts: &[&str] = match j.kind.as_str() { "video" => &["video"], "audio" => &["audio"], "all_sep" => &["video", "audio"], "chat" => &[], _ => &["both"] };
    phase(j, t!("Đang đọc danh sách định dạng", "Reading the format list"), -1.0);
    let (mut info, _) = ytdlp::info(&j.url(), "%(title).90s [%(id)s].%(ext)s", &j.ctl).map_err(|e| ytdlp::explain(&e))?;
    stopped(j)?;
    if matches!(info["_type"].as_str(), Some("playlist" | "multi_video")) { return Err(t!("Hãy dán link của một video cụ thể, không phải playlist hay kênh.", "Please paste the link of a single video, not a playlist or channel.")); }
    let title = info["title"].as_str().unwrap_or("").to_string();
    edit(j.id, |x| x.title = title.clone());
    match (info["is_live"] == true, info["live_status"].as_str()) {
        (true, _) | (_, Some("is_live")) => return Err(t!("Video này đang phát trực tiếp, hãy đợi buổi live kết thúc rồi tải.", "This video is live right now, wait until the stream ends, then download.")),
        (_, Some("is_upcoming")) => return Err(t!("Buổi live chưa bắt đầu.", "The stream has not started yet.")),
        _ => {}
    }
    if !parts.is_empty() { log(format!("── {title}\n{}", formats::table(&info))); }
    let stem = info["filename"].as_str().or(info["_filename"].as_str()).and_then(|f| Path::new(f).file_name()?.to_str().map(String::from)).and_then(|f| f.rfind(&format!("[{}]", j.vid)).map(|i| f[..i + j.vid.len() + 2].to_string())).unwrap_or_else(|| format!("{} [{}]", file_name(&title), j.vid));
    let mut video_file = None;
    for p in parts {
        let f = one(j, &mut info, &stem, p)?;
        if *p != "audio" { video_file = Some(f.clone()); }
        out.push(f);
    }
    if j.kind.starts_with("all") || j.kind == "chat" {
        phase(j, t!("Đang tải live chat", "Downloading the live chat"), -1.0);
        let c = j.dir.join(format!("{stem}.live_chat.json"));
        let r = if c.is_file() { log(t!("Chat này đã có sẵn, dùng lại: {}", "This chat is already here, using it: {}"; c.display())); Ok(c) } else { ytdlp::chat(&j.url(), &j.dir, &stem, &j.ctl, &|b| { edit(j.id, |x| { x.phase = t!("Đang tải live chat, {:.1} MB", "Downloading the live chat, {:.1} MB"; b / 1e6); }); }).inspect(|c| made(j, c)) };
        match r {
            Ok(c) => { if j.fill && (video_file.is_some() || j.kind == "chat") { let v = video_file.clone().unwrap_or_default(); *FILL.lock().unwrap() = Some((v.to_string_lossy().into(), c.to_string_lossy().into())); } out.push(c); }
            Err(_) if j.ctl.stop() => return Err("stop".into()),
            Err(e) if j.kind == "chat" => return Err(e),
            Err(e) => { log(t!("  ! Không tải được chat của {title} ({e}). Video vẫn được giữ.", "  ! Could not download the chat of {title} ({e}). The video is kept.")); edit(j.id, |x| x.msg = t!("Đã có video, không có chat: {e}", "Video saved, no chat: {e}")); }
        }
    }
    Ok(out)
}
/// Dòng lệnh: chỉ tải live chat của một video, chờ tới khi xong / the CLI's chat-only download
pub fn chat_only(vid: &str, dir: &Path) -> Result<PathBuf, String> { work(&Job::new(vid, "chat", dir.into(), 0, "", false)).map(|v| v[0].clone()) }
fn headers(f: &Value) -> Vec<(String, String)> {
    let mut h: Vec<(String, String)> = f["http_headers"].as_object().into_iter().flatten().filter(|(k, _)| !k.eq_ignore_ascii_case("accept-encoding") && !k.eq_ignore_ascii_case("cookie")).filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect();
    // máy chủ googlevideo không cần cookie YouTube, nên không gửi
    if h.is_empty() { h.push(("User-Agent".into(), crate::http::UA.into())); }
    h
}
/// Tải một phần (hình + tiếng, chỉ hình hoặc chỉ tiếng) và ghép, đổi mã nếu cần.
fn one(j: &Job, info: &mut Value, stem: &str, want: &str) -> Result<PathBuf, String> {
    let suffix = match want { "video" => "_video", "audio" => "_audio", _ => "" };
    let mut premium = true;
    let no = || t!("YouTube không trả về định dạng nào tải được. Live vừa xong thì YouTube còn đang xử lý; video riêng tư hoặc giới hạn tuổi cần cookie.", "YouTube returned no downloadable format. A just-ended stream is still processing; private or age-restricted videos need cookies.");
    loop {
        let c = formats::choose(info, j.max_h as f64, want, premium).map_err(|_| no())?;
        log(c.line(want));
        let l: Vec<&Value> = [&c.video, &c.audio].into_iter().flatten().collect();
        let ext = if c.container.is_empty() { formats::s(l[0], "ext").to_string() } else { c.container.to_string() };
        let src = j.dir.join(format!("{stem}{suffix}.{ext}"));
        let fin = j.dir.join(format!("{stem}{suffix}_final.mp4"));
        if c.converts() && fin.is_file() { return Ok(fin); }
        if !src.is_file() {
            let dur = formats::n(info, "duration");
            let est: Vec<f64> = l.iter().map(|f| { let b = formats::bytes(f); if b > 0.0 { b } else { formats::n(f, "tbr") * 125.0 * dur } }).collect();
            let sum: f64 = est.iter().sum();
            let have: f64 = l.iter().map(|f| dl::have(&part(j, stem, suffix, f)) as f64).sum();
            // tệp rời + tệp đã ghép + bản H.264
            let need = |done: f64| sum - done + if l.len() == 2 { sum } else { 0.0 } + if c.converts() { dur * 15.3e6 / 8.0 } else { 0.0 };
            let _r = reserve(j, need(have))?;
            edit(j.id, |x| x.total = sum);
            match get_all(j, info, &l, &est, stem, suffix, &|d| left(j, need(d))) {
                Ok(parts) => {
                    if parts.len() == 2 {
                        phase(j, t!("Đang ghép hình và tiếng", "Merging video and audio"), -1.0);
                        ffmpeg::merge(&parts[0], &parts[1], &src, formats::s(l[1], "protocol").contains("m3u8"), &j.ctl)?;
                        for p in &parts { let _ = std::fs::remove_file(p); }
                    } else { std::fs::rename(&parts[0], &src).map_err(|e| e.to_string())?; }
                    made(j, &src);
                }
                Err(e) if j.ctl.stop() => return Err(e),
                Err(e) if c.mode == "premium" && !ytdlp::is_net(&e) => { log(t!("  ! Không tải được bản Premium ({e}). Chuyển sang bản thường…", "  ! Could not download the Premium format ({e}). Using a normal format…")); premium = false; continue; }
                Err(e) => return Err(ytdlp::explain(&e)),
            }
            if c.converts() { return convert(j, &src, &fin, dur); }
        }
        return if c.converts() { convert(j, &src, &fin, formats::n(info, "duration")) } else { Ok(src) };
    }
}
fn part(j: &Job, stem: &str, suffix: &str, f: &Value) -> PathBuf { j.dir.join(format!("{stem}{suffix}.co-{}.{}.part", formats::s(f, "format_id"), formats::s(f, "ext"))) }
fn convert(j: &Job, src: &Path, fin: &Path, dur: f64) -> Result<PathBuf, String> {
    phase(j, t!("Chờ tới lượt đổi sang H.264", "Waiting to convert to H.264"), -1.0);
    let _g = loop { if let Ok(g) = ffmpeg::ONE.try_lock() { break g; } j.ctl.sleep(300); stopped(j)?; };
    let last = AtomicU64::new(0);
    ffmpeg::to_h264(src, fin, dur, &j.ctl, &|p| if now_ms() - last.load(Relaxed) > 300 { last.store(now_ms(), Relaxed); phase(j, t!("Đang đổi sang H.264", "Converting to H.264"), p); })?;
    made(j, fin);
    if j.del_src { let _ = std::fs::remove_file(src); }
    Ok(fin.to_path_buf())
}
/// Tải các luồng của một video; trả về tệp rời theo thứ tự. Link hết hạn thì xin link mới rồi tải tiếp chỗ dở.
fn get_all(j: &Job, info: &mut Value, l: &[&Value], est: &[f64], stem: &str, suffix: &str, moved: &(dyn Fn(f64) + Sync)) -> Result<Vec<PathBuf>, String> {
    let sum: f64 = est.iter().sum::<f64>().max(1.0);
    let ids: Vec<String> = l.iter().map(|f| formats::s(f, "format_id").to_string()).collect();
    let mut out = vec![];
    let mut before = 0.0;
    for (i, id) in ids.iter().enumerate() {
        let p = part(j, stem, suffix, l[i]);
        let ok = PathBuf::from(p.to_string_lossy().trim_end_matches(".part"));
        let tick = Mutex::new((now_ms(), dl::have(&p) as f64, 0.0f64));
        let show = |got: f64| {
            let mut t = tick.lock().unwrap();
            let ms = now_ms();
            if ms - t.0 >= 500 {
                let v = (got - t.1).max(0.0) * 1000.0 / (ms - t.0) as f64;
                t.2 = if t.2 == 0.0 { v } else { 0.6 * t.2 + 0.4 * v };
                (t.0, t.1) = (ms, got);
                let s = t.2;
                moved(before + got);
                edit(j.id, |x| { x.phase = t!("Đang tải", "Downloading"); x.pct = ((before + got) / sum).min(0.999); x.speed = s; if x.auto { crate::feed::progress(x); } });
            }
        };
        if !ok.is_file() {
            let mut again = 0;
            loop {
                let f = info["formats"].as_array().and_then(|a| a.iter().find(|f| formats::s(f, "format_id") == id)).cloned().ok_or_else(|| format!("format {id}"))?;
                let r = if matches!(formats::s(&f, "protocol"), "https" | "http") {
                    dl::fetch(formats::s(&f, "url"), &headers(&f), &p, conns(), &j.ctl, &|a, _| show(a as f64))
                } else {
                    let t = data_dir().join("tam");
                    let _ = std::fs::create_dir_all(&t);
                    let t = t.join(format!("i-{}.json", j.id));
                    std::fs::write(&t, info.to_string()).map_err(|e| e.to_string())?;
                    let r = ytdlp::stream(&t, id, &p, &j.ctl, &|a, _| show(a));
                    let _ = std::fs::remove_file(&t);
                    r.map_err(dl::E::Net)
                };
                match r {
                    Ok(()) => break,
                    Err(dl::E::Stop) => return Err("stop".into()),
                    Err(dl::E::Http(401 | 403 | 410)) if again < 3 => {
                        again += 1;
                        log(t!("   Link tải của {} hết hạn, đang xin link mới…", "   The download link of {} expired, getting a new one…"; j.name()));
                        *info = ytdlp::info(&j.url(), "%(title).90s [%(id)s].%(ext)s", &j.ctl)?.0;
                    }
                    Err(dl::E::Http(c)) => return Err(format!("HTTP {c}")),
                    Err(dl::E::Disk(e)) => return Err(t!("Không ghi được ra ổ đĩa: {e}", "Could not write to the disk: {e}")),
                    Err(dl::E::Net(e)) => return Err(if j.ctl.stop() { "stop".into() } else if ytdlp::is_net(&e) { e } else { format!("network: {e}") }),
                }
            }
            std::fs::rename(&p, &ok).map_err(|e| e.to_string())?;
        }
        before += est[i];
        out.push(ok);
    }
    Ok(out)
}
/// Nút Kiểm tra định dạng: bảng định dạng và kết luận một dòng.
pub fn check(url: &str, max_h: u32, want: &str) -> Result<String, String> {
    let c = Ctl::default();
    let (i, _) = ytdlp::info(url, "%(title)s", &c).map_err(|e| ytdlp::explain(&e))?;
    log(format!("── {}", i["title"].as_str().unwrap_or("")));
    let ls = i["live_status"].as_str().unwrap_or("");
    let v = if i["is_live"] == true || ls == "is_live" { t!("✘ Video đang phát trực tiếp, đợi buổi live kết thúc rồi kiểm tra lại.", "✘ This video is live right now, wait until the stream ends, then check again.") }
    else if ls == "is_upcoming" { t!("✘ Buổi live chưa bắt đầu, chưa có định dạng nào.", "✘ The stream has not started yet, no formats.") }
    else {
        log(formats::table(&i));
        let ch = formats::choose(&i, max_h as f64, want, true);
        let mut have = vec![];
        for pr in [false, true] { for c in ["av1", "vp9", "h264"] {
            let h = i["formats"].as_array().into_iter().flatten().filter(|f| formats::codec(f) == c && matches!(f["acodec"].as_str(), None | Some("none")) && formats::premium(f) == pr).map(|f| formats::n(f, "height")).fold(0.0, f64::max);
            if h > 0.0 { have.push(format!("{}{} {h}p", c.to_uppercase(), if pr { " Premium" } else { "" })); }
        } }
        let r = match ch {
            Err(()) => t!("✘ Chưa có định dạng nào. Live vừa xong thì YouTube đang xử lý, đợi rồi kiểm tra lại.", "✘ No formats yet. A just-ended stream is still processing, wait and check again."),
            Ok(c) => {
                log(t!("Đang có (hình): {}\nNếu bấm Tải bây giờ:\n{}", "Available (video): {}\nIf you download now:\n{}"; have.join(", "), c.line(want)));
                let d = c.video.as_ref().map(formats::desc).unwrap_or_default();
                if c.mode != "premium" && c.video.as_ref().map(|v| formats::s(v, "protocol").contains("m3u8")).unwrap_or(false) { log(t!("  ! Hiện chỉ có dạng phát trực tiếp (m3u8), tải chậm hơn; YouTube xử lý xong sẽ có bản tải thẳng.", "  ! Only the live-stream form (m3u8) exists for now, slower to download; a direct download appears once YouTube finishes.")); }
                match c.mode { "audio" => t!("✔ Đã có tiếng, tải được rồi.", "✔ Audio is ready."), "premium" => t!("✔ Có bản Premium ({d}), tải về sẽ đổi sang H.264.", "✔ Premium format available ({d}), it will be converted to H.264."), "av1" => t!("✔ Đã có AV1 ({d}), tải được rồi.", "✔ AV1 is ready ({d})."), _ => t!("Chưa có AV1, mới có {d}. Tải luôn được, hoặc đợi rồi kiểm tra lại.", "No AV1 yet, only {d}. Download now, or wait and check again.") }
            }
        };
        if ls == "post_live" { log(t!("  ! Buổi live vừa kết thúc, YouTube vẫn đang xử lý: bản nét nhất có thể chưa có.", "  ! The stream just ended and YouTube is still processing it: the sharpest formats may be missing.")); }
        r
    };
    log(&v);
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Các luật của hoàn tác, chạy trong một hàm vì hàng đợi là biến chung của app.
    #[test]
    fn hoan_tac() {
        CLI.store(true, Relaxed);
        let d = std::env::temp_dir().join(format!("co-ht-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = |n: &str| { let p = d.join(n); std::fs::write(&p, "x").unwrap(); p.to_string_lossy().into_owned() };
        let job = |v: &str| Job::new(v, "chat", d.clone(), 0, "", false);
        // chat đang dở: hoàn tác xoá phần dở, không hỏi gì
        let part = f("A [aaaaaaaaaaa].live_chat.json.part");
        assert_eq!(add(vec![job("aaaaaaaaaaa"), job("bbbbbbbbbbb")]), 2);
        assert_eq!(last_order().unwrap().0, 2);
        undo();
        assert!(list().is_empty() && !Path::new(&part).exists() && leftover().is_empty());
        // lấy lại đủ hai việc, rồi lại hoàn tác được
        assert_eq!(dropped().0, 2);
        restore();
        assert!(list().len() == 2 && list().iter().all(|j| j.state == State::Wait) && last_order().unwrap().0 == 2);
        // việc đã xong: tệp do app tải thì hỏi, tệp có từ trước thì không bao giờ đụng tới
        let (new, old) = (f("B [bbbbbbbbbbb].live_chat.json"), f("A [aaaaaaaaaaa].live_chat.json"));
        for j in q().iter_mut() { j.state = State::Done; j.files = vec![if j.vid.starts_with('b') { new.clone() } else { old.clone() }]; if j.vid.starts_with('b') { j.made = vec![new.clone()]; } }
        undo();
        assert_eq!(leftover(), [new.clone()]);
        assert!(Path::new(&new).exists() && list().is_empty());
        settle(false);
        assert!(Path::new(&new).exists() && Path::new(&old).exists() && leftover().is_empty());
        // hai việc cùng video: huỷ một thì phần dở của việc kia còn nguyên
        let p2 = f("C [ccccccccccc].co-137.mp4.part");
        let mut v = job("ccccccccccc"); v.kind = "video".into();
        add(vec![job("ccccccccccc"), v]);
        remove(list()[0].id);
        assert!(Path::new(&p2).exists());
        remove(list()[0].id);
        assert!(!Path::new(&p2).exists() && last_order().is_none());
        // lưu và đọc lại
        let mut j = job("ddddddddddd"); (j.state, j.auto, j.made, j.fill) = (State::Paused, true, vec!["m".into()], false);
        let k = Job::load(&j.save()).unwrap();
        assert!(k.state == State::Paused && k.auto && k.made == ["m"] && !k.fill);
        // việc VTVGo còn nguyên sau khi mở lại app, link lạ trong tệp thì bỏ
        let mut j = Job::new("58zS", "vtv", d.clone(), 0, "", false);
        j.link = "https://a.example.net/index.m3u8?t=1".into();
        let k = Job::load(&j.save()).unwrap();
        assert!(k.vid == "58zS" && k.link == j.link && k.url() == "https://vtvgo.vn/watch/58zS");
        j.link = "file:///c:/x.m3u8".into();
        assert!(Job::load(&j.save()).unwrap().link.is_empty());
        j.vid = "../x".into();
        assert!(Job::load(&j.save()).is_none());
        let p3 = vtv::temp(&d, "58zS", "https://a.example.net/index.m3u8");
        std::fs::create_dir_all(&p3).unwrap();
        add(vec![Job::new("58zS", "vtv", d.clone(), 0, "", false)]);
        remove(list()[0].id);
        assert!(!p3.exists());
        // Tạm dừng tất cả: việc đang chạy về chờ, việc mới cũng chờ
        set_hold(true);
        add(vec![job("eeeeeeeeeee")]);
        assert!(!list()[0].go && hold());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
