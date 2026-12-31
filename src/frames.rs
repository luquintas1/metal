//! Round corners for every window, and the liquid metal around the one in use. Windows 10 can do
//! neither, so both are drawn over them: each corner is a tiny picture of what is behind the
//! window, and the metal is one window with an empty middle. All of them let clicks through.
//! When a maximized window is behind the tiled ones, a plain one goes between them, so the space
//! around the tiles is the desktop and not that window.
use crate::corners::{self, mask};
use crate::look::*;
use crate::metal::{Flow, bright};
use crate::sys;
use rune::{Cx, El, Tx, Waker, el};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmFlush, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

// By hand: the crate has it in a feature that would build all of Rune again
#[link(name = "user32")]
unsafe extern "system" {
    fn PrintWindow(hwnd: HWND, dc: HDC, flags: u32) -> BOOL;
}

/// How far the metal goes out of the window. The free space around it is 8
const OUT: i32 = 4;
pub const TITLE: &str = "Metal focus";

/// Tells the window with the metal that the focus changed
#[derive(Default)]
pub struct Focus {
    changes: AtomicU64,
    waker: Mutex<Option<Waker>>,
}

pub struct Ring {
    pub focus: Arc<Focus>,
    pub flow: Flow,
    pub seen: u64,
}

pub fn setup(s: &mut Ring, waker: Waker) {
    *s.focus.waker.lock().unwrap() = Some(waker);
}

pub fn poll(s: &mut Ring, _: f64, _: &mut Tx) -> bool {
    let changes = s.focus.changes.load(Ordering::Acquire);
    let new = std::mem::replace(&mut s.seen, changes) != changes;
    if new {
        s.flow.stir();
    }
    new
}

pub fn view(_: &Ring, _: &mut Cx<Ring>) -> El {
    // One more than what is outside, so nothing shows between the metal and the window
    let metal = bright(OUT as f32 + 1.0, 240.0).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    // A thin line of plain color where it touches the window, that no reflection can hide
    let n = Some(OUT as f32 - 0.5);
    let line = el().pin(n, n, n, n).radius(radius() + 0.5).border(1.5, accent());
    el().w_full().h_full().child(metal.radius(radius() + OUT as f32)).child(line)
}

impl Focus {
    fn tell(&self) {
        self.changes.fetch_add(1, Ordering::Release);
        if let Some(wake) = self.waker.lock().unwrap().as_ref() {
            wake();
        }
    }

    /// The settings are others: the metal and the corners have to be drawn again
    pub fn restyle(&self) {
        DIRTY.store(true, Ordering::Relaxed);
        self.tell();
    }
}

static DIRTY: AtomicBool = AtomicBool::new(true);

/// Something changed that Windows doesn't tell
pub fn look() {
    DIRTY.store(true, Ordering::Relaxed);
}

/// A window as its program draws it, also what the graphics card does (2)
pub fn print(window: HWND, dc: HDC) -> bool {
    unsafe { PrintWindow(window, dc, 2) }.as_bool()
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    // The mouse and the text cursor also send these all the time, and so do buttons
    if object == OBJID_WINDOW.0 && child == 0 && unsafe { GetAncestor(hwnd, GA_ROOT) } == hwnd {
        DIRTY.store(true, Ordering::Relaxed);
    }
}

/// What the desktop looks like behind the windows
struct Desktop {
    dc: HDC,
    origin: (i32, i32),
    paper: Vec<u16>,
    color: u32, // 0x00bbggrr
}

impl Desktop {
    fn chosen() -> (Vec<u16>, u32) {
        let mut path = [0u16; 260];
        let _ = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, 260, Some(path.as_mut_ptr() as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        (path.into_iter().take_while(|c| *c != 0).collect(), unsafe { GetSysColor(COLOR_BACKGROUND) })
    }

    fn new() -> Self {
        let (paper, color) = Self::chosen();
        let mut out = Desktop { dc: HDC::default(), origin: (0, 0), paper, color };
        if out.paper.is_empty() {
            return out;
        }
        unsafe {
            if let Ok(h) = FindWindowW(w!("Progman"), None) {
                let mut r = RECT::default();
                let _ = GetWindowRect(h, &mut r);
                let screen = GetDC(None);
                let dc = CreateCompatibleDC(screen);
                let bitmap = CreateCompatibleBitmap(screen, r.right - r.left, r.bottom - r.top);
                ReleaseDC(None, screen);
                SelectObject(dc, bitmap);
                // 2: also what the graphics card draws
                if PrintWindow(h, dc, 2).as_bool() {
                    (out.dc, out.origin) = (dc, (r.left, r.top));
                }
                let _ = DeleteObject(bitmap); // Goes away together with the DC
            }
        }
        out
    }

    fn share(&self) {
        *PICTURE.lock().unwrap() = (self.dc.0 as isize, self.origin, self.color);
        corners::restyle(); // Some of them show it
    }

    fn at(&self, x: i32, y: i32) -> [u8; 3] {
        let _alone = PICTURE.lock().unwrap(); // Only one thread at a time can look at it
        let mut c = self.color;
        if !self.dc.is_invalid() {
            let found = unsafe { GetPixel(self.dc, x - self.origin.0, y - self.origin.1) }.0;
            c = if found == CLR_INVALID { c } else { found };
        }
        [c as u8, (c >> 8) as u8, (c >> 16) as u8]
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        if !self.dc.is_invalid() {
            let _ = unsafe { DeleteDC(self.dc) };
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Seen {
    hwnd: isize,
    rect: RECT,
    whole: bool, // Maximized or in full screen
}

fn frame(hwnd: isize) -> Seen {
    let h = HWND(hwnd as _);
    let mut rect = RECT::default();
    let whole = unsafe {
        let _ = DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut rect as *mut _ as _, size_of::<RECT>() as u32);
        IsZoomed(h).as_bool() || sys::full_screen(hwnd).is_some()
    };
    Seen { hwnd, rect, whole }
}

fn inside(r: &RECT, x: i32, y: i32) -> bool {
    (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
}

/// The first maximized window in `area`, when the ones before it fill that area like tiles do. A
/// small window over a maximized one is a dialog: there both have to be seen
fn covered(windows: &[Seen], area: &RECT) -> Option<usize> {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    let first = windows.iter().position(|x| x.whole && inside(&x.rect, area.left + w / 2, area.top + h / 2))?;
    const N: i32 = 20;
    let spots = (0..N * N).map(|i| (area.left + w * (2 * (i % N) + 1) / (2 * N), area.top + h * (2 * (i / N) + 1) / (2 * N)));
    let filled = spots.filter(|&(x, y)| windows[..first].iter().any(|b| inside(&b.rect, x, y))).count();
    (filled as i32 * 10 >= N * N * 8).then_some(first)
}

/// The corners to draw, as (window, right, bottom). `windows` goes from the front to the back. A
/// corner with another window behind stays square: there the desktop would be the wrong picture.
/// `plain`: the areas that have the plain window, and the first one that it covers
fn wanted(windows: &[Seen], radius: i32, plain: &[(RECT, usize)]) -> Vec<(usize, bool, bool)> {
    let mut out = vec![];
    for (i, a) in windows.iter().enumerate() {
        let r = a.rect;
        if a.whole || r.right - r.left < radius * 3 || r.bottom - r.top < radius * 3 {
            continue;
        }
        for (right, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
            let (x, y) = (if right { r.right - 1 } else { r.left }, if bottom { r.bottom - 1 } else { r.top });
            let end = plain.iter().find(|p| inside(&p.0, x, y)).map_or(windows.len(), |p| p.1.max(i + 1));
            if !windows[i + 1..end].iter().any(|b| inside(&b.rect, x, y)) {
                out.push((i, right, bottom));
            }
        }
    }
    out
}

/// Puts `h` right over `under`, unless only ours are between them already
fn over(h: HWND, under: HWND) -> Option<HWND> {
    unsafe {
        let mut above = GetWindow(under, GW_HWNDPREV).unwrap_or_default();
        let next = above;
        for _ in 0..6 {
            if above == h {
                return None;
            }
            above = GetWindow(above, GW_HWNDPREV).unwrap_or_default();
        }
        Some(if next.is_invalid() { HWND_TOP } else { next })
    }
}

/// The color of the desktop at a point of the screen
pub fn behind(x: i32, y: i32) -> [u8; 3] {
    let (dc, origin, color) = *PICTURE.lock().unwrap();
    let found = if dc == 0 { CLR_INVALID } else { unsafe { GetPixel(HDC(dc as _), x - origin.0, y - origin.1) }.0 };
    let c = if found == CLR_INVALID { color } else { found };
    [c as u8, (c >> 8) as u8, (c >> 16) as u8]
}

/// For the trials, that do not run all of this
#[cfg(debug_assertions)]
pub fn pretend() {
    let desktop = Desktop::new();
    desktop.share();
    std::mem::forget(desktop);
}

static PICTURE: Mutex<(isize, (i32, i32), u32)> = Mutex::new((0, (0, 0), 0));

/// The desktop, wherever the window is. Also what `slide.rs` puts behind the windows that glide
pub unsafe extern "system" fn plain_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if m != WM_ERASEBKGND {
            return DefWindowProcW(h, m, w, l);
        }
        let (dc, mut r, mut at) = (HDC(w.0 as _), RECT::default(), RECT::default());
        let _ = GetClientRect(h, &mut r);
        let _ = GetWindowRect(h, &mut at);
        let shared = PICTURE.lock().unwrap();
        let (from, origin, color) = *shared;
        if from == 0 {
            let brush = CreateSolidBrush(COLORREF(color));
            FillRect(dc, &r, brush);
            let _ = DeleteObject(brush);
        } else {
            let _ = BitBlt(dc, 0, 0, r.right, r.bottom, HDC(from as _), at.left - origin.0, at.top - origin.1, SRCCOPY);
        }
        LRESULT(1)
    }
}

/// Hidden until it is needed. It takes the clicks, as they are not for the window behind
fn plain_window(r: &RECT) -> HWND {
    unsafe {
        let class = w!("MetalPlain");
        // Only the first time does something
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain_proc), lpszClassName: class, ..Default::default() });
        CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, None, WS_POPUP, r.left, r.top, r.right - r.left, r.bottom - r.top, None, None, None, None)
            .unwrap_or_default()
    }
}

struct Plain {
    hwnd: HWND,
    area: RECT,
    over: isize, // The window it is over, 0 while hidden
}

struct Corner {
    hwnd: HWND,
    at: Option<(i32, i32)>, // Nowhere while hidden
}

/// The metal on its way from one window to the next
struct Glide {
    from: RECT,
    start: Instant,
    sent: RECT, // The last place that was asked for the metal's window
    asked: Instant,
}

impl Glide {
    /// Where the metal is by now, when it goes to `to`
    fn at(&self, to: RECT) -> RECT {
        between(self.from, to, self.start.elapsed().as_secs_f32() / RING.as_secs_f32())
    }
}

/// `t` goes from 0 to 1. Most of the way is done at the start
fn between(a: RECT, b: RECT, t: f32) -> RECT {
    let k = 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3);
    let mix = |a: i32, b: i32| a + ((b - a) as f32 * k).round() as i32;
    RECT { left: mix(a.left, b.left), top: mix(a.top, b.top), right: mix(a.right, b.right), bottom: mix(a.bottom, b.bottom) }
}

/// Whether the metal can glide from window `old`, where it is around `from`, to one at `to`. If the
/// old one has left the screen (closed, minimized, or in another workspace) there is nothing to
/// come from, and between monitors it would fly over the bar and the dock
fn glides(windows: &[Seen], old: isize, from: &RECT, to: &RECT, areas: &[RECT]) -> bool {
    let area = |r: &RECT| areas.iter().position(|a| inside(a, (r.left + r.right) / 2, (r.top + r.bottom) / 2));
    from != to && windows.iter().any(|w| w.hwnd == old && !w.whole) && area(from).is_some() && area(from) == area(to)
}

/// What Windows calls "Show animations in Windows". Rune follows the same one
pub fn animations() -> bool {
    let mut on = BOOL(1);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    on.as_bool()
}

struct Frames {
    radius: i32,
    mask: Vec<u8>,
    desktop: Desktop,
    corners: HashMap<(isize, bool, bool), Corner>,
    spare: Vec<HWND>,
    plain: Vec<Plain>,
    ring: HWND,
    ring_at: Option<RECT>, // Of the window it is around, also while it is still on its way
    glide: Option<Glide>,
    areas: Vec<RECT>,
    focused: isize,
    focus: Arc<Focus>,
}

/// The part of each monitor without the bar and the dock
fn free() -> Vec<RECT> {
    crate::place::screens().iter().map(|s| s.free()).collect()
}

impl Frames {
    /// The dock may have moved
    fn fit(&mut self, areas: Vec<RECT>) {
        if areas == self.areas {
            return;
        }
        for p in &mut self.plain {
            let Some(r) = self.areas.iter().position(|a| *a == p.area).map(|i| areas[i]) else { continue };
            p.area = r;
            unsafe {
                let _ = SetWindowPos(p.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOZORDER);
                let _ = InvalidateRect(p.hwnd, None, true);
            }
        }
        self.areas = areas;
    }

    fn update(&mut self) {
        let windows: Vec<Seen> = sys::windows(&|_| false).into_iter().filter(|&h| !unsafe { IsIconic(HWND(h as _)) }.as_bool() && !crate::melt::holds(h)).map(frame).collect();
        let mut plain = vec![];
        for p in &mut self.plain {
            let Some(i) = covered(&windows, &p.area) else {
                if std::mem::take(&mut p.over) != 0 {
                    let _ = unsafe { ShowWindow(p.hwnd, SW_HIDE) };
                }
                continue;
            };
            plain.push((p.area, i));
            let place = over(p.hwnd, HWND(windows[i].hwnd as _));
            if std::mem::replace(&mut p.over, windows[i].hwnd) == 0 || place.is_some() {
                let _ = unsafe { SetWindowPos(p.hwnd, place.unwrap_or_default(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW) };
            }
        }
        let list = if self.radius > 0 { wanted(&windows, self.radius, &plain) } else { vec![] };
        let keep: Vec<_> = list.iter().map(|&(i, r, b)| (windows[i].hwnd, r, b)).collect();
        let gone: Vec<_> = self.corners.keys().filter(|k| !keep.contains(k)).copied().collect();
        for k in gone {
            let c = self.corners.remove(&k).unwrap();
            let _ = unsafe { ShowWindow(c.hwnd, SW_HIDE) };
            self.spare.push(c.hwnd);
        }
        for (&(i, right, bottom), key) in list.iter().zip(&keep) {
            let r = windows[i].rect;
            let at = (if right { r.right - self.radius } else { r.left }, if bottom { r.bottom - self.radius } else { r.top });
            if !self.corners.contains_key(key) {
                let Some(hwnd) = self.spare.pop().or_else(|| corners::window(false)) else { continue };
                self.corners.insert(*key, Corner { hwnd, at: None });
            }
            let c = self.corners.get_mut(key).unwrap();
            let hidden = c.at.is_none();
            if c.at != Some(at) {
                corners::draw(c.hwnd, at, self.radius, &self.mask, (right, bottom), |x, y| self.desktop.at(at.0 + x, at.1 + y));
                c.at = Some(at);
            }
            let place = over(c.hwnd, HWND(windows[i].hwnd as _));
            if hidden || place.is_some() {
                let _ = unsafe { SetWindowPos(c.hwnd, place.unwrap_or_default(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW) };
            }
        }
        self.circle(&windows);
    }

    /// The metal around the window in use. One that takes the whole screen doesn't need it
    fn circle(&mut self, windows: &[Seen]) {
        if self.ring.is_invalid() || !unsafe { IsWindow(self.ring) }.as_bool() {
            self.ring = find_ring();
            self.ring_at = None;
            self.glide = None;
        }
        if self.ring.is_invalid() {
            return;
        }
        let front = sys::foreground();
        let to = windows.iter().find(|x| x.hwnd == front && !x.whole);
        let flags = SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        let Some(to) = to else {
            self.glide = None;
            if self.ring_at.take().is_some() || self.focused != 0 {
                self.focused = 0;
                let _ = unsafe { SetWindowPos(self.ring, None, -32000, -32000, 0, 0, flags | SWP_NOSIZE | SWP_NOZORDER) };
            }
            return;
        };
        if self.focused != to.hwnd {
            let from = self.ring_at.map(|r| self.glide.as_ref().map_or(r, |g| g.at(r)));
            let from = from.filter(|r| !RING.is_zero() && glides(windows, self.focused, r, &to.rect, &self.areas) && animations());
            if self.glide.take().is_some() && from.is_none() {
                self.ring_at = None; // It was left halfway: put it in its place even if that is the same
            }
            self.glide = from.map(|from| Glide { from, start: Instant::now(), sent: from, asked: Instant::now() });
        } else if self.ring_at != Some(to.rect) {
            // The window itself is moving: stay with it
            self.glide = None;
        }
        // Over the corners, that are right over the window
        let place = over(self.ring, HWND(to.hwnd as _));
        if self.ring_at != Some(to.rect) || place.is_some() {
            let at = self.glide.as_ref().map_or(to.rect, |g| g.at(to.rect));
            self.put(at, place);
            self.ring_at = Some(to.rect);
        }
        if std::mem::replace(&mut self.focused, to.hwnd) != to.hwnd {
            self.focus.tell();
        }
    }
}

impl Frames {
    /// Puts the metal around `r`, and over `place` when it has to change
    fn put(&mut self, r: RECT, place: Option<HWND>) {
        let flags = SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS | if place.is_some() { SET_WINDOW_POS_FLAGS(0) } else { SWP_NOZORDER };
        let sent = RECT { left: r.left - OUT, top: r.top - OUT, right: r.right + OUT, bottom: r.bottom + OUT };
        let _ = unsafe { SetWindowPos(self.ring, place.unwrap_or_default(), sent.left, sent.top, sent.right - sent.left, sent.bottom - sent.top, flags) };
        if let Some(g) = &mut self.glide {
            (g.sent, g.asked) = (sent, Instant::now());
        }
    }

    /// The next step of the metal to its new window
    fn step(&mut self) {
        let (Some(g), Some(to)) = (&self.glide, self.ring_at) else { return };
        if g.start.elapsed() >= RING {
            self.glide = None;
            return self.put(to, None);
        }
        // Rune moves its windows in its own thread. While that one is busy, more steps would only
        // wait in a line, and the metal would arrive late
        let mut now = RECT::default();
        let _ = unsafe { GetWindowRect(self.ring, &mut now) };
        if now == g.sent || g.asked.elapsed() > Duration::from_millis(40) {
            self.put(g.at(to), None);
        }
    }
}

fn find_ring() -> HWND {
    let title: Vec<u16> = TITLE.encode_utf16().chain([0]).collect();
    let h = unsafe { FindWindowW(None, PCWSTR(title.as_ptr())) }.unwrap_or_default();
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    if pid == std::process::id() { h } else { HWND::default() }
}

pub fn run(scale: f64, focus: Arc<Focus>) {
    std::thread::spawn(move || unsafe {
        for (first, last) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ] {
            SetWinEventHook(first, last, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        }
        let areas = free();
        let plain = areas.clone().into_iter().map(|area| Plain { hwnd: plain_window(&area), area, over: 0 }).filter(|p| !p.hwnd.is_invalid()).collect();
        let mut frames = Frames {
            radius: 0, mask: vec![], desktop: Desktop::new(), corners: HashMap::new(), spare: vec![], plain,
            ring: HWND::default(), ring_at: None, glide: None, areas, focused: 0, focus,
        };
        frames.desktop.share();
        let (mut last, mut looked) = (Instant::now(), Instant::now());
        // Each frame of a window that moves, and now and then for what tells nobody
        let (fast, slow) = (Duration::from_millis(8), Duration::from_secs(1));
        loop {
            let rest = if frames.glide.is_some() {
                Duration::ZERO // The end of the loop waits
            } else {
                if DIRTY.load(Ordering::Relaxed) { fast } else { slow }.saturating_sub(last.elapsed())
            };
            MsgWaitForMultipleObjectsEx(None, rest.as_millis() as u32, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            let old = last.elapsed();
            if old >= slow || (old >= fast && DIRTY.load(Ordering::Relaxed)) {
                DIRTY.store(false, Ordering::Relaxed);
                last = Instant::now();
                frames.fit(free());
                let radius = corners::pixels(scale);
                if radius != frames.radius {
                    (frames.radius, frames.mask) = (radius, mask(radius as usize));
                    frames.corners.values_mut().for_each(|c| c.at = None);
                }
                if looked.elapsed() > Duration::from_secs(10) {
                    looked = last;
                    if Desktop::chosen() != (frames.desktop.paper.clone(), frames.desktop.color) {
                        let new = Desktop::new();
                        new.share(); // Before the old one goes away
                        frames.desktop = new;
                        frames.plain.iter().for_each(|p| _ = InvalidateRect(p.hwnd, None, true));
                        frames.corners.values_mut().for_each(|c| c.at = None);
                    }
                }
                frames.update();
            }
            if frames.glide.is_some() {
                frames.step();
                // Until the next frame of the screen
                if DwmFlush().is_err() {
                    std::thread::sleep(fast);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_need_the_desktop_behind() {
        let seen = |l, t, r, b, whole| Seen { hwnd: l as isize, rect: RECT { left: l, top: t, right: r, bottom: b }, whole };
        // Side by side: every corner
        assert_eq!(wanted(&[seen(0, 0, 100, 100, false), seen(108, 0, 200, 100, false)], 16, &[]).len(), 8);
        // One floats over the right side of another: its left corners have that one behind
        let floating = [seen(80, 20, 180, 90, false), seen(0, 0, 100, 100, false)];
        let of_first: Vec<_> = wanted(&floating, 16, &[]).into_iter().filter(|c| c.0 == 0).collect();
        assert_eq!(of_first, [(0, true, false), (0, true, true)]);
        assert!(wanted(&[seen(0, 0, 1920, 1080, true)], 16, &[]).is_empty());
    }

    #[test]
    fn the_metal_glides_between_tiles() {
        let seen = |hwnd, l, r, whole| Seen { hwnd, rect: RECT { left: l, top: 0, right: r, bottom: 1000 }, whole };
        let areas = [RECT { left: 0, top: 0, right: 1000, bottom: 1000 }, RECT { left: 1000, top: 0, right: 2000, bottom: 1000 }];
        let all = [seen(1, 0, 500, false), seen(2, 500, 1000, false), seen(3, 1000, 2000, false)];
        let [a, b, far] = all.map(|w| w.rect);
        assert!(glides(&all, 1, &a, &b, &areas));
        assert!(!glides(&all, 1, &a, &a, &areas));
        assert!(!glides(&all, 1, &a, &far, &areas), "to another monitor");
        assert!(!glides(&all[1..], 1, &a, &b, &areas), "the old one was closed");

        let steps: Vec<RECT> = (0..=10).map(|i| between(a, b, i as f32 / 10.0)).collect();
        assert_eq!((steps[0], steps[10], between(a, b, 7.0)), (a, b, b));
        assert!(steps.is_sorted_by(|x, y| x.left <= y.left && x.right <= y.right));
        assert!(steps[3].left > 300, "it starts fast");
    }

    #[test]
    fn tiles_hide_a_maximized_window() {
        let seen = |l, t, r, b, whole| Seen { hwnd: l as isize, rect: RECT { left: l, top: t, right: r, bottom: b }, whole };
        let area = RECT { left: 0, top: 0, right: 1000, bottom: 1000 };
        let tiles = [seen(8, 8, 496, 992, false), seen(504, 8, 992, 992, false), seen(-8, -8, 1008, 1008, true)];
        assert_eq!(covered(&tiles, &area), Some(2));
        assert_eq!(wanted(&tiles, 16, &[]).len(), 0);
        assert_eq!(wanted(&tiles, 16, &[(area, 2)]).len(), 8);
        // A dialog over it, or the maximized one in front
        assert_eq!(covered(&[seen(300, 300, 700, 700, false), tiles[2]], &area), None);
        assert_eq!(covered(&[tiles[2], tiles[0], tiles[1]], &area), None);
    }
}
