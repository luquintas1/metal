//! What was pinned to the dock, or taken from it, with its own menu. What is pinned to Windows'
//! taskbar comes first, and this goes over it. It is kept in `metal-dock.json`.
use crate::hub::DockApp;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pins {
    /// Without their windows
    pub mine: Vec<DockApp>,
    /// Keys of what Windows has pinned and the dock should not
    pub loose: Vec<String>,
}

static NOW: Mutex<Option<Pins>> = Mutex::new(None);

fn file() -> PathBuf {
    crate::folder().join("metal-dock.json")
}

pub fn now() -> Pins {
    NOW.lock().unwrap().get_or_insert_with(|| load(&file())).clone()
}

/// Pins a program, or lets it go
pub fn toggle(app: &DockApp) {
    let new = {
        let mut now = NOW.lock().unwrap();
        let pins = now.get_or_insert_with(|| load(&file()));
        pins.toggle(app);
        pins.clone()
    };
    save(&file(), &new);
    crate::taskbar::nudge();
}

impl Pins {
    fn toggle(&mut self, app: &DockApp) {
        if !app.pinned {
            // It may only have been taken away before
            let old = self.loose.len();
            self.loose.retain(|k| *k != app.key);
            if self.loose.len() == old {
                self.mine.push(DockApp { pinned: true, windows: vec![], ..app.clone() });
            }
        } else if self.mine.iter().any(|a| a.key == app.key) {
            self.mine.retain(|a| a.key != app.key);
        } else {
            self.loose.push(app.key.clone());
        }
    }
}

fn load(file: &Path) -> Pins {
    let all: Value = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_default();
    let list = |key: &str| all[key].as_array().cloned().unwrap_or_default();
    let app = |v: &Value| {
        let text = |k: &str| v[k].as_str().map(str::to_string);
        Some(DockApp { key: text("key")?, name: text("name")?, icon: text("icon")?, launch: text("launch")?, pinned: true, windows: vec![] })
    };
    Pins { mine: list("pinned").iter().filter_map(app).collect(), loose: list("loose").iter().filter_map(|v| v.as_str().map(str::to_string)).collect() }
}

fn save(file: &Path, pins: &Pins) {
    let mine: Vec<Value> = pins.mine.iter().map(|a| json!({ "key": a.key, "name": a.name, "icon": a.icon, "launch": a.launch })).collect();
    let text = serde_json::to_string_pretty(&json!({ "pinned": mine, "loose": pins.loose })).unwrap_or_default();
    let _ = std::fs::write(file, text + "\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_come_and_go() {
        let app = |key: &str, pinned| DockApp { key: key.into(), name: key.into(), icon: "file:x".into(), launch: "x".into(), pinned, windows: vec![4] };
        let mut p = Pins::default();
        p.toggle(&app("mine", false));
        p.toggle(&app("windows", true));
        assert_eq!((p.mine.len(), p.mine[0].windows.len(), p.loose.as_slice()), (1, 0, ["windows".to_string()].as_slice()));
        let file = std::env::temp_dir().join(format!("metal-dock-{}.json", std::process::id()));
        save(&file, &p);
        assert_eq!(load(&file), p);
        std::fs::write(&file, "{ broken").unwrap();
        assert_eq!(load(&file), Pins::default());
        std::fs::remove_file(file).unwrap();
        p.toggle(&app("mine", true));
        p.toggle(&app("windows", false));
        assert_eq!(p, Pins::default());
    }
}
