//! Cửa sổ app.
use crate::jobs::{self, Job, State};
use crate::settings as st;
use crate::theme::{self, th};
use crate::util::*;
use crate::chat_tab::{bar, field, hint, row, ChatTab};
use crate::{cookies, link, taskbar, update, ytdlp};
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
    // Nhật ký và chữ đều bề rộng: phông sẵn của egui thiếu chữ có dấu tiếng Việt
    if let Some(d) = find(&["consola.ttf", "LiberationMono-Regular.ttf", "Courier New.ttf"]) { f.font_data.insert("mono".into(), Arc::new(FontData::from_owned(d))); f.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "mono".into()); }
    // tên kênh có ký hiệu lạ
    if let Some(d) = find(&["seguisym.ttf", "DejaVuSans.ttf"]) { f.font_data.insert("sym".into(), Arc::new(FontData::from_owned(d))); }
    // dấu ： ⧸ ？… mà yt-dlp dùng trong tên tệp; phông của Windows không có (tách từ DejaVu Sans)
    f.font_data.insert("dau".into(), Arc::new(FontData::from_static(include_bytes!("dau.ttf"))));
    for l in f.families.values_mut() { for k in ["ui", "sym", "dau"] { if f.font_data.contains_key(k) && !l.iter().any(|x| x == k) { l.push(k.into()); } } }
    ctx.set_fonts(f);
}
fn colors(ctx: &egui::Context) {
    let t = th();
    let mut v = if t.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let r = CornerRadius::same(5);
    (v.panel_fill, v.window_fill, v.extreme_bg_color, v.faint_bg_color) = (t.bg, t.card, if t.dark { t.bg } else { t.card }, t.btn);
    v.override_text_color = Some(t.ink);
    v.selection.bg_fill = t.soft;
    v.selection.stroke = Stroke::new(1.0_f32, t.acc2);
    v.hyperlink_color = t.acc2;
    v.window_stroke = Stroke::new(1.0_f32, t.line2);
    for (w, bg, line) in [(&mut v.widgets.noninteractive, t.card, t.line), (&mut v.widgets.inactive, t.btn, t.line2), (&mut v.widgets.hovered, t.hover, t.acc2), (&mut v.widgets.active, t.hover, t.acc), (&mut v.widgets.open, t.btn, t.acc)] {
        (w.bg_fill, w.weak_bg_fill, w.bg_stroke, w.fg_stroke, w.corner_radius, w.expansion) = (bg, bg, Stroke::new(1.0_f32, line), Stroke::new(1.0_f32, t.ink), r, 0.0);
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
pub fn b(s: impl Into<String>) -> RichText { RichText::new(s).family(FontFamily::Name("b".into())) }
pub fn small(s: impl Into<String>) -> RichText { RichText::new(s).size(12.5).color(th().dim) }
pub fn primary(s: impl Into<String>) -> egui::Button<'static> { egui::Button::new(b(s).color(Color32::WHITE)).fill(th().acc).stroke(Stroke::NONE) }
pub fn modal(ctx: &egui::Context) -> egui::Frame { egui::Frame::popup(&ctx.style()).inner_margin(18) }
pub fn card<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new().fill(th().card).stroke(Stroke::new(1.0_f32, th().line)).corner_radius(8).inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| { ui.set_width(ui.available_width()); f(ui) }).inner
}

pub fn pick(ui: &mut Ui, id: &str, key: &str, def: &str, l: &[(&str, String)], w: f32) {
    let cur = st::text(key, def);
    let name = l.iter().find(|x| x.0 == cur).or(l.first()).map(|x| x.1.clone()).unwrap_or_default();
    egui::ComboBox::from_id_salt(id).selected_text(name).width(w).height(420.0).show_ui(ui, |ui| for (c, n) in l { if ui.selectable_label(*c == cur, n).clicked() { st::set(key, json!(c)); } });
}

/// các kênh đã chọn mà vẫn còn trong danh sách; trống là mọi kênh
fn chosen() -> Vec<String> {
    let k = crate::studio::known();
    st::get("sub_channels").as_array().into_iter().flatten().filter_map(|x| x.as_str()).filter(|x| k.iter().any(|y| y.0 == *x)).map(String::from).collect()
}
/// Ô chọn kênh: tất cả, một kênh hay vài kênh.
fn channels(ui: &mut Ui) {
    let (l, mut c) = (crate::studio::known(), chosen());
    let n = l.len();
    let text = match c.len() { 0 if n == 0 => t!("Tất cả kênh", "All channels"), 0 => t!("Tất cả {n} kênh", "All {n} channels"), 1 => l.iter().find(|x| x.0 == c[0]).map(|x| x.1.clone()).unwrap_or_default(), m => t!("{m} kênh đã chọn", "{m} channels chosen") };
    egui::ComboBox::from_id_salt("ch").selected_text(text).width(330.0).height(420.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
        let mut all = c.is_empty();
        if ui.checkbox(&mut all, t!("Tất cả kênh", "All channels")).clicked() { c.clear(); st::set("sub_channels", json!([])); }
        ui.separator();
        for (k, name) in &l {
            let mut on = c.contains(k);
            if ui.checkbox(&mut on, name).changed() { if on { c.push(k.clone()) } else { c.retain(|x| x != k) } st::set("sub_channels", json!(c)); }
        }
    });
}

#[derive(PartialEq, Clone, Copy)]
enum Tab { Chat, Subs, Video, Set }
pub enum Msg { Verdict(Result<String, String>), Yt(Option<String>), Link(String), Dir(&'static str, PathBuf), Cookies(Result<usize, String>), File(u8, Option<PathBuf>), App(Result<update::Rel, String>, bool), AppDone(Result<(), String>), YtNew(Result<String, String>, bool), YtDone(Result<String, String>) }
/// gửi kết quả của việc chạy nền về cửa sổ
pub struct Bus { tx: mpsc::Sender<Msg>, ctx: egui::Context }
impl Bus { pub fn send(&self, f: impl FnOnce() -> Msg + Send + 'static) { let (t, c) = (self.tx.clone(), self.ctx.clone()); std::thread::spawn(move || { let _ = t.send(f()); c.request_repaint(); }); } }
struct App { tab: Tab, chat: ChatTab, bus: Bus, rel: Option<update::Rel>, yt_new: String, upd: Option<Arc<Mutex<f64>>>, subs: String, urls: String, note: (String, u8), busy: bool, /// đã tự đọc danh sách kênh trong lần mở này
    asked: bool, yt: String, rx: mpsc::Receiver<Msg>, log_open: bool, front: u8, ask_close: bool, really: bool, edits: std::collections::HashMap<&'static str, String> }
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
            let send = |m| { let _ = t.lock().unwrap().send(m); c.request_repaint(); };
            send(Msg::Yt(ytdlp::version()));
            update::sweep();
            let due = |k: &str, h: f64| now() as f64 - st::get(k).as_f64().unwrap_or(0.0) > h * 3600.0;
            if due("app_checked", 20.0) { send(Msg::App(update::latest(), false)); }
            if due("ytdlp_checked", 168.0) { send(Msg::YtNew(update::ytdlp_latest(), false)); }
        });
        let mut a = App { tab: match st::text("tab", "chat").as_str() { "video" => Tab::Video, "subs" => Tab::Subs, _ => Tab::Chat }, chat: ChatTab::new(), bus: Bus { tx: tx.clone(), ctx: cc.egui_ctx.clone() }, rel: None, yt_new: String::new(), upd: None, subs: String::new(), urls: String::new(), note: Default::default(), busy: false, asked: false, yt: String::new(), rx, log_open: st::flag("log_open", false), front: 0, ask_close: false, really: false, edits: Default::default() };
        if let Some(u) = url { a.take_link(u); }
        a
    }
    fn take_link(&mut self, u: String) {
        self.tab = Tab::Video;
        if !video_ids(&self.urls).iter().any(|v| video_id(&u).as_ref() == Some(v)) { if !self.urls.is_empty() && !self.urls.ends_with('\n') { self.urls.push('\n'); } self.urls.push_str(&u); }
        self.note = (t!("Đã nhận link. Bấm Thêm vào hàng đợi để tải.", "Got a link. Press Add to queue to download."), 1);
        self.front = 3;
    }
    fn say(&mut self, s: String, kind: u8) { self.note = (s, kind); }

    fn folder(&mut self, ui: &mut Ui, label: String, key: &'static str) {
        row(ui, label, |ui| {
            if ui.button(t!("Chọn…", "Browse…")).clicked() {
                let d = if key == "work_dir" { st::work() } else { st::dir(key) };
                self.bus.send(move || Msg::Dir(key, rfd::FileDialog::new().set_directory(d).pick_folder().unwrap_or_default()));
            }
            let e = self.edits.entry(key).or_insert_with(|| st::text(key, ""));
            let h = if key == "work_dir" { st::work() } else { downloads() }.to_string_lossy().into_owned();
            if field(ui, e, RichText::new(h).color(th().dim)).lost_focus() { st::set(key, json!(e.trim())); }
        });
    }
    fn links(text: &mut String, ui: &mut Ui, h: &str) -> usize {
        ui.add(egui::TextEdit::multiline(text).hint_text(hint(h)).desired_rows(4).desired_width(f32::INFINITY).margin(Margin::symmetric(8, 8)));
        video_ids(text).len()
    }
    fn add(&mut self, kind: &str, dir: &'static str) {
        self.edits.get(dir).map(|e| st::set(dir, json!(e.trim())));
        let text = if kind == "subs" { &mut self.subs } else { &mut self.urls };
        let ids = video_ids(text);
        let d = st::dir(dir);
        let (h, lang) = (0, if kind == "subs" { match st::text("sub_lang", "vi").as_str() { "goc" => String::new(), l => l.into() } } else { String::new() });
        let del = st::flag("video_del_src", false);
        let ch = if kind == "subs" { chosen() } else { vec![] };
        let n = jobs::add(ids.iter().map(|v| { let mut j = Job::new(v, kind, d.clone(), h, &lang, del); j.chans = ch.clone(); j }).collect());
        text.clear();
        let old = ids.len() - n;
        self.say(if old == 0 { t!("Đã thêm {n} video vào hàng đợi.", "Added {n} videos to the queue.") } else { t!("Đã thêm {n} video, {old} video đã có sẵn trong hàng đợi.", "Added {n} videos, {old} were already in the queue.") }, 1);
    }
    fn read_channels(&mut self) {
        self.busy = true;
        self.asked = true;
        self.say(t!("Đang đọc danh sách kênh…", "Reading the channel list…"), 0);
        self.bus.send(|| { crate::studio::forget(); Msg::Cookies(crate::studio::accounts()) });
    }
    fn subs_tab(&mut self, ui: &mut Ui) {
        // lần đầu mở tab này: tự đọc danh sách kênh để chọn được ngay
        if !self.asked && !self.busy && crate::studio::known().is_empty() { self.read_channels(); }
        ui.label(small(t!("Dán link các video, mỗi dòng một link. App hỏi YouTube Studio của kênh bạn chọn trước, nên có cả phụ đề tự động chưa hiện ở trang xem, rồi mới tới trang xem.", "Paste video links, one per line. The app first asks YouTube Studio for the channels you choose, so it finds automatic captions the watch page doesn't show yet, then the watch page.")));
        ui.horizontal(|ui| {
            ui.label(t!("Lấy từ kênh", "From channel"));
            channels(ui);
            if ui.add_enabled(!self.busy, egui::Button::new(t!("Cập nhật kênh", "Update channels"))).on_hover_text(t!("Đọc lại danh sách kênh từ các tài khoản đang đăng nhập trong Chrome", "Read the channel list again from the accounts signed in to Chrome")).clicked() { self.read_channels(); }
            if self.busy { ui.spinner(); }
        });
        let n = Self::links(&mut self.subs, ui, "https://www.youtube.com/watch?v=…\nhttps://studio.youtube.com/video/…");
        self.folder(ui, t!("Lưu phụ đề vào", "Save captions to"), "sub_dir");
        ui.horizontal(|ui| {
            ui.label(t!("Ngôn ngữ phụ đề", "Caption language"));
            pick(ui, "sl", "sub_lang", "vi", &[("vi", t!("Tiếng Việt", "Vietnamese")), ("en", t!("Tiếng Anh", "English")), ("ru", t!("Tiếng Nga", "Russian")), ("goc", t!("Ngôn ngữ gốc của video", "The video's own language"))], 210.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let s = if n == 0 { t!("Lấy phụ đề", "Get captions") } else { t!("Lấy phụ đề {n} video", "Get captions of {n} videos") };
                if ui.add_enabled(n > 0, primary(s)).clicked() { self.add("subs", "sub_dir"); }
            });
        });
    }
    fn video_tab(&mut self, ui: &mut Ui) {
        ui.label(small(t!("Dán link các video, mỗi dòng một link. App chọn bản nét nhất: Premium hoặc VP9 thì đổi sang H.264 (_final.mp4) cho DaVinci, AV1 và H.264 giữ nguyên.", "Paste video links, one per line. The sharpest version is picked: Premium or VP9 is converted to H.264 (_final.mp4) for DaVinci, AV1 and H.264 are kept as is.")));
        let n = Self::links(&mut self.urls, ui, "https://www.youtube.com/watch?v=…");
        self.folder(ui, t!("Lưu video vào", "Save videos to"), "video_dir");
        ui.horizontal_wrapped(|ui| {
            ui.label(t!("Tải gì", "Download"));
            pick(ui, "vk", "vkind", "both", &[("both", t!("Hình + tiếng (ghép lại)", "Video + audio (merged)")), ("video", t!("Chỉ hình", "Video only")), ("audio", t!("Chỉ tiếng (m4a gốc)", "Audio only (original m4a)")), ("all", t!("Hình + tiếng + chat", "Video + audio + chat")), ("all_sep", t!("Hình riêng + tiếng riêng + chat", "Separate video + audio + chat"))], 230.0);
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
                    let (id, h, k) = (video_ids(&self.urls).remove(0), 0, st::text("vkind", "both"));
                    self.bus.send(move || Msg::Verdict(jobs::check(&format!("https://www.youtube.com/watch?v={id}"), h, match k.as_str() { "video" | "all_sep" => "video", "audio" => "audio", _ => "both" })));
                }
            });
        });
    }
    fn settings(&mut self, ui: &mut Ui) {
        self.folder(ui, t!("Thư mục làm việc", "Work folder"), "work_dir");
        self.folder(ui, t!("Lưu chat tải về vào", "Save chats to"), "download_dir");
        ui.label(small(t!("Thư mục làm việc chứa ảnh avatar, emoji đã tải và file tạm.", "The work folder holds downloaded avatars, emoji and temp files.")));
        ui.separator();
        let idle = self.upd.is_none() && !self.busy;
        let free = jobs::overall().0 == 0 && self.chat.running().is_none();
        row(ui, "ChatOverlay".into(), |ui| {
            if let Some(r) = self.rel.clone() {
                if ui.add_enabled(idle && (free || !r.can_install()), primary(if r.can_install() { t!("Cập nhật lên {} rồi mở lại", "Update to {} and restart"; r.tag) } else { t!("Mở trang tải {}", "Open the page for {}"; r.tag) })).on_disabled_hover_text(t!("Đợi các việc đang chạy xong đã", "Wait for the running items to finish")).clicked() {
                    if r.can_install() { let p = Arc::new(Mutex::new(0.0)); self.upd = Some(p.clone()); let c = self.bus.ctx.clone(); self.bus.send(move || Msg::AppDone(update::install(&r, &Default::default(), &|f| { *p.lock().unwrap() = f; c.request_repaint(); }))); } else { open_path(&r.page); }
                }
            } else if ui.add_enabled(idle, egui::Button::new(t!("Kiểm tra bản mới", "Check for updates"))).clicked() { self.busy = true; self.bus.send(|| Msg::App(update::latest(), true)); }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.label(VERSION));
        });
        if let Some(r) = &self.rel { ui.label(small(&r.notes)); }
        row(ui, "yt-dlp".into(), |ui| {
            if !self.yt_new.is_empty() {
                if ui.add_enabled(idle, primary(t!("Cập nhật lên {}", "Update to {}"; self.yt_new))).clicked() { let (v, p) = (self.yt_new.clone(), Arc::new(Mutex::new(-1.0))); self.upd = Some(p); self.bus.send(move || Msg::YtDone(update::ytdlp_install(&v, &Default::default(), &|_| {}).map(|_| v))); }
            } else if ui.add_enabled(idle, egui::Button::new(t!("Kiểm tra bản mới", "Check for updates"))).clicked() { self.busy = true; self.bus.send(|| Msg::YtNew(update::ytdlp_latest(), true)); }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.label(if self.yt.is_empty() { "…" } else { &self.yt }));
        });
        if let Some(p) = &self.upd { bar(ui, *p.lock().unwrap()); ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)); }
        ui.label(small(t!("Mỗi ngày app tự xem có bản mới một lần, và chỉ cập nhật khi bạn bấm.", "The app looks for a new version once a day and only updates when you press the button.")));
    }
}
/// Bản thử ghi lại chỗ của từng nút, để bộ thử bấm đúng dù giao diện đổi. Bản phát hành không làm gì.
pub fn mark(k: &str, r: egui::Response) -> egui::Response {
    #[cfg(debug_assertions)]
    if let Some(f) = std::env::var_os("CHAT_OVERLAY_TEST_POS") {
        static M: Mutex<std::collections::BTreeMap<String, [i32; 2]>> = Mutex::new(std::collections::BTreeMap::new());
        let (mut m, c) = (M.lock().unwrap(), r.rect.center());
        let v = [c.x as i32, c.y as i32];
        if m.insert(k.into(), v) != Some(v) { let _ = std::fs::write(f, json!(&*m).to_string()); }
    }
    let _ = k;
    r
}
/// Hàng đợi, dùng chung cho các tab, luôn ở dưới cùng. here: tab Khung chat, chỉ cao vài dòng để không che cài đặt, xếp chat lên trước.
pub fn queue(ui: &mut Ui, here: bool) -> Option<(String, u8)> {
    let mut note = None;
    let mut l = jobs::list();
    if here { l.retain(|j| j.kind == "chat" || j.state != State::Done); l.sort_by_key(|j| (j.state == State::Done, j.kind != "chat")); }
    let (undo, (nb, back)) = (jobs::last_order(), jobs::dropped());
    let open = !here || st::flag("queue_open", true);
    let c = |s: State| l.iter().filter(|j| j.state == s).count();
    let (run, wait, bad, done, held) = (c(State::Run), c(State::Wait), c(State::Failed), c(State::Done), jobs::hold());
    ui.horizontal(|ui| {
        ui.label(b(t!("Hàng đợi", "Queue")).size(17.0));
        let mut s = vec![];
        if run > 0 { s.push(t!("{run} đang chạy", "{run} running")); }
        if wait > 0 { s.push(t!("{wait} đang chờ", "{wait} waiting")); }
        if done > 0 { s.push(t!("{done} xong", "{done} done")); }
        if bad > 0 { s.push(t!("{bad} lỗi", "{bad} failed")); }
        let v: f64 = l.iter().map(|j| j.speed).sum();
        if v > 0.0 { s.push(speed(v)); }
        if here && l.is_empty() { s.push(t!("đang trống", "empty")); }
        ui.label(small(s.join(" · ")));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if here && !l.is_empty() && mark("fold", ui.button(if open { t!("Thu gọn", "Collapse") } else { t!("Mở ra", "Expand") })).clicked() { st::set("queue_open", json!(!open)); }
            let mut n = jobs::limit();
            egui::ComboBox::from_id_salt("n").selected_text(n.to_string()).width(48.0).show_ui(ui, |ui| for k in 1..=6 { if ui.selectable_value(&mut n, k, k.to_string()).clicked() { st::set("jobs_max", json!(k)); } });
            ui.label(small(t!("Chạy cùng lúc", "At the same time")));
            if held && wait > 0 { if mark("all", ui.add(primary(t!("Chạy tiếp", "Continue")))).clicked() { jobs::set_hold(false); } }
            else if run + wait > 0 && mark("all", ui.button(t!("Tạm dừng tất cả", "Pause all"))).clicked() { jobs::set_hold(true); }
        });
    });
    if undo.is_some() || nb > 0 || bad > 0 || done > 0 {
        let cut = |s: &str| if s.chars().count() > 34 { s.chars().take(33).collect::<String>() + "…" } else { s.to_string() };
        ui.horizontal_wrapped(|ui| {
            if let Some((n, name)) = undo {
                let s = if n == 1 { t!("Hoàn tác: thêm {}", "Undo: added {}"; cut(&name)) } else { t!("Hoàn tác: thêm {n} video", "Undo: added {n} videos") };
                if mark("undo", ui.button(s).on_hover_text(t!("Bỏ những gì bạn vừa thêm và xoá phần tải dở. File đã tải xong thì app hỏi trước.", "Removes what you just added and its partial downloads. Finished files are never deleted without asking."))).clicked() { jobs::undo(); note = Some((t!("Đã hoàn tác.", "Undone."), 1)); }
            }
            if nb > 0 {
                let s = if nb == 1 { t!("Lấy lại: {}", "Bring back: {}"; cut(&back)) } else { t!("Lấy lại {nb} việc vừa bỏ", "Bring back {nb} removed items") };
                if mark("back", ui.button(s)).clicked() { jobs::restore(); note = Some((t!("Đã lấy lại, việc được làm lại từ đầu nếu chưa xong.", "Brought back; unfinished items start over."), 1)); }
            }
            if bad > 0 && ui.button(t!("Thử lại các mục lỗi", "Retry failed")).clicked() { jobs::retry_failed(); }
            if done > 0 && ui.button(t!("Dọn mục đã xong", "Clear done")).clicked() { jobs::clear_done(); }
        });
    }
    if held && wait > 0 { ui.label(RichText::new(t!("Hàng đợi đang dừng. Bấm Chạy tiếp để làm {wait} việc đang chờ.", "The queue is on hold. Press Continue to run the {wait} waiting items.")).color(th().warn)); }
    if l.is_empty() || !open { if !here { ui.add_space(24.0); ui.vertical_centered(|ui| ui.label(small(t!("Chưa có gì trong hàng đợi. Dán link ở trên để bắt đầu.", "The queue is empty. Paste links above to start.")))); } return note; }
    let a = egui::ScrollArea::vertical().id_salt("hang-doi").auto_shrink([false, here]);
    let h = (ui.ctx().screen_rect().height() * 0.26).clamp(66.0, 260.0);
    (if here { a.max_height(h).min_scrolled_height(h) } else { a }).show(ui, |ui| for j in &l { item(ui, j, here); });
    note
}
fn item(ui: &mut Ui, j: &Job, here: bool) {
    let t = th();
    let kind = match j.kind.as_str() { "subs" => t!("Phụ đề", "Captions"), "video" => t!("Chỉ hình", "Video only"), "audio" => t!("Chỉ tiếng", "Audio only"), "all" | "all_sep" => t!("Video + chat", "Video + chat"), "chat" => t!("Live chat", "Live chat"), _ => "Video".into() };
    let who = if j.auto { t!(" · app khác giao", " · from another app") } else { String::new() };
    let (s, c) = match j.state {
        State::Wait => (t!("Đang chờ", "Waiting"), t.dim),
        State::Run => (format!("{}{}{}", j.phase, if j.pct >= 0.0 { format!(" {:.0}%", j.pct * 100.0) } else { "…".into() }, if j.speed > 0.0 { format!(" · {}", speed(j.speed)) } else { String::new() }), t.acc2),
        State::Paused => (if j.kind == "chat" { t!("Đã tạm dừng. Khi tiếp tục, chat được tải lại từ đầu.", "Paused. The chat starts over when resumed.") } else { t!("Đã tạm dừng", "Paused") }, t.warn),
        State::Done => (if j.msg.is_empty() { t!("Xong", "Done") } else { j.msg.clone() }, if j.msg.is_empty() { t.good } else { t.warn }),
        State::Failed => (j.msg.clone(), t.bad),
    };
    let what = format!("{kind}{who}{} ·", if j.total > 0.0 { format!(" · {}", size(j.total)) } else { String::new() });
    card(ui, |ui| {
        ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if j.state == State::Done { if ui.button("×").on_hover_text(t!("Bỏ khỏi danh sách (giữ tệp)", "Remove from the list (files stay)")).clicked() { jobs::remove(j.id); } }
            else if mark(&format!("x-{}", j.vid), ui.button(t!("Huỷ", "Cancel")).on_hover_text(t!("Bỏ việc này và xoá phần tải dở. Bấm Lấy lại nếu nhầm.", "Removes this item and its partial download. Press Bring back if it was a mistake."))).clicked() { jobs::remove(j.id); }
            match j.state {
                State::Run | State::Wait => if mark(&format!("p-{}", j.vid), ui.button(t!("Tạm dừng", "Pause"))).clicked() { jobs::pause(j.id); },
                State::Paused => if mark(&format!("p-{}", j.vid), ui.button(t!("Tiếp tục", "Resume"))).clicked() { jobs::resume(j.id); },
                State::Failed => if ui.button(t!("Thử lại", "Retry")).clicked() { jobs::resume(j.id); },
                State::Done => if let Some(f) = j.files.first() {
                    if ui.button(t!("Mở thư mục", "Open folder")).clicked() { if let Some(d) = std::path::Path::new(f).parent() { open_path(&d.to_string_lossy()); } }
                    if here && j.kind == "chat" && ui.button(t!("Dùng file này", "Use this file")).on_hover_text(t!("Điền vào ô File chat", "Puts it in the Chat file box")).clicked() { *jobs::FILL.lock().unwrap() = Some((String::new(), f.clone())); }
                },
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                // tab Khung chat chật hơn: tên và tình trạng chung một dòng
                if !here { ui.add(egui::Label::new(b(j.name())).truncate()); return; }
                let w = ui.available_width() * 0.46;
                ui.allocate_ui_with_layout(Vec2::new(w, 24.0), Layout::left_to_right(Align::Center), |ui| { ui.set_min_width(w); ui.add(egui::Label::new(b(j.name())).truncate()); });
                ui.add(egui::Label::new(RichText::new(if kind == "Live chat" { s.clone() } else { format!("{what} {s}") }).size(12.5).color(c)).truncate()).on_hover_text(&s);
            });
        }));
        if !here { ui.horizontal_wrapped(|ui| { ui.label(small(&what)); ui.label(RichText::new(&s).size(12.5).color(c)); }); }
        if j.state == State::Run { bar(ui, j.pct); }
    });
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
                Msg::File(w, p) => if let Some(p) = p { self.chat.picked(w, p); },
                Msg::App(r, manual) => { self.busy = false; match r {
                    Ok(r) => { st::set("app_checked", json!(now())); if update::newer(&r.tag) { self.say(t!("Có bản mới {}: mở tab Cài đặt để cập nhật.", "Version {} is out: open the Settings tab to update."; r.tag), 1); self.rel = Some(r); } else if manual { self.say(t!("App {VERSION} đã là bản mới nhất.", "App {VERSION} is already the latest version."), 1); } }
                    Err(e) => if manual { self.say(t!("Không kiểm tra được bản mới: {e}", "Could not check for updates: {e}"), 2); }
                } }
                Msg::AppDone(r) => { self.upd = None; match r { Ok(()) => { update::restart(); self.really = true; ctx.send_viewport_cmd(egui::ViewportCommand::Close); } Err(e) => self.say(t!("Cập nhật không thành công, app cũ vẫn dùng được: {e}", "The update failed, the current version still works: {e}"), 2) } }
                Msg::YtNew(r, manual) => { self.busy = false; match r {
                    Ok(v) => { st::set("ytdlp_checked", json!(now())); if ytdlp::vkey(&v) > ytdlp::vkey(&self.yt) { self.say(t!("Có yt-dlp mới {v}: mở tab Cài đặt để cập nhật.", "yt-dlp {v} is out: open the Settings tab to update."), 1); self.yt_new = v; } else if manual { self.say(t!("yt-dlp {} đã là bản mới nhất.", "yt-dlp {} is already the latest version."; self.yt), 1); } }
                    Err(e) => if manual { self.say(t!("Không kiểm tra được bản mới: {e}", "Could not check for updates: {e}"), 2); }
                } }
                Msg::YtDone(r) => { self.upd = None; match r { Ok(v) => { self.say(t!("Đã cập nhật yt-dlp {v}.", "yt-dlp updated to {v}."), 1); self.yt = v; self.yt_new.clear(); } Err(e) => self.say(t!("Không cập nhật được yt-dlp: {e}", "Could not update yt-dlp: {e}"), 2) } }
                Msg::Link(u) => self.take_link(u),
                Msg::Dir(k, p) => if !p.as_os_str().is_empty() { let s = p.to_string_lossy().into_owned(); self.edits.insert(k, s.clone()); st::set(k, json!(s)); },
                Msg::Cookies(r) => { self.busy = false; match r { Ok(n) => self.say(t!("Đọc được {n} kênh. Chọn ở ô Lấy từ kênh.", "Found {n} channels. Choose in From channel."), 1), Err(e) => self.say(e, 2) } }
            }
        }
        if let Some((m, k)) = self.chat.poll(ctx) { self.say(m, k); }
        for f in ctx.input(|i| i.raw.dropped_files.clone()) { if f.path.as_ref().is_some_and(|p| self.chat.drop(p)) { self.tab = Tab::Chat; } }
        if self.front > 0 {
            self.front -= 1;
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.front == 0 { egui::WindowLevel::Normal } else { egui::WindowLevel::AlwaysOnTop }));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
        let (mut run, mut p) = jobs::overall();
        if let Some(x) = self.chat.running() { p = (p * run as f64 + x.max(0.0)) / (run + 1) as f64; run += 1; }
        taskbar::set(if run > 0 { taskbar::State::Run } else { taskbar::State::Off }, p);
        if run > 0 { ctx.request_repaint_after(std::time::Duration::from_millis(200)); } else { ctx.request_repaint_after(std::time::Duration::from_secs(1)); }
        if ctx.input(|i| i.viewport().close_requested()) && run > 0 && !self.really { ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose); self.ask_close = true; }
        let left = jobs::leftover();
        if !left.is_empty() {
            egui::Modal::new("left".into()).frame(modal(ctx)).show(ctx, |ui| {
                ui.set_width(500.0);
                ui.label(b(t!("{} file đã tải xong trước khi bạn huỷ", "{} files had finished before you cancelled"; left.len())).size(16.0));
                ui.label(t!("Bạn muốn giữ hay bỏ các file này? File có sẵn từ trước không nằm trong danh sách.", "Keep or remove these files? Files that were there before are not listed."));
                for f in left.iter().take(8) { ui.add(egui::Label::new(small(std::path::Path::new(f).file_name().unwrap_or_default().to_string_lossy())).truncate()).on_hover_text(f); }
                if left.len() > 8 { ui.label(small(t!("và {} file nữa", "and {} more"; left.len() - 8))); }
                ui.horizontal(|ui| {
                    if mark("keep", ui.add(primary(t!("Giữ file", "Keep the files")))).clicked() { jobs::settle(false); }
                    if mark("trash", ui.button(t!("Chuyển vào Thùng rác", "Move to the Recycle Bin"))).clicked() { let n = jobs::settle(true).len(); self.chat.forget(&left); if n > 0 { self.say(t!("{n} file không chuyển được vào Thùng rác, xem Nhật ký.", "{n} files could not be moved, see the Log."), 2); } else { self.say(t!("Đã chuyển vào Thùng rác.", "Moved to the Recycle Bin."), 1); } }
                });
            });
        }
        if self.ask_close {
            egui::Modal::new("close".into()).frame(modal(ctx)).show(ctx, |ui| {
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
            for (k, s, code) in [(Tab::Chat, t!("Khung chat", "Chat overlay"), "chat"), (Tab::Subs, t!("Phụ đề", "Captions"), "subs"), (Tab::Video, t!("Tải video", "Download video"), "video"), (Tab::Set, t!("Cài đặt", "Settings"), "")] {
                let on = self.tab == k;
                if ui.add(egui::Button::new(b(s).size(15.5).color(if on { th().ink } else { th().dim })).fill(if on { th().soft } else { Color32::TRANSPARENT }).stroke(Stroke::NONE)).clicked() { self.tab = k; if !code.is_empty() { st::set("tab", json!(code)); } }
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
                egui::ScrollArea::vertical().max_height(170.0).stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| ui.add(egui::Label::new(RichText::new(l.join("\n")).size(13.0)).selectable(true)));
            }
        });
        if self.tab == Tab::Chat {
            // nằm ngoài phần cuộn: hàng đợi dài mấy cũng không đẩy cài đặt và nút Xuất video đi
            let r = egui::TopBottomPanel::bottom("queue").frame(egui::Frame::new().fill(th().bg).inner_margin(Margin { left: 16, right: 16, top: 8, bottom: 2 })).show(ctx, |ui| queue(ui, true)).inner;
            if let Some((m, k)) = r { self.say(m, k); }
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(th().bg).inner_margin(Margin::symmetric(16, 6))).show(ctx, |ui| {
            match self.tab {
                Tab::Chat => { if let Some((m, k)) = self.chat.ui(ui, &self.bus) { self.say(m, k); } return; }
                Tab::Set => return card(ui, |ui| self.settings(ui)),
                Tab::Subs => card(ui, |ui| self.subs_tab(ui)),
                Tab::Video => card(ui, |ui| self.video_tab(ui)),
            }
            ui.add_space(6.0);
            if let Some((m, k)) = queue(ui, false) { self.say(m, k); }
        });
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { self.chat.close(); jobs::close(); link::close(); }
}
