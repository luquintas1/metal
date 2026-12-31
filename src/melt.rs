//! A window that melts into its icon in the dock, and comes back from it (`melt.wgsl`). Windows does not let anyone
//! draw on the window of another program, so this is a trick: a picture of the window goes over it, the real one is
//! put away behind the picture, and what melts is the picture. On the way back the real one waits, unseen, for the
//! liquid to be solid again.
//!
//! Its own button to minimize is the hard part, as Windows only tells when it is done. But the button takes the mouse
//! when it goes down, and that is told: the picture is there before it goes up again (`watch`).
//!
//! One that is maximized, or in full screen, does the same trick to go from one size to the other (`swell.wgsl`).
use crate::look::{accent, radius};
use crate::place::Screen;
use crate::{frames, settings, sys, tiler};
use rune::{AppHandle, Cx, El, ElementShader, Live, Pixels, ShaderSpec, Tx, WindowHandle, el};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CAPTION_BUTTON_BOUNDS, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_TRANSITIONS_FORCEDISABLED, DwmGetWindowAttribute, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::WindowsAndMessaging::*;

type Id = isize;

const FRAME: f64 = 1.0 / 60.0;
/// Frames that are on the screen for sure before the real window goes, and before the picture does
const SURE: u8 = 4;
/// Milliseconds that it takes. `metal --melt slow` changes it
static LONG: AtomicU32 = AtomicU32::new(620);
/// Whatever happens, a window is not left unseen for longer than this
const PATIENCE: f64 = 2.0;
/// How long another size takes, as a part of `LONG`
const SWELL: f64 = 0.7;
/// Pictures that are kept, so that these come back at once. Each one is some megabytes
const KEPT: usize = 3;

/// One for each monitor, by its corner
static ALL: Mutex<Vec<(Screen, AppHandle<Melt>)>> = Mutex::new(Vec::new());
/// The shader is in the graphics card. Until then windows are minimized as always: a click does not wait
static READY: AtomicBool = AtomicBool::new(false);
/// The windows that are back but may not be seen yet, and whether they could not be seen through before
static HELD: Mutex<Vec<(Id, bool)>> = Mutex::new(Vec::new());
/// Where each program is in the dock of each monitor, in pixels of the screen
static SPOTS: Mutex<Vec<((i32, i32), Vec<(Vec<Id>, RECT)>)>> = Mutex::new(Vec::new());

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    /// Only a visible window gets its shader. It is there from the start, with nothing in it, until it has it
    Warm,
    Rest,
    /// The picture is over the window, that is still there. We minimize it
    Cover(u8),
    /// The same, but the button of the window is down, and may still go up somewhere else
    Pressed(u8),
    /// The same, for another size: we give it
    Order(u8),
    /// It has been told, and is not there yet
    Ordered,
    Swell,
    Away,
    /// There is no picture of the one that comes back yet
    Wait,
    Back,
    /// The real one is there again, behind the picture
    Settle(u8),
    /// Nothing is drawn, so that the next one does not begin with what was left of this one
    Clear(u8),
}

/// What melts
#[derive(Clone)]
struct Kept {
    window: Id,
    picture: Pixels,
    /// In points of the monitor
    place: [f32; 4],
    icon: [f32; 4],
    /// The corners that the picture does not have, in points
    round: f32,
}

/// From one size to another
struct Swell {
    old: Pixels,
    /// It takes a moment to draw itself in its new size
    new: Option<Pixels>,
    from: [f32; 4],
    to: [f32; 4],
    round: (f32, f32),
}

type Go = Box<dyn FnOnce() + Send>;

pub struct Melt {
    pub window: Arc<OnceLock<WindowHandle>>,
    screen: Screen,
    /// The last one is the one that melts, or did
    kept: Vec<Kept>,
    /// Which one it is now
    id: Id,
    stage: Stage,
    /// Instead of what is kept, while it goes to another size
    swell: Option<Swell>,
    /// What gives it that size
    go: Option<Go>,
    melted: Live<f32>,
    seen: Live<f32>,
    began: f64,
    /// Only who draws knows whether the graphics card has the shader
    ready: Cell<bool>,
    failed: Cell<bool>,
}

fn spec() -> &'static ShaderSpec {
    static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
    SPEC.get_or_init(|| ShaderSpec::new(concat!(include_str!("studio.wgsl"), include_str!("melt.wgsl"))))
}

fn sizes() -> &'static ShaderSpec {
    static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
    SPEC.get_or_init(|| ShaderSpec::new(concat!(include_str!("studio.wgsl"), include_str!("swell.wgsl"))))
}

fn wanted() -> bool {
    settings::now().melt && frames::animations()
}

impl Melt {
    pub fn new(screen: Screen) -> Self {
        Melt {
            window: Arc::default(), screen, kept: vec![], id: 0, stage: Stage::Warm, swell: None, go: None, melted: Live::new(0.0), seen: Live::new(0.0), began: 0.0, ready: Cell::new(false), failed: Cell::new(false),
        }
    }

    /// Leaves the window as it is, and goes away
    fn drop(&mut self) {
        let window = self.id;
        if holds(window) {
            std::thread::spawn(move || unveil(window));
            self.stage = Stage::Settle(0);
        } else {
            self.stage = Stage::Clear(0);
        }
    }

    fn show(&self, on: bool) {
        if let Some(w) = self.window.get() {
            w.set_visible(on);
        }
    }

    fn begin(&mut self, stage: Stage, id: Id, melted: f32, tx: &mut Tx) {
        (self.stage, self.id, self.began) = (stage, id, tx.clock());
        self.melted.set(melted);
        self.seen.set(1.0);
        self.show(true);
        tx.wake_at(tx.clock() + FRAME);
    }

    fn keep(&mut self, new: Kept) {
        self.kept.retain(|k| k.window != new.window && unsafe { IsWindow(HWND(k.window as _)) }.as_bool());
        self.kept.push(new);
        let more = self.kept.len().saturating_sub(KEPT);
        self.kept.drain(..more);
    }

    fn holds(&self, r: &RECT) -> bool {
        let (at, size) = (self.screen.at, self.screen.size);
        r.left >= at.0 && r.top >= at.1 && r.right <= at.0 + size.0 as i32 && r.bottom <= at.1 + size.1 as i32
    }

    fn kept(&self, id: Id) -> Option<&Kept> {
        self.kept.iter().find(|k| k.window == id)
    }
}

pub fn install(screen: Screen, me: AppHandle<Melt>) {
    ALL.lock().unwrap().push((screen, me));
}

/// The settings are others. One that was off when Metal opened still has no shader
pub fn follow() {
    if wanted() && !READY.load(Ordering::Acquire) {
        for (_, me) in ALL.lock().unwrap().iter() {
            me.update(|s, tx| {
                if s.stage == Stage::Rest && !s.ready.get() {
                    s.stage = Stage::Warm;
                    s.show(true);
                    tx.wake_at(tx.clock() + FRAME);
                }
            });
        }
    }
}

/// Whether a window is there for Windows, but may not be seen yet
pub fn holds(id: Id) -> bool {
    HELD.lock().unwrap().iter().any(|h| h.0 == id)
}

/// Metal is closing: nothing stays unseen
pub fn let_go() {
    let all: Vec<Id> = HELD.lock().unwrap().iter().map(|h| h.0).collect();
    all.into_iter().for_each(unveil);
}

/// A dock tells where its icons are, without the mouse over them
pub fn spots(monitor: (i32, i32), icons: Vec<(Vec<Id>, RECT)>) {
    let mut all = SPOTS.lock().unwrap();
    all.retain(|s| s.0 != monitor);
    all.push((monitor, icons));
}

/// Who draws over the monitor of a window
fn cover_of(window: Id) -> Option<(AppHandle<Melt>, Screen)> {
    if !READY.load(Ordering::Acquire) || !wanted() {
        return None;
    }
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromWindow(HWND(window as _), MONITOR_DEFAULTTONEAREST), &mut info) }.ok().ok()?;
    let at = (info.rcMonitor.left, info.rcMonitor.top);
    ALL.lock().unwrap().iter().find(|a| a.0.at == at).map(|(screen, me)| (me.clone(), *screen))
}

/// And its icon there. `None`: it can't melt
fn stage_of(window: Id) -> Option<(AppHandle<Melt>, Screen, RECT)> {
    let (me, screen) = cover_of(window)?;
    let icon = SPOTS.lock().unwrap().iter().find(|s| s.0 == screen.at)?.1.iter().find(|i| i.0.contains(&window))?.1;
    Some((me, screen, icon))
}

/// Goes to another size, that `go` gives to the window once it can't be seen. `false`: it can't, and nothing was done
pub fn grow(window: Id, go: impl FnOnce() + Send + 'static) -> bool {
    let Some((me, screen)) = cover_of(window).filter(|_| !iconic(window) && !holds(window)) else { return false };
    std::thread::spawn(move || {
        let Some(s) = swell(window, &screen) else { return go() };
        me.update(move |m, tx| {
            if m.stage != Stage::Rest || m.failed.get() {
                std::thread::spawn(go);
                return;
            }
            m.swell = Some(s);
            m.go = Some(Box::new(go));
            m.begin(Stage::Order(0), window, 0.0, tx);
        });
    });
    true
}

fn whole(window: Id) -> bool {
    unsafe { IsZoomed(HWND(window as _)) }.as_bool() || sys::full_screen(window).is_some()
}

fn corners(window: Id) -> f32 {
    if whole(window) { 0.0 } else { radius() }
}

/// The part of a window that is on a monitor
fn clip(screen: &Screen, r: RECT) -> RECT {
    let (at, size) = (screen.at, screen.size);
    RECT { left: r.left.max(at.0), top: r.top.max(at.1), right: r.right.min(at.0 + size.0 as i32), bottom: r.bottom.min(at.1 + size.1 as i32) }
}

/// As it is now, before it changes
fn swell(window: Id, screen: &Screen) -> Option<Swell> {
    let r = clip(screen, bounds(window)?);
    let old = if hidden(window, &r) { portrait(window, r) } else { None }.or_else(|| copy(r).map(|(w, h, px)| pixels(w, h, px)))?;
    let at = points(screen, r);
    Some(Swell { old, new: None, from: at, to: at, round: (corners(window), corners(window)) })
}

/// Waits for a window to leave the place where it was, and then shows how it gets to the new one
fn follow_size(window: Id, me: &AppHandle<Melt>, screen: Screen, old: RECT, patience: Duration) -> bool {
    let start = Instant::now();
    let to = loop {
        match bounds(window) {
            Some(r) if r != old && !iconic(window) => break clip(&screen, r),
            _ if start.elapsed() > patience => return false,
            _ => std::thread::sleep(Duration::from_millis(4)),
        }
    };
    veil(window);
    let round = corners(window);
    me.update(move |s, tx| if s.id == window && matches!(s.stage, Stage::Pressed(_) | Stage::Ordered) && let Some(w) = &mut s.swell {
        (w.to, w.round.1) = (points(&screen, to), round);
        s.begin(Stage::Swell, window, 0.0, tx);
    });
    if let Some((place, picture, _)) = arrived(window, Some(&screen)) {
        let round = corners(window);
        me.update(move |s, _| if s.id == window && s.stage == Stage::Swell && let Some(w) = &mut s.swell {
            (w.new, w.to, w.round.1) = (Some(picture), points(&screen, place), round);
        });
    }
    true
}

/// Minimizes a window by melting it into its icon. `false`: it can't, and nothing was done
pub fn away(window: Id) -> bool {
    let Some((me, screen, icon)) = stage_of(window).filter(|_| !iconic(window)) else { return false };
    // Taking the picture takes some milliseconds, and the dock has to go on
    std::thread::spawn(move || {
        let Some((place, picture, round)) = photograph(window) else { return sys::minimize(window) };
        me.update(move |s, tx| {
            if s.stage != Stage::Rest || !s.holds(&place) || s.failed.get() {
                return sys::minimize(window);
            }
            s.keep(Kept { window, picture, place: points(&screen, place), icon: points(&screen, icon), round });
            s.swell = None;
            s.begin(Stage::Cover(0), window, 0.0, tx);
        });
    });
    true
}

/// Brings back a minimized window out of its icon. `go` is what brings it, and has to wait until it can't be seen.
/// `false`: it can't, and nothing was done
pub fn back(window: Id, go: impl FnOnce() + Send + 'static) -> bool {
    let Some((me, screen, icon)) = stage_of(window).filter(|_| iconic(window)) else { return false };
    let again = me.clone();
    me.update(move |s, tx| {
        if s.stage != Stage::Rest || s.failed.get() {
            // It is still melting: the next click
            if s.id != window || matches!(s.stage, Stage::Rest) {
                std::thread::spawn(go);
            }
            return;
        }
        s.swell = None;
        let icon = points(&screen, icon);
        let old = s.kept(window).cloned();
        s.begin(if old.is_some() { Stage::Back } else { Stage::Wait }, window, 1.0, tx);
        if let Some(old) = old {
            s.keep(Kept { icon, ..old });
        }
        std::thread::spawn(move || {
            veil(window);
            go();
            let new = arrived(window, None);
            // What it shows may have changed since then, and also where it goes
            again.update(move |s, tx| {
                let Some((place, picture, whole)) = new.filter(|n| s.id == window && matches!(s.stage, Stage::Wait | Stage::Back) && s.holds(&n.0)) else { return };
                let round = if whole { 0.0 } else { radius() };
                s.keep(Kept { window, picture, place: points(&screen, place), icon, round });
                if s.stage == Stage::Wait {
                    s.begin(Stage::Back, window, 1.0, tx);
                }
            });
        });
    });
    true
}

/// Waits for a window to be in its place, and takes its picture there
fn arrived(window: Id, only: Option<&Screen>) -> Option<(RECT, Pixels, bool)> {
    let (start, mut last) = (Instant::now(), RECT::default());
    while start.elapsed() < Duration::from_millis(600) {
        std::thread::sleep(Duration::from_millis(16));
        if iconic(window) {
            continue;
        }
        let Some(now) = bounds(window).map(|r| only.map_or(r, |s| clip(s, r))) else { continue };
        if std::mem::replace(&mut last, now) == now && let Some(p) = portrait(window, now) {
            return Some((now, p, unsafe { IsZoomed(HWND(window as _)) }.as_bool()));
        }
    }
    None
}

fn iconic(window: Id) -> bool {
    unsafe { IsIconic(HWND(window as _)) }.as_bool()
}

/// Not seen, but still there for Windows
fn veil(window: Id) {
    let mut held = HELD.lock().unwrap();
    if !held.iter().any(|h| h.0 == window) {
        held.push((window, false));
        drop(held);
        let plain = tiler::set_alpha(window, 0);
        HELD.lock().unwrap().iter_mut().filter(|h| h.0 == window).for_each(|h| h.1 = plain);
    }
}

fn unveil(window: Id) {
    let held = HELD.lock().unwrap();
    let Some(i) = held.iter().position(|h| h.0 == window) else { return };
    let plain = held[i].1;
    drop(held);
    tiler::set_alpha(window, 255);
    if plain {
        tiler::unveil(window);
    }
    HELD.lock().unwrap().retain(|h| h.0 != window);
    // They left it alone until now
    tiler::restyle();
    frames::look();
}

/// Without the animation of Windows, that goes to the taskbar
fn still(window: Id, on: bool) {
    let on = BOOL::from(on);
    let _ = unsafe { DwmSetWindowAttribute(HWND(window as _), DWMWA_TRANSITIONS_FORCEDISABLED, &on as *const _ as _, 4) };
}

/// In another thread: Windows asks the program of the window, which may be busy
fn put_away(window: Id) {
    std::thread::spawn(move || {
        still(window, true);
        sys::minimize(window);
        std::thread::sleep(Duration::from_millis(600));
        still(window, false);
    });
}

fn points(screen: &Screen, r: RECT) -> [f32; 4] {
    let p = |px: i32| (px as f64 / screen.scale) as f32;
    [p(r.left - screen.at.0), p(r.top - screen.at.1), p(r.right - r.left), p(r.bottom - r.top)]
}

/// What can be seen of a window
fn bounds(window: Id) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { DwmGetWindowAttribute(HWND(window as _), DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32) }.ok()?;
    (r.right > r.left && r.bottom > r.top).then_some(r)
}

/// The window as it is on the screen now, or as its program draws it when there is something over it. Also how round
/// the corners are that the picture does not have
fn photograph(window: Id) -> Option<(RECT, Pixels, f32)> {
    let r = bounds(window)?;
    if hidden(window, &r) && let Some(p) = portrait(window, r) {
        return Some((r, p, if unsafe { IsZoomed(HWND(window as _)) }.as_bool() { 0.0 } else { radius() }));
    }
    let (w, h, px) = copy(r)?;
    Some((r, pixels(w, h, px), 0.0))
}

/// Whether something covers a part of a window: a notification, or the open island. Not what only draws around it and
/// lets the mouse through, as the corners and the metal of the focus
fn hidden(window: Id, r: &RECT) -> bool {
    let mut above = unsafe { GetWindow(HWND(window as _), GW_HWNDPREV) };
    // The order can change while it looks, so it doesn't go on forever
    for _ in 0..2000 {
        let Ok(h) = above else { return false };
        if h.is_invalid() {
            return false;
        }
        unsafe {
            above = GetWindow(h, GW_HWNDPREV);
            let (ex, mut cloaked) = (GetWindowLongW(h, GWL_EXSTYLE) as u32, 0u32);
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || cloaked != 0 || ex & WS_EX_TRANSPARENT.0 != 0 {
                continue;
            }
            // The windows of Metal are bigger than what is seen of them
            let (mut at, mut part, mut both) = (RECT::default(), RECT::default(), RECT::default());
            let _ = GetWindowRect(h, &mut at);
            if GetWindowRgnBox(h, &mut part).0 > 1 {
                at = RECT { left: at.left + part.left, top: at.top + part.top, right: at.left + part.right, bottom: at.top + part.bottom };
            }
            if IntersectRect(&mut both, &at, r).as_bool() {
                return true;
            }
        }
    }
    false
}

pub fn pixels(w: u32, h: u32, mut px: Vec<u8>) -> Pixels {
    for p in px.chunks_exact_mut(4) {
        p.swap(0, 2);
        p[3] = 255;
    }
    Pixels::from_rgba(w, h, px)
}

/// The window as its program draws it, also when it can't be seen. `None` while it has drawn nothing yet
fn portrait(window: Id, seen: RECT) -> Option<Pixels> {
    let mut all = RECT::default();
    unsafe { GetWindowRect(HWND(window as _), &mut all) }.ok()?;
    let (w, h, px) = draw(all.right - all.left, all.bottom - all.top, |dc, _| frames::print(HWND(window as _), dc))?;
    // Without the edges that can't be seen
    let (left, top) = ((seen.left - all.left).max(0) as usize, (seen.top - all.top).max(0) as usize);
    let (wide, tall) = (((seen.right - seen.left) as usize).min(w as usize - left.min(w as usize)), ((seen.bottom - seen.top) as usize).min(h as usize - top.min(h as usize)));
    let part: Vec<u8> = (top..top + tall).flat_map(|y| &px[(y * w as usize + left) * 4..][..wide * 4]).copied().collect();
    let color = |p: &[u8]| [p[0], p[1], p[2]];
    let first = part.chunks_exact(4).next().map(color)?;
    let drawn = part.chunks_exact(4).step_by(97).any(|p| color(p) != first);
    drawn.then(|| pixels(wide as u32, tall as u32, part))
}

/// A part of the screen: its size, and BGRA from the top
pub fn copy(r: RECT) -> Option<(u32, u32, Vec<u8>)> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    draw(w, h, |dc, screen| unsafe { BitBlt(dc, 0, 0, w, h, screen, r.left, r.top, SRCCOPY) }.is_ok())
}

/// What `paint` puts in a picture of this size. It is also given the screen
fn draw(w: i32, h: i32, paint: impl FnOnce(HDC, HDC) -> bool) -> Option<(u32, u32, Vec<u8>)> {
    if w <= 0 || h <= 0 {
        return None;
    }
    let mut px = vec![0u8; w as usize * h as usize * 4];
    let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
    let mut info = BITMAPINFO { bmiHeader: head, ..Default::default() };
    unsafe {
        let screen = GetDC(None);
        let (dc, map) = (CreateCompatibleDC(screen), CreateCompatibleBitmap(screen, w, h));
        let old = SelectObject(dc, map);
        let mut done = paint(dc, screen);
        SelectObject(dc, old);
        done &= GetDIBits(dc, map, 0, h as u32, Some(px.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS) == h;
        let _ = DeleteObject(map);
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        done.then_some((w as u32, h as u32, px))
    }
}

// ---- The button of the window itself ----

thread_local!(static TOLD: RefCell<Vec<(u32, Id)>> = const { RefCell::new(Vec::new()) });

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    TOLD.with(|t| if let Ok(mut t) = t.try_borrow_mut() { t.push((event, root.0 as Id)) });
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Under {
    /// The button to minimize
    Button,
    /// The one beside it, that changes the size
    Size,
    /// Where programs that draw their own put it. It may be any other thing
    Maybe,
    Nothing,
}

/// What is under the mouse in a window. `buttons`: where Windows says that its three are, from the corner of the window
fn under(p: (i32, i32), window: &RECT, buttons: &RECT, (minimizes, maximizes): (bool, bool), hit: u32) -> Under {
    let (x, y) = (p.0 - window.left, p.1 - window.top);
    let third = (buttons.right - buttons.left) / 3;
    let what = if third > 0 && (buttons.left..buttons.right).contains(&x) && (0..buttons.bottom).contains(&y) {
        // Here Windows still answers with the narrow buttons of long ago, and calls the one to maximize by the name of the other
        if hit == HTCLIENT { 3 } else { (x - buttons.left) / third.max(1) }
    } else {
        match hit { HTMINBUTTON => 0, HTMAXBUTTON => 1, _ => 3 }
    };
    let near = (0..64).contains(&y) && (window.right - 240..window.right).contains(&p.0);
    match () {
        _ if what == 0 && minimizes => Under::Button,
        _ if what == 1 && maximizes => Under::Size,
        _ if near && minimizes && hit == HTCLIENT => Under::Maybe,
        _ => Under::Nothing,
    }
}

fn pressed(window: Id) -> Under {
    let h = HWND(window as _);
    let (mut p, mut all, mut buttons, mut hit) = (POINT::default(), RECT::default(), RECT::default(), 0usize);
    unsafe {
        let _ = GetCursorPos(&mut p);
        let _ = GetWindowRect(h, &mut all);
        let _ = DwmGetWindowAttribute(h, DWMWA_CAPTION_BUTTON_BOUNDS, &mut buttons as *mut _ as _, size_of::<RECT>() as u32);
        let at = (p.y as u16 as isize) << 16 | p.x as u16 as isize;
        // A program that does not answer has no picture either
        if SendMessageTimeoutW(h, WM_NCHITTEST, WPARAM(0), LPARAM(at), SMTO_ABORTIFHUNG, 60, Some(&mut hit)).0 == 0 {
            return Under::Nothing;
        }
        let style = WINDOW_STYLE(GetWindowLongW(h, GWL_STYLE) as u32);
        under((p.x, p.y), &all, &buttons, (style.contains(WS_MINIMIZEBOX), style.contains(WS_MAXIMIZEBOX)), hit as u32)
    }
}

/// A window whose button is down, or was until a moment ago
struct Press {
    window: Id,
    /// Only for `Under::Maybe`: the other one is already over the window
    picture: Option<(RECT, Pixels, f32)>,
    /// Where it was, for the button that changes the size
    size: Option<RECT>,
    /// When it is over, without having been minimized
    until: Option<Instant>,
}

fn press(window: Id) -> Option<Press> {
    let what = pressed(window);
    if what == Under::Nothing || holds(window) {
        return None;
    }
    let (me, screen) = cover_of(window)?;
    let icon = if what == Under::Size { RECT::default() } else { stage_of(window)?.2 };
    // A click on one that is behind brings it to the front first
    let start = Instant::now();
    while sys::foreground() != window {
        if start.elapsed() > Duration::from_millis(80) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    if what == Under::Size {
        let (old, w) = (bounds(window)?, swell(window, &screen)?);
        still(window, true);
        me.update(move |s, tx| if s.stage == Stage::Rest && !s.failed.get() {
            s.swell = Some(w);
            s.begin(Stage::Pressed(0), window, 0.0, tx);
        });
        return Some(Press { window, picture: None, size: Some(old), until: None });
    }
    let (place, picture, round) = photograph(window)?;
    still(window, true);
    if what == Under::Maybe {
        return Some(Press { window, picture: Some((place, picture, round)), size: None, until: None });
    }
    me.update(move |s, tx| if s.stage == Stage::Rest && s.holds(&place) && !s.failed.get() {
        s.keep(Kept { window, picture, place: points(&screen, place), icon: points(&screen, icon), round });
        s.swell = None;
        s.begin(Stage::Pressed(0), window, 0.0, tx);
    });
    Some(Press { window, picture: None, size: None, until: None })
}

/// It is minimized
fn gone(p: Press) {
    let window = p.window;
    if let Some((me, screen, icon)) = stage_of(window) {
        me.update(move |s, tx| {
            if let Some((place, picture, round)) = p.picture && s.stage == Stage::Rest && s.holds(&place) && !s.failed.get() {
                s.keep(Kept { window, picture, place: points(&screen, place), icon: points(&screen, icon), round });
                s.swell = None;
                s.begin(Stage::Away, window, 0.0, tx);
            } else if matches!(s.stage, Stage::Pressed(_)) && s.id == window && s.swell.is_none() {
                (s.stage, s.began) = (Stage::Away, tx.clock());
                tx.wake_at(tx.clock());
            }
        });
    }
}

/// It went up somewhere else, or was another button
fn dropped(window: Id) {
    for (_, me) in ALL.lock().unwrap().iter() {
        me.update(move |s, tx| if matches!(s.stage, Stage::Pressed(_)) && s.id == window {
            s.drop();
            tx.wake_at(tx.clock());
        });
    }
}

/// Melts what is minimized by its own button
pub fn watch() {
    std::thread::spawn(|| unsafe {
        for (a, b) in [(EVENT_SYSTEM_CAPTURESTART, EVENT_SYSTEM_CAPTUREEND), (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZESTART)] {
            SetWinEventHook(a, b, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        }
        let mut now: Option<Press> = None;
        loop {
            let wait = now.as_ref().and_then(|p| p.until).map_or(u32::MAX, |u| u.saturating_duration_since(Instant::now()).as_millis() as u32 + 1);
            MsgWaitForMultipleObjects(None, false, wait, QS_ALLINPUT);
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            for (event, window) in TOLD.take() {
                match event {
                    EVENT_SYSTEM_CAPTURESTART if window != 0 && now.is_none() => now = press(window),
                    // Before or after it is told that it is minimized
                    EVENT_SYSTEM_CAPTUREEND => if now.as_ref().is_some_and(|p| p.window == window) {
                        if let Some(old) = now.as_ref().and_then(|p| p.size) {
                            now = None;
                            std::thread::spawn(move || {
                                let there = cover_of(window).is_some_and(|(me, screen)| follow_size(window, &me, screen, old, Duration::from_millis(200)));
                                if !there {
                                    dropped(window);
                                }
                                std::thread::sleep(Duration::from_millis(300));
                                still(window, false);
                            });
                        } else if let Some(p) = &mut now {
                            p.until = Some(Instant::now() + Duration::from_millis(150));
                        }
                    },
                    EVENT_SYSTEM_MINIMIZESTART if now.as_ref().is_some_and(|p| p.window == window) => {
                        gone(now.take().unwrap());
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(600));
                            still(window, false);
                        });
                    }
                    _ => {}
                }
            }
            if let Some(p) = now.take_if(|p| p.until.is_some_and(|u| u <= Instant::now())) {
                dropped(p.window);
                still(p.window, false);
            }
        }
    });
}

// ---- Drawing ----

pub fn poll(s: &mut Melt, clock: f64, tx: &mut Tx) -> bool {
    let (window, long) = (s.id, LONG.load(Ordering::Relaxed) as f64 / 1000.0);
    let late = clock - s.began > PATIENCE + long;
    let t = ((clock - s.began) / long).clamp(0.0, 1.0) as f32;
    let old = s.stage;
    match s.stage {
        Stage::Warm if s.ready.get() || s.failed.get() || !wanted() => s.stage = Stage::Clear(0),
        Stage::Warm => {}
        Stage::Rest => return false,
        Stage::Cover(_) if late || s.failed.get() => {
            sys::minimize(window);
            s.stage = Stage::Clear(0);
        }
        // The first frames may still be without the shader, or the picture
        Stage::Cover(n) if s.ready.get() => {
            s.stage = if n < SURE { Stage::Cover(n + 1) } else { Stage::Away };
            if s.stage == Stage::Away {
                put_away(window);
                s.began = clock;
            }
        }
        Stage::Cover(_) => {}
        // It would hide what the window does for as long as the button is down
        Stage::Pressed(_) if late || s.failed.get() => s.drop(),
        // Another size would be seen at once, around the picture
        Stage::Pressed(n) if s.swell.is_some() && n < SURE => {
            if s.ready.get() {
                s.stage = Stage::Pressed(n + 1);
                if n + 1 == SURE - 1 {
                    std::thread::spawn(move || veil(window));
                }
            }
        }
        Stage::Pressed(_) => {}
        Stage::Order(_) if s.failed.get() => {
            s.go.take().map(std::thread::spawn);
            s.stage = Stage::Clear(0);
        }
        Stage::Order(n) if s.ready.get() => {
            s.stage = if n < SURE { Stage::Order(n + 1) } else { Stage::Ordered };
            if s.stage == Stage::Ordered && let Some(go) = s.go.take() {
                s.began = clock;
                std::thread::spawn(move || {
                    let (Some((me, screen)), Some(old)) = (cover_of(window), bounds(window)) else { return go() };
                    veil(window);
                    still(window, true);
                    go();
                    follow_size(window, &me, screen, old, Duration::from_millis(500));
                    std::thread::sleep(Duration::from_millis(300));
                    still(window, false);
                });
            }
        }
        Stage::Order(_) => {}
        // It has the size that it had
        Stage::Ordered if clock - s.began > 0.7 => s.drop(),
        Stage::Ordered => {}
        Stage::Swell => {
            let t = ((clock - s.began) / (long * SWELL)).clamp(0.0, 1.0) as f32;
            s.melted.set(t);
            // The new picture may still be missing: it waits for it, but not for long
            if t >= 1.0 && (s.swell.as_ref().is_some_and(|w| w.new.is_some()) || late) {
                s.drop();
            }
        }
        Stage::Away => {
            s.melted.set(t);
            if t >= 1.0 {
                s.stage = Stage::Clear(0);
            }
        }
        Stage::Wait if clock - s.began > 0.8 || s.failed.get() => {
            std::thread::spawn(move || unveil(window));
            s.stage = Stage::Clear(0);
        }
        Stage::Wait => {}
        Stage::Back => {
            s.melted.set(1.0 - t);
            // Somebody may have minimized it again: a picture can't stay in its place
            let enough = clock - s.began > long + 0.4;
            if (t >= 1.0 && !iconic(window)) || enough || s.failed.get() {
                std::thread::spawn(move || unveil(window));
                s.stage = Stage::Settle(0);
            }
        }
        // Long enough for the program to draw what changed while it was away
        Stage::Settle(n) => {
            s.stage = if n < 2 * SURE { Stage::Settle(n + 1) } else { Stage::Clear(0) };
        }
        Stage::Clear(n) => {
            s.seen.set(0.0);
            s.stage = if n < SURE { Stage::Clear(n + 1) } else { Stage::Rest };
            if s.stage == Stage::Rest {
                s.swell = None;
                s.show(false);
                return false;
            }
        }
    }
    tx.wake_at(clock + FRAME);
    old != s.stage
}

pub fn view(s: &Melt, cx: &mut Cx<Melt>) -> El {
    let status = [cx.shader_status(spec()), cx.shader_status(sizes())];
    s.ready.set(status.iter().all(|s| *s == rune::ShaderStatus::Ready) || rune::is_headless());
    s.failed.set(status.contains(&rune::ShaderStatus::Failed));
    READY.fetch_or(s.ready.get(), Ordering::Release);
    let all = || el().absolute(0.0, 0.0).w_full().h_full();
    let new = |spec: &ShaderSpec| ElementShader::new(spec).hide_while_compiling().live_f32(&s.melted).live_f32(&s.seen);
    let mut out = el().w_full().h_full();
    if s.stage == Stage::Warm || s.swell.is_none() {
        let bottom = settings::now().dock.side == settings::BOTTOM;
        let kept = s.kept(s.id);
        let shader = new(spec()).uniform_f32(bottom as u8 as f32).uniform_f32(kept.map_or(0.0, |k| k.round));
        out = out.child(all().key("melt").shader(match kept {
            Some(k) => shader.uniform_vec4(k.place).uniform_vec4(k.icon).uniform_color(accent()).texture(&k.picture),
            None => shader,
        }));
    }
    if s.stage == Stage::Warm {
        out = out.child(all().key("swell").shader(new(sizes())));
    }
    if let Some(w) = &s.swell {
        let shader = new(sizes()).uniform_f32(w.round.0).uniform_f32(w.round.1).uniform_vec4(w.from).uniform_vec4(w.to).uniform_color(accent())
            .uniform_f32(w.new.is_some() as u8 as f32).texture(&w.old);
        out = out.child(all().key("swell").shader(match &w.new { Some(new) => shader.texture(new), None => shader }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_button_to_minimize_is_found() {
        let window = RECT { left: 100, top: 50, right: 1100, bottom: 650 };
        let three = RECT { left: 855, top: 1, right: 993, bottom: 30 };
        let at = |x, y, hit| under((x, y), &window, &three, (true, true), hit);
        // Windows calls them the title, when it is the one that draws them
        assert_eq!(at(970, 60, HTCAPTION), Under::Button);
        assert_eq!(at(1020, 60, HTCAPTION), Under::Size);
        assert_eq!(at(1020, 60, HTMINBUTTON), Under::Size, "by the wrong name");
        assert_eq!(at(1070, 60, HTCLOSE), Under::Nothing);
        assert_eq!(at(600, 60, HTCAPTION), Under::Nothing);
        assert_eq!(under((970, 60), &window, &three, (false, true), HTCAPTION), Under::Nothing, "a window that can't be minimized");
        assert_eq!([at(400, 60, HTMINBUTTON), at(400, 60, HTMAXBUTTON)], [Under::Button, Under::Size], "browsers say where theirs are");
        assert_eq!(at(970, 60, HTCLIENT), Under::Maybe, "a program that draws its own");
        assert_eq!(at(970, 300, HTCLIENT), Under::Nothing);
    }

    #[test]
    fn what_is_out_of_the_monitor_is_left_out() {
        let screen = Screen { at: (1920, 0), size: (1000, 800), scale: 2.0 };
        let r = clip(&screen, RECT { left: 1912, top: -8, right: 2928, bottom: 808 });
        assert_eq!((r, points(&screen, r)), (RECT { left: 1920, top: 0, right: 2920, bottom: 800 }, [0.0, 0.0, 500.0, 400.0]));
    }

    #[test]
    fn only_a_few_pictures_are_kept() {
        let mut s = Melt::new(Screen { at: (0, 0), size: (100, 100), scale: 1.0 });
        let one = |window| Kept { window, picture: Pixels::from_rgba(1, 1, vec![0; 4]), place: [0.0; 4], icon: [0.0; 4], round: 0.0 };
        s.keep(one(7));
        s.keep(one(8));
        // There are no such windows
        assert_eq!(s.kept.iter().map(|k| k.window).collect::<Vec<_>>(), [8]);
        assert!(s.kept(8).is_some() && s.kept(7).is_none());
        assert!(s.holds(&RECT { left: 0, top: 0, right: 100, bottom: 100 }) && !s.holds(&RECT { left: -8, top: 0, right: 90, bottom: 90 }));
    }
}

/// For the pictures: `--window melt --scene derrete-30`
#[cfg(debug_assertions)]
pub fn pretend(s: &mut Melt, melted: f32) {
    let (w, h) = (900u32, 600u32);
    let mut px = vec![255u8; (w * h * 4) as usize];
    for (i, p) in px.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i as u32 % w, i as u32 / w);
        let c = match () {
            _ if y < 34 => [32, 36, 44],
            _ if y < 210 => [(40 + x / 8) as u8, (90 + y / 3) as u8, 190],
            _ if (y - 210) % 34 < 14 && x > 50 && x < 50 + 520 + (y / 34 * 97) % 260 => [70, 74, 84],
            _ => [246, 246, 248],
        };
        p[..3].copy_from_slice(&c);
    }
    let (wide, tall) = ((s.screen.size.0 as f64 / s.screen.scale) as f32, (s.screen.size.1 as f64 / s.screen.scale) as f32);
    let bottom = settings::now().dock.side == settings::BOTTOM;
    let icon = if bottom { [wide * 0.62, tall - 57.0, 48.0, 48.0] } else { [wide - 57.0, tall * 0.6, 48.0, 48.0] };
    s.keep(Kept { window: 0, picture: Pixels::from_rgba(w, h, px), place: [wide * 0.12, tall * 0.1, 900.0, 600.0], icon, round: 0.0 });
    s.melted.set(melted);
    s.seen.set(1.0);
}

#[cfg(debug_assertions)]
pub mod trial;
