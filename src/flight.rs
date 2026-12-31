//! How Alt+Tab looks (`switch.rs` knows what is in it). The windows leave their places on the screen and land in a
//! grid; the picked one flies back to where it is, and the real one is there when it arrives. Or they are in a strip,
//! over what is on the screen.
//!
//! There are two windows. In the one below Windows itself puts the pictures (`DwmRegisterThumbnail`), so a video goes
//! on playing in them and they cost nothing. It paints them over all that is in that window, and with square corners:
//! what goes over them, the names, the frames and the drop of metal (`drop.wgsl`), is in the other one, which lets the
//! mouse through.
use crate::look::*;
use crate::hub::Hub;
use crate::place::{self, Screen};
use crate::switch::{self, Card, Event, Model};
use crate::{dock, frames, settings, themes};
use rune::{AppHandle, Color, Cx, El, ElementShader, Live, ShaderSpec, Tx, Waker, WindowHandle, el, row};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

type Id = isize;
type Place = [f32; 4];

const FRAME: f64 = 1.0 / 120.0;
/// How fast things go to their places: the pictures, and the two ends of the drop
const FLY: f32 = 17.0;
const AHEAD: f32 = 30.0;
const BEHIND: f32 = 13.0;
/// Back to the screen everything goes together, and is there before it fades
const LAND: f32 = 26.0;
/// Seconds: to appear, and to leave. The pictures are back in their places before they fade
const COMES: f64 = 0.13;
const LANDS: f64 = 0.24;
const FADES: f64 = 0.12;
/// The frame of a picture, in points. This wide, it hides the square corners under round ones of this radius
const EDGE: f32 = 3.0;
const ROUND: f32 = 10.0;
/// Half of the drop
const THICK: f32 = 3.4;
/// What is typed
const TYPED: (f32, f32) = (380.0, 44.0);

// ---- Windows ----

fn hwnd(id: Id) -> HWND {
    HWND(id as _)
}

fn flag(id: Id, which: DWMWINDOWATTRIBUTE) -> u32 {
    let mut out = 0u32;
    let _ = unsafe { DwmGetWindowAttribute(hwnd(id), which, &mut out as *mut _ as _, 4) };
    out
}

/// What can be seen of a window, where it is
fn bounds(id: Id) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { DwmGetWindowAttribute(hwnd(id), DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32) }.ok()?;
    (r.right > r.left && r.bottom > r.top).then_some(r)
}

fn iconic(id: Id) -> bool {
    unsafe { IsIconic(hwnd(id)) }.as_bool()
}

/// `None`: it is not on the screen now
fn stands(id: Id) -> Option<RECT> {
    let there = unsafe { IsWindowVisible(hwnd(id)) }.as_bool() && !iconic(id) && flag(id, DWMWA_CLOAKED) == 0;
    if there { bounds(id) } else { None }
}

/// What it shows now, for `--switch`
#[cfg(debug_assertions)]
pub fn seen() -> String {
    format!("{} ({} quadros)", unsafe { IsWindowVisible(below()) }.as_bool(), FRAMES.lock().unwrap().len())
}

#[cfg(debug_assertions)]
pub fn standing(id: Id) -> String {
    format!("escondida={} minimizada={}", flag(id, DWMWA_CLOAKED), iconic(id))
}

pub fn aspect(id: Id) -> f32 {
    let r = if iconic(id) {
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let _ = unsafe { GetWindowPlacement(hwnd(id), &mut p) };
        p.rcNormalPosition
    } else {
        bounds(id).unwrap_or_default()
    };
    (r.right - r.left) as f32 / (r.bottom - r.top) as f32
}

/// The monitor of a window, or the one under the mouse
pub fn screen_of(id: Id) -> Option<Screen> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let monitor = match stands(id) {
            Some(_) => MonitorFromWindow(hwnd(id), MONITOR_DEFAULTTONEAREST),
            None => {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST)
            }
        };
        GetMonitorInfoW(monitor, &mut info).ok().ok()?;
    }
    place::screens().iter().find(|s| s.at == (info.rcMonitor.left, info.rcMonitor.top)).copied()
}

/// The part of a window that is not its edges, which can't be seen but are in its picture
fn inside(id: Id, all: SIZE) -> RECT {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(hwnd(id), &mut r) };
    let whole = RECT { left: 0, top: 0, right: all.cx, bottom: all.cy };
    match bounds(id).filter(|_| !iconic(id)) {
        // Only if the picture is of the size of the window: another scale would cut what it shows
        Some(b) if (r.right - r.left - all.cx).abs() <= 2 && (r.bottom - r.top - all.cy).abs() <= 2 && b.left >= r.left && b.top >= r.top && b.right <= r.right && b.bottom <= r.bottom => {
            RECT { left: b.left - r.left, top: b.top - r.top, right: b.right - r.left, bottom: b.bottom - r.top }
        }
        _ => whole,
    }
}

// ---- The window below ----

static HOST: AtomicIsize = AtomicIsize::new(0);
static COLOR: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn proc(h: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let screen = || {
        let mut p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
        let _ = unsafe { ClientToScreen(h, &mut p) };
        (p.x, p.y)
    };
    match message {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONUP => {
            let (x, y) = screen();
            switch::tell(Event::Click(x, y));
        }
        WM_ERASEBKGND => unsafe {
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            let brush = CreateSolidBrush(COLORREF(COLOR.load(Ordering::Relaxed)));
            FillRect(HDC(w.0 as _), &r, brush);
            let _ = DeleteObject(brush);
            return LRESULT(1);
        },
        _ => {}
    }
    unsafe { DefWindowProcW(h, message, w, l) }
}

/// Makes it, hidden. Its thread has to read messages
pub fn host() {
    let (send, made) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None).unwrap_or_default();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: w!("MetalFlight"), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
        let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if let Ok(h) = CreateWindowExW(style, w!("MetalFlight"), w!(""), WS_POPUP, 0, 0, 10, 10, None, None, instance, None) {
            HOST.store(h.0 as isize, Ordering::Release);
        }
        let _ = send.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
    let _ = made.recv();
}

fn below() -> HWND {
    hwnd(HOST.load(Ordering::Acquire))
}

// ---- What moves ----

/// Goes to where it is told as a spring that never passes it, however long a frame takes
#[derive(Clone, Copy, Default)]
struct Spring {
    at: Place,
    speed: Place,
}

impl Spring {
    fn new(at: Place) -> Self {
        Spring { at, speed: [0.0; 4] }
    }

    /// Whether it still moves
    fn step(&mut self, to: Place, quick: f32, dt: f32) -> bool {
        let e = (-quick * dt).exp();
        let mut moves = false;
        for i in 0..4 {
            let away = self.at[i] - to[i];
            let push = (self.speed[i] + quick * away) * dt;
            self.speed[i] = (self.speed[i] - quick * push) * e;
            self.at[i] = to[i] + (away + push) * e;
            if (self.at[i] - to[i]).abs() < 0.2 && self.speed[i].abs() < 4.0 {
                (self.at[i], self.speed[i]) = (to[i], 0.0);
            } else {
                moves = true;
            }
        }
        moves
    }
}

fn near(a: Place, b: Place) -> f32 {
    (0..4).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max)
}

struct Shown {
    card: Card,
    /// Of Windows. `None`: there is no picture of it
    picture: Option<isize>,
    part: RECT,
    now: Spring,
    to: Place,
    /// How much it is seen, now and in the end
    seen: f32,
    wants: f32,
    frame: Live<Place>,
    alpha: Live<f32>,
    name: Live<f32>,
}

impl Shown {
    /// Asks Windows for its picture, over the ones that are there
    fn hang(&mut self, host: HWND) {
        unsafe {
            let Ok(p) = DwmRegisterThumbnail(host, hwnd(self.card.id)) else { return };
            let size = DwmQueryThumbnailSourceSize(p).unwrap_or_default();
            if size.cx < 2 || size.cy < 2 {
                let _ = DwmUnregisterThumbnail(p);
                return;
            }
            self.part = inside(self.card.id, size);
            if let Some(old) = self.picture.replace(p) {
                let _ = DwmUnregisterThumbnail(old);
            }
        }
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        if let Some(p) = self.picture {
            let _ = unsafe { DwmUnregisterThumbnail(p) };
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    /// Only a visible window gets its shader. It is there from the start, with nothing in it, until it has it
    Warm,
    Rest,
    Open,
    /// Since when
    Leave(f64),
    /// Nothing is drawn, so that the next one does not begin with what was left of this one
    Clear(u8),
}

pub struct Flight {
    pub window: Arc<OnceLock<(WindowHandle, isize)>>,
    hub: Arc<Hub>,
    screen: Screen,
    stage: Stage,
    model: Option<Model>,
    cards: Vec<Shown>,
    ahead: Spring,
    behind: Spring,
    began: f64,
    last: f64,
    /// Which window it goes to, when it leaves
    to: Option<Id>,
    lives: Lives,
    icons: u64,
    ready: Cell<bool>,
    failed: Cell<bool>,
}

struct Lives {
    seen: Live<f32>,
    ahead: Live<Place>,
    behind: Live<Place>,
    panel: Live<Place>,
    other: Live<f32>,
    words: Live<f32>,
}

static ALL: Mutex<Vec<(Screen, AppHandle<Flight>)>> = Mutex::new(vec![]);
static READY: AtomicBool = AtomicBool::new(false);

/// When each one was drawn, for `--switch`
#[cfg(debug_assertions)]
pub static FRAMES: Mutex<Vec<f64>> = Mutex::new(vec![]);

pub fn ready() -> bool {
    READY.load(Ordering::Acquire)
}

pub fn install(screen: Screen, me: AppHandle<Flight>) {
    ALL.lock().unwrap().push((screen, me));
}

fn on(m: &Model, f: impl FnOnce(&mut Flight, &mut Tx) + Send + 'static) {
    let me = ALL.lock().unwrap().iter().find(|a| a.0.at == m.screen.at).map(|a| a.1.clone());
    if let Some(me) = me {
        me.update(f);
    }
}

pub fn show(m: &Model) {
    let new = m.clone();
    on(m, move |s, tx| s.begin(new, tx));
}

pub fn follow(m: &Model) {
    let new = m.clone();
    on(m, move |s, tx| if s.stage == Stage::Open {
        s.take(new);
        tx.wake_at(tx.clock());
    });
}

/// Nothing, or a window, is chosen
pub fn leave(m: &Model, to: Option<Id>) {
    let new = m.clone();
    on(m, move |s, tx| if s.stage == Stage::Open {
        s.take(new);
        (s.stage, s.to) = (Stage::Leave(tx.clock()), to);
        // The chosen one lands over the others, as the real one will be
        if let Some(c) = s.cards.iter_mut().find(|c| Some(c.card.id) == to) {
            c.hang(below());
        }
        tx.wake_at(tx.clock());
    });
}

/// The settings are others. One that was off when Metal opened still has no shader
pub fn restyle() {
    if settings::now().switch < 2 && !ready() {
        for (_, me) in ALL.lock().unwrap().iter() {
            me.update(|s, tx| if s.stage == Stage::Rest && !s.ready.get() {
                s.stage = Stage::Warm;
                s.visible(true);
                tx.wake_at(tx.clock() + FRAME);
            });
        }
    }
}

impl Flight {
    pub fn new(hub: Arc<Hub>, screen: Screen) -> Self {
        let nowhere = || Live::new([0.0; 4]);
        Flight {
            window: Arc::default(), hub, screen, stage: Stage::Warm, model: None, cards: vec![], ahead: Spring::default(), behind: Spring::default(), began: 0.0, last: 0.0, to: None,
            lives: Lives { seen: Live::new(0.0), ahead: nowhere(), behind: nowhere(), panel: nowhere(), other: Live::new(0.0), words: Live::new(0.0) }, icons: 0, ready: Cell::new(false), failed: Cell::new(false),
        }
    }

    fn visible(&self, on: bool) {
        if let Some((w, _)) = self.window.get() {
            w.set_visible(on);
        }
    }

    /// In pixels of this monitor
    fn here(&self, r: RECT) -> Place {
        [(r.left - self.screen.at.0) as f32, (r.top - self.screen.at.1) as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32]
    }

    fn points(&self, p: Place) -> Place {
        p.map(|v| (v as f64 / self.screen.scale) as f32)
    }

    fn begin(&mut self, m: Model, tx: &mut Tx) {
        let host = below();
        let strip = m.strip;
        self.cards.clear();
        self.cards = m.cards.iter().map(|c| {
            let from = if strip { None } else { stands(c.id).map(|r| self.here(r)) };
            Shown {
                card: c.clone(), picture: None, part: RECT::default(), now: Spring::new(from.unwrap_or_default()), to: [0.0; 4], seen: from.is_some() as u8 as f32, wants: 0.0,
                frame: Live::new([0.0; 4]), alpha: Live::new(0.0), name: Live::new(0.0),
            }
        }).collect();
        // The last one goes over the others, as the window in front does
        for c in self.cards.iter_mut().rev() {
            c.hang(host);
        }
        self.take(m);
        for c in &mut self.cards {
            // From a workspace that is not here, or minimized: it grows in its place
            if near(c.now.at, [0.0; 4]) == 0.0 {
                c.now.at = small(c.to);
            }
        }
        // The metal around the window in use is where the drop comes from
        let first = self.cards.first().filter(|c| c.seen > 0.0).map(|c| c.now.at);
        let from = first.unwrap_or_else(|| small(self.picked().unwrap_or_default()));
        (self.ahead, self.behind) = (Spring::new(from), Spring::new(from));
        (self.stage, self.to, self.began, self.last) = (Stage::Open, None, tx.clock(), tx.clock());
        let p = self.model.as_ref().unwrap().panel;
        let [_, r, g, b] = themes::now().bg.to_be_bytes();
        COLOR.store(u32::from_be_bytes([0, b, g, r]), Ordering::Relaxed);
        unsafe {
            let _ = SetLayeredWindowAttributes(host, COLORREF(0), 0, LWA_ALPHA);
            let round = (18.0 * self.screen.scale) as i32 * 2;
            // The window owns it from here
            SetWindowRgn(host, if strip { CreateRoundRectRgn(0, 0, p[2] as i32 + 1, p[3] as i32 + 1, round, round) } else { HRGN::default() }, true);
        }
        self.draw(0.0);
        self.visible(true);
        unsafe {
            let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
            let over = self.window.get().map_or(HWND_TOPMOST, |w| hwnd(w.1));
            // Over the bar, the dock and whatever else came to the top since the last time
            let _ = SetWindowPos(over, HWND_TOPMOST, 0, 0, 0, 0, keep);
            let _ = SetWindowPos(host, over, self.screen.at.0 + p[0] as i32, self.screen.at.1 + p[1] as i32, p[2] as i32, p[3] as i32, SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW);
            let _ = InvalidateRect(host, None, true);
        }
        tx.wake_at(tx.clock() + FRAME);
    }

    /// Other places, or another one picked
    fn take(&mut self, m: Model) {
        let resized = self.model.as_ref().is_some_and(|old| old.panel != m.panel) && self.stage == Stage::Open;
        for (i, c) in self.cards.iter_mut().enumerate() {
            match m.shown.iter().find(|s| s.0 == i) {
                Some((_, to)) => {
                    // What the strip has no room for
                    let fits = !m.strip || to[0] >= m.panel[0] - 1.0 && to[0] + to[2] <= m.panel[0] + m.panel[2] + 1.0;
                    (c.to, c.wants) = (*to, fits as u8 as f32);
                }
                None => (c.to, c.wants) = (small(c.to), 0.0),
            }
        }
        if resized && m.strip {
            let (p, round) = (m.panel, (18.0 * self.screen.scale) as i32 * 2);
            unsafe {
                SetWindowRgn(below(), CreateRoundRectRgn(0, 0, p[2] as i32 + 1, p[3] as i32 + 1, round, round), true);
                let _ = SetWindowPos(below(), None, self.screen.at.0 + p[0] as i32, self.screen.at.1 + p[1] as i32, p[2] as i32, p[3] as i32, SWP_NOACTIVATE | SWP_NOZORDER);
            }
        }
        self.model = Some(m);
    }

    fn picked(&self) -> Option<Place> {
        self.model.as_ref().and_then(|m| m.shown.get(m.picked)).map(|s| s.1)
    }

    /// Puts everything where it is now. `veil`: how much of it all is seen
    fn draw(&self, veil: f32) {
        let Some(m) = &self.model else { return };
        let _ = unsafe { SetLayeredWindowAttributes(below(), COLORREF(0), (veil * 255.0) as u8, LWA_ALPHA) };
        let edge = EDGE * self.screen.scale as f32;
        for c in &self.cards {
            let [x, y, w, h] = c.now.at;
            if let Some(p) = c.picture {
                let px = |v: f32| v.round() as i32;
                let (x, y) = (x - m.panel[0], y - m.panel[1]);
                let how = DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | DWM_TNP_VISIBLE,
                    rcDestination: RECT { left: px(x), top: px(y), right: px(x + w), bottom: px(y + h) }, rcSource: c.part,
                    opacity: (c.seen * 255.0) as u8, fVisible: (c.seen > 0.01).into(), ..Default::default()
                };
                let _ = unsafe { DwmUpdateThumbnailProperties(p, &how) };
            }
            let landed = (1.0 - near(c.now.at, c.to) / (70.0 * self.screen.scale as f32)).clamp(0.0, 1.0);
            c.frame.set(self.points([x - edge * 0.67, y - edge * 0.67, w + edge * 1.34, h + edge * 1.34]));
            let leaving = matches!(self.stage, Stage::Leave(_));
            c.alpha.set(if leaving { c.seen.min(veil) * (1.0 - self.gone()) } else { c.seen * veil * landed });
            c.name.set(if leaving { 0.0 } else { c.seen * c.wants * veil * landed * landed });
        }
        let l = &self.lives;
        l.ahead.set(self.points(self.ahead.at));
        l.behind.set(self.points(self.behind.at));
        l.seen.set(if m.shown.is_empty() { 0.0 } else { veil });
        let typed = !m.query.is_empty();
        l.panel.set(if m.strip { self.points(m.panel) } else { typed_place(self.screen) });
        l.other.set(if m.strip || typed { veil * if m.strip { 1.0 } else { 1.0 - self.gone() } } else { 0.0 });
        l.words.set(veil * (1.0 - self.gone()));
    }

    /// 0 while it is open, and 1 a moment after it was told to leave
    fn gone(&self) -> f32 {
        if let Stage::Leave(since) = self.stage { ((self.last - since) / 0.09).clamp(0.0, 1.0) as f32 } else { 0.0 }
    }

    fn step(&mut self, clock: f64) -> (bool, f32) {
        // A window that was busy does not jump to the end
        let dt = (clock - self.last).clamp(0.0, 0.034) as f32;
        self.last = clock;
        let still = !frames::animations();
        let dt = if still { 10.0 } else { dt };
        let strip = self.model.as_ref().is_some_and(|m| m.strip);
        let mut moves = false;
        let mut ring = self.picked();
        if let Stage::Leave(_) = self.stage && !strip {
            let (at, to) = (self.screen.at, self.to);
            let front = self.cards.first().map(|c| c.card.id);
            for c in &mut self.cards {
                // Who is there now, and not who was: the tiler is changing them
                match stands(c.card.id) {
                    Some(r) => (c.to, c.wants) = ([(r.left - at.0) as f32, (r.top - at.1) as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32], 1.0),
                    // It is on its way
                    None if Some(c.card.id) == to => {}
                    None => c.wants = 0.0,
                }
                if Some(c.card.id) == to.or(front) {
                    ring = Some(c.to);
                }
            }
        }
        let (fly, ahead, behind) = if matches!(self.stage, Stage::Leave(_)) { (LAND, LAND, LAND) } else { (FLY, AHEAD, BEHIND) };
        for c in &mut self.cards {
            moves |= c.now.step(c.to, fly, dt);
            let by = dt / 0.12;
            let old = c.seen;
            c.seen += (c.wants - c.seen).clamp(-by, by);
            moves |= c.seen != old;
        }
        if let Some(to) = ring {
            moves |= self.ahead.step(to, ahead, dt);
            moves |= self.behind.step(to, behind, dt);
        }
        let veil = match self.stage {
            Stage::Leave(since) => {
                let wait = if strip || still { 0.0 } else { LANDS };
                1.0 - ((clock - since - wait) / if still { 0.001 } else { FADES }).clamp(0.0, 1.0)
            }
            _ if still => 1.0,
            _ => ((clock - self.began) / COMES).clamp(0.0, 1.0),
        } as f32;
        (moves || veil < 1.0, veil)
    }
}

/// Where something begins that comes from nowhere
fn small([x, y, w, h]: Place) -> Place {
    [x + w * 0.1, y + h * 0.1, w * 0.8, h * 0.8]
}

/// In points
fn typed_place(s: Screen) -> Place {
    let (w, h) = ((s.size.0 as f64 / s.scale) as f32, (s.size.1 as f64 / s.scale) as f32);
    [(w - TYPED.0) / 2.0, h * 0.05 - TYPED.1 / 2.0 + 6.0, TYPED.0, TYPED.1]
}

pub fn setup(s: &mut Flight, waker: Waker) {
    s.hub.listen(waker);
}

pub fn poll(s: &mut Flight, clock: f64, tx: &mut Tx) -> bool {
    let old = s.stage;
    match s.stage {
        Stage::Warm if s.ready.get() || s.failed.get() || settings::now().switch > 1 => s.stage = Stage::Clear(0),
        Stage::Warm => {}
        Stage::Rest => return false,
        Stage::Open | Stage::Leave(_) => {
            let (moves, veil) = s.step(clock);
            s.draw(veil);
            #[cfg(debug_assertions)]
            FRAMES.lock().unwrap().push(clock);
            if matches!(s.stage, Stage::Leave(_)) && veil <= 0.0 {
                s.stage = Stage::Clear(0);
                let _ = unsafe { ShowWindowAsync(below(), SW_HIDE) };
            }
            let icons = s.hub.icons_ready();
            let news = std::mem::replace(&mut s.icons, icons) != icons;
            // At rest only the metal goes on, and it wakes by itself
            if moves || s.stage != Stage::Open {
                tx.wake_at(clock + FRAME);
            }
            return news || old != s.stage;
        }
        Stage::Clear(n) if n < 3 => {
            s.cards.clear();
            s.model = None;
            s.lives.seen.set(0.0);
            s.lives.other.set(0.0);
            s.stage = Stage::Clear(n + 1);
        }
        Stage::Clear(_) => {
            s.stage = Stage::Rest;
            s.visible(false);
            return true;
        }
    }
    tx.wake_at(clock + FRAME);
    old != s.stage
}

fn solid(c: u32) -> Color {
    Color::srgb(c)
}

/// The number of a workspace
fn space(name: &str, on: bool) -> El {
    let (fill, color) = if on { (accent(), solid(themes::now().bg)) } else { (solid(themes::now().raised), ink()) };
    row().h(20.0).min_w(20.0).px(6.0).center().radius(6.0).fill(fill).child(t(name.to_string(), SMALL, color))
}

fn card(s: &Flight, c: &Shown, i: usize, on: bool, strip: bool) -> Vec<El> {
    let [x, y, w, h] = s.points(c.to);
    let mut frame = at_once(el().key(format!("card-{i}"))).absolute(0.0, 0.0).size(w, h).live_rect(&c.frame).radius(ROUND).border(EDGE, solid(themes::now().line)).live_opacity(&c.alpha).center();
    if c.picture.is_none() {
        frame = frame.fill(solid(themes::now().panel)).child(dock::picture(&s.hub, &c.card.icon, &c.card.app, 48.0));
    }
    let title = if c.card.app.is_empty() { &c.card.title } else { &c.card.app };
    let mut name = at_once(row().key(format!("name-{i}"))).absolute(x, y + h + 7.0).size(w, 24.0).center().gap(7.0).live_opacity(&c.name);
    name = name.children((!c.card.space.is_empty()).then(|| space(&c.card.space, on))).child(dock::picture(&s.hub, &c.card.icon, &c.card.app, 18.0));
    if !strip {
        name = name.child(t(title.clone(), BODY, if on { ink() } else { muted() }).min_w(0.0).truncate());
    }
    vec![frame, name]
}

pub fn view(s: &Flight, cx: &mut Cx<Flight>) -> El {
    use crate::lang::tr;
    static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
    let spec = SPEC.get_or_init(|| ShaderSpec::new(concat!(include_str!("studio.wgsl"), include_str!("drop.wgsl"))));
    let status = cx.shader_status(spec);
    s.ready.set(status == rune::ShaderStatus::Ready || rune::is_headless());
    s.failed.set(status == rune::ShaderStatus::Failed);
    READY.fetch_or(s.ready.get(), Ordering::Release);
    let l = &s.lives;
    let flows = settings::now().flow && s.model.is_some() && !cx.is_reduced_motion();
    let strip = s.model.as_ref().is_some_and(|m| m.strip);
    let shader = ElementShader::new(spec).hide_while_compiling().clock(flows).live_f32(&l.seen).uniform_f32(THICK).uniform_f32(ROUND).uniform_f32(flows as u8 as f32)
        .live_vec4(&l.ahead).live_vec4(&l.behind).uniform_color(accent()).live_vec4(&l.panel).live_f32(&l.other).uniform_f32(if strip { 18.0 } else { TYPED.1 / 2.0 });
    let mut all = el().w_full().h_full();
    if let Some(m) = &s.model {
        for (n, (i, _)) in m.shown.iter().enumerate() {
            if let Some(c) = s.cards.get(*i) {
                all = all.children(card(s, c, *i, n == m.picked, strip));
            }
        }
        let typed = || row().gap(1.0).center_y().child(t(m.query.clone(), LARGE, ink())).child(el().w(2.0).h(20.0).fill(accent()));
        let words = at_once(row().key("words")).center().gap(10.0).live_opacity(&l.words);
        let none = || t(tr("Nenhuma janela", "No window"), LARGE, muted());
        if strip {
            let [x, y, w, h] = s.points(m.panel);
            let chosen = m.shown.get(m.picked).and_then(|p| s.cards.get(p.0));
            let mut foot = words.absolute(x + 24.0, y + h - 44.0).size(w - 48.0, 30.0);
            if !m.query.is_empty() {
                foot = foot.child(typed());
            }
            all = all.child(match chosen {
                Some(c) => foot.child(t(c.card.title.clone(), BODY, if m.query.is_empty() { ink() } else { muted() }).min_w(0.0).truncate()),
                None => foot.child(none()),
            });
        } else {
            let [x, y, w, h] = typed_place(s.screen);
            if !m.query.is_empty() {
                all = all.child(words.absolute(x, y).size(w, h).radius(h / 2.0).fill(solid(themes::now().panel)).child(typed()));
            }
            if m.shown.is_empty() {
                let (w, h) = ((s.screen.size.0 as f64 / s.screen.scale) as f32, (s.screen.size.1 as f64 / s.screen.scale) as f32);
                all = all.child(at_once(row().key("none")).absolute(0.0, h / 2.0 - 20.0).size(w, 40.0).center().child(none()));
            }
        }
    }
    all.child(el().key("drop").absolute(0.0, 0.0).w_full().h_full().shader(shader))
}

/// For the pictures: `--window switch-0 --scene voo`. `back`: how far the end of the drop still is
#[cfg(debug_assertions)]
pub fn pretend(s: &mut Flight, strip: bool, query: &str, back: f32) {
    let m = switch::pretend(s.screen, strip, query);
    s.cards = m.cards.iter().map(|c| Shown {
        card: c.clone(), picture: None, part: RECT::default(), now: Spring::default(), to: [0.0; 4], seen: 1.0, wants: 1.0, frame: Live::new([0.0; 4]), alpha: Live::new(0.0), name: Live::new(0.0),
    }).collect();
    s.take(m);
    s.cards.iter_mut().for_each(|c| c.now.at = c.to);
    let (to, from) = (s.picked().unwrap_or_default(), s.cards[0].to);
    s.ahead.at = std::array::from_fn(|i| to[i] + (from[i] - to[i]) * back * 0.25);
    s.behind.at = std::array::from_fn(|i| to[i] + (from[i] - to[i]) * back);
    s.stage = Stage::Rest;
    s.draw(1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn springs_arrive_and_never_pass() {
        // Also with frames of any length
        for dt in [0.002, 0.008, 0.034, 0.5] {
            let (mut s, to) = (Spring::new([0.0, 500.0, 10.0, 10.0]), [100.0, 0.0, 10.0, 300.0]);
            let mut n = 0;
            while s.step(to, FLY, dt) {
                assert!((0.0..=100.01).contains(&s.at[0]) && (-0.01..=500.0).contains(&s.at[1]), "{:?}", s.at);
                n += 1;
                assert!(n as f32 * dt < 1.5 + dt, "still moving");
            }
            assert_eq!(s.at, to);
        }
    }

    #[test]
    fn the_drop_stretches_on_its_way() {
        let (mut a, mut b, to) = (Spring::new([0.0; 4]), Spring::new([0.0; 4]), [400.0, 0.0, 0.0, 0.0]);
        let mut most = 0.0f32;
        for _ in 0..240 {
            a.step(to, AHEAD, 1.0 / 120.0);
            b.step(to, BEHIND, 1.0 / 120.0);
            assert!(a.at[0] >= b.at[0]);
            most = most.max(a.at[0] - b.at[0]);
        }
        assert!(most > 100.0 && a.at == to && b.at == to, "{most} {:?}", b.at);
    }
}
