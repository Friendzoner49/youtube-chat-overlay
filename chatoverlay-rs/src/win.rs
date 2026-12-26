//! Registry, và nhóm tiến trình con tự tắt khi app tắt (Windows).
#![cfg(windows)]
use windows_sys::Win32::System::Registry::*;
fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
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
