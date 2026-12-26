use crate::win::*;
use std::{
    cell::RefCell,
    ffi::c_void,
    ptr::{null, null_mut},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    pub high_contrast: bool,
    pub background: u32,
    pub chrome: u32,
    pub field: u32,
    pub text: u32,
    pub muted: u32,
    pub hover: u32,
    pub pressed: u32,
    pub border: u32,
}

// Win32 colors use 0x00bbggrr.
const LIGHT: Palette = Palette {
    dark: false,
    high_contrast: false,
    background: 0x00fafafa,
    chrome: 0x00f3f3f3,
    field: 0x00ffffff,
    text: 0x001b1b1b,
    muted: 0x00606060,
    hover: 0x00e7e7e7,
    pressed: 0x00d9d9d9,
    border: 0x00dedede,
};
const DARK: Palette = Palette {
    dark: true,
    high_contrast: false,
    background: 0x00191919,
    chrome: 0x00222222,
    field: 0x00383838,
    text: 0x00f4f4f4,
    muted: 0x00b8b8b8,
    hover: 0x00333333,
    pressed: 0x00424242,
    border: 0x00444444,
};
#[repr(C)]
struct HighContrast {
    size: u32,
    flags: u32,
    scheme: *mut u16,
}
#[link(name = "user32")]
extern "system" {
    fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, flags: u32) -> i32;
    fn GetSysColor(index: i32) -> u32;
    fn FillRect(dc: H, rect: *const RECT, brush: H) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: u32) -> H;
    fn SetTextColor(dc: H, color: u32) -> u32;
    fn SetBkColor(dc: H, color: u32) -> u32;
}
#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(
        key: H,
        sub: *const u16,
        value: *const u16,
        flags: u32,
        ty: *mut u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> i32;
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: H, attr: u32, value: *const c_void, size: u32) -> i32;
}
struct State {
    palette: Palette,
    brushes: [H; 3],
}
thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State { palette: LIGHT, brushes: [0; 3] }) };
}
unsafe fn read_palette() -> Palette {
    let mut hc = HighContrast {
        size: std::mem::size_of::<HighContrast>() as u32,
        flags: 0,
        scheme: null_mut(),
    };
    if SystemParametersInfoW(0x0042, hc.size, &mut hc as *mut _ as *mut c_void, 0) != 0
        && hc.flags & 1 != 0
    {
        return Palette {
            dark: false,
            high_contrast: true,
            background: GetSysColor(5),
            chrome: GetSysColor(15),
            field: GetSysColor(5),
            text: GetSysColor(8),
            muted: GetSysColor(8),
            hover: GetSysColor(13),
            pressed: GetSysColor(13),
            border: GetSysColor(8),
        };
    }
    let mut light = 1u32;
    let mut size = 4;
    let status = RegGetValueW(
        0x80000001u32 as i32 as H,
        wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize").as_ptr(),
        wide("AppsUseLightTheme").as_ptr(),
        0x10,
        null_mut(),
        &mut light as *mut _ as *mut c_void,
        &mut size,
    );
    if status == 0 && light == 0 {
        DARK
    } else {
        LIGHT
    }
}
pub fn palette() -> Palette {
    STATE.with(|s| s.borrow().palette)
}
pub unsafe fn refresh() -> bool {
    let p = read_palette();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.palette == p && s.brushes[0] != 0 {
            return false;
        }
        let brushes = [
            CreateSolidBrush(p.background),
            CreateSolidBrush(p.chrome),
            CreateSolidBrush(p.field),
        ];
        for b in s.brushes {
            if b != 0 {
                DeleteObject(b);
            }
        }
        s.palette = p;
        s.brushes = brushes;
        true
    })
}
pub unsafe fn frame(hwnd: H) {
    let p = palette();
    let dark = i32::from(p.dark && !p.high_contrast);
    DwmSetWindowAttribute(hwnd, 20, &dark as *const _ as *const c_void, 4);
}
pub unsafe fn list(hwnd: H) {
    let p = palette();
    SetWindowTheme(hwnd, wide("Explorer").as_ptr(), null());
    SendMessageW(hwnd, 0x1001, 0, p.background as LP);
    SendMessageW(hwnd, 0x1024, 0, p.text as LP);
    SendMessageW(hwnd, 0x1026, 0, p.background as LP);
}
pub unsafe fn tree(hwnd: H) {
    let p = palette();
    SetWindowTheme(hwnd, wide("Explorer").as_ptr(), null());
    SendMessageW(hwnd, 0x111d, 0, p.chrome as LP);
    SendMessageW(hwnd, 0x111e, 0, p.text as LP);
}
pub unsafe fn control_color(dc: H, field: bool) -> H {
    STATE.with(|s| {
        let s = s.borrow();
        let p = s.palette;
        SetTextColor(dc, p.text);
        SetBkColor(dc, if field { p.field } else { p.chrome });
        s.brushes[if field { 2 } else { 1 }]
    })
}
pub unsafe fn erase(dc: H, hwnd: H) -> i32 {
    let mut rect = RECT::default();
    GetClientRect(hwnd, &mut rect);
    STATE.with(|s| FillRect(dc, &rect, s.borrow().brushes[1]))
}
pub unsafe fn shutdown() {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        for b in s.brushes {
            if b != 0 {
                DeleteObject(b);
            }
        }
        s.brushes = [0; 3];
    });
}
