use crate::win::*;
use std::{cell::Cell, ffi::c_void, ptr::null_mut};

#[repr(C)]
struct Startup {
    version: u32,
    callback: *mut c_void,
    no_thread: i32,
    no_codecs: i32,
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
#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const Startup, output: *mut c_void) -> i32;
    fn GdiplusShutdown(token: usize);
    fn GdipLoadImageFromFile(name: *const u16, image: *mut *mut c_void) -> i32;
    fn GdipDisposeImage(image: *mut c_void) -> i32;
    fn GdipGetImageWidth(image: *mut c_void, width: *mut u32) -> i32;
    fn GdipGetImageHeight(image: *mut c_void, height: *mut u32) -> i32;
    fn GdipCreateFromHDC(dc: H, graphics: *mut *mut c_void) -> i32;
    fn GdipDeleteGraphics(graphics: *mut c_void) -> i32;
    fn GdipDrawImageRectI(
        graphics: *mut c_void,
        image: *mut c_void,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    ) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, flags: u32) -> i32;
    fn BeginPaint(hwnd: H, paint: *mut Paint) -> H;
    fn EndPaint(hwnd: H, paint: *const Paint) -> i32;
    fn FillRect(dc: H, rect: *const RECT, brush: H) -> i32;
    fn GetSysColorBrush(index: i32) -> H;
}
thread_local! { static ART:Cell<(usize,*mut c_void,u32,u32)>=const {Cell::new((0,null_mut(),0,0))}; }
thread_local! { static WINDOW:Cell<H>=const {Cell::new(0)}; }
pub fn set_window(hwnd: H) {
    WINDOW.with(|w| w.set(hwnd));
}
pub fn is_window(hwnd: H) -> bool {
    hwnd != 0 && WINDOW.with(Cell::get) == hwnd
}
pub unsafe fn init() {
    let mut path = [0u16; 260];
    if SystemParametersInfoW(0x73, 260, path.as_mut_ptr() as *mut c_void, 0) == 0 || path[0] == 0 {
        return;
    }
    let mut token = 0;
    let input = Startup {
        version: 1,
        callback: null_mut(),
        no_thread: 0,
        no_codecs: 0,
    };
    if GdiplusStartup(&mut token, &input, null_mut()) != 0 {
        return;
    }
    let mut image = null_mut();
    if GdipLoadImageFromFile(path.as_ptr(), &mut image) != 0 || image.is_null() {
        GdiplusShutdown(token);
        return;
    }
    let (mut w, mut h) = (0, 0);
    GdipGetImageWidth(image, &mut w);
    GdipGetImageHeight(image, &mut h);
    ART.with(|a| a.set((token, image, w, h)));
}
pub unsafe fn shutdown() {
    let (token, image, _, _) = ART.with(Cell::get);
    if !image.is_null() {
        GdipDisposeImage(image);
    }
    if token != 0 {
        GdiplusShutdown(token);
    }
    ART.with(|a| a.set((0, null_mut(), 0, 0)));
}
pub unsafe fn draw(hwnd: H, dc: H) {
    let mut r = RECT::default();
    GetClientRect(hwnd, &mut r);
    FillRect(dc, &r, GetSysColorBrush(1));
    let (_, image, iw, ih) = ART.with(Cell::get);
    if image.is_null() || iw == 0 || ih == 0 {
        return;
    }
    let scale = (r.right as f64 / iw as f64).max(r.bottom as f64 / ih as f64);
    let w = (iw as f64 * scale).ceil() as i32;
    let h = (ih as f64 * scale).ceil() as i32;
    let mut g = null_mut();
    if GdipCreateFromHDC(dc, &mut g) == 0 && !g.is_null() {
        GdipDrawImageRectI(g, image, (r.right - w) / 2, (r.bottom - h) / 2, w, h);
        GdipDeleteGraphics(g);
    }
}
pub unsafe fn paint(hwnd: H) {
    let mut p: Paint = std::mem::zeroed();
    let dc = BeginPaint(hwnd, &mut p);
    if dc != 0 {
        draw(hwnd, dc);
    }
    EndPaint(hwnd, &p);
}
