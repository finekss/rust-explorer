use crate::{
    shell::{release, slot},
    win::*,
};
use std::{
    cell::Cell,
    ffi::c_void,
    path::{Path, PathBuf},
    ptr::null_mut,
};

#[cfg(test)]
mod tests {
    use super::*;

    struct TempFile(PathBuf);
    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
            if let Some(parent) = self.0.parent() {
                let _ = std::fs::remove_dir(parent);
            }
        }
    }

    #[test]
    fn shell_data_object_for_local_file() {
        let dir = std::env::temp_dir().join(format!(
            "rust-explorer-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("sample.txt");
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        let _file = TempFile(path.clone());
        unsafe {
            let hr = OleInitialize(null_mut());
            assert!(hr >= 0, "OleInitialize failed: {hr:#x}");
            let data = data_object(&[path]);
            let supported = data.is_some_and(|p| {
                let result = can_transfer(p);
                release(p);
                result
            });
            OleUninitialize();
            assert!(
                supported,
                "Shell did not provide a transferable data object"
            );
        }
    }
}

#[link(name = "ole32")]
extern "system" {
    pub fn OleInitialize(reserved: *mut c_void) -> i32;
    pub fn OleUninitialize();
    fn OleSetClipboard(data: H) -> i32;
    fn OleGetClipboard(data: *mut H) -> i32;
    fn OleIsCurrentClipboard(data: H) -> i32;
    fn OleFlushClipboard() -> i32;
    fn ReleaseStgMedium(m: *mut Medium);
}
#[link(name = "shell32")]
extern "system" {
    fn ILClone(id: H) -> H;
    fn ILRemoveLastID(id: H) -> i32;
    fn ILIsEqual(a: H, b: H) -> i32;
    fn SHCreateItemFromParsingName(name: *const u16, bc: H, iid: *const GUID, out: *mut H) -> i32;
}
const DATA: GUID = GUID {
    a: 0x0000010e,
    b: 0,
    c: 0,
    d: [0xc0, 0, 0, 0, 0, 0, 0, 0x46],
};
const FOLDER: GUID = GUID {
    a: 0x000214e6,
    b: 0,
    c: 0,
    d: [0xc0, 0, 0, 0, 0, 0, 0, 0x46],
};
const OP: GUID = GUID {
    a: 0x3ad05575,
    b: 0x8857,
    c: 0x4850,
    d: [0x92, 0x77, 0x11, 0xb8, 0x5b, 0xdb, 0x8e, 0x09],
};
const OP_IID: GUID = GUID {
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
#[repr(C)]
struct Format {
    format: u16,
    target: H,
    aspect: u32,
    index: i32,
    medium: u32,
}
#[repr(C)]
struct Medium {
    kind: u32,
    handle: H,
    release: H,
}
thread_local! {static CLIP:Cell<H>=const {Cell::new(0)};}

/// Shell creates the data object, retaining virtual item formats and shell metadata.
pub unsafe fn data_object(paths: &[PathBuf]) -> Option<H> {
    if paths.is_empty() {
        return None;
    }
    let mut ids = Vec::new();
    let mut parent = 0;
    let mut valid = true;
    for path in paths {
        let mut id = 0;
        if SHParseDisplayName(
            crate::shell::path_w(path).as_ptr(),
            0,
            &mut id,
            0,
            null_mut(),
        ) < 0
        {
            valid = false;
            break;
        }
        ids.push(id);
        let p = ILClone(id);
        if p == 0 {
            valid = false;
            break;
        }
        ILRemoveLastID(p);
        if parent == 0 {
            parent = p;
        } else {
            if ILIsEqual(parent, p) == 0 {
                valid = false;
            }
            CoTaskMemFree(p as *mut c_void);
            if !valid {
                break;
            }
        }
    }
    let mut data = 0;
    if valid && parent != 0 {
        let children: Vec<_> = ids.iter().map(|&id| ILFindLastID(id)).collect();
        let mut folder = 0;
        let mut child = 0;
        if SHBindToParent(ids[0], &FOLDER, &mut folder, &mut child) >= 0 {
            let get: unsafe extern "system" fn(
                H,
                H,
                u32,
                *const H,
                *const GUID,
                *mut u32,
                *mut H,
            ) -> i32 = std::mem::transmute(slot(folder, 10));
            get(
                folder,
                0,
                children.len() as u32,
                children.as_ptr(),
                &DATA,
                null_mut(),
                &mut data,
            );
            release(folder);
        }
    }
    if parent != 0 {
        CoTaskMemFree(parent as *mut c_void);
    }
    for id in ids {
        CoTaskMemFree(id as *mut c_void);
    }
    (data != 0).then_some(data)
}
unsafe fn format(name: &str) -> Format {
    Format {
        format: RegisterClipboardFormatW(wide(name).as_ptr()) as u16,
        target: 0,
        aspect: 1,
        index: -1,
        medium: 1,
    }
}
pub unsafe fn set_effect(data: H, name: &str, effect: u32) {
    let h = GlobalAlloc(2, 4);
    if h == 0 {
        return;
    }
    let p = GlobalLock(h);
    if p.is_null() {
        GlobalFree(h);
        return;
    }
    *(p as *mut u32) = effect;
    GlobalUnlock(h);
    let mut m = Medium {
        kind: 1,
        handle: h,
        release: 0,
    };
    let f = format(name);
    let set: unsafe extern "system" fn(H, *const Format, *mut Medium, i32) -> i32 =
        std::mem::transmute(slot(data, 7));
    if set(data, &f, &mut m, 1) < 0 {
        GlobalFree(h);
    }
}
pub unsafe fn effect(data: H, name: &str) -> Option<u32> {
    let f = format(name);
    let mut m = Medium {
        kind: 0,
        handle: 0,
        release: 0,
    };
    let get: unsafe extern "system" fn(H, *const Format, *mut Medium) -> i32 =
        std::mem::transmute(slot(data, 3));
    if get(data, &f, &mut m) < 0 {
        return None;
    }
    let result = if m.kind == 1 && m.handle != 0 {
        let p = GlobalLock(m.handle);
        if p.is_null() {
            None
        } else {
            let n = *(p as *const u32);
            GlobalUnlock(m.handle);
            Some(n)
        }
    } else {
        None
    };
    ReleaseStgMedium(&mut m);
    result
}
pub unsafe fn can_transfer(data: H) -> bool {
    if data == 0 {
        return false;
    }
    let query: unsafe extern "system" fn(H, *const Format) -> i32 =
        std::mem::transmute(slot(data, 5));
    let files = Format {
        format: 15,
        target: 0,
        aspect: 1,
        index: -1,
        medium: 1,
    };
    query(data, &files) >= 0
        || query(data, &format("Shell IDList Array")) >= 0
        || query(data, &format("FileGroupDescriptorW")) >= 0
}
pub unsafe fn copy(paths: &[PathBuf], cut: bool) -> bool {
    let Some(data) = data_object(paths) else {
        return false;
    };
    set_effect(data, "Preferred DropEffect", if cut { 2 } else { 1 });
    if OleSetClipboard(data) < 0 {
        release(data);
        return false;
    }
    let old = CLIP.with(|c| c.replace(data));
    release(old);
    true
}
pub unsafe fn shutdown() {
    let old = CLIP.with(|c| c.replace(0));
    if old != 0 {
        if OleIsCurrentClipboard(old) == 0 {
            OleFlushClipboard();
        }
        release(old);
    }
}
pub unsafe fn paste(owner: H, dest: &Path) -> Result<(), String> {
    let mut data = 0;
    if OleGetClipboard(&mut data) < 0 || data == 0 {
        return Err("Clipboard unavailable".into());
    }
    if !can_transfer(data) {
        release(data);
        return Err("The clipboard contains no Shell items.".into());
    }
    let move_items = effect(data, "Preferred DropEffect").unwrap_or(1) & 2 != 0;
    let result = transfer(owner, data, dest, move_items);
    if result.is_ok() && move_items {
        // The target completed the move, so the source must only clear its cut state.
        set_effect(data, "Performed DropEffect", 0);
        set_effect(data, "Paste Succeeded", 2);
    }
    release(data);
    result
}
pub unsafe fn transfer(owner: H, data: H, dest: &Path, move_items: bool) -> Result<(), String> {
    let mut op = 0;
    let hr = CoCreateInstance(&OP, null_mut(), 1, &OP_IID, &mut op);
    if hr < 0 {
        return Err(format!("IFileOperation: {hr:#x}"));
    }
    let mut target = 0;
    let hr =
        SHCreateItemFromParsingName(crate::shell::path_w(dest).as_ptr(), 0, &ITEM, &mut target);
    if hr < 0 {
        release(op);
        return Err(format!("Destination folder: {hr:#x}"));
    }
    let set_owner: unsafe extern "system" fn(H, H) -> i32 = std::mem::transmute(slot(op, 9));
    set_owner(op, owner);
    let flags: unsafe extern "system" fn(H, u32) -> i32 = std::mem::transmute(slot(op, 5));
    flags(op, 0x20000000);
    let queue: unsafe extern "system" fn(H, H, H) -> i32 =
        std::mem::transmute(slot(op, if move_items { 15 } else { 17 }));
    let hr = queue(op, data, target);
    let mut result = hr;
    if hr >= 0 {
        let perform: unsafe extern "system" fn(H) -> i32 = std::mem::transmute(slot(op, 21));
        result = perform(op);
        let aborted: unsafe extern "system" fn(H, *mut i32) -> i32 =
            std::mem::transmute(slot(op, 22));
        let mut a = 0;
        aborted(op, &mut a);
        if a != 0 {
            result = 0x800704c7u32 as i32;
        }
    }
    release(target);
    release(op);
    if result < 0 {
        Err(format!("Item transfer: {result:#x}"))
    } else {
        Ok(())
    }
}
