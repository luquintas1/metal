//! Going to another workspace turns the monitor, a block of metal with a workspace on each face (`cube.wgsl`).
//! What turns are pictures. One of the screen as it is goes over everything, and only then the tiler changes the
//! windows behind it (`cover`). While the block moves back there is time to take the other picture, of what is behind
//! it (`uncover`): for that moment Windows leaves the block itself out of what is captured.
//!
//! Another change while it turns does not begin again: the face that comes gets the new picture.
use crate::look::accent;
use crate::place::Screen;
use crate::{frames, settings};
use rune::{AppHandle, Cx, El, ElementShader, Live, Pixels, ShaderSpec, Tx, WindowHandle, el};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::WindowsAndMessaging::*;

const FRAME: f64 = 1.0 / 60.0;
/// Frames that are on the screen for sure before the windows change
const SURE: u8 = 3;
/// Seconds: to move back or forward, to turn, and to leave the real screen in its place
const PUSH: f64 = 0.26;
const TURN: f64 = 0.56;
const FADE: f64 = 0.12;
/// It comes forward before it has turned all the way
const EARLY: f64 = 0.16;
/// Without the other picture for this long, it goes away
const PATIENCE: f64 = 1.5;
/// The tiler does not wait longer than this for the first picture to be on the screen
const WAIT: Duration = Duration::from_millis(250);
/// Until the windows that came have drawn themselves
const DRAWN: Duration = Duration::from_millis(80);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    /// Only a visible window gets its shader. It is there from the start, with nothing in it, until it has it
    Warm,
    Rest,
    /// The picture is over the screen, but maybe not seen yet
    Cover(u8),
    Turn,
    /// The real screen is the same as what is over it
    Fade,
    /// Nothing is drawn, so that the next one does not begin with what was left of this one
    Clear(u8),
}

/// What the other threads need to know of the one on a monitor
#[derive(Default)]
struct Shared {
    window: AtomicIsize,
    /// The shader is in the graphics card
    ready: AtomicBool,
    busy: AtomicBool,
    /// Which change is the last one: a picture of one before it is of no use
    turn: AtomicU32,
}

pub struct Cube {
    pub window: Arc<OnceLock<WindowHandle>>,
    shared: Arc<Shared>,
    stage: Stage,
    old: Option<Pixels>,
    new: Option<Pixels>,
    side: f32,
    out: Live<f32>,
    turned: Live<f32>,
    seen: Live<f32>,
    began: f64,
    /// Since when it turns, and later since when it fades
    since: Option<f64>,
    covered: Option<Sender<()>>,
    /// Only who draws knows whether the graphics card has the shader
    ready: Cell<bool>,
    failed: Cell<bool>,
}

type One = (Screen, Arc<Shared>, AppHandle<Cube>);
static ALL: Mutex<Vec<One>> = Mutex::new(Vec::new());

fn wanted() -> bool {
    settings::now().cube && frames::animations()
}

fn smooth(t: f64) -> f32 {
    let t = t.clamp(0.0, 1.0) as f32;
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// How far back it is and how much it has turned, `began` seconds after it left its place and `turning` after it had
/// both pictures
fn pose(began: f64, turning: Option<f64>) -> (f32, f32) {
    let back = smooth(began / PUSH);
    let Some(t) = turning else { return (back, 0.0) };
    (back * (1.0 - smooth((t - TURN + EARLY) / PUSH)), smooth(t / TURN))
}

/// From when it begins to turn until it is in its place again
pub const LONG: f64 = TURN - EARLY + PUSH;

impl Cube {
    pub fn new() -> Self {
        Cube {
            window: Arc::default(), shared: Arc::default(), stage: Stage::Warm, old: None, new: None, side: 1.0, out: Live::new(0.0), turned: Live::new(0.0), seen: Live::new(0.0),
            began: 0.0, since: None, covered: None, ready: Cell::new(false), failed: Cell::new(false),
        }
    }

    fn show(&self, on: bool) {
        if let Some(w) = self.window.get() {
            w.set_visible(on);
        }
    }

    fn begin(&mut self, old: Pixels, side: f32, covered: Sender<()>, tx: &mut Tx) {
        (self.old, self.new, self.side, self.covered) = (Some(old), None, side, Some(covered));
        (self.stage, self.began, self.since) = (Stage::Cover(0), tx.clock(), None);
        self.out.set(0.0);
        self.turned.set(0.0);
        self.seen.set(1.0);
        self.show(true);
        // Over the bar, the dock and whatever else came to the top since the last time
        let h = HWND(self.shared.window.load(Ordering::Acquire) as _);
        let _ = unsafe { SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
        tx.wake_at(tx.clock() + FRAME);
    }
}

/// Before the app has the state; it is given the app after that
pub fn install(screen: Screen, state: &Cube) -> impl FnOnce(AppHandle<Cube>) + use<> {
    let shared = state.shared.clone();
    move |me| ALL.lock().unwrap().push((screen, shared, me))
}

/// Its window was made
pub fn made(shared: &Handle, window: isize) {
    shared.0.window.store(window, Ordering::Release);
}

/// For who makes the window
pub struct Handle(Arc<Shared>);

impl Cube {
    pub fn handle(&self) -> Handle {
        Handle(self.shared.clone())
    }
}

/// The settings are others. One that was off when Metal opened still has no shader
pub fn follow() {
    if !wanted() {
        return;
    }
    for (_, shared, me) in ALL.lock().unwrap().iter() {
        if !shared.ready.load(Ordering::Acquire) {
            me.update(|s, tx| if s.stage == Stage::Rest && !s.failed.get() {
                s.stage = Stage::Warm;
                s.show(true);
                tx.wake_at(tx.clock() + FRAME);
            });
        }
    }
}

fn on(monitor: (i32, i32)) -> Option<One> {
    ALL.lock().unwrap().iter().find(|a| a.0.at == monitor).cloned()
}

fn photograph(s: &Screen) -> Option<Pixels> {
    let r = RECT { left: s.at.0, top: s.at.1, right: s.at.0 + s.size.0 as i32, bottom: s.at.1 + s.size.1 as i32 };
    let (w, h, px) = crate::melt::copy(r)?;
    Some(crate::melt::pixels(w, h, px))
}

/// The monitor at this corner is about to show another workspace, that comes from the right (`1.0`) or from the left.
/// Returns when its picture is over it. `false`: it does not turn, and `uncover` is not needed
pub fn cover(monitor: (i32, i32), side: f32) -> bool {
    let Some((screen, shared, me)) = on(monitor).filter(|a| wanted() && a.1.ready.load(Ordering::Acquire)) else { return false };
    shared.turn.fetch_add(1, Ordering::AcqRel);
    if shared.busy.load(Ordering::Acquire) {
        return true;
    }
    let Some(old) = photograph(&screen) else { return false };
    shared.busy.store(true, Ordering::Release);
    let (tell, covered) = channel();
    me.update(move |s, tx| s.begin(old, side, tell, tx));
    if covered.recv_timeout(WAIT).is_ok() {
        return true;
    }
    // The picture of the old one would come over the new one
    me.update(|s, tx| {
        s.stage = Stage::Clear(0);
        tx.wake_at(tx.clock());
    });
    false
}

/// The windows of the other workspace are in their places, behind the block
pub fn uncover(monitor: (i32, i32)) {
    let Some((screen, shared, me)) = on(monitor) else { return };
    let turn = shared.turn.load(Ordering::Acquire);
    std::thread::spawn(move || {
        std::thread::sleep(DRAWN);
        // One at a time: they share the window that is left out
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap();
        if shared.turn.load(Ordering::Acquire) != turn {
            return;
        }
        let new = behind(&shared, || photograph(&screen));
        me.update(move |s, tx| {
            if s.shared.turn.load(Ordering::Acquire) != turn || !matches!(s.stage, Stage::Cover(_) | Stage::Turn) {
                return;
            }
            match new {
                Some(new) => s.new = Some(new),
                None if s.new.is_none() => (s.stage, s.since) = (Stage::Fade, Some(tx.clock())),
                None => {}
            }
            tx.wake_at(tx.clock());
        });
    });
}

/// Captures the screen without the block. `None`: this Windows can't, it is older than version 2004
fn behind<T>(shared: &Shared, capture: impl FnOnce() -> Option<T>) -> Option<T> {
    let h = HWND(shared.window.load(Ordering::Acquire) as _);
    unsafe {
        SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE).ok()?;
        // It counts from the next time the screen is put together
        let _ = DwmFlush();
        let _ = DwmFlush();
        let out = capture();
        let _ = SetWindowDisplayAffinity(h, WDA_NONE);
        out
    }
}

pub fn poll(s: &mut Cube, clock: f64, tx: &mut Tx) -> bool {
    let old = s.stage;
    match s.stage {
        Stage::Warm if s.ready.get() || s.failed.get() || !wanted() => s.stage = Stage::Clear(0),
        Stage::Warm => {}
        Stage::Rest => return false,
        Stage::Cover(_) if s.failed.get() => s.stage = Stage::Clear(0),
        Stage::Cover(n) if n < SURE => s.stage = Stage::Cover(n + 1),
        Stage::Cover(_) => {
            // Who asked may have given up a moment ago, and will tell
            if let Some(tell) = s.covered.take() {
                let _ = tell.send(());
            }
            (s.stage, s.began) = (Stage::Turn, clock);
        }
        Stage::Turn => {
            if s.new.is_some() {
                s.since.get_or_insert(clock);
            }
            let turning = s.since.map(|t| clock - t);
            let (out, turned) = pose(clock - s.began, turning);
            s.out.set(out);
            s.turned.set(turned);
            if turning.is_some_and(|t| t >= LONG) || (turning.is_none() && clock - s.began > PATIENCE) {
                (s.stage, s.since) = (Stage::Fade, Some(clock));
            }
        }
        Stage::Fade => {
            let t = (clock - s.since.unwrap_or(clock)) / FADE;
            s.seen.set((1.0 - t).clamp(0.0, 1.0) as f32);
            if t >= 1.0 {
                s.stage = Stage::Clear(0);
            }
        }
        Stage::Clear(n) => {
            s.seen.set(0.0);
            s.stage = if n < SURE { Stage::Clear(n + 1) } else { Stage::Rest };
            if s.stage == Stage::Rest {
                // Each one is as big as the screen
                (s.old, s.new, s.since, s.covered) = (None, None, None, None);
                s.show(false);
                s.shared.busy.store(false, Ordering::Release);
                return true;
            }
        }
    }
    tx.wake_at(clock + FRAME);
    old != s.stage
}

pub fn view(s: &Cube, cx: &mut Cx<Cube>) -> El {
    static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
    let spec = SPEC.get_or_init(|| ShaderSpec::new(concat!(include_str!("studio.wgsl"), include_str!("cube.wgsl"))));
    let status = cx.shader_status(spec);
    s.ready.set(status == rune::ShaderStatus::Ready || rune::is_headless());
    s.failed.set(status == rune::ShaderStatus::Failed);
    s.shared.ready.fetch_or(s.ready.get(), Ordering::Release);
    let shader = ElementShader::new(spec).hide_while_compiling().live_f32(&s.out).live_f32(&s.turned).live_f32(&s.seen).uniform_f32(s.side)
        .uniform_color(accent()).uniform_f32(s.new.is_some() as u8 as f32);
    let all = el().w_full().h_full();
    match (&s.old, &s.new) {
        (Some(old), Some(new)) => all.shader(shader.texture(old).texture(new)),
        (Some(old), None) => all.shader(shader.texture(old)),
        _ => all.shader(shader),
    }
}

/// For the pictures: `--window cube-0 --scene cubo-meio`. `t`: seconds since it began to turn
#[cfg(debug_assertions)]
pub fn pretend(s: &mut Cube, t: f64, side: f32) {
    let page = |hue: [u8; 3]| {
        let (w, h) = (1920u32, 1080u32);
        let mut px = vec![255u8; (w * h * 4) as usize];
        for (i, p) in px.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i as u32 % w, i as u32 / w);
            let (left, right) = ((16..950).contains(&x), (970..1904).contains(&x));
            let c = match () {
                _ if y < 32 || y > 1014 => [18, 19, 23],
                _ if !(left || right) || !(48..1000).contains(&y) => [hue[0] / 3 + (y / 20) as u8, hue[1] / 3 + (x / 40) as u8, hue[2] / 3 + 30],
                _ if y < 84 => [44, 48, 58],
                _ if right && y < 420 => hue,
                _ if (y - 84) % 34 < 14 && x % 954 > 60 && x % 954 < 360 + (y / 34 * 97) % 440 => [70, 74, 84],
                _ => [240, 240, 243],
            };
            p[..3].copy_from_slice(&c);
        }
        Pixels::from_rgba(w, h, px)
    };
    (s.old, s.new, s.side, s.stage) = (Some(page([60, 130, 200])), Some(page([210, 110, 60])), side, Stage::Rest);
    let (out, turned) = pose(PUSH + t.max(0.0), Some(t));
    s.out.set(out);
    s.turned.set(turned);
    s.seen.set(1.0);
}

#[cfg(debug_assertions)]
#[path = "cube/trial.rs"]
pub mod trial;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_begins_and_ends_as_the_screen_is() {
        assert_eq!(pose(0.0, None), (0.0, 0.0));
        assert_eq!(pose(PUSH, None), (1.0, 0.0), "it waits back there for the other picture");
        assert_eq!(pose(5.0, None), (1.0, 0.0));
        assert_eq!(pose(1.0, Some(0.0)), (1.0, 0.0));
        assert_eq!(pose(1.0, Some(LONG)), (0.0, 1.0));
    }

    #[test]
    fn it_never_jumps() {
        // The other picture may come before it is all the way back
        for ready in [0.0, 0.1, 0.3, 1.0] {
            let at = |t: f64| pose(t, (t >= ready).then_some(t - ready));
            let mut last = at(0.0);
            for i in 1..((ready + LONG) / FRAME) as i32 + 2 {
                let now = at(i as f64 * FRAME);
                assert!((now.0 - last.0).abs() < 0.15 && (0.0..0.08).contains(&(now.1 - last.1)), "{ready} {i}: {last:?} {now:?}");
                last = now;
            }
            assert_eq!(last, (0.0, 1.0));
        }
    }

    #[test]
    fn without_a_window_nothing_turns() {
        assert!(!cover((-9999, 0), 1.0));
        uncover((-9999, 0));
    }
}
