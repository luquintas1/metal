//! The three buttons of the window in use, as drops of liquid metal: to minimize, to change the size and to close.
//! Windows does not let anyone draw on the window of another program, so they are a small window right over the real
//! ones, with the color of the title around the drops. It lets the mouse through: who is clicked is always the real
//! button, and so whatever the program does with it stays the same, also for `melt.rs`.
//!
//! Where they are is asked to Windows, for the frames that it draws, and to the program for the others. One that tells
//! nothing keeps its own: a drop in the wrong place would be worse.
use crate::pointer::{V2, V3, len, line, linear, mix, over, poured, solid, srgb};
use crate::{frames, melt, settings, sys};
use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CAPTION_BUTTON_BOUNDS, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::*;

const FRAME: Duration = Duration::from_millis(16);
/// Without anything that tells: the color of a title can change by itself
const SLOW: Duration = Duration::from_secs(1);
/// After the last change of size. A window that is being stretched changes in each frame
const CALM: Duration = Duration::from_millis(80);
/// A window that has just opened may not know yet where its buttons are
const TRIES: u8 = 5;
/// How far from the right edge they are looked for, and in steps of how much, in pixels
const REACH: i32 = 360;
const STEP: i32 = 3;
/// Rays in each direction, for each pixel
const RAYS: usize = 3;
/// The radius of a drop in the units of `pointer.rs`, where the light was made for this size
const DROP: f32 = 7.0;
const DANGER: u32 = 0xff4545;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Min,
    Size,
    Close,
}

/// One button. `left` and `right` count from the right edge of what is seen of the window, as that is what they follow
#[derive(Clone, Copy, Debug, PartialEq)]
struct Button {
    kind: Kind,
    left: i32,
    right: i32,
}

/// All of them, from the left, and how tall they are from the top of the window
#[derive(Clone, Debug, PartialEq)]
struct Row {
    cells: Vec<Button>,
    tall: i32,
}

impl Row {
    fn left(&self) -> i32 {
        self.cells[0].left
    }
    fn wide(&self) -> i32 {
        self.cells.last().unwrap().right - self.left()
    }
}

// ---- Where they are ----

/// The ones Windows draws. `bounds`: of all of them, from the right edge and the top
fn drawn_by_windows(bounds: RECT, sizes: bool) -> Option<Row> {
    let (wide, tall) = (bounds.right - bounds.left, bounds.bottom);
    if wide < 24 || tall < 12 {
        return None;
    }
    let kinds: &[Kind] = if sizes { &[Kind::Min, Kind::Size, Kind::Close] } else { &[Kind::Close] };
    let n = kinds.len() as i32;
    let cells = kinds.iter().zip(0..).map(|(&kind, i)| Button { kind, left: bounds.left + wide * i / n, right: bounds.left + wide * (i + 1) / n }).collect();
    Some(Row { cells, tall })
}

/// The ones a program draws, from what it answers for each `STEP` until the right edge
fn drawn_by_program(hits: &[u32], tall: i32) -> Option<Row> {
    let mut cells: Vec<Button> = vec![];
    for (i, hit) in hits.iter().enumerate() {
        let kind = match *hit { HTMINBUTTON => Kind::Min, HTMAXBUTTON => Kind::Size, HTCLOSE => Kind::Close, _ => continue };
        let left = (i as i32 - hits.len() as i32) * STEP;
        match cells.last_mut() {
            Some(c) if c.kind == kind && left - c.right <= STEP => c.right = left + STEP,
            _ => cells.push(Button { kind, left, right: left + STEP }),
        }
    }
    // The edge that changes the size of the window is over the last one
    let last = cells.last_mut()?;
    if last.right > -12 {
        last.right = 0;
    }
    let good = last.kind == Kind::Close && tall >= 16 && cells.len() <= 3 && cells.iter().all(|c| (20..100).contains(&(c.right - c.left)))
        && cells.windows(2).all(|w| w[1].left - w[0].right <= 2 * STEP && w[0].kind != w[1].kind);
    if !good {
        return None;
    }
    // Nothing of the real ones is seen between two drops
    (1..cells.len()).for_each(|i| cells[i - 1].right = cells[i].left);
    Some(Row { cells, tall })
}

fn seen(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32) }.ok()?;
    (r.right > r.left && r.bottom > r.top).then_some(r)
}

fn find(h: HWND, r: RECT) -> Option<Row> {
    unsafe {
        let (style, more) = (WINDOW_STYLE(GetWindowLongW(h, GWL_STYLE) as u32), GetWindowLongW(h, GWL_EXSTYLE) as u32);
        // A maximized one goes out of the screen by the width of its edges
        let (mut top, mut info) = (r.top, MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
        if IsZoomed(h).as_bool() && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
            top = top.max(info.rcWork.top);
        }
        let mut page = POINT::default();
        let _ = ClientToScreen(h, &mut page);
        if page.y - top >= 16 {
            if !style.contains(WS_SYSMENU) || more & (WS_EX_TOOLWINDOW.0 | WS_EX_CONTEXTHELP.0) != 0 {
                return None;
            }
            let (mut all, mut b) = (RECT::default(), RECT::default());
            GetWindowRect(h, &mut all).ok()?;
            DwmGetWindowAttribute(h, DWMWA_CAPTION_BUTTON_BOUNDS, &mut b as *mut _ as _, size_of::<RECT>() as u32).ok()?;
            let bounds = RECT { left: b.left + all.left - r.right, right: (b.right + all.left - r.right).min(0), top: 0, bottom: b.bottom + all.top - r.top };
            return drawn_by_windows(bounds, style.contains(WS_MINIMIZEBOX) || style.contains(WS_MAXIMIZEBOX));
        }
        let ask = |x: i32, y: i32| {
            let (at, mut hit) = ((y as u16 as isize) << 16 | x as u16 as isize, 0usize);
            (SendMessageTimeoutW(h, WM_NCHITTEST, WPARAM(0), LPARAM(at), SMTO_ABORTIFHUNG, 60, Some(&mut hit)).0 != 0).then_some(hit as u32)
        };
        let n = REACH.min(r.right - r.left) / STEP;
        let hits: Vec<u32> = (0..n).map_while(|i| ask(r.right - (n - i) * STEP + STEP / 2, top + 14)).collect();
        if hits.len() < n as usize {
            return None; // Busy, or of an administrator
        }
        let close = hits.iter().rposition(|x| *x == HTCLOSE)? as i32 - 3;
        let x = r.right - (n - close) * STEP;
        let end = (15..64).find(|y| ask(x, top + y) != Some(HTCLOSE)).unwrap_or(64);
        drawn_by_program(&hits, top - r.top + end)
    }
}

// ---- The drops ----

/// What a drop looks like now. Everything goes from 0 to 1
#[derive(Clone, Copy, Debug, PartialEq, Default)]
struct Look {
    /// The mouse is over it
    near: f32,
    down: f32,
    /// How far the light has gone. It only counts while it moves
    wave: f32,
}

/// How far a point is from the line of the sign, in units of a drop
fn sign(kind: Kind, zoomed: bool, p: V2) -> f32 {
    let square = |p: V2, half: f32| {
        let q = [p[0].abs() - half, p[1].abs() - half];
        (q[0].max(q[1]).min(0.0) + len([q[0].max(0.0), q[1].max(0.0)])).abs() - 0.6
    };
    match kind {
        Kind::Min => line(p, [-3.2, 0.0], [3.2, 0.0], 0.7),
        Kind::Size if zoomed => {
            let (front, back) = ([p[0] + 0.9, p[1] - 0.9], [p[0] - 1.1, p[1] + 1.1]);
            // Only what is not behind the first one
            let hidden = 2.8 - front[0].abs().max(front[1].abs());
            square(front, 2.1).min(square(back, 2.1).max(hidden))
        }
        Kind::Size => square(p, 2.9),
        Kind::Close => line(p, [-2.6, -2.6], [2.6, 2.6], 0.7).min(line(p, [-2.6, 2.6], [2.6, -2.6], 0.7)),
    }
}

/// How large a drop is, in pixels, in a button of this size
fn radius(wide: i32, tall: i32, d: Look) -> f32 {
    (tall.min(36) as f32).min(wide as f32 * 0.72) * mix(0.25, 0.32, d.near) * (1.0 - 0.14 * d.down)
}

/// One button as BGRA, without what is behind it
fn paint(c: &Button, tall: i32, zoomed: bool, d: Look, accent: u32, back: [u8; 3]) -> Vec<u8> {
    let wide = c.right - c.left;
    let r = radius(wide, tall, d);
    let middle = [wide as f32 / 2.0, tall as f32 / 2.0];
    let (own, red) = (linear(accent), linear(DANGER));
    let tint: V3 = std::array::from_fn(|i| if c.kind == Kind::Close { mix(own[i], red[i], d.near) } else { own[i] });
    let behind = linear((back[0] as u32) << 16 | (back[1] as u32) << 8 | back[2] as u32);
    let k = DROP / r;
    let drop = |p: V2| len(p) - DROP;
    // Seen without the mouse too, or nobody would know which one is which
    let ink = mix(0.75, 0.95, d.near);
    // The metal is calm behind the sign, and moves only around it
    let plate: V3 = tint.map(|t| mix(t, 1.0, 0.3) * 0.85);
    let mut px = Vec::with_capacity((wide * tall * 4) as usize);
    for y in 0..tall {
        for x in 0..wide {
            let far = len([x as f32 + 0.5 - middle[0], y as f32 + 0.5 - middle[1]]);
            if far > r + 3.0 {
                px.extend([back[2], back[1], back[0], 255]);
                continue;
            }
            let mut sum = [0.0f32; 3];
            for ray in 0..RAYS * RAYS {
                let part = |i: usize| (i as f32 + 0.5) / RAYS as f32;
                let p = [(x as f32 + part(ray % RAYS) - middle[0]) * k, (y as f32 + part(ray / RAYS) - middle[1]) * k];
                let mut light = poured(&drop, p, tint, (0.2 * d.near, d.wave));
                let calm = ((-drop(p) - 0.8) / 2.2).clamp(0.0, 1.0) * 0.72;
                light = over(solid(plate, calm), light);
                if drop(p) < 0.0 && sign(c.kind, zoomed, p) < 0.0 {
                    light = over(solid([0.004; 3], ink), light);
                }
                let all = over(light, solid(behind, 1.0));
                (0..3).for_each(|i| sum[i] += all[i]);
            }
            let [r, g, b] = sum.map(|s| srgb(s / (RAYS * RAYS) as f32));
            px.extend([b, g, r, 255]);
        }
    }
    px
}

/// The color of the title: the one there is most of in a piece of it. BGRA in, RGB out
fn common(px: &[u8]) -> Option<[u8; 3]> {
    let mut all: Vec<[u8; 3]> = px.chunks_exact(4).map(|p| [p[2], p[1], p[0]]).collect();
    all.sort_unstable();
    all.chunk_by(|a, b| a == b).max_by_key(|c| c.len()).map(|c| c[0])
}

// ---- Over the window ----

thread_local! {
    static DIRTY: Cell<bool> = const { Cell::new(true) };
    static MOVED: Cell<bool> = const { Cell::new(false) };
}
static THREAD: AtomicU32 = AtomicU32::new(0);
#[cfg(debug_assertions)]
static ME: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// `metal --buttons` says which window it is, and where the mouse would be
#[cfg(debug_assertions)]
static PRETEND: std::sync::Mutex<Option<(isize, Option<(i32, i32)>, bool)>> = std::sync::Mutex::new(None);

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object == OBJID_CURSOR.0 {
        MOVED.set(true);
    } else if object == OBJID_WINDOW.0 && child == 0 && unsafe { GetAncestor(hwnd, GA_ROOT) } == hwnd {
        DIRTY.set(true);
    }
}

fn front() -> isize {
    #[cfg(debug_assertions)]
    if let Some(p) = *PRETEND.lock().unwrap() {
        return p.0;
    }
    sys::foreground()
}

/// Where the mouse is, and whether its button is down
fn mouse() -> (POINT, bool) {
    #[cfg(debug_assertions)]
    if let Some(p) = *PRETEND.lock().unwrap() {
        return (p.1.map_or(POINT { x: -32000, y: -32000 }, |(x, y)| POINT { x, y }), p.2);
    }
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
        (p, GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0)
    }
}

/// Whether what is seen at a point is this window. Ours let the mouse through, and don't count
fn shows(h: HWND, p: POINT) -> bool {
    unsafe { GetAncestor(WindowFromPoint(p), GA_ROOT) == h }
}

fn wanted(id: isize) -> bool {
    let h = HWND(id as _);
    let (mut pid, mut cloaked) = (0, 0u32);
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        id != 0 && pid != std::process::id() && cloaked == 0 && IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool()
            && GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 && sys::full_screen(id).is_none() && !melt::holds(id)
    }
}

struct Buttons {
    me: HWND,
    window: isize,
    /// Of what is seen of the window
    at: RECT,
    zoomed: bool,
    row: Option<Row>,
    /// When to look for them again, and how many times that was in vain
    look: Option<Instant>,
    tries: u8,
    drops: [Look; 3],
    back: Option<[u8; 3]>,
    colored: Instant,
    /// Since when it is over this window
    since: Instant,
    /// Everything that the picture was made of
    shown: Option<(Row, [Look; 3], [u8; 3], bool, u32, u8)>,
    px: Vec<Vec<u8>>,
    place: Option<(i32, i32)>,
    last: Instant,
}

impl Buttons {
    fn hide(&mut self) {
        if self.place.take().is_some() {
            let _ = unsafe { ShowWindow(self.me, SW_HIDE) };
        }
        (self.shown, self.drops) = (None, Default::default());
    }

    /// Follows the window. Gives whether something still moves, and has to come again in the next frame
    fn update(&mut self) -> bool {
        let id = front();
        let h = HWND(id as _);
        let now = Instant::now();
        let Some(at) = wanted(id).then(|| seen(h)).flatten() else {
            self.hide();
            self.window = 0;
            return false;
        };
        let zoomed = unsafe { IsZoomed(h) }.as_bool();
        if id != self.window {
            self.hide();
            (self.window, self.row, self.look, self.tries, self.back, self.since) = (id, None, Some(now), 0, None, now);
        } else if (at.right - at.left, at.bottom - at.top, zoomed) != (self.at.right - self.at.left, self.at.bottom - self.at.top, self.zoomed) {
            (self.look, self.tries) = (Some(now + CALM), 0);
        }
        (self.at, self.zoomed) = (at, zoomed);
        if self.look.is_some_and(|t| t <= now) {
            self.row = find(h, at);
            self.tries += 1;
            self.look = (self.row.is_none() && self.tries < TRIES).then(|| now + SLOW / 2);
        }
        let Some(row) = self.row.clone() else {
            self.hide();
            return self.look.is_some_and(|t| t < now + CALM * 2);
        };
        let corner = (at.right + row.left(), at.top);

        // Windows fades the title when the focus comes, so in the beginning it is looked at more
        let often = if self.since.elapsed() < Duration::from_millis(700) { FRAME * 3 } else { SLOW - FRAME };
        if self.back.is_none() || self.colored.elapsed() >= often {
            let strip = RECT { left: corner.0 - 7, right: corner.0 - 2, top: at.top + row.tall / 4, bottom: at.top + row.tall };
            // What glides is over the title, and it is not the title
            if !crate::slide::active() && shows(h, POINT { x: strip.left, y: strip.top }) && shows(h, POINT { x: strip.right, y: strip.bottom - 1 }) {
                self.back = melt::copy(strip).and_then(|(_, _, px)| common(&px)).or(self.back);
            }
            self.colored = now;
        }
        let Some(back) = self.back else { return false };

        let moves = frames::animations();
        let step = self.last.elapsed().min(Duration::from_millis(50)).as_secs_f32();
        self.last = now;
        let (mouse, down) = mouse();
        let inside = (at.top..at.top + row.tall).contains(&mouse.y) && shows(h, mouse);
        let (mut busy, flows) = (false, moves && settings::now().flow);
        for (c, d) in row.cells.iter().zip(&mut self.drops) {
            let over = inside && (at.right + c.left..at.right + c.right).contains(&mouse.x);
            let toward = |v: &mut f32, to: f32, long: f32| {
                let by = if moves { step / long } else { 1.0 };
                *v = if *v < to { (*v + by).min(to) } else { (*v - by).max(to) };
                *v != to
            };
            let went = toward(&mut d.near, over as u8 as f32, 0.14) | toward(&mut d.down, (over && down) as u8 as f32, 0.07);
            // Not for as long as the mouse stays: one left there would never let the computer rest
            if flows && d.near > 0.0 && d.wave < 13.0 {
                d.wave += step * 3.2 * d.near;
            } else if d.near == 0.0 {
                d.wave = 0.0;
            }
            // Over it, it has to see the button go down too, and nobody tells that
            busy |= went || over;
        }
        let alpha = if moves { (self.since.elapsed().as_secs_f32() / 0.16 * 255.0).min(255.0) as u8 } else { 255 };
        busy |= alpha < 255 || self.since.elapsed() < Duration::from_millis(700) || self.look.is_some();
        self.draw(row, back, zoomed, alpha, corner);
        self.rise(h);
        busy
    }

    fn draw(&mut self, row: Row, back: [u8; 3], zoomed: bool, alpha: u8, corner: (i32, i32)) {
        let accent = settings::now().accent;
        let new = (row, self.drops.map(|d| Look { near: ease(d.near), down: ease(d.down), ..d }), back, zoomed, accent, alpha);
        if self.shown.as_ref() == Some(&new) {
            if self.place != Some(corner) {
                let _ = unsafe { SetWindowPos(self.me, None, corner.0, corner.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
                self.place = Some(corner);
            }
            return;
        }
        // Only the ones that changed are painted again
        let same = self.shown.as_ref().is_some_and(|o| (&o.0, o.2, o.3, o.4) == (&new.0, new.2, new.3, new.4));
        self.px.resize(new.0.cells.len(), vec![]);
        for (i, c) in new.0.cells.iter().enumerate() {
            if !same || self.shown.as_ref().is_none_or(|o| o.1[i] != new.1[i]) {
                self.px[i] = paint(c, new.0.tall, zoomed, new.1[i], accent, back);
            }
        }
        if give(self.me, &new.0, &self.px, zoomed, alpha, corner) {
            if self.place.replace(corner).is_none() {
                let _ = unsafe { ShowWindow(self.me, SW_SHOWNOACTIVATE) };
            }
            self.shown = Some(new);
        }
    }

    /// Right over the window, and so under its round corners and the metal of the focus (`frames.rs`)
    fn rise(&self, h: HWND) {
        unsafe {
            let above = GetWindow(h, GW_HWNDPREV).unwrap_or_default();
            if above != self.me {
                let _ = SetWindowPos(self.me, if above.is_invalid() { HWND_TOP } else { above }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
}

fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Puts the pictures of the buttons, side by side, in the window
fn give(me: HWND, row: &Row, cells: &[Vec<u8>], zoomed: bool, alpha: u8, (x, y): (i32, i32)) -> bool {
    let (wide, tall) = (row.wide(), row.tall);
    unsafe {
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: wide, biHeight: -tall, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let Ok(map) = CreateDIBSection(None, &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0) else { return false };
        let px = std::slice::from_raw_parts_mut(bits as *mut u8, (wide * tall * 4) as usize);
        px.fill(0);
        for (c, own) in row.cells.iter().zip(cells) {
            let (from, w) = ((c.left - row.left()) as usize * 4, (c.right - c.left) as usize * 4);
            for (line, part) in px.chunks_exact_mut(wide as usize * 4).zip(own.chunks_exact(w)) {
                line[from..from + w].copy_from_slice(part);
            }
        }
        // The line that Windows draws around a window stays
        if !zoomed {
            px[..wide as usize * 4].fill(0);
        }
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, map);
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: alpha, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let done = UpdateLayeredWindow(me, None, Some(&POINT { x, y }), Some(&SIZE { cx: wide, cy: tall }), dc, Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA).is_ok();
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(map);
        done
    }
}

/// The settings are others
pub fn follow() {
    let thread = THREAD.load(Ordering::Acquire);
    if thread != 0 {
        let _ = unsafe { PostThreadMessageW(thread, WM_APP, WPARAM(0), LPARAM(0)) };
    }
}

pub fn run() {
    std::thread::spawn(|| unsafe {
        let Some(me) = crate::corners::window(false) else { return };
        THREAD.store(GetCurrentThreadId(), Ordering::Release);
        #[cfg(debug_assertions)]
        ME.store(me.0 as isize, Ordering::Relaxed);
        let now = Instant::now();
        let mut all = Buttons {
            me, window: 0, at: RECT::default(), zoomed: false, row: None, look: None, tries: 0, drops: Default::default(), back: None, colored: now, since: now,
            shown: None, px: vec![], place: None, last: now,
        };
        let mut hooks: Vec<HWINEVENTHOOK> = vec![];
        let (mut busy, mut ran) = (false, now);
        loop {
            let on = settings::now().buttons;
            if on && hooks.is_empty() {
                hooks = [
                    (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
                    (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
                    (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
                    // The mouse too
                    (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
                    (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
                ].map(|(a, b)| SetWinEventHook(a, b, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT)).into();
                DIRTY.set(true);
            } else if !on && !hooks.is_empty() {
                hooks.drain(..).for_each(|h| _ = UnhookWinEvent(h));
                all.hide();
                (all.window, busy) = (0, false);
            }
            let rest = if !on { u32::MAX } else { if busy { FRAME } else { SLOW }.saturating_sub(ran.elapsed()).as_millis() as u32 };
            MsgWaitForMultipleObjectsEx(None, rest, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.hwnd.is_invalid() && m.message == WM_APP {
                    DIRTY.set(true);
                }
                DispatchMessageW(&m);
            }
            if !settings::now().buttons {
                continue;
            }
            // The mouse only matters when it comes to them. Then `busy` follows it until it leaves
            let came = MOVED.take() && all.place.is_some_and(|(x, y)| {
                let (p, row) = (mouse().0, all.row.as_ref());
                row.is_some_and(|r| (x..x + r.wide()).contains(&p.x) && (y..y + r.tall).contains(&p.y))
            });
            // A window that moves is followed at once, and not in the next frame
            if DIRTY.take() || (came && !busy) || ran.elapsed() >= if busy { FRAME } else { SLOW } {
                ran = Instant::now();
                busy = all.update();
            }
        }
    });
}

/// `metal --buttons <folder> [class]`: the drops over a window of its own, or over the first one of that class, beside a
/// Metal that is in use. Only what is in the place of the buttons is kept. Neither the mouse nor any button is used
#[cfg(debug_assertions)]
pub mod trial {
    use super::*;
    use std::fmt::Write;

    pub fn run(args: &[String]) {
        let folder = args.first().cloned().unwrap_or(".".into());
        let _ = std::fs::create_dir_all(&folder);
        let log = look(&folder, args.get(1).map(String::as_str));
        let _ = std::fs::write(format!("{folder}/log.txt"), log);
    }

    fn first(class: &str) -> Option<isize> {
        sys::windows(&|_| false).into_iter().find(|&h| {
            sys::class(HWND(h as _)) == class && seen(HWND(h as _)).is_some_and(|r| find(HWND(h as _), r).is_some())
        })
    }

    fn look(folder: &str, class: Option<&str>) -> String {
        unsafe { windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }.ok();
        sys::init_com();
        let (mut log, start) = (String::new(), Instant::now());
        while class.is_none() && crate::tiler::trial::idle() < 3 {
            if start.elapsed() > Duration::from_secs(40) {
                return "o computador estava em uso\n".into();
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let mut child = class.is_none().then(|| std::process::Command::new(std::env::current_exe().unwrap()).args(["--a-page", "300", "200", "900", "500"]).spawn().ok()).flatten();
        std::thread::sleep(Duration::from_millis(1500));
        if let Some(id) = first(class.unwrap_or("MetalPage")) {
            let h = HWND(id as _);
            let (r, pretend) = (seen(h).unwrap(), |at, down| *PRETEND.lock().unwrap() = Some((id, at, down)));
            let row = find(h, r).unwrap();
            let _ = writeln!(log, "{row:?}");
            let part = RECT { left: r.right + row.left() - 20, right: r.right + 6, top: r.top - 6, bottom: r.top + row.tall + 6 };
            let keep = |name: &str| if let Some((w, tall, px)) = melt::copy(part) {
                // Only four times as large
                let (wide, high) = (w as usize * 4, tall as usize * 4);
                let big = (0..wide * high).flat_map(|i| { let at = (i / wide / 4 * w as usize + i % wide / 4) * 4; [px[at], px[at + 1], px[at + 2], 255] }).collect();
                if let Ok(png) = crate::shot::png(&crate::still::Cut { wide: wide as i32, tall: high as i32, px: big }) {
                    let _ = std::fs::write(format!("{folder}/{name}.png"), png);
                }
            };
            keep("0-windows");
            settings::change(|s| s.buttons = true);
            pretend(None, false);
            super::run();
            std::thread::sleep(Duration::from_millis(1500));
            keep("1-rest");
            for (i, c) in row.cells.iter().enumerate() {
                let at = (r.right + (c.left + c.right) / 2, r.top + row.tall / 2);
                pretend(Some(at), false);
                follow();
                std::thread::sleep(Duration::from_millis(600));
                keep(&format!("{}-{:?}", i + 2, c.kind));
                let _ = writeln!(log, "{:?}: o clique chega na janela: {}", c.kind, shows(h, POINT { x: at.0, y: at.1 }));
            }
            let c = row.cells.last().unwrap();
            pretend(Some((r.right + (c.left + c.right) / 2, r.top + row.tall / 2)), true);
            std::thread::sleep(Duration::from_millis(400));
            keep("5-down");
            pretend(None, false);
            std::thread::sleep(Duration::from_millis(500));
            if child.is_some() {
                // The Metal in use may take it back, so what counts is each moment and not only the end
                let (mut places, mut late, mut worst, mut since) = (0, 0u32, Duration::ZERO, None::<Instant>);
                let (mut old, start) = (r, Instant::now());
                for step in 1..=40 {
                    let _ = unsafe { SetWindowPos(h, None, r.left - step * 5, r.top + step * 3, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
                    let next = start + FRAME * step as u32;
                    while Instant::now() < next {
                        let to = seen(h).unwrap_or_default();
                        places += (to != old) as i32;
                        old = to;
                        let (mut mine, me) = (RECT::default(), HWND(ME.load(Ordering::Relaxed) as _));
                        let _ = unsafe { GetWindowRect(me, &mut mine) };
                        if (mine.left, mine.top) == (to.right + row.left(), to.top) {
                            worst = worst.max(since.take().map_or(Duration::ZERO, |s| s.elapsed()));
                        } else if since.is_none() {
                            (since, late) = (Some(Instant::now()), late + 1);
                        }
                        std::thread::sleep(Duration::from_millis(1));
                    }
                }
                let _ = writeln!(log, "a janela esteve em {places} lugares; os botões ficaram para trás {late} vezes, por até {} ms; no fim estão com ela: {}", worst.as_millis(), since.is_none());
            }
        } else {
            let _ = writeln!(log, "nenhuma janela que diga onde estão os botões");
        }
        if let Some(c) = &mut child {
            let _ = c.kill();
        }
        log
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hits(runs: &[(u32, i32)]) -> Vec<u32> {
        runs.iter().flat_map(|&(hit, wide)| std::iter::repeat_n(hit, (wide / STEP) as usize)).collect()
    }

    #[test]
    fn finds_what_programs_draw() {
        // As the Explorer and Chrome answer: the title, the three, and the edge of the window
        let row = drawn_by_program(&hits(&[(HTCAPTION, 120), (HTMINBUTTON, 45), (HTMAXBUTTON, 45), (HTCLOSE, 42), (HTRIGHT, 6)]), 30).unwrap();
        assert_eq!(row.cells.iter().map(|c| c.kind).collect::<Vec<_>>(), [Kind::Min, Kind::Size, Kind::Close]);
        assert_eq!((row.left(), row.wide(), row.cells[2].right), (-138, 138, 0));
        // One that says nothing keeps its own, and so does one that says something strange
        assert_eq!(drawn_by_program(&hits(&[(HTCAPTION, 120), (HTCLIENT, 170)]), 30), None);
        assert_eq!(drawn_by_program(&hits(&[(HTMINBUTTON, 45), (HTCLIENT, 45), (HTCLOSE, 45)]), 30), None);
        assert_eq!(drawn_by_program(&hits(&[(HTCLOSE, 300)]), 30), None);
        assert_eq!(drawn_by_program(&[], 30), None);
    }

    #[test]
    fn a_dialog_has_only_one() {
        let bounds = |left| RECT { left, top: 0, right: 0, bottom: 30 };
        assert_eq!(drawn_by_windows(bounds(-46), false).unwrap().cells, [Button { kind: Kind::Close, left: -46, right: 0 }]);
        let three = drawn_by_windows(bounds(-139), true).unwrap();
        assert_eq!((three.cells.len(), three.left(), three.wide()), (3, -139, 139));
        assert!(three.cells.windows(2).all(|w| w[0].right == w[1].left));
        assert_eq!(drawn_by_windows(bounds(0), true), None);
    }

    #[test]
    fn a_drop_stays_in_its_button() {
        let back = [30, 30, 30];
        for (wide, tall) in [(46, 30), (24, 22), (92, 60), (46, 48)] {
            for near in [0.0, 1.0] {
                let c = Button { kind: Kind::Close, left: -wide, right: 0 };
                let px = paint(&c, tall, false, Look { near, ..Default::default() }, 0xff9e64, back);
                assert_eq!(px.len(), (wide * tall * 4) as usize);
                let at = |x: i32, y: i32| &px[((y * wide + x) * 4) as usize..][..3];
                let edge = (0..wide).flat_map(|x| [(x, 0), (x, tall - 1)]).chain((0..tall).flat_map(|y| [(0, y), (wide - 1, y)]));
                assert!(edge.into_iter().all(|(x, y)| at(x, y) == back), "{wide}x{tall} {near}");
                assert_ne!(at(wide / 2 + 2, tall / 2 - 2), back);
            }
        }
    }

    #[test]
    fn the_title_is_the_color_there_is_most_of() {
        let px: Vec<u8> = [[1, 2, 3, 255], [9, 9, 9, 255], [1, 2, 3, 255]].concat();
        assert_eq!(common(&px), Some([3, 2, 1]));
        assert_eq!(common(&[]), None);
    }
}
