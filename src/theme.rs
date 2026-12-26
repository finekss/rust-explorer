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
pub unsafe fn highlight_text() -> u32 {
    let p = palette();
    if p.high_contrast {
        GetSysColor(14)
    } else {
        p.text
    }
}
pub unsafe fn system_palette() -> Palette {
    let current = palette();
    if current.high_contrast {
        return current;
    }
    let mut light = 1u32;
    let mut size = 4;
    let status = RegGetValueW(
        0x80000001u32 as i32 as H,
        wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize").as_ptr(),
        wide("SystemUsesLightTheme").as_ptr(),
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
    attach_header(hwnd);
}

type Subclass = unsafe extern "system" fn(H, u32, WP, LP, usize, usize) -> LRESULT;
#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(hwnd: H, proc: Subclass, id: usize, data: usize) -> i32;
    fn RemoveWindowSubclass(hwnd: H, proc: Subclass, id: usize) -> i32;
    fn DefSubclassProc(hwnd: H, msg: u32, w: WP, l: LP) -> LRESULT;
}
#[repr(C)]
struct Paint {
    dc: H,
    erase: i32,
    rect: RECT,
    restore: i32,
    update: i32,
    reserved: [u8; 32],
}
#[repr(C)]
struct HeaderItem {
    mask: u32,
    width: i32,
    text: *mut u16,
    bitmap: H,
    capacity: i32,
    format: i32,
    param: LP,
    image: i32,
    order: i32,
    ty: u32,
    filter: *mut c_void,
    state: u32,
}
#[link(name = "user32")]
extern "system" {
    fn BeginPaint(hwnd: H, paint: *mut Paint) -> H;
    fn EndPaint(hwnd: H, paint: *const Paint) -> i32;
    fn DrawTextW(dc: H, text: *const u16, length: i32, rect: *mut RECT, format: u32) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn SelectObject(dc: H, object: H) -> H;
    fn SetBkMode(dc: H, mode: i32) -> i32;
}
pub unsafe fn attach_header(list: H) {
    let header = SendMessageW(list, 0x101f, 0, 0);
    if header != 0 {
        SetWindowSubclass(header, header_proc, 0x52544844, 0);
    }
}
unsafe fn paint_header(hwnd: H, dc: H) {
    let p = palette();
    let mut bounds = RECT::default();
    GetClientRect(hwnd, &mut bounds);
    let bg = CreateSolidBrush(p.background);
    let border = CreateSolidBrush(p.border);
    FillRect(dc, &bounds, bg);
    let font = SendMessageW(hwnd, 0x31, 0, 0);
    let old = if font != 0 { SelectObject(dc, font) } else { 0 };
    SetBkMode(dc, 1);
    SetTextColor(dc, p.text);
    let count = SendMessageW(hwnd, 0x1200, 0, 0).max(0);
    for i in 0..count {
        let mut rect = RECT::default();
        if SendMessageW(hwnd, 0x1207, i as WP, &mut rect as *mut _ as LP) == 0 {
            continue;
        }
        let mut text = [0u16; 256];
        let mut item: HeaderItem = std::mem::zeroed();
        item.mask = 2;
        item.text = text.as_mut_ptr();
        item.capacity = text.len() as i32;
        SendMessageW(hwnd, 0x120b, i as WP, &mut item as *mut _ as LP);
        let line = RECT {
            left: rect.right - 1,
            top: rect.top + 5,
            right: rect.right,
            bottom: rect.bottom - 5,
        };
        FillRect(dc, &line, border);
        rect.left += 6;
        rect.right -= 4;
        DrawTextW(dc, text.as_ptr(), -1, &mut rect, 0x4 | 0x20 | 0x8000);
    }
    if old != 0 {
        SelectObject(dc, old);
    }
    DeleteObject(bg);
    DeleteObject(border);
}
unsafe extern "system" fn header_proc(
    hwnd: H,
    msg: u32,
    w: WP,
    l: LP,
    id: usize,
    _: usize,
) -> LRESULT {
    let p = palette();
    if p.dark && !p.high_contrast {
        match msg {
            0x000f => {
                let mut paint: Paint = std::mem::zeroed();
                let dc = BeginPaint(hwnd, &mut paint);
                if dc != 0 {
                    paint_header(hwnd, dc);
                }
                EndPaint(hwnd, &paint);
                return 0;
            }
            0x0014 => return 1,
            0x0318 if w != 0 => {
                paint_header(hwnd, w as H);
                return 1;
            }
            _ => (),
        }
    }
    if msg == 0x0082 {
        RemoveWindowSubclass(hwnd, header_proc, id);
    }
    DefSubclassProc(hwnd, msg, w, l)
}
pub unsafe fn tree(hwnd: H) {
    let p = palette();
    SetWindowTheme(hwnd, wide("Explorer").as_ptr(), null());
    SendMessageW(hwnd, 0x111d, 0, p.background as LP);
    SendMessageW(hwnd, 0x111e, 0, p.text as LP);
}
#[repr(C)]
struct CustomDraw {
    hdr: NMHDR,
    stage: u32,
    dc: H,
    rect: RECT,
    item: usize,
    state: u32,
    param: LP,
}
#[repr(C)]
struct TreeDraw {
    base: CustomDraw,
    text: u32,
    background: u32,
    level: i32,
}
pub unsafe fn tree_draw(l: LP) -> Option<LRESULT> {
    let d = &mut *(l as *mut TreeDraw);
    match d.base.stage {
        1 => Some(0x20),
        0x10001 => {
            let p = palette();
            d.text = if p.high_contrast && d.base.state & (1 | 0x40) != 0 {
                highlight_text()
            } else {
                p.text
            };
            d.background = if d.base.state & 1 != 0 {
                p.pressed
            } else if d.base.state & 0x40 != 0 {
                p.hover
            } else {
                p.background
            };
            d.base.state &= !0x10;
            Some(2)
        }
        _ => Some(0),
    }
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
    let result = STATE.with(|s| FillRect(dc, &rect, s.borrow().brushes[1]));
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let scale = |n: i32| (n * dpi + 48) / 96;
    let pad = scale(8);
    let search_w = (rect.right / 4).clamp(scale(110), scale(240));
    let search = RECT {
        left: rect.right - search_w - pad,
        top: scale(40),
        right: rect.right - pad,
        bottom: scale(72),
    };
    if search.left > 0 {
        crate::ui::draw_field(dc, search, dpi, true);
    }
    let border = CreateSolidBrush(palette().border);
    for y in [scale(76), scale(116)] {
        FillRect(
            dc,
            &RECT {
                left: 0,
                top: y,
                right: rect.right,
                bottom: y + 1,
            },
            border,
        );
    }
    for x in [scale(158), scale(348), scale(533)] {
        FillRect(
            dc,
            &RECT {
                left: x,
                top: scale(84),
                right: x + 1,
                bottom: scale(106),
            },
            border,
        );
    }
    DeleteObject(border);
    crate::frame::paint(hwnd, dc);
    result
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
