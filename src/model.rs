use std::{
    cmp::Ordering,
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    Home,
    ThisPc,
    Desktop,
    Shell(String),
    Dir(PathBuf),
    Search(PathBuf, String),
}
impl Location {
    pub fn title(&self) -> String {
        match self {
            Self::Home => "Home".into(),
            Self::ThisPc => "This PC".into(),
            Self::Desktop => "Desktop".into(),
            Self::Shell(p) => p.rsplit(['\\', '/']).next().unwrap_or(p).to_owned(),
            Self::Dir(p) => p
                .file_name()
                .unwrap_or(p.as_os_str())
                .to_string_lossy()
                .into_owned(),
            Self::Search(_, q) => format!("Search: {q}"),
        }
    }
    pub fn base(&self) -> Option<&Path> {
        match self {
            Self::Dir(p) | Self::Search(p, _) => Some(p),
            _ => None,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Item {
    pub path: PathBuf,
    pub name: String,
    pub dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub hidden: bool,
    pub shell_id: Option<String>,
    pub icon: Option<i32>,
    pub type_name: Option<String>,
}
impl Item {
    pub fn from_entry(e: fs::DirEntry) -> std::io::Result<Self> {
        let m = e.metadata()?;
        Ok(Self {
            path: e.path(),
            name: e.file_name().to_string_lossy().into_owned(),
            dir: m.is_dir(),
            size: m.len(),
            modified: m.modified().ok(),
            hidden: m.file_attributes() & 6 != 0,
            shell_id: None,
            icon: None,
            type_name: None,
        })
    }
    pub fn from_path(p: PathBuf) -> std::io::Result<Self> {
        let m = fs::metadata(&p)?;
        let name = p
            .file_name()
            .unwrap_or(p.as_os_str())
            .to_string_lossy()
            .into_owned();
        Ok(Self {
            path: p,
            name,
            dir: m.is_dir(),
            size: m.len(),
            modified: m.modified().ok(),
            hidden: m.file_attributes() & 6 != 0,
            shell_id: None,
            icon: None,
            type_name: None,
        })
    }
}
pub fn directory(
    p: &Path,
    hidden: bool,
    cancel: &std::sync::atomic::AtomicBool,
) -> std::io::Result<Vec<Item>> {
    let mut v = Vec::new();
    for e in fs::read_dir(p)? {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        if let Ok(e) = e {
            if let Ok(i) = Item::from_entry(e) {
                if hidden || !i.hidden {
                    v.push(i)
                }
            }
        }
    }
    Ok(v)
}
pub fn natural(a: &str, b: &str) -> Ordering {
    natural_lower(&a.to_lowercase(), &b.to_lowercase())
}

fn natural_lower(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (start_i, start_j) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let (mut ai, mut bj) = (start_i, start_j);
            while ai < i && a[ai] == b'0' {
                ai += 1;
            }
            while bj < j && b[bj] == b'0' {
                bj += 1;
            }
            let order = (i - ai)
                .cmp(&(j - bj))
                .then_with(|| a[ai..i].cmp(&b[bj..j]))
                .then_with(|| (i - start_i).cmp(&(j - start_j)));
            if order != Ordering::Equal {
                return order;
            }
        } else {
            let order = a[i].cmp(&b[j]);
            if order != Ordering::Equal {
                return order;
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum SortValue {
    Name,
    Date(Option<SystemTime>),
    Type(String),
    Size(u64),
}

#[derive(PartialEq, Eq)]
struct NaturalName(String);
impl Ord for NaturalName {
    fn cmp(&self, other: &Self) -> Ordering {
        natural_lower(&self.0, &other.0)
    }
}
impl PartialOrd for NaturalName {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub fn sort(items: &mut [Item], column: i32, ascending: bool) {
    items.sort_by_cached_key(|item| {
        let value = match column {
            1 => SortValue::Date(item.modified),
            2 => SortValue::Type(extension(&item.path)),
            3 => SortValue::Size(item.size),
            _ => SortValue::Name,
        };
        let within = (value, NaturalName(item.name.to_lowercase()));
        (
            std::cmp::Reverse(item.dir),
            if ascending {
                SortOrder::Ascending(within)
            } else {
                SortOrder::Descending(std::cmp::Reverse(within))
            },
        )
    });
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum SortOrder {
    Ascending((SortValue, NaturalName)),
    Descending(std::cmp::Reverse<(SortValue, NaturalName)>),
}
pub fn extension(p: &Path) -> String {
    p.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase()
}
pub fn size_text(n: u64) -> String {
    if n < 1024 {
        format!("{n} B")
    } else if n < 1024 * 1024 {
        format!("{} KB", n.div_ceil(1024))
    } else if n < 1024 * 1024 * 1024 {
        format!("{:.1} MB", n as f64 / 1048576.0)
    } else {
        format!("{:.1} GB", n as f64 / 1073741824.0)
    }
}
#[repr(C)]
struct FILETIME {
    lo: u32,
    hi: u32,
}
#[repr(C)]
#[derive(Default)]
struct SYSTEMTIME {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    millis: u16,
}
#[link(name = "kernel32")]
extern "system" {
    fn FileTimeToSystemTime(ft: *const FILETIME, st: *mut SYSTEMTIME) -> i32;
    fn SystemTimeToTzSpecificLocalTime(
        tz: *const std::ffi::c_void,
        utc: *const SYSTEMTIME,
        local: *mut SYSTEMTIME,
    ) -> i32;
}
pub fn date_text(t: Option<SystemTime>) -> String {
    let Some(t) = t else { return String::new() };
    let Ok(d) = t.duration_since(SystemTime::UNIX_EPOCH) else {
        return String::new();
    };
    let ticks = (d.as_secs() as u128 * 10_000_000
        + d.subsec_nanos() as u128 / 100
        + 116444736000000000) as u64;
    let ft = FILETIME {
        lo: ticks as u32,
        hi: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    unsafe {
        if FileTimeToSystemTime(&ft, &mut utc) == 0 {
            return String::new();
        }
        if SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) == 0 {
            local = utc;
        }
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        local.year, local.month, local.day, local.hour, local.minute
    )
}
#[derive(Clone)]
pub struct Tab {
    pub history: Vec<Location>,
    pub cursor: usize,
    pub sort_col: i32,
    pub ascending: bool,
    pub view: i32,
    pub group: i32,
    pub icon_size: i32,
}
impl Tab {
    pub fn new(l: Location) -> Self {
        Self {
            history: vec![l],
            cursor: 0,
            sort_col: 0,
            ascending: true,
            view: 1,
            group: -1,
            icon_size: 96,
        }
    }
    pub fn location(&self) -> &Location {
        &self.history[self.cursor]
    }
    pub fn go(&mut self, l: Location) {
        if self.location() == &l {
            return;
        }
        self.history.truncate(self.cursor + 1);
        self.history.push(l);
        self.cursor += 1;
    }
    pub fn back(&mut self) -> bool {
        if self.cursor == 0 {
            false
        } else {
            self.cursor -= 1;
            true
        }
    }
    pub fn forward(&mut self) -> bool {
        if self.cursor + 1 >= self.history.len() {
            false
        } else {
            self.cursor += 1;
            true
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn natural_order() {
        assert_eq!(natural("file2", "file10"), Ordering::Less);
        assert_eq!(natural("A2", "a2"), Ordering::Equal);
        assert_eq!(natural("a02", "a2"), Ordering::Greater);
    }
    #[test]
    fn history_branches() {
        let mut t = Tab::new(Location::Home);
        t.go(Location::ThisPc);
        assert!(t.back());
        t.go(Location::Dir("C:\\".into()));
        assert!(!t.forward());
    }
    #[test]
    fn sizes() {
        assert_eq!(size_text(1024), "1 KB");
        assert_eq!(size_text(0), "0 B");
    }
}
