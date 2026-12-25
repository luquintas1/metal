//! Where the bar and the dock are on each monitor, and what they leave free for the windows. The
//! side and the size of the dock can change at any time (`/config`).
use crate::look::BAR;
use crate::settings::{self, BOTTOM};
use std::sync::mpsc::channel;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use windows::Win32::Foundation::RECT;

/// Around the icons, inside the dock. The marks of the open programs are here too
pub const PAD: f32 = 9.0;
/// How deep the window of the dock is, by side: the biggest icons, grown, and their names
const DEPTH: [f32; 2] = [200.0, 400.0];

/// A monitor: where it is and its size in pixels, and how many of them are a point
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub at: (i32, i32),
    pub size: (u32, u32),
    pub scale: f64,
}

static SCREENS: OnceLock<Vec<Screen>> = OnceLock::new();

pub fn set(screens: Vec<Screen>) {
    let _ = SCREENS.set(screens);
}

/// What the dock keeps free at its side, in points. One that hides keeps nothing
fn kept() -> f32 {
    let d = settings::now().dock;
    if d.hide { 0.0 } else { d.size as f32 + 2.0 * PAD }
}

/// The part of it at the right, where the panels under the bar have to stop
pub fn right() -> f32 {
    if settings::now().dock.side == BOTTOM { 0.0 } else { kept() }
}

impl Screen {
    fn px(&self, points: f32) -> i32 {
        (points as f64 * self.scale).round() as i32
    }

    fn all(&self) -> RECT {
        RECT { left: self.at.0, top: self.at.1, right: self.at.0 + self.size.0 as i32, bottom: self.at.1 + self.size.1 as i32 }
    }

    /// Without the bar and the dock
    pub fn free(&self) -> RECT {
        let (mut r, kept) = (self.all(), self.px(kept()));
        r.top += self.px(BAR);
        if settings::now().dock.side == BOTTOM { r.bottom -= kept } else { r.right -= kept }
        r
    }

    /// The space of the bar
    pub fn bar(&self) -> RECT {
        let r = self.all();
        RECT { bottom: r.top + self.px(BAR), ..r }
    }

    /// The space of the dock, and whether it is at the bottom. Empty when it keeps none
    pub fn dock(&self) -> (RECT, bool) {
        let (r, free) = (self.all(), self.free());
        let bottom = settings::now().dock.side == BOTTOM;
        (if bottom { RECT { top: free.bottom, ..r } } else { RECT { left: free.right, ..r } }, bottom)
    }

    /// The window of the dock: more than its space, so that the icons can grow
    pub fn window(&self) -> RECT {
        let (r, side) = (self.all(), settings::now().dock.side);
        let deep = self.px(DEPTH[side]);
        if side == BOTTOM { RECT { top: r.bottom - deep, ..r } } else { RECT { left: r.right - deep, top: r.top + self.px(BAR), ..r } }
    }
}

pub fn screens() -> &'static [Screen] {
    SCREENS.get().map_or(&[], |s| s)
}

/// Runs `apply` when the space of the dock changed, after nothing has for a moment: every window
/// moves with it, and a slider would move them for each pixel
pub fn keep(apply: impl Fn() + Send + 'static) {
    let (send, asked) = channel();
    *CHANGED.lock().unwrap() = Some(send);
    let space = || screens().iter().map(Screen::dock).collect::<Vec<_>>();
    let mut old = space();
    std::thread::spawn(move || {
        while asked.recv().is_ok() {
            while asked.recv_timeout(Duration::from_millis(250)).is_ok() {}
            let new = space();
            if new != old {
                old = new;
                apply();
            }
        }
    });
}

static CHANGED: Mutex<Option<std::sync::mpsc::Sender<()>>> = Mutex::new(None);

/// The settings are others
pub fn changed() {
    if let Some(c) = CHANGED.lock().unwrap().as_ref() {
        let _ = c.send(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dock_takes_its_side() {
        let s = Screen { at: (1920, 0), size: (1920, 1080), scale: 1.0 };
        assert_eq!(s.free(), RECT { left: 1920, top: 32, right: 3840, bottom: 1080 - 66 });
        assert_eq!(s.dock(), (RECT { left: 1920, top: 1014, right: 3840, bottom: 1080 }, true));
        assert_eq!((right(), s.window().bottom, s.window().right), (0.0, 1080, 3840));
        settings::change(|s| (s.dock.side, s.dock.size) = (1, 40));
        assert_eq!(s.free(), RECT { left: 1920, top: 32, right: 3840 - 58, bottom: 1080 });
        assert_eq!((right(), s.window().top, s.window().right), (58.0, 32, 3840));
        settings::change(|s| s.dock.hide = true);
        assert_eq!((s.free().right, right()), (3840, 0.0));
        // The biggest one, grown, fits in its window with a name beside it
        let (biggest, most) = (settings::SIZE.1 as f32, 1.0 + settings::ZOOM.1 as f32 / 100.0);
        assert!(DEPTH[BOTTOM] >= 2.0 * PAD + biggest * most + 32.0, "{}", 2.0 * PAD + biggest * most);
    }
}
