use crate::{
    model::{self, Item},
    win::*,
};
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key(u8, String);

fn day(text: &str) -> Option<i64> {
    let mut parts = text.get(..10)?.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: usize = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let months = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let previous = y - 1;
    Some(
        365 * previous + previous / 4 - previous / 100
            + previous / 400
            + months[m - 1]
            + i64::from(leap && m > 2)
            + d,
    )
}

fn key(item: &Item, mode: i32, today: i64) -> Key {
    match mode {
        0 => {
            let first = item.name.chars().next();
            if let Some(c) = first.filter(|c| c.is_alphabetic()) {
                Key(1, c.to_uppercase().collect())
            } else if first.is_some_and(|c| c.is_ascii_digit()) {
                Key(0, "0–9".into())
            } else {
                Key(2, "#".into())
            }
        }
        1 => {
            let age = day(&model::date_text(item.modified)).map(|d| today - d);
            let (rank, label) = match age {
                None => (7, "No date"),
                Some(n) if n < 0 => (0, "Future"),
                Some(0) => (1, "Today"),
                Some(1) => (2, "Yesterday"),
                Some(2..=6) => (3, "Last 7 days"),
                Some(7..=29) => (4, "Last 30 days"),
                Some(30..=364) => (5, "Last year"),
                _ => (6, "Long ago"),
            };
            Key(rank, label.into())
        }
        2 if item.dir => Key(0, "Folders".into()),
        2 => {
            let ext = model::extension(&item.path);
            Key(
                1,
                if ext.is_empty() {
                    "No extension".into()
                } else {
                    format!("{} files ", ext.to_uppercase())
                        .trim_end()
                        .to_owned()
                },
            )
        }
        3 if item.dir => Key(0, "Folders".into()),
        3 => {
            let (rank, label) = match item.size {
                0 => (1, "Empty"),
                1..=16_383 => (2, "Very small"),
                16_384..=1_048_575 => (3, "Small"),
                1_048_576..=134_217_727 => (4, "Medium"),
                134_217_728..=1_073_741_823 => (5, "Large"),
                _ => (6, "Very large"),
            };
            Key(rank, label.into())
        }
        _ => Key(0, String::new()),
    }
}

pub struct Groups {
    pub headers: Vec<String>,
    pub ids: Vec<i32>,
}

/// Stable grouping preserves the selected sort order within each group.
pub fn sort(items: &mut Vec<Item>, mode: i32) -> Groups {
    let today = day(&model::date_text(Some(SystemTime::now()))).unwrap_or(0);
    let mut keyed: Vec<_> = items
        .drain(..)
        .map(|item| (key(&item, mode, today), item))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    let mut headers = Vec::new();
    let mut ids = Vec::with_capacity(keyed.len());
    let mut previous: Option<Key> = None;
    for (key, item) in keyed {
        if previous.as_ref() != Some(&key) {
            headers.push(key.1.clone());
            previous = Some(key);
        }
        ids.push(headers.len() as i32 - 1);
        items.push(item);
    }
    Groups { headers, ids }
}

#[repr(C)]
struct NativeGroup {
    size: u32,
    mask: u32,
    header: *mut u16,
    header_len: i32,
    footer: *mut u16,
    footer_len: i32,
    id: i32,
    state_mask: u32,
    state: u32,
    align: u32,
    subtitle: *mut u16,
    subtitle_len: u32,
    task: *mut u16,
    task_len: u32,
    top: *mut u16,
    top_len: u32,
    bottom: *mut u16,
    bottom_len: u32,
    title_image: i32,
    extended_image: i32,
    first_item: i32,
    count: u32,
    subset: *mut u16,
    subset_len: u32,
}

pub unsafe fn populate(list: H, groups: &Groups, rows: &[crate::list_data::Row]) {
    SendMessageW(list, 0x1009, 0, 0);
    SendMessageW(list, 0x10a0, 0, 0);
    for (i, header) in groups.headers.iter().enumerate() {
        let mut text = wide(header);
        let mut group: NativeGroup = std::mem::zeroed();
        group.size = std::mem::size_of::<NativeGroup>() as u32;
        group.mask = 0x11;
        group.header = text.as_mut_ptr();
        group.header_len = text.len() as i32 - 1;
        group.id = i as i32;
        SendMessageW(list, 0x1091, usize::MAX, &mut group as *mut _ as LP);
    }
    for (i, row) in rows.iter().enumerate() {
        let mut item: LVITEMW = std::mem::zeroed();
        item.mask = 0x103;
        item.iItem = i as i32;
        item.iGroupId = groups.ids[i];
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
    }
    SendMessageW(list, 0x109d, 1, 0);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[link(name = "user32")]
    extern "system" {
        fn DestroyWindow(hwnd: H) -> i32;
    }

    #[test]
    fn native_groups_contain_items() {
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: 1,
            });
            let instance = GetModuleHandleW(std::ptr::null());
            let parent = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                wide("").as_ptr(),
                0,
                0,
                0,
                500,
                400,
                0,
                0,
                instance,
                std::ptr::null_mut(),
            );
            assert_ne!(parent, 0);
            let list = CreateWindowExW(
                0,
                wide("SysListView32").as_ptr(),
                wide("").as_ptr(),
                0x40000000 | 1,
                0,
                0,
                500,
                400,
                parent,
                0,
                instance,
                std::ptr::null_mut(),
            );
            assert_ne!(list, 0);
            let groups = Groups {
                headers: vec!["A".into(), "B".into()],
                ids: vec![0, 1],
            };
            let rows = ["a", "b"].map(|s| crate::list_data::Row {
                text: [wide(s), wide(""), wide(""), wide("")],
                icon: 0,
            });
            populate(list, &groups, &rows);
            let count = SendMessageW(list, 0x1098, 0, 0);
            let enabled = SendMessageW(list, 0x10af, 0, 0);
            let items = SendMessageW(list, 0x1004, 0, 0);
            let mut item: LVITEMW = std::mem::zeroed();
            item.mask = 0x100;
            item.iItem = 1;
            let read = SendMessageW(list, 0x104b, 0, &mut item as *mut _ as LP);
            DestroyWindow(parent);
            assert_eq!(count, 2);
            assert_ne!(enabled, 0);
            assert_eq!(items, 2);
            assert_ne!(read, 0);
            assert_eq!(item.iGroupId, 1);
        }
    }
    #[test]
    fn dates_and_group_order() {
        assert_eq!(day("2024-03-01").unwrap() - day("2024-02-28").unwrap(), 2);
        assert_eq!(day("2025-03-01").unwrap() - day("2025-02-28").unwrap(), 1);
        let make = |name: &str, size| Item {
            path: name.into(),
            name: name.into(),
            dir: false,
            size,
            modified: None,
            hidden: false,
            shell_id: None,
            icon: None,
            type_name: None,
        };
        let mut items = vec![make("b", 20), make("a", 0), make("c", 30)];
        let groups = sort(&mut items, 3);
        assert_eq!(groups.ids, vec![0, 1, 1]);
        assert_eq!(
            items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
            vec!["a", "b", "c"]
        );
    }
}
