use crate::{shell::release, transfer, win::*};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};
#[link(name = "ole32")]
extern "system" {
    fn RegisterDragDrop(hwnd: H, target: H) -> i32;
    fn RevokeDragDrop(hwnd: H) -> i32;
    fn DoDragDrop(data: H, source: H, allowed: u32, effect: *mut u32) -> i32;
}
const UNKNOWN: GUID = GUID {
    a: 0,
    b: 0,
    c: 0,
    d: [0xc0, 0, 0, 0, 0, 0, 0, 0x46],
};
const SOURCE: GUID = GUID {
    a: 0x121,
    b: 0,
    c: 0,
    d: [0xc0, 0, 0, 0, 0, 0, 0, 0x46],
};
const TARGET: GUID = GUID {
    a: 0x122,
    b: 0,
    c: 0,
    d: [0xc0, 0, 0, 0, 0, 0, 0, 0x46],
};
#[repr(C)]
struct Source {
    vtable: *const SourceVtbl,
    refs: AtomicU32,
}
#[repr(C)]
struct SourceVtbl {
    qi: unsafe extern "system" fn(*mut Source, *const GUID, *mut H) -> i32,
    add: unsafe extern "system" fn(*mut Source) -> u32,
    release: unsafe extern "system" fn(*mut Source) -> u32,
    query: unsafe extern "system" fn(*mut Source, i32, u32) -> i32,
    feedback: unsafe extern "system" fn(*mut Source, u32) -> i32,
}
unsafe extern "system" fn source_qi(p: *mut Source, id: *const GUID, out: *mut H) -> i32 {
    if out.is_null() || id.is_null() {
        return 0x80004003u32 as i32;
    }
    *out = 0;
    if *id == UNKNOWN || *id == SOURCE {
        *out = p as H;
        source_add(p);
        0
    } else {
        0x80004002u32 as i32
    }
}
unsafe extern "system" fn source_add(p: *mut Source) -> u32 {
    (*p).refs.fetch_add(1, Ordering::Relaxed) + 1
}
unsafe extern "system" fn source_release(p: *mut Source) -> u32 {
    let n = (*p).refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if n == 0 {
        drop(Box::from_raw(p));
    }
    n
}
unsafe extern "system" fn source_query(_: *mut Source, escape: i32, keys: u32) -> i32 {
    if escape != 0 {
        0x40101
    } else if keys & 1 == 0 {
        0x40100
    } else {
        0
    }
}
unsafe extern "system" fn source_feedback(_: *mut Source, _: u32) -> i32 {
    0x40102
}
static SOURCE_VT: SourceVtbl = SourceVtbl {
    qi: source_qi,
    add: source_add,
    release: source_release,
    query: source_query,
    feedback: source_feedback,
};
pub unsafe fn start(owner: H, paths: &[PathBuf]) {
    let Some(data) = transfer::data_object(paths) else {
        return;
    };
    let source = Box::into_raw(Box::new(Source {
        vtable: &SOURCE_VT,
        refs: AtomicU32::new(1),
    }));
    let mut effect = 0;
    let hr = DoDragDrop(data, source as H, 3, &mut effect);
    if hr == 0x40100 && effect == 2 && transfer::effect(data, "Performed DropEffect") == Some(2) {
        let _ = crate::shell::operation(owner, 3, paths, None, false);
    }
    source_release(source);
    release(data);
}
#[repr(C)]
struct Target {
    vtable: *const TargetVtbl,
    refs: AtomicU32,
    hwnd: H,
    owner: H,
    current: RefCell<Option<PathBuf>>,
    folders: RefCell<Vec<Option<PathBuf>>>,
    valid: Cell<bool>,
    preferred: Cell<u32>,
}
#[repr(C)]
struct TargetVtbl {
    qi: unsafe extern "system" fn(*mut Target, *const GUID, *mut H) -> i32,
    add: unsafe extern "system" fn(*mut Target) -> u32,
    release: unsafe extern "system" fn(*mut Target) -> u32,
    enter: unsafe extern "system" fn(*mut Target, H, u32, POINT, *mut u32) -> i32,
    over: unsafe extern "system" fn(*mut Target, u32, POINT, *mut u32) -> i32,
    leave: unsafe extern "system" fn(*mut Target) -> i32,
    drop_data: unsafe extern "system" fn(*mut Target, H, u32, POINT, *mut u32) -> i32,
}
unsafe extern "system" fn target_qi(p: *mut Target, id: *const GUID, out: *mut H) -> i32 {
    if out.is_null() || id.is_null() {
        return 0x80004003u32 as i32;
    }
    *out = 0;
    if *id == UNKNOWN || *id == TARGET {
        *out = p as H;
        target_add(p);
        0
    } else {
        0x80004002u32 as i32
    }
}
unsafe extern "system" fn target_add(p: *mut Target) -> u32 {
    (*p).refs.fetch_add(1, Ordering::Relaxed) + 1
}
unsafe extern "system" fn target_release(p: *mut Target) -> u32 {
    let n = (*p).refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if n == 0 {
        drop(Box::from_raw(p));
    }
    n
}
#[repr(C)]
struct Hit {
    pt: POINT,
    flags: u32,
    item: i32,
    sub: i32,
    group: i32,
}
unsafe fn destination(t: &Target, mut pt: POINT) -> Option<PathBuf> {
    ScreenToClient(t.hwnd, &mut pt);
    let mut hit = Hit {
        pt,
        flags: 0,
        item: -1,
        sub: 0,
        group: 0,
    };
    let i = SendMessageW(t.hwnd, 0x1012, 0, &mut hit as *mut _ as LP);
    if i >= 0 {
        if let Some(Some(p)) = t.folders.borrow().get(i as usize) {
            return Some(p.clone());
        }
    }
    t.current.borrow().clone()
}
fn choose(keys: u32, allowed: u32, preferred: u32) -> u32 {
    let requested = if keys & 8 != 0 {
        1
    } else if keys & 4 != 0 {
        2
    } else {
        preferred
    };
    if requested & allowed & 1 != 0 {
        1
    } else if requested & allowed & 2 != 0 {
        2
    } else if allowed & 1 != 0 {
        1
    } else if allowed & 2 != 0 {
        2
    } else {
        0
    }
}
unsafe extern "system" fn enter(p: *mut Target, data: H, keys: u32, pt: POINT, e: *mut u32) -> i32 {
    let t = &*p;
    t.valid.set(transfer::can_transfer(data));
    t.preferred
        .set(transfer::effect(data, "Preferred DropEffect").unwrap_or(1));
    over(p, keys, pt, e)
}
unsafe extern "system" fn over(p: *mut Target, keys: u32, pt: POINT, e: *mut u32) -> i32 {
    if e.is_null() {
        return 0;
    }
    let t = &*p;
    *e = if t.valid.get() && destination(t, pt).is_some() {
        choose(keys, *e, t.preferred.get())
    } else {
        0
    };
    0
}
unsafe extern "system" fn leave(p: *mut Target) -> i32 {
    (*p).valid.set(false);
    0
}
unsafe extern "system" fn drop_data(
    p: *mut Target,
    data: H,
    keys: u32,
    pt: POINT,
    e: *mut u32,
) -> i32 {
    if e.is_null() {
        return 0;
    }
    let t = &*p;
    let effect = if t.valid.get() {
        choose(keys, *e, t.preferred.get())
    } else {
        0
    };
    *e = 0;
    t.valid.set(false);
    if effect != 0 {
        if let Some(dest) = destination(t, pt) {
            if transfer::transfer(t.owner, data, &dest, effect == 2).is_ok() {
                if effect == 2 {
                    transfer::set_effect(data, "Performed DropEffect", 0);
                }
                *e = 1;
                PostMessageW(t.owner, 0x8002, 0, 0);
            }
        }
    }
    0
}
static TARGET_VT: TargetVtbl = TargetVtbl {
    qi: target_qi,
    add: target_add,
    release: target_release,
    enter,
    over,
    leave,
    drop_data,
};
pub struct DropTarget {
    ptr: *mut Target,
}
impl DropTarget {
    pub unsafe fn register(hwnd: H, owner: H) -> Option<Self> {
        let p = Box::into_raw(Box::new(Target {
            vtable: &TARGET_VT,
            refs: AtomicU32::new(1),
            hwnd,
            owner,
            current: RefCell::new(None),
            folders: RefCell::new(Vec::new()),
            valid: Cell::new(false),
            preferred: Cell::new(1),
        }));
        if RegisterDragDrop(hwnd, p as H) < 0 {
            target_release(p);
            None
        } else {
            Some(Self { ptr: p })
        }
    }
    pub unsafe fn update(&self, current: Option<PathBuf>, folders: Vec<Option<PathBuf>>) {
        *(*self.ptr).current.borrow_mut() = current;
        *(*self.ptr).folders.borrow_mut() = folders;
    }
}
impl Drop for DropTarget {
    fn drop(&mut self) {
        unsafe {
            RevokeDragDrop((*self.ptr).hwnd);
            target_release(self.ptr);
        }
    }
}
