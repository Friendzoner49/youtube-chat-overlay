//! Tải một tệp lớn bằng nhiều kết nối, mỗi kết nối một khúc 8 MB. Dừng lúc nào cũng được và tải tiếp đúng chỗ dở:
//! tệp .map cạnh tệp .part ghi từng khúc đã tải tới đâu.
use crate::proc::Ctl;
use crate::util::*;
use serde_json::{json, Value};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

const CHUNK: u64 = 8 << 20;
#[derive(Debug, PartialEq)]
pub enum E { Stop, Http(u16), Net(String), Disk(String) }
fn disk(e: std::io::Error) -> E { E::Disk(e.to_string()) }

fn open(a: &ureq::Agent, url: &str, h: &[(String, String)], range: Option<(u64, u64)>) -> Result<ureq::http::Response<ureq::Body>, E> {
    let mut r = a.get(url);
    for (k, v) in h { r = r.header(k, v); }
    if let Some((s, e)) = range { r = r.header("Range", format!("bytes={s}-{e}")); }
    let r = r.header("Accept-Encoding", "identity").call().map_err(|e| E::Net(e.to_string()))?;
    let s = r.status().as_u16();
    if s == 200 || s == 206 { Ok(r) } else { Err(E::Http(s)) }
}
pub fn map_of(p: &Path) -> PathBuf { let mut s = p.as_os_str().to_os_string(); s.push(".map"); s.into() }
/// số byte đã có của lần tải dở trước
pub fn have(part: &Path) -> u64 { read_json(&map_of(part))["done"].as_array().map(|l| l.iter().filter_map(Value::as_u64).sum()).unwrap_or(0) }

/// Tải url vào part. prog(đã tải, tổng). Đủ tệp thì trả Ok, .map được xoá.
pub fn fetch(url: &str, h: &[(String, String)], part: &Path, conns: usize, ctl: &Ctl, prog: &(dyn Fn(u64, u64) + Sync)) -> Result<(), E> {
    let a = crate::http::files();
    // thăm dò: máy chủ có cho tải từng khúc không, tệp dài bao nhiêu
    let mut tries = 0;
    let probe = loop {
        match open(&a, url, h, Some((0, 0))) { Ok(r) => break r, Err(E::Net(_)) if tries < 5 && !ctl.stop() => { tries += 1; ctl.sleep(1000 << tries); } Err(e) => return Err(if ctl.stop() { E::Stop } else { e }) }
    };
    let total = (probe.status().as_u16() == 206).then(|| probe.headers().get("content-range")?.to_str().ok()?.rsplit('/').next()?.parse::<u64>().ok()).flatten();
    drop(probe);
    let Some(total) = total.filter(|t| *t > 0) else { return single(&a, url, h, part, ctl, prog) };
    let n = total.div_ceil(CHUNK) as usize;
    let m = read_json(&map_of(part));
    let old: Vec<u64> = if m["total"] == total && std::fs::metadata(part).map(|x| x.len() == total).unwrap_or(false) { m["done"].as_array().map(|l| l.iter().map(|x| x.as_u64().unwrap_or(0)).collect()).unwrap_or_default() } else { vec![] };
    let f = std::fs::OpenOptions::new().create(true).write(true).truncate(old.len() != n).open(part).map_err(disk)?;
    f.set_len(total).map_err(disk)?;
    drop(f);
    let size = |i: usize| CHUNK.min(total - i as u64 * CHUNK);
    let done: Vec<AtomicU64> = (0..n).map(|i| AtomicU64::new(if old.len() == n { old[i].min(size(i)) } else { 0 })).collect();
    let save = || { let _ = write_atomic(&map_of(part), json!({"total": total, "done": done.iter().map(|d| d.load(Relaxed)).collect::<Vec<_>>()}).to_string().as_bytes()); };
    save();
    let (next, bad, err, live) = (AtomicUsize::new(0), AtomicBool::new(false), Mutex::new(None::<E>), AtomicUsize::new(0));
    let one = |i: usize| -> Result<(), E> {
        let mut f = std::fs::OpenOptions::new().write(true).open(part).map_err(disk)?;
        let (mut tries, mut buf) = (0u32, vec![0u8; 256 << 10]);
        loop {
            let d = done[i].load(Relaxed);
            if d >= size(i) { return Ok(()); }
            if ctl.stop() { return Err(E::Stop); }
            if bad.load(Relaxed) { return Ok(()); }
            let at = i as u64 * CHUNK;
            let r = open(&a, url, h, Some((at + d, at + size(i) - 1))).and_then(|mut r| {
                if r.status().as_u16() != 206 { return Err(E::Http(r.status().as_u16())); }
                f.seek(SeekFrom::Start(at + d)).map_err(disk)?;
                let mut rd = r.body_mut().as_reader();
                loop {
                    if ctl.stop() || bad.load(Relaxed) { return Ok(()); }
                    let k = rd.read(&mut buf).map_err(|e| E::Net(e.to_string()))?;
                    if k == 0 { return Ok(()); }
                    let k = k.min((size(i) - done[i].load(Relaxed)) as usize);
                    f.write_all(&buf[..k]).map_err(disk)?;
                    done[i].fetch_add(k as u64, Relaxed);
                    if done[i].load(Relaxed) >= size(i) { return Ok(()); }
                }
            });
            if done[i].load(Relaxed) > d { tries = 0; }
            match r {
                Ok(()) => { if done[i].load(Relaxed) == d { tries += 1; } }
                // 403/410: link hết hạn, nơi gọi phải xin link mới; các mã khác thử lại
                Err(e @ (E::Disk(_) | E::Http(401 | 403 | 404 | 410))) => return Err(e),
                Err(e) => { tries += 1; if tries > 8 { return Err(e); } }
            }
            if tries > 8 { return Err(E::Net("no data".into())); }
            if tries > 0 { ctl.sleep((500u64 << tries).min(20_000)); }
        }
    };
    std::thread::scope(|s| {
        for _ in 0..conns.clamp(1, n) {
            live.fetch_add(1, Relaxed);
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Relaxed);
                    if i >= n || bad.load(Relaxed) || ctl.stop() { break; }
                    if let Err(e) = one(i) { if !bad.swap(true, Relaxed) { *err.lock().unwrap() = Some(e); } break; }
                }
                live.fetch_sub(1, Relaxed);
            });
        }
        let mut k = 0;
        while live.load(Relaxed) > 0 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            k += 1;
            if k % 3 == 0 { prog(done.iter().map(|d| d.load(Relaxed)).sum(), total); }
            if k % 20 == 0 { save(); }
        }
    });
    save();
    prog(done.iter().map(|d| d.load(Relaxed)).sum(), total);
    if ctl.stop() { return Err(E::Stop); }
    if let Some(e) = err.into_inner().unwrap() { return Err(e); }
    if done.iter().enumerate().any(|(i, d)| d.load(Relaxed) != size(i)) { return Err(E::Net("size mismatch".into())); }
    let _ = std::fs::remove_file(map_of(part));
    Ok(())
}
fn single(a: &ureq::Agent, url: &str, h: &[(String, String)], part: &Path, ctl: &Ctl, prog: &(dyn Fn(u64, u64) + Sync)) -> Result<(), E> {
    let mut r = open(a, url, h, None)?;
    let total = r.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse::<u64>().ok()).unwrap_or(0);
    let mut f = std::fs::File::create(part).map_err(disk)?;
    let (mut rd, mut buf, mut got) = (r.body_mut().as_reader(), vec![0u8; 256 << 10], 0u64);
    loop {
        if ctl.stop() { return Err(E::Stop); }
        let k = rd.read(&mut buf).map_err(|e| E::Net(e.to_string()))?;
        if k == 0 { break; }
        f.write_all(&buf[..k]).map_err(disk)?;
        got += k as u64;
        prog(got, total);
    }
    if total > 0 && got != total { return Err(E::Net("short read".into())); }
    Ok(())
}
