//! Cửa sổ app.
use crate::jobs::{self, Job, State};
use crate::settings as st;
use crate::theme::{self, th};
use crate::util::*;
use crate::{cookies, link, taskbar, ytdlp};
use eframe::egui::{self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Layout, Margin, RichText, Stroke, Ui, Vec2};
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Mutex};

fn fonts(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    let dirs: Vec<String> = if cfg!(windows) { vec![format!("{}\\Fonts\\", std::env::var("WINDIR").unwrap_or("C:\\Windows".into()))] } else { ["/usr/share/fonts/truetype/liberation/", "/usr/share/fonts/truetype/dejavu/", "/System/Library/Fonts/Supplemental/"].map(String::from).to_vec() };
    let find = |n: &[&str]| n.iter().find_map(|n| dirs.iter().find_map(|d| std::fs::read(format!("{d}{n}")).ok()));
    for (key, names) in [("ui", ["segoeui.ttf", "arial.ttf", "LiberationSans-Regular.ttf", "Arial.ttf"]), ("uib", ["seguisb.ttf", "arialbd.ttf", "LiberationSans-Bold.ttf", "Arial Bold.ttf"])] {
        let bold = key == "uib";
        if bold { let p = f.families[&FontFamily::Proportional].clone(); f.families.insert(FontFamily::Name("b".into()), p); }
        if let Some(d) = find(&names) {
            f.font_data.insert(key.into(), Arc::new(FontData::from_owned(d)));
            if bold { f.families.get_mut(&FontFamily::Name("b".into())).unwrap().insert(0, key.into()); } else { f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, key.into()); }
        }
    }
    ctx.set_fonts(f);
}
fn colors(ctx: &egui::Context) {
    let t = th();
    let mut v = if t.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let r = CornerRadius::same(5);
    (v.panel_fill, v.window_fill, v.extreme_bg_color, v.faint_bg_color) = (t.bg, t.card, if t.dark { t.bg } else { t.card }, t.btn);
    v.override_text_color = Some(t.ink);
    v.selection.bg_fill = t.soft;
    v.selection.stroke = Stroke::new(1.0, t.acc2);
    v.hyperlink_color = t.acc2;
    v.window_stroke = Stroke::new(1.0, t.line2);
    for (w, bg, line) in [(&mut v.widgets.noninteractive, t.card, t.line), (&mut v.widgets.inactive, t.btn, t.line2), (&mut v.widgets.hovered, t.hover, t.acc2), (&mut v.widgets.active, t.hover, t.acc), (&mut v.widgets.open, t.btn, t.acc)] {
        (w.bg_fill, w.weak_bg_fill, w.bg_stroke, w.fg_stroke, w.corner_radius, w.expansion) = (bg, bg, Stroke::new(1.0, line), Stroke::new(1.0, t.ink), r, 0.0);
    }
    ctx.set_theme(if t.dark { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 7.0);
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.icon_width = 18.0;
        s.spacing.scroll = egui::style::ScrollStyle::solid();
        for (k, z) in [(egui::TextStyle::Body, 14.5), (egui::TextStyle::Button, 14.5), (egui::TextStyle::Small, 12.5), (egui::TextStyle::Heading, 19.0)] { s.text_styles.insert(k, egui::FontId::proportional(z)); }
        s.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::monospace(12.5));
    });
}
fn b(s: impl Into<String>) -> RichText { RichText::new(s).family(FontFamily::Name("b".into())) }
fn small(s: impl Into<String>) -> RichText { RichText::new(s).size(12.5).color(th().dim) }
fn primary(s: impl Into<String>) -> egui::Button<'static> { egui::Button::new(b(s).color(Color32::WHITE)).fill(th().acc).stroke(Stroke::NONE) }
fn card<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new().fill(th().card).stroke(Stroke::new(1.0, th().line)).corner_radius(8).inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| { ui.set_width(ui.available_width()); f(ui) }).inner
}

#[derive(PartialEq, Clone, Copy)]
enum Tab { Subs, Video }
enum Msg { Verdict(Result<String, String>), Yt(Option<String>), Link(String), Dir(&'static str, PathBuf), Cookies(Result<usize, String>) }
struct App { tab: Tab, subs: String, urls: String, note: (String, u8), busy: bool, yt: String, tx: mpsc::Sender<Msg>, rx: mpsc::Receiver<Msg>, log_open: bool, front: u8, ask_close: bool, really: bool, edits: std::collections::HashMap<&'static str, String> }
static FRAME: AtomicU8 = AtomicU8::new(0);

pub fn run(url: Option<String>) {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon.png")).ok();
    #[cfg(windows)]
    unsafe { let id: Vec<u16> = "ChatOverlay.YouTubeLiveChat".encode_utf16().chain([0]).collect(); windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(id.as_ptr()); }
    let mut vb = egui::ViewportBuilder::default().with_title("ChatOverlay").with_inner_size([980.0, 760.0]).with_min_inner_size([760.0, 560.0]);
    if let Some(i) = icon { vb = vb.with_icon(Arc::new(i)); }
    let o = eframe::NativeOptions { viewport: vb, centered: true, ..Default::default() };
    let r = eframe::run_native("ChatOverlay", o, Box::new(move |cc| Ok(Box::new(App::new(cc, url)))));
    if let Err(e) = r { let _ = std::fs::write(data_dir().join("loi-mo-app.txt"), format!("{e}")); std::process::exit(1); }
}
impl App {
    fn new(cc: &eframe::CreationContext, url: Option<String>) -> App {
        fonts(&cc.egui_ctx);
        theme::set(st::text("theme", "") == "light" || st::text("theme", "").is_empty() && cc.egui_ctx.system_theme() == Some(egui::Theme::Light));
        colors(&cc.egui_ctx);
        let (tx, rx) = mpsc::channel();
        let c = cc.egui_ctx.clone();
        jobs::start(move || c.request_repaint());
        let (t, c) = (Mutex::new(tx.clone()), cc.egui_ctx.clone());
        // việc chậm làm ở luồng phụ, để cửa sổ hiện ra ngay
        std::thread::spawn(move || {
            cookies::sweep();
            link::register();
            let (t1, c1) = (t.lock().unwrap().clone(), c.clone());
            link::listen(move |u| { let _ = t1.send(Msg::Link(u)); c1.request_repaint(); });
            let _ = t.lock().unwrap().send(Msg::Yt(ytdlp::version()));
            c.request_repaint();
        });
        let mut a = App { tab: if st::text("tab", "subs") == "video" { Tab::Video } else { Tab::Subs }, subs: String::new(), urls: String::new(), note: Default::default(), busy: false, yt: String::new(), tx, rx, log_open: st::flag("log_open", false), front: 0, ask_close: false, really: false, edits: Default::default() };
        if let Some(u) = url { a.take_link(u); }
        a
    }
    fn take_link(&mut self, u: String) {
        self.tab = Tab::Video;
        if !video_ids(&self.urls).iter().any(|v| video_id(&u).as_ref() == Some(v)) { if !self.urls.is_empty() && !self.urls.ends_with('\n') { self.urls.push('\n'); } self.urls.push_str(&u); }
        self.note = (t!("Đã nhận link từ trang lịch. Bấm Thêm vào hàng đợi để tải.", "Got a link from the schedule page. Press Add to queue to download."), 1);
        self.front = 3;
    }
    fn say(&mut self, s: String, kind: u8) { self.note = (s, kind); }
    fn bg(&self, ctx: &egui::Context, f: impl FnOnce() -> Msg + Send + 'static) { let (t, c) = (self.tx.clone(), ctx.clone()); std::thread::spawn(move || { let _ = t.send(f()); c.request_repaint(); }); }

    fn folder(&mut self, ui: &mut Ui, label: String, key: &'static str) {
        ui.horizontal(|ui| {
            ui.label(label);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t!("Chọn…", "Browse…")).clicked() {
                    let d = st::dir(key);
                    self.bg(ui.ctx(), move || Msg::Dir(key, rfd::FileDialog::new().set_directory(d).pick_folder().unwrap_or_default()));
                }
                let e = self.edits.entry(key).or_insert_with(|| st::text(key, ""));
                let hint = downloads().to_string_lossy().into_owned();
                if ui.add(egui::TextEdit::singleline(e).hint_text(hint).desired_width(ui.available_width()).margin(Margin::symmetric(8, 6))).lost_focus() { st::set(key, json!(e.trim())); }
            });
        });
    }
    fn pick(ui: &mut Ui, id: &str, key: &str, def: &str, l: &[(&str, String)], w: f32) {
        let cur = st::text(key, def);
        let name = l.iter().find(|x| x.0 == cur).or(l.first()).map(|x| x.1.clone()).unwrap_or_default();
        egui::ComboBox::from_id_salt(id).selected_text(name).width(w).show_ui(ui, |ui| for (c, n) in l { if ui.selectable_label(*c == cur, n).clicked() { st::set(key, json!(c)); } });
    }
    fn links(text: &mut String, ui: &mut Ui, hint: String) -> usize {
        ui.add(egui::TextEdit::multiline(text).hint_text(hint).desired_rows(4).desired_width(f32::INFINITY).margin(Margin::symmetric(8, 8)));
        video_ids(text).len()
    }
    fn add(&mut self, kind: &str, dir: &'static str) {
        self.edits.get(dir).map(|e| st::set(dir, json!(e.trim())));
        let text = if kind == "subs" { &mut self.subs } else { &mut self.urls };
        let ids = video_ids(text);
        let d = st::dir(dir);
        let (h, lang) = (st::text("maxh", "0").parse().unwrap_or(0), if kind == "subs" { match st::text("sub_lang", "vi").as_str() { "goc" => String::new(), l => l.into() } } else { String::new() });
        let del = st::flag("video_del_src", false);
        let n = jobs::add(ids.iter().map(|v| Job::new(v, kind, d.clone(), h, &lang, del)).collect());
        text.clear();
        let old = ids.len() - n;
        self.say(if old == 0 { t!("Đã thêm {n} video vào hàng đợi.", "Added {n} videos to the queue.") } else { t!("Đã thêm {n} video, {old} video đã có sẵn trong hàng đợi.", "Added {n} videos, {old} were already in the queue.") }, 1);
    }
    fn subs_tab(&mut self, ui: &mut Ui) {
        ui.label(small(t!("Dán link các video, mỗi dòng một link, của nhiều kênh cũng được. App hỏi YouTube Studio của mọi tài khoản đang đăng nhập trong Chrome trước, nên có cả phụ đề tự động chưa hiện ở trang xem, rồi mới tới trang xem.", "Paste video links, one per line, from any of your channels. The app first asks YouTube Studio for every account signed in to Chrome, so it finds automatic captions the watch page doesn't show yet, then the watch page.")));
        let n = Self::links(&mut self.subs, ui, "https://www.youtube.com/watch?v=…\nhttps://studio.youtube.com/video/…".into());
        self.folder(ui, t!("Lưu phụ đề vào", "Save captions to"), "sub_dir");
        ui.horizontal(|ui| {
            ui.label(t!("Ngôn ngữ phụ đề", "Caption language"));
            Self::pick(ui, "sl", "sub_lang", "vi", &[("vi", t!("Tiếng Việt", "Vietnamese")), ("en", t!("Tiếng Anh", "English")), ("ru", t!("Tiếng Nga", "Russian")), ("goc", t!("Ngôn ngữ gốc của video", "The video's own language"))], 210.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let s = if n == 0 { t!("Lấy phụ đề", "Get captions") } else { t!("Lấy phụ đề {n} video", "Get captions of {n} videos") };
                if ui.add_enabled(n > 0, primary(s)).clicked() { self.add("subs", "sub_dir"); }
                if ui.add_enabled(!self.busy, egui::Button::new(t!("Kiểm tra tài khoản", "Check accounts"))).on_hover_text(t!("Xem app có nối được tiện ích trình duyệt không", "See whether the app can reach the browser extension")).clicked() {
                    self.busy = true;
                    self.bg(ui.ctx(), || { crate::studio::forget(); Msg::Cookies(crate::studio::accounts()) });
                }
            });
        });
    }
    fn video_tab(&mut self, ui: &mut Ui) {
        ui.label(small(t!("Dán link các video, mỗi dòng một link. App chọn bản nét nhất: Premium hoặc VP9 thì đổi sang H.264 (_final.mp4) cho DaVinci, AV1 và H.264 giữ nguyên.", "Paste video links, one per line. The sharpest version is picked: Premium or VP9 is converted to H.264 (_final.mp4) for DaVinci, AV1 and H.264 are kept as is.")));
        let n = Self::links(&mut self.urls, ui, "https://www.youtube.com/watch?v=…".into());
        self.folder(ui, t!("Lưu video vào", "Save videos to"), "video_dir");
        ui.horizontal_wrapped(|ui| {
            ui.label(t!("Tải gì", "Download"));
            Self::pick(ui, "vk", "vkind", "both", &[("both", t!("Hình + tiếng (ghép lại)", "Video + audio (merged)")), ("video", t!("Chỉ hình", "Video only")), ("audio", t!("Chỉ tiếng (m4a gốc)", "Audio only (original m4a)")), ("all", t!("Hình + tiếng + chat", "Video + audio + chat")), ("all_sep", t!("Hình riêng + tiếng riêng + chat", "Separate video + audio + chat"))], 230.0);
            ui.label(t!("Độ phân giải tối đa", "Max resolution"));
            Self::pick(ui, "mh", "maxh", "0", &[("0", t!("Cao nhất", "Highest")), ("2160", "2160p (4K)".into()), ("1440", "1440p (2K)".into()), ("1080", "1080p".into()), ("720", "720p".into()), ("480", "480p".into())], 120.0);
        });
        ui.horizontal(|ui| {
            let mut d = st::flag("video_del_src", false);
            if ui.checkbox(&mut d, t!("Xoá file gốc sau khi đổi sang H.264", "Delete the source after converting to H.264")).changed() { st::set("video_del_src", json!(d)); }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let s = if n == 0 { t!("Thêm vào hàng đợi", "Add to queue") } else { t!("Thêm {n} video vào hàng đợi", "Add {n} videos to the queue") };
                if ui.add_enabled(n > 0, primary(s)).clicked() { let k = st::text("vkind", "both"); self.add(&k, "video_dir"); }
                if ui.add_enabled(n == 1 && !self.busy, egui::Button::new(t!("Kiểm tra định dạng", "Check formats"))).on_disabled_hover_text(t!("Dán đúng một link để kiểm tra", "Paste exactly one link to check")).clicked() {
                    self.busy = true;
                    self.log_open = true;
                    self.say(t!("Đang đọc danh sách định dạng…", "Reading the format list…"), 0);
                    let (id, h, k) = (video_ids(&self.urls).remove(0), st::text("maxh", "0").parse().unwrap_or(0), st::text("vkind", "both"));
                    self.bg(ui.ctx(), move || Msg::Verdict(jobs::check(&format!("https://www.youtube.com/watch?v={id}"), h, match k.as_str() { "video" | "all_sep" => "video", "audio" => "audio", _ => "both" })));
                }
            });
        });
    }
    fn queue(&mut self, ui: &mut Ui) {
        let l = jobs::list();
        let c = |s: State| l.iter().filter(|j| j.state == s).count();
        let (run, wait, bad, done) = (c(State::Run), c(State::Wait), c(State::Failed), c(State::Done));
        ui.horizontal(|ui| {
            ui.label(b(t!("Hàng đợi", "Queue")).size(17.0));
            let mut s = vec![];
            if run > 0 { s.push(t!("{run} đang chạy", "{run} running")); }
            if wait > 0 { s.push(t!("{wait} đang chờ", "{wait} waiting")); }
            if done > 0 { s.push(t!("{done} xong", "{done} done")); }
            if bad > 0 { s.push(t!("{bad} lỗi", "{bad} failed")); }
            let v: f64 = l.iter().map(|j| j.speed).sum();
            if v > 0.0 { s.push(speed(v)); }
            ui.label(small(s.join(" · ")));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut n = jobs::limit();
                egui::ComboBox::from_id_salt("n").selected_text(n.to_string()).width(48.0).show_ui(ui, |ui| for k in 1..=6 { if ui.selectable_value(&mut n, k, k.to_string()).clicked() { st::set("jobs_max", json!(k)); } });
                ui.label(small(t!("Chạy cùng lúc", "At the same time")));
                if jobs::hold() && wait > 0 { if ui.add(primary(t!("Chạy tiếp", "Continue"))).clicked() { jobs::set_hold(false); } }
                else if wait > 0 && ui.button(t!("Tạm dừng nhận việc mới", "Hold the waiting ones")).clicked() { jobs::set_hold(true); }
                if bad > 0 && ui.button(t!("Thử lại các mục lỗi", "Retry failed")).clicked() { jobs::retry_failed(); }
                if done > 0 && ui.button(t!("Dọn mục đã xong", "Clear done")).clicked() { jobs::clear_done(); }
            });
        });
        if jobs::hold() && wait > 0 { ui.label(RichText::new(t!("Hàng đợi đang dừng. Bấm Chạy tiếp để làm {wait} việc đang chờ.", "The queue is on hold. Press Continue to run the {wait} waiting items.")).color(th().warn)); }
        if l.is_empty() { ui.add_space(24.0); ui.vertical_centered(|ui| ui.label(small(t!("Chưa có gì trong hàng đợi. Dán link ở trên để bắt đầu.", "The queue is empty. Paste links above to start.")))); return; }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| for j in &l { self.row(ui, j); });
    }
    fn row(&mut self, ui: &mut Ui, j: &Job) {
        let t = th();
        card(ui, |ui| {
            ui.horizontal(|ui| {
                let right = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("✕").on_hover_text(if j.state == State::Done { t!("Bỏ khỏi danh sách (giữ tệp)", "Remove from the list (files stay)") } else { t!("Huỷ và xoá phần tải dở", "Cancel and delete the partial download") }).clicked() { jobs::remove(j.id); }
                    match j.state {
                        State::Run | State::Wait => if ui.button(t!("Tạm dừng", "Pause")).clicked() { jobs::pause(j.id); },
                        State::Paused => if ui.button(t!("Tiếp tục", "Resume")).clicked() { jobs::resume(j.id); },
                        State::Failed => if ui.button(t!("Thử lại", "Retry")).clicked() { jobs::resume(j.id); },
                        State::Done => if let Some(f) = j.files.first() { if ui.button(t!("Mở thư mục", "Open folder")).clicked() { if let Some(d) = std::path::Path::new(f).parent() { open_path(&d.to_string_lossy()); } } },
                    }
                    ui.available_width()
                }).inner;
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| { ui.set_max_width(right.max(80.0)); ui.add(egui::Label::new(b(j.name())).truncate()); });
            });
            let kind = match j.kind.as_str() { "subs" => t!("Phụ đề", "Captions"), "video" => t!("Chỉ hình", "Video only"), "audio" => t!("Chỉ tiếng", "Audio only"), "all" | "all_sep" => t!("Video + chat", "Video + chat"), _ => "Video".into() };
            let who = if j.auto { t!(" · Tracker giao", " · from Tracker") } else { String::new() };
            let (s, c) = match j.state {
                State::Wait => (t!("Đang chờ", "Waiting"), t.dim),
                State::Run => (format!("{}{}{}", j.phase, if j.pct >= 0.0 { format!(" {:.0}%", j.pct * 100.0) } else { "…".into() }, if j.speed > 0.0 { format!(" · {}", speed(j.speed)) } else { String::new() }), t.acc2),
                State::Paused => (t!("Đã tạm dừng", "Paused"), t.warn),
                State::Done => (if j.msg.is_empty() { t!("Xong", "Done") } else { j.msg.clone() }, if j.msg.is_empty() { t.good } else { t.warn }),
                State::Failed => (j.msg.clone(), t.bad),
            };
            ui.horizontal_wrapped(|ui| { ui.label(small(format!("{kind}{who}{} ·", if j.total > 0.0 { format!(" · {}", size(j.total)) } else { String::new() }))); ui.label(RichText::new(s).size(12.5).color(c)); });
            if j.state == State::Run {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 3, t.btn);
                let mut f = r;
                if j.pct >= 0.0 { f.set_width(r.width() * j.pct as f32); } else { let x = (ui.input(|i| i.time) * 0.5).fract() as f32; f.set_width(r.width() * 0.25); f = f.translate(Vec2::new(r.width() * 0.75 * x, 0.0)); }
                ui.painter().rect_filled(f, 3, t.acc);
            }
        });
    }
}
impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] { th().bg.to_normalized_gamma_f32() }
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        taskbar::start(frame);
        taskbar::beat();
        // Windows chỉ hiện cửa sổ sau khung hình đầu, nên khung đầu phải nhẹ
        if FRAME.load(Relaxed) < 2 { FRAME.fetch_add(1, Relaxed); if std::env::var_os("CHAT_OVERLAY_TEST_START").is_some() && FRAME.load(Relaxed) == 2 { println!("frame"); } }
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Verdict(r) => { self.busy = false; match r { Ok(s) => self.say(s, 1), Err(e) => self.say(e, 2) } }
                Msg::Yt(v) => self.yt = v.unwrap_or_default(),
                Msg::Link(u) => self.take_link(u),
                Msg::Dir(k, p) => if !p.as_os_str().is_empty() { let s = p.to_string_lossy().into_owned(); self.edits.insert(k, s.clone()); st::set(k, json!(s)); },
                Msg::Cookies(r) => { self.busy = false; match r { Ok(n) => { self.log_open = true; self.say(t!("Vào được Studio của {n} kênh, xem tên ở Nhật ký.", "Studio is available for {n} channels, see the names in the Log."), 1) } Err(e) => self.say(e, 2) } }
            }
        }
        if self.front > 0 {
            self.front -= 1;
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.front == 0 { egui::WindowLevel::Normal } else { egui::WindowLevel::AlwaysOnTop }));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
        let (run, p) = jobs::overall();
        taskbar::set(if run > 0 { taskbar::State::Run } else { taskbar::State::Off }, p);
        if run > 0 { ctx.request_repaint_after(std::time::Duration::from_millis(200)); } else { ctx.request_repaint_after(std::time::Duration::from_secs(1)); }
        if ctx.input(|i| i.viewport().close_requested()) && run > 0 && !self.really { ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose); self.ask_close = true; }
        if self.ask_close {
            egui::Modal::new("close".into()).show(ctx, |ui| {
                ui.set_width(380.0);
                ui.label(b(t!("Còn {run} việc đang chạy", "{run} items are still running")).size(16.0));
                ui.label(t!("Đóng app thì các việc này dừng, phần đã tải được giữ lại để lần sau tải tiếp.", "Closing stops them. What was downloaded is kept and continues next time."));
                ui.horizontal(|ui| {
                    if ui.add(primary(t!("Đóng app", "Close the app"))).clicked() { self.really = true; ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                    if ui.button(t!("Ở lại", "Stay")).clicked() { self.ask_close = false; }
                });
            });
        }
        egui::TopBottomPanel::top("top").frame(egui::Frame::new().fill(th().bg).inner_margin(Margin { left: 16, right: 16, top: 12, bottom: 6 })).show(ctx, |ui| ui.horizontal(|ui| {
            for (k, s, code) in [(Tab::Subs, t!("Phụ đề", "Captions"), "subs"), (Tab::Video, t!("Tải video", "Download video"), "video")] {
                let on = self.tab == k;
                if ui.add(egui::Button::new(b(s).size(15.5).color(if on { th().ink } else { th().dim })).fill(if on { th().soft } else { Color32::TRANSPARENT }).stroke(Stroke::NONE)).clicked() { self.tab = k; st::set("tab", json!(code)); }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut l = lang();
                egui::ComboBox::from_id_salt("lang").selected_text(if vi() { "Tiếng Việt" } else { "English" }).width(100.0).show_ui(ui, |ui| { ui.selectable_value(&mut l, "vi", "Tiếng Việt"); ui.selectable_value(&mut l, "en", "English"); });
                if l != lang() { set_lang(l); st::set("lang", json!(l)); }
                if ui.button(if th().dark { "☀" } else { "🌙" }).on_hover_text(t!("Đổi nền sáng, tối", "Light or dark")).clicked() { let l = th().dark; theme::set(l); st::set("theme", json!(if l { "light" } else { "dark" })); colors(ctx); }
                ui.label(small(format!("ChatOverlay {VERSION}{}", if self.yt.is_empty() { String::new() } else { format!(" · yt-dlp {}", self.yt) })));
            });
        }));
        egui::TopBottomPanel::bottom("log").frame(egui::Frame::new().fill(th().bg).inner_margin(Margin::symmetric(16, 8))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button(if self.log_open { t!("Ẩn nhật ký", "Hide log") } else { t!("Nhật ký", "Log") }).clicked() { self.log_open = !self.log_open; st::set("log_open", json!(self.log_open)); }
                if self.log_open && ui.button(t!("Chép nhật ký", "Copy log")).clicked() { ctx.copy_text(log_lines().join("\n")); }
                let c = match self.note.1 { 1 => th().good, 2 => th().bad, _ => th().dim };
                ui.add(egui::Label::new(RichText::new(&self.note.0).color(c)).truncate()).on_hover_text(&self.note.0);
            });
            if self.log_open {
                let l = log_lines();
                egui::ScrollArea::vertical().max_height(170.0).stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| ui.add(egui::Label::new(RichText::new(l.join("\n")).monospace()).selectable(true)));
            }
        });
        egui::CentralPanel::default().frame(egui::Frame::new().fill(th().bg).inner_margin(Margin::symmetric(16, 6))).show(ctx, |ui| {
            card(ui, |ui| match self.tab { Tab::Subs => self.subs_tab(ui), Tab::Video => self.video_tab(ui) });
            ui.add_space(6.0);
            self.queue(ui);
        });
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { jobs::close(); link::close(); }
}
