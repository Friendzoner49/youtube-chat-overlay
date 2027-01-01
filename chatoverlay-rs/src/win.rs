//! Registry, và nhóm tiến trình con tự tắt khi app tắt (Windows).
#![cfg(windows)]
use windows_sys::Win32::System::Registry::*;
fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
/// Chuyển một tệp vào Thùng rác. Ổ không có Thùng rác thì Windows tự hỏi trước khi xoá hẳn.
pub fn recycle(p: &std::path::Path) -> bool {
    use windows_sys::Win32::UI::Shell::*;
    let mut f = w(&p.to_string_lossy());
    f.push(0);
    let mut o: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    (o.wFunc, o.pFrom) = (FO_DELETE, f.as_ptr());
    o.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI | FOF_WANTNUKEWARNING) as u16;
    unsafe { SHFileOperationW(&mut o) == 0 && o.fAnyOperationsAborted == 0 }
}
/// Đưa cửa sổ của app đang chạy (pid) lên trước, kể cả khi nó đang thu nhỏ. Windows chỉ cho phép việc này từ
/// chương trình người dùng vừa mở, nên lần mở thứ hai phải tự làm.
pub fn raise(pid: u32) {
    use windows_sys::Win32::{Foundation::{HWND, LPARAM}, UI::WindowsAndMessaging::*};
    unsafe extern "system" fn each(h: HWND, want: LPARAM) -> i32 {
        let (mut p, mut b) = (0u32, [0u16; 32]);
        GetWindowThreadProcessId(h, &mut p);
        let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32).max(0) as usize;
        if p as LPARAM != want || IsWindowVisible(h) == 0 || String::from_utf16_lossy(&b[..n]) != "ChatOverlay" { return 1; }
        if IsIconic(h) != 0 { ShowWindow(h, SW_RESTORE); }
        SetForegroundWindow(h);
        0
    }
    if pid != 0 { unsafe { EnumWindows(Some(each), pid as LPARAM); } }
}
pub fn tell(s: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe { MessageBoxW(std::ptr::null_mut(), w(s).as_ptr(), w("ChatOverlay").as_ptr(), MB_OK | MB_ICONINFORMATION) };
}
pub fn reg_get(key: &str, name: &str) -> Option<String> {
    let mut n = 0u32;
    unsafe {
        if RegGetValueW(HKEY_CURRENT_USER, w(key).as_ptr(), w(name).as_ptr(), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut n) != 0 { return None; }
        let mut b = vec![0u16; n as usize / 2 + 1];
        if RegGetValueW(HKEY_CURRENT_USER, w(key).as_ptr(), w(name).as_ptr(), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, std::ptr::null_mut(), b.as_mut_ptr().cast(), &mut n) != 0 { return None; }
        let e = b.iter().position(|c| *c == 0).unwrap_or(b.len());
        Some(String::from_utf16_lossy(&b[..e]))
    }
}
pub fn reg_dword(key: &str, name: &str) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { (RegGetValueW(HKEY_CURRENT_USER, w(key).as_ptr(), w(name).as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&mut v as *mut u32).cast(), &mut n) == 0).then_some(v) }
}
pub fn reg_set(key: &str, name: &str, val: &str) {
    let v = w(val);
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, w(key).as_ptr(), w(name).as_ptr(), REG_SZ, v.as_ptr().cast(), v.len() as u32 * 2) };
}
pub fn adopt(c: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::*;
    static J: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
    let j = *J.get_or_init(|| unsafe {
        let j = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut i: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(j, JobObjectExtendedLimitInformation, (&i as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(), std::mem::size_of_val(&i) as u32);
        j as isize
    });
    unsafe { AssignProcessToJobObject(j as _, c.as_raw_handle() as _) };
}

#[cfg(test)]
#[test]
fn thung_rac() {
    let p = std::env::temp_dir().join("Công khai： một⧸hai [PUBLICvid01].live_chat.json");
    std::fs::write(&p, "x").unwrap();
    assert!(recycle(&p) && !p.exists());
}
