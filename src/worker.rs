//! Watches the computer and publishes a new picture of it when something changes.
use crate::hub::{DockApp, Hub, Snap, Window, Wm};
use crate::search::{self, Action, Index, Item};
use crate::pins::{self, Pins};
use crate::{net, nvim, open, sys, system, taskbar, wm};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;

const HISTORY: usize = 48;

struct Pin {
    name: String,
    link: PathBuf,
    exe: String,
}

/// What the user pinned to Windows' taskbar goes first in the dock
fn pins() -> Vec<Pin> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{HSTRING, Interface};
    let Some(roaming) = std::env::var_os("APPDATA") else { return vec![] };
    let dir = Path::new(&roaming).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let mut out = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let link = e.path();
        if link.extension().is_none_or(|x| !x.eq_ignore_ascii_case("lnk")) {
            continue;
        }
        let name = link.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let target = || unsafe {
            let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            shell.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(link.as_os_str()), STGM_READ).ok()?;
            let mut path = [0u16; 1024];
            shell.GetPath(&mut path, std::ptr::null_mut(), 0).ok()?;
            let n = path.iter().position(|&c| c == 0)?;
            Some(String::from_utf16_lossy(&path[..n]))
        };
        // The link to the Explorer has no program inside
        let exe = target().filter(|t| !t.is_empty()).unwrap_or_else(|| r"C:\Windows\explorer.exe".into());
        // Uninstalled programs leave their link behind
        if Path::new(&exe).exists() {
            out.push(Pin { name, link, exe });
        }
    }
    out.sort_by_key(|p| p.name.to_lowercase());
    out
}

fn same_program(a: &str, b: &str) -> bool {
    // Some links go to a launcher of the same name, one folder above the program
    let name = |p: &str| Path::new(p).file_name().map(|n| n.to_ascii_lowercase());
    a.eq_ignore_ascii_case(b) || (name(a).is_some() && name(a) == name(b))
}

/// Pinned programs, then the others in the order they were opened
fn dock(pins: &[Pin], own: &Pins, windows: &[Window], apps: &[Item], order: &mut Vec<String>) -> Vec<DockApp> {
    // The ones that were taken away from it are like any other program
    let pins: Vec<&Pin> = pins.iter().filter(|p| !own.loose.contains(&p.exe.to_lowercase())).collect();
    let mut out: Vec<DockApp> = pins
        .iter()
        .map(|p| DockApp {
            key: p.exe.to_lowercase(),
            name: p.name.clone(),
            icon: format!("file:{}", p.link.display()),
            launch: p.link.display().to_string(),
            pinned: true,
            windows: vec![],
        })
        .collect();
    out.extend(own.mine.iter().filter(|a| !pins.iter().any(|p| p.exe.to_lowercase() == a.key)).cloned());
    for w in windows {
        if let Some(i) = pins.iter().position(|p| same_program(&p.exe, &w.exe)) {
            out[i].windows.push(w.handle);
            continue;
        }
        let key = if w.app_id.is_empty() { w.exe.to_lowercase() } else { w.app_id.to_lowercase() };
        if let Some(app) = out.iter_mut().find(|a| a.key == key) {
            app.windows.push(w.handle);
            continue;
        }
        let known = open::find(apps, &w.app_id, &w.exe);
        let id = known.and_then(|a| if let Action::App(id) = &a.action { Some(id) } else { None });
        let stem = Path::new(&w.exe).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        out.push(DockApp {
            name: known.map_or(stem, |a| a.name.clone()),
            icon: id.map_or_else(|| format!("file:{}", w.exe), |id| format!("app:{id}")),
            launch: id.map_or_else(|| w.exe.clone(), |id| format!(r"shell:AppsFolder\{id}")),
            pinned: false,
            windows: vec![w.handle],
            key,
        });
    }
    order.retain(|k| out.iter().any(|a| &a.key == k));
    for a in &out {
        if !order.contains(&a.key) {
            order.push(a.key.clone());
        }
    }
    out.sort_by_key(|a| (!a.pinned, order.iter().position(|k| *k == a.key)));
    // The order of the windows on the screen changes with every click
    out.iter_mut().for_each(|a| a.windows.sort_unstable());
    out
}

/// The dock of now, for `--dock`
#[cfg(debug_assertions)]
pub fn look() -> Vec<DockApp> {
    let windows: Vec<Window> = sys::windows(&|_| false).into_iter().map(|handle| {
        let (app_id, exe) = open::owner(HWND(handle as _));
        Window { handle, title: String::new(), app_id, exe }
    }).collect();
    dock(&pins(), &pins::now(), &windows, &search::load_apps().unwrap_or_default(), &mut vec![])
}

/// The windows of now, for `--switch`
#[cfg(debug_assertions)]
pub fn look_windows() -> Snap {
    // The ones that Metal hid are real too: they are in its file
    let saved = crate::tiler::saved();
    let windows: Vec<Window> = sys::windows(&|h| saved.iter().any(|s| s.0 == h)).into_iter().map(|handle| {
        let (app_id, exe) = open::owner(HWND(handle as _));
        Window { handle, title: sys::title(HWND(handle as _)), app_id, exe }
    }).collect();
    let dock = dock(&pins(), &pins::now(), &windows, &search::load_apps().unwrap_or_default(), &mut vec![]);
    let recent = windows.iter().map(|w| w.handle).collect();
    let wm = Wm { windows: saved.into_iter().map(|(h, space)| (h, h.to_string(), space)).collect(), ..Default::default() };
    Snap { windows, dock, recent, wm: Some(wm), ..Default::default() }
}

pub type SharedIndex = Arc<RwLock<Arc<Index>>>;

/// Names of programs and files. Files change all the time, so they are listed again now and then
pub fn index() -> SharedIndex {
    let shared = SharedIndex::default();
    let out = shared.clone();
    std::thread::spawn(move || {
        sys::init_com();
        // Programs are ready first, files take a few seconds
        let apps = || search::load_apps().unwrap_or_default();
        *out.write().unwrap() = Arc::new(Index { apps: apps(), settings: system::load(), ..Default::default() });
        loop {
            let (files, mut projects) = search::load_files(&crate::home());
            nvim::by_use(&mut projects);
            let next = Index { files, projects, apps: apps(), settings: system::load() };
            *out.write().unwrap() = Arc::new(next);
            std::thread::sleep(Duration::from_secs(600));
        }
    });
    shared
}

/// Takes metal out of the way of what is in full screen
#[derive(Default)]
pub struct Cover {
    full: Vec<(i32, i32)>,
    /// Of the windows in `Hub::handles`
    hidden: Vec<bool>,
    game: bool,
}

impl Cover {
    /// `windows` goes from the front to the back
    pub fn look(&mut self, hub: &Hub, front: isize, windows: &[isize]) {
        let full = sys::covered(front, windows);
        // Hidden, and not only behind: without `always_on_top` they would still be over a game,
        // and with anything over it a game is slower
        for (i, (monitor, window)) in hub.handles.lock().unwrap().iter().enumerate() {
            // They are not all there from the start
            // With an opening (`intro.rs`) they begin hidden
            self.hidden.resize(self.hidden.len().max(i + 1), crate::intro::planned());
            let hide = full.contains(monitor) || crate::intro::holds();
            if std::mem::replace(&mut self.hidden[i], hide) != hide {
                window.set_visible(!hide);
            }
        }
        // Any of them that is shown again or raised goes over the others, and an island behind its
        // bar looks right but never feels the mouse
        for pair in hub.bars.lock().unwrap().values() {
            if let [Some(bar), Some(island)] = *pair {
                sys::keep_under(bar, island);
            }
        }
        if full != self.full {
            crate::corners::cover(full.clone());
            self.full = full;
        }
        let game = sys::game(front);
        if std::mem::replace(&mut self.game, game) != game {
            crate::shot::game(game);
            crate::switch::game(game);
            if let Some(tell) = hub.game.lock().unwrap().as_ref() {
                let _ = tell.send(game);
            }
        }
    }
}

pub fn run(hub: Arc<Hub>, index: SharedIndex, dirty: Sender<()>, events: Receiver<()>) {
    std::thread::spawn(move || {
        sys::init_com();
        let wm_now: Arc<Mutex<Option<Wm>>> = Arc::default();
        net::run(dirty.clone());
        crate::quality::run(net::now, dirty.clone());
        crate::update::run(net::now);
        wm::follow(wm_now.clone(), dirty);
        let (mut meter, mut snap) = (sys::Meter::default(), Snap::default());
        let mut owners: HashMap<isize, (String, String)> = HashMap::new();
        let mut order = vec![];
        let mut cover = Cover::default();
        let pins = pins();
        let mut look = 0u32;
        let mut next = Instant::now();
        meter.cpu();
        loop {
            let now = Instant::now();
            if now >= next {
                next = now + Duration::from_secs(1);
                snap.cpu.push(meter.cpu());
                let extra = snap.cpu.len().saturating_sub(HISTORY);
                snap.cpu.drain(..extra);
                snap.memory = sys::memory();
                snap.memories.push(snap.memory);
                snap.memories.drain(..snap.memories.len().saturating_sub(HISTORY));
                (snap.down, snap.up) = meter.net();
                snap.volume = sys::volume();
                snap.battery = sys::battery();
                (snap.date, snap.time) = sys::clock();
                // It asks every disk
                if look % 5 == 0 && crate::settings::now().dock.trash {
                    snap.trash = sys::trash();
                }
                look = look.wrapping_add(1);
            }

            snap.net = net::now();
            snap.quality = crate::quality::now();
            snap.update = crate::update::news();
            snap.wm = wm_now.lock().unwrap().clone();
            let known = |h: isize| snap.wm.as_ref().is_some_and(|wm| wm.windows.iter().any(|w| w.0 == h));
            let handles = sys::windows(&known);
            owners.retain(|h, _| handles.contains(h));
            snap.windows = handles
                .iter()
                .map(|&handle| {
                    let (app_id, exe) = owners.entry(handle).or_insert_with(|| open::owner(HWND(handle as _))).clone();
                    Window { handle, title: sys::title(HWND(handle as _)), app_id, exe }
                })
                .collect();
            let front = sys::foreground();
            // The spotlight, a menu or the desktop: what was in use is still the one in use
            if handles.contains(&front) || !handles.contains(&snap.focused) {
                snap.focused = if handles.contains(&front) { front } else { 0 };
            }
            snap.recent.retain(|h| handles.contains(h));
            if snap.focused != 0 && snap.recent.first() != Some(&snap.focused) {
                snap.recent.retain(|h| *h != snap.focused);
                snap.recent.insert(0, snap.focused);
            }
            let apps = index.read().unwrap().clone();
            snap.dock = dock(&pins, &pins::now(), &snap.windows, &apps.apps, &mut order);

            let wanted = hub.want_taskbar.load(Ordering::Relaxed);
            if !wanted {
                taskbar::hide();
            }
            snap.taskbar = wanted;

            cover.look(&hub, front, &handles);
            hub.publish(snap.clone());

            // Until something happens, or the next second. Changes come in bursts
            if events.recv_timeout(next.saturating_duration_since(Instant::now())).is_ok() {
                std::thread::sleep(Duration::from_millis(40));
                while events.try_recv().is_ok() {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(handle: isize, exe: &str) -> Window {
        Window { handle, title: "t".into(), app_id: String::new(), exe: exe.into() }
    }

    #[test]
    fn what_was_pinned_here_stays() {
        let pins = [Pin { name: "Edge".into(), link: r"C:\p\Edge.lnk".into(), exe: r"C:\e\msedge.exe".into() }];
        let names = |own: &Pins, w: &[Window]| -> Vec<_> { dock(&pins, own, w, &[], &mut vec![]).into_iter().map(|a| (a.name, a.pinned, a.windows)).collect() };
        let (a, edge) = (window(9, r"C:\a.exe"), window(1, r"C:\e\msedge.exe"));
        let mine = dock(&[], &Pins::default(), &[a.clone()], &[], &mut vec![]);
        let own = Pins { mine: vec![DockApp { pinned: true, windows: vec![], ..mine[0].clone() }], loose: vec![r"c:\e\msedge.exe".into()] };
        assert_eq!(names(&own, &[]), [("a".into(), true, vec![])]);
        assert_eq!(names(&own, &[edge, a]), [("a".into(), true, vec![9]), ("msedge".into(), false, vec![1])]);
    }

    #[test]
    fn dock_keeps_its_order() {
        let pins = [Pin { name: "Edge".into(), link: r"C:\p\Edge.lnk".into(), exe: r"C:\e\msedge.exe".into() }];
        let mut order = vec![];
        let mut names = |w: &[Window]| -> Vec<_> { dock(&pins, &Pins::default(), w, &[], &mut order).into_iter().map(|a| (a.name, a.windows)).collect() };
        let (a, b, c) = (window(9, r"C:\a.exe"), window(2, r"C:\b.exe"), window(5, r"C:\a.exe"));
        assert_eq!(names(&[]), [("Edge".into(), vec![])]);
        assert_eq!(names(&[a.clone()]), [("Edge".into(), vec![]), ("a".into(), vec![9])]);
        // The newest window is the first Windows tells, but its icon stays at the end
        let edge = window(1, r"C:\e\1.0\msedge.exe");
        assert_eq!(names(&[b, c, a, edge]), [("Edge".into(), vec![1]), ("a".into(), vec![5, 9]), ("b".into(), vec![2])]);
    }
}
