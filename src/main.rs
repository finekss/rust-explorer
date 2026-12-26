#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg(windows)]
mod change_notify;
mod desktop;
mod desktop_layout;
mod drag;
mod frame;
mod grouping;
mod list_data;
mod model;
mod namespace;
mod popup;
mod preview;
mod search_folder;
mod session;
mod shell;
mod taskbar;
mod theme;
mod thumb;
mod tiles;
mod transfer;
mod tree;
mod ui;
mod view_settings;
mod win;
use model::{Item, Location, Tab};
use std::{
    cell::RefCell,
    ffi::c_void,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
};
use win::*;

const WM_NOTIFY: u32 = 0x4e;
const WM_COMMAND: u32 = 0x111;
const WM_APP_RENAME: u32 = 0x8001;
const WM_TIMER: u32 = 0x113;
const ID_BACK: usize = 101;
const ID_FORWARD: usize = 102;
const ID_UP: usize = 103;
const ID_REFRESH: usize = 104;
const ID_NEW: usize = 110;
const ID_CUT: usize = 111;
const ID_COPY: usize = 112;
const ID_PASTE: usize = 113;
const ID_RENAME: usize = 114;
const ID_DELETE: usize = 115;
const ID_VIEW: usize = 116;
const ID_MORE: usize = 117;
const ID_SORT_MENU: usize = 118;
const ID_CREATE_MENU: usize = 119;
const ID_DETAILS_TOOL: usize = 132;
const ID_STATUS_DETAILS: usize = 133;
const ID_STATUS_ICONS: usize = 134;
const ID_RESTORE_SESSION: usize = 248;
const ID_BACKGROUND_SHELL: usize = 249;
const ID_SORT_ASC: usize = 250;
const ID_TILES: usize = 251;
const ID_CONTENT: usize = 252;
const ID_ADDRESS: usize = 120;
const ID_SEARCH: usize = 121;
const ID_ADDRESS_MODE: usize = 299;
const CRUMB_FIRST: usize = 300;
const ID_SIDE: usize = 122;
const ID_TABNEW: usize = 130;
const ID_TABCLOSE: usize = 131;
const ID_DETAILS: usize = 201;
const ID_LIST: usize = 202;
const ID_ICONS: usize = 203;
const ID_SMALL: usize = 204;
const ID_HIDDEN: usize = 205;
const ID_PIN: usize = 206;
const ID_PROPS: usize = 207;
const ID_SELECT: usize = 208;
const ID_SORT: usize = 209;
const ID_HOME: usize = 210;
const ID_PC: usize = 211;
const ID_DESKTOP: usize = 212;
const ID_RECYCLE: usize = 213;
const ID_NETWORK: usize = 214;
const ID_LIBRARIES: usize = 215;
const ID_DESKTOP_WINDOW: usize = 216;
const ID_PREVIEW: usize = 220;
const ID_DETAILS_PANE: usize = 221;
const ID_OPEN: usize = 222;
const ID_SHELL_MENU: usize = 223;
const ID_COPY_PATH: usize = 224;
const ID_OPEN_TAB: usize = 253;
const ID_OPEN_WINDOW: usize = 254;
const ID_SORT_DATE: usize = 230;
const ID_SORT_TYPE: usize = 231;
const ID_SORT_SIZE: usize = 232;
const ID_SORT_REVERSE: usize = 233;
const ID_DESKTOP_ARRANGE: usize = 234;
const ID_DESKTOP_SNAP: usize = 235;
const ID_DESKTOP_AUTO: usize = 236;
const ID_GROUP_NONE: usize = 240;
const ID_GROUP_NAME: usize = 241;
const ID_GROUP_DATE: usize = 242;
const ID_GROUP_TYPE: usize = 243;
const ID_GROUP_SIZE: usize = 244;
const ID_MEDIUM_ICONS: usize = 246;
const ID_EXTRA_ICONS: usize = 247;

#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuKind {
    View,
    Sort,
    More,
}

struct App {
    hwnd: H,
    tabs_ui: H,
    tab_new: H,
    tab_close: H,
    side: H,
    list: H,
    address: H,
    address_fill: H,
    crumbs: Vec<(H, Location, i32)>,
    address_editing: bool,
    search: H,
    status: H,
    status_views: [H; 2],
    font: H,
    nav: Vec<H>,
    commands: Vec<H>,
    tabs: Vec<Tab>,
    active: usize,
    items: Vec<Item>,
    tree: Option<tree::Tree>,
    pinned: Vec<PathBuf>,
    recent: Vec<PathBuf>,
    hidden: bool,
    pending_rename: Option<(PathBuf, String)>,
    search_rx: Option<Receiver<Vec<Item>>>,
    cancel: Option<Arc<AtomicBool>>,
    searching: bool,
    desktop_surface: bool,
    shell_host: bool,
    drag: Option<drag::DropTarget>,
    preview_hwnd: H,
    details_hwnd: H,
    show_preview: bool,
    show_details: bool,
    preview_handler: Option<preview::Preview>,
    preview_path: Option<PathBuf>,
    thumbnails: Option<thumb::Thumbnails>,
    dir_rx: Option<Receiver<Result<Vec<Item>, String>>>,
    dir_cancel: Option<Arc<AtomicBool>>,
    dir_generation: usize,
    loading: bool,
    dir_dirty: Option<Arc<AtomicBool>>,
    last_location: Option<Location>,
    pending_select: Vec<PathBuf>,
    pending_edit: Option<PathBuf>,
    views: view_settings::Views,
    watch_rx: Option<(Receiver<Option<change_notify::Pidl>>, Arc<AtomicBool>)>,
    dir_watch: Option<change_notify::Registration>,
    grouped_list: bool,
    session: session::Session,
}
fn profile() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\"))
}
const KNOWN: [(u32, u16, u16, [u8; 8], &str, &str); 6] = [
    (
        0xb4bfcc3a,
        0xdb2c,
        0x424c,
        [0xb0, 0x29, 0x7f, 0xe9, 0x9a, 0x87, 0xc6, 0x41],
        "Desktop",
        "Desktop",
    ),
    (
        0x374de290,
        0x123f,
        0x4565,
        [0x91, 0x64, 0x39, 0xc4, 0x92, 0x5e, 0x46, 0x7b],
        "Downloads",
        "Downloads",
    ),
    (
        0xfdd39ad0,
        0x238f,
        0x46af,
        [0xad, 0xb4, 0x6c, 0x85, 0x48, 0x03, 0x69, 0xc7],
        "Documents",
        "Documents",
    ),
    (
        0x33e28130,
        0x4e1e,
        0x4676,
        [0x83, 0x5a, 0x98, 0x39, 0x5c, 0x3b, 0xc3, 0xbb],
        "Pictures",
        "Pictures",
    ),
    (
        0x4bd8d571,
        0x6d19,
        0x48d3,
        [0xbe, 0x97, 0x42, 0x22, 0x20, 0x08, 0x0e, 0x43],
        "Music",
        "Music",
    ),
    (
        0x18989b1d,
        0x99b5,
        0x455b,
        [0x84, 0x1c, 0xab, 0x7c, 0x74, 0xe4, 0xdd, 0xfc],
        "Videos",
        "Videos",
    ),
];
#[link(name = "shell32")]
extern "system" {
    fn SHGetKnownFolderPath(id: *const GUID, flags: u32, token: H, out: *mut *mut u16) -> i32;
}
fn known() -> Vec<(String, PathBuf)> {
    KNOWN
        .iter()
        .map(|&(a, b, c, d, label, fallback)| {
            let id = GUID { a, b, c, d };
            let mut p = null_mut();
            let path = unsafe {
                if SHGetKnownFolderPath(&id, 0, 0, &mut p) >= 0 && !p.is_null() {
                    let s = read_wide(p);
                    CoTaskMemFree(p as *mut c_void);
                    PathBuf::from(s)
                } else {
                    profile().join(fallback)
                }
            };
            (label.to_string(), path)
        })
        .collect()
}
fn drives() -> Vec<PathBuf> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| PathBuf::from(format!("{}:\\", (b'A' + i as u8) as char)))
        .collect()
}
fn config_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|p| PathBuf::from(p).join("RustExplorer").join("settings.txt"))
}
fn load_pins() -> Vec<PathBuf> {
    config_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default()
        .lines()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect()
}
fn save_pins(pins: &[PathBuf]) {
    if let Some(p) = config_path() {
        if let Some(d) = p.parent() {
            if std::fs::create_dir_all(d).is_ok() {
                let _ = std::fs::write(
                    p,
                    pins.iter()
                        .map(|p| p.to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
            }
        }
    }
}
unsafe fn child(parent: H, class: &str, title: &str, style: u32, id: usize) -> H {
    CreateWindowExW(
        0,
        wide(class).as_ptr(),
        wide(title).as_ptr(),
        0x40000000 | 0x10000000 | 0x04000000 | style,
        0,
        0,
        10,
        10,
        parent,
        id as H,
        GetModuleHandleW(null()),
        null_mut(),
    )
}
unsafe fn place(h: H, x: i32, y: i32, w: i32, ht: i32) {
    MoveWindow(h, x, y, w.max(1), ht.max(1), 1);
}
impl App {
    fn restore_tabs(&mut self) {
        if self.session.restore && !self.session.locations.is_empty() {
            self.tabs = self
                .session
                .locations
                .iter()
                .cloned()
                .map(Tab::new)
                .collect();
            self.active = self.session.active.min(self.tabs.len() - 1);
        }
    }
    fn persist_session(&self) {
        if !self.desktop_surface {
            session::save(
                config_path()
                    .map(|p| p.with_file_name("session.txt"))
                    .as_deref(),
                self.session.restore,
                &self.tabs,
                self.active,
            );
        }
    }
    unsafe fn apply_theme(&self) {
        theme::frame(self.hwnd);
        theme::list(self.list);
        theme::tree(self.side);
        #[link(name = "user32")]
        extern "system" {
            fn RedrawWindow(hwnd: H, rect: *const RECT, region: H, flags: u32) -> i32;
        }
        RedrawWindow(self.hwnd, null(), 0, 0x0085);
    }
    unsafe fn desktop_setup(&mut self) {
        self.desktop_surface = true;
        desktop::set_window(self.hwnd);
        desktop::init();
        for h in [
            self.tabs_ui,
            self.tab_new,
            self.tab_close,
            self.side,
            self.address,
            self.address_fill,
            self.search,
            self.status,
            self.status_views[0],
            self.status_views[1],
        ]
        .into_iter()
        .chain(self.nav.iter().copied())
        .chain(self.commands.iter().copied())
        {
            ShowWindow(h, 0);
        }
        let style = GetWindowLongPtrW(self.list, -16);
        SetWindowLongPtrW(
            self.list,
            -16,
            (style & !(3 | 0x00800000 | 0x0100 | 0x00100000 | 0x00200000)) | 0x0800 | 0x2000,
        );
        let ex = GetWindowLongPtrW(self.list, -20);
        SetWindowLongPtrW(self.list, -20, ex & !0x200);
        SetWindowPos(self.list, 0, 0, 0, 0, 0, 0x27);
        SetWindowTheme(self.list, wide("").as_ptr(), wide("").as_ptr());
        SendMessageW(self.list, 0x108e, 0, 0);
        SendMessageW(self.list, 0x1001, usize::MAX, 0);
        SendMessageW(self.list, 0x1024, 0, 0x00ffffff);
        SendMessageW(self.list, 0x1026, 0, -1);
        SendMessageW(self.list, 0x1001, 0, -1);
        SendMessageW(self.list, 0x1036, 0x00c00000, 0x00c00000);
        desktop_layout::install(self.list);
        self.go(Location::Desktop);
        self.layout();
    }
    fn new(hwnd: H) -> Self {
        Self {
            hwnd,
            tabs_ui: 0,
            tab_new: 0,
            tab_close: 0,
            side: 0,
            list: 0,
            address: 0,
            address_fill: 0,
            crumbs: vec![],
            address_editing: false,
            search: 0,
            status: 0,
            status_views: [0; 2],
            font: 0,
            nav: vec![],
            commands: vec![],
            tabs: vec![Tab::new(Location::Home)],
            active: 0,
            items: vec![],
            tree: None,
            pinned: load_pins(),
            recent: vec![],
            hidden: false,
            pending_rename: None,
            search_rx: None,
            cancel: None,
            searching: false,
            desktop_surface: false,
            shell_host: false,
            drag: None,
            preview_hwnd: 0,
            details_hwnd: 0,
            show_preview: false,
            show_details: false,
            preview_handler: None,
            preview_path: None,
            thumbnails: None,
            dir_rx: None,
            dir_cancel: None,
            dir_generation: 0,
            loading: false,
            dir_dirty: None,
            last_location: None,
            pending_select: vec![],
            pending_edit: None,
            views: view_settings::Views::load(config_path().map(|p| p.with_file_name("views.txt"))),
            watch_rx: None,
            dir_watch: None,
            grouped_list: false,
            session: session::load(
                config_path()
                    .map(|p| p.with_file_name("session.txt"))
                    .as_deref(),
            ),
        }
    }
    unsafe fn init(&mut self, desktop_mode: bool) {
        let dpi = GetDpiForWindow(self.hwnd).max(96) as i32;
        self.font = CreateFontW(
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
        self.tabs_ui = child(
            self.hwnd,
            "SysTabControl32",
            "",
            0x2000 | 0x0400 | 0x00010000,
            0,
        );
        SetWindowTheme(self.tabs_ui, wide("").as_ptr(), wide("").as_ptr());
        ui::attach_tabs(self.tabs_ui);
        self.tab_new = child(
            self.hwnd,
            "BUTTON",
            "New tab",
            0x00010000 | 0x000b,
            ID_TABNEW,
        );
        self.tab_close = child(
            self.hwnd,
            "BUTTON",
            "Close tab",
            0x00010000 | 0x000b,
            ID_TABCLOSE,
        );
        SetWindowPos(self.tab_close, 0, 0, 0, 0, 0, 0x13);
        for (label, id) in [
            ("←", ID_BACK),
            ("→", ID_FORWARD),
            ("↑", ID_UP),
            ("↻", ID_REFRESH),
        ] {
            let h = child(self.hwnd, "BUTTON", label, 0x00010000 | 0x000b, id);
            self.nav.push(h);
        }
        self.address = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            wide("").as_ptr(),
            0x40000000 | 0x10000000 | 0x00010000 | 0x0080,
            0,
            0,
            10,
            10,
            self.hwnd,
            ID_ADDRESS as H,
            GetModuleHandleW(null()),
            null_mut(),
        );
        self.address_fill = child(
            self.hwnd,
            "BUTTON",
            "Edit address",
            0x00010000 | 0x000b,
            ID_ADDRESS_MODE,
        );
        // Keep the address background behind the breadcrumb buttons.
        SetWindowPos(self.address_fill, 1, 0, 0, 0, 0, 0x13);
        ShowWindow(self.address, 0);
        self.search = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            wide("").as_ptr(),
            0x40000000 | 0x10000000 | 0x00010000 | 0x0080,
            0,
            0,
            10,
            10,
            self.hwnd,
            ID_SEARCH as H,
            GetModuleHandleW(null()),
            null_mut(),
        );
        for (label, id) in [
            ("New", ID_CREATE_MENU),
            ("Cut", ID_CUT),
            ("Copy", ID_COPY),
            ("Paste", ID_PASTE),
            ("Rename", ID_RENAME),
            ("Delete", ID_DELETE),
            ("Sort ▾", ID_SORT_MENU),
            ("View ▾", ID_VIEW),
            ("More ▾", ID_MORE),
            ("Details", ID_DETAILS_TOOL),
        ] {
            self.commands
                .push(child(self.hwnd, "BUTTON", label, 0x00010000 | 0x000b, id));
        }
        self.side = child(
            self.hwnd,
            "SysTreeView32",
            "",
            0x0001 | 0x0020 | 0x1000 | 0x00010000,
            ID_SIDE,
        );
        self.list = CreateWindowExW(
            0,
            wide("SysListView32").as_ptr(),
            wide("").as_ptr(),
            0x40000000
                | 0x10000000
                | 0x00010000
                | 0x0008
                | 0x0040
                | 0x0200
                | if desktop_mode { 0 } else { 0x1000 }
                | 1,
            0,
            0,
            10,
            10,
            self.hwnd,
            0,
            GetModuleHandleW(null()),
            null_mut(),
        );
        self.status = child(self.hwnd, "STATIC", "", 0, 0);
        self.status_views = [
            child(
                self.hwnd,
                "BUTTON",
                "Details view",
                0x000b | 0x10000,
                ID_STATUS_DETAILS,
            ),
            child(
                self.hwnd,
                "BUTTON",
                "Icons view",
                0x000b | 0x10000,
                ID_STATUS_ICONS,
            ),
        ];
        for &h in &self.status_views {
            SetWindowPos(h, 0, 0, 0, 0, 0, 0x13);
        }
        self.preview_hwnd = child(
            self.hwnd,
            "STATIC",
            "Preview unavailable",
            0x00800000 | 0x0001 | 0x0200,
            0,
        );
        self.details_hwnd = child(self.hwnd, "STATIC", "", 0x00800000, 0);
        ShowWindow(self.preview_hwnd, 0);
        ShowWindow(self.details_hwnd, 0);
        for h in [
            self.tabs_ui,
            self.tab_new,
            self.tab_close,
            self.address,
            self.search,
            self.side,
            self.list,
            self.status,
            self.preview_hwnd,
            self.details_hwnd,
        ]
        .into_iter()
        .chain(self.nav.iter().copied())
        .chain(self.commands.iter().copied())
        {
            SendMessageW(h, 0x30, self.font as WP, 1);
        }
        SetWindowTheme(self.list, wide("Explorer").as_ptr(), null());
        self.drag = drag::DropTarget::register(self.list, self.hwnd);
        SetWindowTheme(self.side, wide("Explorer").as_ptr(), null());
        SendMessageW(
            self.search,
            0x1501,
            0,
            wide("Search this folder").as_ptr() as LP,
        );
        self.tree = Some(tree::Tree::new(self.side, self.hwnd));
        self.sidebar();
        SendMessageW(self.list, 0x1036, 0x10020, 0x10020);
        let mut info: SHFILEINFOW = std::mem::zeroed();
        let p = shell::path_w(Path::new("C:\\"));
        let small = SHGetFileInfoW(
            p.as_ptr(),
            0,
            &mut info,
            std::mem::size_of_val(&info) as u32,
            0x4000 | 1,
        );
        let large = SHGetFileInfoW(
            p.as_ptr(),
            0,
            &mut info,
            std::mem::size_of_val(&info) as u32,
            0x4000,
        );
        self.thumbnails = Some(thumb::Thumbnails::new(large));
        if small != 0 {
            SendMessageW(self.list, 0x1003, 1, small);
        }
        if large != 0 {
            SendMessageW(self.list, 0x1003, 0, large);
        }
        for (i, (name, width)) in [
            ("Name", 300),
            ("Date modified", 155),
            ("Type", 145),
            ("Size", 95),
        ]
        .iter()
        .enumerate()
        {
            let mut s = wide(name);
            let mut col: LVCOLUMNW = std::mem::zeroed();
            col.mask = 1 | 2 | 4 | 8;
            col.fmt = if i == 3 { 1 } else { 0 };
            col.cx = *width;
            col.pszText = s.as_mut_ptr();
            col.iSubItem = i as i32;
            SendMessageW(self.list, 0x1061, i, &mut col as *mut _ as LP);
        }
        self.layout();
        self.reload();
        SetTimer(self.hwnd, 1, 1500, 0);
    }
    unsafe fn layout(&self) {
        let mut r = RECT::default();
        GetClientRect(self.hwnd, &mut r);
        if self.desktop_surface {
            let reserved = if self.shell_host {
                taskbar::reserved_height()
            } else {
                0
            };
            place(self.list, 0, 0, r.right, r.bottom - reserved);
            return;
        }
        let dpi = GetDpiForWindow(self.hwnd).max(96) as i32;
        let s = |n: i32| (n * dpi + 48) / 96;
        let w = r.right;
        let h = r.bottom;
        let pad = s(8);
        let count = self.tabs.len().max(1) as i32;
        let caption_space = s(146);
        let tab_width = ((w - caption_space - s(40)).max(s(60)) / count).clamp(s(60), s(220));
        let tab_area = (tab_width * count + s(4)).min((w - caption_space - s(36)).max(1));
        SendMessageW(
            self.tabs_ui,
            0x1329,
            0,
            ((s(32) as LP) << 16) | (tab_width as LP & 0xffff),
        );
        place(self.tabs_ui, 0, 0, tab_area, s(36));
        place(
            self.tab_new,
            (tab_area + s(2)).min((w - caption_space - s(32)).max(0)),
            s(3),
            s(32),
            s(29),
        );
        let mut tab_rect = RECT::default();
        if SendMessageW(
            self.tabs_ui,
            0x130a,
            self.active,
            &mut tab_rect as *mut _ as LP,
        ) != 0
        {
            place(
                self.tab_close,
                (tab_rect.right - s(27)).max(tab_rect.left),
                tab_rect.top + s(3),
                s(24),
                s(24),
            );
            ShowWindow(self.tab_close, 5);
        } else {
            ShowWindow(self.tab_close, 0);
        }
        let y = s(40);
        let nh = s(32);
        let bw = s(36);
        for (i, &v) in self.nav.iter().enumerate() {
            place(v, pad + i as i32 * (bw + s(3)), y, bw, nh);
        }
        let x = pad + 4 * (bw + s(3)) + s(5);
        let search_w = (w / 4).clamp(s(110), s(240));
        let address_w = (w - x - search_w - 3 * pad).max(s(40));
        place(
            self.address,
            x + s(8),
            y + s(4),
            address_w - s(16),
            nh - s(8),
        );
        place(self.address_fill, x, y, address_w, nh);
        let mut cx = x + s(3);
        let end = x + address_w - s(8);
        // Keep the most specific segments visible when the path is long.
        let mut first = 0;
        let mut total: i32 = self.crumbs.iter().map(|c| s(c.2)).sum();
        while first + 1 < self.crumbs.len() && total > end - cx {
            total -= s(self.crumbs[first].2);
            ShowWindow(self.crumbs[first].0, 0);
            first += 1;
        }
        for &(h, _, width) in self.crumbs.iter().skip(first) {
            let bw = s(width).min((end - cx).max(1));
            place(h, cx, y + s(2), bw, nh - s(4));
            ShowWindow(h, if self.address_editing { 0 } else { 5 });
            cx += bw;
        }
        place(
            self.search,
            w - search_w - pad + s(8),
            y + s(4),
            search_w - s(38),
            nh - s(8),
        );
        let widths = [148, 36, 36, 36, 36, 36, 100, 80, 36];
        let mut x = pad;
        for (&b, &width) in self.commands.iter().zip(widths.iter()) {
            let bw = s(width);
            place(b, x, s(80), bw, s(30));
            x += bw + s(3);
        }
        if let Some(&details) = self.commands.last() {
            place(details, (w - s(100) - pad).max(x), s(80), s(100), s(30));
        }
        let top = s(118);
        let bottom = s(27);
        let sidew = s(205).min(w / 3);
        let pane_width = if self.show_preview || self.show_details {
            s(260).min(w / 3)
        } else {
            0
        };
        place(
            self.side,
            pad + s(12),
            top,
            (sidew - s(12)).max(1),
            (h - top - bottom - pad).max(1),
        );
        place(
            self.list,
            sidew + 2 * pad,
            top,
            (w - sidew - 3 * pad - pane_width).max(1),
            (h - top - bottom - pad).max(1),
        );
        if pane_width > 0 {
            let px = w - pane_width;
            let ph = (h - top - bottom - pad).max(1);
            let preview_h = if self.show_preview && self.show_details {
                ph / 2
            } else {
                ph
            };
            if self.show_preview {
                place(self.preview_hwnd, px, top, pane_width - pad, preview_h);
                if let Some(p) = &self.preview_handler {
                    p.resize(self.preview_hwnd);
                }
            }
            if self.show_details {
                let dy = if self.show_preview {
                    preview_h + pad
                } else {
                    0
                };
                place(
                    self.details_hwnd,
                    px,
                    top + dy,
                    pane_width - pad,
                    (ph - dy).max(1),
                );
            }
        }
        place(self.status, pad, h - bottom, w - 2 * pad, bottom);
        for (i, &button) in self.status_views.iter().enumerate() {
            place(
                button,
                w - s(52) + i as i32 * s(24),
                h - s(25),
                s(23),
                s(23),
            );
        }
    }
    fn loc(&self) -> Location {
        self.tabs[self.active].location().clone()
    }
    unsafe fn go(&mut self, l: Location) {
        if let Location::Dir(p) = &l {
            self.recent.retain(|v| v != p);
            self.recent.insert(0, p.clone());
            self.recent.truncate(20);
        }
        self.tabs[self.active].go(l);
        self.reload();
    }
    fn cancel_search(&mut self) {
        if let Some(c) = self.cancel.take() {
            c.store(true, Ordering::Relaxed);
        }
        self.search_rx = None;
        self.searching = false;
    }
    fn cancel_directory(&mut self) {
        self.dir_watch.take();
        self.watch_rx = None;
        if let Some(c) = self.dir_cancel.take() {
            c.store(true, Ordering::Relaxed);
        }
        self.dir_rx = None;
        self.dir_dirty = None;
        self.loading = false;
        self.dir_generation = self.dir_generation.wrapping_add(1);
    }
    fn start_directory(&mut self, path: PathBuf) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.dir_cancel = Some(cancel.clone());
        let (tx, rx) = mpsc::channel();
        self.dir_rx = Some(rx);
        self.loading = true;
        let dirty = Arc::new(AtomicBool::new(false));
        self.dir_dirty = Some(dirty.clone());
        let (watch_tx, watch_rx) = mpsc::channel();
        let registered = Arc::new(AtomicBool::new(false));
        self.watch_rx = Some((watch_rx, registered.clone()));
        let owner = self.hwnd;
        let generation = self.dir_generation;
        let hidden = self.hidden;
        std::thread::spawn(move || {
            let stamp = std::fs::metadata(&path)
                .ok()
                .and_then(|m| m.modified().ok());
            let result = model::directory(&path, hidden, &cancel).map_err(|e| e.to_string());
            let watch = result.is_ok();
            if cancel.load(Ordering::Relaxed) || tx.send(result).is_err() {
                return;
            }
            unsafe {
                PostMessageW(owner, 0x8004, generation, 0);
            }
            if !watch {
                return;
            }
            let pidl = change_notify::Pidl::parse(Some(&path.to_string_lossy()));
            if watch_tx.send(pidl).is_ok() {
                unsafe {
                    PostMessageW(owner, 0x800a, 0, 0);
                }
            }
            while !cancel.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(1500));
                if cancel.load(Ordering::Relaxed) || registered.load(Ordering::Relaxed) {
                    break;
                }
                let now = std::fs::metadata(&path)
                    .ok()
                    .and_then(|m| m.modified().ok());
                if now != stamp && now.is_some() {
                    dirty.store(true, Ordering::Relaxed);
                    unsafe {
                        PostMessageW(owner, 0x8005, generation, 0);
                    }
                    break;
                }
            }
        });
    }
    fn start_shell(&mut self, parsing: Option<String>) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.dir_cancel = Some(cancel.clone());
        let (tx, rx) = mpsc::channel();
        self.dir_rx = Some(rx);
        self.loading = true;
        self.dir_dirty = Some(Arc::new(AtomicBool::new(false)));
        let (watch_tx, watch_rx) = mpsc::channel();
        self.watch_rx = Some((watch_rx, Arc::new(AtomicBool::new(false))));
        let owner = self.hwnd;
        let generation = self.dir_generation;
        let hidden = self.hidden;
        std::thread::spawn(move || unsafe {
            let hr = transfer::OleInitialize(null_mut());
            let result = if hr < 0 {
                Err(format!("OleInitialize: {hr:#x}"))
            } else {
                let result = namespace::enumerate(owner, parsing.as_deref(), hidden);
                transfer::OleUninitialize();
                result
            };
            if !cancel.load(Ordering::Relaxed) && tx.send(result).is_ok() {
                PostMessageW(owner, 0x8004, generation, 0);
                let pidl = change_notify::Pidl::parse(parsing.as_deref());
                if !cancel.load(Ordering::Relaxed) && watch_tx.send(pidl).is_ok() {
                    PostMessageW(owner, 0x800a, 0, 0);
                }
            }
        });
    }
    unsafe fn finish_watch(&mut self) {
        let Some((rx, registered)) = self.watch_rx.as_ref() else {
            return;
        };
        let Ok(pidl) = rx.try_recv() else { return };
        self.dir_watch = pidl.and_then(|id| change_notify::Registration::new(self.hwnd, id));
        registered.store(self.dir_watch.is_some(), Ordering::Relaxed);
        self.watch_rx = None;
    }
    unsafe fn finish_directory(&mut self, generation: usize) {
        if generation != self.dir_generation {
            return;
        }
        let Some(rx) = self.dir_rx.as_ref() else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("Loading was interrupted.".into()),
        };
        self.dir_rx = None;
        self.loading = false;
        match result {
            Ok(items) => {
                self.items = items;
                self.render();
                self.restore_selection();
            }
            Err(e) => {
                self.render();
                self.status_text(&format!("Could not open folder: {e}"));
            }
        }
    }
    unsafe fn restore_selection(&mut self) {
        for p in self.pending_select.drain(..).collect::<Vec<_>>() {
            self.select_path(&p);
        }
        if let Some(p) = self.pending_edit.take() {
            if let Some(i) = self.items.iter().position(|v| v.path == p) {
                SendMessageW(self.list, 0x1076, i, 0);
            }
        }
    }
    unsafe fn update_tabs(&self) {
        SendMessageW(self.tabs_ui, 0x1309, 0, 0);
        for (i, t) in self.tabs.iter().enumerate() {
            let title = if let Location::Shell(p) = t.location() {
                namespace::display_name(p).unwrap_or_else(|| t.location().title())
            } else {
                t.location().title()
            };
            let mut s = wide(&title);
            let mut item: TCITEMW = std::mem::zeroed();
            item.mask = 1;
            item.pszText = s.as_mut_ptr();
            SendMessageW(self.tabs_ui, 0x133e, i, &mut item as *mut _ as LP);
        }
        SendMessageW(self.tabs_ui, 0x130c, self.active, 0);
        self.layout();
    }
    unsafe fn sidebar(&mut self) {
        if let Some(tree) = self.tree.as_mut() {
            tree.rebuild(&known(), &self.pinned, &drives());
        }
    }
    unsafe fn reload(&mut self) {
        let loc = self.loc();
        if !self.desktop_surface {
            let view = self.views.get(&loc);
            self.tabs[self.active].view = view.mode;
            self.tabs[self.active].sort_col = view.column;
            self.tabs[self.active].ascending = view.ascending;
            self.tabs[self.active].group = view.group;
            self.tabs[self.active].icon_size = view.icon_size;
            SendMessageW(self.list, 0x108e, view.mode.min(4) as WP, 0);
        }
        if self.last_location.as_ref() == Some(&loc) && self.pending_select.is_empty() {
            self.pending_select = self
                .selected_indices()
                .into_iter()
                .map(|i| self.items[i].path.clone())
                .collect();
        } else if self.last_location.as_ref() != Some(&loc) {
            self.pending_select.clear();
            self.pending_edit = None;
        }
        self.last_location = Some(loc.clone());
        self.cancel_search();
        self.cancel_directory();
        self.items.clear();
        self.update_tabs();
        if let Some(tree) = self.tree.as_mut() {
            tree.sync(&loc);
        }
        let addr = match &loc {
            Location::Home => "Home".into(),
            Location::ThisPc => "This PC".into(),
            Location::Desktop => "Desktop".into(),
            Location::Shell(p) => p.clone(),
            Location::Dir(p) | Location::Search(p, _) => p.to_string_lossy().into_owned(),
        };
        SetWindowTextW(self.address, wide(&addr).as_ptr());
        self.rebuild_crumbs(&loc);
        let query = if let Location::Search(_, q) = &loc {
            q.as_str()
        } else {
            ""
        };
        SetWindowTextW(self.search, wide(query).as_ptr());
        let result: Result<Vec<Item>, String> = match &loc {
            Location::Home => {
                let mut paths = self.pinned.clone();
                paths.extend(known().into_iter().map(|(_, p)| p));
                paths.extend(self.recent.clone());
                let mut v = Vec::new();
                for p in paths {
                    if !v.iter().any(|i: &Item| i.path == p) {
                        if let Ok(i) = Item::from_path(p) {
                            v.push(i);
                        }
                    }
                }
                Ok(v)
            }
            Location::ThisPc => {
                self.start_shell(Some(namespace::THIS_PC.into()));
                Ok(Vec::new())
            }
            Location::Desktop => {
                self.start_shell(None);
                Ok(Vec::new())
            }
            Location::Shell(p) => {
                self.start_shell(Some(p.clone()));
                Ok(Vec::new())
            }
            Location::Dir(p) => {
                self.start_directory(p.clone());
                Ok(Vec::new())
            }
            Location::Search(p, q) => {
                self.start_search(p.clone(), q.clone());
                Ok(Vec::new())
            }
        };
        match result {
            Ok(v) => self.items = v,
            Err(e) => {
                self.render();
                self.status_text(&format!("Could not open folder: {e}"));
                return;
            }
        }
        self.render();
        if !self.loading {
            self.restore_selection();
        }
    }
    unsafe fn status_text(&self, s: &str) {
        SetWindowTextW(self.status, wide(s).as_ptr());
    }
    unsafe fn update_panes(&mut self) {
        if !self.show_preview && !self.show_details {
            return;
        }
        let selected = self.selected_indices();
        let item = if selected.len() == 1 {
            self.items.get(selected[0])
        } else {
            None
        };
        if self.show_details {
            let text = if let Some(i) = item {
                format!(
                    "  {}\n\n  Type\n  {}\n\n  Size\n  {}\n\n  Modified\n  {}\n\n  Path\n  {}",
                    i.name,
                    i.type_name
                        .clone()
                        .unwrap_or_else(|| model::extension(&i.path)),
                    if i.dir {
                        "Folder".into()
                    } else {
                        model::size_text(i.size)
                    },
                    model::date_text(i.modified),
                    i.path.display()
                )
            } else {
                format!("  Items selected: {}", selected.len())
            };
            SetWindowTextW(self.details_hwnd, wide(&text).as_ptr());
        }
        let path = if self.show_preview {
            item.filter(|i| !i.dir && i.path.is_file())
                .map(|i| i.path.clone())
        } else {
            None
        };
        if path != self.preview_path {
            self.preview_handler.take();
            self.preview_path = path.clone();
            if let Some(p) = path {
                SetWindowTextW(self.preview_hwnd, wide("").as_ptr());
                self.preview_handler = preview::Preview::load(self.preview_hwnd, &p);
            }
            if self.preview_handler.is_none() {
                SetWindowTextW(self.preview_hwnd, wide("Preview unavailable").as_ptr());
            }
        }
    }
    unsafe fn status_update(&self) {
        #[link(name = "user32")]
        extern "system" {
            fn EnableWindow(hwnd: H, enable: i32) -> i32;
        }
        let selection_count = self.selected_indices().len();
        for &button in &self.commands {
            let id = GetWindowLongPtrW(button, -12) as usize;
            if matches!(id, ID_CUT | ID_COPY | ID_RENAME | ID_DELETE) {
                let enabled = if id == ID_RENAME {
                    selection_count == 1
                } else {
                    selection_count > 0
                };
                EnableWindow(button, i32::from(enabled));
            }
        }
        if self.loading {
            self.status_text("Loading…");
            return;
        }
        if self.searching {
            self.status_text("Searching…");
            return;
        }
        let count = self.selected().len();
        let total = self.items.len();
        if count > 0 {
            self.status_text(&format!("Selected: {count} of {total}"));
        } else {
            self.status_text(&format!("Items: {total}"));
        }
    }
    unsafe fn set_grouped_list(&mut self, grouped: bool) {
        if self.desktop_surface || self.grouped_list == grouped {
            return;
        }
        let new_list = CreateWindowExW(
            0,
            wide("SysListView32").as_ptr(),
            wide("").as_ptr(),
            0x40000000
                | 0x10000000
                | 0x00010000
                | 0x0008
                | 0x0040
                | 0x0200
                | if grouped { 0 } else { 0x1000 }
                | 1,
            0,
            0,
            10,
            10,
            self.hwnd,
            0,
            GetModuleHandleW(null()),
            null_mut(),
        );
        if new_list == 0 {
            return;
        }
        let old = self.list;
        let focused = GetFocus() == old;
        self.drag.take();
        if let Some(t) = self.thumbnails.as_mut() {
            t.reset(old);
        }
        self.list = new_list;
        self.grouped_list = grouped;
        DestroyWindow(old);
        SendMessageW(new_list, 0x30, self.font as WP, 1);
        theme::list(new_list);
        SendMessageW(new_list, 0x1036, 0x10020, 0x10020);
        self.drag = drag::DropTarget::register(new_list, self.hwnd);
        let mut info: SHFILEINFOW = std::mem::zeroed();
        let path = shell::path_w(Path::new("C:\\"));
        for (slot, flags) in [(1, 0x4001), (0, 0x4000)] {
            let images = SHGetFileInfoW(
                path.as_ptr(),
                0,
                &mut info,
                std::mem::size_of_val(&info) as u32,
                flags,
            );
            if images != 0 {
                SendMessageW(new_list, 0x1003, slot, images);
            }
        }
        for (i, (name, width)) in [
            ("Name", 300),
            ("Date modified", 155),
            ("Type", 145),
            ("Size", 95),
        ]
        .iter()
        .enumerate()
        {
            let mut text = wide(name);
            let mut col: LVCOLUMNW = std::mem::zeroed();
            col.mask = 15;
            col.fmt = if i == 3 { 1 } else { 0 };
            col.cx = *width;
            col.pszText = text.as_mut_ptr();
            col.iSubItem = i as i32;
            SendMessageW(new_list, 0x1061, i, &mut col as *mut _ as LP);
        }
        SendMessageW(
            new_list,
            0x108e,
            self.tabs[self.active].view.min(4) as WP,
            0,
        );
        self.layout();
        if focused {
            SetFocus(new_list);
        }
    }
    unsafe fn render(&mut self) {
        let grouped = !self.desktop_surface
            && self.tabs[self.active].group >= 0
            && self.tabs[self.active].view < 3;
        let tiles = !self.desktop_surface && self.tabs[self.active].view >= 4;
        self.set_grouped_list(grouped || tiles);
        if !self.desktop_surface {
            SendMessageW(
                self.list,
                0x108e,
                self.tabs[self.active].view.min(4) as WP,
                0,
            );
        }
        model::sort(
            &mut self.items,
            self.tabs[self.active].sort_col,
            self.tabs[self.active].ascending,
        );
        let groups = grouped.then(|| grouping::sort(&mut self.items, self.tabs[self.active].group));
        SendMessageW(self.list, 0x0b, 0, 0);
        SendMessageW(self.list, 0x102f, 0, 0);
        let mut icons = std::collections::HashMap::<String, (i32, String)>::new();
        let mut rows = Vec::with_capacity(self.items.len());
        for it in &self.items {
            let ext = model::extension(&it.path);
            let unique =
                !it.dir && matches!(ext.as_str(), "exe" | "lnk" | "ico" | "url" | "appref-ms");
            let key = if it.dir {
                "<folder>".into()
            } else if unique {
                it.path.to_string_lossy().into_owned()
            } else {
                format!(".{ext}")
            };
            let (icon, typ) = icons.entry(key).or_insert_with(|| {
                let mut info: SHFILEINFOW = std::mem::zeroed();
                let dummy = if it.dir {
                    "folder".into()
                } else if unique {
                    it.path.clone()
                } else {
                    PathBuf::from(format!("file.{ext}"))
                };
                let flags = 0x4000 | 0x400 | if unique { 0 } else { 0x10 };
                SHGetFileInfoW(
                    shell::path_w(&dummy).as_ptr(),
                    if it.dir { 0x10 } else { 0x80 },
                    &mut info,
                    std::mem::size_of_val(&info) as u32,
                    flags,
                );
                let end = info.szTypeName.iter().position(|&x| x == 0).unwrap_or(80);
                (
                    info.iIcon,
                    String::from_utf16_lossy(&info.szTypeName[..end]),
                )
            });
            rows.push(list_data::Row {
                text: [
                    wide(&it.name),
                    wide(&model::date_text(it.modified)),
                    wide(&it.type_name.clone().unwrap_or_else(|| typ.clone())),
                    wide(&if it.dir {
                        String::new()
                    } else {
                        model::size_text(it.size)
                    }),
                ],
                icon: it.icon.unwrap_or(*icon),
            });
        }
        if let Some(thumbs) = self.thumbnails.as_mut() {
            if self.tabs[self.active].view == 0 && !self.desktop_surface {
                let dpi = GetDpiForWindow(self.hwnd).max(96) as i32;
                let size = (self.tabs[self.active].icon_size * dpi / 96).clamp(32, 256);
                thumbs.prepare(
                    self.list,
                    self.hwnd,
                    &mut rows,
                    self.items.iter().map(|i| i.path.clone()).collect(),
                    size,
                );
                let spacing = if thumbs.active() {
                    let x = size + 32 * dpi / 96;
                    let y = size + 42 * dpi / 96;
                    ((y as LP) << 16) | (x as LP & 0xffff)
                } else {
                    -1
                };
                SendMessageW(self.list, 0x1035, 0, spacing);
            } else {
                thumbs.reset(self.list);
                if !self.desktop_surface {
                    SendMessageW(self.list, 0x1035, 0, -1);
                }
            }
        }
        if self.desktop_surface {
            desktop_layout::populate(self.list, &self.items, &rows);
        } else if tiles {
            tiles::populate(self.list, &rows, self.tabs[self.active].view == 5);
        } else if let Some(groups) = &groups {
            grouping::populate(self.list, groups, &rows);
        }
        list_data::replace(rows);
        if !self.desktop_surface && !self.grouped_list {
            SendMessageW(self.list, 0x102f, self.items.len(), 0);
        }
        SendMessageW(self.list, 0x0b, 1, 0);
        if let Some(target) = &self.drag {
            let folders = self
                .items
                .iter()
                .map(|it| {
                    if it.dir {
                        Some(
                            it.shell_id
                                .as_ref()
                                .map(PathBuf::from)
                                .unwrap_or_else(|| it.path.clone()),
                        )
                    } else {
                        None
                    }
                })
                .collect();
            target.update(self.write_folder(), folders);
        }
        self.update_panes();
        self.status_update();
    }
    unsafe fn save_view_and_render(&mut self) {
        let selected: Vec<_> = self
            .selected_indices()
            .into_iter()
            .filter_map(|i| self.items.get(i).map(|item| item.path.clone()))
            .collect();
        self.views.save(&self.tabs[self.active]);
        self.render();
        for path in selected {
            self.select_path(&path);
        }
    }
    unsafe fn selected_indices(&self) -> Vec<usize> {
        let mut v = Vec::new();
        let mut i = -1isize;
        loop {
            i = SendMessageW(self.list, 0x100c, i as WP, 2);
            if i < 0 {
                break;
            }
            if (i as usize) < self.items.len() {
                v.push(i as usize);
            }
        }
        v
    }
    unsafe fn selected(&self) -> Vec<PathBuf> {
        self.selected_indices()
            .into_iter()
            .map(|i| {
                self.items[i]
                    .shell_id
                    .as_ref()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| self.items[i].path.clone())
            })
            .collect()
    }
    unsafe fn select_path(&self, p: &Path) {
        if let Some(i) = self.items.iter().position(|v| v.path == p) {
            let mut it: LVITEMW = std::mem::zeroed();
            it.state = 3;
            it.stateMask = 3;
            SendMessageW(self.list, 0x102b, i, &mut it as *mut _ as LP);
            SendMessageW(self.list, 0x1013, i, 0);
        }
    }
    unsafe fn open_selected(&mut self) {
        let selected = self.selected_indices();
        if selected.len() == 1 {
            let item = &self.items[selected[0]];
            if item.dir {
                let loc = if item.path.is_dir() {
                    Location::Dir(item.path.clone())
                } else if let Some(id) = &item.shell_id {
                    namespace::location(id)
                } else {
                    Location::Dir(item.path.clone())
                };
                if self.desktop_surface {
                    if let Ok(exe) = std::env::current_exe() {
                        match &loc {
                            Location::Shell(s) => {
                                let _ = std::process::Command::new(exe)
                                    .arg("--shell")
                                    .arg(s)
                                    .spawn();
                            }
                            Location::Dir(p) => {
                                let _ = std::process::Command::new(exe).arg(p).spawn();
                            }
                            _ => (),
                        }
                    }
                    return;
                }
                self.go(loc);
                return;
            }
        }
        for p in self.selected() {
            shell::open(self.hwnd, &p);
        }
    }
    unsafe fn error(&self, e: &str) {
        MessageBoxW(self.hwnd, wide(e).as_ptr(), wide("Explorer").as_ptr(), 0x10);
    }
    unsafe fn operate(
        &mut self,
        kind: u32,
        paths: &[PathBuf],
        dest: Option<&Path>,
        permanent: bool,
    ) {
        if let Err(e) = shell::operation(self.hwnd, kind, paths, dest, permanent) {
            if e != "Operation cancelled." {
                self.error(&e);
            }
        }
        self.reload();
    }
    unsafe fn address_go(&mut self) {
        let s = window_text(self.address);
        let s = s.trim().trim_matches('"');
        if matches!(s, "Home") {
            self.go(Location::Home);
            return;
        }
        if matches!(s, "This PC") {
            self.go(Location::ThisPc);
            return;
        }
        if matches!(s, "Desktop") {
            self.go(Location::Desktop);
            return;
        }
        if s.starts_with("::{") || s.starts_with("shell:") {
            self.go(Location::Shell(s.to_owned()));
            return;
        }
        let mut p = PathBuf::from(s);
        if p.is_relative() {
            if let Some(base) = self.loc().base() {
                p = base.join(p);
            }
        }
        if p.is_dir() {
            self.go(Location::Dir(p));
            SetFocus(self.list);
        } else if p.is_file() {
            shell::open(self.hwnd, &p);
        } else {
            self.error("Path not found.");
        }
    }
    unsafe fn rebuild_crumbs(&mut self, loc: &Location) {
        for (h, _, _) in self.crumbs.drain(..) {
            DestroyWindow(h);
        }
        if self.desktop_surface {
            return;
        }
        let segments: Vec<(String, Location)> = match loc {
            Location::Dir(p) | Location::Search(p, _) => {
                let mut v = vec![("This PC".into(), Location::ThisPc)];
                let ancestors: Vec<_> = p.ancestors().collect();
                for a in ancestors.into_iter().rev() {
                    if a.as_os_str().is_empty() {
                        continue;
                    }
                    let label = a
                        .file_name()
                        .unwrap_or(a.as_os_str())
                        .to_string_lossy()
                        .trim_end_matches(['\\', '/'])
                        .to_owned();
                    v.push((label, Location::Dir(a.to_path_buf())));
                }
                v
            }
            Location::Desktop => vec![("Desktop".into(), Location::Desktop)],
            Location::Shell(p) => vec![
                ("Desktop".into(), Location::Desktop),
                (
                    namespace::display_name(p).unwrap_or_else(|| loc.title()),
                    loc.clone(),
                ),
            ],
            _ => vec![(loc.title(), loc.clone())],
        };
        let count = segments.len().min(99);
        for (i, (label, l)) in segments.into_iter().take(count).enumerate() {
            let text = if i + 1 < count {
                format!("{label}  ›")
            } else {
                label
            };
            let width = (text.encode_utf16().count() as i32 * 8 + 22).clamp(40, 240);
            let h = child(self.hwnd, "BUTTON", &text, 0x000b, CRUMB_FIRST + i);
            SetWindowPos(h, 0, 0, 0, 0, 0, 0x13);
            SendMessageW(h, 0x30, self.font as WP, 1);
            if self.address_editing {
                ShowWindow(h, 0);
            }
            self.crumbs.push((h, l, width));
        }
        self.layout();
    }
    unsafe fn edit_address(&mut self) {
        self.address_editing = true;
        for (h, _, _) in &self.crumbs {
            ShowWindow(*h, 0);
        }
        ShowWindow(self.address_fill, 0);
        ShowWindow(self.address, 5);
        SetFocus(self.address);
        SendMessageW(self.address, 0xb1, 0, -1);
    }
    unsafe fn end_address_edit(&mut self) {
        self.address_editing = false;
        ShowWindow(self.address, 0);
        ShowWindow(self.address_fill, 5);
        self.layout();
    }
    unsafe fn search_go(&mut self) {
        let q = window_text(self.search);
        let q = q.trim().to_owned();
        if q.is_empty() {
            return;
        }
        let base = self
            .loc()
            .base()
            .map(Path::to_path_buf)
            .unwrap_or_else(profile);
        self.go(Location::Search(base, q));
        SetFocus(self.list);
    }
    fn start_search(&mut self, base: PathBuf, query: String) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        let (tx, rx) = mpsc::channel();
        self.search_rx = Some(rx);
        self.searching = true;
        let hidden = self.hidden;
        let owner = self.hwnd;
        std::thread::spawn(move || {
            unsafe {
                let hr = transfer::OleInitialize(null_mut());
                if hr >= 0 {
                    let result = search_folder::search(&base, &query, owner, hidden, &cancel);
                    transfer::OleUninitialize();
                    if let Ok(items) = result {
                        if !cancel.load(Ordering::Relaxed) {
                            let _ = tx.send(items);
                            PostMessageW(owner, 0x8007, 0, 0);
                        }
                        return;
                    }
                }
            }
            let q = query.to_lowercase();
            let mut stack = vec![base];
            let mut found = Vec::new();
            while let Some(dir) = stack.pop() {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(entries) = std::fs::read_dir(dir) else {
                    continue;
                };
                for entry in entries.flatten() {
                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    let Ok(meta) = entry.metadata() else { continue };
                    let attrs = meta.file_attributes();
                    if !hidden && attrs & 6 != 0 {
                        continue;
                    }
                    let p = entry.path();
                    if meta.is_dir() && attrs & 0x400 == 0 {
                        stack.push(p.clone());
                    }
                    if entry
                        .file_name()
                        .to_string_lossy()
                        .to_lowercase()
                        .contains(&q)
                    {
                        if let Ok(item) = Item::from_path(p) {
                            found.push(item);
                        }
                        if found.len() >= 10000 {
                            let _ = tx.send(found);
                            unsafe {
                                PostMessageW(owner, 0x8007, 0, 0);
                            }
                            return;
                        }
                    }
                }
            }
            let _ = tx.send(found);
            unsafe {
                PostMessageW(owner, 0x8007, 0, 0);
            }
        });
    }
    unsafe fn tick(&mut self) {
        if self.loading {
            self.finish_directory(self.dir_generation);
        }
        if self
            .dir_dirty
            .as_ref()
            .is_some_and(|d| d.load(Ordering::Relaxed))
        {
            self.reload();
            return;
        }
        if let Some(t) = self.thumbnails.as_mut() {
            t.poll(self.list);
        }
        if let Some(rx) = &self.search_rx {
            if let Ok(v) = rx.try_recv() {
                self.items = v;
                self.search_rx = None;
                self.cancel = None;
                self.searching = false;
                self.render();
            } else {
                self.status_text("Searching…");
            }
            return;
        }
    }
    unsafe fn button_anchor(&self, id: usize) -> POINT {
        #[link(name = "user32")]
        extern "system" {
            fn GetWindowRect(hwnd: H, rect: *mut RECT) -> i32;
        }
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        if let Some(&button) = self
            .commands
            .iter()
            .find(|&&h| GetWindowLongPtrW(h, -12) as usize == id)
        {
            let mut r = RECT::default();
            if GetWindowRect(button, &mut r) != 0 {
                pt = POINT {
                    x: r.left,
                    y: r.bottom + 2,
                };
            }
        }
        pt
    }
    unsafe fn menu(&mut self, kind: MenuKind) {
        let mut popup = popup::Popup::new(self.hwnd);
        let menu = popup.root();
        if menu == 0 {
            return;
        }
        let view = kind == MenuKind::View;
        let sorting = kind == MenuKind::Sort;
        if sorting {
            popup.plain(menu);
        }
        let entries: Vec<(usize, &str)> = if view {
            vec![
                (ID_EXTRA_ICONS, "Extra large icons"),
                (ID_ICONS, "Large icons"),
                (ID_MEDIUM_ICONS, "Medium icons"),
                (ID_SMALL, "Small icons"),
                (ID_LIST, "List"),
                (ID_DETAILS, "Details"),
                (ID_TILES, "Tiles"),
                (ID_CONTENT, "Content"),
                (ID_PREVIEW, "Preview pane"),
                (ID_DETAILS_PANE, "Details pane"),
            ]
        } else if sorting {
            vec![
                (ID_SORT, "Name"),
                (ID_SORT_DATE, "Date modified"),
                (ID_SORT_TYPE, "Type"),
                (ID_SORT_SIZE, "Size"),
                (ID_SORT_ASC, "Ascending"),
                (ID_SORT_REVERSE, "Descending"),
            ]
        } else {
            vec![
                (ID_TABNEW, "New tab"),
                (ID_TABCLOSE, "Close tab"),
                (ID_HOME, "Home"),
                (ID_PC, "This PC"),
                (ID_DESKTOP, "Desktop"),
                (ID_RECYCLE, "Recycle Bin"),
                (ID_NETWORK, "Network"),
                (ID_LIBRARIES, "Libraries"),
                (ID_DESKTOP_WINDOW, "Open separate desktop"),
                (ID_RESTORE_SESSION, "Restore tabs on startup"),
                (ID_PIN, "Pin folder"),
                (ID_PROPS, "Properties"),
                (ID_SELECT, "Select all"),
            ]
        };
        for (index, (id, label)) in entries.into_iter().enumerate() {
            if (view && index == 8) || (sorting && index == 4) {
                popup.add(menu, 0x800, 0, "");
            }
            let checked = (id == ID_HIDDEN && self.hidden)
                || (id == ID_RESTORE_SESSION && self.session.restore)
                || (id == ID_PREVIEW && self.show_preview)
                || (id == ID_DETAILS_PANE && self.show_details)
                || (id == ID_SORT_REVERSE && !self.tabs[self.active].ascending)
                || (id == ID_SORT_ASC && self.tabs[self.active].ascending)
                || (sorting
                    && matches!(
                        (id, self.tabs[self.active].sort_col),
                        (ID_SORT, 0) | (ID_SORT_DATE, 1) | (ID_SORT_TYPE, 2) | (ID_SORT_SIZE, 3)
                    ))
                || (view
                    && self.tabs[self.active].view == 0
                    && matches!(
                        (id, self.tabs[self.active].icon_size),
                        (ID_EXTRA_ICONS, 256) | (ID_ICONS, 96) | (ID_MEDIUM_ICONS, 48)
                    ))
                || (view
                    && matches!(
                        (id, self.tabs[self.active].view),
                        (ID_DETAILS, 1)
                            | (ID_SMALL, 2)
                            | (ID_LIST, 3)
                            | (ID_TILES, 4)
                            | (ID_CONTENT, 5)
                    ));
            let label = if id == ID_PIN {
                let path = self
                    .selected()
                    .first()
                    .cloned()
                    .or_else(|| self.loc().base().map(Path::to_path_buf));
                if path.is_some_and(|p| self.pinned.contains(&p)) {
                    "Unpin folder"
                } else {
                    label
                }
            } else {
                label
            };
            popup.add(menu, if checked { 8 } else { 0 }, id, label);
        }
        if view {
            popup.add(menu, 0x800, 0, "");
            let show = CreatePopupMenu();
            if show != 0 {
                popup.plain(show);
                popup.add(
                    show,
                    if self.hidden { 8 } else { 0 },
                    ID_HIDDEN,
                    "Hidden items",
                );
                popup.add(menu, 0x10, show as usize, "Show");
            }
        }
        if sorting {
            let group_menu = CreatePopupMenu();
            if group_menu != 0 {
                popup.plain(group_menu);
                for (id, label, mode) in [
                    (ID_GROUP_NONE, "None", -1),
                    (ID_GROUP_NAME, "Name", 0),
                    (ID_GROUP_DATE, "Date modified", 1),
                    (ID_GROUP_TYPE, "Type", 2),
                    (ID_GROUP_SIZE, "Size", 3),
                ] {
                    popup.add(
                        group_menu,
                        if self.tabs[self.active].group == mode {
                            8
                        } else {
                            0
                        },
                        id,
                        label,
                    );
                }
                popup.add(menu, 0x800, 0, "");
                popup.add(menu, 0x10, group_menu as usize, "Group by");
            }
        }
        let pt = self.button_anchor(match kind {
            MenuKind::View => ID_VIEW,
            MenuKind::Sort => ID_SORT_MENU,
            MenuKind::More => ID_MORE,
        });
        let id = popup.track(pt.x, pt.y);
        drop(popup);
        if id > 0 {
            self.command(id as usize);
        }
    }
    unsafe fn background_menu(&mut self, pt: POINT) {
        let mut popup = popup::Popup::new(self.hwnd);
        popup.context();
        let menu = popup.root();
        if menu == 0 {
            return;
        }
        if self.desktop_surface {
            let view = CreatePopupMenu();
            if view != 0 {
                let (snap, auto) = desktop_layout::options();
                popup.add(
                    view,
                    if auto { 8 } else { 0 },
                    ID_DESKTOP_AUTO,
                    "Auto arrange icons",
                );
                popup.add(
                    view,
                    if snap { 8 } else { 0 },
                    ID_DESKTOP_SNAP,
                    "Align icons to grid",
                );
                popup.add(view, 0x800, 0, "");
                popup.add(view, 0, ID_DESKTOP_ARRANGE, "Arrange now");
                popup.add(menu, 0x10, view as usize, "View");
            }
            popup.add(menu, 0x800, 0, "");
            popup.add(menu, 0, ID_REFRESH, "Refresh");
            popup.add(menu, 0, ID_NEW, "New folder");
            popup.add(menu, 0x800, 0, "");
            popup.add(menu, 0, ID_DESKTOP_WINDOW, "Close desktop");
        } else {
            let view = CreatePopupMenu();
            if view != 0 {
                for (id, label) in [
                    (ID_EXTRA_ICONS, "Extra large icons"),
                    (ID_ICONS, "Large icons"),
                    (ID_MEDIUM_ICONS, "Medium icons"),
                    (ID_SMALL, "Small icons"),
                    (ID_LIST, "List"),
                    (ID_DETAILS, "Details"),
                    (ID_TILES, "Tiles"),
                    (ID_CONTENT, "Content"),
                ] {
                    let checked = matches!(
                        (
                            id,
                            self.tabs[self.active].view,
                            self.tabs[self.active].icon_size
                        ),
                        (ID_EXTRA_ICONS, 0, 256)
                            | (ID_ICONS, 0, 96)
                            | (ID_MEDIUM_ICONS, 0, 48)
                            | (ID_SMALL, 2, _)
                            | (ID_LIST, 3, _)
                            | (ID_DETAILS, 1, _)
                            | (ID_TILES, 4, _)
                            | (ID_CONTENT, 5, _)
                    );
                    popup.add(view, if checked { 8 } else { 0 }, id, label);
                }
                popup.add(view, 0x800, 0, "");
                popup.add(
                    view,
                    if self.show_preview { 8 } else { 0 },
                    ID_PREVIEW,
                    "Preview pane",
                );
                popup.add(
                    view,
                    if self.show_details { 8 } else { 0 },
                    ID_DETAILS_PANE,
                    "Details pane",
                );
                popup.add(menu, 0x10, view as usize, "View");
            }
            let sort = CreatePopupMenu();
            if sort != 0 {
                popup.plain(sort);
                for (id, label, col) in [
                    (ID_SORT, "Name", 0),
                    (ID_SORT_DATE, "Date modified", 1),
                    (ID_SORT_TYPE, "Type", 2),
                    (ID_SORT_SIZE, "Size", 3),
                ] {
                    popup.add(
                        sort,
                        if self.tabs[self.active].sort_col == col {
                            8
                        } else {
                            0
                        },
                        id,
                        label,
                    );
                }
                popup.add(sort, 0x800, 0, "");
                popup.add(
                    sort,
                    if self.tabs[self.active].ascending {
                        8
                    } else {
                        0
                    },
                    ID_SORT_ASC,
                    "Ascending",
                );
                popup.add(
                    sort,
                    if !self.tabs[self.active].ascending {
                        8
                    } else {
                        0
                    },
                    ID_SORT_REVERSE,
                    "Descending",
                );
                popup.add(menu, 0x10, sort as usize, "Sort");
            }
            let group = CreatePopupMenu();
            if group != 0 {
                popup.plain(group);
                for (id, label, mode) in [
                    (ID_GROUP_NONE, "None", -1),
                    (ID_GROUP_NAME, "Name", 0),
                    (ID_GROUP_DATE, "Date modified", 1),
                    (ID_GROUP_TYPE, "Type", 2),
                    (ID_GROUP_SIZE, "Size", 3),
                ] {
                    popup.add(
                        group,
                        if self.tabs[self.active].group == mode {
                            8
                        } else {
                            0
                        },
                        id,
                        label,
                    );
                }
                popup.add(menu, 0x10, group as usize, "Group by");
            }
            popup.add(menu, 0x800, 0, "");
            popup.add(menu, 0, ID_REFRESH, "Refresh");
            popup.add(
                menu,
                if shell::can_paste() { 0 } else { 1 },
                ID_PASTE,
                "Paste",
            );
            let new = CreatePopupMenu();
            if new != 0 {
                popup.add(new, 0, ID_NEW, "New folder");
                popup.add(menu, 0x10, new as usize, "New");
            }
            popup.add(menu, 0x800, 0, "");
            popup.add(menu, 0, ID_BACKGROUND_SHELL, "Show more options");
        }
        let id = popup.track(pt.x, pt.y);
        drop(popup);
        if id == ID_BACKGROUND_SHELL as i32 {
            let parsing = match self.loc() {
                Location::Dir(p) | Location::Search(p, _) => Some(shell::path_w(&p)),
                Location::ThisPc => Some(wide(namespace::THIS_PC)),
                Location::Shell(p) => Some(wide(&p)),
                _ => None,
            };
            if !shell::background_menu(self.hwnd, parsing.as_deref(), pt) {
                self.error("The system folder menu is unavailable.");
            }
        } else if id > 0 {
            self.command(id as usize);
        }
    }
    unsafe fn context(&mut self) {
        #[repr(C)]
        struct Hit {
            pt: POINT,
            flags: u32,
            item: i32,
            sub: i32,
            group: i32,
        }
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        let mut local = pt;
        ScreenToClient(self.list, &mut local);
        let mut hit = Hit {
            pt: local,
            flags: 0,
            item: -1,
            sub: 0,
            group: 0,
        };
        let i = SendMessageW(self.list, 0x1012, 0, &mut hit as *mut _ as LP);
        if i < 0 {
            self.background_menu(pt);
            return;
        }
        if !self.selected_indices().contains(&(i as usize)) {
            let mut clear: LVITEMW = std::mem::zeroed();
            clear.stateMask = 3;
            SendMessageW(self.list, 0x102b, usize::MAX, &mut clear as *mut _ as LP);
            self.select_path(&self.items[i as usize].path);
        }
        let paths = self.selected();
        let mut popup = popup::Popup::new(self.hwnd);
        popup.context();
        let menu = popup.root();
        if menu == 0 {
            return;
        }
        popup.toolbar(
            menu,
            &[
                (ID_CUT, "Cut", !paths.is_empty()),
                (ID_COPY, "Copy", !paths.is_empty()),
                (ID_RENAME, "Rename", paths.len() == 1),
                (ID_DELETE, "Delete", !paths.is_empty()),
            ],
        );
        popup.add(menu, 0x800, 0, "");
        popup.add(menu, 0x1000, ID_OPEN, "Open");
        let selected = self.selected_indices();
        if selected.len() == 1 && self.items[selected[0]].dir && !self.desktop_surface {
            popup.folder_icon();
            popup.add(menu, 0, ID_OPEN_TAB, "Open in new tab");
            popup.add(menu, 0, ID_OPEN_WINDOW, "Open in new window");
            let pinned = self.pinned.contains(&self.items[selected[0]].path);
            popup.add(
                menu,
                0,
                ID_PIN,
                if pinned {
                    "Unpin from Quick access"
                } else {
                    "Pin to Quick access"
                },
            );
        }
        popup.add(menu, 0, ID_COPY_PATH, "Copy as path");
        popup.add(menu, 0, ID_PROPS, "Properties");
        popup.add(menu, 0x800, 0, "");
        popup.add(menu, 0, ID_SHELL_MENU, "Show more options");
        let id = popup.track(pt.x, pt.y);
        drop(popup);
        if id == ID_SHELL_MENU as i32 {
            if !shell::context_menu(self.hwnd, &paths, pt) {
                self.error("The system menu is unavailable for the selected items.");
            }
            self.reload();
        } else if id > 0 {
            self.command(id as usize);
        }
    }
    unsafe fn command(&mut self, id: usize) {
        match id {
            ID_BACK => {
                if self.tabs[self.active].back() {
                    self.reload();
                }
            }
            ID_FORWARD => {
                if self.tabs[self.active].forward() {
                    self.reload();
                }
            }
            ID_UP => {
                if let Location::Shell(p) = self.loc() {
                    if let Some(parent) = namespace::parent(&p) {
                        self.go(parent);
                    }
                } else if let Some(p) = self.loc().base().and_then(Path::parent) {
                    self.go(Location::Dir(p.to_path_buf()));
                } else {
                    self.go(Location::ThisPc);
                }
            }
            ID_REFRESH => self.reload(),
            ID_CREATE_MENU => {
                let mut popup = popup::Popup::new(self.hwnd);
                let menu = popup.root();
                popup.add(menu, 0, ID_NEW, "New folder");
                let pt = self.button_anchor(ID_CREATE_MENU);
                let id = popup.track(pt.x, pt.y);
                drop(popup);
                if id == ID_NEW as i32 {
                    self.command(ID_NEW);
                }
            }
            ID_STATUS_DETAILS => self.command(ID_DETAILS),
            ID_STATUS_ICONS => self.command(ID_ICONS),
            ID_NEW => {
                if let Location::Shell(p) = self.loc() {
                    if let Err(e) = shell::new_folder(self.hwnd, Path::new(&p), "New folder") {
                        self.error(&e);
                    }
                    self.reload();
                    return;
                }
                if let Some(base) = self.write_folder() {
                    for n in 1..10000 {
                        let p = base.join(if n == 1 {
                            "New folder".into()
                        } else {
                            format!("New folder ({n})")
                        });
                        match std::fs::create_dir(&p) {
                            Ok(()) => {
                                self.pending_select = vec![p.clone()];
                                self.pending_edit = Some(p);
                                self.reload();
                                break;
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                            Err(e) => {
                                self.error(&e.to_string());
                                break;
                            }
                        }
                    }
                }
            }
            ID_CUT | ID_COPY => {
                let paths = self.selected();
                if !paths.is_empty() && !transfer::copy(&paths, id == ID_CUT) {
                    if paths.iter().all(|p| p.exists()) {
                        if let Err(e) = shell::clipboard_set(self.hwnd, &paths, id == ID_CUT) {
                            self.error(&e);
                        }
                    } else {
                        self.error("Could not copy Shell items.");
                    }
                }
            }
            ID_PASTE => {
                if let Some(p) = self.write_folder() {
                    match transfer::paste(self.hwnd, &p) {
                        Ok(()) => self.reload(),
                        Err(e) => self.error(&e),
                    }
                }
            }
            ID_RENAME => {
                if let Some(&i) = self.selected_indices().first() {
                    SendMessageW(self.list, 0x1076, i, 0);
                }
            }
            ID_DELETE => {
                let p = self.selected();
                self.operate(3, &p, None, GetKeyState(0x10) < 0);
            }
            ID_VIEW => self.menu(MenuKind::View),
            ID_SORT_MENU => self.menu(MenuKind::Sort),
            ID_MORE => self.menu(MenuKind::More),
            ID_DETAILS | ID_LIST | ID_ICONS | ID_SMALL | ID_MEDIUM_ICONS | ID_EXTRA_ICONS
            | ID_TILES | ID_CONTENT => {
                let view = match id {
                    ID_DETAILS => 1,
                    ID_LIST => 3,
                    ID_TILES => 4,
                    ID_CONTENT => 5,
                    ID_ICONS | ID_MEDIUM_ICONS | ID_EXTRA_ICONS => 0,
                    _ => 2,
                };
                self.tabs[self.active].view = view;
                if view == 0 {
                    self.tabs[self.active].icon_size = match id {
                        ID_MEDIUM_ICONS => 48,
                        ID_EXTRA_ICONS => 256,
                        _ => 96,
                    };
                }
                if view >= 3 {
                    self.tabs[self.active].group = -1;
                }
                SendMessageW(self.list, 0x108e, view.min(4) as WP, 0);
                theme::attach_header(self.list);
                self.save_view_and_render();
            }
            ID_GROUP_NONE | ID_GROUP_NAME | ID_GROUP_DATE | ID_GROUP_TYPE | ID_GROUP_SIZE => {
                self.tabs[self.active].group = match id {
                    ID_GROUP_NAME => 0,
                    ID_GROUP_DATE => 1,
                    ID_GROUP_TYPE => 2,
                    ID_GROUP_SIZE => 3,
                    _ => -1,
                };
                if self.tabs[self.active].view >= 3 {
                    self.tabs[self.active].view = 1;
                }
                self.save_view_and_render();
            }
            ID_HIDDEN => {
                self.hidden = !self.hidden;
                self.reload();
            }
            ID_DETAILS_TOOL => self.command(ID_DETAILS_PANE),
            ID_PREVIEW | ID_DETAILS_PANE => {
                if id == ID_PREVIEW {
                    self.show_preview = !self.show_preview;
                    if !self.show_preview {
                        self.preview_handler.take();
                        self.preview_path = None;
                    }
                    ShowWindow(self.preview_hwnd, if self.show_preview { 5 } else { 0 });
                } else {
                    self.show_details = !self.show_details;
                    ShowWindow(self.details_hwnd, if self.show_details { 5 } else { 0 });
                }
                self.layout();
                self.update_panes();
            }
            ID_RESTORE_SESSION => {
                self.session.restore = !self.session.restore;
                self.persist_session();
            }
            ID_PIN => {
                if let Some(p) = self
                    .selected()
                    .first()
                    .cloned()
                    .or_else(|| self.loc().base().map(Path::to_path_buf))
                {
                    if p.is_dir() && !self.pinned.contains(&p) {
                        self.pinned.push(p);
                        save_pins(&self.pinned);
                        self.sidebar();
                    } else if let Some(i) = self.pinned.iter().position(|v| *v == p) {
                        self.pinned.remove(i);
                        save_pins(&self.pinned);
                        self.sidebar();
                    }
                }
            }
            ID_PROPS => {
                if let Some(p) = self
                    .selected()
                    .first()
                    .cloned()
                    .or_else(|| self.loc().base().map(Path::to_path_buf))
                {
                    shell::properties(self.hwnd, &p);
                }
            }
            ID_OPEN => self.open_selected(),
            ID_OPEN_TAB | ID_OPEN_WINDOW => {
                let selected = self.selected_indices();
                if selected.len() == 1 {
                    let item = &self.items[selected[0]];
                    if item.dir {
                        let loc = if item.path.is_dir() {
                            Location::Dir(item.path.clone())
                        } else if let Some(id) = &item.shell_id {
                            namespace::location(id)
                        } else {
                            Location::Dir(item.path.clone())
                        };
                        if id == ID_OPEN_TAB {
                            self.tabs.push(Tab::new(loc));
                            self.active = self.tabs.len() - 1;
                            self.reload();
                        } else if let Ok(exe) = std::env::current_exe() {
                            match loc {
                                Location::Dir(p) => {
                                    let _ = std::process::Command::new(exe).arg(p).spawn();
                                }
                                Location::Shell(s) => {
                                    let _ = std::process::Command::new(exe)
                                        .arg("--shell")
                                        .arg(s)
                                        .spawn();
                                }
                                _ => (),
                            }
                        }
                    }
                }
            }
            ID_COPY_PATH => {
                let text = self
                    .selected()
                    .iter()
                    .map(|p| format!("\"{}\"", p.display()))
                    .collect::<Vec<_>>()
                    .join("\r\n");
                if !text.is_empty() {
                    shell::clipboard_text(self.hwnd, &text);
                }
            }
            ID_SELECT => {
                let mut it: LVITEMW = std::mem::zeroed();
                it.state = 2;
                it.stateMask = 2;
                SendMessageW(self.list, 0x102b, usize::MAX, &mut it as *mut _ as LP);
                self.status_update();
            }
            ID_SORT | ID_SORT_DATE | ID_SORT_TYPE | ID_SORT_SIZE => {
                self.tabs[self.active].sort_col = match id {
                    ID_SORT_DATE => 1,
                    ID_SORT_TYPE => 2,
                    ID_SORT_SIZE => 3,
                    _ => 0,
                };
                self.tabs[self.active].ascending = true;
                self.save_view_and_render();
            }
            ID_SORT_ASC | ID_SORT_REVERSE => {
                self.tabs[self.active].ascending = id == ID_SORT_ASC;
                self.save_view_and_render();
            }
            ID_DESKTOP_ARRANGE if self.desktop_surface => {
                desktop_layout::reset_positions();
                self.render();
                desktop_layout::save_positions(self.list);
            }
            ID_DESKTOP_SNAP if self.desktop_surface => desktop_layout::toggle_snap(self.list),
            ID_DESKTOP_AUTO if self.desktop_surface => {
                if desktop_layout::toggle_auto() {
                    desktop_layout::reset_positions();
                    self.render();
                    desktop_layout::save_positions(self.list);
                }
            }
            ID_HOME => self.go(Location::Home),
            ID_PC => self.go(Location::ThisPc),
            ID_DESKTOP => self.go(Location::Desktop),
            ID_RECYCLE => self.go(Location::Shell(
                "::{645FF040-5081-101B-9F08-00AA002F954E}".into(),
            )),
            ID_NETWORK => self.go(Location::Shell(
                "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}".into(),
            )),
            ID_LIBRARIES => self.go(Location::Shell(
                "::{031E4825-7B94-4DC3-B131-E946B44C8DD5}".into(),
            )),
            ID_DESKTOP_WINDOW => {
                if self.desktop_surface {
                    PostMessageW(self.hwnd, 0x10, 0, 0);
                } else if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).arg("--desktop").spawn();
                }
            }
            ID_TABNEW => {
                let l = self.loc();
                self.tabs.push(Tab::new(l));
                self.active = self.tabs.len() - 1;
                self.reload();
            }
            ID_TABCLOSE => {
                if self.tabs.len() > 1 {
                    self.tabs.remove(self.active);
                    self.active = self.active.min(self.tabs.len() - 1);
                    self.reload();
                } else if !self.desktop_surface {
                    PostMessageW(self.hwnd, 0x10, 0, 0);
                }
            }
            _ => (),
        }
    }

    fn write_folder(&self) -> Option<PathBuf> {
        match self.loc() {
            Location::Dir(p) => Some(p),
            Location::Desktop => known().into_iter().next().map(|(_, p)| p),
            Location::Shell(p) => Some(PathBuf::from(p)),
            _ => None,
        }
    }

    unsafe fn notify(&mut self, l: LP) -> Option<LRESULT> {
        if l == 0 {
            return None;
        }
        let hdr = &*(l as *const NMHDR);
        let code = hdr.code as i32;
        if hdr.hwndFrom == self.side {
            if code == -454 {
                if let Some(tree) = self.tree.as_mut() {
                    tree.load(tree::expanding_item(l));
                }
                return Some(0);
            }
            if code == -451 {
                let loc = self
                    .tree
                    .as_ref()
                    .and_then(|t| t.location(tree::expanding_item(l)));
                if let Some(loc) = loc {
                    if self.loc() != loc {
                        self.go(loc);
                    }
                }
                return Some(0);
            }
        }
        if hdr.hwndFrom == self.tabs_ui && code == -551 {
            let i = SendMessageW(self.tabs_ui, 0x130b, 0, 0);
            if i >= 0 && (i as usize) < self.tabs.len() {
                self.active = i as usize;
                SendMessageW(
                    self.list,
                    0x108e,
                    self.tabs[self.active].view.min(4) as WP,
                    0,
                );
                self.reload();
            }
            return Some(0);
        }
        if hdr.hwndFrom != self.list {
            return None;
        }
        match code {
            -109 => {
                if self.desktop_surface {
                    return Some(0);
                }
                drag::start(self.hwnd, &self.selected());
                self.reload();
                Some(0)
            }
            -3 => {
                self.open_selected();
                Some(0)
            }
            -5 => {
                self.context();
                Some(1)
            }
            -101 => {
                self.status_update();
                self.update_panes();
                None
            }
            -108 => {
                let n = &*(l as *const NMLISTVIEW);
                let col = n.iSubItem;
                if self.tabs[self.active].sort_col == col {
                    self.tabs[self.active].ascending = !self.tabs[self.active].ascending;
                } else {
                    self.tabs[self.active].sort_col = col;
                    self.tabs[self.active].ascending = true;
                }
                self.save_view_and_render();
                Some(0)
            }
            -176 => {
                let n = &*(l as *const NMLVDISPINFOW);
                if !n.item.pszText.is_null() && n.item.iItem >= 0 {
                    let name = read_wide(n.item.pszText);
                    if let Some(it) = self.items.get(n.item.iItem as usize) {
                        if !name.is_empty()
                            && Path::new(&name)
                                .file_name()
                                .is_some_and(|s| s == name.as_str())
                            && !name.contains(['\\', '/', ':'])
                            && name != "."
                            && name != ".."
                        {
                            self.pending_rename = Some((it.path.clone(), name));
                            PostMessageW(self.hwnd, WM_APP_RENAME, 0, 0);
                        }
                    }
                }
                Some(0)
            }
            _ => None,
        }
    }
    unsafe fn finish_rename(&mut self) {
        if let Some((old, name)) = self.pending_rename.take() {
            let new = old.with_file_name(name);
            if old != new {
                self.pending_select = vec![new.clone()];
                self.operate(4, std::slice::from_ref(&old), Some(&new), false);
            }
        }
    }
    unsafe fn key(&mut self, key: u32, system: bool) -> bool {
        if self.desktop_surface && key == 0x1b {
            PostMessageW(self.hwnd, 0x10, 0, 0);
            return true;
        }
        let ctrl = GetKeyState(0x11) < 0;
        let shift = GetKeyState(0x10) < 0;
        let focus = GetFocus();
        if key == 0x0d && !system {
            if focus == self.address {
                self.address_go();
                self.end_address_edit();
                SetFocus(self.list);
                return true;
            }
            if focus == self.search {
                self.search_go();
                return true;
            }
            if focus == self.list {
                self.open_selected();
                return true;
            }
        }
        if system {
            let id = match key {
                0x50 if shift => ID_DETAILS_PANE,
                0x50 => ID_PREVIEW,
                0x25 => ID_BACK,
                0x27 => ID_FORWARD,
                0x26 => ID_UP,
                0x24 => ID_HOME,
                0x44 => {
                    self.edit_address();
                    return true;
                }
                _ => return false,
            };
            self.command(id);
            return true;
        }
        if ctrl {
            let id = match key {
                0x4c => {
                    self.edit_address();
                    return true;
                }
                0x46 => {
                    SetFocus(self.search);
                    SendMessageW(self.search, 0xb1, 0, -1);
                    return true;
                }
                0x54 => ID_TABNEW,
                0x57 => ID_TABCLOSE,
                0x4e if shift => ID_NEW,
                0x41 if focus == self.list => ID_SELECT,
                0x43 if focus == self.list => ID_COPY,
                0x58 if focus == self.list => ID_CUT,
                0x56 if focus == self.list => ID_PASTE,
                _ => return false,
            };
            self.command(id);
            return true;
        }
        let id = match key {
            0x74 => ID_REFRESH,
            0x71 if focus == self.list => ID_RENAME,
            0x2e if focus == self.list => ID_DELETE,
            0x08 if focus == self.list => ID_UP,
            _ => return false,
        };
        self.command(id);
        true
    }
}
unsafe extern "system" fn wndproc(h: H, m: u32, w: WP, l: LP) -> LRESULT {
    if let Some(result) = frame::message(h, m, w, l) {
        return result;
    }
    if m == 0x8008 {
        if change_notify::consume(w, l) {
            PostMessageW(h, 0x8009, 0, 0);
        }
        return 0;
    }
    if m == WM_NOTIFY && l != 0 && (*(l as *const NMHDR)).code as i32 == -177 {
        list_data::display(l);
        return 0;
    }
    if m == WM_NOTIFY && l != 0 {
        let hdr = &*(l as *const NMHDR);
        #[link(name = "user32")]
        extern "system" {
            fn GetDlgItem(hwnd: H, id: i32) -> H;
        }
        if hdr.code as i32 == -12 && hdr.hwndFrom == GetDlgItem(h, ID_SIDE as i32) {
            if let Some(result) = theme::tree_draw(l) {
                return result;
            }
        }
    }
    if m == 0x002b && ui::draw(l) {
        return 1;
    }
    if desktop::is_window(h) {
        match m {
            0x007e => {
                SetWindowPos(
                    h,
                    0,
                    GetSystemMetrics(76),
                    GetSystemMetrics(77),
                    GetSystemMetrics(78),
                    GetSystemMetrics(79),
                    0x14,
                );
                PostMessageW(h, 0x8020, 0, 0);
                return 0;
            }
            0x001a | 0x0015 | 0x031a => {
                if theme::refresh() {
                    taskbar::invalidate();
                }
            }
            0x000f => {
                desktop::paint(h);
                return 0;
            }
            0x0014 | 0x0318 => {
                if w != 0 {
                    desktop::draw(h, w as H);
                }
                return 1;
            }
            _ => (),
        }
    } else {
        match m {
            0x0014 if w != 0 => return theme::erase(w as H, h) as LRESULT,
            0x0133 | 0x0138 | 0x0135 if w != 0 => {
                return theme::control_color(w as H, m == 0x0133);
            }
            0x001A | 0x0015 | 0x031A => {
                if theme::refresh() {
                    let p = GetWindowLongPtrW(h, -21) as *mut RefCell<App>;
                    if !p.is_null() {
                        if let Ok(a) = (*p).try_borrow() {
                            a.apply_theme();
                        }
                    }
                }
                taskbar::invalidate();
            }
            _ => (),
        }
    }
    if let Some(r) = shell::menu_message(m, w, l) {
        return r;
    }
    if m == 0x0002 {
        let p = GetWindowLongPtrW(h, -21) as *mut RefCell<App>;
        if !p.is_null() {
            if let Ok(mut a) = (*p).try_borrow_mut() {
                a.persist_session();
                a.drag.take();
                a.preview_handler.take();
                let list = a.list;
                if let Some(t) = a.thumbnails.as_mut() {
                    t.reset(list);
                }
            }
        }
        PostQuitMessage(0);
        return 0;
    }
    let p = GetWindowLongPtrW(h, -21) as *mut RefCell<App>;
    if !p.is_null() {
        if let Ok(mut a) = (*p).try_borrow_mut() {
            match m {
                0x0005 => {
                    a.layout();
                    return 0;
                }
                0x8020 => {
                    a.layout();
                    return 0;
                }
                WM_COMMAND => {
                    let id = w & 0xffff;
                    let notification = (w >> 16) & 0xffff;
                    if id == ID_ADDRESS && notification == 0x200 && a.address_editing {
                        a.end_address_edit();
                    } else if id == ID_ADDRESS_MODE && notification == 0 {
                        a.edit_address();
                    } else if (CRUMB_FIRST..CRUMB_FIRST + 99).contains(&id) && notification == 0 {
                        if let Some((_, loc, _)) = a.crumbs.get(id - CRUMB_FIRST) {
                            let loc = loc.clone();
                            a.go(loc);
                        }
                    } else if id != ID_SIDE && notification == 0 {
                        a.command(id);
                    }
                    return 0;
                }
                WM_NOTIFY => {
                    if let Some(r) = a.notify(l) {
                        return r;
                    }
                }
                WM_TIMER if w == 1 => {
                    a.tick();
                    return 0;
                }
                WM_APP_RENAME => {
                    a.finish_rename();
                    return 0;
                }
                0x8002 => {
                    a.reload();
                    return 0;
                }
                0x8003 => {
                    let list = a.list;
                    if let Some(t) = a.thumbnails.as_mut() {
                        t.poll(list);
                    }
                    return 0;
                }
                0x8004 => {
                    a.finish_directory(w);
                    return 0;
                }
                0x8005 => {
                    if w == a.dir_generation {
                        a.reload();
                    }
                    return 0;
                }
                0x8006 => {
                    let loc = a.loc();
                    if let Some(tree) = a.tree.as_mut() {
                        if tree.poll() {
                            tree.sync(&loc);
                        }
                    }
                    return 0;
                }
                0x8007 => {
                    a.tick();
                    return 0;
                }
                0x8009 => {
                    if let Some(dirty) = &a.dir_dirty {
                        dirty.store(true, Ordering::Relaxed);
                    }
                    return 0;
                }
                0x800a => {
                    a.finish_watch();
                    return 0;
                }
                0x02e0 => {
                    if l != 0 {
                        let r = &*(l as *const RECT);
                        SetWindowPos(
                            h,
                            0,
                            r.left,
                            r.top,
                            r.right - r.left,
                            r.bottom - r.top,
                            0x14,
                        );
                    }
                    a.layout();
                    return 0;
                }
                _ => (),
            }
        }
    }
    DefWindowProcW(h, m, w, l)
}
fn main() {
    unsafe {
        theme::refresh();
        let _com = transfer::OleInitialize(null_mut());
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        let shell_host = args.first().is_some_and(|s| s == "--shell-host");
        let desktop_mode = shell_host || args.first().is_some_and(|s| s == "--desktop");
        frame::enable(!desktop_mode);
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: 0x1 | 0x2 | 0x4 | 0x20 | 0x4000,
        });
        let inst = GetModuleHandleW(null());
        let cls = wide("RustExplorerMain");
        let wc = WNDCLASSW {
            style: 3,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: inst,
            hIcon: LoadIconW(0, 32512usize as *const u16),
            hCursor: LoadCursorW(0, 32512usize as *const u16),
            hbrBackground: 6,
            lpszMenuName: null(),
            lpszClassName: cls.as_ptr(),
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let h = CreateWindowExW(
            0,
            cls.as_ptr(),
            wide("Rust Explorer").as_ptr(),
            if desktop_mode {
                0x80000000 | 0x02000000
            } else {
                0x00cf0000 | 0x02000000
            },
            if desktop_mode {
                GetSystemMetrics(76)
            } else {
                -2147483648i32
            },
            if desktop_mode {
                GetSystemMetrics(77)
            } else {
                -2147483648i32
            },
            if desktop_mode {
                GetSystemMetrics(78)
            } else {
                1100
            },
            if desktop_mode {
                GetSystemMetrics(79)
            } else {
                730
            },
            0,
            0,
            inst,
            null_mut(),
        );
        if h == 0 {
            return;
        }
        if !desktop_mode {
            SetWindowPos(h, 0, 0, 0, 0, 0, 0x37);
        }
        ui::init(h);
        let app = Box::new(RefCell::new(App::new(h)));
        let p = Box::into_raw(app);
        SetWindowLongPtrW(h, -21, p as LP);
        (*p).borrow_mut().shell_host = shell_host;
        if !desktop_mode && args.is_empty() {
            (*p).borrow_mut().restore_tabs();
        }
        (*p).borrow_mut().init(desktop_mode);
        if desktop_mode {
            (*p).borrow_mut().desktop_setup();
            if shell_host {
                if !taskbar::create(h) {
                    MessageBoxW(
                        h,
                        wide("The taskbar could not be created.").as_ptr(),
                        wide("Rust Explorer").as_ptr(),
                        0x10,
                    );
                    PostMessageW(h, 0x10, 0, 0);
                }
                (*p).borrow().layout();
            }
        } else if args.first().is_some_and(|s| s == "--shell") {
            if let Some(name) = args.get(1) {
                (*p).borrow_mut()
                    .go(Location::Shell(name.to_string_lossy().into_owned()));
            }
        } else if let Some(arg) = args.first() {
            let path = PathBuf::from(arg);
            if path.is_dir() {
                (*p).borrow_mut().go(Location::Dir(path));
            }
        }
        if !desktop_mode {
            (*p).borrow().apply_theme();
        }
        ShowWindow(h, 1);
        if shell_host && taskbar::owns_desktop() {
            SetWindowPos(h, 1, 0, 0, 0, 0, 0x13);
        }
        UpdateWindow(h);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            if matches!(msg.message, 0x100 | 0x104) {
                if shell_host && taskbar::handle_key(&msg) {
                    continue;
                }
                if let Ok(mut a) = (*p).try_borrow_mut() {
                    if a.key(msg.wParam as u32, msg.message == 0x104) {
                        continue;
                    }
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        SetWindowLongPtrW(h, -21, 0);
        let mut app = Box::from_raw(p);
        let a = app.get_mut();
        a.cancel_search();
        a.cancel_directory();
        DeleteObject(a.font);
        ui::shutdown();
        theme::shutdown();
        if desktop_mode {
            if shell_host {
                taskbar::shutdown();
            }
            desktop::shutdown();
            desktop::set_window(0);
        }
        transfer::shutdown();
        transfer::OleUninitialize();
    }
}
