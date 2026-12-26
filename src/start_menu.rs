use super::{launch_explorer, Entry};
use crate::{popup, theme, win::*};
use std::{
    cell::RefCell,
    path::Path,
    ptr::{null, null_mut},
};
#[link(name = "user32")]
extern "system" {
    fn FillRect(dc: H, rect: *const RECT, brush: H) -> i32;
    fn SetForegroundWindow(hwnd: H) -> i32;
}
type Subclass = unsafe extern "system" fn(H, u32, WP, LP, usize, usize) -> LRESULT;
#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(hwnd: H, proc: Subclass, id: usize, data: usize) -> i32;
    fn DefSubclassProc(hwnd: H, msg: u32, w: WP, l: LP) -> LRESULT;
}
unsafe extern "system" fn list_proc(
    hwnd: H,
    msg: u32,
    w: WP,
    l: LP,
    _: usize,
    owner: usize,
) -> LRESULT {
    if msg == 0x0205 {
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        let packed = ((p.y as u16 as usize) << 16 | p.x as u16 as usize) as LP;
        PostMessageW(owner as H, 0x8051, 0, packed);
        return 0;
    }
    DefSubclassProc(hwnd, msg, w, l)
}

struct State {
    hwnd: H,
    edit: H,
    list: H,
    apps: Vec<Entry>,
    visible: Vec<usize>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn matches_query(name: &str, query: &str) -> bool {
    name.to_lowercase().contains(&query.trim().to_lowercase())
}

unsafe fn populate(s: &mut State) {
    let query = window_text(s.edit);
    s.visible = s
        .apps
        .iter()
        .enumerate()
        .filter_map(|(i, a)| matches_query(&a.name, &query).then_some(i))
        .collect();
    SendMessageW(s.list, 0x184, 0, 0); // LB_RESETCONTENT
    for &i in &s.visible {
        SendMessageW(s.list, 0x180, 0, wide(&s.apps[i].name).as_ptr() as LP);
    }
    if !s.visible.is_empty() {
        SendMessageW(s.list, 0x186, 0, 0); // LB_SETCURSEL
    }
}

unsafe fn launch() {
    let choice = STATE.with(|state| {
        let s = state.try_borrow().ok()?;
        let s = s.as_ref()?;
        let selected = SendMessageW(s.list, 0x188, 0, 0);
        let index = *s.visible.get(usize::try_from(selected).ok()?)?;
        Some((s.hwnd, s.apps[index].clone()))
    });
    if let Some((hwnd, app)) = choice {
        PostMessageW(hwnd, 0x10, 0, 0);
        if let Some(target) = app.target {
            crate::shell::open(hwnd, Path::new(&target));
        } else {
            launch_explorer();
        }
    }
}
unsafe fn context_menu(hwnd: H, l: LP) {
    let mut point = POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    };
    if l == -1 {
        GetCursorPos(&mut point);
    }
    let entry = STATE.with(|state| {
        let state = state.try_borrow().ok()?;
        let s = state.as_ref()?;
        let index = if l == -1 {
            usize::try_from(SendMessageW(s.list, 0x188, 0, 0)).ok()?
        } else {
            let mut p = point;
            ScreenToClient(s.list, &mut p);
            let hit = SendMessageW(
                s.list,
                0x1a9,
                0,
                ((p.y as u16 as usize) << 16 | p.x as u16 as usize) as LP,
            ) as u32;
            if hit >> 16 != 0 {
                return None;
            }
            (hit & 0xffff) as usize
        };
        s.visible.get(index).map(|&i| s.apps[i].clone())
    });
    let Some(entry) = entry else {
        return;
    };
    let mut popup = popup::Popup::new(hwnd);
    let menu = popup.root();
    popup.add(menu, 0, 1, "Open");
    if entry.target.is_some() {
        popup.add(menu, 0, 2, "Pin to Rust taskbar");
    }
    SetForegroundWindow(hwnd);
    let id = TrackPopupMenu(menu, 0x100 | 2 | 0x20, point.x, point.y, 0, hwnd, null());
    PostMessageW(hwnd, 0, 0, 0);
    drop(popup);
    match id {
        1 => {
            if let Some(target) = entry.target {
                PostMessageW(hwnd, 0x10, 0, 0);
                crate::shell::open(hwnd, Path::new(&target));
            } else {
                PostMessageW(hwnd, 0x10, 0, 0);
                launch_explorer();
            }
        }
        2 => {
            super::pin(entry);
        }
        _ => (),
    }
}

unsafe extern "system" fn wndproc(hwnd: H, msg: u32, w: WP, l: LP) -> LRESULT {
    if msg == 0x2c && popup::measure(l) {
        return 1;
    }
    if msg == 0x2b && popup::draw(l) {
        return 1;
    }
    match msg {
        0x007b | 0x8051 => {
            context_menu(hwnd, l);
            return 0;
        }
        0x0010 => {
            DestroyWindow(hwnd);
            return 0;
        }
        0x0002 => {
            STATE.with(|state| {
                if let Ok(mut state) = state.try_borrow_mut() {
                    if state.as_ref().is_some_and(|s| s.hwnd == hwnd) {
                        state.take();
                    }
                }
            });
            return 0;
        }
        0x0006 if w & 0xffff == 0 => {
            PostMessageW(hwnd, 0x10, 0, 0);
            return 0;
        }
        0x0133 | 0x0134 | 0x0135 | 0x0138 if w != 0 => {
            return theme::control_color(w as H, msg != 0x0135);
        }
        0x0014 if w != 0 => {
            let mut r = RECT::default();
            GetClientRect(hwnd, &mut r);
            FillRect(w as H, &r, theme::control_color(w as H, false));
            return 1;
        }
        0x0111 => {
            let id = w & 0xffff;
            let notification = (w >> 16) & 0xffff;
            if id == 11 && notification == 0x300 {
                STATE.with(|state| {
                    if let Ok(mut state) = state.try_borrow_mut() {
                        if let Some(s) = state.as_mut() {
                            populate(s);
                        }
                    }
                });
            } else if id == 12 && notification == 2 {
                launch();
            }
            return 0;
        }
        _ => (),
    }
    DefWindowProcW(hwnd, msg, w, l)
}

pub unsafe fn show(owner: H, bar: RECT, apps: &[Entry], font: H) {
    if STATE.with(|state| state.borrow().is_some()) {
        close();
        return;
    }
    let instance = GetModuleHandleW(null());
    let class = wide("RustExplorerStartMenu");
    let wc = WNDCLASSW {
        style: 3,
        lpfnWndProc: Some(wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: instance,
        hIcon: 0,
        hCursor: LoadCursorW(0, 32512usize as *const u16),
        hbrBackground: 0,
        lpszMenuName: null(),
        lpszClassName: class.as_ptr(),
    };
    RegisterClassW(&wc);
    let dpi = GetDpiForWindow(owner).max(96) as i32;
    let scale = |n: i32| (n * dpi + 48) / 96;
    let width = scale(420).min(GetSystemMetrics(0));
    let height = scale(500).min((bar.top - scale(12)).max(scale(100)));
    let hwnd = CreateWindowExW(
        0x80 | 0x8,
        class.as_ptr(),
        wide("Start").as_ptr(),
        0x80000000 | 0x02000000,
        bar.left + (GetSystemMetrics(0) - width) / 2,
        bar.top - height - scale(8),
        width,
        height,
        owner,
        0,
        instance,
        null_mut(),
    );
    if hwnd == 0 {
        return;
    }
    let edit = CreateWindowExW(
        0x200,
        wide("EDIT").as_ptr(),
        wide("").as_ptr(),
        0x50010080,
        scale(14),
        scale(14),
        width - scale(28),
        scale(34),
        hwnd,
        11,
        instance,
        null_mut(),
    );
    let list = CreateWindowExW(
        0,
        wide("LISTBOX").as_ptr(),
        wide("").as_ptr(),
        0x50210101,
        scale(14),
        scale(60),
        width - scale(28),
        height - scale(74),
        hwnd,
        12,
        instance,
        null_mut(),
    );
    if edit == 0 || list == 0 {
        DestroyWindow(hwnd);
        return;
    }
    SetWindowSubclass(list, list_proc, 1, hwnd as usize);
    SendMessageW(edit, 0x30, font as WP, 1);
    SendMessageW(list, 0x30, font as WP, 1);
    SendMessageW(edit, 0x1501, 0, wide("Search apps").as_ptr() as LP);
    let mut entries = vec![Entry {
        name: "Rust Explorer".into(),
        target: None,
    }];
    entries.extend_from_slice(apps);
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        *state = Some(State {
            hwnd,
            edit,
            list,
            apps: entries,
            visible: Vec::new(),
        });
        populate(state.as_mut().unwrap());
    });
    ShowWindow(hwnd, 5);
    SetFocus(edit);
}

pub unsafe fn handle_key(msg: &MSG) -> bool {
    let handles = STATE.with(|state| {
        state
            .try_borrow()
            .ok()
            .and_then(|s| s.as_ref().map(|s| (s.hwnd, s.edit, s.list)))
    });
    let Some((hwnd, edit, list)) = handles else {
        return false;
    };
    if ![hwnd, edit, list].contains(&msg.hwnd) {
        return false;
    }
    match msg.wParam {
        0x1b => {
            PostMessageW(hwnd, 0x10, 0, 0);
            true
        }
        0x0d => {
            launch();
            true
        }
        0x26 | 0x28 if msg.hwnd == edit => {
            let current = SendMessageW(list, 0x188, 0, 0);
            let count = SendMessageW(list, 0x18b, 0, 0);
            if count > 0 {
                let next = if msg.wParam == 0x26 {
                    (current - 1).max(0)
                } else {
                    (current + 1).min(count - 1)
                };
                SendMessageW(list, 0x186, next as WP, 0);
            }
            true
        }
        _ => false,
    }
}

pub unsafe fn close() {
    let hwnd = STATE.with(|state| {
        state
            .try_borrow()
            .ok()
            .and_then(|s| s.as_ref().map(|s| s.hwnd))
    });
    if let Some(hwnd) = hwnd {
        DestroyWindow(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_is_case_insensitive_and_trims_input() {
        assert!(matches_query("Windows Terminal", " terminal "));
        assert!(matches_query("Rust Explorer", ""));
        assert!(!matches_query("Rust Explorer", "terminal"));
    }
}
