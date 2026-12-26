#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! ChatOverlay bản Rust.
#[macro_use]
mod util;
mod app;
mod cookies;
mod dl;
mod ffmpeg;
mod formats;
mod http;
mod jobs;
mod link;
mod proc;
mod settings;
mod srt;
mod studio;
mod taskbar;
mod theme;
mod tracker;
#[cfg(windows)]
mod win;
mod ytdlp;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // Chrome chạy app này để nối với tiện ích: xét trước mọi thứ khác
    if a.first().map(|s| s.starts_with("chrome-extension://")).unwrap_or(false) { return link::native_host(); }
    if a.first().map(|s| s == "--version").unwrap_or(false) { println!("{}", util::VERSION); return; }
    let mut url = None;
    if let Some(s) = a.first().filter(|s| s.to_lowercase().starts_with("chatoverlay:")) {
        url = link::from_uri(s);
        if let Some(u) = &url { if link::send(u) { return; } }
    }
    settings::load();
    util::set_lang(&settings::text("lang", util::guess_lang()));
    app::run(url);
}
