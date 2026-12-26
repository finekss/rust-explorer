use crate::win::*;
use std::{
    cell::Cell,
    ffi::c_void,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};

pub fn path_w(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(Some(0)).collect()
}
fn multi(paths: &[PathBuf]) -> Vec<u16> {
    let mut b = Vec::new();
    for p in paths {
        b.extend(path_w(p));
    }
    b.push(0);
    b
}
pub fn operation(
    owner: H,
    kind: u32,
    paths: &[PathBuf],
    dest: Option<&Path>,
    permanent: bool,
) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    unsafe {
        const CLSID: GUID = GUID {
            a: 0x3ad05575,
            b: 0x8857,
            c: 0x4850,
            d: [0x92, 0x77, 0x11, 0xb8, 0x5b, 0xdb, 0x8e, 0x09],
        };
        const IID: GUID = GUID {
            a: 0x947aab5f,
            b: 0x0a5c,
            c: 0x4c13,
            d: [0xb4, 0xd6, 0x4b, 0xf7, 0x83, 0x6f, 0xc9, 0xf8],
        };
        const ITEM: GUID = GUID {
            a: 0x43826d1e,
            b: 0xe718,
            c: 0x42ee,
            d: [0xbc, 0x55, 0xa1, 0xe2, 0x61, 0xc3, 0x7b, 0xfe],
        };
        let mut op = 0;
        let hr = CoCreateInstance(&CLSID, null_mut(), 1, &IID, &mut op);
        if hr < 0 {
            return Err(format!("IFileOperation: {hr:#x}"));
        }
        let result = (|| -> Result<(), String> {
            let flags: unsafe extern "system" fn(H, u32) -> i32 = std::mem::transmute(slot(op, 5));
            let owner_fn: unsafe extern "system" fn(H, H) -> i32 = std::mem::transmute(slot(op, 9));
            owner_fn(op, owner);
            let operation_flags = if permanent {
                0x4000
            } else {
                0x20000000 | if kind == 3 { 0x00080000 } else { 0 }
            };
            let hr = flags(op, operation_flags);
            if hr < 0 {
                return Err(format!("SetOperationFlags: {hr:#x}"));
            }
            let create = |p: &Path| -> Result<H, String> {
                let mut item = 0;
                let hr = SHCreateItemFromParsingName(path_w(p).as_ptr(), 0, &ITEM, &mut item);
                if hr < 0 {
                    Err(format!("Shell item: {hr:#x}"))
                } else {
                    Ok(item)
                }
            };
            let target = if matches!(kind, 1 | 2) {
                Some(create(dest.ok_or("No destination folder specified")?)?)
            } else {
                None
            };
            let mut outcome = Ok(());
            for path in paths {
                let item = match create(path) {
                    Ok(v) => v,
                    Err(e) => {
                        outcome = Err(e);
                        break;
                    }
                };
                let hr = match kind {
                    1 | 2 => {
                        let f: unsafe extern "system" fn(H, H, H, *const u16, H) -> i32 =
                            std::mem::transmute(slot(op, if kind == 1 { 14 } else { 16 }));
                        f(op, item, target.unwrap_or(0), null(), 0)
                    }
                    3 => {
                        let f: unsafe extern "system" fn(H, H, H) -> i32 =
                            std::mem::transmute(slot(op, 18));
                        f(op, item, 0)
                    }
                    4 => {
                        let name = dest
                            .and_then(Path::file_name)
                            .unwrap_or_default()
                            .to_string_lossy();
                        let f: unsafe extern "system" fn(H, H, *const u16, H) -> i32 =
                            std::mem::transmute(slot(op, 12));
                        f(op, item, wide(&name).as_ptr(), 0)
                    }
                    _ => -1,
                };
                release(item);
                if hr < 0 {
                    outcome = Err(format!("IFileOperation: {hr:#x}"));
                    break;
                }
            }
            if let Some(t) = target {
                release(t);
            }
            outcome?;
            let perform: unsafe extern "system" fn(H) -> i32 = std::mem::transmute(slot(op, 21));
            let aborted: unsafe extern "system" fn(H, *mut i32) -> i32 =
                std::mem::transmute(slot(op, 22));
            let hr = perform(op);
            let mut cancelled = 0;
            aborted(op, &mut cancelled);
            if hr < 0 {
                Err(format!("Windows operation failed {hr:#x}"))
            } else if cancelled != 0 {
                Err("Operation cancelled.".into())
            } else {
                Ok(())
            }
        })();
        release(op);
        result
    }
}
#[link(name = "shell32")]
extern "system" {
    fn SHCreateItemFromParsingName(name: *const u16, bc: H, iid: *const GUID, out: *mut H) -> i32;
    fn SHObjectProperties(owner: H, kind: u32, name: *const u16, page: *const u16) -> i32;
    fn ShellExecuteExW(info: *mut ExecuteInfo) -> i32;
}
#[repr(C)]
struct ExecuteInfo {
    size: u32,
    mask: u32,
    owner: H,
    verb: *const u16,
    file: *const u16,
    parameters: *const u16,
    directory: *const u16,
    show: i32,
    instance: H,
    idlist: H,
    class: *const u16,
    class_key: H,
    hotkey: u32,
    icon: H,
    process: H,
}
pub fn verb(owner: H, path: &Path, verb: &str) -> bool {
    unsafe {
        let mut id = 0;
        if SHParseDisplayName(path_w(path).as_ptr(), 0, &mut id, 0, null_mut()) < 0 {
            return false;
        }
        let v = wide(verb);
        let mut info: ExecuteInfo = std::mem::zeroed();
        info.size = std::mem::size_of::<ExecuteInfo>() as u32;
        info.mask = 0x10c;
        info.owner = owner;
        info.verb = v.as_ptr();
        info.idlist = id;
        info.show = 1;
        let ok = ShellExecuteExW(&mut info) != 0;
        CoTaskMemFree(id as *mut c_void);
        ok
    }
}
pub fn open(owner: H, p: &Path) {
    if verb(owner, p, "open") {
        return;
    }
    unsafe {
        ShellExecuteW(
            owner,
            wide("open").as_ptr(),
            path_w(p).as_ptr(),
            null(),
            null(),
            1,
        );
    }
}
pub fn properties(owner: H, p: &Path) {
    if verb(owner, p, "properties") {
        return;
    }
    unsafe {
        if p.exists() {
            SHObjectProperties(owner, 2, path_w(p).as_ptr(), null());
        }
    }
}
pub unsafe fn new_folder(owner: H, dest: &Path, name: &str) -> Result<(), String> {
    const CLASS: GUID = GUID {
        a: 0x3ad05575,
        b: 0x8857,
        c: 0x4850,
        d: [0x92, 0x77, 0x11, 0xb8, 0x5b, 0xdb, 0x8e, 0x09],
    };
    const IID: GUID = GUID {
        a: 0x947aab5f,
        b: 0x0a5c,
        c: 0x4c13,
        d: [0xb4, 0xd6, 0x4b, 0xf7, 0x83, 0x6f, 0xc9, 0xf8],
    };
    const ITEM: GUID = GUID {
        a: 0x43826d1e,
        b: 0xe718,
        c: 0x42ee,
        d: [0xbc, 0x55, 0xa1, 0xe2, 0x61, 0xc3, 0x7b, 0xfe],
    };
    let mut op = 0;
    let hr = CoCreateInstance(&CLASS, null_mut(), 1, &IID, &mut op);
    if hr < 0 {
        return Err(format!("IFileOperation: {hr:#x}"));
    }
    let mut folder = 0;
    let hr = SHCreateItemFromParsingName(path_w(dest).as_ptr(), 0, &ITEM, &mut folder);
    if hr < 0 {
        release(op);
        return Err(format!("Destination folder: {hr:#x}"));
    }
    let owner_fn: unsafe extern "system" fn(H, H) -> i32 = std::mem::transmute(slot(op, 9));
    owner_fn(op, owner);
    let flags: unsafe extern "system" fn(H, u32) -> i32 = std::mem::transmute(slot(op, 5));
    flags(op, 0x20000000);
    let new: unsafe extern "system" fn(H, H, u32, *const u16, *const u16, H) -> i32 =
        std::mem::transmute(slot(op, 20));
    let mut hr = new(op, folder, 0x10, wide(name).as_ptr(), null(), 0);
    if hr >= 0 {
        let perform: unsafe extern "system" fn(H) -> i32 = std::mem::transmute(slot(op, 21));
        hr = perform(op);
    }
    release(folder);
    release(op);
    if hr < 0 {
        Err(format!("Folder creation: {hr:#x}"))
    } else {
        Ok(())
    }
}

unsafe fn alloc_bytes(data: &[u8]) -> H {
    let h = GlobalAlloc(0x0002, data.len());
    if h == 0 {
        return 0;
    }
    let p = GlobalLock(h);
    if p.is_null() {
        GlobalFree(h);
        return 0;
    }
    std::ptr::copy_nonoverlapping(data.as_ptr(), p as *mut u8, data.len());
    GlobalUnlock(h);
    h
}
pub fn can_paste() -> bool {
    unsafe {
        IsClipboardFormatAvailable(15) != 0
            || IsClipboardFormatAvailable(RegisterClipboardFormatW(
                wide("Shell IDList Array").as_ptr(),
            )) != 0
    }
}
pub fn clipboard_text(owner: H, text: &str) {
    let bytes: Vec<u8> = wide(text).into_iter().flat_map(u16::to_le_bytes).collect();
    unsafe {
        let h = alloc_bytes(&bytes);
        if h == 0 {
            return;
        }
        if OpenClipboard(owner) == 0 {
            GlobalFree(h);
            return;
        }
        EmptyClipboard();
        if SetClipboardData(13, h) == 0 {
            GlobalFree(h);
        }
        CloseClipboard();
    }
}
pub fn clipboard_set(owner: H, paths: &[PathBuf], cut: bool) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let drop = DROPFILES {
        pFiles: std::mem::size_of::<DROPFILES>() as u32,
        pt: POINT::default(),
        fNC: 0,
        fWide: 1,
    };
    let mut bytes = unsafe {
        std::slice::from_raw_parts(
            &drop as *const _ as *const u8,
            std::mem::size_of::<DROPFILES>(),
        )
        .to_vec()
    };
    for x in multi(paths) {
        bytes.extend(x.to_le_bytes());
    }
    unsafe {
        let h = alloc_bytes(&bytes);
        if h == 0 {
            return Err("Cannot allocate clipboard data.".into());
        }
        if OpenClipboard(owner) == 0 {
            GlobalFree(h);
            return Err("Clipboard is busy.".into());
        }
        EmptyClipboard();
        if SetClipboardData(15, h) == 0 {
            GlobalFree(h);
            CloseClipboard();
            return Err("Cannot set clipboard files.".into());
        }
        let fmt = RegisterClipboardFormatW(wide("Preferred DropEffect").as_ptr());
        let effect = if cut { 2u32 } else { 1u32 };
        let e = alloc_bytes(&effect.to_le_bytes());
        if e != 0 && SetClipboardData(fmt, e) == 0 {
            GlobalFree(e);
        }
        CloseClipboard();
    }
    Ok(())
}
const IID_FOLDER: GUID = GUID {
    a: 0x000214e6,
    b: 0,
    c: 0,
    d: [0xc0, 0, 0, 0, 0, 0, 0, 0x46],
};
const IID_MENU: GUID = GUID {
    a: 0x000214e4,
    b: 0,
    c: 0,
    d: [0xc0, 0, 0, 0, 0, 0, 0, 0x46],
};
const IID_MENU3: GUID = GUID {
    a: 0xbcfce0a0,
    b: 0xec17,
    c: 0x11d0,
    d: [0x8d, 0x10, 0, 0xa0, 0xc9, 0x0f, 0x27, 0x19],
};
thread_local! { static ACTIVE_MENU:Cell<H>=const {Cell::new(0)}; }
pub(crate) unsafe fn slot(p: H, n: usize) -> usize {
    *((*(p as *const *const usize)).add(n))
}
pub(crate) unsafe fn release(p: H) {
    if p != 0 {
        let f: unsafe extern "system" fn(H) -> u32 = std::mem::transmute(slot(p, 2));
        f(p);
    }
}
pub unsafe fn menu_message(m: u32, w: WP, l: LP) -> Option<LRESULT> {
    let p = ACTIVE_MENU.with(Cell::get);
    if p == 0 || !matches!(m, 0x117 | 0x2b | 0x2c | 0x120) {
        return None;
    }
    let f: unsafe extern "system" fn(H, u32, WP, LP, *mut LRESULT) -> i32 =
        std::mem::transmute(slot(p, 7));
    let mut result = 0;
    if f(p, m, w, l, &mut result) >= 0 {
        Some(result)
    } else {
        None
    }
}
unsafe fn show_menu(owner: H, menu: H, pt: POINT) -> bool {
    let qi: unsafe extern "system" fn(H, *const GUID, *mut H) -> i32 =
        std::mem::transmute(slot(menu, 0));
    let mut menu3 = 0;
    qi(menu, &IID_MENU3, &mut menu3);
    let popup = CreatePopupMenu();
    let query: unsafe extern "system" fn(H, H, u32, u32, u32, u32) -> i32 =
        std::mem::transmute(slot(menu, 3));
    let flags = 4 | 0x10 | if GetKeyState(0x10) < 0 { 0x100 } else { 0 };
    let mut ok = false;
    if popup != 0 && query(menu, popup, 0, 1, 0x7fff, flags) >= 0 {
        ACTIVE_MENU.with(|c| c.set(menu3));
        let id = TrackPopupMenu(popup, 0x100 | 2, pt.x, pt.y, 0, owner, null());
        ACTIVE_MENU.with(|c| c.set(0));
        if id > 0 {
            let info = CMINVOKECOMMANDINFO {
                cbSize: std::mem::size_of::<CMINVOKECOMMANDINFO>() as u32,
                fMask: 0,
                hwnd: owner,
                lpVerb: (id as usize - 1) as *const u8,
                lpParameters: null(),
                lpDirectory: null(),
                nShow: 1,
                dwHotKey: 0,
                hIcon: 0,
            };
            let invoke: unsafe extern "system" fn(H, *const CMINVOKECOMMANDINFO) -> i32 =
                std::mem::transmute(slot(menu, 4));
            invoke(menu, &info);
        }
        ok = true;
    }
    if popup != 0 {
        DestroyMenu(popup);
    }
    release(menu3);
    ok
}
pub fn background_menu(owner: H, parsing: Option<&[u16]>, pt: POINT) -> bool {
    #[link(name = "shell32")]
    extern "system" {
        fn SHGetDesktopFolder(folder: *mut H) -> i32;
    }
    unsafe {
        let mut desktop = 0;
        if SHGetDesktopFolder(&mut desktop) < 0 {
            return false;
        }
        let mut folder = desktop;
        if let Some(name) = parsing {
            let mut id = 0;
            if SHParseDisplayName(name.as_ptr(), 0, &mut id, 0, null_mut()) < 0 {
                release(desktop);
                return false;
            }
            let bind: unsafe extern "system" fn(H, H, H, *const GUID, *mut H) -> i32 =
                std::mem::transmute(slot(desktop, 5));
            let hr = bind(desktop, id, 0, &IID_FOLDER, &mut folder);
            CoTaskMemFree(id as *mut c_void);
            release(desktop);
            if hr < 0 {
                return false;
            }
        }
        let create: unsafe extern "system" fn(H, H, *const GUID, *mut H) -> i32 =
            std::mem::transmute(slot(folder, 8));
        let mut menu = 0;
        let hr = create(folder, owner, &IID_MENU, &mut menu);
        let ok = hr >= 0 && menu != 0 && show_menu(owner, menu, pt);
        release(menu);
        release(folder);
        ok
    }
}
pub fn context_menu(owner: H, paths: &[PathBuf], pt: POINT) -> bool {
    unsafe {
        if paths.is_empty() {
            return false;
        }
        let mut pidls = Vec::new();
        for p in paths {
            let mut id = 0;
            if SHParseDisplayName(path_w(p).as_ptr(), 0, &mut id, 0, null_mut()) < 0 {
                for v in pidls {
                    CoTaskMemFree(v as *mut c_void);
                }
                return false;
            }
            pidls.push(id);
        }
        if pidls.len() > 1 && !same_parent(&pidls) {
            for id in pidls {
                CoTaskMemFree(id as *mut c_void);
            }
            return false;
        }
        let mut folder = 0;
        let mut child = 0;
        let hr = SHBindToParent(pidls[0], &IID_FOLDER, &mut folder, &mut child);
        let mut ok = false;
        if hr >= 0 {
            let children: Vec<H> = pidls.iter().map(|&id| ILFindLastID(id)).collect();
            let get: unsafe extern "system" fn(
                H,
                H,
                u32,
                *const H,
                *const GUID,
                *mut u32,
                *mut H,
            ) -> i32 = std::mem::transmute(slot(folder, 10));
            let mut menu = 0;
            if get(
                folder,
                owner,
                children.len() as u32,
                children.as_ptr(),
                &IID_MENU,
                null_mut(),
                &mut menu,
            ) >= 0
            {
                ok = show_menu(owner, menu, pt);
                release(menu);
            }
            release(folder);
        }
        for id in pidls {
            CoTaskMemFree(id as *mut c_void);
        }
        ok
    }
}

unsafe fn same_parent(ids: &[H]) -> bool {
    #[link(name = "shell32")]
    extern "system" {
        fn ILClone(id: H) -> H;
        fn ILRemoveLastID(id: H) -> i32;
        fn ILIsEqual(a: H, b: H) -> i32;
    }
    let mut parent = 0;
    let mut equal = true;
    for &id in ids {
        let current = ILClone(id);
        if current == 0 || ILRemoveLastID(current) == 0 {
            if current != 0 {
                CoTaskMemFree(current as *mut c_void);
            }
            equal = false;
            break;
        }
        if parent == 0 {
            parent = current;
        } else {
            equal = ILIsEqual(parent, current) != 0;
            CoTaskMemFree(current as *mut c_void);
            if !equal {
                break;
            }
        }
    }
    if parent != 0 {
        CoTaskMemFree(parent as *mut c_void);
    }
    equal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Exercises Windows file operations on temporary files"]
    fn file_operations_on_temporary_files() {
        let dir = std::env::temp_dir().join(format!(
            "rust-explorer-operation-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let destination = dir.join("destination");
        std::fs::create_dir(&dir).unwrap();
        std::fs::create_dir(&destination).unwrap();
        let source = dir.join("source.txt");
        let copy = destination.join("source.txt");
        let renamed = destination.join("renamed.txt");
        std::fs::write(&source, "sample").unwrap();
        let result = unsafe {
            let hr = crate::transfer::OleInitialize(null_mut());
            assert!(hr >= 0);
            let result = operation(
                0,
                2,
                std::slice::from_ref(&source),
                Some(&destination),
                false,
            )
            .and_then(|_| operation(0, 4, std::slice::from_ref(&copy), Some(&renamed), false));
            crate::transfer::OleUninitialize();
            result
        };
        let copied = std::fs::read(&renamed).ok();
        let _ = std::fs::remove_file(&source);
        let _ = std::fs::remove_file(&copy);
        let _ = std::fs::remove_file(&renamed);
        let _ = std::fs::remove_dir(&destination);
        let _ = std::fs::remove_dir(&dir);
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(copied.as_deref(), Some(b"sample".as_slice()));
    }
}
