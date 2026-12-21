// PewPew Tracker: quản lý tiến độ cắt talkshow theo ngày. Không tải video, không xoá tệp.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod disk;
mod server;
mod store;
mod tt;
mod ui;
mod update;
mod util;
mod web;
mod youtube;
mod ytdl;

use std::path::PathBuf;
use std::sync::OnceLock;

pub struct Config {
    pub exe_dir: PathBuf,
    pub token: String,
}

static CONFIG: OnceLock<Config> = OnceLock::new();

pub fn config() -> &'static Config {
    CONFIG.get().expect("config")
}

fn main() {
    util::init_log();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let _ = CONFIG.set(Config { exe_dir, token: util::random_token() });
    store::load();
    let addr = server::start();
    let url = format!("http://{}/?t={}", addr, config().token);
    util::log(&format!("listening {url}"));
    youtube::sync_on_start();
    update::cleanup_old();
    ui::run(&url);
    shutdown();
}

pub fn shutdown() {
    ytdl::cancel();
    store::flush();
}
