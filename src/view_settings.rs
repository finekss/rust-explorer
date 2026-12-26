use crate::model::{Location, Tab};
use std::{collections::HashMap, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub mode: i32,
    pub column: i32,
    pub ascending: bool,
    pub group: i32,
    pub icon_size: i32,
}

impl Default for View {
    fn default() -> Self {
        Self {
            mode: 1,
            column: 0,
            ascending: true,
            group: -1,
            icon_size: 96,
        }
    }
}

fn key(loc: &Location) -> Option<String> {
    let value = match loc {
        Location::Home => "home".into(),
        Location::ThisPc => "pc".into(),
        Location::Desktop => "desktop".into(),
        Location::Dir(p) => format!("dir:{}", p.to_string_lossy().to_lowercase()),
        Location::Shell(p) => format!("shell:{}", p.to_lowercase()),
        Location::Search(..) => return None,
    };
    Some(
        value
            .as_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    )
}

pub struct Views {
    path: Option<std::path::PathBuf>,
    values: HashMap<String, View>,
}

impl Views {
    pub fn load(path: Option<std::path::PathBuf>) -> Self {
        let text = path
            .as_deref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default();
        let values = text
            .lines()
            .filter_map(|line| {
                let mut fields = line.split('\t');
                let key = fields.next()?.to_owned();
                let mode = fields.next()?.parse().ok()?;
                let column = fields.next()?.parse().ok()?;
                let ascending = fields.next()?.parse().ok()?;
                let group = fields
                    .next()
                    .and_then(|v| v.parse::<i32>().ok())
                    .filter(|v| (-1..=3).contains(v))
                    .unwrap_or(-1);
                let icon_size = fields
                    .next()
                    .and_then(|v| v.parse::<i32>().ok())
                    .filter(|v| matches!(v, 48 | 96 | 256))
                    .unwrap_or(96);
                if !(0..=5).contains(&mode) || !(0..=3).contains(&column) {
                    return None;
                }
                Some((
                    key,
                    View {
                        mode,
                        column,
                        ascending,
                        group,
                        icon_size,
                    },
                ))
            })
            .collect();
        Self { path, values }
    }
    pub fn get(&self, loc: &Location) -> View {
        key(loc)
            .and_then(|k| self.values.get(&k).copied())
            .unwrap_or_default()
    }
    pub fn save(&mut self, tab: &Tab) {
        let Some(k) = key(tab.location()) else { return };
        let view = View {
            mode: tab.view,
            column: tab.sort_col,
            ascending: tab.ascending,
            group: tab.group,
            icon_size: tab.icon_size,
        };
        if self.values.insert(k, view) == Some(view) {
            return;
        }
        let Some(path) = self.path.as_deref() else {
            return;
        };
        if let Some(parent) = path.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                return;
            }
        }
        let text = self
            .values
            .iter()
            .map(|(key, v)| {
                format!(
                    "{key}\t{}\t{}\t{}\t{}\t{}",
                    v.mode, v.column, v.ascending, v.group, v.icon_size
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let _ = write_views(path, &text);
    }
}

fn write_views(path: &Path, text: &str) -> std::io::Result<()> {
    std::fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grouping_and_icon_size_survive_reload() {
        let path = std::env::temp_dir().join(format!(
            "rust-explorer-view-{}-{}.txt",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut views = Views::load(Some(path.clone()));
        let mut tab = Tab::new(Location::Dir("C:\\Example".into()));
        tab.group = 2;
        tab.icon_size = 256;
        tab.view = 5;
        views.save(&tab);
        let restored = Views::load(Some(path.clone())).get(tab.location());
        let _ = std::fs::remove_file(path);
        assert_eq!(restored.group, 2);
        assert_eq!(restored.icon_size, 256);
        assert_eq!(restored.mode, 5);
    }
    #[test]
    fn views_are_scoped_to_locations() {
        let mut views = Views::load(None);
        let mut tab = Tab::new(Location::Dir("C:\\Example".into()));
        tab.view = 0;
        tab.sort_col = 2;
        views.save(&tab);
        assert_eq!(views.get(&Location::Dir("c:\\example".into())).column, 2);
        assert_eq!(views.get(&Location::ThisPc), View::default());
        assert_eq!(
            views.get(&Location::Search("C:\\".into(), "x".into())),
            View::default()
        );
    }
}
