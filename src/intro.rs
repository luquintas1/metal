//! The opening: the dot of the logo, as a big planet, melts and is poured into "metal." (`intro.wgsl`). It is
//! over the desktop, with nothing around it, and the mouse goes through. The bars wait behind it: `Cover`, in
//! `worker.rs`, shows them when it is over. Metal starts at the same time, so it takes no longer to be ready.
use crate::look::accent;
use crate::{frames, settings, sys};
use rune::{Cx, El, ElementShader, Live, ShaderSpec, Tx, el};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const SIZE: (f32, f32) = (900.0, 480.0);
/// Seconds: when the bars come, when it begins to go away, and when it is gone
const SHELL: f64 = 3.6;
const FADE: f64 = 3.9;
const LONG: f64 = 4.3;
const FRAME: f64 = 1.0 / 60.0;
/// Whatever happens to it, the bars do not wait longer
const PATIENCE: Duration = Duration::from_secs(8);

/// Since when the bars wait. `None`: there is no opening this time
static WAITS: OnceLock<Option<Instant>> = OnceLock::new();
static OVER: AtomicBool = AtomicBool::new(false);
static TELL: Mutex<Option<Sender<()>>> = Mutex::new(None);

/// Decides whether there is one. Before there are windows
pub fn plan() {
    let wanted = settings::now().intro && frames::animations() && !sys::game(sys::foreground());
    let _ = WAITS.set(wanted.then(Instant::now));
}

pub fn planned() -> bool {
    matches!(WAITS.get(), Some(Some(_)))
}

/// Whether the bars still have to wait
pub fn holds() -> bool {
    matches!(WAITS.get(), Some(Some(since)) if since.elapsed() < PATIENCE) && !OVER.load(Ordering::Acquire)
}

/// Who shows the bars, to be told when it is time
pub fn wake(worker: Sender<()>) {
    *TELL.lock().unwrap() = Some(worker);
}

fn over() {
    if !OVER.swap(true, Ordering::AcqRel) && let Some(tell) = TELL.lock().unwrap().as_ref() {
        let _ = tell.send(());
    }
}

pub struct Intro {
    at: Live<f32>,
    seen: Live<f32>,
    began: Option<f64>,
    /// The graphics card has the shader. Only who draws knows it
    ready: Cell<bool>,
    failed: Cell<bool>,
}

impl Default for Intro {
    fn default() -> Self {
        Intro { at: Live::new(0.0), seen: Live::new(1.0), began: None, ready: Cell::new(false), failed: Cell::new(false) }
    }
}

impl Intro {
    /// Seconds since it began
    fn step(&mut self, clock: f64) -> f64 {
        let t = clock - *self.began.get_or_insert(clock);
        self.at.set(t as f32);
        self.seen.set((1.0 - (t - FADE) / (LONG - FADE)).clamp(0.0, 1.0) as f32);
        t
    }
}

pub fn poll(s: &mut Intro, clock: f64, tx: &mut Tx) -> bool {
    if s.failed.get() {
        over();
        tx.close_window();
        return false;
    }
    if !s.ready.get() {
        tx.wake_at(clock + FRAME);
        return false;
    }
    let t = s.step(clock);
    if t >= SHELL {
        over();
    }
    if t >= LONG {
        tx.close_window();
    } else {
        tx.wake_at(clock + FRAME);
    }
    false
}

pub fn view(s: &Intro, cx: &mut Cx<Intro>) -> El {
    static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
    let spec = SPEC.get_or_init(|| ShaderSpec::new(concat!(include_str!("studio.wgsl"), include_str!("letters.wgsl"), include_str!("intro.wgsl"))));
    let status = cx.shader_status(spec);
    s.ready.set(status == rune::ShaderStatus::Ready || rune::is_headless());
    s.failed.set(status == rune::ShaderStatus::Failed);
    let shader = ElementShader::new(spec).hide_while_compiling().live_f32(&s.at).live_f32(&s.seen).uniform_f32(0.0).uniform_f32(0.0).uniform_color(accent());
    el().w_full().h_full().shader(shader)
}

/// How many windows of this one are on the screen, before and after it is over
#[cfg(debug_assertions)]
pub fn trial(hub: std::sync::Arc<crate::hub::Hub>, out: String) {
    std::thread::spawn(move || {
        let (start, mut cover, mut log) = (Instant::now(), crate::worker::Cover::default(), String::new());
        while start.elapsed() < Duration::from_secs(9) {
            let held = holds();
            cover.look(&hub, sys::foreground(), &sys::windows(&|_| false));
            std::thread::sleep(Duration::from_millis(250));
            log += &format!("{:.2}s waits={held} windows={}\n", start.elapsed().as_secs_f32(), crate::game::mine((0, 0)));
        }
        let _ = std::fs::write(out, log);
        std::process::exit(0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_begins_when_it_can_be_seen_and_ends_clear() {
        let mut s = Intro::default();
        // The graphics card took 7 seconds
        assert_eq!((s.step(7.0), s.at.get(), s.seen.get()), (0.0, 0.0, 1.0));
        s.step(7.0 + SHELL);
        assert_eq!(s.seen.get(), 1.0, "the bars come while it is still there");
        s.step(7.0 + LONG);
        assert_eq!(s.seen.get(), 0.0);
    }

    #[test]
    fn nothing_waits_without_one() {
        assert!(!planned() && !holds());
    }
}
