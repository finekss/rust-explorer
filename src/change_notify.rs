use crate::win::*;
use std::{ffi::c_void, ptr::null_mut};

#[repr(C)]
struct Entry {
    id: H,
    recursive: i32,
}
#[link(name = "shell32")]
extern "system" {
    fn SHChangeNotifyRegister(
        hwnd: H,
        sources: i32,
        events: i32,
        message: u32,
        count: i32,
        entry: *const Entry,
    ) -> u32;
    fn SHChangeNotifyDeregister(id: u32) -> i32;
    fn SHChangeNotification_Lock(change: H, process: u32, ids: *mut *mut H, event: *mut i32) -> H;
    fn SHChangeNotification_Unlock(lock: H) -> i32;
    fn SHGetSpecialFolderLocation(hwnd: H, folder: i32, id: *mut H) -> i32;
}

pub struct Pidl(H);
impl Pidl {
    pub fn parse(parsing: Option<&str>) -> Option<Self> {
        unsafe {
            let com = crate::transfer::OleInitialize(null_mut());
            if com < 0 {
                return None;
            }
            let mut id = 0;
            let hr = if let Some(s) = parsing {
                SHParseDisplayName(wide(s).as_ptr(), 0, &mut id, 0, null_mut())
            } else {
                SHGetSpecialFolderLocation(0, 0, &mut id)
            };
            crate::transfer::OleUninitialize();
            if hr >= 0 && id != 0 {
                Some(Self(id))
            } else {
                None
            }
        }
    }
}
impl Drop for Pidl {
    fn drop(&mut self) {
        unsafe {
            CoTaskMemFree(self.0 as *mut c_void);
        }
    }
}

pub struct Registration {
    id: u32,
    _pidl: Pidl,
}
impl Registration {
    pub fn new(owner: H, id: Pidl) -> Option<Self> {
        unsafe {
            let entry = Entry {
                id: id.0,
                recursive: 0,
            };
            let reg = SHChangeNotifyRegister(owner, 0x8003, 0x7fffffff, 0x8008, 1, &entry);
            if reg == 0 {
                None
            } else {
                Some(Self { id: reg, _pidl: id })
            }
        }
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        unsafe {
            SHChangeNotifyDeregister(self.id);
        }
    }
}

/// Consume the shared-memory message before scheduling a refresh.
pub unsafe fn consume(w: WP, l: LP) -> bool {
    let mut ids = null_mut();
    let mut event = 0;
    let lock = SHChangeNotification_Lock(w as H, l as u32, &mut ids, &mut event);
    if lock == 0 {
        return false;
    }
    SHChangeNotification_Unlock(lock);
    event != 0
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    static RECEIVED: AtomicBool = AtomicBool::new(false);
    unsafe extern "system" fn test_proc(hwnd: H, msg: u32, w: WP, l: LP) -> LRESULT {
        if msg == 0x8008 {
            RECEIVED.store(consume(w, l), Ordering::Relaxed);
            return 0;
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
    #[link(name = "user32")]
    extern "system" {
        fn PeekMessageW(msg: *mut MSG, hwnd: H, first: u32, last: u32, remove: u32) -> i32;
        fn DestroyWindow(hwnd: H) -> i32;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHChangeNotify(event: i32, flags: u32, first: *const u16, second: *const c_void);
    }

    #[test]
    #[ignore = "Requires Windows Shell notification delivery"]
    fn shell_change_is_delivered() {
        use std::time::{Duration, Instant};
        let dir =
            std::env::temp_dir().join(format!("rust-explorer-notify-test-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("sample.txt");
        unsafe {
            let hr = crate::transfer::OleInitialize(null_mut());
            assert!(hr >= 0);
            let class = wide("RustExplorerNotificationTest");
            let instance = GetModuleHandleW(null_mut());
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(test_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: 0,
                hCursor: 0,
                hbrBackground: 0,
                lpszMenuName: std::ptr::null(),
                lpszClassName: class.as_ptr(),
            };
            assert_ne!(RegisterClassW(&wc), 0);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                wide("").as_ptr(),
                0,
                0,
                0,
                1,
                1,
                0,
                0,
                GetModuleHandleW(null_mut()),
                null_mut(),
            );
            assert_ne!(hwnd, 0);
            let parsing = dir.to_string_lossy().into_owned();
            let pidl = Pidl::parse(Some(&parsing)).unwrap();
            let registration = Registration::new(hwnd, pidl).unwrap();
            std::fs::write(&file, "sample").unwrap();
            SHChangeNotify(2, 5, crate::shell::path_w(&file).as_ptr(), std::ptr::null());
            let until = Instant::now() + Duration::from_secs(5);
            while Instant::now() < until {
                if RECEIVED.load(Ordering::Relaxed) {
                    break;
                }
                let mut msg = MSG::default();
                if PeekMessageW(&mut msg, 0, 0, 0, 1) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    continue;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            drop(registration);
            DestroyWindow(hwnd);
            crate::transfer::OleUninitialize();
            let _ = std::fs::remove_file(&file);
            let _ = std::fs::remove_dir(&dir);
            assert!(
                RECEIVED.load(Ordering::Relaxed),
                "Shell notification was not delivered"
            );
        }
    }
}
