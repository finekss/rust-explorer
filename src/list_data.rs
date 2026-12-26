use crate::win::*;
use std::cell::RefCell;
pub struct Row {
    pub text: [Vec<u16>; 4],
    pub icon: i32,
}
thread_local! {static ROWS:RefCell<Vec<Row>>=const {RefCell::new(Vec::new())};}
pub fn replace(rows: Vec<Row>) {
    ROWS.with(|r| *r.borrow_mut() = rows);
}
pub unsafe fn display(l: LP) {
    let n = &mut *(l as *mut NMLVDISPINFOW);
    if n.item.iItem < 0 || n.item.iSubItem < 0 {
        return;
    }
    ROWS.with(|rows| {
        let rows = rows.borrow();
        let Some(row) = rows.get(n.item.iItem as usize) else {
            return;
        };
        if n.item.mask & 2 != 0 {
            n.item.iImage = row.icon;
        }
        if n.item.mask & 1 != 0 && !n.item.pszText.is_null() && n.item.cchTextMax > 0 {
            if let Some(text) = row.text.get(n.item.iSubItem as usize) {
                let count = text
                    .len()
                    .saturating_sub(1)
                    .min(n.item.cchTextMax as usize - 1);
                std::ptr::copy_nonoverlapping(text.as_ptr(), n.item.pszText, count);
                *n.item.pszText.add(count) = 0;
            }
        }
    });
}
