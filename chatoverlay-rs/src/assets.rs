//! Avatar, emoji, huy hiệu: tải một lần, để trong thư mục cache (cùng tên tệp với app cũ nên dùng lại được).
//! Image cache; same file names as the Python app, so an existing cache keeps working.
use crate::{http, pil::Img, proc::Ctl};
use sha1::{Digest, Sha1};
use std::{path::PathBuf, sync::atomic::{AtomicUsize, Ordering::Relaxed}};

pub struct Assets { dir: PathBuf }
enum Got { Yes, Bad, Offline }

impl Assets {
    pub fn new(dir: PathBuf) -> Assets { let _ = std::fs::create_dir_all(&dir); Assets { dir } }
    fn path(&self, url: &str) -> PathBuf { self.dir.join(format!("{}.img", Sha1::digest(url.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>())) }
    pub fn open(&self, url: &str) -> Option<Img> {
        let b = std::fs::read(self.path(url)).ok()?;
        let i = image::load_from_memory(&b).ok()?.to_rgba8();
        Some(Img { w: i.width() as i32, h: i.height() as i32, p: i.into_raw() })
    }
    fn fetch(&self, a: &ureq::Agent, url: &str) -> Got {
        let mut r = match a.get(url).call() { Ok(r) => r, Err(_) => return Got::Offline };
        if !r.status().is_success() { return Got::Bad; }
        let Ok(b) = r.body_mut().with_config().limit(20 << 20).read_to_vec() else { return Got::Offline };
        if image::ImageReader::new(std::io::Cursor::new(&b)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok()).is_none() { return Got::Bad; }
        if crate::util::write_atomic(&self.path(url), &b).is_ok() { Got::Yes } else { Got::Bad }
    }
    /// Tải những ảnh chưa có, 16 ảnh một lúc. Trả về (có, tổng).
    pub fn prefetch(&self, urls: Vec<String>, on: bool, ctl: &Ctl, log: &dyn Fn(String), prog: &(dyn Fn(f64) + Sync)) -> (usize, usize) {
        let mut seen = std::collections::HashSet::new();
        // emoji thường là .svg: không đọc được, luôn vẽ bằng font emoji của máy nên khỏi tải / standard emoji are SVG, drawn with the system font
        let urls: Vec<_> = urls.into_iter().filter(|u| u.starts_with("http") && !u.ends_with(".svg") && seen.insert(u.clone())).collect();
        let todo: Vec<_> = urls.iter().filter(|u| std::fs::metadata(self.path(u)).map(|m| m.len() == 0).unwrap_or(true)).collect();
        let have = urls.len() - todo.len();
        if !on || todo.is_empty() { return (have, urls.len()); }
        let a = http::images();
        let ok = AtomicUsize::new(0);
        match self.fetch(&a, todo[0]) { Got::Yes => { ok.fetch_add(1, Relaxed); } Got::Bad => {} Got::Offline => {
            log(t!("  ! Không tải được ảnh (mất mạng?), dùng avatar chữ cái và emoji dự phòng", "  ! Could not download images (offline?), using letter avatars and fallback emoji"));
            return (have, urls.len());
        } }
        let (next, done) = (AtomicUsize::new(1), AtomicUsize::new(1));
        std::thread::scope(|s| for _ in 0..16.min(todo.len()) { s.spawn(|| loop {
            let i = next.fetch_add(1, Relaxed);
            if i >= todo.len() || ctl.stop() { break; }
            if matches!(self.fetch(&a, todo[i]), Got::Yes) { ok.fetch_add(1, Relaxed); }
            prog((done.fetch_add(1, Relaxed) + 1) as f64 / todo.len() as f64);
        }); });
        (have + ok.load(Relaxed), urls.len())
    }
}
