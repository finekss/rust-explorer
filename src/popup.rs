use crate::{theme, win::*};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    ptr::{null, null_mut},
};

#[derive(Clone)]
struct Item {
    id: usize,
    text: String,
    flags: u32,
}
#[derive(Clone)]
enum Row {
    Item(Item),
    Separator,
    Toolbar(Vec<Item>),
}
pub struct Popup {
    root: H,
    owner: H,
    dpi: i32,
    rows: HashMap<H, Vec<Row>>,
    plain: HashSet<H>,
    context: bool,
    folder_icon: bool,
}
impl Popup {
    pub unsafe fn new(owner: H) -> Self {
        Self {
            root: CreatePopupMenu(),
            owner,
            dpi: GetDpiForWindow(owner).max(96) as i32,
            rows: HashMap::new(),
            plain: HashSet::new(),
            context: false,
            folder_icon: false,
        }
    }
    pub fn root(&self) -> H {
        self.root
    }
    pub fn plain(&mut self, menu: H) {
        self.plain.insert(menu);
    }
    pub fn context(&mut self) {
        self.context = true;
    }
    pub fn folder_icon(&mut self) {
        self.folder_icon = true;
    }
    pub unsafe fn add(&mut self, menu: H, flags: u32, id: usize, text: &str) {
        if menu == 0 {
            return;
        }
        // Keep the native menu tree responsible for submenu lifetime.
        if AppendMenuW(
            menu,
            flags,
            id,
            if flags & 0x800 != 0 {
                null()
            } else {
                wide(text).as_ptr()
            },
        ) == 0
        {
            return;
        }
        let row = if flags & 0x800 != 0 {
            Row::Separator
        } else {
            Row::Item(Item {
                id,
                text: text.into(),
                flags,
            })
        };
        self.rows.entry(menu).or_default().push(row);
    }
    pub fn toolbar(&mut self, menu: H, items: &[(usize, &str, bool)]) {
        self.rows.entry(menu).or_default().push(Row::Toolbar(
            items
                .iter()
                .map(|&(id, text, enabled)| Item {
                    id,
                    text: text.into(),
                    flags: if enabled { 0 } else { 1 },
                })
                .collect(),
        ));
    }
    pub unsafe fn track(&self, x: i32, y: i32) -> i32 {
        if self.root == 0 || !self.rows.contains_key(&self.root) {
            return 0;
        }
        if TRACK.with(|s| s.borrow().is_some()) {
            return 0;
        }
        let scale = |n: i32| (n * self.dpi + 48) / 96;
        let font = make_font(scale(14), "Segoe UI");
        let icons = make_font(scale(16), "Segoe Fluent Icons");
        let mut folder_icon = 0;
        if self.folder_icon {
            let mut info: SHFILEINFOW = std::mem::zeroed();
            if SHGetFileInfoW(
                wide("folder").as_ptr(),
                0x10,
                &mut info,
                std::mem::size_of::<SHFILEINFOW>() as u32,
                0x100 | 0x1 | 0x10,
            ) != 0
            {
                folder_icon = info.hIcon;
            }
        }
        let mut t = Tracking {
            owner: self.owner,
            dpi: self.dpi,
            font,
            icons,
            rows: self.rows.clone(),
            plain: self.plain.clone(),
            levels: Vec::new(),
            pending: None,
            keyboard: false,
            root: self.root,
            context: self.context,
            folder_icon,
        };
        let root = t.make_level(self.root, x, y, None);
        let Some(root) = root else {
            if folder_icon != 0 {
                DestroyIcon(folder_icon);
            }
            DeleteObject(font);
            DeleteObject(icons);
            return 0;
        };
        let hwnd = root.hwnd;
        let foreground = GetForegroundWindow();
        t.levels.push(root);
        TRACK.with(|s| *s.borrow_mut() = Some(t));
        ShowWindow(hwnd, 4);
        SetCapture(hwnd);
        SetTimer(hwnd, 1, 60, 0);
        InvalidateRect(hwnd, null(), 1);
        let mut result = 0;
        let mut msg = MSG::default();
        loop {
            let got = GetMessageW(&mut msg, 0, 0, 0);
            if got <= 0 {
                if got == 0 {
                    PostQuitMessage(msg.wParam as i32);
                }
                break;
            }
            let action = match msg.message {
                0x0200 => {
                    let mut p = POINT::default();
                    GetCursorPos(&mut p);
                    with_track(|t| t.mouse(p));
                    None
                }
                0x0201 | 0x0204 | 0x0207 => {
                    let mut p = POINT::default();
                    GetCursorPos(&mut p);
                    if !with_track(|t| t.hit(p).is_some()) {
                        break;
                    }
                    None
                }
                0x0202 => {
                    let mut p = POINT::default();
                    GetCursorPos(&mut p);
                    Some(with_track(|t| t.choose(p)))
                }
                0x0100 | 0x0104 => Some(with_track(|t| t.key(msg.wParam as u32))),
                0x0113 if msg.hwnd == hwnd => {
                    if GetForegroundWindow() != foreground {
                        break;
                    }
                    with_track(|t| t.timer());
                    None
                }
                0x8055 if msg.hwnd == hwnd => break,
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    None
                }
            };
            if let Some(Some(id)) = action {
                result = id;
                break;
            }
        }
        KillTimer(hwnd, 1);
        ReleaseCapture();
        let state = TRACK.with(|s| s.borrow_mut().take());
        if let Some(t) = state {
            for level in t.levels.iter().rev() {
                DestroyWindow(level.hwnd);
            }
        }
        if folder_icon != 0 {
            DestroyIcon(folder_icon);
        }
        DeleteObject(font);
        DeleteObject(icons);
        result
    }
}
impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            if self.root != 0 {
                DestroyMenu(self.root);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct CellRect {
    row: usize,
    cell: usize,
    rect: RECT,
}
struct Level {
    hwnd: H,
    menu: H,
    rect: RECT,
    cells: Vec<CellRect>,
    selected: Option<(usize, usize)>,
}
struct Tracking {
    owner: H,
    dpi: i32,
    font: H,
    icons: H,
    rows: HashMap<H, Vec<Row>>,
    plain: HashSet<H>,
    levels: Vec<Level>,
    pending: Option<(usize, usize, u64)>,
    keyboard: bool,
    root: H,
    context: bool,
    folder_icon: H,
}
thread_local! { static TRACK: RefCell<Option<Tracking>> = const { RefCell::new(None) }; }
fn with_track<T: Default>(f: impl FnOnce(&mut Tracking) -> T) -> T {
    TRACK.with(|s| s.borrow_mut().as_mut().map(f).unwrap_or_default())
}
impl Tracking {
    fn s(&self, n: i32) -> i32 {
        (n * self.dpi + 48) / 96
    }
    fn item(&self, level: usize, row: usize, cell: usize) -> Option<&Item> {
        match self.rows.get(&self.levels.get(level)?.menu)?.get(row)? {
            Row::Item(i) if cell == 0 => Some(i),
            Row::Toolbar(items) => items.get(cell),
            _ => None,
        }
    }
    unsafe fn make_level(&self, menu: H, x: i32, y: i32, parent: Option<RECT>) -> Option<Level> {
        let rows = self.rows.get(&menu)?;
        let dc = GetDC(self.owner);
        let old = SelectObject(dc, self.font);
        let mut width = self.s(if self.context && menu == self.root {
            320
        } else {
            180
        });
        let mut height = self.s(12);
        for row in rows {
            match row {
                Row::Item(i) => {
                    let mut size = POINT::default();
                    let text = wide(&i.text);
                    GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32 - 1, &mut size);
                    width =
                        width.max(size.x + self.s(76) + self.s(shortcut(&i.text).len() as i32 * 7));
                    height += self.s(32);
                }
                Row::Separator => height += self.s(9),
                Row::Toolbar(items) => {
                    width = width.max(self.s(56) * items.len() as i32 + self.s(12));
                    height += self.s(58);
                }
            }
        }
        SelectObject(dc, old);
        ReleaseDC(self.owner, dc);
        let bounds = monitor_bounds(x, y);
        width = width.min((bounds.right - bounds.left).max(1));
        height = height.min((bounds.bottom - bounds.top).max(1));
        let mut left = x;
        if let Some(p) = parent {
            left = if p.right + width <= bounds.right {
                p.right - self.s(3)
            } else {
                p.left - width + self.s(3)
            };
        }
        left = left.clamp(bounds.left, (bounds.right - width).max(bounds.left));
        let top = y.clamp(bounds.top, (bounds.bottom - height).max(bounds.top));
        let class = wide("RustExplorerPopup");
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            style: 0x20000,
            lpfnWndProc: Some(proc),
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
            0x80 | 0x8 | 0x08000000,
            class.as_ptr(),
            wide("").as_ptr(),
            0x80000000,
            left,
            top,
            width,
            height,
            self.owner,
            0,
            instance,
            null_mut(),
        );
        if hwnd == 0 {
            return None;
        }
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, self.s(9), self.s(9));
        if SetWindowRgn(hwnd, region, 0) == 0 {
            DeleteObject(region);
        }
        let mut cells = Vec::new();
        let mut cy = self.s(6);
        for (row, entry) in rows.iter().enumerate() {
            let h = match entry {
                Row::Item(_) => self.s(32),
                Row::Separator => self.s(9),
                Row::Toolbar(_) => self.s(58),
            };
            match entry {
                Row::Item(_) => cells.push(CellRect {
                    row,
                    cell: 0,
                    rect: RECT {
                        left: self.s(4),
                        top: cy,
                        right: width - self.s(4),
                        bottom: cy + h,
                    },
                }),
                Row::Toolbar(items) if !items.is_empty() => {
                    let w = (width - self.s(8)) / items.len() as i32;
                    for cell in 0..items.len() {
                        cells.push(CellRect {
                            row,
                            cell,
                            rect: RECT {
                                left: self.s(4) + w * cell as i32,
                                top: cy,
                                right: self.s(4) + w * (cell as i32 + 1),
                                bottom: cy + h,
                            },
                        });
                    }
                }
                _ => (),
            }
            cy += h;
        }
        Some(Level {
            hwnd,
            menu,
            rect: RECT {
                left,
                top,
                right: left + width,
                bottom: top + height,
            },
            cells,
            selected: None,
        })
    }
    fn hit(&self, p: POINT) -> Option<(usize, usize, usize)> {
        self.levels.iter().enumerate().rev().find_map(|(n, level)| {
            let x = p.x - level.rect.left;
            let y = p.y - level.rect.top;
            level
                .cells
                .iter()
                .find(|c| {
                    x >= c.rect.left && x < c.rect.right && y >= c.rect.top && y < c.rect.bottom
                })
                .map(|c| (n, c.row, c.cell))
        })
    }
    unsafe fn select(&mut self, n: usize, row: usize, cell: usize) {
        if self.levels[n].selected == Some((row, cell)) {
            return;
        }
        while self.levels.len() > n + 1 {
            let level = self.levels.pop().unwrap();
            DestroyWindow(level.hwnd);
        }
        self.levels[n].selected = Some((row, cell));
        self.pending = if self
            .item(n, row, cell)
            .is_some_and(|i| i.flags & 0x10 != 0 && i.flags & 3 == 0)
        {
            Some((n, row, GetTickCount64()))
        } else {
            None
        };
        InvalidateRect(self.levels[n].hwnd, null(), 0);
    }
    unsafe fn open(&mut self, n: usize, row: usize) {
        let Some(i) = self.item(n, row, 0) else {
            return;
        };
        if i.flags & 0x10 == 0 || i.flags & 3 != 0 {
            return;
        }
        let menu = i.id as H;
        if self.levels.get(n + 1).is_some_and(|l| l.menu == menu) {
            return;
        }
        let level = &self.levels[n];
        let Some(c) = level.cells.iter().find(|c| c.row == row) else {
            return;
        };
        let p = level.rect;
        let y = p.top + c.rect.top - self.s(6);
        if let Some(child) = self.make_level(menu, p.right, y, Some(p)) {
            while self.levels.len() > n + 1 {
                DestroyWindow(self.levels.pop().unwrap().hwnd);
            }
            let hwnd = child.hwnd;
            self.levels.push(child);
            ShowWindow(hwnd, 4);
            InvalidateRect(hwnd, null(), 1);
        }
    }
    unsafe fn mouse(&mut self, p: POINT) {
        self.keyboard = false;
        if let Some((n, r, c)) = self.hit(p) {
            if self.item(n, r, c).is_some_and(|i| i.flags & 3 == 0) {
                self.select(n, r, c);
            }
        }
    }
    unsafe fn timer(&mut self) {
        if let Some((n, r, t)) = self.pending {
            if GetTickCount64().saturating_sub(t) >= 300 {
                self.pending = None;
                self.open(n, r);
            }
        }
    }
    unsafe fn choose(&mut self, p: POINT) -> Option<i32> {
        let (n, r, c) = self.hit(p)?;
        let i = self.item(n, r, c)?;
        if i.flags & 3 != 0 {
            return None;
        }
        if i.flags & 0x10 != 0 {
            self.open(n, r);
            None
        } else {
            Some(i.id as i32)
        }
    }
    unsafe fn key(&mut self, key: u32) -> Option<i32> {
        self.keyboard = true;
        let n = self.levels.len() - 1;
        if key == 0x1b {
            if n == 0 {
                return Some(0);
            }
            DestroyWindow(self.levels.pop().unwrap().hwnd);
            InvalidateRect(self.levels[n - 1].hwnd, null(), 0);
            return None;
        }
        let selected = self.levels[n].selected;
        if key == 0x0d || key == 0x27 {
            if let Some((r, c)) = selected {
                if let Some(i) = self.item(n, r, c) {
                    if i.flags & 0x10 != 0 {
                        self.open(n, r);
                        return None;
                    }
                    if key == 0x0d && i.flags & 3 == 0 {
                        return Some(i.id as i32);
                    }
                }
            }
        }
        if key == 0x25 && n > 0 {
            DestroyWindow(self.levels.pop().unwrap().hwnd);
            return None;
        }
        if !matches!(key, 0x26 | 0x28 | 0x25 | 0x27 | 0x24 | 0x23) {
            return None;
        }
        let choices: Vec<_> = self.levels[n]
            .cells
            .iter()
            .filter(|c| {
                self.item(n, c.row, c.cell)
                    .is_some_and(|i| i.flags & 3 == 0)
            })
            .map(|c| (c.row, c.cell))
            .collect();
        if choices.is_empty() {
            return None;
        }
        let current = selected.and_then(|v| choices.iter().position(|&x| x == v));
        let next = match key {
            0x24 => 0,
            0x23 => choices.len() - 1,
            0x26 | 0x25 => current.map_or(choices.len() - 1, |i| {
                (i + choices.len() - 1) % choices.len()
            }),
            _ => current.map_or(0, |i| (i + 1) % choices.len()),
        };
        let (r, c) = choices[next];
        self.select(n, r, c);
        InvalidateRect(self.levels[n].hwnd, null(), 0);
        None
    }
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
struct MonitorInfo {
    size: u32,
    monitor: RECT,
    work: RECT,
    flags: u32,
}
#[link(name = "user32")]
extern "system" {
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
    fn DestroyIcon(icon: H) -> i32;
    fn GetDC(hwnd: H) -> H;
    fn GetForegroundWindow() -> H;
    fn ReleaseDC(hwnd: H, dc: H) -> i32;
    fn BeginPaint(hwnd: H, paint: *mut Paint) -> H;
    fn EndPaint(hwnd: H, paint: *const Paint) -> i32;
    fn SetWindowRgn(hwnd: H, region: H, redraw: i32) -> i32;
    fn SetCapture(hwnd: H) -> H;
    fn ReleaseCapture() -> i32;
    fn MonitorFromPoint(point: POINT, flags: u32) -> H;
    fn GetMonitorInfoW(monitor: H, info: *mut MonitorInfo) -> i32;
    fn FillRect(dc: H, rect: *const RECT, brush: H) -> i32;
    fn FrameRect(dc: H, rect: *const RECT, brush: H) -> i32;
    fn DrawTextW(dc: H, text: *const u16, count: i32, rect: *mut RECT, flags: u32) -> i32;
    fn InvalidateRect(hwnd: H, rect: *const RECT, erase: i32) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, ew: i32, eh: i32) -> H;
    fn CreateSolidBrush(color: u32) -> H;
    fn SelectObject(dc: H, object: H) -> H;
    fn GetTextExtentPoint32W(dc: H, text: *const u16, count: i32, size: *mut POINT) -> i32;
    fn SetTextColor(dc: H, color: u32) -> u32;
    fn SetBkMode(dc: H, mode: i32) -> i32;
    fn RoundRect(dc: H, l: i32, t: i32, r: i32, b: i32, ew: i32, eh: i32) -> i32;
    fn CreatePen(style: i32, width: i32, color: u32) -> H;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount64() -> u64;
}

unsafe fn make_font(height: i32, face: &str) -> H {
    CreateFontW(
        -height,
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
        wide(face).as_ptr(),
    )
}
unsafe fn monitor_bounds(x: i32, y: i32) -> RECT {
    let m = MonitorFromPoint(POINT { x, y }, 2);
    let mut info = MonitorInfo {
        size: std::mem::size_of::<MonitorInfo>() as u32,
        monitor: RECT::default(),
        work: RECT::default(),
        flags: 0,
    };
    if GetMonitorInfoW(m, &mut info) != 0 {
        info.work
    } else {
        RECT {
            left: 0,
            top: 0,
            right: GetSystemMetrics(0),
            bottom: GetSystemMetrics(1),
        }
    }
}
fn shortcut(text: &str) -> &'static str {
    match text {
        "Open" => "Enter",
        "Properties" => "Alt+Enter",
        "Copy as path" => "Ctrl+Shift+C",
        "Paste" => "Ctrl+V",
        "New folder" => "Ctrl+Shift+N",
        _ => "",
    }
}
fn glyph(text: &str) -> Option<&'static str> {
    Some(match text {
        "Cut" => "\u{e8c6}",
        "Copy" => "\u{e8c8}",
        "Paste" => "\u{e77f}",
        "Rename" => "\u{e8ac}",
        "Delete" => "\u{e74d}",
        "Open" => "\u{e8b7}",
        "Open in new tab" | "Open in new window" => "\u{e8a7}",
        "Pin to Quick access" | "Unpin from Quick access" => "\u{e718}",
        "New folder" => "\u{e8f4}",
        "New" => "\u{e710}",
        "Group by" => "\u{e8fd}",
        "Refresh" => "\u{e72c}",
        "Properties" => "\u{e90f}",
        "Copy as path" => "\u{e8c8}",
        "View" => "\u{e80a}",
        "Sort" => "\u{e8cb}",
        "Extra large icons" | "Large icons" | "Medium icons" => "\u{e80a}",
        "Small icons" => "\u{e80a}",
        "Tiles" | "Content" => "\u{e80a}",
        "List" => "\u{e8fd}",
        "Details" => "\u{e8fd}",
        "Hidden items" => "\u{e890}",
        "Preview pane" => "\u{e8b9}",
        "Details pane" => "\u{e8cb}",
        "Show more options" => "\u{e712}",
        _ => return None,
    })
}
unsafe fn view_icon(dc: H, name: &str, r: RECT, dpi: i32, color: u32) -> bool {
    let s = |n: i32| (n * dpi + 48) / 96;
    let mut boxes = Vec::new();
    let mut lines = Vec::new();
    let mut box_at = |x: i32, y: i32, w: i32, h: i32| {
        boxes.push(RECT {
            left: r.left + s(x),
            top: r.top + s(y),
            right: r.left + s(x + w),
            bottom: r.top + s(y + h),
        });
    };
    match name {
        "Extra large icons" => box_at(2, 2, 16, 16),
        "Large icons" => box_at(3, 4, 14, 12),
        "Medium icons" => box_at(4, 6, 12, 8),
        "Small icons" => {
            for y in [2, 11] {
                for x in [2, 11] {
                    box_at(x, y, 7, 7);
                }
            }
        }
        "List" => {
            for x in [2, 8, 14] {
                for y in [4, 9, 14] {
                    lines.push((x, y, 4, 2));
                }
            }
        }
        "Details" => {
            for y in [4, 8, 12, 16] {
                lines.push((2, y, 16, 1));
            }
        }
        "Tiles" | "Content" => {
            for y in [3, 11] {
                box_at(2, y, 6, 6);
                lines.push((10, y + 1, 8, 1));
                lines.push((10, y + 4, 6, 1));
            }
        }
        _ => return false,
    }
    let brush = CreateSolidBrush(color);
    for b in boxes {
        FrameRect(dc, &b, brush);
    }
    for (x, y, w, h) in lines {
        FillRect(
            dc,
            &RECT {
                left: r.left + s(x),
                top: r.top + s(y),
                right: r.left + s(x + w),
                bottom: r.top + s(y + h),
            },
            brush,
        );
    }
    DeleteObject(brush);
    true
}
unsafe fn rounded(dc: H, r: RECT, bg: u32, border: Option<u32>, radius: i32) {
    let brush = CreateSolidBrush(bg);
    let pen = border.map(|c| CreatePen(0, 1, c));
    let b = SelectObject(dc, brush);
    let p = SelectObject(dc, pen.unwrap_or_else(|| GetStockObject(8)));
    RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(dc, p);
    SelectObject(dc, b);
    DeleteObject(brush);
    if let Some(pen) = pen {
        DeleteObject(pen);
    }
}
unsafe fn text(dc: H, font: H, label: &str, mut rect: RECT, color: u32, flags: u32) {
    let old = SelectObject(dc, font);
    SetTextColor(dc, color);
    SetBkMode(dc, 1);
    DrawTextW(
        dc,
        wide(label).as_ptr(),
        -1,
        &mut rect,
        flags | 0x20 | 0x8000 | 0x800,
    );
    SelectObject(dc, old);
}
unsafe fn paint(t: &Tracking, level: &Level, dc: H) {
    let p = theme::palette();
    let bg = if p.high_contrast {
        p.chrome
    } else if p.dark {
        0x002d2d2d
    } else {
        0x00fafafa
    };
    let hover = if p.high_contrast {
        p.hover
    } else if p.dark {
        0x003b3b3b
    } else {
        0x00eeeeee
    };
    let width = level.rect.right - level.rect.left;
    let height = level.rect.bottom - level.rect.top;
    rounded(
        dc,
        RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        },
        bg,
        Some(p.border),
        t.s(9),
    );
    let rows = &t.rows[&level.menu];
    let plain = t.plain.contains(&level.menu);
    let marked = !plain
        && rows
            .iter()
            .any(|r| matches!(r, Row::Item(i) if i.flags & 8 != 0));
    let mut cy = t.s(6);
    for (row, entry) in rows.iter().enumerate() {
        let h = match entry {
            Row::Item(_) => t.s(32),
            Row::Separator => t.s(9),
            Row::Toolbar(_) => t.s(58),
        };
        if matches!(entry, Row::Separator) {
            let brush = CreateSolidBrush(p.border);
            FillRect(
                dc,
                &RECT {
                    left: t.s(12),
                    top: cy + h / 2,
                    right: width - t.s(12),
                    bottom: cy + h / 2 + 1,
                },
                brush,
            );
            DeleteObject(brush);
        }
        for cell in level.cells.iter().filter(|c| c.row == row) {
            let Some(i) = t.item(
                t.levels
                    .iter()
                    .position(|l| l.hwnd == level.hwnd)
                    .unwrap_or(0),
                row,
                cell.cell,
            ) else {
                continue;
            };
            let selected = level.selected == Some((row, cell.cell));
            let color = if selected && p.high_contrast {
                theme::highlight_text()
            } else if i.flags & 3 != 0 {
                p.muted
            } else {
                p.text
            };
            if selected {
                let focus = if t.keyboard { Some(p.text) } else { None };
                rounded(dc, cell.rect, hover, focus, t.s(5));
            }
            if matches!(entry, Row::Toolbar(_)) {
                if let Some(g) = glyph(&i.text) {
                    let mut r = cell.rect;
                    r.bottom = r.top + t.s(34);
                    text(dc, t.icons, g, r, color, 1 | 4);
                }
                let mut r = cell.rect;
                r.top += t.s(31);
                r.bottom -= t.s(3);
                text(dc, t.font, &i.text, r, color, 1 | 4);
                continue;
            }
            let mut r = cell.rect;
            if i.flags & 8 != 0 {
                let mut dot = r;
                dot.left += t.s(7);
                dot.right = dot.left + t.s(14);
                text(
                    dc,
                    t.font,
                    if i.text == "Hidden items" {
                        "✓"
                    } else {
                        "•"
                    },
                    dot,
                    color,
                    1 | 4,
                );
            }
            if !plain {
                if let Some(g) = glyph(&i.text) {
                    let mut icon = r;
                    icon.left += t.s(if marked { 21 } else { 10 });
                    icon.right = icon.left + t.s(20);
                    let mut icon_box = icon;
                    icon_box.top = (icon.top + icon.bottom - t.s(20)) / 2;
                    icon_box.left += t.s(1);
                    if i.text == "Open" && t.folder_icon != 0 {
                        DrawIconEx(
                            dc,
                            icon_box.left,
                            icon_box.top,
                            t.folder_icon,
                            t.s(20),
                            t.s(20),
                            0,
                            0,
                            3,
                        );
                    } else if !view_icon(dc, &i.text, icon_box, t.dpi, color) {
                        text(dc, t.icons, g, icon, color, 1 | 4);
                    }
                }
            }
            r.left += t.s(if marked { 45 } else { 38 });
            r.right -= t.s(12);
            let key = shortcut(&i.text);
            if !key.is_empty() {
                text(dc, t.font, key, r, p.muted, 2 | 4);
                r.right -= t.s(key.len() as i32 * 7 + 10);
            }
            if i.flags & 0x10 != 0 {
                let mut arrow = r;
                arrow.left = arrow.right - t.s(12);
                text(dc, t.font, "›", arrow, color, 1 | 4);
                r.right -= t.s(12);
            }
            text(dc, t.font, &i.text, r, color, 4);
        }
        cy += h;
    }
}
unsafe extern "system" fn proc(hwnd: H, msg: u32, w: WP, l: LP) -> LRESULT {
    match msg {
        0x0014 => return 1,
        0x000f => {
            let mut p: Paint = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut p);
            TRACK.with(|s| {
                if let Ok(s) = s.try_borrow() {
                    if let Some(t) = s.as_ref() {
                        if let Some(level) = t.levels.iter().find(|l| l.hwnd == hwnd) {
                            paint(t, level, dc);
                        }
                    }
                }
            });
            EndPaint(hwnd, &p);
            return 0;
        }
        0x0215 => {
            PostMessageW(hwnd, 0x8055, 0, 0);
        }
        _ => (),
    }
    DefWindowProcW(hwnd, msg, w, l)
}
