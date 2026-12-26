//! Gọi ffmpeg: ghép hình với tiếng, đổi VP9/Premium sang H.264 cho DaVinci.
use crate::proc::{self, Ctl};
use crate::util::*;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub fn exe() -> Result<PathBuf, String> { find_tool("ffmpeg").ok_or_else(|| t!("Không tìm thấy ffmpeg. Hãy giải nén TOÀN BỘ file zip và giữ thư mục ffmpeg cạnh ChatOverlay.exe.", "ffmpeg not found. Extract the WHOLE zip and keep the ffmpeg folder next to ChatOverlay.exe.")) }
/// args: mọi tham số sau phần chung. dur: độ dài để tính phần trăm.
pub fn run(args: &[&std::ffi::OsStr], dur: f64, ctl: &Ctl, prog: &(dyn Fn(f64) + Sync)) -> Result<(), String> {
    let mut c = proc::command(&exe()?);
    c.args(["-y", "-hide_banner", "-v", "error", "-nostdin", "-nostats", "-progress", "pipe:1"]).args(args);
    let o = proc::run(&mut c, ctl, false, &|l| if let Some(us) = l.strip_prefix("out_time_us=").and_then(|x| x.parse::<f64>().ok()) { if dur > 0.0 { prog((us / 1e6 / dur).clamp(0.0, 1.0)); } })?;
    if ctl.stop() { return Err("stop".into()); }
    if o.ok { Ok(()) } else { let e = o.err.trim(); Err(t!("ffmpeg báo lỗi: {}", "ffmpeg failed: {}"; e.chars().skip(e.chars().count().saturating_sub(600)).collect::<String>())) }
}
macro_rules! os { ($($x:expr),* $(,)?) => { &[$(std::ffi::OsStr::new($x)),*] }; }

pub fn merge(v: &Path, a: &Path, out: &Path, adts: bool, ctl: &Ctl) -> Result<(), String> {
    let ext = out.extension().and_then(|e| e.to_str()).unwrap_or("mkv").to_string();
    let tmp = out.with_extension(format!("tam.{ext}"));
    let mut l: Vec<&std::ffi::OsStr> = os!["-i", v, "-i", a, "-map", "0:v:0", "-map", "1:a:0", "-c", "copy"].to_vec();
    if ext == "mp4" { if adts { l.extend(os!["-bsf:a", "aac_adtstoasc"]); } l.extend(os!["-movflags", "+faststart"]); }
    l.push(tmp.as_os_str());
    let r = run(&l, 0.0, ctl, &|_| {}).and_then(|_| std::fs::rename(&tmp, out).map_err(|e| e.to_string()));
    if r.is_err() { let _ = std::fs::remove_file(&tmp); }
    r
}
pub fn nvenc() -> bool {
    static N: OnceLock<bool> = OnceLock::new();
    *N.get_or_init(|| works("h264_nvenc", &["-preset", "p5", "-tune", "hq", "-rc", "vbr", "-cq", "21", "-b:v", "0"]))
}
/// thử mã hoá 3 khung hình để biết máy có dùng được bộ mã hoá này không
pub fn works(name: &str, args: &[&str]) -> bool {
    let Ok(e) = exe() else { return false };
    proc::command(&e).args(["-v", "error", "-f", "lavfi", "-i", "color=c=black:s=640x360:r=30:d=0.2", "-frames:v", "3", "-pix_fmt", "yuv420p", "-c:v", name]).args(args).args(["-f", "null", "-"])
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}
/// mỗi lúc chỉ đổi mã một video, để các video khác vẫn tải nhanh
pub static ONE: Mutex<()> = Mutex::new(());
pub fn to_h264(src: &Path, dst: &Path, dur: f64, ctl: &Ctl, prog: &(dyn Fn(f64) + Sync)) -> Result<(), String> {
    let gpu = nvenc();
    log(t!("Đổi sang H.264 bằng {} → {}", "Converting to H.264 with {} → {}"; if gpu { "h264_nvenc (GPU)" } else { "libx264 (CPU)" }, dst.display()));
    if !gpu { log(t!("  ! Máy không dùng được NVENC, đổi bằng CPU (chậm hơn nhiều).", "  ! No usable NVIDIA NVENC, converting on the CPU (much slower).")); }
    let tmp = dst.with_extension("part.mp4");
    let mut l: Vec<&std::ffi::OsStr> = os!["-i", src, "-map", "0:v:0", "-map", "0:a:0?"].to_vec();
    if gpu { l.extend(os!["-c:v", "h264_nvenc", "-preset", "p7", "-tune", "hq", "-rc", "vbr_hq"]); } else { l.extend(os!["-c:v", "libx264", "-preset", "slow"]); }
    l.extend(os!["-b:v", "15M", "-maxrate", "20M", "-bufsize", "30M", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "320k", "-movflags", "+faststart", &tmp]);
    let r = run(&l, dur, ctl, prog).and_then(|_| std::fs::rename(&tmp, dst).map_err(|e| e.to_string()));
    if r.is_err() { let _ = std::fs::remove_file(&tmp); }
    r
}
