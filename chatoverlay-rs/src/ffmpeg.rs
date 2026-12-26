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

// ---------------------------------------------------------------- cho phần khung chat
pub const ENCODERS: [&str; 11] = ["av1_nvenc", "hevc_nvenc", "av1_qsv", "hevc_qsv", "hevc_amf", "hevc_videotoolbox", "h264_nvenc", "h264_qsv", "h264_amf", "h264_videotoolbox", "libx264"];
/// chất lượng cao cho từng bộ mã hoá
pub fn encoder_args(name: &str) -> &'static [&'static str] {
    match name {
        "av1_nvenc" => &["-preset", "p5", "-tune", "hq", "-rc", "vbr", "-cq", "28", "-b:v", "0"],
        "hevc_nvenc" => &["-preset", "p5", "-tune", "hq", "-rc", "vbr", "-cq", "24", "-b:v", "0", "-tag:v", "hvc1"],
        "h264_nvenc" => &["-preset", "p5", "-tune", "hq", "-rc", "vbr", "-cq", "21", "-b:v", "0"],
        "av1_qsv" => &["-preset", "medium", "-global_quality", "28"],
        "hevc_qsv" => &["-preset", "medium", "-global_quality", "24", "-tag:v", "hvc1"],
        "h264_qsv" => &["-preset", "medium", "-global_quality", "21"],
        "hevc_amf" => &["-quality", "quality", "-rc", "cqp", "-qp_i", "22", "-qp_p", "24", "-tag:v", "hvc1"],
        "h264_amf" => &["-quality", "quality", "-rc", "cqp", "-qp_i", "20", "-qp_p", "22"],
        "hevc_videotoolbox" => &["-q:v", "65", "-tag:v", "hvc1"],
        "h264_videotoolbox" => &["-q:v", "65"],
        "libsvtav1" => &["-preset", "8", "-crf", "30"],
        _ => &["-preset", "veryfast", "-crf", "18"],
    }
}
/// bộ mã hoá dùng được: theo ý người dùng, rồi GPU, rồi CPU
pub fn pick_encoder(pref: &str, log: &dyn Fn(String)) -> String {
    if !pref.is_empty() && pref != "auto" {
        if works(pref, encoder_args(pref)) { return pref.into(); }
        log(t!("  ! Máy này không dùng được bộ mã hoá {}, chuyển sang tự động chọn", "  ! Encoder {} is not available on this machine, picking one automatically"; pref));
    }
    ENCODERS.iter().find(|e| works(e, encoder_args(e))).unwrap_or(&"libx264").to_string()
}
/// (rộng, cao, fps, độ dài luồng hình) / size, frame rate and length of the VIDEO stream (audio often runs longer)
pub fn probe(p: &Path) -> Result<(i32, i32, f64, f64), String> {
    let e = find_tool("ffprobe").ok_or("ffprobe")?;
    let o = proc::run(proc::command(&e).args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,avg_frame_rate,r_frame_rate,duration,nb_frames:stream_tags=DURATION:format=duration", "-of", "json"]).arg(p), &Ctl::default(), true, &|_| {})?;
    let j: serde_json::Value = serde_json::from_str(&o.out).unwrap_or_default();
    let s = &j["streams"][0];
    let num = |v: &serde_json::Value| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0.0);
    let rate = |k: &str| s[k].as_str().and_then(|r| { let (a, b) = r.split_once('/')?; let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?); (b != 0.0).then(|| a / b) }).unwrap_or(0.0);
    let fps = if rate("avg_frame_rate") > 0.0 { rate("avg_frame_rate") } else { rate("r_frame_rate") };
    let mut d = num(&s["duration"]);
    if d <= 0.0 { // MKV/WebM: "01:02:03.456000000"
        let v: Vec<f64> = s["tags"]["DURATION"].as_str().unwrap_or("").split(':').filter_map(|x| x.parse().ok()).collect();
        if v.len() == 3 { d = v[0] * 3600.0 + v[1] * 60.0 + v[2]; }
    }
    if d <= 0.0 && fps > 0.0 { d = num(&s["nb_frames"]) / fps; }
    if d <= 0.0 { d = num(&j["format"]["duration"]); }
    let (w, h) = (num(&s["width"]) as i32, num(&s["height"]) as i32);
    if w <= 0 || h <= 0 { return Err(t!("ffprobe không đọc được video: {}", "ffprobe could not read the video: {}"; o.err.trim())); }
    Ok((w, h, fps, d))
}
pub fn frame_at(video: &Path, t: f64) -> Option<image::RgbaImage> {
    let o = proc::command(&exe().ok()?).args(["-v", "error", "-ss", &format!("{:.3}", t.max(0.0)), "-i"]).arg(video).args(["-frames:v", "1", "-f", "image2pipe", "-vcodec", "png", "-"]).output().ok()?;
    image::load_from_memory(&o.stdout).ok().map(|i| i.to_rgba8())
}
