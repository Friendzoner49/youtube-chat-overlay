//! Chạy chương trình con: không hiện cửa sổ đen, tắt theo app, dừng được giữa chừng.
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};

/// Nút dừng của một việc: 0 chạy, 1 tạm dừng, 2 huỷ, 3 app đang đóng
#[derive(Default)]
pub struct Ctl(AtomicU8);
impl Ctl {
    pub fn stop(&self) -> bool { self.0.load(Relaxed) != 0 }
    pub fn why(&self) -> u8 { self.0.load(Relaxed) }
    pub fn set(&self, v: u8) { self.0.store(v, Relaxed) }
    /// nghỉ, tỉnh ngay khi bị dừng
    pub fn sleep(&self, ms: u64) { let t = std::time::Instant::now(); while !self.stop() && (t.elapsed().as_millis() as u64) < ms { std::thread::sleep(std::time::Duration::from_millis(50)); } }
}
pub fn command(p: &Path) -> Command {
    let mut c = Command::new(p);
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000 | 0x4000); } // không cửa sổ, ưu tiên thấp hơn bình thường
    let t = crate::settings::work().join("temp");
    c.stdin(Stdio::null()).env("TMP", &t).env("TEMP", &t).env("TMPDIR", &t);
    c
}
pub fn spawn(c: &mut Command) -> std::io::Result<Child> {
    let c = c.spawn()?;
    #[cfg(windows)]
    crate::win::adopt(&c);
    Ok(c)
}
/// Như run nhưng khi dừng thì tắt cả các chương trình con nó đã mở (N_m3u8DL-CLI tự gọi ffmpeg).
/// Khi keep_on bật thì tạm dừng không ngắt nữa, chỉ huỷ hoặc đóng app mới ngắt.
pub fn run_tree(c: &mut Command, ctl: &Ctl, keep_on: &AtomicBool, line: &(dyn Fn(&str) + Sync)) -> Result<Out, String> { go(c, ctl, false, Some(keep_on), line) }
pub struct Out { pub ok: bool, pub out: String, pub err: String }
/// Chạy tới khi xong. line nhận từng dòng của cả hai luồng; dòng stdout được gom lại nếu keep.
pub fn run(c: &mut Command, ctl: &Ctl, keep: bool, line: &(dyn Fn(&str) + Sync)) -> Result<Out, String> { go(c, ctl, keep, None, line) }
fn go(c: &mut Command, ctl: &Ctl, keep: bool, tree: Option<&AtomicBool>, line: &(dyn Fn(&str) + Sync)) -> Result<Out, String> {
    let mut p = spawn(c.stdout(Stdio::piped()).stderr(Stdio::piped())).map_err(|e| e.to_string())?;
    let (so, se) = (p.stdout.take().unwrap(), p.stderr.take().unwrap());
    let read = |r: Box<dyn Read + Send>, keep: bool| {
        let mut r = BufReader::new(r);
        let (mut all, mut b) = (String::new(), vec![]);
        while r.read_until(b'\n', &mut b).map(|n| n > 0).unwrap_or(false) {
            let s = String::from_utf8_lossy(&b).into_owned();
            line(s.trim_end());
            if keep { all.push_str(&s); }
            b.clear();
        }
        all
    };
    std::thread::scope(|s| {
        let a = s.spawn(|| read(Box::new(so), keep));
        let b = s.spawn(|| read(Box::new(se), true));
        let st = loop {
            if ctl.stop() && (ctl.why() == 2 || !tree.is_some_and(|k| k.load(Relaxed))) {
                #[cfg(windows)]
                if tree.is_some() { let _ = command(Path::new("taskkill")).args(["/T", "/F", "/PID", &p.id().to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).status(); }
                let _ = p.kill();
            }
            match p.try_wait() { Ok(Some(s)) => break s.success(), Ok(None) => std::thread::sleep(std::time::Duration::from_millis(40)), Err(_) => break false }
        };
        let (out, err) = (a.join().unwrap_or_default(), b.join().unwrap_or_default());
        Ok(Out { ok: st && !ctl.stop(), out, err })
    })
}
