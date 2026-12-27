//! Cả quy trình xuất khung chat: đọc chat → dàn trang → vẽ khung hình trên nhiều nhân → đưa thẳng vào ffmpeg.
//! The chat export pipeline. Frames go straight into ffmpeg through a pipe, no temp PNGs.
use crate::{assets::Assets, chat::{self, Msg, Run}, ffmpeg, mov, pil::Img, proc::{self, Ctl}, render::*, settings as st, util::*};
use std::{collections::{BTreeMap, HashMap}, io::{Read, Write}, path::{Path, PathBuf}, process::Stdio, sync::{atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed}, Arc, Condvar, Mutex}};

#[derive(Clone, Debug)]
pub struct Opt {
    pub chat: String, pub output: String, pub video: String, pub fmt: String, pub style: String, pub position: String, pub full: bool, pub share: bool,
    pub size: (i32, i32), pub fps: f64, pub max_messages: usize, pub font_size: i32, pub scale: f64, pub box_width: i32, pub box_height: i32, pub margin_x: i32, pub margin_y: i32,
    pub min_gap: f64, pub anim: f64, pub max_lag: f64, pub hide_after: f64, pub max_lines: usize, pub offset: f64, pub start: f64, pub end: f64,
    pub avatars: bool, pub download: bool, pub font: String, pub font_bold: String, pub cache_dir: String, pub encoder: String, pub check_pair: bool,
}
impl Default for Opt {
    fn default() -> Opt {
        Opt { chat: String::new(), output: String::new(), video: String::new(), fmt: "prores".into(), style: "text".into(), position: "bottom-left".into(), full: false, share: true,
            size: (1920, 1080), fps: 0.0, max_messages: 10, font_size: 22, scale: 1.0, box_width: 440, box_height: 0, margin_x: 40, margin_y: 40, min_gap: 0.1, anim: 0.12, max_lag: 1.0,
            hide_after: 0.0, max_lines: 4, offset: 0.0, start: 0.0, end: 0.0, avatars: true, download: true, font: String::new(), font_bold: String::new(), cache_dir: String::new(), encoder: "auto".into(), check_pair: true }
    }
}
#[derive(Debug)]
pub enum Fail { Stop, Pair(String), Err(String) }
impl From<String> for Fail { fn from(s: String) -> Fail { Fail::Err(s) } }
/// Nơi báo tiến độ: (giai đoạn, 0..1) và nhật ký
pub struct Report<'a> { pub log: &'a (dyn Fn(String) + Sync), pub prog: &'a (dyn Fn(Phase, f64) + Sync), pub ctl: &'a Ctl }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase { Images, Layout, Frames, Assemble }

pub fn parse_time(s: &str) -> Option<f64> {
    let s = s.trim();
    let mut v = 0.0;
    for p in s.trim_start_matches('-').split(':') { v = v * 60.0 + p.trim().parse::<f64>().ok()?; }
    Some(if s.starts_with('-') { -v } else { v })
}
fn tag(s: f64) -> String { let s = s.round() as i64; format!("{}h{:02}m{:02}s", s / 3600, s % 3600 / 60, s % 60) }
fn exts(fmt: &str) -> &'static [&'static str] { match fmt { "webm" => &["webm"], "ffv1" => &["mov", "mkv"], "green" => &["mp4", "mov", "mkv"], "burn" => &["mp4", "mkv", "mov"], _ => &["mov"] } }
/// Tên tự đặt cạnh file chat; tên không kèm thư mục thì cũng lưu cạnh file chat
pub fn output(o: &Opt) -> PathBuf {
    let chat = std::path::absolute(expand(&o.chat)).unwrap_or_else(|_| expand(&o.chat));
    let dir = chat.parent().unwrap_or(Path::new(".")).to_path_buf();
    let name = chat.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let cut = |s: &str, e: &str| if s.to_lowercase().ends_with(e) { s[..s.len() - e.len()].to_string() } else { s.into() };
    let base = cut(&cut(&cut(&name, ".json"), ".live_chat"), "_live_chat");
    let mut suf = match o.fmt.as_str() { "burn" => "_chat_burned", "green" => "_chat_green", _ => "_chat_overlay" }.to_string();
    if o.start > 0.0 || o.end > 0.0 { suf += &format!("_{}-{}", tag(o.start), if o.end > 0.0 { tag(o.end) } else { "end".into() }); }
    let auto = format!("{base}{suf}.{}", exts(&o.fmt)[0]);
    let given = o.output.trim().trim_matches('"');
    let mut p = if given.is_empty() { dir.join(auto) } else {
        let p = dir.join(expand(given));
        if p.is_dir() || given.ends_with(['/', '\\']) { p.join(auto) } else { std::path::absolute(&p).unwrap_or(p) }
    };
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !exts(&o.fmt).contains(&ext.as_str()) { let mut s = p.into_os_string(); s.push("."); s.push(exts(&o.fmt)[0]); p = s.into(); }
    p
}
fn check_writable(p: &Path) -> Result<(), String> {
    let d = p.parent().unwrap_or(Path::new("."));
    let _ = std::fs::create_dir_all(d);
    if !writable(d) { return Err(t!("Không ghi được vào thư mục: {}. Hãy chọn thư mục khác ở ô Lưu thành.", "Cannot write to folder: {}. Please choose another folder in Save as."; d.display())); }
    if p.exists() && std::fs::OpenOptions::new().append(true).open(p).is_err() {
        return Err(t!("File đích đang bị chương trình khác mở (ví dụ DaVinci): {}. Hãy đóng nó hoặc đặt tên khác.", "The output file is open in another program (e.g. DaVinci): {}. Close it or pick another name."; p.display()));
    }
    Ok(())
}

// ---------------------------------------------------------------- font
fn font_dirs() -> Vec<PathBuf> {
    let mut d = vec![app_dir().join("fonts")];
    if cfg!(windows) { d.push(PathBuf::from(std::env::var("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts")); }
    else { d.extend(["/System/Library/Fonts/Supplemental", "/Library/Fonts", "/System/Library/Fonts", "/usr/share/fonts/truetype/roboto/unhinted/RobotoTTF", "/usr/share/fonts/truetype/roboto/hinted", "/usr/share/fonts/truetype/noto",
        "/usr/share/fonts/noto", "/usr/share/fonts/truetype/liberation", "/usr/share/fonts/truetype/dejavu", "/usr/share/fonts/TTF"].map(PathBuf::from)); }
    d
}
fn find_font(names: &[&str]) -> Option<PathBuf> {
    let dirs = font_dirs();
    names.iter().find_map(|n| dirs.iter().enumerate().find_map(|(i, d)| { let p = d.join(n); ((i == 0 || !n.starts_with("BeVietnam")) && p.is_file()).then_some(p) }))
}
pub fn fonts(o: &Opt, log: &dyn Fn(String)) -> FontSet {
    let user = |s: &str| Some(expand(s)).filter(|p| !s.trim().is_empty() && p.is_file());
    let reg = user(&o.font).or_else(|| find_font(&["Roboto-Regular.ttf", "NotoSans-Regular.ttf", "BeVietnamPro-Regular.ttf", "segoeui.ttf", "arial.ttf", "Arial.ttf", "Arial Unicode.ttf", "LiberationSans-Regular.ttf", "DejaVuSans.ttf"]));
    let bold = user(&o.font_bold).or_else(|| find_font(&["Roboto-Medium.ttf", "Roboto-Bold.ttf", "NotoSans-SemiBold.ttf", "NotoSans-Bold.ttf", "BeVietnamPro-SemiBold.ttf", "seguisb.ttf", "segoeuib.ttf", "arialbd.ttf", "Arial Bold.ttf", "LiberationSans-Bold.ttf", "DejaVuSans-Bold.ttf"])).or(reg.clone());
    let read = |p: &Option<PathBuf>| p.as_ref().and_then(|p| std::fs::read(p).ok()).map(Arc::new);
    let name = |p: &Option<PathBuf>| p.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if reg.is_some() { log(format!("  Font: {} / {}", name(&reg), name(&bold))); } else { log(t!("  ! Không tìm thấy font hệ thống, chữ có dấu có thể lỗi. Dùng --font để chỉ định file .ttf", "  ! No system font found, accented characters may break. Use --font to pick a .ttf file")); }
    let built = || Arc::new(eframe::egui::FontDefinitions::default().font_data["Ubuntu-Light"].font.to_vec());
    let r = read(&reg).unwrap_or_else(built);
    FontSet { bold: if bold == reg { r.clone() } else { read(&bold).unwrap_or_else(|| r.clone()) }, reg: r, emoji: read(&find_font(&["seguiemj.ttf", "Apple Color Emoji.ttc", "NotoColorEmoji.ttf"])) }
}

// ---------------------------------------------------------------- cảnh đã dàn trang
pub struct Scene { pub msgs: Vec<Msg>, pub look: Look, pub geo: Geometry, pub fonts: FontSet, pub assets: Arc<Assets>, pub frame: Frame, pub line: Timeline, pub cw: i32, pub ch: i32, pub bx: i32, pub by: i32, pub fps: f64, pub vdur: f64 }
impl Scene {
    pub fn renderer(&self) -> Result<Renderer, String> { Renderer::new(&self.look, &self.geo, &self.fonts, self.assets.clone()) }
}
pub fn work_dir() -> Result<PathBuf, String> {
    let w = st::work();
    if writable(&w.join("temp")) { Ok(w) } else { Err(t!("Không dùng được thư mục làm việc: {}. Kiểm tra ổ đĩa còn cắm, còn chỗ, hoặc chọn thư mục khác.", "Cannot use the work folder: {}. Check that the drive is connected and has space, or pick another folder."; w.display())) }
}
pub fn scene(o: &Opt, preview: bool, r: &Report) -> Result<Scene, Fail> {
    let log = |s: String| (r.log)(s);
    let chat_p = expand(&o.chat);
    if o.chat.trim().is_empty() || !chat_p.is_file() { return Err(t!("Không tìm thấy file chat JSON.", "Chat JSON file not found.").into()); }
    if !preview { ffmpeg::exe()?; }
    if o.fmt == "burn" && o.video.trim().is_empty() { return Err(t!("Chế độ ghép thẳng vào video cần chọn file video.", "Burn into video mode needs a video file.").into()); }
    let work = work_dir()?;
    log(t!("   Thư mục làm việc: {} (còn trống {:.0} GB)", "   Work folder: {} ({:.0} GB free)"; work.display(), free_space(&work).unwrap_or(0) as f64 / 1e9));
    log(t!("1) Đọc file chat…", "1) Reading chat file…"));
    let (mut msgs, gone) = chat::load(&chat_p, &log)?;
    if msgs.is_empty() { return Err(t!("File không có tin nhắn chat nào đọc được.", "No readable chat messages in this file.").into()); }
    let mut kinds: Vec<(&str, usize)> = vec![];
    for m in &msgs { let k = match m.kind { chat::Kind::Text => "text", chat::Kind::Paid => "paid", chat::Kind::Sticker => "sticker", chat::Kind::Member => "member" };
        match kinds.iter_mut().find(|x| x.0 == k) { Some(x) => x.1 += 1, None => kinds.push((k, 1)) } }
    let kinds = kinds.iter().map(|(k, n)| format!("{k}: {n}")).collect::<Vec<_>>().join(", ");
    log(t!("   {} tin ({})", "   {} messages ({})"; msgs.len(), kinds) + &if gone > 0 { t!(", đã bỏ {} tin bị xoá", ", {} deleted messages removed"; gone) } else { String::new() });
    let ((mut cw, mut ch), mut vfps, mut vdur) = (o.size, 0.0, 0.0);
    if !o.video.trim().is_empty() {
        let v = expand(&o.video);
        if !v.is_file() { return Err(t!("Không tìm thấy file video.", "Video file not found.").into()); }
        if find_tool("ffprobe").is_some() {
            (cw, ch, vfps, vdur) = ffmpeg::probe(&v)?;
            log(t!("   Video: {}x{}, {:.3} fps, dài {}", "   Video: {}x{}, {:.3} fps, length {}"; cw, ch, vfps, chat::tenths(vdur)));
        } else { log(t!("  ! Không có ffprobe, dùng kích thước mặc định", "  ! ffprobe not found, using the default size")); }
        if o.check_pair {
            let why = chat::mismatch(&o.chat, &o.video, &msgs, vdur);
            if !why.is_empty() { return Err(Fail::Pair(why.join("\n"))); }
        }
    }
    let fps = if o.fps > 0.0 { o.fps } else if vfps > 0.0 { vfps } else { 30.0 };
    let (late, early) = chat::schedule(&mut msgs, o.min_gap, o.anim, o.max_lag, o.offset);
    log(t!("   Xếp hàng xong: tối đa {} tin/khung, mỗi tin cách nhau ≥ {:.2}s, lệch lớn nhất do dồn tin: muộn {:.2}s / sớm {:.2}s", "   Queued: up to {} messages on screen, ≥ {:.2}s apart, max shift caused by bursts: late {:.2}s / early {:.2}s"; o.max_messages, o.min_gap, late, early));
    let style = match o.style.as_str() { "bubble" => Style::Bubble, "box" => Style::Panel, _ => Style::Text };
    let look = Look { style, font_size: o.font_size, scale: o.scale, box_width: o.box_width, margin_x: o.margin_x, margin_y: o.margin_y, max_lines: o.max_lines, avatars: o.avatars };
    let g = Geometry::new(&look, ch);
    log(t!("2) Tải avatar / emoji…", "2) Fetching avatars / emoji…"));
    let assets = Arc::new(Assets::new(if o.cache_dir.is_empty() { work.join("cache") } else { expand(&o.cache_dir) }));
    let mut urls = vec![];
    for m in &msgs {
        if o.avatars { urls.push(m.avatar.clone()); }
        for r in &m.runs { if let Run::Emoji { url, .. } = r { urls.push(url.clone()); } }
        urls.extend([m.badge.clone(), m.sticker.clone()]);
    }
    let (a, b) = assets.prefetch(urls, o.download, r.ctl, &log, &|f| (r.prog)(Phase::Images, f));
    if r.ctl.stop() { return Err(Fail::Stop); }
    log(t!("   Ảnh sẵn sàng: {}/{}", "   Images ready: {}/{}"; a, b));
    let fonts = fonts(o, &log);
    log(t!("3) Dàn trang tin nhắn…", "3) Laying out messages…"));
    let heights = heights(&msgs, &look, &g, &fonts, &assets, r)?;
    // chiều cao khung: đủ chứa trọn max_messages tin trong 95% thời gian
    let win = o.max_messages.max(1);
    let mut s = 0i64;
    let mut sums: Vec<i64> = heights.iter().enumerate().map(|(i, &h)| { s += h as i64; if i >= win { s -= heights[i - win] as i64; } s + g.spacing as i64 * ((i + 1).min(win) as i64 - 1) }).collect();
    sums.sort_unstable();
    let best = sums[(sums.len() - 1).min((sums.len() as f64 * 0.95) as usize)] as i32;
    let mut bh = best + 2 * g.panel_pad + g.fade_h;
    if o.box_height > 0 { bh = crate::pil::pyround(o.box_height as f64 * g.s); }
    if o.full || o.fmt == "burn" { bh = bh.min(ch - 2 * g.margin_y); }
    bh = (bh.div_euclid(2) * 2).max(2);
    let bw = g.box_w;
    let p = o.position.as_str();
    let bx = if p.contains("left") { g.margin_x } else if p.contains("right") { cw - bw - g.margin_x } else { (cw - bw).div_euclid(2) }.max(0);
    let by = if p.starts_with("top") { g.margin_y } else if p.starts_with("bottom") { ch - bh - g.margin_y } else { (ch - bh).div_euclid(2) }.max(0);
    log(t!("   Khung chat {}x{}px tại ({},{}) trên khung hình {}x{}", "   Chat box {}x{}px at ({},{}) on a {}x{} frame"; bw, bh, bx, by, cw, ch));
    if !o.full && o.fmt != "burn" && !preview {
        let (x, y) = (crate::pil::pyround(bx as f64 + bw as f64 / 2.0 - cw as f64 / 2.0), crate::pil::pyround(ch as f64 / 2.0 - (by as f64 + bh as f64 / 2.0)));
        log(t!("   DaVinci: Inspector → Retime and Scaling → Scaling = Crop (giữ nguyên kích thước, nét 1:1),", "   DaVinci: Inspector → Retime and Scaling → Scaling = Crop (keeps 1:1 pixels, sharpest),"));
        log(t!("            rồi Transform → Position X = {}, Y = {} (timeline {}x{}) để đặt đúng vị trí đã chọn", "            then Transform → Position X = {}, Y = {} (timeline {}x{}) to place it where you chose"; x, y, cw, ch));
    }
    let line = Timeline::new(msgs.iter().map(|m| m.show).collect(), heights, o.anim.max(0.0), g.spacing, win, o.hide_after);
    Ok(Scene { frame: Frame::new(&g, style, bh), msgs, look, geo: g, fonts, assets, line, cw, ch, bx, by, fps, vdur })
}
pub fn cores() -> usize {
    std::env::var("CHAT_OVERLAY_WORKERS").ok().and_then(|v| v.parse().ok()).filter(|&n| n > 0).unwrap_or_else(|| std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).saturating_sub(1).clamp(1, 16))
}
fn heights(msgs: &[Msg], look: &Look, g: &Geometry, fonts: &FontSet, assets: &Arc<Assets>, r: &Report) -> Result<Vec<i32>, Fail> {
    let n = if msgs.len() < 500 { 1 } else { cores() };
    let each = msgs.len().div_ceil(n);
    let done = AtomicUsize::new(0);
    let mut out = vec![0; msgs.len()];
    std::thread::scope(|s| {
        let hs: Vec<_> = msgs.chunks(each).zip(out.chunks_mut(each)).map(|(m, o)| { let done = &done; s.spawn(move || {
            let mut rd = Renderer::new(look, g, fonts, assets.clone())?;
            for (m, o) in m.iter().zip(o) {
                *o = rd.render(m, false).h;
                let d = done.fetch_add(1, Relaxed);
                if d % 200 == 0 { if r.ctl.stop() { return Err(Fail::Stop); } (r.prog)(Phase::Layout, d as f64 / msgs.len() as f64); }
            }
            Ok(())
        }) }).collect();
        hs.into_iter().try_for_each(|h| h.join().unwrap_or_else(|_| Err(Fail::Err("layout".into()))))
    })?;
    Ok(out)
}

/// Ảnh xem thử tại giây t, trên nền là khung hình thật của video (hoặc ô caro) / the preview picture
pub fn preview(o: &Opt, sc: &Scene, t: f64) -> Result<Img, String> {
    let img = sc.frame.compose(&sc.line.key(t), &mut sc.renderer()?, &sc.msgs, &MsgCache::new(64));
    let back = if o.video.trim().is_empty() { None } else { ffmpeg::frame_at(&expand(&o.video), t) }.filter(|i| (i.width() as i32, i.height() as i32) == (sc.cw, sc.ch));
    let mut bg = match back { Some(i) => Img { w: sc.cw, h: sc.ch, p: i.into_raw() }, None => {
        let mut b = Img::filled(sc.cw, sc.ch, [60, 60, 60, 255]);
        let s = ((24.0 * sc.geo.s) as i32).max(8);
        let mut p = crate::pil::PenC(&mut b, [150, 150, 150, 255]);
        for y in (0..sc.ch).step_by(s as usize) { for x in (y / s % 2 * s..sc.cw).step_by(2 * s as usize) { crate::pil::rect(&mut p, [x, y, x + s - 1, y + s - 1].map(|v| v as f64)); } }
        b
    } };
    bg.over(&img, sc.bx, sc.by, 255);
    Ok(bg)
}
pub fn preview_path(o: &Opt, t: f64) -> PathBuf { let p = output(o); let s = p.file_stem().unwrap_or_default().to_string_lossy().into_owned(); p.with_file_name(format!("{s}_preview_{}s.png", t as i64)) }
pub fn save_png(i: &Img, p: &Path) -> Result<(), String> {
    check_writable(p)?;
    let rgb: Vec<u8> = i.p.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect();
    image::RgbImage::from_raw(i.w as u32, i.h as u32, rgb).ok_or("png")?.save_with_format(p, image::ImageFormat::Png).map_err(|e| e.to_string())
}

/// phân số gần nhất có mẫu ≤ 1001 (như Fraction.limit_denominator) / closest fraction for the frame rate
fn rate(f: f64) -> String {
    let (mut p0, mut q0, mut p1, mut q1) = (0i64, 1i64, 1i64, 0i64);
    let mut x = f;
    loop {
        let a = x.floor() as i64;
        let q2 = q0 + a * q1;
        if q2 > 1001 { break; }
        (p0, q0, p1, q1) = (p1, q1, p0 + a * p1, q2);
        if (x - a as f64).abs() < 1e-9 { return format!("{p1}/{q1}"); }
        x = 1.0 / (x - a as f64);
    }
    let k = (1001 - q0) / q1;
    let (a, b) = ((p0 + k * p1, q0 + k * q1), (p1, q1));
    let d = |v: (i64, i64)| (v.0 as f64 / v.1 as f64 - f).abs();
    let r = if d(b) <= d(a) { b } else { a };
    format!("{}/{}", r.0, r.1)
}

const PRORES: [&str; 12] = ["-c:v", "prores_ks", "-profile:v", "4444xq", "-pix_fmt", "yuva444p10le", "-alpha_bits", "16", "-vendor", "apl0", "-qscale:v", "2"];
const FFV1: [&str; 10] = ["-c:v", "ffv1", "-level", "3", "-pix_fmt", "bgra", "-slices", "16", "-g", "1"];

pub fn run(o: &Opt, r: &Report) -> Result<PathBuf, Fail> {
    let t0 = std::time::Instant::now();
    let log = |s: String| (r.log)(s);
    let out = output(o);
    if !o.chat.trim().is_empty() { check_writable(&out)?; }
    let sc = scene(o, false, r)?;
    let start = o.start.max(0.0);
    let end = if o.end > start { o.end } else if sc.vdur > 0.0 { sc.vdur } else { sc.line.shows.last().unwrap() + 10.0 };
    let n = (((end - start) * sc.fps).round_ties_even() as i64).max(1) as usize;
    log(t!("4) Dựng khung hình: {} → {} ({} frame @ {}fps)…", "4) Rendering frames: {} → {} ({} frames @ {}fps)…"; chat::tenths(start), chat::tenths(end), n, format!("{:.3}", sc.fps).trim_end_matches('0').trim_end_matches('.')));
    let shared = o.share && matches!(o.fmt.as_str(), "prores" | "ffv1");
    // khung giống nhau chỉ vẽ một lần; khi dùng chung dữ liệu thì cả tệp mỗi khung chỉ nén một lần
    let (mut keys, mut reps, mut order): (Vec<Key>, Vec<u32>, Vec<u32>) = (vec![], vec![], vec![]);
    let mut ids: HashMap<Key, u32> = HashMap::new();
    for i in 0..n {
        let k = sc.line.key(start + i as f64 / sc.fps);
        if shared { let id = *ids.entry(k).or_insert_with_key(|k| { keys.push(k.clone()); reps.push(1); keys.len() as u32 - 1 }); order.push(id); }
        else if keys.last() == Some(&k) { *reps.last_mut().unwrap() += 1; } else { keys.push(k); reps.push(1); }
        if i % 20000 == 0 && r.ctl.stop() { return Err(Fail::Stop); }
    }
    drop(ids);
    log(t!("   {} khung hình khác nhau, vẽ trên {} nhân CPU", "   {} unique frames, drawn on {} CPU cores"; keys.len(), cores()));
    log(t!("   Lưu thành: {}", "   Output: {}"; out.display()));
    if shared { log(t!("   Chỉ nén {} khung khác nhau thay vì {} khung (nhanh hơn ~{:.0} lần), rồi ghép thành MOV đủ khung", "   Encoding only {} distinct frames instead of {} (~{:.0}x less work), then building a full-length MOV"; keys.len(), n, n as f64 / keys.len() as f64)); }
    log(t!("5) Mã hoá video bằng ffmpeg…", "5) Encoding video with ffmpeg…"));
    let fr = rate(sc.fps);
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let mut a: Vec<std::ffi::OsString> = vec![];
    let push = |a: &mut Vec<std::ffi::OsString>, v: Vec<String>| a.extend(v.into_iter().map(Into::into));
    push(&mut a, s(&["-y", "-hide_banner", "-loglevel", "error", "-nostats"]));
    if o.fmt == "burn" {
        push(&mut a, s(&["-hwaccel", "auto"]));
        if start > 0.0 { push(&mut a, vec!["-ss".into(), format!("{start:.3}")]); }
        push(&mut a, vec!["-t".into(), format!("{:.3}", end - start), "-i".into()]);
        a.push(expand(&o.video).into());
    }
    push(&mut a, vec!["-f".into(), "rawvideo".into(), "-pix_fmt".into(), "rgba".into(), "-s".into(), format!("{}x{}", sc.frame.w, sc.frame.h), "-framerate".into(), fr.clone(), "-i".into(), "pipe:0".into()]);
    let pad = if o.full { format!("format=rgba,pad={}:{}:{}:{}:color=black@0", sc.cw, sc.ch, sc.bx, sc.by) } else { "format=rgba".into() };
    match o.fmt.as_str() {
        "green" | "burn" => {
            let e = ffmpeg::pick_encoder(&o.encoder, &log);
            log(t!("   Bộ mã hoá: {}", "   Encoder: {}"; e) + &if e.starts_with("lib") { t!("  (CPU, sẽ chậm với video dài)", "  (CPU, slow for long videos)") } else { "  (GPU)".into() });
            if o.fmt == "green" {
                let (w, h, x, y) = if o.full { (sc.cw, sc.ch, sc.bx, sc.by) } else { (sc.frame.w, sc.frame.h, 0, 0) };
                push(&mut a, vec!["-f".into(), "lavfi".into(), "-i".into(), format!("color=c=0x00FF00:s={w}x{h}:r={fr}"), "-filter_complex".into(), format!("[0:v]format=rgba[ov];[1:v][ov]overlay={x}:{y}:shortest=1,format=yuv420p[v]"), "-map".into(), "[v]".into()]);
            } else { push(&mut a, vec!["-filter_complex".into(), format!("[1:v]format=rgba[ov];[0:v][ov]overlay={}:{}:eof_action=pass,format=yuv420p[v]", sc.bx, sc.by), "-map".into(), "[v]".into(), "-map".into(), "0:a?".into()]); }
            push(&mut a, vec!["-c:v".into(), e.clone()]);
            push(&mut a, s(ffmpeg::encoder_args(&e)));
            if o.fmt == "burn" { push(&mut a, s(&["-c:a", "copy"])); }
            push(&mut a, s(&["-movflags", "+faststart"]));
        }
        f => {
            push(&mut a, vec!["-vf".into(), pad]);
            match f {
                "prores" => push(&mut a, s(&PRORES)),
                "ffv1" => push(&mut a, s(&FFV1)),
                "mov" => push(&mut a, vec!["-c:v".into(), "qtrle".into(), "-pix_fmt".into(), "argb".into(), "-g".into(), format!("{:.0}", sc.fps * 10.0)]),
                _ => push(&mut a, s(&["-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p", "-crf", "30", "-b:v", "0", "-deadline", "realtime", "-cpu-used", "8", "-row-mt", "1", "-auto-alt-ref", "0"])),
            }
            if shared { push(&mut a, s(&["-f", "mov"])); }
        }
    }
    let part = out.with_extension(format!("partial.{}", if shared { "mov".into() } else { out.extension().unwrap_or_default().to_string_lossy().into_owned() }));
    a.push(part.clone().into());
    let res = encode(&sc, &keys, &reps, a, r).and_then(|_| {
        if shared { log(t!("   Ghép MOV hoàn chỉnh…", "   Building the final MOV…")); (r.prog)(Phase::Assemble, 0.0); mov::share(&part, &order)?; }
        std::fs::rename(&part, &out).map_err(|e| Fail::Err(format!("{}: {e}", out.display())))
    });
    if res.is_err() { let _ = std::fs::remove_file(&part); }
    res?;
    let mb = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0) as f64 / 1e6;
    log(t!("XONG ✔  {}  ({:.1} MB, mất {:.0}s)", "DONE ✔  {}  ({:.1} MB, took {:.0}s)"; out.display(), mb, t0.elapsed().as_secs_f64()));
    if start > 0.0 { log(t!("   Lưu ý: file này bắt đầu từ mốc {} của buổi live, đặt nó khớp với đoạn video tương ứng.", "   Note: this file starts at {} of the stream, line it up with the matching part of your footage."; chat::tenths(start))); }
    Ok(out)
}

/// Các luồng vẽ khung hình theo từng nhóm, một luồng đưa vào ffmpeg đúng thứ tự
fn encode(sc: &Scene, keys: &[Key], reps: &[u32], args: Vec<std::ffi::OsString>, r: &Report) -> Result<(), Fail> {
    let mut c = proc::command(&ffmpeg::exe()?);
    c.args(&args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut p = proc::spawn(&mut c).map_err(|e| e.to_string())?;
    let (mut inp, mut err) = (p.stdin.take().unwrap(), p.stderr.take().unwrap());
    let workers = cores().min(keys.len().div_ceil(8)).max(1);
    let bytes = (sc.frame.w * sc.frame.h * 4) as usize;
    let chunk = ((256 << 20) / bytes.max(1) / (workers * 3)).clamp(1, 16);
    let (next, over) = (AtomicUsize::new(0), AtomicBool::new(false));
    let (slots, wake) = (Mutex::new((BTreeMap::<usize, Result<Vec<Img>, String>>::new(), 0usize)), Condvar::new()); // (đã vẽ, nhóm đang ghi)
    let cache = MsgCache::new(sc.line_cap() + workers * 16);
    let total: u64 = reps.iter().map(|&n| n as u64).sum();
    let p = Mutex::new(p);
    let res = std::thread::scope(|s| {
        let tail = s.spawn(move || { let mut b = vec![]; let _ = err.read_to_end(&mut b); String::from_utf8_lossy(&b).into_owned() });
        // ffmpeg có thể ngồi chờ hoặc treo: nút Huỷ vẫn phải dừng được nó
        s.spawn(|| while !over.load(Relaxed) { if r.ctl.stop() { let _ = p.lock().unwrap().kill(); break; } std::thread::sleep(std::time::Duration::from_millis(60)); });
        for _ in 0..workers { s.spawn(|| {
            let mut rd = sc.renderer();
            loop {
                let i = next.fetch_add(1, Relaxed);
                if i * chunk >= keys.len() { break; }
                { let mut g = slots.lock().unwrap(); while i >= g.1 + workers * 2 && !over.load(Relaxed) { g = wake.wait(g).unwrap(); } }
                if over.load(Relaxed) { break; }
                let v = match &mut rd { Ok(rd) => Ok(keys[i * chunk..keys.len().min((i + 1) * chunk)].iter().map(|k| sc.frame.compose(k, rd, &sc.msgs, &cache)).collect()), Err(e) => Err(e.clone()) };
                slots.lock().unwrap().0.insert(i, v);
                wake.notify_all();
            }
        }); }
        let mut feed = || -> Result<(), Fail> {
            let mut done = 0u64;
            for i in 0..keys.len().div_ceil(chunk) {
                let v = { let mut g = slots.lock().unwrap(); loop { if r.ctl.stop() { return Err(Fail::Stop); } if let Some(v) = g.0.remove(&i) { g.1 = i + 1; break v; } g = wake.wait_timeout(g, std::time::Duration::from_millis(200)).unwrap().0; } };
                wake.notify_all();
                for (j, im) in v?.iter().enumerate() {
                    for _ in 0..reps[i * chunk + j] { if r.ctl.stop() { return Err(Fail::Stop); } inp.write_all(&im.p).map_err(|e| Fail::Err(e.to_string()))?; done += 1; }
                }
                (r.prog)(Phase::Frames, done as f64 / total as f64);
            }
            Ok(())
        };
        let fed = feed();
        drop(inp);
        { let _g = slots.lock().unwrap(); if fed.is_err() { over.store(true, Relaxed); let _ = p.lock().unwrap().kill(); } }
        wake.notify_all();
        let st = loop { let t = p.lock().unwrap().try_wait(); match t { Ok(Some(s)) => break s.success(), Ok(None) => std::thread::sleep(std::time::Duration::from_millis(15)), Err(_) => break false } };
        { let _g = slots.lock().unwrap(); over.store(true, Relaxed); }
        wake.notify_all();
        let e = tail.join().unwrap_or_default();
        if r.ctl.stop() { return Err(Fail::Stop); }
        let n = e.trim().chars().count();
        let e: String = e.trim().chars().skip(n.saturating_sub(1500)).collect();
        if st && fed.is_ok() { return Ok(()); }
        if e.is_empty() { fed?; }
        Err(Fail::Err(t!("ffmpeg báo lỗi: {}", "ffmpeg failed: {}"; e)))
    });
    res
}
impl Scene { fn line_cap(&self) -> usize { 2 * self.line.max_shown() + 8 } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ty_le_khung() {
        for (f, s) in [(60.0, "60/1"), (59.94005994005994, "60000/1001"), (23.976023976023978, "24000/1001"), (29.97, "2997/100"), (25.0, "25/1")] { assert_eq!(rate(f), s); }
    }
    #[test]
    fn dat_ten() {
        let d = std::env::temp_dir().join("a");
        let mut o = Opt { chat: d.join("b.live_chat.json").to_string_lossy().into_owned().into(), ..Default::default() };
        assert_eq!(output(&o), d.join("b_chat_overlay.mov"));
        o.start = 65.0; o.fmt = "burn".into();
        assert_eq!(output(&o), d.join("b_chat_burned_0h01m05s-end.mp4"));
        o.output = "x.avi".into();
        assert_eq!(output(&o), d.join("x.avi.mp4"));
        assert_eq!(parse_time("1:02:03.5"), Some(3723.5));
    }
}
