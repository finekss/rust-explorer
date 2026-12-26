use crate::{
    shell::{path_w, release, slot},
    win::*,
};
use std::{path::Path, ptr::null_mut};

#[link(name = "shlwapi")]
extern "system" {
    fn AssocQueryStringW(
        flags: u32,
        kind: u32,
        assoc: *const u16,
        extra: *const u16,
        out: *mut u16,
        count: *mut u32,
    ) -> i32;
    fn SHCreateStreamOnFileEx(
        name: *const u16,
        mode: u32,
        attrs: u32,
        create: i32,
        template: H,
        stream: *mut H,
    ) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    fn CLSIDFromString(s: *const u16, id: *mut GUID) -> i32;
}
const HANDLER: GUID = GUID {
    a: 0x8895b1c6,
    b: 0xb41f,
    c: 0x4c1c,
    d: [0xa5, 0x62, 0x0d, 0x56, 0x42, 0x50, 0x83, 0x6f],
};
const STREAM: GUID = GUID {
    a: 0xb824b49d,
    b: 0x22ac,
    c: 0x4161,
    d: [0xac, 0x8a, 0x99, 0x16, 0xe8, 0xfa, 0x3f, 0x7f],
};
const FILE: GUID = GUID {
    a: 0xb7d14566,
    b: 0x0509,
    c: 0x4cce,
    d: [0xa7, 0x1f, 0x0a, 0x55, 0x42, 0x33, 0xbd, 0x9b],
};
pub struct Preview {
    handler: H,
}
impl Preview {
    pub unsafe fn load(hwnd: H, path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_string_lossy();
        let assoc = wide(&format!(".{ext}"));
        let iid = wide("{8895b1c6-b41f-4c1c-a562-0d564250836f}");
        let mut cls = [0u16; 128];
        let mut len = cls.len() as u32;
        if AssocQueryStringW(
            0,
            16,
            assoc.as_ptr(),
            iid.as_ptr(),
            cls.as_mut_ptr(),
            &mut len,
        ) < 0
        {
            return None;
        }
        let mut id = GUID {
            a: 0,
            b: 0,
            c: 0,
            d: [0; 8],
        };
        if CLSIDFromString(cls.as_ptr(), &mut id) < 0 {
            return None;
        }
        let mut handler = 0;
        if CoCreateInstance(&id, null_mut(), 4, &HANDLER, &mut handler) < 0 {
            return None;
        }
        let qi: unsafe extern "system" fn(H, *const GUID, *mut H) -> i32 =
            std::mem::transmute(slot(handler, 0));
        let mut init = 0;
        let mut ok = false;
        if qi(handler, &STREAM, &mut init) >= 0 {
            let mut stream = 0;
            if SHCreateStreamOnFileEx(path_w(path).as_ptr(), 0x20, 0, 0, 0, &mut stream) >= 0 {
                let f: unsafe extern "system" fn(H, H, u32) -> i32 =
                    std::mem::transmute(slot(init, 3));
                ok = f(init, stream, 0) >= 0;
                release(stream);
            }
            release(init);
        }
        if !ok {
            init = 0;
            if qi(handler, &FILE, &mut init) >= 0 {
                let f: unsafe extern "system" fn(H, *const u16, u32) -> i32 =
                    std::mem::transmute(slot(init, 3));
                ok = f(init, path_w(path).as_ptr(), 0) >= 0;
                release(init);
            }
        }
        if !ok {
            release(handler);
            return None;
        }
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect);
        let set: unsafe extern "system" fn(H, H, *const RECT) -> i32 =
            std::mem::transmute(slot(handler, 3));
        let show: unsafe extern "system" fn(H) -> i32 = std::mem::transmute(slot(handler, 5));
        if set(handler, hwnd, &rect) < 0 || show(handler) < 0 {
            release(handler);
            return None;
        }
        Some(Self { handler })
    }
    pub unsafe fn resize(&self, hwnd: H) {
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect);
        let f: unsafe extern "system" fn(H, *const RECT) -> i32 =
            std::mem::transmute(slot(self.handler, 4));
        f(self.handler, &rect);
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        unsafe {
            let unload: unsafe extern "system" fn(H) -> i32 =
                std::mem::transmute(slot(self.handler, 6));
            unload(self.handler);
            release(self.handler);
        }
    }
}
