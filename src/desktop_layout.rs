use crate::{list_data::Row, model::Item, win::*};
use std::{cell::RefCell, collections::HashMap, path::PathBuf};

type Subclass = unsafe extern "system" fn(H, u32, WP, LP, usize, usize) -> LRESULT;
#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(hwnd: H, proc: Subclass, id: usize, data: usize) -> i32;
    fn DefSubclassProc(hwnd: H, msg: u32, w: WP, l: LP) -> LRESULT;
}
#[link(name = "user32")]
extern "system" {
    fn SetCapture(hwnd: H) -> H;
    fn ReleaseCapture() -> i32;
}
struct Drag {
    origin: POINT,
    items: Vec<(usize, POINT)>,
    moving: bool,
}
#[derive(Default)]
struct Layout {
    saved: HashMap<String, POINT>,
    keys: Vec<String>,
    drag: Option<Drag>,
    snap: bool,
    auto: bool,
}
thread_local! { static STATE: RefCell<Layout> = RefCell::new(Layout::default()); }

fn file() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| {
        PathBuf::from(p)
            .join("RustExplorer")
            .join("desktop-layout.txt")
    })
}
fn key(item: &Item) -> String {
    let s = item
        .shell_id
        .as_deref()
        .map(str::to_owned)
        .unwrap_or_else(|| item.path.to_string_lossy().into_owned())
        .to_lowercase();
    s.as_bytes().iter().map(|b| format!("{b:02x}")).collect()
}
pub unsafe fn install(list: H) {
    let mut state = Layout::default();
    state.snap = true;
    if let Some(text) = options_file().and_then(|p| std::fs::read_to_string(p).ok()) {
        let mut lines = text.lines();
        state.snap = lines.next().unwrap_or("true") == "true";
        state.auto = lines.next().unwrap_or("false") == "true";
    }
    if let Some(text) = file().and_then(|p| std::fs::read_to_string(p).ok()) {
        for line in text.lines() {
            let mut fields = line.split('\t');
            if let (Some(k), Some(x), Some(y)) = (fields.next(), fields.next(), fields.next()) {
                if let (Ok(x), Ok(y)) = (x.parse::<i32>(), y.parse::<i32>()) {
                    if x >= 0 && y >= 0 {
                        state.saved.insert(k.to_owned(), POINT { x, y });
                    }
                }
            }
        }
    }
    STATE.with(|s| *s.borrow_mut() = state);
    SetWindowSubclass(list, subclass, 1, 0);
}
fn options_file() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| {
        PathBuf::from(p)
            .join("RustExplorer")
            .join("desktop-options.txt")
    })
}
fn save_options() {
    let (snap, auto) = options();
    if let Some(path) = options_file() {
        if let Some(parent) = path.parent() {
            if std::fs::create_dir_all(parent).is_ok() {
                let _ = std::fs::write(path, format!("{snap}\n{auto}\n"));
            }
        }
    }
}
pub fn options() -> (bool, bool) {
    STATE.with(|s| {
        let s = s.borrow();
        (s.snap, s.auto)
    })
}
pub unsafe fn toggle_snap(list: H) {
    let snap = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.snap = !s.snap;
        s.snap
    });
    if snap {
        SendMessageW(list, 0x1016, 5, 0);
        save(list);
    }
    save_options();
}
pub fn toggle_auto() -> bool {
    let auto = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.auto = !s.auto;
        s.auto
    });
    save_options();
    auto
}
pub unsafe fn populate(list: H, items: &[Item], rows: &[Row]) {
    SendMessageW(list, 0x1009, 0, 0);
    let keys: Vec<_> = items.iter().map(key).collect();
    for (i, row) in rows.iter().enumerate() {
        let mut item: LVITEMW = std::mem::zeroed();
        item.mask = 3;
        item.iItem = i as i32;
        item.pszText = row.text[0].as_ptr() as *mut u16;
        item.iImage = row.icon;
        SendMessageW(list, 0x104d, 0, &mut item as *mut _ as LP);
    }
    let saved = STATE.with(|s| {
        let s = s.borrow();
        if s.auto {
            HashMap::new()
        } else {
            s.saved.clone()
        }
    });
    STATE.with(|s| s.borrow_mut().keys = keys.clone());
    let spacing = SendMessageW(list, 0x1033, 0, 0) as u32;
    let sx = (spacing & 0xffff).max(1) as i32;
    let sy = (spacing >> 16).max(1) as i32;
    let mut rect = RECT::default();
    GetClientRect(list, &mut rect);
    let per_column = (rect.bottom / sy).max(1);
    let mut used = std::collections::HashSet::new();
    let mut positions = vec![None; keys.len()];
    for (i, k) in keys.iter().enumerate() {
        if let Some(p) = saved.get(k) {
            if p.x < rect.right && p.y < rect.bottom {
                positions[i] = Some(*p);
                used.insert((p.x / sx, p.y / sy));
            }
        }
    }
    let mut cell = 0;
    for (i, pos) in positions.into_iter().enumerate() {
        let p = pos.unwrap_or_else(|| loop {
            let c = (cell / per_column, cell % per_column);
            cell += 1;
            if used.insert(c) {
                break POINT {
                    x: c.0 * sx,
                    y: c.1 * sy,
                };
            }
        });
        SendMessageW(list, 0x1031, i, &p as *const _ as LP);
    }
}
unsafe fn position(list: H, i: usize) -> Option<POINT> {
    let mut p = POINT::default();
    (SendMessageW(list, 0x1010, i, &mut p as *mut _ as LP) != 0).then_some(p)
}
unsafe fn save(list: H) {
    let keys = STATE.with(|s| s.borrow().keys.clone());
    let positions: Vec<_> = keys
        .into_iter()
        .enumerate()
        .filter_map(|(i, k)| position(list, i).map(|p| (k, p)))
        .collect();
    let text = STATE.with(|s| {
        let mut s = s.borrow_mut();
        for (k, p) in positions {
            s.saved.insert(k, p);
        }
        s.saved
            .iter()
            .map(|(k, p)| format!("{k}\t{}\t{}", p.x, p.y))
            .collect::<Vec<_>>()
            .join("\n")
    });
    if let Some(path) = file() {
        if let Some(parent) = path.parent() {
            if std::fs::create_dir_all(parent).is_ok() {
                let _ = std::fs::write(path, text);
            }
        }
    }
}
pub fn reset_positions() {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let keys = s.keys.clone();
        for key in keys {
            s.saved.remove(&key);
        }
    });
}
pub unsafe fn save_positions(list: H) {
    save(list);
}
fn point(l: LP) -> POINT {
    POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    }
}
#[repr(C)]
struct Hit {
    pt: POINT,
    flags: u32,
    item: i32,
    sub: i32,
    group: i32,
}
unsafe extern "system" fn subclass(hwnd: H, msg: u32, w: WP, l: LP, _: usize, _: usize) -> LRESULT {
    match msg {
        // The desktop is a fixed surface. Ignore scroll input and programmatic scrolling.
        0x020a | 0x020e | 0x0114 | 0x0115 | 0x1014 => 0,
        0x0201 => {
            let result = DefSubclassProc(hwnd, msg, w, l);
            let origin = point(l);
            let mut hit = Hit {
                pt: origin,
                flags: 0,
                item: -1,
                sub: 0,
                group: 0,
            };
            let index = SendMessageW(hwnd, 0x1012, 0, &mut hit as *mut _ as LP);
            if index >= 0 && GetKeyState(1) < 0 {
                let mut selected = Vec::new();
                let mut i = -1isize;
                loop {
                    i = SendMessageW(hwnd, 0x100c, i as WP, 2);
                    if i < 0 {
                        break;
                    }
                    if let Some(p) = position(hwnd, i as usize) {
                        selected.push((i as usize, p));
                    }
                }
                if !selected.is_empty() {
                    STATE.with(|s| {
                        s.borrow_mut().drag = Some(Drag {
                            origin,
                            items: selected,
                            moving: false,
                        })
                    });
                }
            }
            result
        }
        0x0200 => {
            if options().1 {
                return DefSubclassProc(hwnd, msg, w, l);
            }
            if w & 1 == 0 {
                STATE.with(|s| s.borrow_mut().drag = None);
                return DefSubclassProc(hwnd, msg, w, l);
            }
            let pt = point(l);
            let movement = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let d = s.drag.as_mut()?;
                let (dx, dy) = (pt.x - d.origin.x, pt.y - d.origin.y);
                if !d.moving && dx.abs() < 4 && dy.abs() < 4 {
                    return None;
                }
                let start = !d.moving;
                d.moving = true;
                Some((start, dx, dy, d.items.clone()))
            });
            if let Some((start, dx, dy, items)) = movement {
                if start {
                    SetCapture(hwnd);
                }
                let mut bounds = RECT::default();
                GetClientRect(hwnd, &mut bounds);
                let spacing = SendMessageW(hwnd, 0x1033, 0, 0) as u32;
                let sx = (spacing & 0xffff).max(1) as i32;
                let sy = (spacing >> 16).max(1) as i32;
                let max_x = (bounds.right - sx).max(0);
                let max_y = (bounds.bottom - sy).max(0);
                let min_dx = items.iter().map(|(_, p)| -p.x).max().unwrap_or(0);
                let max_dx = items.iter().map(|(_, p)| max_x - p.x).min().unwrap_or(0);
                let min_dy = items.iter().map(|(_, p)| -p.y).max().unwrap_or(0);
                let max_dy = items.iter().map(|(_, p)| max_y - p.y).min().unwrap_or(0);
                let dx = dx.clamp(min_dx.min(max_dx), max_dx.max(min_dx));
                let dy = dy.clamp(min_dy.min(max_dy), max_dy.max(min_dy));
                for (i, p) in items {
                    let p = POINT {
                        x: (p.x + dx).clamp(0, max_x),
                        y: (p.y + dy).clamp(0, max_y),
                    };
                    SendMessageW(hwnd, 0x1031, i, &p as *const _ as LP);
                }
                0
            } else {
                DefSubclassProc(hwnd, msg, w, l)
            }
        }
        0x0202 | 0x0215 => {
            let drag = STATE.with(|s| s.borrow_mut().drag.take());
            let result = DefSubclassProc(hwnd, msg, w, l);
            if drag.is_some_and(|d| d.moving) {
                if msg == 0x0202 {
                    ReleaseCapture();
                }
                if options().0 {
                    SendMessageW(hwnd, 0x1016, 5, 0);
                }
                save(hwnd);
            }
            result
        }
        _ => DefSubclassProc(hwnd, msg, w, l),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[link(name = "user32")]
    extern "system" {
        fn DestroyWindow(hwnd: H) -> i32;
    }

    #[test]
    fn restores_native_icon_positions() {
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: 1,
            });
            let instance = GetModuleHandleW(std::ptr::null());
            let parent = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                wide("").as_ptr(),
                0,
                0,
                0,
                500,
                400,
                0,
                0,
                instance,
                std::ptr::null_mut(),
            );
            assert_ne!(parent, 0);
            let list = CreateWindowExW(
                0,
                wide("SysListView32").as_ptr(),
                wide("").as_ptr(),
                0x40000000 | 0x0800,
                0,
                0,
                500,
                400,
                parent,
                0,
                instance,
                std::ptr::null_mut(),
            );
            assert_ne!(list, 0);
            let item = Item {
                path: "C:\\Example.txt".into(),
                name: "Example.txt".into(),
                dir: false,
                size: 0,
                modified: None,
                hidden: false,
                shell_id: None,
                icon: None,
                type_name: None,
            };
            let row = Row {
                text: [wide("Example.txt"), wide(""), wide(""), wide("")],
                icon: 0,
            };
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.saved.insert(key(&item), POINT { x: 120, y: 80 });
            });
            populate(list, &[item], &[row]);
            let p = position(list, 0).expect("native item position");
            DestroyWindow(parent);
            assert_eq!((p.x, p.y), (120, 80));
        }
    }
}
