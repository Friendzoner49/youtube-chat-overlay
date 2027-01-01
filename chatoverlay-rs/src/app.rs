//! Cửa sổ app.
use crate::jobs::{self, Job, State};
use crate::settings as st;
use crate::theme::{self, th};
use crate::util::*;
use crate::chat_tab::{bar, field, hint, row, ChatTab};
use crate::{cookies, link, taskbar, update, vtv, ytdlp};
use eframe::egui::{self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Layout, Margin, RichText, Stroke, Ui, Vec2};
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Mutex};

fn fonts(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    let dirs: Vec<String> = if cfg!(windows) { vec![format!("{}\\Fonts\\", std::env::var("WINDIR").unwrap_or("C:\\Windows".into()))] } else { ["/usr/share/fonts/truetype/liberation/", "/usr/share/fonts/truetype/dejavu/", "/System/Library/Fonts/Supplemental/"].map(String::from).to_vec() };
    let find = |n: &[&str]| n.iter().find_map(|n| dirs.iter().find_map(|d| std::fs::read(format!("{d}{n}")).ok()));
    // Inter (giấy phép OFL, đã rút gọn) đi kèm app nên máy nào cũng hiện như nhau; phông của máy chỉ đỡ những chữ Inter không có
    for (k, d) in [("inter", &include_bytes!("phong/inter.otf")[..]), ("interb", &include_bytes!("phong/interb.otf")[..])] { f.font_data.insert(k.into(), Arc::new(FontData::from_static(d))); }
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
    f.font_data.insert("dau".into(), Arc::new(FontData::from_static(include_bytes!("phong/dau.ttf"))));
    for l in f.families.values_mut() { for k in ["ui", "sym", "dau"] { if f.font_data.contains_key(k) && !l.iter().any(|x| x == k) { l.push(k.into()); } } }
    f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "inter".into());
    f.families.get_mut(&FontFamily::Name("b".into())).unwrap().insert(0, "interb".into());
    ctx.set_fonts(f);
}
fn colors(ctx: &egui::Context) {
    let t = th();
    let mut v = if t.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let r = CornerRadius::same(5);
    (v.panel_fill, v.window_fill, v.extreme_bg_color, v.faint_bg_color) = (t.bg, t.card, t.field, t.btn);
    v.override_text_color = Some(t.ink);
    v.selection.bg_fill = t.soft;
    v.selection.stroke = Stroke::new(1.0_f32, t.acc2);
    v.hyperlink_color = t.acc2;
    v.window_stroke = Stroke::new(1.0_f32, t.line2);
    for (w, bg, line) in [(&mut v.widgets.noninteractive, t.card, t.line), (&mut v.widgets.inactive, t.btn, t.line2), (&mut v.widgets.hovered, t.hover, t.acc2), (&mut v.widgets.active, t.hover, t.on), (&mut v.widgets.open, t.btn, t.on)] {
        (w.bg_fill, w.weak_bg_fill, w.bg_stroke, w.fg_stroke, w.corner_radius, w.expansion) = (bg, bg, Stroke::new(1.0_f32, line), Stroke::new(1.0_f32, t.ink), r, 0.0);
    }
    ctx.set_theme(if t.dark { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 7.0);
        s.spacing.combo_width = 60.0;
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.icon_width = 18.0;
        s.spacing.scroll = egui::style::ScrollStyle::solid();
        for (k, z) in [(egui::TextStyle::Body, 14.0), (egui::TextStyle::Button, 14.0), (egui::TextStyle::Small, 12.5), (egui::TextStyle::Heading, 19.0)] { s.text_styles.insert(k, egui::FontId::proportional(z)); }
        s.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::monospace(12.5));
    });
}
pub fn b(s: impl Into<String>) -> RichText { RichText::new(s).family(FontFamily::Name("b".into())) }
pub fn small(s: impl Into<String>) -> RichText { RichText::new(s).size(12.5).color(th().dim) }
pub fn primary(s: impl Into<String>) -> egui::Button<'static> { egui::Button::new(b(s).color(Color32::WHITE)).fill(th().acc).stroke(Stroke::NONE) }
/// nút chính, to, hết bề rộng cột
pub fn big(s: impl Into<String>, w: f32) -> egui::Button<'static> { egui::Button::new(b(s).size(15.5).color(Color32::WHITE)).fill(th().acc).stroke(Stroke::NONE).min_size(Vec2::new(w, 42.0)) }
/// đặt nút rộng hết cột, chữ ở giữa
pub fn full(ui: &mut Ui, on: bool, h: f32, x: egui::Button) -> egui::Response { let w = ui.available_width(); ui.add_enabled_ui(on, |ui| ui.add_sized(Vec2::new(w, h), x)).inner }
/// bề rộng cột lựa chọn bên phải
pub fn side_width(w: f32) -> f32 { (w * 0.28).clamp(268.0, 324.0) }
/// một dòng cài đặt: tên bên trái, ô chỉnh bên phải
pub fn line(ui: &mut Ui, label: String, f: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 30.0), Layout::right_to_left(Align::Center), |ui| { f(ui); ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(&label).truncate()).on_hover_text(&label)); });
}
pub fn modal(ctx: &egui::Context) -> egui::Frame { egui::Frame::popup(&ctx.style()).inner_margin(18) }
pub fn card<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new().fill(th().card).stroke(Stroke::new(1.0_f32, th().line)).corner_radius(5).inner_margin(Margin::symmetric(15, 12)).show(ui, |ui| { ui.set_width(ui.available_width()); f(ui) }).inner
}

pub fn chevron(ui: &Ui, r: egui::Rect, v: &egui::style::WidgetVisuals, _: bool, _: egui::AboveOrBelow) {
    let c = r.center();
    ui.painter().line(vec![c + Vec2::new(-4.0, -2.0), c + Vec2::new(0.0, 2.0), c + Vec2::new(4.0, -2.0)], Stroke::new(1.6_f32, v.fg_stroke.color.gamma_multiply(0.7)));
}
/// Nút đổi nền: hình mặt trời khi đang tối, mặt trăng khi đang sáng.
fn light_button(ui: &mut Ui) -> egui::Response {
    let q = ui.add(egui::Button::new("").min_size(Vec2::new(36.0, 30.0)));
    let (c, k, p) = (q.rect.center(), th().ink, ui.painter());
    if th().dark {
        p.circle_filled(c, 3.6, k);
        for i in 0..8 { let d = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4); p.line_segment([c + d * 5.6, c + d * 7.8], Stroke::new(1.5_f32, k)); }
    } else {
        // trăng khuyết: cung ngoài và cung trong
        let a = |o: Vec2, r: f32, f: f32, t: f32| (0..=20).map(move |i| c + o + Vec2::angled(f + (t - f) * i as f32 / 20.0) * r);
        let l: Vec<_> = a(Vec2::ZERO, 6.8, 0.35, 4.35).chain(a(Vec2::new(2.9, -2.7), 5.6, 3.75, 0.95)).collect();
        p.add(egui::Shape::closed_line(l, Stroke::new(1.5_f32, k)));
    }
    q
}
/// Công tắc bật tắt.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> egui::Response {
    let (r, mut q) = ui.allocate_exact_size(Vec2::new(36.0, 20.0), egui::Sense::click());
    if q.clicked() { *on = !*on; q.mark_changed(); }
    q.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, ""));
    let (t, k) = (th(), ui.ctx().animate_bool(q.id, *on));
    ui.painter().rect_filled(r, 10, if *on { t.on } else { t.line2 });
    ui.painter().circle_filled(egui::pos2(egui::lerp(r.left() + 10.0..=r.right() - 10.0, k), r.center().y), 7.6, Color32::WHITE);
    if q.has_focus() { ui.painter().rect_stroke(r.expand(2.0), 12, Stroke::new(1.5_f32, t.acc2), egui::StrokeKind::Outside); }
    q.on_hover_cursor(egui::CursorIcon::PointingHand)
}
/// Cụm nút chọn một trong vài kiểu, chia đều bề rộng.
pub fn segment(ui: &mut Ui, key: &str, def: &str, l: &[(&str, String, String)]) {
    let (t, cur) = (th(), st::text(key, def));
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 6, t.seg);
    let w = (r.width() - 6.0) / l.len() as f32;
    for (i, (k, name, tip)) in l.iter().enumerate() {
        let q = egui::Rect::from_min_size(r.min + Vec2::new(3.0 + w * i as f32, 3.0), Vec2::new(w, 30.0));
        let p = ui.interact(q, ui.id().with((key, *k)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
        let on = *k == cur;
        if on { ui.painter().rect(q.shrink2(Vec2::new(1.0, 0.0)), 5, t.btn, Stroke::new(1.0_f32, t.line2), egui::StrokeKind::Inside); }
        else if p.hovered() || p.has_focus() { ui.painter().rect_filled(q.shrink2(Vec2::new(1.0, 0.0)), 5, t.hover); }
        ui.painter().text(q.center(), egui::Align2::CENTER_CENTER, name, egui::FontId::new(13.5, if on { FontFamily::Name("b".into()) } else { FontFamily::Proportional }), if on { t.ink } else { t.dim });
        if mark(&format!("{key}-{k}"), p).clicked() { st::set(key, json!(k)); }
    }
}
pub fn pick(ui: &mut Ui, id: &str, key: &str, def: &str, l: &[(&str, String)], w: f32) {
    let cur = st::text(key, def);
    let name = l.iter().find(|x| x.0 == cur).or(l.first()).map(|x| x.1.clone()).unwrap_or_default();
    egui::ComboBox::from_id_salt(id).selected_text(name).icon(chevron).truncate().width(w).height(420.0).show_ui(ui, |ui| for (c, n) in l { if ui.selectable_label(*c == cur, n).clicked() { st::set(key, json!(c)); } });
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
    egui::ComboBox::from_id_salt("ch").selected_text(text).icon(chevron).truncate().width(ui.available_width()).height(420.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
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
pub enum Msg { Verdict(Result<String, String>), Yt(Option<String>), Link(String), Dir(&'static str, PathBuf), Cookies(Result<usize, String>), File(u8, Option<PathBuf>), App(Result<update::Rel, String>, bool), AppDone(Result<(), String>), YtNew(Result<String, String>, bool), YtDone(Result<String, String>), Vtv(String, Result<vtv::Info, String>), Caught(String, Result<Vec<String>, String>) }
/// Hộp chọn luồng của một video VTVGo. wait: đang chờ tiện ích bắt link, đặt false để thôi chờ.
struct Pick { id: String, info: Option<Result<vtv::Info, String>>, sel: Option<usize>, wait: Option<Arc<AtomicBool>>, note: String }
impl Drop for Pick { fn drop(&mut self) { if let Some(w) = &self.wait { w.store(false, Relaxed); } } }
/// gửi kết quả của việc chạy nền về cửa sổ
pub struct Bus { tx: mpsc::Sender<Msg>, ctx: egui::Context }
impl Bus { pub fn send(&self, f: impl FnOnce() -> Msg + Send + 'static) { let (t, c) = (self.tx.clone(), self.ctx.clone()); std::thread::spawn(move || { let _ = t.send(f()); c.request_repaint(); }); } }
struct App { tab: Tab, chat: ChatTab, bus: Bus, rel: Option<update::Rel>, yt_new: String, upd: Option<Arc<Mutex<f64>>>, subs: String, urls: String, note: (String, u8, std::time::Instant), logo: Option<egui::TextureHandle>, busy: bool, /// đã tự đọc danh sách kênh trong lần mở này
    asked: bool, yt: String, rx: mpsc::Receiver<Msg>, log_open: bool, front: u8, ask_close: bool, really: bool, edits: std::collections::HashMap<&'static str, String>, pick: Option<Pick> }
static FRAME: AtomicU8 = AtomicU8::new(0);

pub fn run(url: Option<String>) {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon.png")).ok();
    #[cfg(windows)]
    unsafe { let id: Vec<u16> = "ChatOverlay.YouTubeLiveChat".encode_utf16().chain([0]).collect(); windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(id.as_ptr()); }
    let mut vb = egui::ViewportBuilder::default().with_title("ChatOverlay").with_inner_size([1180.0, 790.0]).with_min_inner_size([760.0, 560.0]);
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
            if jobs::overall().0 == 0 { vtv::sweep(); }
            let due = |k: &str, h: f64| now() as f64 - st::get(k).as_f64().unwrap_or(0.0) > h * 3600.0;
            if due("app_checked", 20.0) { send(Msg::App(update::latest(), false)); }
            if due("ytdlp_checked", 168.0) { send(Msg::YtNew(update::ytdlp_latest(), false)); }
        });
        let mut a = App { tab: match st::text("tab", "chat").as_str() { "video" => Tab::Video, "subs" => Tab::Subs, _ => Tab::Chat }, chat: ChatTab::new(), bus: Bus { tx: tx.clone(), ctx: cc.egui_ctx.clone() }, rel: None, yt_new: String::new(), upd: None, subs: String::new(), urls: String::new(), note: (String::new(), 0, std::time::Instant::now()), logo: None, busy: false, asked: false, yt: String::new(), rx, log_open: st::flag("log_open", false), front: 0, ask_close: false, really: false, edits: Default::default(), pick: None };
        #[cfg(debug_assertions)]
        if let Ok(s) = std::env::var("CHAT_OVERLAY_TEST_URLS") { a.urls = s; }
        if let Some(u) = url { a.take_link(u); }
        a
    }
    fn take_link(&mut self, u: String) {
        if u.is_empty() { self.front = 3; return; } // app được mở lần nữa: chỉ đưa cửa sổ này lên
        self.tab = Tab::Video;
        if !video_ids(&self.urls).iter().any(|v| video_id(&u).as_ref() == Some(v)) { if !self.urls.is_empty() && !self.urls.ends_with('\n') { self.urls.push('\n'); } self.urls.push_str(&u); }
        self.say(t!("Đã nhận link. Bấm Thêm vào hàng đợi để tải.", "Got a link. Press Add to queue to download."), 1);
        self.front = 3;
    }
    fn say(&mut self, s: String, kind: u8) { if kind == 2 && !log_lines().last().is_some_and(|l| l.contains(&s)) { log(s.clone()); } self.note = (s, kind, std::time::Instant::now()); }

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
    fn add(&mut self, kind: &str, dir: &'static str) {
        self.edits.get(dir).map(|e| st::set(dir, json!(e.trim())));
        let text = if kind == "subs" { &mut self.subs } else { &mut self.urls };
        let ids = video_ids(text);
        let d = st::dir(dir);
        let (h, lang) = (0, if kind == "subs" { match st::text("sub_lang", "vi").as_str() { "goc" => String::new(), l => l.into() } } else { String::new() });
        let del = st::flag("video_del_src", false);
        let ch = if kind == "subs" { chosen() } else { vec![] };
        let n = jobs::add(ids.iter().map(|v| { let mut j = Job::new(v, kind, d.clone(), h, &lang, del); j.chans = ch.clone(); j }).collect());
        // link VTVGo trong cùng ô: app tự lấy luồng index.m3u8 khi tới lượt
        let v = if kind == "subs" { vec![] } else { vtv::ids(text) };
        let n = n + jobs::add(v.iter().map(|i| Job::new(i, "vtv", d.clone(), 0, "", false)).collect());
        text.clear();
        let old = ids.len() + v.len() - n;
        self.say(if old == 0 { t!("Đã thêm {n} video vào hàng đợi.", "Added {n} videos to the queue.") } else { t!("Đã thêm {n} video, {old} video đã có sẵn trong hàng đợi.", "Added {n} videos, {old} were already in the queue.") }, 1);
    }
    fn ask_vtv(&mut self, id: String) {
        self.pick = Some(Pick { id: id.clone(), info: None, sel: None, wait: None, note: String::new() });
        self.bus.send(move || { let r = vtv::lookup(&id); Msg::Vtv(id, r) });
    }
    /// Danh sách luồng VTVGo: chọn sẵn index.m3u8, người dùng đổi được rồi mới tải.
    fn pick_box(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.pick.take() else { return };
        let (mut close, mut go, mut again, mut watch) = (false, None, false, false);
        let m = egui::Modal::new("vtv".into()).frame(modal(ctx)).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 80.0).min(640.0));
            ui.label(b(t!("Chọn luồng VTVGo", "Choose a VTVGo stream")).size(16.0));
            match &p.info {
                None => { ui.horizontal(|ui| { ui.spinner(); ui.label(t!("Đang hỏi VTVGo…", "Asking VTVGo…")); }); }
                Some(Err(e)) => { ui.label(RichText::new(e).color(th().bad)); }
                Some(Ok(i)) => {
                    let s = i.dur as u64;
                    ui.label(format!("{}{}", if i.title.is_empty() { &i.id } else { &i.title }, if s > 0 { format!("  ({}:{:02}:{:02})", s / 3600, s / 60 % 60, s % 60) } else { String::new() }));
                    if let Some(w) = vtv::blocked(i, true) { ui.label(RichText::new(w).size(13.0).color(th().warn)); }
                    egui::ScrollArea::vertical().id_salt("luong").max_height(230.0).show(ui, |ui| for (k, x) in i.streams.iter().enumerate() {
                        let what = if x.drm { t!("có khoá DRM, không tải được", "DRM protected, cannot be downloaded") } else if x.usable() { String::new() } else { t!("dạng {} chưa hỗ trợ", "{} is not supported"; x.kind) };
                        let from = if x.caught { t!("bắt trong trình duyệt", "caught in the browser") } else { t!("VTVGo đưa", "from VTVGo") };
                        ui.add_enabled_ui(x.usable() && !i.live, |ui| {
                            let r = ui.radio(p.sel == Some(k), b(vtv::name(&x.url)));
                            if mark(&format!("luong-{k}"), r).on_hover_text(x.url.split('?').next().unwrap_or("")).clicked() { p.sel = Some(k); }
                            ui.indent(k, |ui| ui.add(egui::Label::new(small([from, vtv::host(&x.url).to_string(), what].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "))).truncate()));
                        });
                    });
                }
            }
            if !p.note.is_empty() { ui.horizontal(|ui| { if p.wait.is_some() { ui.spinner(); } ui.add(egui::Label::new(small(&p.note)).wrap()); }); }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let url = p.sel.and_then(|k| p.info.as_ref()?.as_ref().ok()?.streams.get(k)).map(|x| x.url.clone());
                if mark("vtv-go", ui.add_enabled(url.is_some(), primary(t!("Tải luồng này", "Download this stream")))).clicked() { go = url; }
                if mark("vtv-again", ui.add_enabled(p.info.is_some(), egui::Button::new(t!("Lấy lại danh sách", "Refresh the list")))).clicked() { again = true; }
                if mark("vtv-catch", ui.add_enabled(p.info.is_some() && p.wait.is_none(), egui::Button::new(t!("Bắt luồng trong trình duyệt", "Catch in the browser")))).on_hover_text(t!("Mở trang video. Bấm phát vài giây, tiện ích ChatOverlay sẽ gửi link về đây.", "Opens the video page. Play it for a few seconds and the ChatOverlay extension sends the address here.")).clicked() { watch = true; }
                if mark("vtv-close", ui.button(t!("Đóng", "Close"))).clicked() { close = true; }
            });
        });
        if close || m.should_close() { return; }
        if let Some(u) = go {
            let mut j = Job::new(&p.id, "vtv", st::dir("video_dir"), 0, "", false);
            (j.link, j.title) = (u, p.info.as_ref().and_then(|i| i.as_ref().ok()).map(|i| i.title.clone()).unwrap_or_default());
            let n = jobs::add(vec![j]);
            self.urls.clear();
            self.say(if n > 0 { t!("Đã thêm video VTVGo vào hàng đợi.", "Added the VTVGo video to the queue.") } else { t!("Video này đã có sẵn trong hàng đợi.", "This video is already in the queue.") }, 1);
            return;
        }
        if again { let id = p.id.clone(); drop(p); return self.ask_vtv(id); }
        if watch {
            let (on, id) = (Arc::new(AtomicBool::new(true)), p.id.clone());
            (p.wait, p.note) = (Some(on.clone()), t!("Đang chờ link từ trình duyệt. Hãy bấm phát video ở trang vừa mở.", "Waiting for the browser. Press play on the page that just opened."));
            if std::env::var_os("CHAT_OVERLAY_TEST_NOREG").is_none() { open_path(&vtv::page(&id)); }
            self.bus.send(move || {
                let r = (|| {
                    if !cookies::can_catch() { return Err(t!("Trình duyệt chưa nối với tiện ích ChatOverlay 1.4. Mở chrome://extensions, nạp lại tiện ích từ thư mục browser-extension cạnh app, rồi tải lại trang VTVGo.", "No browser is connected through the ChatOverlay 1.4 extension. Open chrome://extensions, reload the extension from the browser-extension folder next to the app, then reload the VTVGo page.")); }
                    for _ in 0..60 {
                        let l = cookies::captures(&id);
                        if !l.is_empty() || !on.load(Relaxed) { return Ok(l); }
                        std::thread::sleep(std::time::Duration::from_secs(2));
                    }
                    Err(t!("Chờ 2 phút mà chưa thấy link nào. Hãy tải lại trang VTVGo, bấm phát rồi thử lại.", "No address arrived in 2 minutes. Reload the VTVGo page, press play, then try again."))
                })();
                Msg::Caught(id, r)
            });
        }
        self.pick = Some(p);
    }
    /// Câu báo hiện ở mép trên phần giữa rồi tự tắt; câu báo lỗi ở lại lâu hơn và luôn có trong Nhật ký.
    fn toast(&mut self, ctx: &egui::Context) {
        if self.note.0.is_empty() { return; }
        let (keep, age) = (std::time::Duration::from_secs(if self.note.1 == 2 { 25 } else { 7 }), self.note.2.elapsed());
        if age >= keep { self.note.0.clear(); return; }
        ctx.request_repaint_after(keep - age);
        let t = th();
        let c = match self.note.1 { 1 => t.good, 2 => t.bad, _ => t.ink };
        // tab Khung chat: nằm gọn trên hình, giữa hai hàng chấm, không che cột cài đặt
        let (w, chat) = (ctx.screen_rect().width(), self.tab == Tab::Chat);
        let side = side_width(w - 32.0) + 12.0;
        let at = if chat { [-side / 2.0, if w > 992.0 { 150.0 } else { 172.0 }] } else { [0.0, -14.0] };
        let room = if chat { (w - 32.0 - side - 56.0).min(640.0) } else { (w * 0.7).min(720.0) };
        let r = egui::Area::new("note".into()).order(egui::Order::Foreground).anchor(if chat { egui::Align2::CENTER_TOP } else { egui::Align2::CENTER_BOTTOM }, at).show(ctx, |ui| {
            egui::Frame::new().fill(t.btn).stroke(Stroke::new(1.0_f32, t.line2)).corner_radius(6).shadow(egui::Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(60) }).inner_margin(Margin::symmetric(14, 9)).show(ui, |ui| {
                ui.set_max_width(room);
                ui.add(egui::Label::new(RichText::new(&self.note.0).color(c)).selectable(false));
            }).response
        }).inner;
        if r.interact(egui::Sense::click()).on_hover_text(t!("Bấm để tắt", "Click to dismiss")).clicked() { self.note.0.clear(); }
    }
    fn read_channels(&mut self) {
        self.busy = true;
        self.asked = true;
        self.say(t!("Đang đọc danh sách kênh…", "Reading the channel list…"), 0);
        self.bus.send(|| { crate::studio::forget(); Msg::Cookies(crate::studio::accounts()) });
    }
    /// Khung chung của hai tab dán link: ô link chiếm phần rộng bên trái, lựa chọn và nút chính ở cột phải.
    fn split(&mut self, ui: &mut Ui, tip: String, h: f32, side: impl FnOnce(&mut Self, &mut Ui, usize)) {
        let subs = self.tab == Tab::Subs;
        let (w, s) = (ui.available_width(), side_width(ui.available_width()));
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let mut n = 0;
            ui.allocate_ui_with_layout(Vec2::new(w - s - 12.0, h), Layout::top_down(Align::Min), |ui| {
                ui.label(small(tip));
                let (text, hs) = if subs { (&mut self.subs, "https://www.youtube.com/watch?v=…\nhttps://studio.youtube.com/video/…") } else { (&mut self.urls, "https://www.youtube.com/watch?v=…\nhttps://vtvgo.vn/watch/…") };
                let left = ui.available_height();
                egui::ScrollArea::vertical().id_salt("links").max_height(left).show(ui, |ui| mark("links", ui.add(egui::TextEdit::multiline(text).hint_text(hint(hs)).min_size(Vec2::new(0.0, left)).desired_width(f32::INFINITY).margin(Margin::symmetric(11, 9)))));
                n = video_ids(text).len() + if subs { 0 } else { vtv::ids(text).len() };
            });
            ui.allocate_ui_with_layout(Vec2::new(s, h), Layout::top_down(Align::Min), |ui| card(ui, |ui| { ui.set_min_height(h - 26.0); side(self, ui, n); }));
        });
    }
    /// ô thư mục trong cột phải: nhãn một dòng, ô và nút Chọn dòng dưới
    fn place(&mut self, ui: &mut Ui, label: String, key: &'static str) {
        ui.label(small(label));
        ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button(t!("Chọn", "Browse")).clicked() { let d = st::dir(key); self.bus.send(move || Msg::Dir(key, rfd::FileDialog::new().set_directory(d).pick_folder().unwrap_or_default())); }
            let e = self.edits.entry(key).or_insert_with(|| st::text(key, ""));
            if field(ui, e, RichText::new(downloads().to_string_lossy()).color(th().dim)).lost_focus() { st::set(key, json!(e.trim())); }
        }));
    }
    fn subs_tab(&mut self, ui: &mut Ui) {
        // lần đầu mở tab này: tự đọc danh sách kênh để chọn được ngay
        if !self.asked && !self.busy && crate::studio::known().is_empty() { self.read_channels(); }
        self.split(ui, t!("Dán link các video, mỗi dòng một link. App hỏi YouTube Studio của kênh bạn chọn trước, nên có cả phụ đề tự động chưa hiện ở trang xem.", "Paste video links, one per line. The app first asks YouTube Studio for the channels you choose, so it finds automatic captions the watch page doesn't show yet."), 268.0, |a, ui, n| {
            ui.horizontal(|ui| { ui.label(small(t!("Lấy từ kênh", "From channel"))); ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add_enabled(!a.busy, egui::Button::new(RichText::new(t!("Cập nhật kênh", "Update channels")).size(13.0))).on_hover_text(t!("Đọc lại danh sách kênh từ các tài khoản đang đăng nhập trong Chrome", "Read the channel list again from the accounts signed in to Chrome")).clicked() { a.read_channels(); }
                if a.busy { ui.spinner(); }
            }); });
            channels(ui);
            ui.label(small(t!("Ngôn ngữ phụ đề", "Caption language")));
            let w = ui.available_width();
            pick(ui, "sl", "sub_lang", "vi", &[("vi", t!("Tiếng Việt", "Vietnamese")), ("en", t!("Tiếng Anh", "English")), ("ru", t!("Tiếng Nga", "Russian")), ("goc", t!("Ngôn ngữ gốc của video", "The video's own language"))], w);
            a.place(ui, t!("Lưu phụ đề vào", "Save captions to"), "sub_dir");
            ui.add_space(2.0);
            let s = if n == 0 { t!("Lấy phụ đề", "Get captions") } else { t!("Lấy phụ đề {n} video", "Get captions of {n} videos") };
            if full(ui, n > 0, 42.0, big(s, 0.0)).clicked() { a.add("subs", "sub_dir"); }
        });
    }
    fn video_tab(&mut self, ui: &mut Ui) {
        let v = vtv::ids(&self.urls);
        self.split(ui, if !v.is_empty() { t!("Link VTVGo: app tự lấy luồng index.m3u8 và luôn tải cả hình lẫn tiếng, mục Tải gì chỉ dùng cho YouTube. Muốn tự chọn luồng thì để đúng một link rồi bấm Chọn luồng VTVGo.", "VTVGo links: the app takes the index.m3u8 stream and always saves video with audio; the Download option is for YouTube only. To choose the stream yourself, leave one link and press Choose VTVGo stream.") } else { t!("Dán link các video YouTube hoặc VTVGo, mỗi dòng một link. App chọn bản nét nhất: Premium hoặc VP9 thì đổi sang H.264 (_final.mp4) cho DaVinci, AV1 và H.264 giữ nguyên.", "Paste YouTube or VTVGo links, one per line. The sharpest version is picked: Premium or VP9 is converted to H.264 (_final.mp4) for DaVinci, AV1 and H.264 are kept as is.") }, 268.0, |a, ui, n| {
            ui.label(small(t!("Tải gì", "Download")));
            let w = ui.available_width();
            pick(ui, "vk", "vkind", "both", &[("both", t!("Hình + tiếng (ghép lại)", "Video + audio (merged)")), ("video", t!("Chỉ hình", "Video only")), ("audio", t!("Chỉ tiếng (m4a gốc)", "Audio only (original m4a)")), ("all", t!("Hình + tiếng + chat", "Video + audio + chat")), ("all_sep", t!("Hình riêng + tiếng riêng + chat", "Separate video + audio + chat"))], w);
            a.place(ui, t!("Lưu video vào", "Save videos to"), "video_dir");
            let mut d = st::flag("video_del_src", false);
            line(ui, t!("Xoá file gốc sau khi đổi H.264", "Delete the source after H.264"), |ui| if toggle(ui, &mut d).changed() { st::set("video_del_src", json!(d)); });
            if n == 1 && v.len() == 1 { if mark("vtv-pick", full(ui, true, 30.0, egui::Button::new(t!("Chọn luồng VTVGo", "Choose VTVGo stream")))).clicked() { a.ask_vtv(v[0].clone()); } }
            else if full(ui, n == 1 && !a.busy, 30.0, egui::Button::new(t!("Kiểm tra định dạng", "Check formats"))).on_disabled_hover_text(t!("Dán đúng một link để kiểm tra", "Paste exactly one link to check")).clicked() {
                a.busy = true;
                a.log_open = true;
                a.say(t!("Đang đọc danh sách định dạng…", "Reading the format list…"), 0);
                let (id, h, k) = (video_ids(&a.urls).remove(0), 0, st::text("vkind", "both"));
                a.bus.send(move || Msg::Verdict(jobs::check(&format!("https://www.youtube.com/watch?v={id}"), h, match k.as_str() { "video" | "all_sep" => "video", "audio" => "audio", _ => "both" })));
            }
            let s = if n == 0 { t!("Thêm vào hàng đợi", "Add to queue") } else { t!("Thêm {n} video vào hàng đợi", "Add {n} videos to the queue") };
            if full(ui, n > 0, 42.0, big(s, 0.0)).clicked() { let k = st::text("vkind", "both"); a.add(&k, "video_dir"); }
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
        ui.separator();
        if ui.button(if self.log_open { t!("Ẩn nhật ký", "Hide log") } else { t!("Mở nhật ký", "Show log") }).clicked() { self.log_open = !self.log_open; st::set("log_open", json!(self.log_open)); }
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
/// room: chiều cao tối đa của danh sách. Trả về câu báo, và có bấm Nhật ký không.
fn queue(ui: &mut Ui, here: bool, room: f32, log_open: bool) -> (Option<(String, u8)>, bool) {
    let (mut note, mut tap) = (None, false);
    let mut l = jobs::list();
    if here { l.retain(|j| j.kind == "chat" || j.state != State::Done); l.sort_by_key(|j| (j.state == State::Done, j.kind != "chat")); }
    let (undo, (nb, back)) = (jobs::last_order(), jobs::dropped());
    let open = !here || st::flag("queue_open", true);
    let c = |s: State| l.iter().filter(|j| j.state == s).count();
    let (run, wait, bad, done, held) = (c(State::Run), c(State::Wait), c(State::Failed), c(State::Done), jobs::hold());
    let cut = |s: &str| if s.chars().count() > 30 { s.chars().take(29).collect::<String>() + "…" } else { s.to_string() };
    let sm = |s: String| egui::Button::new(RichText::new(s).size(13.0)).min_size(Vec2::new(0.0, 28.0));
    let mut extra = |ui: &mut Ui| {
        if let Some((n, name)) = &undo {
            let s = if *n == 1 { t!("Hoàn tác: thêm {}", "Undo: added {}"; cut(name)) } else { t!("Hoàn tác: thêm {n} video", "Undo: added {n} videos") };
            if mark("undo", ui.add(sm(s)).on_hover_text(t!("Bỏ những gì bạn vừa thêm và xoá phần tải dở. File đã tải xong thì app hỏi trước.", "Removes what you just added and its partial downloads. Finished files are never deleted without asking."))).clicked() { jobs::undo(); note = Some((t!("Đã hoàn tác.", "Undone."), 1)); }
        }
        if nb > 0 {
            let s = if nb == 1 { t!("Lấy lại: {}", "Bring back: {}"; cut(&back)) } else { t!("Lấy lại {nb} việc vừa bỏ", "Bring back {nb} removed items") };
            if mark("back", ui.add(sm(s))).clicked() { jobs::restore(); note = Some((t!("Đã lấy lại, việc được làm lại từ đầu nếu chưa xong.", "Brought back; unfinished items start over."), 1)); }
        }
        if bad > 0 && ui.add(sm(t!("Thử lại các mục lỗi", "Retry failed"))).clicked() { jobs::retry_failed(); }
        if done > 0 && ui.add(sm(t!("Dọn mục đã xong", "Clear done"))).clicked() { jobs::clear_done(); }
    };
    let more = undo.is_some() as u8 + (nb > 0) as u8 + (bad > 0) as u8 + (done > 0) as u8;
    let mut inline = true;
    ui.horizontal(|ui| {
        ui.label(b(t!("Hàng đợi", "Queue")).size(15.0));
        let mut s = vec![];
        if run > 0 { s.push(t!("{run} đang chạy", "{run} running")); }
        if wait > 0 { s.push(t!("{wait} đang chờ", "{wait} waiting")); }
        if done > 0 { s.push(t!("{done} xong", "{done} done")); }
        if bad > 0 { s.push(t!("{bad} lỗi", "{bad} failed")); }
        let v: f64 = l.iter().map(|j| j.speed).sum();
        if v > 0.0 { s.push(speed(v)); }
        if l.is_empty() { s.push(t!("đang trống", "empty")); }
        let s = s.join(", ");
        // các nút phụ nằm luôn trên dòng này nếu còn đủ chỗ
        let mut need = 460.0 + s.chars().count() as f32 * 7.0;
        if let Some((n, name)) = &undo { need += 150.0 + if *n == 1 { cut(name).chars().count() as f32 * 8.0 } else { 0.0 }; }
        if nb > 0 { need += 110.0 + if nb == 1 { cut(&back).chars().count() as f32 * 8.0 } else { 60.0 }; }
        if bad > 0 { need += 160.0; }
        if done > 0 { need += 145.0; }
        inline = ui.available_width() > need;
        ui.label(small(s));
        if inline { extra(ui); }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if here && !l.is_empty() && mark("fold", ui.add(sm(if open { t!("Thu gọn", "Collapse") } else { t!("Mở ra", "Expand") }))).clicked() { st::set("queue_open", json!(!open)); }
            if held && wait > 0 { if mark("all", ui.add(primary(t!("Chạy tiếp", "Continue")).min_size(Vec2::new(0.0, 28.0)))).clicked() { jobs::set_hold(false); } }
            else if run + wait > 0 && mark("all", ui.add(sm(t!("Tạm dừng tất cả", "Pause all")))).clicked() { jobs::set_hold(true); }
            tap = mark("log", ui.add(sm(t!("Nhật ký", "Log")).fill(if log_open { th().soft } else { th().btn }))).clicked();
            let mut n = jobs::limit();
            egui::ComboBox::from_id_salt("n").selected_text(RichText::new(n.to_string()).size(13.0)).icon(chevron).width(44.0).show_ui(ui, |ui| for k in 1..=6 { if ui.selectable_value(&mut n, k, k.to_string()).clicked() { st::set("jobs_max", json!(k)); } });
            ui.label(small(t!("Chạy cùng lúc", "At the same time")));
        });
    });
    if more > 0 && !inline { ui.horizontal_wrapped(|ui| extra(ui)); }
    if held && wait > 0 { ui.label(RichText::new(t!("Hàng đợi đang dừng. Bấm Chạy tiếp để làm {wait} việc đang chờ.", "The queue is on hold. Press Continue to run the {wait} waiting items.")).size(13.0).color(th().warn)); }
    if l.is_empty() || !open { if !here { ui.add_space(24.0); ui.vertical_centered(|ui| ui.label(small(t!("Chưa có gì trong hàng đợi. Dán link ở trên để bắt đầu.", "The queue is empty. Paste links above to start.")))); } return (note, tap); }
    let a = egui::ScrollArea::vertical().id_salt("hang-doi").auto_shrink([false, here]);
    // chỉ vẽ những dòng đang thấy, nên hàng trăm video vẫn cuộn mượt
    (if here { a.max_height(room).min_scrolled_height(room) } else { a }).show_rows(ui, ROW - ui.spacing().item_spacing.y, l.len(), |ui, r| for j in &l[r] { item(ui, j, here); });
    (note, tap)
}
const ROW: f32 = 37.0;
/// Một dòng của hàng đợi: tên, tình trạng, tiến độ, nút.
fn item(ui: &mut Ui, j: &Job, here: bool) {
    let t = th();
    let kind = match j.kind.as_str() { "subs" => t!("Phụ đề", "Captions"), "video" => t!("Chỉ hình", "Video only"), "audio" => t!("Chỉ tiếng", "Audio only"), "all" | "all_sep" => t!("Video + chat", "Video + chat"), "chat" => t!("Live chat", "Live chat"), "vtv" => "VTVGo".into(), _ => "Video".into() };
    let who = if j.auto { t!(", app khác giao", ", from another app") } else { String::new() };
    let (s, c) = match j.state {
        State::Wait => (t!("Đang chờ", "Waiting"), t.dim),
        State::Run => (format!("{}{}{}", j.phase, if j.pct >= 0.0 { format!(" {:.0}%", j.pct * 100.0) } else { "…".into() }, if j.speed > 0.0 { format!(", {}", speed(j.speed)) } else { String::new() }), t.ink),
        State::Paused => (if j.kind == "chat" { t!("Đã tạm dừng. Khi tiếp tục, chat được tải lại từ đầu.", "Paused. The chat starts over when resumed.") } else { t!("Đã tạm dừng", "Paused") }, t.warn),
        State::Done => (if j.msg.is_empty() { t!("Xong", "Done") } else { j.msg.clone() }, if j.msg.is_empty() { t.good } else { t.warn }),
        State::Failed => (j.msg.clone(), t.bad),
    };
    let what = format!("{kind}{who}{}", if j.total > 0.0 { format!(", {}", size(j.total)) } else { String::new() });
    let sm = |s: String| egui::Button::new(RichText::new(s).size(13.0)).min_size(Vec2::new(0.0, 26.0));
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, ROW - ui.spacing().item_spacing.y), egui::Sense::hover());
    ui.painter().hline(r.x_range(), r.top() - 3.0, Stroke::new(1.0_f32, t.line));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(r.with_max_x(r.right() - 4.0)).layout(Layout::right_to_left(Align::Center)));
    let ui = &mut ui;
    ui.spacing_mut().interact_size.y = 26.0;
    if j.state == State::Done { if mark(&format!("x-{}", j.vid), ui.add(sm("×".into())).on_hover_text(t!("Bỏ khỏi danh sách (giữ tệp)", "Remove from the list (files stay)"))).clicked() { jobs::remove(j.id); } }
    else if mark(&format!("x-{}", j.vid), ui.add(sm(t!("Huỷ", "Cancel"))).on_hover_text(t!("Bỏ việc này và xoá phần tải dở. Bấm Lấy lại nếu nhầm.", "Removes this item and its partial download. Press Bring back if it was a mistake."))).clicked() { jobs::remove(j.id); }
    match j.state {
        State::Run | State::Wait => if mark(&format!("p-{}", j.vid), ui.add(sm(t!("Tạm dừng", "Pause")))).clicked() { jobs::pause(j.id); },
        State::Paused => if mark(&format!("p-{}", j.vid), ui.add(sm(t!("Tiếp tục", "Resume")))).clicked() { jobs::resume(j.id); },
        State::Failed => if ui.add(sm(t!("Thử lại", "Retry"))).clicked() { jobs::resume(j.id); },
        State::Done => if let Some(f) = j.files.first() {
            if ui.add(sm(t!("Mở thư mục", "Open folder"))).clicked() { if let Some(d) = std::path::Path::new(f).parent() { open_path(&d.to_string_lossy()); } }
            if here && j.kind == "chat" && mark(&format!("use-{}", j.vid), ui.add(sm(t!("Dùng file này", "Use this file"))).on_hover_text(t!("Điền vào ô File chat", "Puts it in the Chat file box"))).clicked() { *jobs::FILL.lock().unwrap() = Some((String::new(), f.clone())); }
        },
    }
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        // cột thẳng hàng dù mỗi dòng có số nút khác nhau
        let left = w - 4.0 - if here { 270.0 } else { 225.0 };
        let extra = ui.available_width() - left;
        let cell = |ui: &mut Ui, w: f32, s: RichText, tip: &str| { ui.allocate_ui_with_layout(Vec2::new(w, 26.0), Layout::left_to_right(Align::Center), |ui| { ui.set_min_width(w); ui.add(egui::Label::new(s).truncate()).on_hover_text(tip); }); };
        cell(ui, left * 0.36, b(j.name()), &format!("{}\n{what}", j.name()));
        let s = if j.kind == "chat" && here { s } else { format!("{what}: {s}") };
        let prog = j.state == State::Run;
        cell(ui, if prog { left * 0.34 } else { left * 0.62 + extra.min(0.0) }, RichText::new(&s).size(13.0).color(c), &s);
        if prog && ui.available_width() > 30.0 { bar(ui, j.pct); }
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
                Msg::Vtv(id, r) => if let Some(p) = self.pick.as_mut().filter(|p| p.id == id) { p.sel = r.as_ref().ok().filter(|i| !i.live).and_then(|i| vtv::best(&i.streams)); p.info = Some(r); },
                Msg::Caught(id, r) => if let Some(p) = self.pick.as_mut().filter(|p| p.id == id) {
                    p.wait = None;
                    match r {
                        Ok(l) => {
                            if !matches!(p.info, Some(Ok(_))) { p.info = Some(Ok(vtv::Info { id, ..Default::default() })); }
                            if let Some(Ok(i)) = &mut p.info { let had = i.streams.len(); vtv::join(&mut i.streams, l); p.note = if i.streams.len() > had { t!("Đã nhận link từ trình duyệt.", "Got the address from the browser.") } else { t!("Trình duyệt phát đúng luồng đã có trong danh sách.", "The browser plays the stream already listed.") }; if p.sel.is_none() && !i.live { p.sel = vtv::best(&i.streams); } }
                        }
                        Err(e) => p.note = e,
                    }
                },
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
        self.pick_box(ctx);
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
        let pan = || egui::Frame::new().fill(th().card);
        egui::TopBottomPanel::top("top").frame(pan().inner_margin(Margin { left: 16, right: 16, top: 9, bottom: 8 })).show(ctx, |ui| ui.horizontal(|ui| {
            let logo = self.logo.get_or_insert_with(|| { let i = image::load_from_memory(include_bytes!("phong/logo.png")).map(|i| i.to_rgba8()).unwrap_or_default(); ctx.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i), egui::TextureOptions::LINEAR) });
            ui.add(egui::Image::new((logo.id(), Vec2::splat(28.0))));
            ui.add_space(4.0);
            for (k, s, code) in [(Tab::Chat, t!("Khung chat", "Chat overlay"), "chat"), (Tab::Subs, t!("Phụ đề", "Captions"), "subs"), (Tab::Video, t!("Tải video", "Download video"), "video"), (Tab::Set, t!("Cài đặt", "Settings"), "set")] {
                let on = self.tab == k;
                let text = if on { b(s).color(th().ink) } else { RichText::new(s).color(th().dim) };
                let r = mark(&format!("tab-{code}"), ui.add(egui::Button::new(text.size(14.5)).frame(false).min_size(Vec2::new(0.0, 30.0))).on_hover_cursor(egui::CursorIcon::PointingHand));
                if on { ui.painter().hline(r.rect.x_range().shrink(3.0), r.rect.bottom() + 6.0, Stroke::new(2.0_f32, th().ink)); }
                if r.clicked() { self.tab = k; if code != "set" { st::set("tab", json!(code)); } }
                ui.add_space(4.0);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut l = lang();
                egui::ComboBox::from_id_salt("lang").selected_text(if vi() { "Tiếng Việt" } else { "English" }).icon(chevron).width(96.0).show_ui(ui, |ui| { ui.selectable_value(&mut l, "vi", "Tiếng Việt"); ui.selectable_value(&mut l, "en", "English"); });
                if l != lang() { set_lang(l); st::set("lang", json!(l)); }
                if light_button(ui).on_hover_text(t!("Đổi nền sáng, tối", "Light or dark")).clicked() { let l = th().dark; theme::set(l); st::set("theme", json!(if l { "light" } else { "dark" })); colors(ctx); }
                if ui.available_width() > 210.0 { ui.label(small(format!("ChatOverlay {VERSION}{}", if self.yt.is_empty() { String::new() } else { format!(", yt-dlp {}", self.yt) }))); }
            });
        }));
        // hàng đợi luôn ở dưới cùng, nằm ngoài phần cuộn: dài mấy cũng không đẩy cài đặt và nút chính đi
        let (sh, mut said) = (ctx.screen_rect().height(), None);
        let form = 268.0 + 20.0;
        match self.tab {
            Tab::Chat => {
                // chừa đủ chỗ cho hình và trục thời gian trước, còn lại mới cho danh sách
                let room = (sh * 0.165).min(sh - 530.0).max(ROW);
                said = Some(egui::TopBottomPanel::bottom("queue").frame(pan().inner_margin(Margin { left: 16, right: 16, top: 7, bottom: 7 })).show(ctx, |ui| queue(ui, true, room, self.log_open)).inner);
            }
            Tab::Subs | Tab::Video => { egui::TopBottomPanel::top("form").exact_height(form).show_separator_line(false).frame(egui::Frame::new().fill(th().bg).inner_margin(Margin::symmetric(16, 10))).show(ctx, |ui| if self.tab == Tab::Subs { self.subs_tab(ui) } else { self.video_tab(ui) }); }
            Tab::Set => {}
        }
        if self.log_open {
            let f = |ui: &mut Ui| {
                ui.horizontal(|ui| { ui.label(b(t!("Nhật ký", "Log"))); ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(t!("Ẩn", "Hide")).clicked() { self.log_open = false; st::set("log_open", json!(false)); }
                    if ui.button(t!("Chép nhật ký", "Copy log")).clicked() { ctx.copy_text(log_lines().join("\n")); }
                }); });
                let l = log_lines();
                egui::ScrollArea::vertical().id_salt("log").max_height((sh * 0.17).min(170.0)).min_scrolled_height((sh * 0.17).min(170.0)).stick_to_bottom(true).auto_shrink([false, true]).show(ui, |ui| ui.add(egui::Label::new(RichText::new(l.join("\n")).size(13.0)).selectable(true)));
            };
            let fr = pan().inner_margin(Margin::symmetric(16, 8));
            if matches!(self.tab, Tab::Subs | Tab::Video) { egui::TopBottomPanel::top("log").frame(fr).show(ctx, f); } else { egui::TopBottomPanel::bottom("log").frame(fr).show(ctx, f); }
        }
        let mid = egui::Frame::new().fill(th().bg).inner_margin(Margin { left: 16, right: 16, top: 10, bottom: 10 });
        match self.tab {
            Tab::Chat => { if let Some(n) = egui::CentralPanel::default().frame(mid).show(ctx, |ui| self.chat.ui(ui, &self.bus)).inner { self.say(n.0, n.1); } }
            Tab::Set => { egui::CentralPanel::default().frame(mid).show(ctx, |ui| egui::ScrollArea::vertical().show(ui, |ui| { ui.set_max_width(ui.available_width().min(820.0)); card(ui, |ui| self.settings(ui)) })); }
            _ => said = Some(egui::CentralPanel::default().frame(pan().inner_margin(Margin { left: 16, right: 16, top: 7, bottom: 7 })).show(ctx, |ui| queue(ui, false, 0.0, self.log_open)).inner),
        }
        if let Some((n, tap)) = said {
            if let Some((m, k)) = n { self.say(m, k); }
            if tap { self.log_open = !self.log_open; st::set("log_open", json!(self.log_open)); }
        }
        self.toast(ctx);
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { self.chat.close(); jobs::close(); link::close(); }
}
