use crate::{theme, win::*};
use std::{cell::RefCell, collections::HashSet};

struct Label {
    text: String,
    dpi: i32,
    submenu: bool,
}
thread_local! {
    static LABELS: RefCell<HashSet<usize>> = RefCell::new(HashSet::new());
}

#[repr(C)]
struct MenuInfo {
    size: u32,
    mask: u32,
    ty: u32,
    state: u32,
    id: u32,
    submenu: H,
    checked: H,
    unchecked: H,
    data: usize,
    text: *mut u16,
    length: u32,
    bitmap: H,
}
#[repr(C)]
struct Measure {
    ctl_type: u32,
    ctl_id: u32,
    item_id: u32,
    width: u32,
    height: u32,
    data: usize,
}
#[repr(C)]
struct Draw {
    ctl_type: u32,
    ctl_id: u32,
    item_id: u32,
    action: u32,
    state: u32,
    menu: H,
    dc: H,
    rect: RECT,
    data: usize,
}
#[link(name = "user32")]
extern "system" {
    fn GetMenuItemCount(menu: H) -> i32;
    fn SetMenuItemInfoW(menu: H, item: u32, by_position: i32, info: *const MenuInfo) -> i32;
    fn FillRect(dc: H, rect: *const RECT, brush: H) -> i32;
    fn DrawTextW(dc: H, text: *const u16, length: i32, rect: *mut RECT, format: u32) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: u32) -> H;
    fn SetTextColor(dc: H, color: u32) -> u32;
    fn SetBkMode(dc: H, mode: i32) -> i32;
}

pub struct Popup {
    root: H,
    dpi: i32,
    labels: Vec<Box<Label>>,
}
impl Popup {
    pub unsafe fn new(owner: H) -> Self {
        Self {
            root: CreatePopupMenu(),
            dpi: GetDpiForWindow(owner).max(96) as i32,
            labels: Vec::new(),
        }
    }
    pub fn root(&self) -> H {
        self.root
    }
    pub unsafe fn add(&mut self, menu: H, flags: u32, id: usize, text: &str) {
        if menu == 0 {
            return;
        }
        let pos = GetMenuItemCount(menu);
        if AppendMenuW(
            menu,
            flags,
            id,
            if flags & 0x800 != 0 {
                std::ptr::null()
            } else {
                wide(text).as_ptr()
            },
        ) == 0
        {
            return;
        }
        if flags & 0x800 != 0 || pos < 0 {
            return;
        }
        let label = Box::new(Label {
            text: text.into(),
            dpi: self.dpi,
            submenu: flags & 0x10 != 0,
        });
        let data = (&*label as *const Label) as usize;
        let mut wide_text = wide(text);
        let info = MenuInfo {
            size: std::mem::size_of::<MenuInfo>() as u32,
            mask: 0x100 | 0x20 | 0x40,
            ty: 0x100,
            state: 0,
            id: 0,
            submenu: 0,
            checked: 0,
            unchecked: 0,
            data,
            text: wide_text.as_mut_ptr(),
            length: wide_text.len() as u32 - 1,
            bitmap: 0,
        };
        if SetMenuItemInfoW(menu, pos as u32, 1, &info) != 0 {
            LABELS.with(|labels| {
                labels.borrow_mut().insert(data);
            });
            self.labels.push(label);
        }
    }
}
impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            if self.root != 0 {
                DestroyMenu(self.root);
            }
        }
        LABELS.with(|labels| {
            let mut labels = labels.borrow_mut();
            for label in &self.labels {
                labels.remove(&((&**label as *const Label) as usize));
            }
        });
    }
}
fn known(data: usize) -> bool {
    LABELS.with(|labels| labels.borrow().contains(&data))
}
pub unsafe fn measure(l: LP) -> bool {
    if l == 0 {
        return false;
    }
    let item = &mut *(l as *mut Measure);
    if item.ctl_type != 1 || !known(item.data) {
        return false;
    }
    let label = &*(item.data as *const Label);
    let scale = |n: u32| (n * label.dpi as u32 + 48) / 96;
    item.width = scale((label.text.encode_utf16().count() as u32 * 8 + 66).max(190));
    item.height = scale(32);
    true
}
pub unsafe fn draw(l: LP) -> bool {
    if l == 0 {
        return false;
    }
    let item = &*(l as *const Draw);
    if item.ctl_type != 1 || !known(item.data) {
        return false;
    }
    let label = &*(item.data as *const Label);
    let p = theme::palette();
    let scale = |n: i32| (n * label.dpi + 48) / 96;
    let bg = CreateSolidBrush(if item.state & 1 != 0 {
        p.hover
    } else {
        p.chrome
    });
    FillRect(item.dc, &item.rect, bg);
    DeleteObject(bg);
    SetBkMode(item.dc, 1);
    SetTextColor(item.dc, if item.state & 4 != 0 { p.muted } else { p.text });
    let mut r = item.rect;
    if item.state & 8 != 0 {
        let mut check = r;
        check.left += scale(8);
        check.right = check.left + scale(20);
        DrawTextW(
            item.dc,
            wide("✓").as_ptr(),
            -1,
            &mut check,
            0x1 | 0x4 | 0x20,
        );
    }
    r.left += scale(32);
    r.right -= scale(24);
    DrawTextW(
        item.dc,
        wide(&label.text).as_ptr(),
        -1,
        &mut r,
        0x4 | 0x20 | 0x8000,
    );
    if label.submenu {
        let mut arrow = item.rect;
        arrow.left = arrow.right - scale(24);
        DrawTextW(
            item.dc,
            wide("›").as_ptr(),
            -1,
            &mut arrow,
            0x1 | 0x4 | 0x20,
        );
    }
    true
}
