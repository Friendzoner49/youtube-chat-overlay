#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! ChatOverlay bản Rust.
#[macro_use]
mod util;
mod app;
mod assets;
mod chat;
mod chat_tab;
mod cli;
mod cookies;
mod dl;
mod export;
mod feed;
mod ffmpeg;
mod font;
mod formats;
mod http;
mod jobs;
mod link;
mod mov;
mod pil;
mod proc;
mod render;
mod settings;
mod srt;
mod studio;
mod taskbar;
mod theme;
mod update;
mod vtv;

#[cfg(windows)]
mod win;
mod ytdlp;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // Chrome chạy app này để nối với tiện ích: xét trước mọi thứ khác
    if a.first().map(|s| s.starts_with("chrome-extension://")).unwrap_or(false) { return link::native_host(); }
    if a.first().map(|s| s == "--version").unwrap_or(false) { println!("{}", util::VERSION); return; }
    let (mut url, again) = (None, a == ["--restarted"]);
    if let Some(s) = a.first().filter(|s| s.to_lowercase().starts_with("chatoverlay:")) {
        url = link::from_uri(s);
        if let Some(u) = &url { if link::send(u) { return; } }
    }
    settings::load();
    util::set_lang(&settings::text("lang", util::guess_lang()));
    if a.first().map(|s| s == "--subs" || s == "--get").unwrap_or(false) { std::process::exit(cli(&a)); }
    if !a.is_empty() && !again && url.is_none() && !a[0].to_lowercase().starts_with("chatoverlay:") && a != ["--gui"] { console(); std::process::exit(cli::main(&a)); }
    if !link::only(url.as_deref(), again) { return; }
    app::run(url);
}
/// bản Windows không có cửa sổ lệnh riêng: in ra cửa sổ đã gọi nó
fn console() { #[cfg(windows)] unsafe { windows_sys::Win32::System::Console::AttachConsole(u32::MAX); } }
/// ChatOverlay --subs LINK… [--out THƯ_MỤC] [--sub-lang vi] | --get LINK… [--kind both] [--max-height 1080]
fn cli(a: &[String]) -> i32 {
    console();
    let opt = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let subs = a[0] == "--subs";
    let kind = if subs { "subs".to_string() } else { opt("--kind").unwrap_or("both".into()) };
    let dir = std::path::absolute(opt("--out").map(|o| util::expand(&o)).unwrap_or_else(|| settings::dir(if subs { "sub_dir" } else { "video_dir" }))).unwrap_or_default();
    let (h, l) = (opt("--max-height").and_then(|x| x.parse().ok()).unwrap_or(0), opt("--sub-lang").unwrap_or_else(|| settings::text("sub_lang", "vi")));
    let ch: Vec<String> = a.iter().zip(a.iter().skip(1)).filter(|x| x.0 == "--channel").map(|x| x.1.clone()).collect();
    let v: Vec<_> = a.iter().skip(1).filter_map(|x| util::video_id(x)).map(|v| jobs::Job::new(&v, &kind, dir.clone(), h, if l == "goc" { "" } else { &l }, false)).map(|mut j| { j.chans = ch.clone(); j }).collect();
    let v: Vec<_> = if subs { v } else { let t: Vec<_> = a.iter().skip(1).filter_map(|x| vtv::id(x)).map(|i| jobs::Job::new(&i, "vtv", dir.clone(), 0, "", false)).collect(); v.into_iter().chain(t).collect() };
    if v.is_empty() || !["subs", "both", "video", "audio", "all", "all_sep"].contains(&kind.as_str()) { eprintln!("ChatOverlay --subs LINK... [--out DIR] [--sub-lang vi] [--channel @NAME]\nChatOverlay --get LINK... [--kind both|video|audio|all|all_sep] [--max-height 1080] [--out DIR]   (YouTube, VTVGo)"); return 2; }
    let n = jobs::batch(v);
    cookies::sweep();
    (n > 0) as i32
}
