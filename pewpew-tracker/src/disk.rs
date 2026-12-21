//! Quét dung lượng một thư mục. Chỉ đọc, không xoá hay di chuyển gì.

use serde_json::{json, Value};
use std::path::Path;

const MAX_FILES: usize = 50_000;

pub fn scan(folder: &str) -> Result<Value, String> {
    let root = Path::new(folder);
    if !root.is_dir() {
        return Err("Thư mục không tồn tại.".into());
    }
    let mut files = Vec::new();
    let mut total: u64 = 0;
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    let mut truncated = false;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let p = e.path();
            if ft.is_dir() {
                if depth < 8 {
                    stack.push((p, depth + 1));
                }
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            let size = m.len();
            total += size;
            if files.len() >= MAX_FILES {
                truncated = true;
                continue;
            }
            let mtime = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            files.push(json!({
                "path": p.to_string_lossy(),
                "name": e.file_name().to_string_lossy(),
                "size": size,
                "mtime": mtime,
            }));
        }
    }
    let (free, cap) = free_space(root);
    Ok(json!({ "folder": folder, "total": total, "files": files, "truncated": truncated, "free": free, "capacity": cap }))
}

#[cfg(windows)]
fn free_space(p: &Path) -> (Option<u64>, Option<u64>) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(dir: *const u16, avail: *mut u64, total: *mut u64, free: *mut u64) -> i32;
    }
    let w: Vec<u16> = p.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let (mut a, mut t, mut f) = (0u64, 0u64, 0u64);
    let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut a, &mut t, &mut f) };
    if ok != 0 {
        (Some(a), Some(t))
    } else {
        (None, None)
    }
}

#[cfg(not(windows))]
fn free_space(_p: &Path) -> (Option<u64>, Option<u64>) {
    (None, None)
}
