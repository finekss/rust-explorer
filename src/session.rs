use crate::model::{Location, Tab};
use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct Session {
    pub restore: bool,
    pub locations: Vec<Location>,
    pub active: usize,
}
impl Default for Session {
    fn default() -> Self {
        Self {
            restore: true,
            locations: Vec::new(),
            active: 0,
        }
    }
}
fn encode(s: &std::ffi::OsStr) -> String {
    s.encode_wide().map(|n| format!("{n:04x}")).collect()
}
fn decode(s: &str) -> Option<OsString> {
    if s.len() % 4 != 0 || !s.is_ascii() {
        return None;
    }
    let units: Option<Vec<_>> = (0..s.len())
        .step_by(4)
        .map(|i| u16::from_str_radix(&s[i..i + 4], 16).ok())
        .collect();
    let units = units?;
    if units.contains(&0) {
        return None;
    }
    Some(OsString::from_wide(&units))
}
fn encode_location(loc: &Location) -> String {
    match loc {
        Location::Home => "H".into(),
        Location::ThisPc => "P".into(),
        Location::Desktop => "D".into(),
        Location::Dir(p) => format!("F\t{}", encode(p.as_os_str())),
        Location::Shell(p) => format!("S\t{}", encode(p.as_ref())),
        Location::Search(p, q) => format!("Q\t{}\t{}", encode(p.as_os_str()), encode(q.as_ref())),
    }
}
fn decode_location(line: &str) -> Option<Location> {
    let mut parts = line.split('\t');
    let kind = parts.next()?;
    match kind {
        "H" => Some(Location::Home),
        "P" => Some(Location::ThisPc),
        "D" => Some(Location::Desktop),
        "F" | "Q" => {
            let path = PathBuf::from(decode(parts.next()?)?);
            if !path.is_absolute() {
                return None;
            }
            if kind == "F" {
                Some(Location::Dir(path))
            } else {
                Some(Location::Search(
                    path,
                    decode(parts.next()?)?.to_string_lossy().into_owned(),
                ))
            }
        }
        "S" => {
            let s = decode(parts.next()?)?.to_string_lossy().into_owned();
            if s.is_empty() {
                None
            } else {
                Some(Location::Shell(s))
            }
        }
        _ => None,
    }
}
pub fn load(path: Option<&Path>) -> Session {
    let Some(text) = path.and_then(|p| std::fs::read_to_string(p).ok()) else {
        return Session::default();
    };
    let mut lines = text.lines();
    if lines.next() != Some("v1") {
        return Session::default();
    }
    let restore = lines.next().unwrap_or("1") == "1";
    let active = lines.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let locations: Vec<_> = lines.take(32).filter_map(decode_location).collect();
    Session {
        restore,
        active: active.min(locations.len().saturating_sub(1)),
        locations,
    }
}
pub fn save(path: Option<&Path>, restore: bool, tabs: &[Tab], active: usize) {
    let Some(path) = path else { return };
    let mut text = format!(
        "v1\n{}\n{}\n",
        u8::from(restore),
        if restore { active } else { 0 }
    );
    if restore {
        for tab in tabs.iter().take(32) {
            text.push_str(&encode_location(tab.location()));
            text.push('\n');
        }
    }
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    let _ = std::fs::write(path, text);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locations_round_trip_and_reject_relative_paths() {
        let locations = [
            Location::Home,
            Location::ThisPc,
            Location::Desktop,
            Location::Dir("C:\\Example\\日本語".into()),
            Location::Shell("::{example}".into()),
            Location::Search("C:\\Example".into(), "a\tb\nc".into()),
        ];
        for loc in locations {
            assert_eq!(decode_location(&encode_location(&loc)), Some(loc));
        }
        assert!(decode_location("F\t0061").is_none());
        assert!(decode_location("F\tzzzz").is_none());
    }
}
