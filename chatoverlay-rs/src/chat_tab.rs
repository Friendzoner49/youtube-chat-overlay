//! Tab Khung chat: chọn file, chỉnh kiểu, xem thử ngay trong cửa sổ, xuất video. Mục cài đặt giữ tên như bản Python.
//! Chat overlay tab; setting names are the ones the Python app used.
use crate::{app::*, export::{self, Fail, Opt, Phase, Report}, jobs, pil::Img, proc::Ctl, settings as st, theme::th, util::*};
use eframe::egui::{self, Align, Color32, Layout, Margin, RichText, Ui, Vec2};
use serde_json::json;
use std::{collections::HashMap, path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc, Mutex}, time::{Duration, Instant}};

/// (tên, mặc định, có lưu lại không)
const NUMS: [(&str, &str, bool); 13] = [("max_messages", "10", true), ("font_size", "22", true), ("box_width", "440", true), ("box_height", "0", true), ("min_gap", "0.1", true), ("anim", "0.12", true), ("max_lines", "4", true), ("hide_after", "0", true),
    ("frame_size", "", true), ("fps", "", true), ("offset", "0", false), ("start", "0", false), ("end", "", false)];
fn num_label(k: &str) -> String {
    match k {
        "max_messages" => t!("Số tin tối đa", "Max messages"), "font_size" => t!("Cỡ chữ (px)", "Font size (px)"), "box_width" => t!("Rộng khung (px)", "Box width (px)"),
        "box_height" => t!("Cao khung (0 = tự động)", "Box height (0 = auto)"), "min_gap" => t!("Giãn cách tối thiểu (giây)", "Min gap (s)"), "anim" => t!("Hiệu ứng trượt (giây)", "Slide animation (s)"),
        "max_lines" => t!("Số dòng tối đa mỗi tin", "Max lines per message"), "hide_after" => t!("Tự ẩn sau (giây, 0 = không)", "Hide after (s, 0 = never)"), "frame_size" => t!("Khung hình", "Frame size"),
        "fps" => "FPS".into(), "offset" => t!("Dời thời gian (giây)", "Time offset (s)"), "start" => t!("Bắt đầu", "Start"), _ => t!("Kết thúc", "End"),
    }
}
#[derive(Default)]
struct Shared { ctl: Ctl, now: Mutex<(String, f64)>, end: Mutex<Option<Result<PathBuf, Fail>>>, done: AtomicBool }
/// nhịp chat cho trục thời gian: mốc của từng tin và độ dài của trục
#[derive(Default)]
struct Beat { times: Vec<f32>, dur: f64, key: String, fresh: bool, /// số cột đã đếm, theo (số cột, dời giờ)
    bins: Vec<u32>, of: (usize, i64) }
/// đang kéo gì trên trục thời gian
#[derive(Default, Clone, Copy, PartialEq)]
enum Grab { #[default] None, Start, End, At }
/// sáu chỗ đặt khung chat: (tên trong cài đặt, vị trí trên hình)
const SPOTS: [(&str, f32, f32); 6] = [("top-left", 0.03, 0.075), ("left", 0.03, 0.5), ("bottom-left", 0.03, 0.925), ("top-right", 0.97, 0.075), ("right", 0.97, 0.5), ("bottom-right", 0.97, 0.925)];
fn spot_name(k: &str) -> String {
    match k { "top-left" => t!("Trên, trái", "Top left"), "left" => t!("Giữa, trái", "Middle left"), "top-right" => t!("Trên, phải", "Top right"), "right" => t!("Giữa, phải", "Middle right"), "bottom-right" => t!("Dưới, phải", "Bottom right"), _ => t!("Dưới, trái", "Bottom left") }
}
fn clock(t: f64) -> String { let t = t.max(0.0).round() as i64; if t >= 3600 { format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60) } else { format!("{}:{:02}", t / 60, t % 60) } }
struct Shot { im: Option<Result<Img, Fail>>, key: String }
#[derive(Default)]
pub struct ChatTab {
    pub url: String, pub chat: String, pub video: String, output: String, nums: HashMap<&'static str, String>, at: String,
    run: Option<(Arc<Shared>, Opt, std::thread::JoinHandle<()>)>, out: Option<PathBuf>, ask: Option<(String, Opt, bool)>,
    shot: Arc<Mutex<Option<Shot>>>, shooting: Option<Arc<Ctl>>, tex: Option<egui::TextureHandle>, beat: Arc<Mutex<Beat>>, beat_for: String, grab: Grab, pic: Option<Arc<Img>>, shown: String, seen: (String, Option<Instant>), trust: String,
}
fn is_file(s: &str) -> bool { !s.trim().is_empty() && expand(s).is_file() }

impl ChatTab {
    pub fn new() -> ChatTab {
        ChatTab { nums: NUMS.iter().map(|&(k, d, keep)| (k, if keep { st::text(k, d) } else { d.into() })).collect(), at: st::text("preview_at", "5:00"), ..Default::default() }
    }
    pub fn running(&self) -> Option<f64> { self.run.as_ref().map(|r| r.0.now.lock().unwrap().1) }
    /// app đang đóng: dừng ffmpeg và xoá tệp dở
    pub fn close(&mut self) {
        if let Some(c) = &self.shooting { c.set(3); }
        if let Some((s, _, h)) = self.run.take() { s.ctl.set(3); let t = Instant::now(); while !h.is_finished() && t.elapsed() < Duration::from_secs(4) { std::thread::sleep(Duration::from_millis(30)); } }
    }
    fn collect(&self) -> Result<Opt, String> {
        let g = |k: &str| self.nums[k].trim();
        let bad = |k: &str| t!("Ô {} nhập sai định dạng.", "Invalid value in: {}."; num_label(k));
        fn n<T: std::str::FromStr>(s: &str, d: &str) -> Option<T> { (if s.is_empty() { d } else { s }).replace(',', ".").parse().ok() }
        macro_rules! v { ($k:literal, $d:literal) => { n(g($k), $d).ok_or_else(|| bad($k))? }; }
        let time = |k: &str| if g(k).is_empty() { Ok(0.0) } else { export::parse_time(g(k)).ok_or_else(|| bad(k)) };
        let mut o = Opt { chat: self.chat.trim().into(), video: self.video.trim().into(), output: self.output.trim().into(), fmt: st::text("fmt", "prores"), style: st::text("style", "text"), position: st::text("position", "bottom-left"),
            encoder: st::text("encoder", "auto"), avatars: st::flag("avatars", true), full: !st::flag("box_only", true), share: st::flag("share_frames", true),
            max_messages: v!("max_messages", "10"), font_size: v!("font_size", "22"), box_width: v!("box_width", "440"), box_height: v!("box_height", "0"), min_gap: v!("min_gap", "0.1"), anim: v!("anim", "0"), max_lines: v!("max_lines", "4"),
            hide_after: v!("hide_after", "0"), offset: v!("offset", "0"), fps: v!("fps", "0"), start: time("start")?, end: time("end")?, ..Default::default() };
        o.max_messages = o.max_messages.max(1);
        o.anim = o.anim.max(0.0);
        for (k, ok) in [("font_size", (4..=400).contains(&o.font_size)), ("box_width", (60..=8000).contains(&o.box_width)), ("box_height", (0..=8000).contains(&o.box_height)), ("fps", (0.0..=480.0).contains(&o.fps))] { if !ok { return Err(bad(k)); } }
        if !g("frame_size").is_empty() {
            let s = g("frame_size").to_lowercase().replace('×', "x");
            o.size = s.split_once('x').and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?))).filter(|s: &(i32, i32)| (16..=16384).contains(&s.0) && (16..=16384).contains(&s.1)).ok_or_else(|| bad("frame_size"))?;
        }
        if !is_file(&self.chat) { return Err(t!("Hãy chọn file chat .json, hoặc tải từ link YouTube.", "Please pick a chat .json file, or download one from a YouTube link.")); }
        if o.fmt == "burn" && !is_file(&self.video) { return Err(t!("Kiểu ghép thẳng vào video cần chọn video gốc.", "Burn-in needs the source video file.")); }
        // đã trả lời "vẫn tiếp tục" cho đúng cặp file này
        o.check_pair = self.trust != self.pair();
        Ok(o)
    }
    fn pair(&self) -> String { format!("{}|{}", self.chat.trim(), self.video.trim()) }
    fn key(&self) -> String { self.collect().map(|mut o| { (o.output, o.fmt, o.encoder, o.share, o.start, o.end) = Default::default(); format!("{o:?}{}", self.at) }).unwrap_or_default() }

    fn export(&mut self, ctx: &egui::Context, o: Opt) {
        let s = Arc::new(Shared::default());
        s.now.lock().unwrap().1 = -1.0;
        let (s2, o2, c) = (s.clone(), o.clone(), ctx.clone());
        let h = std::thread::spawn(move || {
            let say = |p: Phase, f: f64| *s2.now.lock().unwrap() = (match p { Phase::Images => t!("Đang tải ảnh", "Downloading images"), Phase::Layout => t!("Đang dàn trang", "Laying out"), Phase::Frames => t!("Đang xuất video", "Exporting"), Phase::Assemble => t!("Đang ghép MOV", "Building the MOV") }, f);
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| export::run(&o2, &Report { log: &|s| log(s), prog: &say, ctl: &s2.ctl }))).unwrap_or_else(|_| Err(Fail::Err("panic".into())));
            *s2.end.lock().unwrap() = Some(r);
            s2.done.store(true, Relaxed);
            c.request_repaint();
        });
        self.out = None;
        self.run = Some((s, o, h));
    }
    fn shoot(&mut self, ctx: &egui::Context, o: Opt, t: f64) {
        let key = self.key();
        let ctl = Arc::new(Ctl::default());
        self.shooting = Some(ctl.clone());
        let (slot, c) = (self.shot.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let sc = export::scene(&o, true, &Report { log: &|_| {}, prog: &|_, _| {}, ctl: &ctl })?;
                Ok(export::preview(&o, &sc, t)?)
            })).unwrap_or_else(|_| Err(Fail::Err("panic".into())));
            *slot.lock().unwrap() = Some(Shot { im: Some(r), key });
            c.request_repaint();
        });
    }
    /// gọi mỗi khung hình, kể cả khi đang ở tab khác. Trả về câu báo nếu có.
    pub fn poll(&mut self, ctx: &egui::Context) -> Option<(String, u8)> {
        if let Some((v, c)) = jobs::FILL.lock().unwrap().take() { if !v.is_empty() { self.video = v; } self.chat = c; }
        let mut note = None;
        if self.run.as_ref().is_some_and(|r| r.0.done.load(Relaxed)) {
            let (s, o, _) = self.run.take().unwrap();
            let r = s.end.lock().unwrap().take();
            note = match r {
                Some(Ok(p)) => { let m = t!("Đã xuất xong: {}", "Finished: {}"; p.file_name().unwrap_or_default().to_string_lossy()); self.out = Some(p); Some((m, 1)) }
                Some(Err(Fail::Stop)) => Some((t!("Đã huỷ.", "Cancelled."), 0)),
                Some(Err(Fail::Pair(w))) => { self.ask = Some((w, o, false)); None }
                Some(Err(Fail::Err(e))) => { log(e.clone()); Some((e, 2)) }
                None => None,
            };
        }
        let shot = self.shot.lock().unwrap().take();
        if let Some(mut s) = shot {
            self.shooting = None;
            match s.im.take() {
                Some(Ok(im)) => {
                    // thu nhỏ trước khi đưa lên card hình: khung 4K không cần thiết trong cửa sổ
                    let k = (1600.0 / im.w.max(im.h) as f64).min(1.0);
                    let small = if k < 1.0 { im.resize((im.w as f64 * k) as i32, (im.h as f64 * k) as i32) } else { im.clone() };
                    self.tex = Some(ctx.load_texture("xem-thu", egui::ColorImage::from_rgba_unmultiplied([small.w as usize, small.h as usize], &small.p), egui::TextureOptions::LINEAR));
                    self.pic = Some(Arc::new(im));
                    self.shown = s.key;
                }
                Some(Err(Fail::Pair(w))) => if let Ok(o) = self.collect() { self.ask = Some((w, o, true)); self.shown = s.key; },
                // không giữ hình của file trước, kẻo tưởng là hình của file này
                Some(Err(Fail::Err(e))) => { self.shown = s.key; (self.tex, self.pic) = (None, None); note = Some((e, 2)); }
                _ => {}
            }
        }
        if self.run.is_some() { ctx.request_repaint_after(Duration::from_millis(100)); }
        note
    }
    fn start(&mut self, ctx: &egui::Context, preview: bool) -> Option<(String, u8)> {
        self.save();
        let o = match self.collect() { Ok(o) => o, Err(e) => return Some((e, 2)) };
        if !preview { self.export(ctx, o); return None; }
        match export::parse_time(&self.at) { Some(t) => { self.shoot(ctx, o, t.max(0.0)); None } None => Some((t!("Thời điểm xem thử không hợp lệ, ví dụ đúng: 5:00.", "Invalid preview time, for example 5:00."), 2)) }
    }
    fn save(&self) { for &(k, d, keep) in &NUMS { if keep && self.nums[k] != st::text(k, d) { st::set(k, json!(self.nums[k].trim())); } } if self.at != st::text("preview_at", "5:00") { st::set("preview_at", json!(self.at.trim())); } }

    fn browse(&self, which: u8, app: &Bus) {
        let cur = match which { 0 => &self.chat, 1 => &self.video, _ => &self.output };
        let dir = expand(cur).parent().filter(|p| p.is_dir()).map(Path::to_path_buf).or_else(|| expand(&self.chat).parent().filter(|p| p.is_dir()).map(Path::to_path_buf)).unwrap_or_else(|| st::dir("download_dir"));
        app.send(move || { let d = rfd::FileDialog::new().set_directory(dir);
            Msg::File(which, match which { 0 => d.add_filter("Live chat", &["json"]).pick_file(), 1 => d.add_filter("Video", &["mp4", "mkv", "webm", "mov"]).pick_file(), _ => d.save_file() }) });
    }
    /// Ô nguồn: lúc thường chỉ hiện tên tệp cho gọn, bấm vào thì hiện đủ đường dẫn để sửa hay dán.
    fn chip(&mut self, ui: &mut Ui, which: u8, w: f32, app: &Bus) {
        let (label, h) = if which == 0 { ("Chat".to_string(), t!("chọn hoặc kéo thả file .json", "pick or drop a .json file")) } else { ("Video".to_string(), t!("không bắt buộc", "optional")) };
        ui.allocate_ui_with_layout(Vec2::new(w, 34.0), Layout::left_to_right(Align::Center), |ui| {
            egui::Frame::new().fill(th().card).stroke(egui::Stroke::new(1.0_f32, th().line)).corner_radius(5).inner_margin(Margin { left: 11, right: 3, top: 2, bottom: 2 }).show(ui, |ui| {
                ui.set_width(w - 14.0);
                ui.spacing_mut().interact_size.y = 28.0;
                ui.label(small(label));
                let s = if which == 0 { &mut self.chat } else { &mut self.video };
                let empty = s.trim().is_empty();
                let mut go = false;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    go = ui.add(egui::Button::new(RichText::new(if empty { t!("Chọn", "Browse") } else { t!("Đổi", "Change") }).size(13.0)).min_size(Vec2::new(0.0, 27.0))).clicked();
                    let id = ui.id().with(("chip", which));
                    let mut name = Path::new(s.trim()).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let bad = !empty && !is_file(s);
                    let edit = ui.memory(|m| m.has_focus(id));
                    // tên dài: cắt bằng dấu ba chấm thay vì đứt ngang chữ
                    let (room, font) = (ui.available_width() - 12.0, egui::TextStyle::Body.resolve(ui.style()));
                    let wide = |s: &str| ui.fonts(|f| f.layout_no_wrap(s.into(), font.clone(), th().ink).size().x);
                    let full = wide(&name);
                    if !edit && full > room && room > 40.0 { let mut c: Vec<char> = name.chars().collect(); c.truncate((c.len() as f32 * room / full) as usize); while c.len() > 1 && wide(&format!("{}…", c.iter().collect::<String>())) > room { c.pop(); } name = c.into_iter().collect::<String>() + "…"; }
                    let e = egui::TextEdit::singleline(if edit { s } else { &mut name }).id(id).frame(false).hint_text(hint(h)).desired_width(ui.available_width()).margin(Margin::symmetric(4, 5)).text_color(if bad && !edit { th().bad } else { th().ink });
                    let q = mark(if which == 0 { "chat" } else { "video" }, ui.add(e));
                    if !edit && !empty { q.on_hover_text(if bad { t!("Không thấy file này: {s}", "This file is missing: {s}") } else { s.clone() }); }
                });
                if go { self.browse(which, app); }
            });
        });
    }
    pub fn picked(&mut self, which: u8, p: PathBuf) { let s = p.to_string_lossy().into_owned(); match which { 0 => self.chat = s, 1 => self.video = s, _ => self.output = s } }
    /// tệp vừa vào Thùng rác thì bỏ khỏi các ô
    pub fn forget(&mut self, l: &[String]) { for s in [&mut self.chat, &mut self.video] { if l.contains(s) && !is_file(s) { s.clear(); } } }
    /// kéo thả file vào cửa sổ
    pub fn drop(&mut self, p: &Path) -> bool {
        let e = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if e == "json" { self.picked(0, p.into()); } else if ["mp4", "mkv", "webm", "mov"].contains(&e.as_str()) { self.picked(1, p.into()); } else { return false; }
        true
    }
    fn number(&mut self, ui: &mut Ui, k: &'static str) {
        line(ui, num_label(k), |ui| { let auto = matches!(k, "frame_size" | "fps"); ui.add(egui::TextEdit::singleline(self.nums.get_mut(k).unwrap()).hint_text(hint(if auto { t!("theo video", "as video") } else { String::new() })).desired_width(if auto { 88.0 } else { 52.0 }).horizontal_align(Align::Max).margin(Margin::symmetric(9, 5))); });
    }
    pub fn ui(&mut self, ui: &mut Ui, bus: &Bus) -> Option<(String, u8)> {
        let ctx = ui.ctx().clone();
        let mut note = None;
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
        let w = ui.available_width();
        let wide = w > 960.0;
        ui.horizontal(|ui| {
            let ids = video_ids(&self.url);
            let n = ids.len();
            let r = mark("link", ui.add(egui::TextEdit::singleline(&mut self.url).hint_text(hint(t!("Dán link YouTube, nhiều link cũng được", "Paste YouTube links, several are fine"))).desired_width(if wide { w * 0.25 } else { w - 160.0 }).margin(Margin::symmetric(11, 8))));
            let mut go = ui.add_enabled(n > 0, egui::Button::new(if n > 1 { t!("Tải {n} chat", "Download {n} chats") } else { t!("Tải chat", "Download chat") }).min_size(Vec2::new(0.0, 34.0))).clicked();
            go |= n > 0 && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if go {
                let k = jobs::add(ids.iter().map(|v| { let mut j = jobs::Job::new(v, "chat", st::dir("download_dir"), 0, "", false); j.fill = n == 1; j }).collect());
                self.url.clear();
                note = Some(if k == 0 { (t!("Chat này đang có trong hàng đợi rồi.", "This chat is already in the queue."), 0) } else if n == 1 { (t!("Đã thêm vào hàng đợi. Tải xong sẽ tự điền vào ô Chat. Nhầm thì bấm Hoàn tác.", "Added to the queue. It fills the Chat box when done. Press Undo if it was a mistake."), 1) } else { (t!("Đã thêm {k} chat vào hàng đợi. Xong thì bấm Dùng file này để chọn. Nhầm thì bấm Hoàn tác.", "Added {k} chats to the queue. Press Use this file on the one you need. Press Undo if it was a mistake."), 1) });
            }
            if wide { let left = ui.available_width() - 10.0; self.chip(ui, 0, left * 0.58, bus); self.chip(ui, 1, left * 0.42, bus); }
        });
        if !wide { ui.horizontal(|ui| { self.chip(ui, 0, (w - 10.0) * 0.58, bus); self.chip(ui, 1, (w - 10.0) * 0.42, bus); }); }
        self.listen(&ctx);
        // cửa sổ quá thấp thì cuộn, chứ không bóp méo hình
        egui::ScrollArea::vertical().id_salt("khung").auto_shrink([false, false]).show(ui, |ui| {
            let h = ui.available_height().max(TL + 10.0 + 120.0);
            let side = side_width(w);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.allocate_ui_with_layout(Vec2::new(ui.available_width() - side - 12.0, h), Layout::top_down(Align::Min), |ui| {
                    if let Some(n) = self.stage(ui, h - TL - 10.0) { note = Some(n); }
                    if let Some(n) = self.timeline(ui, &ctx) { note = Some(n); }
                });
                ui.allocate_ui_with_layout(Vec2::new(side, h), Layout::top_down(Align::Min), |ui| if let Some(n) = self.inspector(ui, &ctx, h, bus) { note = Some(n); });
            });
        });
        // đổi cài đặt, chọn file hay dời kim là hình tự vẽ lại, sau khi ngừng chỉnh nửa giây
        if is_file(&self.chat) && self.ask.is_none() && self.grab == Grab::None {
            let k = self.key();
            if k != self.seen.0 { self.seen = (k, Some(Instant::now())); }
            else if !k.is_empty() && k != self.shown && self.shooting.is_none() && self.seen.1.is_some_and(|t| t.elapsed() > Duration::from_millis(350)) { note = self.start(&ctx, true).or(note); }
            if !self.seen.0.is_empty() && self.seen.0 != self.shown { ctx.request_repaint_after(Duration::from_millis(120)); }
        }
        if let Some((w, mut o, preview)) = self.ask.take() {
            let mut keep = true;
            egui::Modal::new("cap".into()).frame(modal(&ctx)).show(&ctx, |ui| {
                ui.set_width(460.0);
                ui.label(b(t!("File chat và video có vẻ không cùng một buổi live", "The chat and the video do not seem to be from the same stream")).size(16.0));
                ui.label(&w);
                ui.horizontal(|ui| {
                    if ui.add(primary(t!("Vẫn tiếp tục", "Continue anyway"))).clicked() { keep = false; self.trust = self.pair(); o.check_pair = false; if preview { note = self.start(&ctx, true); } else { self.export(&ctx, o.clone()); } }
                    if ui.button(t!("Dừng lại", "Stop")).clicked() { keep = false; }
                });
            });
            if keep { self.ask = Some((w, o, preview)); }
        }
        note
    }
    /// Đọc nhịp chat ở luồng phụ mỗi khi đổi file.
    fn listen(&mut self, ctx: &egui::Context) {
        let k = self.pair();
        if k == self.beat_for { return; }
        self.beat_for = k.clone();
        let (chat, video, slot, c) = (expand(&self.chat), expand(&self.video), self.beat.clone(), ctx.clone());
        let (hc, hv) = (is_file(&self.chat), is_file(&self.video));
        *slot.lock().unwrap() = Beat { key: k.clone(), ..Default::default() };
        if !hc { return; }
        std::thread::spawn(move || {
            let times = crate::chat::beat(&chat);
            let v = if hv { crate::ffmpeg::probe(&video).map(|p| p.3).unwrap_or(0.0) } else { 0.0 };
            let dur = if v > 0.0 { v } else { times.last().map(|t| *t as f64 + 1.0).unwrap_or(0.0) };
            let mut b = slot.lock().unwrap();
            if b.key == k { *b = Beat { times, dur, key: k, fresh: true, ..Default::default() }; }
            c.request_repaint();
        });
    }
    /// Khung hình xem thử, có sáu chấm để đặt khung chat ngay trên hình.
    fn stage(&mut self, ui: &mut Ui, h: f32) -> Option<(String, u8)> {
        let t = th();
        let (r, all) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), egui::Sense::hover());
        let p = ui.painter_at(r);
        p.rect_filled(r, 5, Color32::from_rgb(12, 13, 15));
        let a = self.tex.as_ref().map(|t| t.size_vec2()).unwrap_or(Vec2::new(16.0, 9.0));
        let k = (r.width() / a.x).min(r.height() / a.y);
        let pic = egui::Rect::from_center_size(r.center(), a * k);
        match &self.tex {
            Some(x) => egui::Image::new((x.id(), pic.size())).corner_radius(5).paint_at(ui, pic),
            None => {
                p.rect_filled(pic, 5, Color32::from_rgb(36, 39, 44));
                let s = if self.shooting.is_some() { t!("Đang vẽ hình xem thử…", "Drawing the preview…") } else if is_file(&self.chat) { t!("Chưa vẽ được hình xem thử từ file này", "No preview from this file yet") } else { t!("Chọn file chat hoặc dán link YouTube, hình xem thử hiện ở đây", "Pick a chat file or paste a YouTube link, the preview shows here") };
                p.text(pic.center(), egui::Align2::CENTER_CENTER, s, egui::FontId::proportional(14.0), Color32::from_rgb(168, 175, 186));
            }
        }
        let (cur, near) = (st::text("position", "bottom-left"), all.contains_pointer() || st::flag("pos_tip", true));
        for (k, x, y) in SPOTS {
            let c = pic.min + Vec2::new(pic.width() * x, pic.height() * y);
            let q = mark(&format!("pos-{k}"), ui.interact(egui::Rect::from_center_size(c, Vec2::splat(30.0)), ui.id().with(("pos", k)), egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t!("Đặt khung chat: {}", "Place the chat: {}"; spot_name(k)));
            q.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, k == cur, spot_name(k)));
            if k == cur { p.circle_filled(c, 11.0, t.acc); p.circle_filled(c, 5.5, Color32::WHITE); }
            else { let k = if near { 1.0 } else { 0.6 }; p.circle(c, if q.hovered() || q.has_focus() { 9.5 } else { 7.0 }, Color32::from_black_alpha(130).gamma_multiply(k), egui::Stroke::new(2.0_f32, Color32::WHITE.gamma_multiply(k))); }
            if q.clicked() { st::set("position", json!(k)); st::set("pos_tip", json!(false)); }
        }
        let pill = |s: &str, at: egui::Pos2, al: egui::Align2| { let g = p.layout_no_wrap(s.into(), egui::FontId::proportional(12.5), Color32::WHITE); let q = al.anchor_size(at, g.size() + Vec2::new(18.0, 9.0)); p.rect_filled(q, 4, Color32::from_black_alpha(185)); p.galley(q.min + Vec2::new(9.0, 4.5), g, Color32::WHITE); };
        if all.contains_pointer() || st::flag("pos_tip", true) && self.tex.is_some() { pill(&t!("Bấm một chấm để dời khung chat", "Press a dot to move the chat"), pic.center_bottom() - Vec2::new(0.0, 12.0), egui::Align2::CENTER_BOTTOM); }
        if self.shooting.is_some() && self.tex.is_some() { pill(&t!("Đang vẽ lại…", "Updating…"), pic.center_top() + Vec2::new(0.0, 12.0), egui::Align2::CENTER_TOP); }
        None
    }
    /// Trục thời gian: cột là nhịp chat, hai thanh là đoạn xuất, kim đỏ là chỗ đang xem.
    fn timeline(&mut self, ui: &mut Ui, ctx: &egui::Context) -> Option<(String, u8)> {
        let (t, mut note) = (th(), None);
        let ready = is_file(&self.chat);
        egui::Frame::new().fill(t.card).stroke(egui::Stroke::new(1.0_f32, t.line)).corner_radius(5).inner_margin(Margin { left: 13, right: 13, top: 7, bottom: 5 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.spacing_mut().interact_size.y = 28.0;
            let sm = |s: String| egui::Button::new(RichText::new(s).size(13.0)).min_size(Vec2::new(0.0, 28.0));
            let time = |ui: &mut Ui, s: &mut String, h: &str| ui.add(egui::TextEdit::singleline(s).hint_text(hint(h)).desired_width(54.0).margin(Margin::symmetric(8, 4)));
            ui.horizontal(|ui| {
                ui.label(small(t!("Xem thử tại", "Preview at")));
                mark("at", time(ui, &mut self.at, ""));
                if mark("shoot", ui.add_enabled(ready && self.shooting.is_none(), sm(t!("Xem thử", "Preview")))).clicked() { note = self.start(ctx, true); }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add_enabled(self.pic.is_some(), sm(t!("Mở ảnh đúng cỡ", "Open full size"))).clicked() {
                        if let (Some(i), Ok(o), Some(at)) = (self.pic.clone(), self.collect(), export::parse_time(&self.at)) {
                            let p = export::preview_path(&o, at);
                            match export::save_png(&i, &p) { Ok(()) => { open_path(&p.to_string_lossy()); note = Some((t!("Đã lưu ảnh xem thử: {}", "Preview saved: {}"; p.display()), 1)); } Err(e) => note = Some((e, 2)) }
                        }
                    }
                });
            });
            let (r, q) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), egui::Sense::click_and_drag());
            let q = mark("track", q);
            let p = ui.painter_at(r.expand2(Vec2::new(8.0, 0.0)));
            let slot = self.beat.clone();
            let mut bt = slot.lock().unwrap();
            let dur = bt.dur;
            // video ngắn hơn chỗ đang xem: dời kim về giữa để hình có nội dung
            if std::mem::take(&mut bt.fresh) && dur > 0.0 && export::parse_time(&self.at).is_none_or(|a| a > dur) { self.at = clock(dur / 2.0); }
            let n = (r.width() / 6.0) as usize;
            if dur <= 0.0 || n == 0 {
                for i in 0..n { p.rect_filled(egui::Rect::from_min_size(egui::pos2(r.left() + i as f32 * 6.0, r.bottom() - 6.0), Vec2::new(4.4, 3.0)), 1, t.barx); }
                self.grab = Grab::None;
            } else {
                let off = export::parse_time(self.nums["offset"].trim()).or_else(|| self.nums["offset"].trim().parse().ok()).unwrap_or(0.0);
                let of = (n, (off * 10.0) as i64);
                if bt.of != of || bt.bins.is_empty() {
                    let mut b = vec![0u32; n];
                    for x in &bt.times { let i = (*x as f64 + off) / dur * n as f64; if i >= 0.0 && (i as usize) < n { b[i as usize] += 1; } }
                    (bt.bins, bt.of) = (b, of);
                }
                let end = Some(self.nums["end"].trim()).filter(|s| !s.is_empty()).and_then(export::parse_time).unwrap_or(dur).clamp(0.0, dur);
                let start = export::parse_time(self.nums["start"].trim()).unwrap_or(0.0).clamp(0.0, end);
                let at = export::parse_time(&self.at).unwrap_or(0.0).clamp(0.0, dur);
                let x = |v: f64| r.left() + (v / dur) as f32 * r.width();
                let (xs, xe, xa) = (x(start), x(end), x(at));
                // kéo: gần thanh nào thì cầm thanh đó, còn lại là dời kim
                if let Some(m) = q.interact_pointer_pos() {
                    if q.drag_started() || q.clicked() || self.grab == Grab::None {
                        let o = ctx.input(|i| i.pointer.press_origin()).unwrap_or(m).x;
                        let (ds, de) = ((o - xs).abs(), (o - xe).abs());
                        self.grab = if ds.min(de) > 8.0 { Grab::At } else if ds < de || (ds == de && o > xs) { Grab::Start } else { Grab::End };
                    }
                    let v = (((m.x - r.left()) / r.width()).clamp(0.0, 1.0) as f64) * dur;
                    match self.grab {
                        Grab::Start => { let v = v.min(end - 1.0).max(0.0); self.nums.insert("start", if v < 0.5 { "0".into() } else { clock(v) }); }
                        Grab::End => { let v = v.max(start + 1.0).min(dur); self.nums.insert("end", if v > dur - 0.5 { String::new() } else { clock(v) }); }
                        _ => self.at = clock(v),
                    }
                }
                if !q.is_pointer_button_down_on() && !q.dragged() { self.grab = Grab::None; }
                if let Some(m) = q.hover_pos() { let near = (m.x - xs).abs().min((m.x - xe).abs()) <= 8.0; ctx.set_cursor_icon(if near || matches!(self.grab, Grab::Start | Grab::End) { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::PointingHand }); }
                let max = bt.bins.iter().copied().max().unwrap_or(1).max(1) as f32;
                let w = r.width() / n as f32;
                for (i, v) in bt.bins.iter().enumerate() {
                    let l = r.left() + i as f32 * w;
                    let h = (*v as f32 / max * 38.0).max(2.0);
                    p.rect_filled(egui::Rect::from_min_max(egui::pos2(l, r.bottom() - 3.0 - h), egui::pos2(l + w - 1.6, r.bottom() - 3.0)), 1, if l + w * 0.5 >= xs && l + w * 0.5 <= xe { t.on } else { t.barx });
                }
                for c in [xs, xe] { p.rect_filled(egui::Rect::from_center_size(egui::pos2(c, r.center().y), Vec2::new(5.0, r.height())), 2, t.ink); }
                p.rect_filled(egui::Rect::from_min_max(egui::pos2(xa - 1.0, r.top()), egui::pos2(xa + 1.0, r.bottom())), 0, t.acc);
                p.add(egui::Shape::convex_polygon(vec![egui::pos2(xa - 6.0, r.top()), egui::pos2(xa + 6.0, r.top()), egui::pos2(xa, r.top() + 7.0)], t.acc, egui::Stroke::NONE));
                #[cfg(debug_assertions)]
                { mark("hs", q.clone().with_new_rect(egui::Rect::from_center_size(egui::pos2(xs, r.center().y), Vec2::splat(4.0)))); mark("he", q.clone().with_new_rect(egui::Rect::from_center_size(egui::pos2(xe, r.center().y), Vec2::splat(4.0)))); }
            }
            let some = !bt.times.is_empty();
            let total = bt.times.len();
            drop(bt);
            ui.horizontal(|ui| {
                ui.label(small(t!("Bắt đầu", "Start")));
                time(ui, self.nums.get_mut("start").unwrap(), "0");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    time(ui, self.nums.get_mut("end").unwrap(), &if dur > 0.0 { clock(dur) } else { t!("hết", "end") });
                    ui.label(small(t!("Kết thúc", "End")));
                    if some && ui.available_width() > 180.0 { ui.with_layout(Layout::centered_and_justified(egui::Direction::LeftToRight), |ui| ui.add(egui::Label::new(small(t!("{total} tin nhắn, cột cao là lúc chat đông", "{total} messages, tall bars are busy moments"))).truncate())); }
                });
            });
        });
        note
    }
    /// Cột cài đặt bên phải. Nút xuất nằm ngoài phần cuộn nên lúc nào cũng thấy.
    fn inspector(&mut self, ui: &mut Ui, ctx: &egui::Context, h: f32, bus: &Bus) -> Option<(String, u8)> {
        let mut note = None;
        let ready = is_file(&self.chat);
        egui::Frame::new().fill(th().card).stroke(egui::Stroke::new(1.0_f32, th().line)).corner_radius(5).inner_margin(Margin { left: 15, right: 5, top: 12, bottom: 14 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(h - 28.0);
            ui.spacing_mut().item_spacing.y = 7.0;
            let foot = 42.0 + if self.run.is_some() || self.out.is_some() { 38.0 } else { 0.0 };
            let sh = h - 28.0 - foot - 12.0;
            egui::ScrollArea::vertical().id_salt("cai-dat").max_height(sh).min_scrolled_height(sh).auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 10.0);
                let w = ui.available_width();
                let combo = |ui: &mut Ui, label: String, key: &str, l: &[(&str, String)]| { ui.label(small(label)); pick(ui, key, key, l[0].0, l, w); };
                ui.label(small(t!("Giao diện chat", "Chat style")));
                segment(ui, "style", "text", &[("text", t!("Chỉ chữ", "Text"), t!("Chỉ chữ, viền đen", "Text only, black outline")), ("bubble", t!("Bong bóng", "Bubbles"), t!("Bong bóng mờ từng tin", "Translucent bubbles")), ("box", t!("Khung nền", "Panel"), t!("Khung nền mờ kiểu YouTube", "YouTube-style panel"))]);
                for k in ["font_size", "box_width", "max_messages"] { self.number(ui, k); }
                let tog = |ui: &mut Ui, k: &str, s: String, tip: String| { let mut v = st::flag(k, true); line(ui, s, |ui| if mark(k, toggle(ui, &mut v).on_hover_text(tip)).changed() { st::set(k, json!(v)); }); };
                tog(ui, "avatars", t!("Hiện avatar", "Show avatars"), t!("Ảnh đại diện cạnh tên người chat", "The picture next to each name"));
                let more = st::flag("more_open", false);
                let q = line_button(ui, t!("Tuỳ chỉnh thêm", "More options"), more);
                if mark("more", q).clicked() { st::set("more_open", json!(!more)); }
                if more {
                    let l: Vec<(&str, String)> = ["bottom-left", "bottom-right", "left", "right", "top-left", "top-right"].iter().map(|k| (*k, spot_name(k))).collect();
                    combo(ui, t!("Vị trí", "Position"), "position", &l);
                    for k in ["box_height", "min_gap", "anim", "max_lines", "hide_after", "frame_size", "fps", "offset"] { self.number(ui, k); }
                    tog(ui, "box_only", t!("Chỉ xuất vùng chat", "Chat area only"), t!("Chỉ xuất vùng khung chat: file nhẹ, xuất nhanh", "Export only the chat box area: smaller and faster"));
                    tog(ui, "share_frames", t!("Dùng chung khung trùng", "Share identical frames"), t!("Xuất nhanh và nhẹ hơn. Tắt nếu phần mềm dựng đọc lỗi.", "Faster and smaller. Turn it off if your editor fails to read the file."));
                }
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0), egui::Sense::hover());
                ui.painter().hline(r.x_range(), r.center().y, egui::Stroke::new(1.0_f32, th().line));
                combo(ui, t!("Kiểu xuất", "Output"), "fmt", &[("prores", t!("MOV trong suốt ProRes 4444, cho DaVinci", "Transparent MOV ProRes 4444, for DaVinci")), ("ffv1", t!("MOV trong suốt FFV1, file nhẹ hơn", "Transparent MOV FFV1, smaller file")), ("mov", t!("MOV trong suốt Animation, cho Premiere", "Transparent MOV Animation, for Premiere")),
                    ("webm", t!("WebM trong suốt VP9, cho OBS", "Transparent WebM VP9, for OBS")), ("green", t!("MP4 phông xanh", "Green-screen MP4")), ("burn", t!("Ghép thẳng vào video gốc", "Burn into the source video"))]);
                if matches!(st::text("fmt", "").as_str(), "green" | "burn") {
                    combo(ui, t!("Bộ mã hoá", "Encoder"), "encoder", &[("auto", t!("Tự động (ưu tiên GPU)", "Auto (prefer GPU)")), ("av1_nvenc", "NVIDIA AV1 (RTX 40/50)".into()), ("hevc_nvenc", "NVIDIA HEVC".into()), ("av1_qsv", "Intel AV1".into()), ("hevc_qsv", "Intel HEVC".into()), ("hevc_amf", "AMD HEVC".into()), ("hevc_videotoolbox", "Mac HEVC".into()), ("libx264", t!("CPU H.264 (chậm)", "CPU H.264 (slow)")), ("libsvtav1", t!("CPU AV1 (rất chậm)", "CPU AV1 (very slow)"))]);
                }
                ui.label(small(t!("Lưu thành", "Save as")));
                ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(t!("Chọn", "Browse")).clicked() { self.browse(2, bus); }
                    field(ui, &mut self.output, hint(t!("tự đặt tên cạnh file chat", "named next to the chat file")));
                }));
            });
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.set_max_width(ui.available_width() - 10.0);
                match &self.run {
                    None => { if mark("export", full(ui, ready, 42.0, big(t!("Xuất video", "Export video"), 0.0))).clicked() { note = self.start(ctx, false); } }
                    Some(r) => { if mark("export", full(ui, true, 42.0, egui::Button::new(t!("Huỷ xuất video", "Cancel the export")))).clicked() { r.0.ctl.set(2); } }
                }
                if let Some(r) = &self.run {
                    let (s, p) = r.0.now.lock().unwrap().clone();
                    bar(ui, p);
                    ui.label(RichText::new(if p < 0.0 { t!("Đang chuẩn bị…", "Preparing…") } else { format!("{s} {:.0}%", p * 100.0) }).size(13.0));
                } else if let Some(p) = self.out.clone() {
                    ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(t!("Mở thư mục", "Open folder")).clicked() { if let Some(d) = p.parent() { open_path(&d.to_string_lossy()); } }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(RichText::new(p.file_name().unwrap_or_default().to_string_lossy()).size(13.0).color(th().good)).truncate()).on_hover_text(p.display().to_string()));
                    }));
                }
            });
        });
        note
    }
}
/// chiều cao của khối trục thời gian
const TL: f32 = 132.0;
fn line_button(ui: &mut Ui, s: String, open: bool) -> egui::Response {
    let (r, q) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), egui::Sense::click());
    let c = if q.hovered() || q.has_focus() { th().ink } else { th().dim };
    ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, s, egui::FontId::proportional(14.0), c);
    let (m, d) = (r.right_center() - Vec2::new(8.0, 0.0), if open { -2.0 } else { 2.0 });
    ui.painter().line(vec![m + Vec2::new(-4.0, -d), m + Vec2::new(0.0, d), m + Vec2::new(4.0, -d)], egui::Stroke::new(1.6_f32, c));
    q.on_hover_cursor(egui::CursorIcon::PointingHand)
}
pub fn bar(ui: &mut Ui, p: f64) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 3, th().line);
    let mut f = r;
    if p >= 0.0 { f.set_width(r.width() * p as f32); } else { let x = (ui.input(|i| i.time) * 0.5).fract() as f32; f.set_width(r.width() * 0.25); f = f.translate(Vec2::new(r.width() * 0.75 * x, 0.0)); }
    ui.painter().rect_filled(f, 3, th().on);
}
/// nhãn bên trái rộng cố định, phần còn lại xếp từ phải sang
pub fn row(ui: &mut Ui, label: String, f: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(150.0, 30.0), Layout::left_to_right(Align::Center), |ui| { ui.set_min_width(150.0); ui.label(label); });
        ui.with_layout(Layout::right_to_left(Align::Center), f);
    });
}
pub fn field(ui: &mut Ui, s: &mut String, h: RichText) -> egui::Response { ui.add(egui::TextEdit::singleline(s).hint_text(h).desired_width(ui.available_width()).margin(Margin::symmetric(8, 6))) }
/// chữ mẫu trong ô trống: xám nhạt để không lẫn với chữ đã nhập
pub fn hint(s: impl Into<String>) -> RichText { RichText::new(s).color(Color32::from_rgba_unmultiplied(th().off.r(), th().off.g(), th().off.b(), 190)) }
