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
        "max_lines" => t!("Số dòng tối đa mỗi tin", "Max lines per message"), "hide_after" => t!("Tự ẩn tin sau (giây, 0 = không)", "Hide after (s, 0 = never)"), "frame_size" => t!("Khung hình (trống = theo video)", "Frame size (blank = video)"),
        "fps" => t!("FPS (trống = theo video)", "FPS (blank = video)"), "offset" => t!("Dời thời gian (giây)", "Time offset (s)"), "start" => t!("Bắt đầu", "Start"), _ => t!("Kết thúc (trống = hết)", "End (blank = to the end)"),
    }
}
#[derive(Default)]
struct Shared { ctl: Ctl, now: Mutex<(String, f64)>, end: Mutex<Option<Result<PathBuf, Fail>>>, done: AtomicBool }
struct Shot { im: Option<Result<Img, Fail>>, key: String }
#[derive(Default)]
pub struct ChatTab {
    pub url: String, pub chat: String, pub video: String, output: String, nums: HashMap<&'static str, String>, at: String,
    run: Option<(Arc<Shared>, Opt, std::thread::JoinHandle<()>)>, out: Option<PathBuf>, ask: Option<(String, Opt, bool)>,
    shot: Arc<Mutex<Option<Shot>>>, shooting: Option<Arc<Ctl>>, tex: Option<egui::TextureHandle>, pic: Option<Arc<Img>>, shown: String, seen: (String, Option<Instant>), trust: String,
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
                Some(Err(Fail::Err(e))) => { self.shown = s.key; note = Some((e, 2)); }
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

    fn file(&mut self, ui: &mut Ui, label: String, which: u8, app: &Bus) {
        row(ui, label, |ui| {
            if ui.button(t!("Chọn…", "Browse…")).clicked() {
                let cur = match which { 0 => &self.chat, 1 => &self.video, _ => &self.output };
                let dir = expand(cur).parent().filter(|p| p.is_dir()).map(Path::to_path_buf).or_else(|| expand(&self.chat).parent().filter(|p| p.is_dir()).map(Path::to_path_buf)).unwrap_or_else(|| st::dir("download_dir"));
                app.send(move || { let d = rfd::FileDialog::new().set_directory(dir);
                    Msg::File(which, match which { 0 => d.add_filter("Live chat", &["json"]).pick_file(), 1 => d.add_filter("Video", &["mp4", "mkv", "webm", "mov"]).pick_file(), _ => d.save_file() }) });
            }
            let h: String = match which { 0 => "….live_chat.json".into(), 1 => t!("để trống thì dùng khung 1920x1080", "blank uses a 1920x1080 frame"), _ => t!("trống = tự đặt tên cạnh file chat", "blank = named next to the chat file") };
            let s = match which { 0 => &mut self.chat, 1 => &mut self.video, _ => &mut self.output };
            field(ui, s, hint(h));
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
    fn number(&mut self, ui: &mut Ui, k: &'static str, w: f32) {
        ui.allocate_ui_with_layout(Vec2::new(w, 30.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_width(w);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(egui::TextEdit::singleline(self.nums.get_mut(k).unwrap()).desired_width(76.0).margin(Margin::symmetric(8, 6)));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(num_label(k)).truncate()));
            });
        });
    }
    pub fn ui(&mut self, ui: &mut Ui, bus: &Bus) -> Option<(String, u8)> {
        let ctx = ui.ctx().clone();
        let mut note = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            card(ui, |ui| {
                row(ui, t!("Link YouTube", "YouTube link"), |ui| {
                    let ids = video_ids(&self.url);
                    let n = ids.len();
                    let mut go = ui.add_enabled(n > 0, egui::Button::new(if n > 1 { t!("Tải {n} chat", "Download {n} chats") } else { t!("Tải chat", "Download chat") })).clicked();
                    let r = field(ui, &mut self.url, hint(t!("https://www.youtube.com/watch?v=…  dán được nhiều link", "https://www.youtube.com/watch?v=…  several links are fine")));
                    go |= n > 0 && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if go {
                        let k = jobs::add(ids.iter().map(|v| { let mut j = jobs::Job::new(v, "chat", st::dir("download_dir"), 0, "", false); j.fill = n == 1; j }).collect());
                        self.url.clear();
                        note = Some(if k == 0 { (t!("Chat này đang có trong hàng đợi rồi.", "This chat is already in the queue."), 0) } else if n == 1 { (t!("Đã thêm vào hàng đợi. Tải xong sẽ tự điền vào ô File chat. Nhầm thì bấm Hoàn tác.", "Added to the queue. It fills the Chat file box when done. Press Undo if it was a mistake."), 1) } else { (t!("Đã thêm {k} chat vào hàng đợi. Xong thì bấm Dùng file này để chọn. Nhầm thì bấm Hoàn tác.", "Added {k} chats to the queue. Press Use this file on the one you need. Press Undo if it was a mistake."), 1) });
                    }
                });
                self.file(ui, t!("File chat", "Chat file"), 0, bus);
                self.file(ui, t!("Video gốc (tuỳ chọn)", "Source video (optional)"), 1, bus);
                self.file(ui, t!("Lưu thành", "Save as"), 2, bus);
            });
            ui.add_space(4.0);
            if let Some(n) = crate::app::queue(ui, true) { note = Some(n); }
            let total = ui.available_width();
            let left = (total * 0.44).clamp(330.0, 460.0);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(left, 0.0), Layout::top_down(Align::Min), |ui| card(ui, |ui| self.options(ui)));
                ui.allocate_ui_with_layout(Vec2::new(total - left - 8.0, 0.0), Layout::top_down(Align::Min), |ui| card(ui, |ui| if let Some(n) = self.right(ui, &ctx) { note = Some(n); }));
            });
        });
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
    fn options(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        let combo = |ui: &mut Ui, label: String, key: &str, l: &[(&str, String)]| { ui.label(small(label)); pick(ui, key, key, l[0].0, l, w - 8.0); };
        combo(ui, t!("Kiểu xuất", "Output"), "fmt", &[("prores", t!("MOV trong suốt ProRes 4444, cho DaVinci", "Transparent MOV ProRes 4444, for DaVinci")), ("ffv1", t!("MOV trong suốt FFV1, file nhẹ hơn", "Transparent MOV FFV1, smaller file")), ("mov", t!("MOV trong suốt Animation, cho Premiere", "Transparent MOV Animation, for Premiere")),
            ("webm", t!("WebM trong suốt VP9, cho OBS", "Transparent WebM VP9, for OBS")), ("green", t!("MP4 phông xanh", "Green-screen MP4")), ("burn", t!("Ghép thẳng vào video gốc", "Burn into the source video"))]);
        combo(ui, t!("Giao diện chat", "Chat style"), "style", &[("text", t!("Chỉ chữ, viền đen", "Text only, black outline")), ("bubble", t!("Bong bóng mờ từng tin", "Translucent bubbles")), ("box", t!("Khung nền mờ kiểu YouTube", "YouTube-style panel"))]);
        combo(ui, t!("Vị trí", "Position"), "position", &[("bottom-left", t!("Dưới, trái", "Bottom left")), ("bottom-right", t!("Dưới, phải", "Bottom right")), ("left", t!("Giữa, trái", "Middle left")), ("right", t!("Giữa, phải", "Middle right")), ("top-left", t!("Trên, trái", "Top left")), ("top-right", t!("Trên, phải", "Top right"))]);
        if matches!(st::text("fmt", "").as_str(), "green" | "burn") {
            combo(ui, t!("Bộ mã hoá", "Encoder"), "encoder", &[("auto", t!("Tự động (ưu tiên GPU)", "Auto (prefer GPU)")), ("av1_nvenc", "NVIDIA AV1 (RTX 40/50)".into()), ("hevc_nvenc", "NVIDIA HEVC".into()), ("av1_qsv", "Intel AV1".into()), ("hevc_qsv", "Intel HEVC".into()), ("hevc_amf", "AMD HEVC".into()), ("hevc_videotoolbox", "Mac HEVC".into()), ("libx264", t!("CPU H.264 (chậm)", "CPU H.264 (slow)")), ("libsvtav1", t!("CPU AV1 (rất chậm)", "CPU AV1 (very slow)"))]);
        }
        ui.add_space(2.0);
        for k in ["max_messages", "font_size", "box_width", "start", "end"] { self.number(ui, k, w); }
        let c = |ui: &mut Ui, k: &str, s: String| { let mut v = st::flag(k, true); if ui.checkbox(&mut v, s).changed() { st::set(k, json!(v)); } };
        c(ui, "avatars", t!("Hiện avatar", "Show avatars"));
        egui::CollapsingHeader::new(t!("Tuỳ chỉnh thêm", "More options")).show_unindented(ui, |ui| {
            for k in ["box_height", "min_gap", "anim", "max_lines", "hide_after", "frame_size", "fps", "offset"] { self.number(ui, k, w); }
            c(ui, "box_only", t!("Chỉ xuất vùng khung chat (nhẹ, nhanh)", "Export only the chat box area (fast)"));
            c(ui, "share_frames", t!("Dùng chung khung trùng (tắt nếu phần mềm dựng đọc lỗi)", "Share identical frames (untick if your editor fails)"));
        });
    }
    fn right(&mut self, ui: &mut Ui, ctx: &egui::Context) -> Option<(String, u8)> {
        let mut note = None;
        let ready = is_file(&self.chat);
        ui.horizontal(|ui| {
            ui.label(t!("Xem thử tại", "Preview at"));
            ui.add(egui::TextEdit::singleline(&mut self.at).desired_width(64.0).margin(Margin::symmetric(8, 6)));
            if ui.add_enabled(ready && self.shooting.is_none(), egui::Button::new(t!("Xem thử", "Preview"))).clicked() { note = self.start(ctx, true); }
            if self.shooting.is_some() { ui.spinner(); }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.run.is_none() && ui.add_enabled(ready, primary(t!("Xuất video", "Export video"))).clicked() { note = self.start(ctx, false); }
                if let Some(r) = &self.run { if ui.button(t!("Huỷ", "Cancel")).clicked() { r.0.ctl.set(2); } }
            });
        });
        if let Some(r) = &self.run {
            let (s, p) = r.0.now.lock().unwrap().clone();
            ui.label(RichText::new(if p < 0.0 { t!("Đang chuẩn bị…", "Preparing…") } else { format!("{s} {:.0}%", p * 100.0) }).size(12.5).color(th().acc2));
            bar(ui, p);
        } else if let Some(p) = self.out.clone() {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(t!("Mở thư mục", "Open folder")).clicked() { if let Some(d) = p.parent() { open_path(&d.to_string_lossy()); } }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(RichText::new(p.file_name().unwrap_or_default().to_string_lossy()).color(th().good)).truncate()));
                });
            });
        }
        match &self.tex {
            Some(t) => {
                let w = ui.available_width();
                let s = t.size_vec2();
                ui.add(egui::Image::new((t.id(), Vec2::new(w, w * s.y / s.x))).corner_radius(5));
                if ui.button(t!("Mở ảnh đúng cỡ", "Open full size")).clicked() {
                    if let (Some(i), Ok(o), Some(at)) = (self.pic.clone(), self.collect(), export::parse_time(&self.at)) {
                        let p = export::preview_path(&o, at);
                        match export::save_png(&i, &p) { Ok(()) => { open_path(&p.to_string_lossy()); note = Some((t!("Đã lưu ảnh xem thử: {}", "Preview saved: {}"; p.display()), 1)); } Err(e) => note = Some((e, 2)) }
                    }
                }
            }
            None => { let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ui.available_width() * 9.0 / 16.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 5, th().bg);
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, if ready { t!("Bấm Xem thử để thấy khung chat trên video", "Press Preview to see the chat on the video") } else { t!("Chọn file chat hoặc dán link YouTube để bắt đầu", "Pick a chat file or paste a YouTube link to start") }, egui::FontId::proportional(13.0), th().off); }
        }
        // đã xem thử một lần thì đổi cài đặt là ảnh tự vẽ lại, sau khi ngừng chỉnh nửa giây
        if self.tex.is_some() && ready && self.ask.is_none() {
            let k = self.key();
            if k != self.seen.0 { self.seen = (k, Some(Instant::now())); }
            else if !k.is_empty() && k != self.shown && self.shooting.is_none() && self.seen.1.is_some_and(|t| t.elapsed() > Duration::from_millis(450)) { note = self.start(ctx, true).or(note); }
            if self.seen.0 != self.shown { ctx.request_repaint_after(Duration::from_millis(120)); }
        }
        note
    }
}
pub fn bar(ui: &mut Ui, p: f64) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 3, th().btn);
    let mut f = r;
    if p >= 0.0 { f.set_width(r.width() * p as f32); } else { let x = (ui.input(|i| i.time) * 0.5).fract() as f32; f.set_width(r.width() * 0.25); f = f.translate(Vec2::new(r.width() * 0.75 * x, 0.0)); }
    ui.painter().rect_filled(f, 3, th().acc);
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
