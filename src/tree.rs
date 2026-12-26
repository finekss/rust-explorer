use crate::{model::Location, shell, win::*};
use std::{
    collections::HashMap,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
};

#[repr(C)]
struct TreeItem {
    mask: u32,
    item: H,
    state: u32,
    state_mask: u32,
    text: *mut u16,
    text_max: i32,
    image: i32,
    selected_image: i32,
    children: i32,
    param: LP,
}
#[repr(C)]
struct TreeItemEx {
    base: TreeItem,
    integral: i32,
    state_ex: u32,
    hwnd: H,
    expanded_image: i32,
    reserved: i32,
}
#[repr(C)]
struct Insert {
    parent: H,
    after: H,
    item: TreeItemEx,
}
#[derive(Clone)]
struct Node {
    location: Location,
    loaded: bool,
    pending: bool,
}
type Children = Vec<(String, Location, i32)>;
type ResultMessage = (usize, H, Children);
pub struct Tree {
    hwnd: H,
    owner: H,
    nodes: HashMap<H, Node>,
    home: H,
    pc: H,
    roots: Vec<H>,
    folder_icon: i32,
    generation: usize,
    tx: Sender<ResultMessage>,
    rx: Receiver<ResultMessage>,
}
impl Tree {
    pub unsafe fn new(hwnd: H, owner: H) -> Self {
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        SendMessageW(hwnd, 0x111b, ((28 * dpi + 48) / 96) as WP, 0);
        let mut info: SHFILEINFOW = std::mem::zeroed();
        let size = std::mem::size_of_val(&info) as u32;
        let images = SHGetFileInfoW(
            wide("folder").as_ptr(),
            0x10,
            &mut info,
            size,
            0x4000 | 1 | 0x10,
        );
        if images != 0 {
            SendMessageW(hwnd, 0x1109, 0, images);
        }
        let (tx, rx) = mpsc::channel();
        Self {
            hwnd,
            owner,
            nodes: HashMap::new(),
            home: 0,
            pc: 0,
            roots: vec![],
            folder_icon: info.iIcon,
            generation: 0,
            tx,
            rx,
        }
    }
    unsafe fn icon(&self, p: &Path) -> i32 {
        let mut info: SHFILEINFOW = std::mem::zeroed();
        if SHGetFileInfoW(
            shell::path_w(p).as_ptr(),
            0,
            &mut info,
            std::mem::size_of_val(&info) as u32,
            0x4000 | 1,
        ) == 0
        {
            self.folder_icon
        } else {
            info.iIcon
        }
    }
    unsafe fn add(&mut self, parent: H, label: &str, loc: Location, icon: i32, expand: bool) -> H {
        let mut name = wide(label);
        let mut insert: Insert = std::mem::zeroed();
        insert.parent = parent;
        insert.after = -0xfffe;
        insert.item.base.mask = 1 | 2 | 0x20 | 0x40;
        insert.item.base.text = name.as_mut_ptr();
        insert.item.base.image = icon;
        insert.item.base.selected_image = icon;
        insert.item.base.children = if expand { 1 } else { 0 };
        let id = SendMessageW(self.hwnd, 0x1132, 0, &mut insert as *mut _ as LP);
        if id != 0 {
            self.nodes.insert(
                id,
                Node {
                    location: loc,
                    loaded: !expand,
                    pending: false,
                },
            );
        }
        id
    }
    pub unsafe fn rebuild(
        &mut self,
        known: &[(String, PathBuf)],
        pins: &[PathBuf],
        drives: &[PathBuf],
    ) {
        SendMessageW(self.hwnd, 0x0b, 0, 0);
        SendMessageW(self.hwnd, 0x1101, 0, -0x10000);
        self.generation = self.generation.wrapping_add(1);
        self.nodes.clear();
        self.roots.clear();
        let home_icon = crate::namespace::icon_index("::{679F85CB-0220-4080-B29B-5540CC05AAB6}")
            .unwrap_or(self.folder_icon);
        self.home = self.add(-0x10000, "Home", Location::Home, home_icon, false);
        self.roots.push(self.home);
        if let Some(path) = std::env::var_os("OneDriveConsumer")
            .or_else(|| std::env::var_os("OneDrive"))
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
        {
            let icon = self.icon(&path);
            let label = if std::env::var_os("OneDriveConsumer").is_some() {
                "OneDrive - Personal".to_string()
            } else {
                path.file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .into_owned()
            };
            let id = self.add(-0x10000, &label, Location::Dir(path), icon, true);
            self.roots.push(id);
        }
        // Quick access entries are top-level items in the navigation pane.
        for name in [
            "Downloads",
            "Pictures",
            "Documents",
            "Desktop",
            "Music",
            "Videos",
        ] {
            if let Some((_, p)) = known.iter().find(|(n, _)| n == name) {
                let icon = self.icon(p);
                let loc = if name == "Desktop" {
                    Location::Desktop
                } else {
                    Location::Dir(p.clone())
                };
                let id = self.add(-0x10000, name, loc, icon, true);
                self.roots.push(id);
            }
        }
        for p in pins {
            let icon = self.icon(p);
            let label = p.file_name().unwrap_or(p.as_os_str()).to_string_lossy();
            let id = self.add(-0x10000, &label, Location::Dir(p.clone()), icon, true);
            self.roots.push(id);
        }
        self.pc = self.add(
            -0x10000,
            "This PC",
            Location::ThisPc,
            crate::namespace::icon_index(crate::namespace::THIS_PC).unwrap_or(self.folder_icon),
            true,
        );
        self.roots.push(self.pc);
        if let Some(node) = self.nodes.get_mut(&self.pc) {
            node.loaded = true;
        }
        for p in drives {
            let icon = self.icon(p);
            self.add(
                self.pc,
                &p.to_string_lossy(),
                Location::Dir(p.clone()),
                icon,
                true,
            );
        }
        for (label, id) in [
            ("Recycle Bin", "::{645FF040-5081-101B-9F08-00AA002F954E}"),
            ("Network", "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}"),
            ("Libraries", "::{031E4825-7B94-4DC3-B131-E946B44C8DD5}"),
        ] {
            self.add(
                self.pc,
                label,
                Location::Shell(id.into()),
                crate::namespace::icon_index(id).unwrap_or(self.folder_icon),
                true,
            );
        }
        SendMessageW(self.hwnd, 0x0b, 1, 0);
    }
    pub fn location(&self, id: H) -> Option<Location> {
        self.nodes.get(&id).map(|n| n.location.clone())
    }
    pub unsafe fn load(&mut self, id: H) {
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        if node.loaded {
            return;
        }
        node.loaded = true;
        node.pending = true;
        let loc = node.location.clone();
        let tx = self.tx.clone();
        let owner = self.owner;
        let generation = self.generation;
        let icon = self.folder_icon;
        std::thread::spawn(move || {
            let mut children = Vec::new();
            match loc {
                Location::Desktop | Location::Shell(_) => unsafe {
                    let hr = crate::transfer::OleInitialize(std::ptr::null_mut());
                    if hr >= 0 {
                        let parsing = if let Location::Shell(ref p) = loc {
                            Some(p.as_str())
                        } else {
                            None
                        };
                        for item in crate::namespace::enumerate(owner, parsing, false)
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|i| i.dir)
                        {
                            if let Some(idname) = item.shell_id {
                                let loc = if item.path.is_dir() {
                                    Location::Dir(item.path)
                                } else {
                                    crate::namespace::location(&idname)
                                };
                                children.push((item.name, loc, item.icon.unwrap_or(icon)));
                            }
                        }
                        crate::transfer::OleUninitialize();
                    }
                },
                Location::Dir(p) => {
                    if let Ok(entries) = std::fs::read_dir(p) {
                        for e in entries.flatten() {
                            if let Ok(m) = e.metadata() {
                                if m.is_dir() && m.file_attributes() & 6 == 0 {
                                    children.push((
                                        e.file_name().to_string_lossy().into_owned(),
                                        Location::Dir(e.path()),
                                        icon,
                                    ));
                                }
                            }
                        }
                    }
                }
                _ => (),
            }
            children.sort_by(|a, b| crate::model::natural(&a.0, &b.0));
            if tx.send((generation, id, children)).is_ok() {
                unsafe {
                    PostMessageW(owner, 0x8006, 0, 0);
                }
            }
        });
    }
    pub unsafe fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok((generation, id, children)) = self.rx.try_recv() {
            if generation != self.generation || !self.nodes.contains_key(&id) {
                continue;
            }
            if let Some(node) = self.nodes.get_mut(&id) {
                node.pending = false;
            }
            if children.is_empty() {
                self.no_children(id);
            } else {
                for (name, loc, icon) in children {
                    self.add(id, &name, loc, icon, true);
                }
                SendMessageW(self.hwnd, 0x1102, 2, id);
            }
            changed = true;
        }
        changed
    }
    unsafe fn no_children(&self, id: H) {
        let mut item: TreeItem = std::mem::zeroed();
        item.mask = 0x40;
        item.item = id;
        item.children = 0;
        SendMessageW(self.hwnd, 0x113f, 0, &mut item as *mut _ as LP);
    }
    pub unsafe fn sync(&mut self, loc: &Location) {
        if matches!(loc, Location::Desktop | Location::Shell(_)) {
            if let Some(id) = self
                .nodes
                .iter()
                .find_map(|(&id, n)| (&n.location == loc).then_some(id))
            {
                SendMessageW(self.hwnd, 0x110b, 9, id);
            }
            return;
        }
        let root = match loc {
            Location::Home => Some(self.home),
            Location::ThisPc => Some(self.pc),
            _ => None,
        };
        if let Some(id) = root {
            SendMessageW(self.hwnd, 0x110b, 9, id);
            return;
        }
        // Keep the navigation pane collapsed unless the user expands a node.
        let id = self
            .nodes
            .iter()
            .find_map(|(&id, n)| (&n.location == loc).then_some(id))
            .unwrap_or(0);
        SendMessageW(self.hwnd, 0x110b, 9, id);
    }
}
pub unsafe fn expanding_item(l: LP) -> H {
    // NMTREEVIEWW begins with NMHDR, action, old item and new item.
    #[repr(C)]
    struct Notify {
        hdr: NMHDR,
        action: u32,
        old: TreeItem,
        new: TreeItem,
        pt: POINT,
    }
    (*(l as *const Notify)).new.item
}
