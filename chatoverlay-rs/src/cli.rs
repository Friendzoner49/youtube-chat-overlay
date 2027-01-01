//! Dòng lệnh xuất khung chat, cùng tên tham số với bản Python. / Command line export, same options as the Python app.
use crate::{export::{self, Fail, Opt, Phase, Report}, proc::Ctl, settings as st, util};
use std::{io::Write, sync::Mutex, time::Instant};

const HELP: &str = "ChatOverlay CHAT.live_chat.json|LINK [-o FILE] [--video FILE] [--format prores|ffv1|mov|webm|green|burn] [--style text|bubble|box]
  [--position bottom-left|bottom-right|left|right|top-left|top-right] [--margin-x N] [--margin-y N] [--canvas box|full] [--no-share]
  [--size 1920x1080] [--fps N] [--max-messages N] [--font-size N] [--scale N] [--box-width N] [--box-height N] [--min-gap S] [--anim S]
  [--max-lag S] [--hide-after S] [--max-lines N] [--offset S] [--start T] [--end T] [--no-avatars] [--no-download] [--font FILE]
  [--font-bold FILE] [--ffmpeg DIR] [--work-dir DIR] [--cache-dir DIR] [--download-dir DIR] [--encoder NAME] [--preview T] [--lang vi|en]
  [--ignore-mismatch]
ChatOverlay --subs LINK... [--out DIR] [--sub-lang vi] [--channel @NAME]
ChatOverlay --get LINK... [--kind both|video|audio|all|all_sep] [--max-height 1080] [--out DIR]   (YouTube, VTVGo)
ChatOverlay --version | --check-update | --update";

fn parse(a: &[String]) -> Result<(Opt, Option<f64>, String), String> {
    let (mut o, mut pv, mut dl) = (Opt::default(), None, st::text("download_dir", ""));
    let mut i = 0;
    while i < a.len() {
        let (k, mut v) = match a[i].split_once('=') { Some((k, v)) if k.starts_with("--") => (k.to_string(), Some(v.to_string())), _ => (a[i].clone(), None) };
        i += 1;
        let flag = matches!(k.as_str(), "--no-share" | "--no-avatars" | "--no-download" | "--ignore-mismatch" | "-h" | "--help") || !k.starts_with('-');
        if !flag && v.is_none() { v = a.get(i).cloned(); i += 1; }
        let s = v.unwrap_or_default();
        let bad = || format!("{k} {s}");
        macro_rules! n { ($t:ty) => { s.trim().parse::<$t>().map_err(|_| bad())? }; }
        let pick = |l: &[&str]| if l.contains(&s.as_str()) { Ok(s.clone()) } else { Err(bad()) };
        let time = || if s.trim().is_empty() { Ok(0.0) } else { export::parse_time(&s).ok_or_else(bad) };
        match k.as_str() {
            "-o" | "--output" => o.output = s, "--video" => o.video = s,
            "--format" => o.fmt = pick(&["prores", "ffv1", "mov", "webm", "green", "burn"])?,
            "--style" => o.style = pick(&["text", "bubble", "box"])?,
            "--position" => o.position = pick(&["bottom-left", "bottom-right", "left", "right", "top-left", "top-right"])?,
            "--canvas" => o.full = pick(&["box", "full"])? == "full",
            "--margin-x" => o.margin_x = n!(i32), "--margin-y" => o.margin_y = n!(i32),
            "--size" => { let (w, h) = s.split_once(['x', 'X']).ok_or_else(bad)?; o.size = (w.parse().map_err(|_| bad())?, h.parse().map_err(|_| bad())?); }
            "--fps" => o.fps = n!(f64), "--max-messages" => o.max_messages = n!(usize), "--font-size" => o.font_size = n!(i32), "--scale" => o.scale = n!(f64),
            "--box-width" => o.box_width = n!(i32), "--box-height" => o.box_height = n!(i32), "--min-gap" => o.min_gap = n!(f64), "--anim" => o.anim = n!(f64),
            "--max-lag" => o.max_lag = n!(f64), "--hide-after" => o.hide_after = n!(f64), "--max-lines" => o.max_lines = n!(usize), "--offset" => o.offset = n!(f64),
            "--start" => o.start = time()?, "--end" => o.end = time()?, "--preview" => pv = Some(time()?),
            "--font" => o.font = s, "--font-bold" => o.font_bold = s, "--cache-dir" => o.cache_dir = s, "--download-dir" => dl = s, "--encoder" => o.encoder = s,
            "--ffmpeg" => std::env::set_var("CHAT_OVERLAY_FFMPEG", &s), "--work-dir" => st::override_work(&s), "--temp-dir" => {}
            "--lang" => util::set_lang(&s),
            "--no-share" => o.share = false, "--no-avatars" => o.avatars = false, "--no-download" => o.download = false, "--ignore-mismatch" => o.check_pair = false,
            _ if !k.starts_with('-') && o.chat.is_empty() => o.chat = k,
            _ => return Err(k),
        }
    }
    if o.chat.is_empty() { return Err("CHAT".into()); }
    if o.max_messages == 0 || o.font_size < 1 || o.scale <= 0.0 || o.size.0 < 2 || o.size.1 < 2 { return Err("--max-messages / --font-size / --scale / --size".into()); }
    Ok((o, pv, dl))
}
pub fn main(a: &[String]) -> i32 {
    if a[0] == "--check-update" || a[0] == "--update" {
        use crate::update as up;
        let r = up::latest().and_then(|r| {
            if !up::newer(&r.tag) { println!("{}", t!("App {} đã là bản mới nhất.", "App {} is already the latest version."; util::VERSION)); return Ok(()); }
            println!("{} -> {}  {}", util::VERSION, r.tag, r.page);
            if a[0] == "--update" { up::install(&r, &Ctl::default(), &|_| {})?; println!("OK"); }
            Ok(())
        });
        return match r { Ok(()) => 0, Err(e) => { println!("{} {e}", t!("LỖI:", "ERROR:")); 1 } };
    }
    let (mut o, pv, dl) = match parse(a) { Ok(v) => v, Err(e) => { let help = matches!(e.as_str(), "-h" | "--help"); if !help { eprintln!("? {e}"); } println!("{HELP}"); return if help { 0 } else { 2 }; } };
    let last = Mutex::new(Instant::now());
    let ctl = Ctl::default();
    let rep = Report { log: &|s| println!("\r{s}"), ctl: &ctl, prog: &|p, f| {
        let mut l = last.lock().unwrap();
        if l.elapsed().as_millis() < 500 && f < 1.0 { return; }
        *l = Instant::now();
        print!("\r   {}: {:5.1}%   {}", match p { Phase::Images => "download", Phase::Layout => "layout", Phase::Frames => "frames", Phase::Assemble => "assemble" }, f * 100.0, if f >= 1.0 { "\n" } else { "" });
        let _ = std::io::stdout().flush();
    } };
    let r = (|| {
        if o.chat.starts_with("http") {
            let id = util::video_id(&o.chat).ok_or_else(|| Fail::Err(t!("Hãy dán một link YouTube hợp lệ.", "Please paste a valid YouTube link.")))?;
            let dir = if !dl.trim().is_empty() { util::expand(&dl) } else if let Some(p) = std::path::absolute(util::expand(&o.video)).ok().filter(|_| !o.video.is_empty()).and_then(|p| p.parent().map(|p| p.to_path_buf())) { p } else { std::env::current_dir().unwrap_or_default() };
            o.chat = crate::jobs::chat_only(&id, &dir)?.to_string_lossy().into_owned();
        }
        match pv {
            Some(t) => { let sc = export::scene(&o, true, &rep)?; let p = export::preview_path(&o, t); export::save_png(&export::preview(&o, &sc, t)?, &p)?; (rep.log)(t!("Đã lưu ảnh xem thử: {}", "Preview saved: {}"; p.display())); Ok(()) }
            None => export::run(&o, &rep).map(|_| ()),
        }
    })();
    match r {
        Ok(()) => 0,
        Err(Fail::Stop) => { println!("{}", t!("Đã huỷ.", "Cancelled.")); 1 }
        Err(Fail::Pair(w)) => { println!("\n{} {}\n{w}\n{}", t!("LỖI:", "ERROR:"), t!("File chat và video có vẻ KHÔNG cùng một buổi live:", "The chat file and the video do not seem to be from the same stream:"), t!("Nếu chắc chắn đúng cặp file, chạy lại với --ignore-mismatch.", "If you are sure the files belong together, run again with --ignore-mismatch.")); 1 }
        Err(Fail::Err(e)) => { println!("\n{} {e}", t!("LỖI:", "ERROR:")); 1 }
    }
}
