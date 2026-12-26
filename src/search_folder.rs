use crate::{
    namespace,
    shell::{release, slot},
    win::*,
};
use std::{ffi::c_void, path::Path, ptr::null_mut, sync::atomic::AtomicBool};

const PARSER_CLASS: GUID = GUID {
    a: 0x5088b39a,
    b: 0x29b4,
    c: 0x4d9d,
    d: [0x82, 0x45, 0x4e, 0xe2, 0x89, 0x22, 0x2f, 0x66],
};
const PARSER_MANAGER: GUID = GUID {
    a: 0xa879e3c4,
    b: 0xaf77,
    c: 0x44fb,
    d: [0x8f, 0x37, 0xeb, 0xd1, 0x48, 0x7c, 0xf9, 0x20],
};
const PARSER: GUID = GUID {
    a: 0x2ebdee67,
    b: 0x3505,
    c: 0x43f8,
    d: [0x99, 0x46, 0xea, 0x44, 0xab, 0xc8, 0xe5, 0xb0],
};
const SEARCH_CLASS: GUID = GUID {
    a: 0x14010e02,
    b: 0xbbbd,
    c: 0x41f0,
    d: [0x88, 0xe3, 0xed, 0xa3, 0x71, 0x21, 0x65, 0x84],
};
const SEARCH_FACTORY: GUID = GUID {
    a: 0xa0ffbc28,
    b: 0x5482,
    c: 0x4366,
    d: [0xbe, 0x27, 0x3e, 0x81, 0xe7, 0x8e, 0x06, 0xc2],
};
const ITEM: GUID = GUID {
    a: 0x43826d1e,
    b: 0xe718,
    c: 0x42ee,
    d: [0xbc, 0x55, 0xa1, 0xe2, 0x61, 0xc3, 0x7b, 0xfe],
};
const ARRAY: GUID = GUID {
    a: 0xb63ea76d,
    b: 0x1f85,
    c: 0x456f,
    d: [0xa1, 0x9c, 0x48, 0x15, 0x9e, 0xfa, 0x85, 0x8b],
};

#[link(name = "shell32")]
extern "system" {
    fn SHCreateItemFromParsingName(name: *const u16, bc: H, iid: *const GUID, out: *mut H) -> i32;
    fn SHCreateShellItemArrayFromShellItem(item: H, iid: *const GUID, out: *mut H) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
    fn GetUserDefaultLCID() -> u32;
}
#[repr(C)]
struct Variant {
    vt: u16,
    reserved: [u16; 3],
    data: [usize; 2],
}
struct Com(H);
impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            release(self.0);
        }
    }
}
fn checked(hr: i32, p: H) -> Result<Com, String> {
    if hr < 0 || p == 0 {
        Err(format!("Shell Search: {hr:#x}"))
    } else {
        Ok(Com(p))
    }
}
unsafe fn create(class: &GUID, iid: &GUID) -> Result<Com, String> {
    let mut p = 0;
    let hr = CoCreateInstance(class, null_mut(), 1, iid, &mut p);
    checked(hr, p)
}

/// Create a scoped Shell search folder from a structured query.
pub fn search(
    base: &Path,
    query: &str,
    owner: H,
    hidden: bool,
    cancel: &AtomicBool,
) -> Result<Vec<crate::model::Item>, String> {
    unsafe {
        let manager = create(&PARSER_CLASS, &PARSER_MANAGER)?;
        let load: unsafe extern "system" fn(H, *const u16, u16, *const GUID, *mut H) -> i32 =
            std::mem::transmute(slot(manager.0, 3));
        let mut p = 0;
        let hr = load(
            manager.0,
            wide("SystemIndex").as_ptr(),
            GetUserDefaultUILanguage(),
            &PARSER,
            &mut p,
        );
        let parser = checked(hr, p)?;
        let options: unsafe extern "system" fn(H, i32, i32, H) -> i32 =
            std::mem::transmute(slot(manager.0, 4));
        options(manager.0, 1, 1, parser.0);
        let option: unsafe extern "system" fn(H, i32, *const Variant) -> i32 =
            std::mem::transmute(slot(parser.0, 4));
        let locale = Variant {
            vt: 19,
            reserved: [0; 3],
            data: [GetUserDefaultLCID() as usize, 0],
        };
        let hr = option(parser.0, 1, &locale);
        if hr < 0 {
            return Err(format!("Search locale: {hr:#x}"));
        }
        let parse: unsafe extern "system" fn(H, *const u16, H, *mut H) -> i32 =
            std::mem::transmute(slot(parser.0, 3));
        let mut p = 0;
        let hr = parse(parser.0, wide(query).as_ptr(), 0, &mut p);
        let solution = checked(hr, p)?;

        let get_query: unsafe extern "system" fn(H, *mut H, *mut H) -> i32 =
            std::mem::transmute(slot(solution.0, 7));
        let mut p = 0;
        let hr = get_query(solution.0, &mut p, null_mut());
        let condition = checked(hr, p)?;
        let mut p = 0;
        let hr = SHCreateItemFromParsingName(crate::shell::path_w(base).as_ptr(), 0, &ITEM, &mut p);
        let item = checked(hr, p)?;
        let mut p = 0;
        let hr = SHCreateShellItemArrayFromShellItem(item.0, &ARRAY, &mut p);
        let scope = checked(hr, p)?;
        let factory = create(&SEARCH_CLASS, &SEARCH_FACTORY)?;

        let set: unsafe extern "system" fn(H, H) -> i32 = std::mem::transmute(slot(factory.0, 11));
        let hr = set(factory.0, scope.0);

        if hr < 0 {
            return Err(format!("Search scope: {hr:#x}"));
        }
        let set_condition: unsafe extern "system" fn(H, H) -> i32 =
            std::mem::transmute(slot(factory.0, 12));
        let hr = set_condition(factory.0, condition.0);

        if hr < 0 {
            return Err(format!("Search condition: {hr:#x}"));
        }
        let get_id: unsafe extern "system" fn(H, *mut H) -> i32 =
            std::mem::transmute(slot(factory.0, 14));
        let mut id = 0;
        let hr = get_id(factory.0, &mut id);

        if hr < 0 || id == 0 {
            return Err(format!("Search folder: {hr:#x}"));
        }
        let result = namespace::enumerate_id(owner, id, hidden, cancel);

        CoTaskMemFree(id as *mut c_void);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Requires Windows Search and Shell search folder support"]
    fn scoped_search_folder() {
        let dir =
            std::env::temp_dir().join(format!("rust-explorer-search-test-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("sample.txt");
        std::fs::write(&file, "sample").unwrap();
        unsafe {
            let hr = crate::transfer::OleInitialize(null_mut());
            assert!(hr >= 0);
            let result = search(&dir, "sample.txt", 0, false, &AtomicBool::new(false));
            crate::transfer::OleUninitialize();
            let _ = std::fs::remove_file(&file);
            let _ = std::fs::remove_dir(&dir);
            let items = result.expect("Shell search failed");
            assert!(items.iter().any(|item| item.path == file), "{items:?}");
        }
    }
}
