//! What the bar, the dock and the spotlight know about the computer: one picture of it, replaced
//! by the worker (`worker.rs`) and read by every window.
use rune::{Pixels, Waker, WindowHandle};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Workspace {
    pub name: String,
    pub focused: bool,
    pub shown: bool,
    pub used: bool,
    pub monitor: (i32, i32),
}

/// The window manager, when it is on
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wm {
    pub workspaces: Vec<Workspace>,
    pub mode: String,
    pub paused: bool,
    /// Its windows: (handle, id, workspace)
    pub windows: Vec<(isize, String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub handle: isize,
    pub title: String,
    pub app_id: String,
    pub exe: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DockApp {
    pub key: String,
    pub name: String,
    pub icon: String,
    pub launch: String, // What ShellExecute opens
    pub pinned: bool,
    pub windows: Vec<isize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snap {
    pub cpu: Vec<f32>, // 0 to 1, the newest at the end
    pub memory: f32,
    pub memories: Vec<f32>, // The same, as `cpu`
    pub down: u64, // Bytes per second
    pub up: u64,
    pub net: crate::net::Net,
    pub quality: Option<crate::quality::Quality>, // Of the internet. `None`: not known
    pub volume: Option<(u32, bool)>, // Percent, muted
    pub battery: Option<(u32, bool)>, // Percent, charging
    pub date: String,
    pub time: String,
    pub focused: isize,
    pub wm: Option<Wm>,
    pub windows: Vec<Window>,
    pub dock: Vec<DockApp>,
    pub taskbar: bool, // Windows' own is on the screen
    pub recent: Vec<isize>, // Windows, the last one used first
    pub trash: bool, // There is something in it
    pub privacy: crate::privacy::Look, // Who uses the microphone and the camera. Always the current one too
    pub recording: Option<u64>, // For how many seconds. Always the current one too
    pub notices: u32, // Notifications that came since the user last looked at them. Always the current one too
    pub island: f32, // Room for it in the middle of the bar, in points. Also always the current one
    pub settings: crate::settings::Settings, // Always the current ones, whatever is published
    pub update: Option<String>, // A version that is newer than this one
}

impl Snap {
    /// These windows, the last one used first
    pub fn by_use(&self, windows: &[isize]) -> Vec<isize> {
        let mut out = windows.to_vec();
        out.sort_by_key(|h| self.recent.iter().position(|r| r == h).unwrap_or(usize::MAX));
        out
    }

    pub fn title(&self) -> &str {
        self.windows.iter().find(|w| w.handle == self.focused).map_or("", |w| &w.title)
    }
}

type Icon = Option<Pixels>;

#[derive(Default)]
pub struct Hub {
    snap: Mutex<Arc<Snap>>,
    version: AtomicU64,
    wakers: Mutex<Vec<Waker>>,
    icons: Mutex<HashMap<String, Icon>>,
    icons_ready: AtomicU64,
    ask: Mutex<Option<std::sync::mpsc::Sender<String>>>,
    /// The bars and docks of each monitor, to go away while something is in full screen there
    pub handles: Mutex<Vec<((i32, i32), WindowHandle)>>,
    /// The bar and the island of each monitor, that has to stay over it. As Windows knows them: only
    /// the thread of the windows can ask a `WindowHandle` for that
    pub bars: Mutex<HashMap<(i32, i32), [Option<isize>; 2]>>,
    /// Hears when a game takes the whole screen, and when it is over
    pub game: Mutex<Option<std::sync::mpsc::Sender<bool>>>,
    /// Whether the user asked to see Windows' taskbar
    pub want_taskbar: AtomicBool,
    island: AtomicU32,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Hub {
    pub fn snap(&self) -> Arc<Snap> {
        lock(&self.snap).clone()
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    /// How many icons have arrived
    pub fn icons_ready(&self) -> u64 {
        self.icons_ready.load(Ordering::Acquire)
    }

    /// Draws everything again if the settings are not the ones it was drawn with
    pub fn restyle(&self) {
        self.publish((*self.snap()).clone());
    }

    /// The closed island has another width
    pub fn widen(&self, island: f32) {
        if self.island.swap(island as u32, Ordering::Relaxed) != island as u32 {
            self.restyle();
        }
    }

    pub fn publish(&self, mut snap: Snap) {
        snap.settings = crate::settings::now();
        snap.island = if snap.settings.island { self.island.load(Ordering::Relaxed) as f32 } else { 0.0 };
        {
            let mut old = lock(&self.snap);
            // Read with the lock: an older one that came later would say muted of an open microphone
            snap.privacy = crate::privacy::seen(snap.settings.privacy);
            snap.recording = crate::record::seconds();
            snap.notices = crate::toasts::fresh();
            if **old == snap {
                return;
            }
            *old = Arc::new(snap);
        }
        self.changed();
    }

    fn changed(&self) {
        self.version.fetch_add(1, Ordering::Release);
        for wake in lock(&self.wakers).iter() {
            wake();
        }
    }

    pub fn listen(&self, waker: Waker) {
        lock(&self.wakers).push(waker);
    }

    /// The icon if it is ready. The first time it is asked from Windows, in another thread
    pub fn icon(&self, key: &str) -> Icon {
        let mut icons = lock(&self.icons);
        if let Some(icon) = icons.get(key) {
            return icon.clone();
        }
        if let Some(ask) = lock(&self.ask).as_ref() {
            icons.insert(key.to_string(), None);
            let _ = ask.send(key.to_string());
        }
        None
    }

    pub fn load_icons(self: &Arc<Self>, load: fn(&str) -> Icon) {
        let (ask, asked) = std::sync::mpsc::channel::<String>();
        *lock(&self.ask) = Some(ask);
        let hub = self.clone();
        std::thread::spawn(move || {
            crate::sys::init_com();
            for key in asked {
                if let Some(icon) = load(&key) {
                    lock(&hub.icons).insert(key, Some(icon));
                    hub.icons_ready.fetch_add(1, Ordering::Release);
                    hub.changed();
                }
            }
        });
    }
}
