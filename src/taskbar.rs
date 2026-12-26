use crate::{popup, theme, transfer, win::*};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver},
};
#[path = "start_menu.rs"]
mod start_menu;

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
struct AppBarData {
    size: u32,
    hwnd: H,
    callback: u32,
    edge: u32,
    rect: RECT,
    param: LP,
}
#[repr(C)]
#[derive(Default)]
struct SystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    millis: u16,
}
#[link(name = "user32")]
extern "system" {
    fn EnumWindows(callback: unsafe extern "system" fn(H, LP) -> i32, param: LP) -> i32;
    fn IsWindowVisible(hwnd: H) -> i32;
    fn IsWindow(hwnd: H) -> i32;
    fn IsIconic(hwnd: H) -> i32;
    fn GetWindow(hwnd: H, command: u32) -> H;
    fn GetForegroundWindow() -> H;
    fn SetForegroundWindow(hwnd: H) -> i32;
    fn GetClassLongPtrW(hwnd: H, index: i32) -> usize;
    fn BeginPaint(hwnd: H, paint: *mut Paint) -> H;
    fn EndPaint(hwnd: H, paint: *const Paint) -> i32;
    fn FillRect(dc: H, rect: *const RECT, brush: H) -> i32;
    fn DrawTextW(dc: H, text: *const u16, length: i32, rect: *mut RECT, flags: u32) -> i32;
    fn DrawIconEx(
        dc: H,
        x: i32,
        y: i32,
        icon: H,
        width: i32,
        height: i32,
        step: u32,
        brush: H,
        flags: u32,
    ) -> i32;
    fn InvalidateRect(hwnd: H, rect: *const RECT, erase: i32) -> i32;
    fn SendMessageTimeoutW(
        hwnd: H,
        msg: u32,
        w: WP,
        l: LP,
        flags: u32,
        timeout: u32,
        result: *mut usize,
    ) -> H;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: u32) -> H;
    fn SetTextColor(dc: H, color: u32) -> u32;
    fn SetBkMode(dc: H, mode: i32) -> i32;
    fn SelectObject(dc: H, object: H) -> H;
}
#[link(name = "shell32")]
extern "system" {
    fn SHAppBarMessage(msg: u32, data: *mut AppBarData) -> usize;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(time: *mut SystemTime);
}

#[derive(Clone, PartialEq, Eq)]
struct Task {
    hwnd: H,
    title: String,
    icon: H,
    minimized: bool,
}
#[derive(Clone)]
struct Entry {
    name: String,
    target: Option<String>,
}
struct Pin {
    entry: Entry,
    icon: H,
    owned: bool,
}
struct State {
    hwnd: H,
    desktop: H,
    bar: AppBarData,
    registered: bool,
    height: i32,
    tasks: Vec<Task>,
    apps: Vec<Entry>,
    pins: Vec<Pin>,
    apps_rx: Option<Receiver<Vec<Entry>>>,
    minimized: Vec<H>,
    font: H,
    previous_work_area: Option<RECT>,
}
#[link(name = "user32")]
extern "system" {
    fn GetShellWindow() -> H;
    fn SystemParametersInfoW(
        action: u32,
        param: u32,
        data: *mut std::ffi::c_void,
        flags: u32,
    ) -> i32;
}
pub unsafe fn owns_desktop() -> bool {
    GetShellWindow() == 0
}
thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }
const APPBAR: u32 = 0x8040;
const APPS_READY: u32 = 0x8041;
const UNPIN: u32 = 0x8042;
const START: usize = 1;
const EXPLORER: usize = 2;
const SHOW_DESKTOP: usize = 3;
const OVERFLOW: usize = 4;
const PIN_FIRST: usize = 10;
const TASK_FIRST: usize = 100;
const MAX_PINS: usize = 16;
#[link(name = "user32")]
extern "system" {
    fn DestroyIcon(icon: H) -> i32;
}

fn pins_file() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| {
        PathBuf::from(p)
            .join("RustExplorer")
            .join("taskbar-pins.txt")
    })
}
fn encode_pin(s: &str) -> String {
    s.as_bytes().iter().map(|b| format!("{b:02x}")).collect()
}
fn decode_pin(s: &str) -> Option<String> {
    if !s.is_ascii() || s.len() % 2 != 0 {
        return None;
    }
    let bytes: Option<Vec<_>> = (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect();
    String::from_utf8(bytes?)
        .ok()
        .filter(|s| !s.is_empty() && !s.contains('\0'))
}
fn load_pins() -> Vec<Entry> {
    let Some(text) = pins_file().and_then(|p| std::fs::read_to_string(p).ok()) else {
        return Vec::new();
    };
    text.lines()
        .take(MAX_PINS)
        .filter_map(|line| {
            let (name, target) = line.split_once('\t')?;
            Some(Entry {
                name: decode_pin(name)?,
                target: Some(decode_pin(target)?),
            })
        })
        .collect()
}
unsafe fn make_pin(entry: Entry) -> Pin {
    let mut info: SHFILEINFOW = std::mem::zeroed();
    let owned = entry.target.as_ref().is_some_and(|target| {
        SHGetFileInfoW(
            wide(target).as_ptr(),
            0,
            &mut info,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            0x100 | 0x1,
        ) != 0
            && info.hIcon != 0
    });
    Pin {
        entry,
        icon: if owned {
            info.hIcon
        } else {
            LoadIconW(0, 32512usize as *const u16)
        },
        owned,
    }
}
fn save_pins(pins: &[Pin]) {
    let Some(path) = pins_file() else {
        return;
    };
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_ok() {
            let text = pins
                .iter()
                .filter_map(|p| {
                    Some(format!(
                        "{}\t{}",
                        encode_pin(&p.entry.name),
                        encode_pin(p.entry.target.as_ref()?)
                    ))
                })
                .collect::<Vec<_>>()
                .join("\n");
            let _ = std::fs::write(path, text);
        }
    }
}
unsafe fn pin(entry: Entry) {
    STATE.with(|state| {
        if let Ok(mut state) = state.try_borrow_mut() {
            if let Some(s) = state.as_mut() {
                if entry.target.is_none()
                    || s.pins.len() >= MAX_PINS
                    || s.pins.iter().any(|p| p.entry.target == entry.target)
                {
                    return;
                }
                s.pins.push(make_pin(entry));
                save_pins(&s.pins);
                InvalidateRect(s.hwnd, null(), 0);
            }
        }
    });
}

unsafe fn position(s: &mut State) {
    let width = GetSystemMetrics(0);
    let bottom = GetSystemMetrics(1);
    s.bar.rect = RECT {
        left: 0,
        top: bottom - s.height,
        right: width,
        bottom,
    };
    if s.registered {
        SHAppBarMessage(2, &mut s.bar);
        s.bar.rect.top = s.bar.rect.bottom - s.height;
        SHAppBarMessage(3, &mut s.bar);
    }
    let r = s.bar.rect;
    SetWindowPos(
        s.hwnd,
        -1,
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        0x10,
    );
}
struct Enumeration {
    skip: [H; 3],
    tasks: Vec<Task>,
    previous: Vec<(H, H)>,
}
unsafe extern "system" fn collect(hwnd: H, l: LP) -> i32 {
    let e = &mut *(l as *mut Enumeration);
    if e.skip.contains(&hwnd) || IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let ex = GetWindowLongPtrW(hwnd, -20) as u32;
    if ex & 0x80 != 0 || (GetWindow(hwnd, 4) != 0 && ex & 0x40000 == 0) {
        return 1;
    }
    let title = window_text(hwnd);
    if title.trim().is_empty() {
        return 1;
    }
    let mut icon = e
        .previous
        .iter()
        .find(|(h, _)| *h == hwnd)
        .map_or(0, |(_, icon)| *icon as usize);
    if icon == 0 {
        SendMessageTimeoutW(hwnd, 0x7f, 0, 0, 2, 40, &mut icon);
    }
    if icon == 0 {
        icon = GetClassLongPtrW(hwnd, -14);
    }
    if icon == 0 {
        icon = LoadIconW(0, 32512usize as *const u16) as usize;
    }
    e.tasks.push(Task {
        hwnd,
        title,
        icon: icon as H,
        minimized: IsIconic(hwnd) != 0,
    });
    1
}
unsafe fn refresh_tasks(s: &mut State) {
    let mut e = Enumeration {
        skip: [s.hwnd, s.desktop, 0],
        tasks: Vec::new(),
        previous: s.tasks.iter().map(|t| (t.hwnd, t.icon)).collect(),
    };
    EnumWindows(collect, &mut e as *mut _ as LP);
    // Preserve button order as windows move through the foreground Z order.
    e.tasks.sort_by_key(|t| {
        s.tasks
            .iter()
            .position(|old| old.hwnd == t.hwnd)
            .unwrap_or(usize::MAX)
    });
    if e.tasks != s.tasks {
        s.tasks = e.tasks;
        InvalidateRect(s.hwnd, null(), 0);
    }
}
fn buttons(width: i32, height: i32, dpi: i32, pins: usize, count: usize) -> Vec<(usize, RECT)> {
    let s = |n: i32| (n * dpi + 48) / 96;
    let mut result = vec![
        (
            START,
            RECT {
                left: s(4),
                top: s(4),
                right: s(48),
                bottom: height - s(4),
            },
        ),
        (
            EXPLORER,
            RECT {
                left: s(50),
                top: s(4),
                right: s(96),
                bottom: height - s(4),
            },
        ),
    ];
    let mut left = s(104);
    let end = (width - s(112)).max(s(96));
    for i in 0..pins.min(MAX_PINS) {
        if left + s(44) > end {
            break;
        }
        result.push((
            PIN_FIRST + i,
            RECT {
                left,
                top: s(4),
                right: left + s(42),
                bottom: height - s(4),
            },
        ));
        left += s(44);
    }
    let space = (end - left).max(0);
    let overflow = count > (space / s(28)) as usize && space >= s(32);
    let visible = if overflow {
        count.min(((space - s(32)) / s(28)) as usize)
    } else {
        count
    };
    let task_space = space - if overflow { s(32) } else { 0 };
    let step = if visible == 0 {
        0
    } else {
        (task_space / visible as i32).min(s(180))
    };
    for i in 0..visible {
        if step < s(28) {
            break;
        }
        let left = left + i as i32 * step;
        result.push((
            TASK_FIRST + i,
            RECT {
                left,
                top: s(4),
                right: left + step - s(3),
                bottom: height - s(4),
            },
        ));
    }
    if overflow {
        let x = left + visible as i32 * step;
        result.push((
            OVERFLOW,
            RECT {
                left: x,
                top: s(4),
                right: x + s(30),
                bottom: height - s(4),
            },
        ));
    }
    result.push((
        SHOW_DESKTOP,
        RECT {
            left: width - s(8),
            top: 0,
            right: width,
            bottom: height,
        },
    ));
    result
}
unsafe fn paint(s: &State, dc: H) {
    let p = theme::system_palette();
    let mut r = RECT::default();
    GetClientRect(s.hwnd, &mut r);
    let bg = CreateSolidBrush(p.chrome);
    FillRect(dc, &r, bg);
    DeleteObject(bg);
    let dpi = GetDpiForWindow(s.hwnd).max(96) as i32;
    let scale = |n: i32| (n * dpi + 48) / 96;
    let font = SelectObject(dc, s.font);
    SetBkMode(dc, 1);
    SetTextColor(dc, p.text);
    let foreground = GetForegroundWindow();
    for (id, mut b) in buttons(r.right, r.bottom, dpi, s.pins.len(), s.tasks.len()) {
        if id >= TASK_FIRST {
            let t = &s.tasks[id - TASK_FIRST];
            if t.hwnd == foreground {
                let active = CreateSolidBrush(p.pressed);
                FillRect(dc, &b, active);
                DeleteObject(active);
            }
            DrawIconEx(
                dc,
                b.left + scale(8),
                b.top + scale(7),
                t.icon,
                scale(20),
                scale(20),
                0,
                0,
                3,
            );
            b.left += scale(34);
            b.right -= scale(4);
            DrawTextW(dc, wide(&t.title).as_ptr(), -1, &mut b, 0x4 | 0x20 | 0x8000);
        } else if (PIN_FIRST..PIN_FIRST + MAX_PINS).contains(&id) {
            if let Some(pin) = s.pins.get(id - PIN_FIRST) {
                DrawIconEx(
                    dc,
                    b.left + scale(10),
                    b.top + scale(6),
                    pin.icon,
                    scale(20),
                    scale(20),
                    0,
                    0,
                    3,
                );
            }
        } else if id == START || id == EXPLORER {
            let label = if id == START { "\u{e782}" } else { "\u{e8b7}" };
            let icon_font = CreateFontW(
                -scale(21),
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
            let old = SelectObject(dc, icon_font);
            DrawTextW(dc, wide(label).as_ptr(), -1, &mut b, 0x1 | 0x4 | 0x20);
            SelectObject(dc, old);
            DeleteObject(icon_font);
        } else if id == OVERFLOW {
            DrawTextW(dc, wide("…").as_ptr(), -1, &mut b, 0x1 | 0x4 | 0x20);
        } else if id == SHOW_DESKTOP {
            let line = CreateSolidBrush(p.border);
            FillRect(dc, &b, line);
            DeleteObject(line);
        }
    }
    let mut time = SystemTime::default();
    GetLocalTime(&mut time);
    let mut clock = RECT {
        left: r.right - scale(108),
        top: 0,
        right: r.right - scale(10),
        bottom: r.bottom,
    };
    let text = format!(
        "{:02}:{:02}\n{:02}.{:02}.{}",
        time.hour, time.minute, time.day, time.month, time.year
    );
    DrawTextW(dc, wide(&text).as_ptr(), -1, &mut clock, 0x1 | 0x4 | 0x10);
    SelectObject(dc, font);
}
unsafe fn taskbar_menu(s: &State, x: i32, y: i32) {
    let mut popup = popup::Popup::new(s.hwnd);
    let menu = popup.root();
    if menu == 0 {
        return;
    }
    let dpi = GetDpiForWindow(s.hwnd).max(96) as i32;
    let mut r = RECT::default();
    GetClientRect(s.hwnd, &mut r);
    let hit = buttons(r.right, r.bottom, dpi, s.pins.len(), s.tasks.len())
        .into_iter()
        .find(|(id, b)| {
            let _ = id;
            x - s.bar.rect.left >= b.left && x - s.bar.rect.left < b.right
        })
        .map(|(id, _)| id);
    let task = hit
        .filter(|id| *id >= TASK_FIRST)
        .and_then(|id| s.tasks.get(id - TASK_FIRST));
    let pin = hit
        .filter(|id| (PIN_FIRST..PIN_FIRST + MAX_PINS).contains(id))
        .map(|id| id - PIN_FIRST);
    if task.is_some() {
        popup.add(menu, 0, 5, "Restore");
        popup.add(menu, 0, 6, "Minimize");
        popup.add(menu, 0x800, 0, "");
        popup.add(menu, 0, 7, "Close window");
        popup.add(menu, 0x800, 0, "");
    }
    if pin.is_some() {
        popup.add(menu, 0, 8, "Unpin from Rust taskbar");
        popup.add(menu, 0x800, 0, "");
    }
    popup.add(menu, 0, EXPLORER, "Open Rust Explorer");
    popup.add(menu, 0, 4, "Close Rust shell");
    SetForegroundWindow(s.hwnd);
    let id = TrackPopupMenu(menu, 0x100 | 2 | 0x20, x, y, 0, s.hwnd, null());
    PostMessageW(s.hwnd, 0, 0, 0);
    drop(popup);
    if id == EXPLORER as i32 {
        launch_explorer();
    } else if id == 4 {
        PostMessageW(s.desktop, 0x10, 0, 0);
    } else if id == 8 {
        if let Some(i) = pin {
            // Mutation is deferred until the menu has closed.
            PostMessageW(s.hwnd, UNPIN, i, 0);
        }
    } else if let Some(t) = task {
        match id {
            5 => {
                ShowWindow(t.hwnd, 9);
                SetForegroundWindow(t.hwnd);
            }
            6 => {
                ShowWindow(t.hwnd, 6);
            }
            7 => {
                PostMessageW(t.hwnd, 0x10, 0, 0);
            }
            _ => (),
        }
    }
}
unsafe fn task_overflow(s: &State) {
    let mut popup = popup::Popup::new(s.hwnd);
    let menu = popup.root();
    for (i, task) in s.tasks.iter().enumerate() {
        popup.add(menu, 0, 1000 + i, &task.title);
    }
    SetForegroundWindow(s.hwnd);
    let id = TrackPopupMenu(
        menu,
        0x100 | 2 | 0x20,
        s.bar.rect.left,
        s.bar.rect.top,
        0,
        s.hwnd,
        null(),
    );
    PostMessageW(s.hwnd, 0, 0, 0);
    if id >= 1000 {
        if let Some(task) = s.tasks.get((id - 1000) as usize) {
            if task.minimized {
                ShowWindow(task.hwnd, 9);
            }
            SetForegroundWindow(task.hwnd);
        }
    }
}
fn launch_explorer() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).spawn();
    }
}
unsafe fn click(s: &mut State, x: i32, y: i32) {
    let mut r = RECT::default();
    GetClientRect(s.hwnd, &mut r);
    let dpi = GetDpiForWindow(s.hwnd).max(96) as i32;
    let id = buttons(r.right, r.bottom, dpi, s.pins.len(), s.tasks.len())
        .into_iter()
        .find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
        .map(|v| v.0);
    match id {
        Some(START) => start_menu::show(s.hwnd, s.bar.rect, &s.apps, s.font),
        Some(EXPLORER) => launch_explorer(),
        Some(OVERFLOW) => task_overflow(s),
        Some(id) if (PIN_FIRST..PIN_FIRST + MAX_PINS).contains(&id) => {
            if let Some(target) = s
                .pins
                .get(id - PIN_FIRST)
                .and_then(|p| p.entry.target.as_ref())
            {
                crate::shell::open(s.hwnd, Path::new(target));
            }
        }
        Some(SHOW_DESKTOP) => {
            if s.minimized.is_empty() {
                for t in &s.tasks {
                    if !t.minimized && IsWindow(t.hwnd) != 0 {
                        ShowWindow(t.hwnd, 6);
                        s.minimized.push(t.hwnd);
                    }
                }
            } else {
                for hwnd in s.minimized.drain(..) {
                    if IsWindow(hwnd) != 0 {
                        ShowWindow(hwnd, 9);
                    }
                }
            }
        }
        Some(id) if id >= TASK_FIRST => {
            if let Some(t) = s.tasks.get(id - TASK_FIRST) {
                if GetForegroundWindow() == t.hwnd && !t.minimized {
                    ShowWindow(t.hwnd, 6);
                } else {
                    if t.minimized {
                        ShowWindow(t.hwnd, 9);
                    }
                    SetForegroundWindow(t.hwnd);
                }
            }
        }
        _ => (),
    }
    refresh_tasks(s);
    InvalidateRect(s.hwnd, null(), 0);
}
unsafe extern "system" fn wndproc(hwnd: H, msg: u32, w: WP, l: LP) -> LRESULT {
    if msg == 0x2c && popup::measure(l) {
        return 1;
    }
    if msg == 0x2b && popup::draw(l) {
        return 1;
    }
    STATE.with(|state| {
        if let Ok(mut state) = state.try_borrow_mut() {
            if let Some(s) = state.as_mut().filter(|s| s.hwnd == hwnd) {
                match msg {
                    0x0021 => return 3,
                    0x000f => {
                        let mut p: Paint = std::mem::zeroed();
                        let dc = BeginPaint(hwnd, &mut p);
                        if dc != 0 {
                            paint(s, dc);
                        }
                        EndPaint(hwnd, &p);
                        return 0;
                    }
                    0x0014 => return 1,
                    0x0113 => {
                        refresh_tasks(s);
                        InvalidateRect(hwnd, null(), 0);
                        return 0;
                    }
                    0x0202 => {
                        click(s, l as i16 as i32, (l >> 16) as i16 as i32);
                        return 0;
                    }
                    0x0205 => {
                        let mut p = POINT::default();
                        GetCursorPos(&mut p);
                        taskbar_menu(s, p.x, p.y);
                        return 0;
                    }
                    APPBAR if w == 1 => {
                        position(s);
                        return 0;
                    }
                    0x007e => {
                        position(s);
                        PostMessageW(s.desktop, 0x8020, 0, 0);
                        return 0;
                    }
                    APPS_READY => {
                        if let Some(rx) = &s.apps_rx {
                            if let Ok(apps) = rx.try_recv() {
                                s.apps = apps;
                            }
                        }
                        s.apps_rx = None;
                        return 0;
                    }
                    UNPIN => {
                        if w < s.pins.len() {
                            let pin = s.pins.remove(w);
                            if pin.owned {
                                DestroyIcon(pin.icon);
                            }
                            save_pins(&s.pins);
                            InvalidateRect(hwnd, null(), 0);
                        }
                        return 0;
                    }
                    0x001a | 0x031a => {
                        InvalidateRect(hwnd, null(), 0);
                        return 0;
                    }
                    _ => (),
                }
            }
        }
        DefWindowProcW(hwnd, msg, w, l)
    })
}
pub unsafe fn create(desktop: H) -> bool {
    let instance = GetModuleHandleW(null());
    let class = wide("RustExplorerTaskbar");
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
    let hwnd = CreateWindowExW(
        0x80 | 0x8,
        class.as_ptr(),
        wide("Rust Explorer taskbar").as_ptr(),
        0x80000000,
        0,
        0,
        10,
        10,
        0,
        0,
        instance,
        null_mut(),
    );
    if hwnd == 0 {
        return false;
    }
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let height = (48 * dpi + 48) / 96;
    let font = CreateFontW(
        -((14 * dpi + 48) / 96),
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
        wide("Segoe UI").as_ptr(),
    );
    let mut bar = AppBarData {
        size: std::mem::size_of::<AppBarData>() as u32,
        hwnd,
        callback: APPBAR,
        edge: 3,
        rect: RECT::default(),
        param: 0,
    };
    let registered = SHAppBarMessage(0, &mut bar) != 0;
    // Without an existing shell, reserve the taskbar area for other windows.
    let mut previous_work_area = None;
    if !registered && owns_desktop() {
        let mut area = RECT::default();
        if SystemParametersInfoW(0x30, 0, &mut area as *mut _ as _, 0) != 0 {
            let mut work = RECT {
                bottom: area.bottom - height,
                ..area
            };
            if SystemParametersInfoW(0x2f, 0, &mut work as *mut _ as _, 0) != 0 {
                previous_work_area = Some(area);
            }
        }
    }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || unsafe {
        let hr = transfer::OleInitialize(null_mut());
        let mut apps = Vec::new();
        if hr >= 0 {
            if let Ok(items) = crate::namespace::enumerate(hwnd, Some("shell:AppsFolder"), false) {
                for item in items {
                    if let Some(target) = item.shell_id {
                        apps.push(Entry {
                            name: item.name,
                            target: Some(target),
                        });
                    }
                }
            }
            transfer::OleUninitialize();
        }
        apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        let _ = tx.send(apps);
        PostMessageW(hwnd, APPS_READY, 0, 0);
    });
    STATE.with(|state| {
        *state.borrow_mut() = Some(State {
            hwnd,
            desktop,
            bar,
            registered,
            height,
            tasks: Vec::new(),
            apps: vec![Entry {
                name: "Home folder".into(),
                target: Some(std::env::var("USERPROFILE").unwrap_or_default()),
            }],
            pins: load_pins().into_iter().map(|e| make_pin(e)).collect(),
            apps_rx: Some(rx),
            minimized: Vec::new(),
            font,
            previous_work_area,
        })
    });
    STATE.with(|state| {
        if let Some(s) = state.borrow_mut().as_mut() {
            position(s);
            refresh_tasks(s);
        }
    });
    SetTimer(hwnd, 1, 2000, 0);
    ShowWindow(hwnd, 5);
    true
}
pub fn reserved_height() -> i32 {
    STATE.with(|s| {
        s.try_borrow()
            .ok()
            .and_then(|s| s.as_ref().map(|s| s.height))
            .unwrap_or(0)
    })
}
pub unsafe fn handle_key(msg: &MSG) -> bool {
    start_menu::handle_key(msg)
}
pub unsafe fn invalidate() {
    STATE.with(|s| {
        if let Ok(s) = s.try_borrow() {
            if let Some(s) = s.as_ref() {
                InvalidateRect(s.hwnd, null(), 1);
            }
        }
    });
}
pub unsafe fn shutdown() {
    start_menu::close();
    let state = STATE.with(|s| s.borrow_mut().take());
    if let Some(mut s) = state {
        KillTimer(s.hwnd, 1);
        if s.registered {
            SHAppBarMessage(1, &mut s.bar);
        }
        if let Some(mut area) = s.previous_work_area {
            SystemParametersInfoW(0x2f, 0, &mut area as *mut _ as _, 0);
        }
        DestroyWindow(s.hwnd);
        for pin in s.pins {
            if pin.owned {
                DestroyIcon(pin.icon);
            }
        }
        DeleteObject(s.font);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn task_buttons_stay_inside_available_space() {
        let b = buttons(800, 48, 96, 0, 4);
        assert_eq!(b.len(), 7);
        for (_, r) in b {
            assert!(r.left >= 0 && r.right <= 800 && r.left < r.right);
        }
        assert_eq!(buttons(200, 48, 96, 0, 100).len(), 3);
        assert_eq!(buttons(800, 48, 96, 2, 4).len(), 9);
        assert!(buttons(800, 48, 96, 0, 100)
            .iter()
            .any(|(id, _)| *id == OVERFLOW));
    }
    #[test]
    fn pin_names_and_targets_round_trip() {
        let text = "Example app";
        assert_eq!(decode_pin(&encode_pin(text)).as_deref(), Some(text));
        assert!(decode_pin("zz").is_none());
    }
}
