//! Windows that glide to their new places, when the tiler changes them. Windows does not let the window of another
//! program be moved smoothly: each size makes it draw everything again. So the real ones go straight to their places,
//! unseen behind a picture of the desktop, and what glides over it is what Windows shows of them, live, as in the
//! previews of its taskbar. Nothing is captured, and the graphics card does all of it.
//!
//! All of this lets the mouse through: a click goes to the real window, that is already there.
use crate::tree::{Id, Rect};
use crate::{corners, frames, melt, place, settings, sys};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// How long it takes. It is nearly there after a third of it
const LONG: Duration = Duration::from_millis(260);
/// How long a program has to get to its place, after which what is there is shown
const PATIENCE: Duration = Duration::from_millis(150);
/// The tiler waits for the picture, but never longer than this
const WAIT: Duration = Duration::from_millis(80);
/// Less than this, in pixels, is only a step of the shortcuts that change the size
const FAR: i32 = 48;
/// More than these would not be seen anyway
const MOST: usize = 16;

/// One window that changes its place
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub id: Id,
    pub to: Rect,
    /// It was not on this monitor
    pub comes: bool,
}

struct Order {
    area: Rect,
    moves: Vec<Move>,
    /// On this monitor until now, and not anymore
    gone: HashSet<Id>,
    ready: Sender<()>,
}

static ORDERS: OnceLock<Mutex<Sender<Order>>> = OnceLock::new();
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// What is on the screen is not the windows themselves
pub fn active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

pub fn wanted() -> bool {
    settings::now().slide && frames::animations()
}

pub fn far(a: &Rect, b: &Rect) -> bool {
    [(a.x, b.x), (a.y, b.y), (a.right(), b.right()), (a.bottom(), b.bottom())].iter().any(|(a, b)| (a - b).abs() >= FAR)
}

/// These are about to go to their places in `area`. Returns when what is seen does not change with them anymore
pub fn go(area: Rect, moves: Vec<Move>, gone: HashSet<Id>) {
    let send = ORDERS.get_or_init(|| {
        let (send, orders) = channel();
        std::thread::spawn(move || run(orders));
        Mutex::new(send)
    });
    let (ready, told) = channel();
    if send.lock().unwrap().send(Order { area, moves, gone, ready }).is_ok() {
        let _ = told.recv_timeout(WAIT);
    }
}

fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}

fn between(a: &Rect, b: &Rect, k: f32) -> Rect {
    // By its edges, so that two windows side by side stay side by side
    let mix = |a: i32, b: i32| a + ((b - a) as f32 * k).round() as i32;
    let (x, y) = (mix(a.x, b.x), mix(a.y, b.y));
    Rect::new(x, y, mix(a.right(), b.right()) - x, mix(a.bottom(), b.bottom()) - y)
}

/// The part of a window that fills a place of size `to` when it has the size `own`. What is larger than the place is cut,
/// as if its edge passed over it, and what is smaller stretches
fn part(own: (i32, i32), to: (i32, i32)) -> (i32, i32) {
    (own.0.min(to.0), own.1.min(to.1))
}

fn seen(h: HWND) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32) }.ok()?;
    (r.right > r.left && r.bottom > r.top).then(|| Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top))
}

/// What is seen in `area` of other programs, and of the ones that move, from the front to the back. What is always on top stays over all of this
fn visible(area: &Rect, moves: &[Move]) -> Vec<(Id, Rect)> {
    let mut out = vec![];
    let mut next = unsafe { GetTopWindow(None) };
    for _ in 0..3000 {
        let Ok(h) = next else { break };
        if h.is_invalid() {
            break;
        }
        unsafe {
            next = GetWindow(h, GW_HWNDNEXT);
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || IsZoomed(h).as_bool() || ex & (WS_EX_TRANSPARENT.0 | WS_EX_TOPMOST.0) != 0 {
                continue;
            }
            let (mut pid, mut cloaked) = (0, 0u32);
            GetWindowThreadProcessId(h, Some(&mut pid));
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
            let ours = pid == std::process::id() && !moves.iter().any(|m| m.id == h.0 as Id);
            if ours || cloaked != 0 || melt::holds(h.0 as Id) || matches!(sys::class(h).as_str(), "Progman" | "WorkerW") {
                continue;
            }
        }
        if let Some(r) = seen(h) && r.x < area.right() && area.x < r.right() && r.y < area.bottom() && area.y < r.bottom() {
            out.push((h.0 as Id, r));
        }
    }
    out
}

/// One window, as it is seen on the cover
struct Host {
    of: Id,
    shows: isize,
    from: Rect,
    to: Rect,
    now: Rect,
    moves: bool,
    /// Its four corners, and the four edges when it is the one in use
    trims: Vec<isize>,
}

impl Host {
    fn drop(&self) {
        for t in self.trims.iter().chain([&self.shows]) {
            let _ = unsafe { DwmUnregisterThumbnail(*t) };
        }
    }
}

fn window() -> Option<HWND> {
    unsafe {
        let class = w!("MetalSlide");
        // Only the first time does something
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(frames::plain_proc), lpszClassName: class, ..Default::default() });
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let h = CreateWindowExW(style, class, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).ok()?;
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
        // Windows would fade it in
        let still = BOOL(1);
        let _ = DwmSetWindowAttribute(h, DWMWA_TRANSITIONS_FORCEDISABLED, &still as *const _ as _, 4);
        Some(h)
    }
}

/// The last window of the ones always on top that is not ours: all of this goes under it
fn last_on_top(ours: &[HWND]) -> Option<HWND> {
    let mut last = None;
    let mut next = unsafe { GetTopWindow(None) };
    for _ in 0..3000 {
        let Ok(h) = next else { break };
        if h.is_invalid() || unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 == 0 {
            break;
        }
        if !ours.contains(&h) {
            last = Some(h);
        }
        next = unsafe { GetWindow(h, GW_HWNDNEXT) };
    }
    last
}

/// How much of the color of the focus is seen around the window in use
const RIM: i32 = 2;

/// The corners of all of them side by side, a line for each window, and after them a piece of the color of the focus.
/// It is a window that is never on the screen: what glides are previews of its parts, or they would come a frame after
/// the windows they are over. `ends`: where each window stops, whose desktop is behind its corners, and its rim
fn atlas(me: HWND, ends: &[(Rect, i32)], radius: i32) {
    let side = radius + RIM;
    let (wide, tall) = (4 * side + PIECE, (ends.len() as i32 * side).max(PIECE));
    let [_, red, green, blue] = settings::now().accent.to_be_bytes();
    unsafe {
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: wide, biHeight: -tall, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let Ok(map) = CreateDIBSection(None, &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0) else { return };
        let px = std::slice::from_raw_parts_mut(bits as *mut [u8; 4], (wide * tall) as usize);
        px.fill([0; 4]);
        for (n, &(r, rim)) in ends.iter().enumerate() {
            let own = radius + rim;
            for (c, &(right, bottom)) in CORNERS.iter().enumerate() {
                let at = corner_of(&r, own, rim, right, bottom);
                for i in 0..own * own {
                    let (x, y) = (i % own, i / own);
                    let (desktop, line) = corner(if right { own - 1 - x } else { x }, if bottom { own - 1 - y } else { y }, radius, rim);
                    if desktop + line <= 0.0 {
                        continue;
                    }
                    let [dr, dg, db] = if desktop > 0.0 { frames::behind(at.x + x, at.y + y) } else { [0; 3] };
                    let mix = |d: u8, l: u8| (d as f32 * desktop + l as f32 * line) as u8;
                    px[((n as i32 * side + y) * wide + c as i32 * side + x) as usize] = [mix(db, blue), mix(dg, green), mix(dr, red), ((desktop + line).min(1.0) * 255.0) as u8];
                }
            }
        }
        (0..PIECE * PIECE).for_each(|i| px[(i / PIECE * wide + 4 * side + i % PIECE) as usize] = [blue, green, red, 255]);
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, map);
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let _ = UpdateLayeredWindow(me, None, Some(&POINT { x: -32000, y: -32000 }), Some(&SIZE { cx: wide, cy: tall }), dc, Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(map);
        let _ = ShowWindow(me, SW_SHOWNOACTIVATE);
    }
}

const PIECE: i32 = 8;
/// Whether it is at the right, and at the bottom
const CORNERS: [(bool, bool); 4] = [(false, false), (true, false), (false, true), (true, true)];

/// Where a corner of `side` is, with the rim that goes out of the window
fn corner_of(r: &Rect, side: i32, rim: i32, right: bool, bottom: bool) -> Rect {
    Rect::new(if right { r.right() + rim - side } else { r.x - rim }, if bottom { r.bottom() + rim - side } else { r.y - rim }, side, side)
}

/// Shows a part of another window here. Both from the corners of their windows
fn show(preview: isize, to: Rect, from: Rect, opacity: u8, visible: bool) {
    let rect = |r: Rect| RECT { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() };
    let how = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
        rcDestination: rect(to),
        rcSource: rect(from),
        opacity,
        fVisible: visible.into(),
        fSourceClientAreaOnly: false.into(),
    };
    let _ = unsafe { DwmUpdateThumbnailProperties(preview, &how) };
}

/// The previews do not have it: the ones without the focus let the desktop through
fn opacity(h: HWND) -> u8 {
    let (mut alpha, mut how) = (255u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
    let found = unsafe { GetLayeredWindowAttributes(h, None, Some(&mut alpha), Some(&mut how)) };
    if found.is_ok() && how.contains(LWA_ALPHA) { alpha } else { 255 }
}

/// One pixel of a corner, `x` and `y` from the outside. How much of it is the desktop and how much the rim. 0 to 1
fn corner(x: i32, y: i32, radius: i32, rim: i32) -> (f32, f32) {
    let all = (radius + rim) as f32;
    let far = (all - x as f32 - 0.5).hypot(all - y as f32 - 0.5);
    let out = |r: i32| (far - r as f32 + 0.5).clamp(0.0, 1.0);
    // Outside of the window there is nothing to hide
    let desktop = if x < rim || y < rim { 0.0 } else { out(radius + rim) };
    (desktop, if rim > 0 { out(radius) * (1.0 - out(radius + rim)) } else { 0.0 })
}

/// What glides on one monitor
struct Stage {
    area: Rect,
    /// The desktop, and over it the windows. All of them are drawn by Windows in the same moment
    cover: HWND,
    /// From the front to the back
    hosts: Vec<Host>,
    start: Instant,
    radius: i32,
    front: Id,
    atlas: HWND,
}

impl Stage {
    fn new(area: Rect) -> Option<Stage> {
        Some(Stage { area, cover: window()?, hosts: vec![], start: Instant::now(), radius: 0, front: 0, atlas: corners::window(false)? })
    }

    fn begin(&mut self, moves: &[Move], gone: &HashSet<Id>) {
        let running = !self.hosts.is_empty();
        let same = |h: &Host| moves.iter().find(|m| m.id == h.of).is_none_or(|m| m.to == h.to);
        if running && self.hosts.iter().all(same) && moves.iter().all(|m| self.hosts.iter().any(|h| h.of == m.id)) && !self.hosts.iter().any(|h| gone.contains(&h.of)) {
            return;
        }
        let scale = place::screens().iter().find(|s| Rect::new(s.at.0, s.at.1, s.size.0 as i32, s.size.1 as i32).has(self.area.middle())).map_or(1.0, |s| s.scale);
        (self.radius, self.front) = (corners::pixels(scale), sys::foreground());
        let old = std::mem::take(&mut self.hosts);
        let mut all: Vec<(Id, Rect)> = visible(&self.area, moves).into_iter().filter(|(id, _)| !gone.contains(id)).collect();
        // From another monitor, or from nowhere: it is not here yet
        for m in moves.iter().filter(|m| m.comes) {
            all.retain(|a| a.0 != m.id);
            all.insert(0, (m.id, Rect::new(m.to.x + m.to.w / 20, m.to.y + m.to.h / 20, m.to.w * 9 / 10, m.to.h * 9 / 10)));
        }
        all.truncate(MOST);
        // The last one is over the others
        for (id, is) in all.into_iter().rev() {
            let Ok(shows) = (unsafe { DwmRegisterThumbnail(self.cover, HWND(id as _)) }) else { continue };
            let to = moves.iter().find(|m| m.id == id).map(|m| m.to);
            // Already on its way somewhere: from where it is seen now
            let was = old.iter().find(|h| h.of == id);
            let from = was.map_or(is, |h| h.now);
            let wanted = if id == self.front { 8 } else { 4 };
            let trims = (0..wanted).filter_map(|_| unsafe { DwmRegisterThumbnail(self.cover, self.atlas) }.ok()).collect();
            self.hosts.push(Host { of: id, shows, from, to: to.or(was.map(|h| h.to)).unwrap_or(is), now: from, moves: to.is_some() || was.is_some_and(|h| h.moves), trims });
        }
        self.hosts.reverse();
        // Nothing would take the desktop off the screen again
        if self.hosts.is_empty() {
            let _ = unsafe { ShowWindow(self.cover, SW_HIDE) };
            old.iter().for_each(Host::drop);
            return;
        }
        self.start = Instant::now();
        let ends: Vec<_> = self.hosts.iter().map(|h| (h.to, self.rim(h.of))).collect();
        atlas(self.atlas, &ends, self.radius);
        unsafe {
            let a = self.area;
            if !running {
                let _ = SetWindowPos(self.cover, None, a.x, a.y, a.w, a.h, SWP_NOACTIVATE | SWP_NOZORDER);
            }
            self.draw(0.0);
            let above = last_on_top(&[self.cover]).unwrap_or(HWND_TOPMOST);
            let _ = SetWindowPos(self.cover, above, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
            let _ = RedrawWindow(self.cover, None, None, RDW_ERASE | RDW_INVALIDATE | RDW_ERASENOW | RDW_UPDATENOW);
            old.iter().for_each(Host::drop);
            let _ = DwmFlush();
        }
    }

    fn rim(&self, id: Id) -> i32 {
        if id == self.front { RIM } else { 0 }
    }

    /// The windows, at this part of their way
    fn draw(&mut self, k: f32) {
        let (radius, line, area) = (self.radius, self.radius + RIM, self.area);
        for n in 0..self.hosts.len() {
            let rim = self.rim(self.hosts[n].of);
            let i = &mut self.hosts[n];
            let h = HWND(i.of as _);
            let r = between(&i.from, &i.to, k);
            i.now = r;
            let mut all = RECT::default();
            let (Some(own), Ok(())) = (seen(h), unsafe { GetWindowRect(h, &mut all) }) else { continue };
            let here = |r: Rect| Rect::new(r.x - area.x, r.y - area.y, r.w, r.h);
            let part = part((own.w, own.h), (r.w, r.h));
            show(i.shows, here(r), Rect::new(own.x - all.left, own.y - all.top, part.0, part.1), opacity(h), true);
            let side = radius + rim;
            let fits = r.w >= 3 * side && r.h >= 3 * side;
            for (c, (t, &(right, bottom))) in i.trims.iter().zip(&CORNERS).enumerate() {
                show(*t, here(corner_of(&r, side, rim, right, bottom)), Rect::new(c as i32 * line, n as i32 * line, side, side), 255, radius > 0 && fits);
            }
            let s = if radius > 0 { side } else { 0 };
            let (x, y, w, tall) = (r.x - rim, r.y - rim, r.w + 2 * rim, r.h + 2 * rim);
            let edges = [Rect::new(x + s, y, w - 2 * s, rim), Rect::new(x + s, y + tall - rim, w - 2 * s, rim), Rect::new(x, y + s, rim, tall - 2 * s), Rect::new(x + w - rim, y + s, rim, tall - 2 * s)];
            for (t, e) in i.trims.iter().skip(4).zip(edges) {
                show(*t, here(e), Rect::new(4 * line + 2, 2, PIECE - 4, PIECE - 4), 255, fits);
            }
        }
    }

    /// The next frame. `false`: it is over
    fn step(&mut self) -> bool {
        let t = self.start.elapsed().as_secs_f32() / LONG.as_secs_f32();
        self.draw(ease(t));
        let late = self.hosts.iter().any(|h| h.moves && seen(HWND(h.of as _)).is_some_and(|r| !near(&r, &h.to)));
        t < 1.0 || (late && self.start.elapsed() < LONG + PATIENCE)
    }

    fn end(&mut self) {
        let _ = unsafe { ShowWindow(self.cover, SW_HIDE) };
        self.hosts.drain(..).for_each(|h| h.drop());
        let _ = unsafe { ShowWindow(self.atlas, SW_HIDE) };
    }
}

fn near(a: &Rect, b: &Rect) -> bool {
    [(a.x, b.x), (a.y, b.y), (a.w, b.w), (a.h, b.h)].iter().all(|(a, b)| (a - b).abs() <= 2)
}

fn run(orders: Receiver<Order>) {
    let mut stages: Vec<Stage> = vec![];
    loop {
        let moving = stages.iter().any(|s| !s.hosts.is_empty());
        let next = if moving { orders.try_recv().ok() } else {
            ACTIVE.store(false, Ordering::Release);
            match orders.recv_timeout(Duration::from_secs(1)) {
                Ok(o) => Some(o),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => return,
            }
        };
        if let Some(o) = next {
            ACTIVE.store(true, Ordering::Release);
            if !stages.iter().any(|s| s.area == o.area) {
                // The dock may have changed what is free
                stages.retain(|s| {
                    let used = !s.hosts.is_empty();
                    if !used {
                        [s.cover, s.atlas].into_iter().for_each(|h| _ = unsafe { DestroyWindow(h) });
                    }
                    used
                });
                stages.extend(Stage::new(o.area));
            }
            if let Some(s) = stages.iter_mut().find(|s| s.area == o.area) {
                s.begin(&o.moves, &o.gone);
            }
            let _ = o.ready.send(());
        }
        let mut m = MSG::default();
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&m) };
        }
        let mut any = false;
        for s in stages.iter_mut().filter(|s| !s.hosts.is_empty()) {
            any = true;
            if !s.step() {
                s.end();
            }
        }
        if any && unsafe { DwmFlush() }.is_err() {
            std::thread::sleep(Duration::from_millis(8));
        }
    }
}

/// `metal --slide <folder>`: three windows of its own change places, beside a Metal that is in use, and what was seen
/// in that part of the screen is kept
#[cfg(debug_assertions)]
pub mod trial {
    use super::*;
    use std::fmt::Write;

    pub fn run(args: &[String]) {
        let folder = args.first().cloned().unwrap_or(".".into());
        let _ = std::fs::create_dir_all(&folder);
        unsafe { windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }.ok();
        sys::init_com();
        frames::pretend();
        let start = Instant::now();
        while crate::tiler::trial::idle() < 3 && start.elapsed() < Duration::from_secs(40) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let log = if crate::tiler::trial::idle() < 3 { "o computador estava em uso\n".into() } else { look(&folder) };
        let _ = std::fs::write(format!("{folder}/log.txt"), log);
    }

    fn set(id: Id, r: &Rect) {
        let mut all = RECT::default();
        let own = seen(HWND(id as _)).unwrap();
        let _ = unsafe { GetWindowRect(HWND(id as _), &mut all) };
        let (l, t, right, b) = (own.x - all.left, own.y - all.top, all.right - own.right(), all.bottom - own.bottom());
        let _ = unsafe { SetWindowPos(HWND(id as _), None, r.x - l, r.y - t, r.w + l + right, r.h + t + b, SWP_NOACTIVATE | SWP_NOZORDER | SWP_ASYNCWINDOWPOS | SWP_NOCOPYBITS) };
    }

    fn keep(path: &str, a: &Rect) -> Option<Vec<u8>> {
        let (w, h, px) = melt::copy(RECT { left: a.x, top: a.y, right: a.right(), bottom: a.bottom() })?;
        let png = crate::shot::png(&crate::still::Cut { wide: w as i32, tall: h as i32, px: px.clone() }).ok()?;
        std::fs::write(path, png).ok()?;
        Some(px)
    }

    fn apart(a: &[u8], b: &[u8]) -> f32 {
        let off = a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(a, b)| (0..3).any(|i| a[i].abs_diff(b[i]) > 8)).count();
        off as f32 * 100.0 / (a.len() / 4) as f32
    }

    fn look(folder: &str) -> String {
        let mut log = String::new();
        let area = Rect::new(200, 120, 1200, 760);
        let (left, right) = (Rect::new(208, 128, 588, 744), Rect::new(804, 128, 588, 744));
        let (top, low) = (Rect::new(804, 128, 588, 368), Rect::new(804, 504, 588, 368));
        let exe = std::env::current_exe().unwrap();
        let mut children = vec![];
        let mut ids: Vec<Id> = vec![];
        let before_all = sys::foreground();
        for _ in 0..3 {
            let before: HashSet<Id> = visible(&area, &[]).into_iter().map(|v| v.0).collect();
            children.extend(std::process::Command::new(&exe).args(["--a-page", "400", "200", "700", "500"]).spawn());
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(4) {
                std::thread::sleep(Duration::from_millis(40));
                if let Some(v) = visible(&area, &[]).into_iter().find(|v| !before.contains(&v.0) && sys::class(HWND(v.0 as _)) == "MetalPage") {
                    ids.push(v.0);
                    break;
                }
            }
        }
        if let [a, b, c] = ids[..] {
            std::thread::sleep(Duration::from_millis(300));
            for (id, r) in [(a, left), (b, top), (c, low)] {
                set(id, &r);
                unsafe {
                    use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput};
                    // Only who had the last input may take the focus
                    SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], size_of::<INPUT>() as i32);
                    let _ = SetForegroundWindow(HWND(id as _));
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            std::thread::sleep(Duration::from_millis(500));
            let on_top = |(id, r): (Id, Rect)| unsafe { GetAncestor(WindowFromPoint(POINT { x: r.middle().0, y: r.middle().1 }), GA_ROOT) }.0 as Id == id;
            if ![(a, left), (b, top), (c, low)].into_iter().all(on_top) {
                children.iter_mut().for_each(|c| _ = c.kill());
                return "as janelas de teste ficaram atrás de outra: nada foi provado\n".into();
            }
            let mut slide = |name: &str, all: &[(Id, Rect)], frames: bool| {
                let moves = all.iter().map(|&(id, to)| Move { id, to, comes: false }).collect::<Vec<_>>();
                let old = keep(&format!("{folder}/{name}-antes.png"), &area);
                let start = Instant::now();
                go(area, moves, HashSet::new());
                let took = start.elapsed();
                let first = keep(&format!("{folder}/{name}-coberta.png"), &area);
                all.iter().for_each(|(id, r)| set(*id, r));
                if let (Some(a), Some(b)) = (&old, &first) {
                    let _ = writeln!(log, "{name}: coberta em {} ms, e {:.2}% da tela mudou com isso", took.as_millis(), apart(a, b));
                }
                let mut n = 0;
                while active() && start.elapsed() < Duration::from_secs(2) {
                    if frames {
                        keep(&format!("{folder}/{name}-{:03}.png", start.elapsed().as_millis()), &area);
                        n += 1;
                    }
                    std::thread::sleep(Duration::from_millis(if frames { 20 } else { 1 }));
                }
                let _ = writeln!(log, "{name}: acabou em {} ms, {n} fotos", start.elapsed().as_millis());
                std::thread::sleep(Duration::from_millis(60));
                keep(&format!("{folder}/{name}-depois.png"), &area);
            };
            // The ones without the focus let the desktop through. Nothing may change when they are covered
            crate::tiler::set_alpha(a, 150);
            std::thread::sleep(Duration::from_millis(200));
            slide("0-parada", &[(a, left), (b, top), (c, low)], false);
            slide("1-troca", &[(a, top), (b, left)], true);
            slide("2-linhas", &[(a, Rect::new(208, 128, 1184, 242)), (b, Rect::new(208, 378, 1184, 242)), (c, Rect::new(208, 628, 1184, 244))], true);
            slide("3-volta", &[(a, left), (b, right), (c, low)], false);
        } else {
            let _ = writeln!(log, "só abriram {}", ids.len());
        }
        for c in &mut children {
            let _ = c.kill();
        }
        let _ = unsafe { SetForegroundWindow(HWND(before_all as _)) };
        log
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbors_stay_side_by_side() {
        let (a, b) = (Rect::new(0, 0, 500, 1000), Rect::new(508, 0, 492, 1000));
        let (to_a, to_b) = (Rect::new(0, 0, 300, 1000), Rect::new(308, 0, 692, 1000));
        for i in 0..=20 {
            let k = ease(i as f32 / 20.0);
            let (l, r) = (between(&a, &to_a, k), between(&b, &to_b, k));
            assert!((r.x - l.right() - 8).abs() <= 1, "{l:?} {r:?}");
            assert_eq!(r.right(), 1000);
        }
        assert_eq!((between(&a, &to_a, 0.0), between(&a, &to_a, 1.0)), (a, to_a));
        assert!(ease(0.33) > 0.75 && ease(7.0) == 1.0);
    }

    #[test]
    fn a_larger_window_is_cut_and_a_smaller_one_stretches() {
        assert_eq!(part((800, 600), (400, 600)), (400, 600));
        assert_eq!(part((400, 600), (800, 300)), (400, 300));
    }

    #[test]
    fn the_corner_is_round() {
        // Outside of the curve is the desktop, inside of it the window, and between them the rim
        assert_eq!(corner(0, 0, 16, 0), (1.0, 0.0));
        assert_eq!(corner(15, 15, 16, 0), (0.0, 0.0));
        assert_eq!(corner(0, 17, 16, 2).0, 0.0);
        assert!(corner(1, 17, 16, 2).1 > 0.9 && corner(3, 17, 16, 2) == (0.0, 0.0));
        assert_eq!(corner(2, 2, 16, 2).0, 1.0);
    }

    #[test]
    fn a_small_step_does_not_glide() {
        let r = Rect::new(0, 0, 900, 900);
        assert!(!far(&r, &Rect::new(0, 0, 938, 900)));
        assert!(far(&r, &Rect::new(0, 0, 600, 900)) && far(&r, &Rect::new(908, 0, 900, 900)));
    }
}
