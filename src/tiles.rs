use crate::{list_data::Row, win::*};

#[repr(C)]
struct TileView {
    size: u32,
    mask: u32,
    flags: u32,
    dimensions: POINT,
    lines: i32,
    margins: RECT,
}
#[repr(C)]
struct Tile {
    size: u32,
    item: i32,
    count: u32,
    columns: *mut u32,
    formats: *mut i32,
}
pub unsafe fn populate(list: H, rows: &[Row], content: bool) {
    SendMessageW(list, 0x109d, 0, 0);
    SendMessageW(list, 0x10a0, 0, 0);
    SendMessageW(list, 0x1009, 0, 0);
    let dpi = GetDpiForWindow(list).max(96) as i32;
    let scale = |n: i32| (n * dpi + 48) / 96;
    let mut bounds = RECT::default();
    GetClientRect(list, &mut bounds);
    let mut view = TileView {
        size: std::mem::size_of::<TileView>() as u32,
        mask: 1 | 2 | 4,
        flags: 0,
        dimensions: POINT {
            x: if content {
                (bounds.right - scale(24)).max(scale(160))
            } else {
                scale(240)
            },
            y: if content { scale(90) } else { scale(64) },
        },
        lines: if content { 3 } else { 2 },
        margins: RECT {
            left: scale(8),
            top: scale(4),
            right: scale(8),
            bottom: scale(4),
        },
    };
    SendMessageW(list, 0x108e, 4, 0);
    SendMessageW(list, 0x10a2, 0, &mut view as *mut _ as LP);
    for (i, row) in rows.iter().enumerate() {
        let mut item: LVITEMW = std::mem::zeroed();
        item.mask = 3;
        item.iItem = i as i32;
        item.pszText = row.text[0].as_ptr() as *mut u16;
        item.iImage = row.icon;
        let index = SendMessageW(list, 0x104d, 0, &mut item as *mut _ as LP);
        if index < 0 {
            continue;
        }
        for col in 1..4 {
            item.iSubItem = col as i32;
            item.pszText = row.text[col].as_ptr() as *mut u16;
            SendMessageW(list, 0x1074, index as WP, &mut item as *mut _ as LP);
        }
        let mut columns = if content { [2u32, 1, 3] } else { [2u32, 3, 1] };
        let mut tile = Tile {
            size: std::mem::size_of::<Tile>() as u32,
            item: index as i32,
            count: if content { 3 } else { 2 },
            columns: columns.as_mut_ptr(),
            formats: std::ptr::null_mut(),
        };
        SendMessageW(list, 0x10a4, 0, &mut tile as *mut _ as LP);
    }
}
