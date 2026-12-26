//! Tiến độ xuất trên icon của app ở thanh taskbar Windows (ITaskbarList3).
//! Chạy ở luồng riêng nên vẫn cập nhật khi cửa sổ đang thu nhỏ; luồng này cũng gõ nhẹ cho app chạy tiếp hàng đợi
//! nếu Windows không vẽ lại cửa sổ thu nhỏ.
use std::sync::atomic::{AtomicIsize, AtomicU32, AtomicU64, Ordering::Relaxed};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State { Off, Run, Paused, Failed }
/// phần nghìn, cộng trạng thái ở 16 bit trên
static NOW: AtomicU32 = AtomicU32::new(0);
static WND: AtomicIsize = AtomicIsize::new(0);
static BEAT: AtomicU64 = AtomicU64::new(0);

fn pack(s: State, p: f64) -> u32 { (s as u32) << 16 | (p.clamp(0.0, 1.0) * 1000.0).round() as u32 }
fn unpack(v: u32) -> (State, u32) { (match v >> 16 { 1 => State::Run, 2 => State::Paused, 3 => State::Failed, _ => State::Off }, v & 0xffff) }
pub fn set(s: State, p: f64) { NOW.store(pack(s, p), Relaxed); }
fn ms() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0) }
/// app gọi mỗi lần vẽ, để luồng taskbar biết app còn chạy
pub fn beat() { BEAT.store(ms(), Relaxed); }

pub fn start(frame: &eframe::Frame) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if WND.load(Relaxed) != 0 { return; }
        let Ok(h) = frame.window_handle() else { return };
        let RawWindowHandle::Win32(w) = h.as_raw() else { return };
        WND.store(w.hwnd.get(), Relaxed);
        std::thread::Builder::new().name("taskbar".into()).spawn(win::run).ok();
    }
    #[cfg(not(windows))]
    { let _ = (frame, WND.load(Relaxed), BEAT.load(Relaxed), unpack(NOW.load(Relaxed))); }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    use windows_sys::core::GUID;
    use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_PAINT};
    const CLSID: GUID = GUID { data1: 0x56fdf344, data2: 0xfd6d, data3: 0x11d0, data4: [0x95, 0x8a, 0x00, 0x60, 0x97, 0xc9, 0xa0, 0x90] };
    const IID: GUID = GUID { data1: 0xea1afb91, data2: 0x9e28, data3: 0x4b86, data4: [0x90, 0xe9, 0x9e, 0x9f, 0x8a, 0x5e, 0xef, 0xaf] };
    /// bảng hàm của ITaskbarList3, chỉ khai phần đầu cần dùng
    #[repr(C)]
    struct Vtbl {
        query: usize, add_ref: usize, release: usize,
        init: unsafe extern "system" fn(*mut c_void) -> i32,
        add_tab: usize, delete_tab: usize, activate_tab: usize, set_active_alt: usize, mark_fullscreen: usize,
        value: unsafe extern "system" fn(*mut c_void, *mut c_void, u64, u64) -> i32,
        state: unsafe extern "system" fn(*mut c_void, *mut c_void, i32) -> i32,
    }
    pub fn run() {
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let mut p: *mut c_void = std::ptr::null_mut();
            let hr = CoCreateInstance(&CLSID, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID, &mut p);
            let ok = hr >= 0 && !p.is_null() && ((**(p as *mut *mut Vtbl)).init)(p) >= 0;
            if !ok { crate::util::log(format!("No progress on the taskbar icon: 0x{hr:08X}")); }
            let h = WND.load(Relaxed) as *mut c_void;
            let (mut last, mut n) = (u32::MAX, 0u32);
            loop {
                std::thread::sleep(std::time::Duration::from_millis(300));
                n += 1;
                let v = NOW.load(Relaxed);
                let (s, k) = unpack(v);
                // gửi lại vài giây một lần, vì Explorer khởi động lại thì mất tiến độ
                if ok && (v != last || (s != State::Off && n % 16 == 0)) {
                    let t = &**(p as *mut *mut Vtbl);
                    (t.state)(p, h, match s { State::Off => 0, State::Run => 2, State::Failed => 4, State::Paused => 8 });
                    if s != State::Off { (t.value)(p, h, k.max(1) as u64, 1000); }
                    last = v;
                }
                if s == State::Run && ms().saturating_sub(BEAT.load(Relaxed)) > 2500 && n % 4 == 0 { PostMessageW(h, WM_PAINT, 0, 0); }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn goi_tien_do() {
        for s in [State::Off, State::Run, State::Paused, State::Failed] { for p in [0.0, 0.074, 1.0] { assert_eq!(unpack(pack(s, p)), (s, (p * 1000.0_f64).round() as u32)); } }
        assert_eq!(unpack(pack(State::Run, 7.0)).1, 1000);
    }
}
