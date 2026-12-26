use crate::{theme, win::*};
use std::{cell::Cell, ptr::null};

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
    static HOVER: Cell<usize> = const { Cell::new(0) };
}
#[repr(C)]
struct TrackMouse {
    size: u32,
    flags: u32,
    hwnd: H,
    hover: u32,
}
#[link(name = "user32")]
extern "system" {
    fn IsZoomed(hwnd: H) -> i32;
    fn GetWindowRect(hwnd: H, rect: *mut RECT) -> i32;
    fn TrackMouseEvent(event: *mut TrackMouse) -> i32;
    fn InvalidateRect(hwnd: H, rect: *const RECT, erase: i32) -> i32;
    fn DrawTextW(dc: H, text: *const u16, count: i32, rect: *mut RECT, flags: u32) -> i32;
    fn FillRect(dc: H, rect: *const RECT, brush: H) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: u32) -> H;
    fn SelectObject(dc: H, object: H) -> H;
    fn SetTextColor(dc: H, color: u32) -> u32;
    fn SetBkMode(dc: H, mode: i32) -> i32;
}
pub fn enable(value: bool) {
    ENABLED.with(|s| s.set(value));
}
unsafe fn scale(hwnd: H, n: i32) -> i32 {
    (n * GetDpiForWindow(hwnd).max(96) as i32 + 48) / 96
}
pub unsafe fn paint(hwnd: H, dc: H) {
    if !ENABLED.with(Cell::get) {
        return;
    }
    let mut r = RECT::default();
    GetClientRect(hwnd, &mut r);
    let p = theme::palette();
    let font = CreateFontW(
        -scale(hwnd, 16),
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        wide("Segoe Fluent Icons").as_ptr(),
    );
    let old = SelectObject(dc, font);
    SetBkMode(dc, 1);
    let buttons = [
        (8, "\u{e921}"),
        (
            9,
            if IsZoomed(hwnd) != 0 {
                "\u{e923}"
            } else {
                "\u{e922}"
            },
        ),
        (20, "\u{e8bb}"),
    ];
    for (i, (hit, glyph)) in buttons.iter().enumerate() {
        let width = scale(hwnd, 46);
        let mut b = RECT {
            left: r.right - width * (3 - i as i32),
            top: 0,
            right: r.right - width * (2 - i as i32),
            bottom: scale(hwnd, 36),
        };
        if HOVER.with(Cell::get) == *hit {
            let brush = CreateSolidBrush(if *hit == 20 { 0x001b1bdc } else { p.hover });
            FillRect(dc, &b, brush);
            DeleteObject(brush);
        }
        SetTextColor(
            dc,
            if HOVER.with(Cell::get) == 20 && *hit == 20 {
                0x00ffffff
            } else {
                p.text
            },
        );
        DrawTextW(dc, wide(glyph).as_ptr(), -1, &mut b, 1 | 4 | 0x20);
    }
    SelectObject(dc, old);
    DeleteObject(font);
}
pub unsafe fn message(hwnd: H, msg: u32, w: WP, l: LP) -> Option<LRESULT> {
    if !ENABLED.with(Cell::get) {
        return None;
    }
    match msg {
        0x0083 if w != 0 && l != 0 => {
            // Let Windows calculate the side and bottom resize borders.
            let rect = l as *mut RECT;
            let top = (*rect).top;
            let result = DefWindowProcW(hwnd, msg, w, l);
            (*rect).top = top
                + if IsZoomed(hwnd) != 0 {
                    scale(hwnd, 8)
                } else {
                    scale(hwnd, 8)
                };
            Some(result)
        }
        0x0084 => {
            let x = l as i16 as i32;
            let y = (l >> 16) as i16 as i32;
            let mut wr = RECT::default();
            GetWindowRect(hwnd, &mut wr);
            let edge = scale(hwnd, 8);
            if IsZoomed(hwnd) == 0 {
                let left = x < wr.left + edge;
                let right = x >= wr.right - edge;
                let top = y < wr.top + edge;
                let bottom = y >= wr.bottom - edge;
                let hit = match (left, right, top, bottom) {
                    (true, _, true, _) => 13,
                    (_, true, true, _) => 14,
                    (true, _, _, true) => 16,
                    (_, true, _, true) => 17,
                    (true, _, _, _) => 10,
                    (_, true, _, _) => 11,
                    (_, _, true, _) => 12,
                    (_, _, _, true) => 15,
                    _ => 0,
                };
                if hit != 0 {
                    return Some(hit);
                }
            }
            let mut pt = POINT { x, y };
            ScreenToClient(hwnd, &mut pt);
            let mut r = RECT::default();
            GetClientRect(hwnd, &mut r);
            if pt.y >= 0 && pt.y < scale(hwnd, 36) {
                let width = scale(hwnd, 46);
                if pt.x >= r.right - width {
                    return Some(20);
                }
                if pt.x >= r.right - 2 * width {
                    return Some(9);
                }
                if pt.x >= r.right - 3 * width {
                    return Some(8);
                }
                return Some(2);
            }
            Some(1)
        }
        0x00a0 => {
            let hit = if matches!(w, 8 | 9 | 20) { w } else { 0 };
            HOVER.with(|s| {
                if s.replace(hit) != hit {
                    InvalidateRect(hwnd, null(), 1);
                }
            });
            let mut event = TrackMouse {
                size: std::mem::size_of::<TrackMouse>() as u32,
                flags: 2 | 0x10,
                hwnd,
                hover: 0,
            };
            TrackMouseEvent(&mut event);
            Some(0)
        }
        0x02a2 => {
            HOVER.with(|s| s.set(0));
            InvalidateRect(hwnd, null(), 1);
            Some(0)
        }
        0x00a1 if matches!(w, 8 | 9 | 20) => {
            let command = match w {
                8 => 0xf020,
                9 => {
                    if IsZoomed(hwnd) != 0 {
                        0xf120
                    } else {
                        0xf030
                    }
                }
                _ => 0xf060,
            };
            PostMessageW(hwnd, 0x0112, command, 0);
            Some(0)
        }
        0x0086 => Some(1),
        0x0085 => Some(0),
        _ => None,
    }
}
