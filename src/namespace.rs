use crate::{
    model::Item,
    shell::{release, slot},
    win::*,
};
use std::{
    ffi::c_void,
    path::PathBuf,
    ptr::null_mut,
    sync::atomic::{AtomicBool, Ordering},
};

#[link(name = "shell32")]
extern "system" {
    fn SHGetDesktopFolder(folder: *mut H) -> i32;
    fn SHGetNameFromIDList(id: H, kind: u32, name: *mut *mut u16) -> i32;
    fn ILCombine(parent: H, child: H) -> H;
    fn ILRemoveLastID(id: H) -> i32;
    fn ILClone(id: H) -> H;
}
pub const THIS_PC: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
pub fn icon_index(parsing: &str) -> Option<i32> {
    unsafe {
        let mut id = 0;
        if SHParseDisplayName(wide(parsing).as_ptr(), 0, &mut id, 0, null_mut()) < 0 || id == 0 {
            return None;
        }
        let mut info: SHFILEINFOW = std::mem::zeroed();
        let ok = SHGetFileInfoW(
            id as *const u16,
            0,
            &mut info,
            std::mem::size_of_val(&info) as u32,
            0x8 | 0x4000 | 1,
        );
        CoTaskMemFree(id as *mut c_void);
        (ok != 0).then_some(info.iIcon)
    }
}
pub fn parent(parsing: &str) -> Option<crate::model::Location> {
    unsafe {
        let mut id = 0;
        if SHParseDisplayName(wide(parsing).as_ptr(), 0, &mut id, 0, null_mut()) < 0 {
            return None;
        }
        if ILRemoveLastID(id) == 0 {
            CoTaskMemFree(id as *mut c_void);
            return None;
        }
        let result = if *(id as *const u16) == 0 {
            Some(crate::model::Location::Desktop)
        } else {
            name(id, 0x80028000).map(|p| location(&p))
        };
        CoTaskMemFree(id as *mut c_void);
        result
    }
}
pub fn location(parsing: &str) -> crate::model::Location {
    if parsing.eq_ignore_ascii_case(THIS_PC) {
        crate::model::Location::ThisPc
    } else {
        crate::model::Location::Shell(parsing.to_owned())
    }
}
const FOLDER: GUID = GUID {
    a: 0x000214e6,
    b: 0,
    c: 0,
    d: [0xc0, 0, 0, 0, 0, 0, 0, 0x46],
};

unsafe fn name(id: H, kind: u32) -> Option<String> {
    let mut p = null_mut();
    if SHGetNameFromIDList(id, kind, &mut p) < 0 || p.is_null() {
        return None;
    }
    let s = read_wide(p);
    CoTaskMemFree(p as *mut c_void);
    Some(s)
}
pub fn display_name(parsing: &str) -> Option<String> {
    unsafe {
        let mut id = 0;
        if SHParseDisplayName(wide(parsing).as_ptr(), 0, &mut id, 0, null_mut()) < 0 {
            return None;
        }
        let result = name(id, 0);
        CoTaskMemFree(id as *mut c_void);
        result
    }
}

/// Enumerate a Shell folder, including objects without filesystem paths.
pub fn enumerate(owner: H, parsing: Option<&str>, hidden: bool) -> Result<Vec<Item>, String> {
    enumerate_folder(owner, parsing, 0, hidden, None)
}

pub fn enumerate_id(
    owner: H,
    id: H,
    hidden: bool,
    cancel: &AtomicBool,
) -> Result<Vec<Item>, String> {
    if id == 0 {
        return Err("Empty folder identifier.".into());
    }
    enumerate_folder(owner, None, id, hidden, Some(cancel))
}

fn enumerate_folder(
    owner: H,
    parsing: Option<&str>,
    id: H,
    hidden: bool,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<Item>, String> {
    unsafe {
        let mut desktop = 0;
        let hr = SHGetDesktopFolder(&mut desktop);
        if hr < 0 {
            return Err(format!("SHGetDesktopFolder: {hr:#x}"));
        }
        let mut folder = desktop;
        let mut parent = 0;
        if parsing.is_some() || id != 0 {
            let hr = if let Some(s) = parsing {
                SHParseDisplayName(wide(s).as_ptr(), 0, &mut parent, 0, null_mut())
            } else {
                parent = ILClone(id);
                if parent == 0 {
                    -1
                } else {
                    0
                }
            };
            if hr < 0 {
                release(desktop);
                return Err(format!("SHParseDisplayName: {hr:#x}"));
            }
            let bind: unsafe extern "system" fn(H, H, H, *const GUID, *mut H) -> i32 =
                std::mem::transmute(slot(desktop, 5));
            let hr = bind(desktop, parent, 0, &FOLDER, &mut folder);
            release(desktop);
            if hr < 0 {
                CoTaskMemFree(parent as *mut c_void);
                return Err(format!("BindToObject: {hr:#x}"));
            }
        }
        let enum_objects: unsafe extern "system" fn(H, H, u32, *mut H) -> i32 =
            std::mem::transmute(slot(folder, 4));
        let mut iter = 0;
        let flags = 0x20 | 0x40 | if hidden { 0x80 } else { 0 };
        let hr = enum_objects(folder, owner, flags, &mut iter);
        let mut items = Vec::new();
        if hr >= 0 && iter != 0 {
            let next: unsafe extern "system" fn(H, u32, *mut H, *mut u32) -> i32 =
                std::mem::transmute(slot(iter, 3));
            let attrs: unsafe extern "system" fn(H, u32, *const H, *mut u32) -> i32 =
                std::mem::transmute(slot(folder, 9));
            loop {
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed))
                    || (cancel.is_some() && items.len() >= 10000)
                {
                    break;
                }
                let mut child = 0;
                let mut fetched = 0;
                if next(iter, 1, &mut child, &mut fetched) != 0 || child == 0 {
                    break;
                }
                let absolute = if parent == 0 {
                    child
                } else {
                    ILCombine(parent, child)
                };
                if absolute != 0 {
                    let mut flags = 0x20000000 | 0x08000000 | 0x00080000;
                    let attr_hr = attrs(folder, 1, &child, &mut flags);
                    let parsing = name(absolute, 0x80028000);
                    let display = name(absolute, 0);
                    if let (Some(parsing), Some(display)) = (parsing, display) {
                        if attr_hr >= 0 && (hidden || flags & 0x00080000 == 0) {
                            let fs_path = name(absolute, 0x80058000).map(PathBuf::from);
                            let path = fs_path.clone().unwrap_or_else(|| PathBuf::from(&parsing));
                            let meta = fs_path.as_ref().and_then(|p| std::fs::metadata(p).ok());
                            let mut info: SHFILEINFOW = std::mem::zeroed();
                            SHGetFileInfoW(
                                absolute as *const u16,
                                0,
                                &mut info,
                                std::mem::size_of_val(&info) as u32,
                                0x8 | 0x4000 | 0x400,
                            );
                            let end = info.szTypeName.iter().position(|&x| x == 0).unwrap_or(80);
                            items.push(Item {
                                path,
                                name: display,
                                dir: flags & (0x20000000 | 0x08000000) != 0,
                                size: meta.as_ref().map_or(0, |m| m.len()),
                                modified: meta.and_then(|m| m.modified().ok()),
                                hidden: flags & 0x00080000 != 0,
                                shell_id: Some(parsing),
                                icon: Some(info.iIcon),
                                type_name: Some(String::from_utf16_lossy(&info.szTypeName[..end])),
                            });
                        }
                    }
                    if parent != 0 {
                        CoTaskMemFree(absolute as *mut c_void);
                    }
                }
                CoTaskMemFree(child as *mut c_void);
            }
            release(iter);
        }
        release(folder);
        if parent != 0 {
            CoTaskMemFree(parent as *mut c_void);
        }
        if hr < 0 {
            Err(format!("EnumObjects: {hr:#x}"))
        } else {
            Ok(items)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_shell_folders_are_available() {
        unsafe {
            let hr = crate::transfer::OleInitialize(null_mut());
            assert!(hr >= 0, "OleInitialize failed: {hr:#x}");
            let desktop = enumerate(0, None, false);
            let computer = enumerate(0, Some(THIS_PC), false);
            crate::transfer::OleUninitialize();
            assert!(desktop.is_ok(), "{desktop:?}");
            assert!(computer.is_ok(), "{computer:?}");
        }
    }
}
