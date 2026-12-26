use crate::{theme, win::*};
use std::cell::Cell;

#[repr(C)]
struct DrawItem {
    ctl_type: u32,
    id: u32,
    item: u32,
    action: u32,
    state: u32,
    hwnd: H,
    dc: H,
    rect: RECT,
    data: usize,
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: u32) -> H;
    fn CreatePen(style: i32, width: i32, color: u32) -> H;
    fn SelectObject(dc: H, obj: H) -> H;
    fn RoundRect(dc: H, l: i32, t: i32, r: i32, b: i32, ew: i32, eh: i32) -> i32;
    fn SetBkMode(dc: H, mode: i32) -> i32;
    fn SetTextColor(dc: H, color: u32) -> u32;
}
#[link(name = "user32")]
extern "system" {
    fn DrawTextW(dc: H, text: *const u16, n: i32, rect: *mut RECT, format: u32) -> i32;
    fn FillRect(dc: H, rect: *const RECT, brush: H) -> i32;
    fn DrawFocusRect(dc: H, rect: *const RECT) -> i32;
    fn GetWindowRect(hwnd: H, rect: *mut RECT) -> i32;
}
thread_local! {static ICON_FONT:Cell<H>=const {Cell::new(0)};}
pub unsafe fn init(hwnd: H) {
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let f = CreateFontW(
        -(17 * dpi / 96),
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
    ICON_FONT.with(|c| c.set(f));
}
pub unsafe fn shutdown() {
    let f = ICON_FONT.with(Cell::get);
    if f != 0 {
        DeleteObject(f);
    }
    ICON_FONT.with(|c| c.set(0));
}
pub unsafe fn draw(l: LP) -> bool {
    if l == 0 {
        return false;
    }
    let d = &*(l as *const DrawItem);
    if d.ctl_type == 101 {
        draw_tab(d);
        return true;
    }
    if d.ctl_type != 4 || !matches!(d.id,101..=118|130..=132|299..=399) {
        return false;
    }
    let mut r = d.rect;
    let dc = d.dc;
    let p = theme::palette();
    let dpi = GetDpiForWindow(d.hwnd).max(96) as i32;
    let s = |n: i32| n * dpi / 96;
    let base = CreateSolidBrush(if (300..=399).contains(&d.id) {
        p.field
    } else {
        p.chrome
    });
    FillRect(dc, &r, base);
    DeleteObject(base);
    if d.id == 299 {
        draw_field(dc, r, dpi, false);
        return true;
    }
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    let mut wr = RECT::default();
    GetWindowRect(d.hwnd, &mut wr);
    let hot = pt.x >= wr.left && pt.x < wr.right && pt.y >= wr.top && pt.y < wr.bottom;
    if hot || d.state & 1 != 0 {
        let brush = CreateSolidBrush(if d.state & 1 != 0 { p.pressed } else { p.hover });
        let old = SelectObject(dc, brush);
        let pen = SelectObject(dc, GetStockObject(8));
        RoundRect(dc, r.left, r.top, r.right, r.bottom, s(7), s(7));
        SelectObject(dc, pen);
        SelectObject(dc, old);
        DeleteObject(brush);
    }
    SetBkMode(dc, 1);
    SetTextColor(dc, if d.state & 4 != 0 { p.muted } else { p.text });
    let glyph = match d.id {
        101 => Some("\u{e72b}"),
        102 => Some("\u{e72a}"),
        103 => Some("\u{e74a}"),
        104 => Some("\u{e72c}"),
        110 => Some("\u{e8f4}"),
        111 => Some("\u{e8c6}"),
        112 => Some("\u{e8c8}"),
        113 => Some("\u{e77f}"),
        114 => Some("\u{e8ac}"),
        115 => Some("\u{e74d}"),
        116 => Some("\u{e8a9}"),
        117 => Some("\u{e712}"),
        118 => Some("\u{e8cb}"),
        130 => Some("\u{e710}"),
        131 => Some("\u{e8bb}"),
        132 => Some("\u{e8a9}"),
        _ => None,
    };
    let font = SendMessageW(d.hwnd, 0x31, 0, 0);
    if let Some(g) = glyph {
        let icon = ICON_FONT.with(Cell::get);
        let old = SelectObject(dc, icon);
        let with_text = matches!(d.id, 110 | 116 | 118 | 132);
        if with_text {
            r.left += s(10);
            r.right = r.left + s(22);
        }
        DrawTextW(dc, wide(g).as_ptr(), -1, &mut r, 0x1 | 0x4 | 0x20);
        SelectObject(dc, if font != 0 { font } else { old });
        if with_text {
            let mut t = d.rect;
            t.left += s(36);
            let label = match d.id {
                110 => "New folder",
                118 => "Sort ▾",
                132 => "Details",
                _ => "View ▾",
            };
            DrawTextW(dc, wide(label).as_ptr(), -1, &mut t, 0x4 | 0x20 | 0x8000);
        }
    } else if d.id != 299 {
        let old = SelectObject(dc, font);
        let text = window_text(d.hwnd);
        r.left += s(5);
        DrawTextW(dc, wide(&text).as_ptr(), -1, &mut r, 0x4 | 0x20 | 0x8000);
        SelectObject(dc, old);
    }
    if d.state & 0x10 != 0 {
        let mut f = d.rect;
        f.left += 2;
        f.top += 2;
        f.right -= 2;
        f.bottom -= 2;
        DrawFocusRect(dc, &f);
    }
    true
}

pub unsafe fn draw_field(dc: H, r: RECT, dpi: i32, search: bool) {
    let p = theme::palette();
    let s = |n: i32| (n * dpi + 48) / 96;
    let brush = CreateSolidBrush(p.field);
    let pen = CreatePen(0, 1, p.border);
    let old_brush = SelectObject(dc, brush);
    // Frame the rounded field with a thin system-colored outline.
    let old_pen = SelectObject(dc, pen);
    RoundRect(dc, r.left, r.top, r.right, r.bottom, s(8), s(8));
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
    DeleteObject(pen);
    DeleteObject(brush);
    if search {
        SetBkMode(dc, 1);
        SetTextColor(dc, p.muted);
        let old = SelectObject(dc, ICON_FONT.with(Cell::get));
        let mut icon = RECT {
            left: r.right - s(30),
            right: r.right - s(6),
            ..r
        };
        DrawTextW(
            dc,
            wide("\u{e721}").as_ptr(),
            -1,
            &mut icon,
            0x1 | 0x4 | 0x20,
        );
        SelectObject(dc, old);
    }
}

unsafe fn draw_tab(d: &DrawItem) {
    let p = theme::palette();
    let dpi = GetDpiForWindow(d.hwnd).max(96) as i32;
    let s = |n: i32| (n * dpi + 48) / 96;
    let mut r = d.rect;
    let background = CreateSolidBrush(p.chrome);
    FillRect(d.dc, &r, background);
    DeleteObject(background);
    r.left += s(2);
    r.right -= s(2);
    r.top += s(2);
    let brush = CreateSolidBrush(if d.state & 1 != 0 {
        p.background
    } else {
        p.chrome
    });
    let old_brush = SelectObject(d.dc, brush);
    let old_pen = SelectObject(d.dc, GetStockObject(8));
    RoundRect(d.dc, r.left, r.top, r.right, r.bottom + s(4), s(9), s(9));
    SelectObject(d.dc, old_pen);
    SelectObject(d.dc, old_brush);
    DeleteObject(brush);
    if d.item == u32::MAX {
        return;
    }
    let mut text = [0u16; 256];
    let mut item: TCITEMW = std::mem::zeroed();
    item.mask = 1;
    item.pszText = text.as_mut_ptr();
    item.cchTextMax = text.len() as i32;
    if SendMessageW(d.hwnd, 0x133c, d.item as WP, &mut item as *mut _ as LP) == 0 {
        return;
    }
    SetBkMode(d.dc, 1);
    SetTextColor(d.dc, p.text);
    let font = SendMessageW(d.hwnd, 0x31, 0, 0);
    let old = SelectObject(d.dc, ICON_FONT.with(Cell::get));
    let mut icon = r;
    icon.left += s(8);
    icon.right = icon.left + s(20);
    DrawTextW(
        d.dc,
        wide("\u{e8b7}").as_ptr(),
        -1,
        &mut icon,
        0x1 | 0x4 | 0x20,
    );
    SelectObject(d.dc, font);
    let mut label = r;
    label.left += s(33);
    label.right -= s(28);
    DrawTextW(d.dc, text.as_ptr(), -1, &mut label, 0x4 | 0x20 | 0x8000);
    SelectObject(d.dc, old);
}
