use crate::{
    list_data::Row,
    shell::{release, slot},
    win::*,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    ptr::null_mut,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
};
#[repr(C)]
struct Size {
    cx: i32,
    cy: i32,
}
#[link(name = "comctl32")]
extern "system" {
    fn ImageList_Create(cx: i32, cy: i32, flags: u32, initial: i32, grow: i32) -> H;
    fn ImageList_Destroy(list: H) -> i32;
    fn ImageList_GetIcon(list: H, index: i32, flags: u32) -> H;
    fn ImageList_ReplaceIcon(list: H, index: i32, icon: H) -> i32;
    fn ImageList_Replace(list: H, index: i32, bitmap: H, mask: H) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn DestroyIcon(icon: H) -> i32;
    fn CopyImage(image: H, kind: u32, width: i32, height: i32, flags: u32) -> H;
    fn InvalidateRect(hwnd: H, rect: *const RECT, erase: i32) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn SHCreateItemFromParsingName(name: *const u16, bc: H, iid: *const GUID, out: *mut H) -> i32;
    fn SHGetImageList(size: i32, iid: *const GUID, out: *mut H) -> i32;
}
const IMAGE_LIST: GUID = GUID {
    a: 0x46eb5926,
    b: 0x582e,
    c: 0x4017,
    d: [0x9f, 0xdf, 0xe8, 0x99, 0x8d, 0xaa, 0x09, 0x50],
};
const FACTORY: GUID = GUID {
    a: 0xbcc18b79,
    b: 0xba16,
    c: 0x442f,
    d: [0x80, 0xc4, 0x8a, 0x59, 0xc3, 0x0c, 0x46, 0x3b],
};
struct Bitmap(H);
struct Icon(H);
impl Drop for Icon {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                DestroyIcon(self.0);
            }
        }
    }
}
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}
pub struct Thumbnails {
    system: H,
    owned: H,
    cancel: Option<Arc<AtomicBool>>,
    rx: Option<Receiver<(i32, Bitmap)>>,
}
impl Thumbnails {
    pub fn active(&self) -> bool {
        self.owned != 0
    }
    pub fn new(system: H) -> Self {
        Self {
            system,
            owned: 0,
            cancel: None,
            rx: None,
        }
    }
    pub unsafe fn reset(&mut self, list: H) {
        if let Some(c) = self.cancel.take() {
            c.store(true, Ordering::Relaxed);
        }
        self.rx = None;
        if self.owned != 0 {
            SendMessageW(list, 0x1003, 0, self.system);
            ImageList_Destroy(self.owned);
            self.owned = 0;
        }
    }
    pub unsafe fn prepare(
        &mut self,
        list: H,
        owner: H,
        rows: &mut [Row],
        paths: Vec<PathBuf>,
        size: i32,
    ) {
        self.reset(list);
        if rows.len() > if size > 192 { 250 } else { 1000 } || rows.is_empty() || self.system == 0 {
            return;
        }
        let size = size.clamp(32, 256);
        let images = ImageList_Create(size, size, 0x21, rows.len() as i32, 16);
        if images == 0 {
            return;
        }
        let mut high = 0;
        if size > 32 {
            SHGetImageList(if size > 48 { 4 } else { 2 }, &IMAGE_LIST, &mut high);
        }
        let mut icons = HashMap::<i32, Icon>::new();
        for row in rows.iter() {
            let icon = icons.entry(row.icon).or_insert_with(|| {
                let mut icon = 0;
                if high != 0 {
                    let get: unsafe extern "system" fn(H, i32, u32, *mut H) -> i32 =
                        std::mem::transmute(slot(high, 10));
                    get(high, row.icon, 0, &mut icon);
                }
                if icon == 0 {
                    icon = ImageList_GetIcon(self.system, row.icon, 0);
                }
                if icon != 0 {
                    let scaled = CopyImage(icon, 1, size, size, 0);
                    if scaled != 0 && scaled != icon {
                        DestroyIcon(icon);
                        icon = scaled;
                    }
                }
                Icon(icon)
            });
            let index = if icon.0 != 0 {
                ImageList_ReplaceIcon(images, -1, icon.0)
            } else {
                -1
            };
            if index < 0 {
                release(high);
                ImageList_Destroy(images);
                return;
            }
        }
        release(high);
        for (i, row) in rows.iter_mut().enumerate() {
            row.icon = i as i32;
        }
        self.owned = images;
        SendMessageW(list, 0x1003, 0, images);
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let hr = unsafe { CoInitializeEx(null_mut(), 2) };
            if hr < 0 {
                return;
            }
            for (i, p) in paths.into_iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if !p.is_file() {
                    continue;
                }
                unsafe {
                    let mut factory = 0;
                    if SHCreateItemFromParsingName(
                        crate::shell::path_w(&p).as_ptr(),
                        0,
                        &FACTORY,
                        &mut factory,
                    ) < 0
                    {
                        continue;
                    }
                    let get: unsafe extern "system" fn(H, Size, u32, *mut H) -> i32 =
                        std::mem::transmute(slot(factory, 3));
                    let mut bitmap = 0;
                    let hr = get(factory, Size { cx: size, cy: size }, 8, &mut bitmap);
                    release(factory);
                    if hr >= 0 && bitmap != 0 {
                        if tx.send((i as i32, Bitmap(bitmap))).is_err() {
                            break;
                        }
                        if i % 16 == 0 {
                            PostMessageW(owner, 0x8003, 0, 0);
                        }
                    }
                }
            }
            unsafe {
                CoUninitialize();
                PostMessageW(owner, 0x8003, 0, 0);
            }
        });
    }
    pub unsafe fn poll(&mut self, list: H) {
        let Some(rx) = &self.rx else { return };
        let mut changed = false;
        while let Ok((index, bitmap)) = rx.try_recv() {
            if self.owned != 0 && ImageList_Replace(self.owned, index, bitmap.0, 0) != 0 {
                changed = true;
            }
        }
        if changed {
            InvalidateRect(list, std::ptr::null(), 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shell_high_resolution_icon_is_available() {
        unsafe {
            let hr = CoInitializeEx(null_mut(), 2);
            assert!(hr >= 0);
            let mut list = 0;
            let hr = SHGetImageList(4, &IMAGE_LIST, &mut list);
            assert!(hr >= 0 && list != 0, "SHGetImageList: {hr:#x}");
            let get: unsafe extern "system" fn(H, i32, u32, *mut H) -> i32 =
                std::mem::transmute(slot(list, 10));
            let mut icon = 0;
            let hr = get(list, 0, 0, &mut icon);
            if icon != 0 {
                DestroyIcon(icon);
            }
            release(list);
            CoUninitialize();
            assert!(hr >= 0, "IImageList::GetIcon: {hr:#x}");
        }
    }
}
