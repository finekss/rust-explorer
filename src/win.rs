#![allow(non_snake_case, non_camel_case_types, dead_code)]
use std::ffi::c_void;
pub type H = isize;
pub type WP = usize;
pub type LP = isize;
pub type LRESULT = isize;
pub type WndProc = unsafe extern "system" fn(H, u32, WP, LP) -> LRESULT;
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[repr(C)]
pub struct WNDCLASSW {
    pub style: u32,
    pub lpfnWndProc: Option<WndProc>,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: H,
    pub hIcon: H,
    pub hCursor: H,
    pub hbrBackground: H,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
}
#[repr(C)]
#[derive(Default)]
pub struct MSG {
    pub hwnd: H,
    pub message: u32,
    pub wParam: WP,
    pub lParam: LP,
    pub time: u32,
    pub pt: POINT,
    pub lPrivate: u32,
}
#[repr(C)]
pub struct INITCOMMONCONTROLSEX {
    pub dwSize: u32,
    pub dwICC: u32,
}
#[repr(C)]
pub struct NMHDR {
    pub hwndFrom: H,
    pub idFrom: usize,
    pub code: u32,
}
#[repr(C)]
pub struct LVITEMW {
    pub mask: u32,
    pub iItem: i32,
    pub iSubItem: i32,
    pub state: u32,
    pub stateMask: u32,
    pub pszText: *mut u16,
    pub cchTextMax: i32,
    pub iImage: i32,
    pub lParam: LP,
    pub iIndent: i32,
    pub iGroupId: i32,
    pub cColumns: u32,
    pub puColumns: *mut u32,
    pub piColFmt: *mut i32,
    pub iGroup: i32,
}
#[repr(C)]
pub struct LVCOLUMNW {
    pub mask: u32,
    pub fmt: i32,
    pub cx: i32,
    pub pszText: *mut u16,
    pub cchTextMax: i32,
    pub iSubItem: i32,
    pub iImage: i32,
    pub iOrder: i32,
    pub cxMin: i32,
    pub cxDefault: i32,
    pub cxIdeal: i32,
}
#[repr(C)]
pub struct TCITEMW {
    pub mask: u32,
    pub dwState: u32,
    pub dwStateMask: u32,
    pub pszText: *mut u16,
    pub cchTextMax: i32,
    pub iImage: i32,
    pub lParam: LP,
}
#[repr(C)]
pub struct NMLISTVIEW {
    pub hdr: NMHDR,
    pub iItem: i32,
    pub iSubItem: i32,
    pub uNewState: u32,
    pub uOldState: u32,
    pub uChanged: u32,
    pub ptAction: POINT,
    pub lParam: LP,
}
#[repr(C)]
pub struct NMLVDISPINFOW {
    pub hdr: NMHDR,
    pub item: LVITEMW,
}
#[repr(C)]
pub struct SHFILEINFOW {
    pub hIcon: H,
    pub iIcon: i32,
    pub dwAttributes: u32,
    pub szDisplayName: [u16; 260],
    pub szTypeName: [u16; 80],
}
#[repr(C)]
pub struct SHFILEOPSTRUCTW {
    pub hwnd: H,
    pub wFunc: u32,
    pub pFrom: *const u16,
    pub pTo: *const u16,
    pub fFlags: u16,
    pub fAnyOperationsAborted: i32,
    pub hNameMappings: H,
    pub lpszProgressTitle: *const u16,
}
#[repr(C)]
pub struct DROPFILES {
    pub pFiles: u32,
    pub pt: POINT,
    pub fNC: i32,
    pub fWide: i32,
}
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GUID {
    pub a: u32,
    pub b: u16,
    pub c: u16,
    pub d: [u8; 8],
}
#[repr(C)]
pub struct CMINVOKECOMMANDINFO {
    pub cbSize: u32,
    pub fMask: u32,
    pub hwnd: H,
    pub lpVerb: *const u8,
    pub lpParameters: *const u8,
    pub lpDirectory: *const u8,
    pub nShow: i32,
    pub dwHotKey: u32,
    pub hIcon: H,
}
#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassW(c: *const WNDCLASSW) -> u16;
    pub fn CreateWindowExW(
        ex: u32,
        cls: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: H,
        menu: H,
        inst: H,
        param: *mut c_void,
    ) -> H;
    pub fn DefWindowProcW(h: H, m: u32, w: WP, l: LP) -> LRESULT;
    pub fn ShowWindow(h: H, cmd: i32) -> i32;
    pub fn UpdateWindow(h: H) -> i32;
    pub fn GetMessageW(m: *mut MSG, h: H, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(m: *const MSG) -> i32;
    pub fn DispatchMessageW(m: *const MSG) -> LRESULT;
    pub fn SendMessageW(h: H, m: u32, w: WP, l: LP) -> LRESULT;
    pub fn PostMessageW(h: H, m: u32, w: WP, l: LP) -> i32;
    pub fn GetWindowLongPtrW(h: H, i: i32) -> LP;
    pub fn SetWindowLongPtrW(h: H, i: i32, v: LP) -> LP;
    pub fn GetClientRect(h: H, r: *mut RECT) -> i32;
    pub fn MoveWindow(h: H, x: i32, y: i32, w: i32, ht: i32, repaint: i32) -> i32;
    pub fn GetWindowTextLengthW(h: H) -> i32;
    pub fn GetWindowTextW(h: H, b: *mut u16, n: i32) -> i32;
    pub fn SetWindowTextW(h: H, s: *const u16) -> i32;
    pub fn SetFocus(h: H) -> H;
    pub fn GetFocus() -> H;
    pub fn DestroyWindow(h: H) -> i32;
    pub fn PostQuitMessage(n: i32);
    pub fn LoadCursorW(inst: H, name: *const u16) -> H;
    pub fn LoadIconW(inst: H, name: *const u16) -> H;
    pub fn MessageBoxW(h: H, s: *const u16, c: *const u16, t: u32) -> i32;
    pub fn GetKeyState(k: i32) -> i16;
    pub fn GetCursorPos(p: *mut POINT) -> i32;
    pub fn ScreenToClient(h: H, p: *mut POINT) -> i32;
    pub fn CreatePopupMenu() -> H;
    pub fn AppendMenuW(h: H, f: u32, id: usize, s: *const u16) -> i32;
    pub fn DestroyMenu(h: H) -> i32;
    pub fn TrackPopupMenu(h: H, f: u32, x: i32, y: i32, r: i32, owner: H, rect: *const RECT)
        -> i32;
    pub fn OpenClipboard(h: H) -> i32;
    pub fn IsClipboardFormatAvailable(format: u32) -> i32;
    pub fn CloseClipboard() -> i32;
    pub fn EmptyClipboard() -> i32;
    pub fn SetClipboardData(f: u32, h: H) -> H;
    pub fn GetClipboardData(f: u32) -> H;
    pub fn RegisterClipboardFormatW(s: *const u16) -> u32;
    pub fn SetTimer(h: H, id: usize, ms: u32, cb: usize) -> usize;
    pub fn KillTimer(h: H, id: usize) -> i32;
    pub fn GetSystemMetrics(i: i32) -> i32;
    pub fn SetProcessDpiAwarenessContext(v: H) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(s: *const u16) -> H;
    pub fn GlobalAlloc(f: u32, n: usize) -> H;
    pub fn GlobalLock(h: H) -> *mut c_void;
    pub fn GlobalUnlock(h: H) -> i32;
    pub fn GlobalFree(h: H) -> H;
    pub fn GetLogicalDrives() -> u32;
    pub fn GetDriveTypeW(s: *const u16) -> u32;
    pub fn GetDiskFreeSpaceExW(s: *const u16, a: *mut u64, t: *mut u64, f: *mut u64) -> i32;
}
#[link(name = "comctl32")]
extern "system" {
    pub fn InitCommonControlsEx(p: *const INITCOMMONCONTROLSEX) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    pub fn GetStockObject(i: i32) -> H;
}
#[link(name = "gdi32")]
extern "system" {
    pub fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out: u32,
        clip: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> H;
    pub fn DeleteObject(h: H) -> i32;
}
#[link(name = "user32")]
extern "system" {
    pub fn GetDpiForWindow(h: H) -> u32;
    pub fn SetWindowPos(h: H, after: H, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
}
#[link(name = "uxtheme")]
extern "system" {
    pub fn SetWindowTheme(h: H, sub: *const u16, id: *const u16) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    pub fn SHGetFileInfoW(
        path: *const u16,
        attr: u32,
        info: *mut SHFILEINFOW,
        sz: u32,
        flags: u32,
    ) -> H;
    pub fn SHFileOperationW(op: *mut SHFILEOPSTRUCTW) -> i32;
    pub fn ShellExecuteW(
        h: H,
        verb: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> H;
    pub fn DragQueryFileW(drop: H, index: u32, buf: *mut u16, len: u32) -> u32;
    pub fn SHParseDisplayName(
        name: *const u16,
        bc: H,
        pidl: *mut H,
        attrs: u32,
        out: *mut u32,
    ) -> i32;
    pub fn SHBindToParent(pidl: H, iid: *const GUID, parent: *mut H, child: *mut H) -> i32;
    pub fn ILFindLastID(pidl: H) -> H;
}
#[link(name = "ole32")]
extern "system" {
    pub fn CoCreateInstance(
        clsid: *const GUID,
        outer: *mut c_void,
        context: u32,
        iid: *const GUID,
        out: *mut H,
    ) -> i32;
    pub fn CoInitializeEx(p: *mut c_void, flags: u32) -> i32;
    pub fn CoUninitialize();
    pub fn CoTaskMemFree(p: *mut c_void);
}
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub unsafe fn read_wide(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}
pub unsafe fn window_text(h: H) -> String {
    let n = GetWindowTextLengthW(h).max(0) as usize;
    let mut b = vec![0u16; n + 1];
    GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32);
    String::from_utf16_lossy(&b[..n])
}
