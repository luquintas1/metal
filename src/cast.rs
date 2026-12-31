//! The keycaster: the last keys that were pressed, in a corner of the main monitor, each one a cap of liquid
//! metal (`cast.wgsl`). For who records or shows the screen to others. It is off until `/config` or `/teclas`
//! turns it on, and only then something hears the keyboard.
//!
//! Nothing of what is heard is written anywhere: it is in memory for the seconds that it is on the screen. What is
//! typed where a password goes is not shown, if the program tells Windows that it is one.
use crate::hub::Hub;
use crate::look::{accent, animate};
use crate::place::Screen;
use crate::settings::{self, Cast, Settings};
use crate::{colors, sys};
use rune::tok::motion::{CSS_ENTER, CSS_EXIT};
use rune::{Color, Cx, El, ElementShader, Icon, Live, ShaderSpec, TextStyle, Transition, Tx, Waker, WindowHandle, col, el, icon, row, text};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{CUIAutomation8, IUIAutomation2};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

// ---- What is heard ----

/// What is held together with a key. As they are written in shortcuts of Windows
const WIN: u32 = 1;
const CTRL: u32 = 2;
const ALT: u32 = 4;
const ALTGR: u32 = 8;
const SHIFT: u32 = 16;
const MODS: [(u32, &str); 5] = [(WIN, "Win"), (CTRL, "Ctrl"), (ALT, "Alt"), (ALTGR, "AltGr"), (SHIFT, "Shift")];

/// Marks what Metal types by itself, which nobody pressed
pub const MINE: usize = 0x6d65_7461;

#[derive(Clone, Copy, Debug)]
struct Event {
    code: u32,
    scan: u32,
    down: bool,
    mods: u32,
    caps: bool,
}

static ON: AtomicBool = AtomicBool::new(false);
static TELL: OnceLock<Sender<Event>> = OnceLock::new();
/// The last one, so that who hears it twice tells it once
static LAST: AtomicU64 = AtomicU64::new(0);
/// AltGr comes from Windows as Ctrl and Alt, and this is that Ctrl
static FALSE_CTRL: AtomicBool = AtomicBool::new(false);
const FALSE_SCAN: u32 = 0x21d;

/// Any of the hooks of Metal calls this before it keeps a key for itself: the ones that were there before it would not
/// hear of it. Quick, because the keyboard of the whole computer waits
pub fn hear(what: WPARAM, about: LPARAM) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    let k = unsafe { &*(about.0 as *const KBDLLHOOKSTRUCT) };
    let down = matches!(what.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    // `0xe8` is what Metal presses to keep a menu closed, and 0xe7 a letter that comes from no key
    if matches!(k.vkCode, 0xe7 | 0xe8) || k.dwExtraInfo == MINE {
        return;
    }
    if k.vkCode == VK_LCONTROL.0 as u32 && k.scanCode == FALSE_SCAN {
        return FALSE_CTRL.store(down, Ordering::Relaxed);
    }
    let stamp = (k.time as u64) << 32 | (k.vkCode as u64) << 1 | down as u64;
    if LAST.swap(stamp, Ordering::Relaxed) == stamp {
        return;
    }
    let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) as u16 & 0x8000 != 0 };
    let right = FALSE_CTRL.load(Ordering::Relaxed);
    let all = [
        (WIN, held(VK_LWIN) || held(VK_RWIN)), (CTRL, held(VK_LCONTROL) && !right || held(VK_RCONTROL)),
        (ALT, held(VK_LMENU) || held(VK_RMENU) && !right), (ALTGR, held(VK_RMENU) && right), (SHIFT, held(VK_SHIFT)),
    ];
    let mods = all.into_iter().filter(|m| m.1).fold(0, |all, m| all | m.0);
    let caps = unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0;
    if let Some(tell) = TELL.get() {
        let _ = tell.send(Event { code: k.vkCode, scan: k.scanCode, down, mods, caps });
    }
}

unsafe extern "system" fn heard(code: i32, what: WPARAM, about: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        hear(what, about);
    }
    unsafe { CallNextHookEx(None, code, what, about) }
}

/// Hears the keyboard only while the settings want it
pub fn follow() {
    static LISTENER: Mutex<u32> = Mutex::new(0);
    if TELL.get().is_none() {
        return; // This Metal only draws pictures
    }
    let mut thread = LISTENER.lock().unwrap_or_else(|e| e.into_inner());
    let on = settings::now().cast.on;
    if on == (*thread != 0) {
        return;
    }
    if !on {
        ON.store(false, Ordering::Relaxed);
        let _ = unsafe { PostThreadMessageW(*thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        *thread = 0;
        return;
    }
    let (send, ready) = channel();
    std::thread::spawn(move || unsafe {
        let mut m = MSG::default();
        let _ = PeekMessageW(&mut m, None, WM_USER, WM_USER, PM_NOREMOVE);
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(heard), None, 0);
        let _ = send.send(hook.is_ok().then(|| GetCurrentThreadId()));
        if let Ok(hook) = hook {
            while GetMessageW(&mut m, None, 0, 0).as_bool() {}
            let _ = UnhookWindowsHookEx(hook);
        }
    });
    *thread = ready.recv().ok().flatten().unwrap_or(0);
    ON.store(*thread != 0, Ordering::Relaxed);
}

/// From now on the keys go to `feed`, when the settings want it
pub fn run(feed: Arc<Feed>) {
    let (send, events) = channel();
    if TELL.set(send).is_ok() {
        std::thread::spawn(move || read(&feed, events));
        follow();
    }
}

fn read(feed: &Feed, events: Receiver<Event>) {
    sys::init_com();
    let (mut reader, mut secrets) = (Reader::default(), None);
    for e in events {
        let Some(press) = reader.read(e, &typed) else { continue };
        let quiet = settings::now().cast.quiet;
        // Only for what is typed: it asks the program in front
        if press.typed && (quiet || secret(&mut secrets)) {
            continue;
        }
        feed.push(press);
    }
}

/// Whether what has the keyboard is a field for a password. Who does not answer in time has none
pub fn secret(ask: &mut Option<IUIAutomation2>) -> bool {
    unsafe {
        if ask.is_none() {
            *ask = CoCreateInstance::<_, IUIAutomation2>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok();
            if let Some(a) = ask {
                let _ = a.SetConnectionTimeout(250);
                let _ = a.SetTransactionTimeout(250);
            }
        }
        ask.as_ref().is_some_and(|a| a.GetFocusedElement().and_then(|e| e.CurrentIsPassword()).is_ok_and(|p| p.as_bool()))
    }
}

/// What a key writes in the keyboard layout of the window in use
fn typed(e: &Event, mods: u32) -> Option<String> {
    let mut state = [0u8; 256];
    let mut hold = |k: VIRTUAL_KEY, on: bool, how: u8| if on { state[k.0 as usize] = how };
    hold(VK_SHIFT, mods & SHIFT != 0, 0x80);
    hold(VK_CONTROL, mods & ALTGR != 0, 0x80);
    hold(VK_MENU, mods & ALTGR != 0, 0x80);
    hold(VK_CAPITAL, e.caps, 1);
    let mut out = [0u16; 8];
    // 4: the accents that wait for a letter go on waiting for the one who types
    let n = unsafe {
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
        ToUnicodeEx(e.code, e.scan, &state, &mut out, 4, layout)
    };
    // Less than 0: one of these accents
    let n = if n < 0 { 1 } else { n as usize };
    let text = String::from_utf16_lossy(&out[..n.min(out.len())]);
    (!text.is_empty() && !text.chars().any(|c| c.is_control() || c.is_whitespace())).then_some(text)
}

/// What a key writes while Alt is held, as if it was not (`switch.rs`)
pub fn letter(code: u32, scan: u32, shift: bool) -> Option<String> {
    typed(&Event { code, scan, down: true, mods: 0, caps: false }, if shift { SHIFT } else { 0 })
}

/// The keys that write nothing
fn named(code: u32) -> Option<String> {
    use crate::lang::tr;
    let name = match VIRTUAL_KEY(code as u16) {
        VK_SPACE => tr("Espaço", "Space"),
        VK_RETURN => "Enter",
        VK_BACK => "Backspace",
        VK_TAB => "Tab",
        VK_ESCAPE => "Esc",
        VK_CAPITAL => "Caps",
        VK_LEFT => "←",
        VK_RIGHT => "→",
        VK_UP => "↑",
        VK_DOWN => "↓",
        VK_HOME => "Home",
        VK_END => "End",
        VK_PRIOR => "PgUp",
        VK_NEXT => "PgDn",
        VK_INSERT => "Ins",
        VK_DELETE => "Del",
        VK_SNAPSHOT => "PrtSc",
        VK_SCROLL => "ScrLk",
        VK_PAUSE | VK_CANCEL => "Pause",
        VK_NUMLOCK => "Num",
        VK_APPS => "Menu",
        VK_VOLUME_UP => "Vol +",
        VK_VOLUME_DOWN => "Vol −",
        VK_VOLUME_MUTE => tr("Mudo", "Mute"),
        VK_MEDIA_PLAY_PAUSE => "Play",
        VK_MEDIA_NEXT_TRACK => tr("Próxima", "Next"),
        VK_MEDIA_PREV_TRACK => tr("Anterior", "Previous"),
        VK_MEDIA_STOP => "Stop",
        k if (VK_F1.0..=VK_F24.0).contains(&k.0) => return Some(format!("F{}", k.0 - VK_F1.0 + 1)),
        _ => return None,
    };
    Some(name.into())
}

/// Which one of `MODS` a key is
fn modifier(code: u32) -> Option<u32> {
    Some(match VIRTUAL_KEY(code as u16) {
        VK_LWIN | VK_RWIN => WIN,
        VK_LCONTROL | VK_RCONTROL | VK_CONTROL => CTRL,
        VK_LMENU | VK_MENU => ALT,
        VK_RMENU if FALSE_CTRL.load(Ordering::Relaxed) => ALTGR,
        VK_RMENU => ALT,
        VK_LSHIFT | VK_RSHIFT | VK_SHIFT => SHIFT,
        _ => return None,
    })
}

/// A key, with what was held
#[derive(Clone, Debug, PartialEq)]
pub struct Press {
    mods: u32,
    /// Empty: only what is in `mods`
    label: String,
    /// It writes something
    typed: bool,
    /// It is still the same press, for the ones who hold it
    again: bool,
}

#[derive(Default)]
struct Reader {
    held: HashSet<u32>,
    /// One like Ctrl that went down, and nothing else since then
    alone: Option<(u32, Press)>,
}

impl Reader {
    fn read(&mut self, e: Event, typed: &dyn Fn(&Event, u32) -> Option<String>) -> Option<Press> {
        if !e.down {
            self.held.remove(&e.code);
            return self.alone.take_if(|a| a.0 == e.code).map(|a| a.1);
        }
        let again = !self.held.insert(e.code);
        if let Some(own) = modifier(e.code) {
            if !again {
                self.alone = Some((e.code, Press { mods: e.mods | own, label: String::new(), typed: false, again }));
            }
            return None;
        }
        self.alone = None;
        let name = named(e.code);
        // A shortcut, and not a letter with Shift or AltGr
        let shortcut = e.mods & (WIN | CTRL | ALT) != 0;
        if !shortcut && name.is_none() && let Some(label) = typed(&e, e.mods) {
            return Some(Press { mods: 0, label, typed: true, again });
        }
        let space = e.code == VK_SPACE.0 as u32 && !shortcut;
        let label = name.or_else(|| typed(&Event { caps: false, ..e }, 0).map(|t| t.to_uppercase()))?;
        Some(Press { mods: if space { 0 } else { e.mods }, label, typed: space, again })
    }
}

// ---- What is seen ----

/// What was pressed and is not on the screen yet
#[derive(Default)]
pub struct Feed {
    new: Mutex<Vec<Press>>,
    waker: Mutex<Option<Waker>>,
}

impl Feed {
    fn push(&self, press: Press) {
        self.new.lock().unwrap_or_else(|e| e.into_inner()).push(press);
        if let Some(wake) = self.waker.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            wake();
        }
    }
}

struct Cap {
    id: u32,
    label: String,
    times: u32,
    /// How far it is pressed: 1 when it comes, and then it goes back up
    press: Live<f32>,
    sink: Live<[f32; 2]>,
    /// `None`: it is up
    began: Option<f64>,
}

impl Cap {
    fn new(label: impl Into<String>, clock: f64) -> Cap {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        Cap { id: NEXT.fetch_add(1, Ordering::Relaxed), label: label.into(), times: 1, press: Live::new(1.0), sink: Live::new([0.0; 2]), began: Some(clock) }
    }

    fn hit(&mut self, clock: f64) {
        self.began = Some(clock);
    }

    /// Whether it still moves
    fn step(&mut self, clock: f64, size: f32) -> bool {
        let Some(began) = self.began else { return false };
        let k = ((clock - began) / RISE).clamp(0.0, 1.0) as f32;
        let press = (1.0 - k).powi(2);
        self.press.set(press);
        self.sink.set([0.0, press * size * 0.03]);
        if k >= 1.0 {
            self.began = None;
        }
        self.began.is_some()
    }

    /// In heights of a cap
    fn wide(&self) -> f32 {
        if self.label == MODS[0].1 {
            return 1.1;
        }
        let n = self.label.chars().count() as f32;
        (n * LETTER * if n > 1.0 { SMALL } else { LARGE } + 0.52).max(1.0)
    }
}

/// Some keys that go together: a shortcut, or what was typed without stopping
struct Line {
    id: u32,
    caps: Vec<Cap>,
    shortcut: bool,
    times: u32,
    at: Instant,
}

impl Line {
    fn wide(&self) -> f32 {
        self.caps.iter().map(|c| c.wide() + 2.0 * FREE + if c.times > 1 { TIMES } else { 0.0 }).sum()
    }
}

/// Seconds
const RISE: f64 = 0.55;
const FRAME: f64 = 1.0 / 60.0;
/// After the last one went away, when the window can go too
const GONE: f64 = 0.3;
/// All of these in heights of a cap: what is free around it, a line, how long a line can be, and the "×2"
const FREE: f32 = 0.09;
const LINE: f32 = 1.0 + 2.0 * FREE;
const LONG: f32 = 12.0;
const TIMES: f32 = 0.85;
/// The letters: alone or in a name, and how wide one is
const LARGE: f32 = 0.44;
const SMALL: f32 = 0.31;
const LETTER: f32 = 0.6;
/// From the corner of what the bar and the dock leave free, in points
const EDGE: f32 = 14.0;

/// Room for the biggest that `/config` allows
pub const SIZE: (f32, f32) = (settings::CAP.1 as f32 * LONG, settings::CAP.1 as f32 * LINE * settings::LINES.1 as f32);

pub static LOGO: Icon = Icon { name: "win", view: 16.0, body: r#"<path d="M1.5 1.5h6v6h-6zM8.5 1.5h6v6h-6zM1.5 8.5h6v6h-6zM8.5 8.5h6v6h-6z" fill="currentColor"/>"# };

pub struct Caster {
    hub: Arc<Hub>,
    feed: Arc<Feed>,
    screen: Screen,
    size: (u32, u32),
    pub window: Arc<OnceLock<WindowHandle>>,
    /// The newest at the end
    lines: Vec<Line>,
    seen: Settings,
    /// Whether the window is on the screen, and when it can go away
    shown: bool,
    leaves: Option<f64>,
}

impl Caster {
    pub fn new(hub: Arc<Hub>, feed: Arc<Feed>, screen: Screen, size: (u32, u32)) -> Self {
        Caster { hub, feed, screen, size, window: Default::default(), lines: vec![], seen: settings::now(), shown: false, leaves: None }
    }

    fn add(&mut self, p: Press, s: &Cast, clock: f64, now: Instant) {
        let last = self.lines.last_mut();
        if p.mods != 0 {
            let mut labels: Vec<&str> = MODS.iter().filter(|m| p.mods & m.0 != 0).map(|m| m.1).collect();
            labels.extend(Some(p.label.as_str()).filter(|l| !l.is_empty()));
            if let Some(l) = last.filter(|l| l.shortcut && l.caps.iter().map(|c| c.label.as_str()).eq(labels.iter().copied())) {
                (l.times, l.at) = (l.times + 1, now);
                l.caps.iter_mut().for_each(|c| c.hit(clock));
                return;
            }
            let caps = labels.into_iter().map(|l| Cap::new(l, clock)).collect();
            return self.push(caps, true, s, now);
        }
        let new = Cap::new(p.label, clock);
        if let Some(l) = last.filter(|l| !l.shortcut) {
            // The letters are written one by one, as in the text. The others are counted
            if let Some(c) = l.caps.last_mut().filter(|c| c.label == new.label && (p.again || !p.typed)) {
                (c.times, l.at) = (c.times + 1, now);
                return c.hit(clock);
            }
            if l.wide() + new.wide() + 2.0 * FREE + TIMES <= LONG {
                l.at = now;
                return l.caps.push(new);
            }
        }
        self.push(vec![new], false, s, now);
    }

    fn push(&mut self, caps: Vec<Cap>, shortcut: bool, s: &Cast, now: Instant) {
        self.lines.push(Line { id: caps[0].id, caps, shortcut, times: 1, at: now });
        let extra = self.lines.len().saturating_sub(s.lines as usize);
        self.lines.drain(..extra);
    }

    fn show(&mut self, on: bool) {
        if let Some(w) = self.window.get().filter(|_| self.shown != on) {
            if on {
                w.set_position(corner(&self.screen, self.size, settings::now().cast.corner));
            }
            w.set_visible(on);
            self.shown = on;
        }
    }
}

/// Where the window goes, in pixels. The corners are the ones of `settings::CORNERS`
fn corner(screen: &Screen, (w, h): (u32, u32), corner: usize) -> (i32, i32) {
    let (r, edge) = (screen.free(), (EDGE as f64 * screen.scale).round() as i32);
    (
        if is_right(corner) { r.right - edge - w as i32 } else { r.left + edge },
        if is_bottom(corner) { r.bottom - edge - h as i32 } else { r.top + edge },
    )
}

fn is_right(corner: usize) -> bool {
    corner % 2 == 1
}

fn is_bottom(corner: usize) -> bool {
    corner >= 2
}

pub fn setup(s: &mut Caster, waker: Waker) {
    s.hub.listen(waker.clone());
    *s.feed.waker.lock().unwrap() = Some(waker);
}

pub fn poll(s: &mut Caster, clock: f64, tx: &mut Tx) -> bool {
    let (now, all) = (Instant::now(), settings::now());
    let cast = all.cast;
    let new = std::mem::take(&mut *s.feed.new.lock().unwrap_or_else(|e| e.into_inner()));
    let mut draw = !new.is_empty();
    if s.seen != all {
        s.seen = all;
        draw = true;
        if s.shown && let Some(w) = s.window.get() {
            w.set_position(corner(&s.screen, s.size, cast.corner));
        }
    }
    for p in new {
        s.add(p, &cast, clock, now);
    }
    let lasts = Duration::from_secs(cast.seconds as u64);
    let before = s.lines.len();
    s.lines.retain(|l| cast.on && now.duration_since(l.at) < lasts);
    let extra = s.lines.len().saturating_sub(cast.lines as usize);
    s.lines.drain(..extra);
    draw |= s.lines.len() != before;
    if draw {
        animate(tx);
    }
    if s.lines.is_empty() {
        if s.shown {
            let at = *s.leaves.get_or_insert(clock + GONE);
            if clock >= at { s.show(false) } else { tx.wake_at(at) }
        }
    } else {
        s.leaves = None;
        s.show(true);
        if !s.shown && !rune::is_headless() {
            tx.wake_at(clock + 0.05); // There is no window yet
        }
    }
    let size = cast.size as f32;
    if s.lines.iter_mut().flat_map(|l| &mut l.caps).fold(false, |any, c| c.step(clock, size) || any) {
        tx.wake_at(clock + FRAME);
    }
    if let Some(first) = s.lines.iter().map(|l| l.at).min() {
        tx.wake_after((first + lasts).saturating_duration_since(now) + Duration::from_millis(5));
    }
    draw
}

/// What is written on the metal: dark, but for a color that is dark itself
fn ink() -> u32 {
    let color = settings::now().accent;
    if colors::contrast(0x14100e, color) > 3.5 { 0x14100e } else { 0xffffff }
}

fn words(label: &str, size: f32, color: Color) -> El {
    if label == MODS[0].1 {
        return icon(&LOGO, size * 0.36).color(color);
    }
    let share = if label.chars().count() > 1 { SMALL } else { LARGE };
    text(label.to_string()).font(TextStyle { family: crate::fonts::family(), ..TextStyle::new(size * share, 600.0) }).color(color)
}

fn cap(c: &Cap, size: f32, still: bool) -> El {
    static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
    let shader = ElementShader::new(SPEC.get_or_init(|| ShaderSpec::new(concat!(include_str!("studio.wgsl"), include_str!("cast.wgsl"))))).hide_while_compiling();
    let flows = settings::now().flow && !still;
    let shader = if still { shader.uniform_f32(0.0) } else { shader.live_f32(&c.press) };
    let shader = shader.clock(flows).uniform_f32((c.id % 17) as f32).uniform_f32(FREE / LINE).uniform_f32(flows as u32 as f32).uniform_color(accent());
    let (w, h) = ((c.wide() + 2.0 * FREE) * size, LINE * size);
    // Cut into the metal: a light edge below the letters
    let light = if ink() == 0xffffff { Color::BLACK.alpha(0.35) } else { Color::WHITE.alpha(0.4) };
    let layer = |down: f32, color| el().absolute(0.0, down - size * 0.053).size(w, h).center().child(words(&c.label, size, color));
    let mut label = el().absolute(0.0, 0.0).size(w, h).child(layer((size * 0.022).max(0.75), light)).child(layer(0.0, Color::srgb(ink())));
    if !still {
        label = label.live_offset(&c.sink);
    }
    let own = el().key(format!("cap-{}", c.id)).label(c.label.clone()).size(w, h).child(el().absolute(0.0, 0.0).size(w, h).shader(shader)).child(label)
        .transition(Transition::scale(0.8).allow_small_scale()).transition_motion(CSS_ENTER, CSS_EXIT);
    if c.times > 1 { row().key(format!("some-{}", c.id)).center_y().child(own).child(times(c.id, c.times, size)) } else { own }
}

/// It is over whatever is on the screen, so it has a background of its own
fn times(id: u32, n: u32, size: f32) -> El {
    let font = TextStyle { family: crate::fonts::family(), ..TextStyle::new(size * 0.26, 600.0) };
    el().w(TIMES * size).center().child(
        el().key(format!("times-{id}")).h(size * 0.42).px(size * 0.12).radius(size * 0.21).center().fill(Color::srgb(0x14100e).alpha(0.78))
            .child(text(format!("×{n}")).font(font).color(Color::WHITE)))
}

pub fn view(s: &Caster, cx: &mut Cx<Caster>) -> El {
    let cast = settings::now().cast;
    let (size, still) = (cast.size as f32, cx.is_reduced_motion());
    let one = |(age, l): (usize, &Line)| {
        let mut out = row().key(format!("line-{}", l.id)).w_full().h(LINE * size).center_y().opacity((1.0 - age as f32 * 0.16).max(0.4))
            .children(is_right(cast.corner).then(|| el().w(0.0).grow(1.0)))
            .children(l.caps.iter().map(|c| cap(c, size, still)).collect::<Vec<_>>());
        if l.times > 1 {
            out = out.child(times(l.id, l.times, size));
        }
        out.transition(Transition::opacity()).transition_motion(CSS_ENTER, CSS_EXIT)
    };
    // The newest is the nearest to the corner
    let mut lines: Vec<El> = s.lines.iter().rev().enumerate().map(one).collect();
    let bottom = is_bottom(cast.corner);
    if bottom {
        lines.reverse();
    }
    let lines = col().key("cast").w_full().children(lines);
    let space = || el().w_full().h(0.0).grow(1.0);
    let all = col().w_full().h_full();
    if bottom { all.child(space()).child(lines) } else { all.child(lines).child(space()) }
}

/// Some keys, to be seen without a keyboard
#[cfg(debug_assertions)]
pub fn pretend(s: &mut Caster) {
    settings::change(|s| (s.cast.on, s.cast.lines, s.cast.seconds) = (true, 5, settings::SECONDS.1));
    let press = |mods, label: &str, typed| Press { mods, label: label.into(), typed, again: false };
    let mut all: Vec<Press> = "ggVG:w".chars().map(|c| press(0, &c.to_string(), true)).collect();
    all.push(press(0, "Enter", false));
    all.extend([press(CTRL | SHIFT, "P", false), press(ALT, "Tab", false), press(ALT, "Tab", false), press(WIN | SHIFT, "S", false)]);
    all.extend([press(0, "↓", false), press(0, "↓", false), press(0, "↓", false), press(0, "F12", false), press(0, "ç", true), press(0, "Backspace", false)]);
    let cast = settings::now().cast;
    for p in all {
        s.add(p, &cast, -10.0, Instant::now());
    }
}

/// `metal --cast out.txt`: hears the keyboard for some seconds, beside a Metal that is in use, and presses keys that no
/// program knows. Tells what was on the screen, and not what somebody else typed meanwhile
#[cfg(debug_assertions)]
pub fn trial(feed: Arc<Feed>, me: rune::AppHandle<Caster>, out: String) {
    settings::change(|s| (s.cast.on, s.cast.seconds, s.cast.corner) = (true, 1, 3));
    std::thread::spawn(move || {
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        let key = |k: VIRTUAL_KEY, up: bool| {
            let flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
            let one = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: flags, ..Default::default() } } };
            unsafe { SendInput(&[one], size_of::<INPUT>() as i32) };
        };
        let look = |when: &str| {
            let (send, got) = channel();
            me.update(move |s, _| {
                let known = |c: &Cap| if MODS.iter().any(|m| m.1 == c.label) || c.label.starts_with('F') { c.label.clone() } else { "?".into() };
                let lines: Vec<String> = s.lines.iter().map(|l| format!("{} x{}", l.caps.iter().map(known).collect::<Vec<_>>().join(" "), l.times)).collect();
                let _ = send.send(lines);
            });
            let lines = got.recv_timeout(Duration::from_secs(1));
            let window = unsafe { FindWindowW(None, windows::core::w!("Metal keys")) }.unwrap_or_default();
            let mut r = RECT::default();
            let _ = unsafe { GetWindowRect(window, &mut r) };
            format!("{when}: visible={} at={:?} {lines:?}\n", unsafe { IsWindowVisible(window) }.as_bool(), (r.left, r.top, r.right, r.bottom))
        };
        wait(1500);
        let mut log = look("before");
        run(feed);
        wait(200);
        for (k, up) in [(VK_F21, false), (VK_F21, true), (VK_F22, false), (VK_F22, true), (VK_RCONTROL, false), (VK_F23, false), (VK_F23, true), (VK_F23, false), (VK_F23, true), (VK_RCONTROL, true)] {
            key(k, up);
            wait(30);
        }
        wait(300);
        log += &look("pressed");
        wait(2000);
        log += &look("later");
        let start = Instant::now();
        let mut ask = None;
        sys::init_com();
        (0..20).for_each(|_| { secret(&mut ask); });
        log += &format!("asking about a password takes {:?}\n", start.elapsed() / 20);
        let _ = std::fs::write(out, log);
        std::process::exit(0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::film::at;
    use rune::{App, AppSpec, Env, Runtime};

    fn event(code: VIRTUAL_KEY, down: bool, mods: u32) -> Event {
        Event { code: code.0 as u32, scan: 0, down, mods, caps: false }
    }

    /// Without the keyboard of who runs the tests
    fn writes(e: &Event, mods: u32) -> Option<String> {
        let c = char::from_u32(e.code).filter(char::is_ascii_alphanumeric)?;
        Some(if mods & SHIFT != 0 { c.to_string() } else { c.to_ascii_lowercase().to_string() })
    }

    fn says(r: &mut Reader, code: VIRTUAL_KEY, down: bool, mods: u32) -> Option<(u32, String, bool, bool)> {
        r.read(event(code, down, mods), &writes).map(|p| (p.mods, p.label, p.typed, p.again))
    }

    #[test]
    fn letters_and_shortcuts_are_not_the_same() {
        let r = &mut Reader::default();
        assert_eq!(says(r, VK_G, true, 0), Some((0, "g".into(), true, false)));
        assert_eq!(says(r, VK_G, true, 0), Some((0, "g".into(), true, true)), "held");
        assert_eq!(says(r, VK_G, false, 0), None);
        assert_eq!(says(r, VK_G, true, SHIFT), Some((0, "G".into(), true, false)));
        assert_eq!(says(r, VK_P, true, CTRL | SHIFT), Some((CTRL | SHIFT, "P".into(), false, false)));
        assert_eq!(says(r, VK_TAB, true, SHIFT), Some((SHIFT, "Tab".into(), false, false)));
        assert_eq!(says(r, VK_SPACE, true, SHIFT), Some((0, "Espaço".into(), true, false)));
        assert_eq!(says(r, VK_SPACE, true, ALT).unwrap().0, ALT);
        assert_eq!(says(r, VK_F12, true, 0).unwrap().1, "F12");
    }

    #[test]
    fn what_only_holds_is_shown_when_it_was_alone() {
        let r = &mut Reader::default();
        assert_eq!(says(r, VK_LWIN, true, 0), None);
        assert_eq!(says(r, VK_LWIN, true, WIN), None);
        assert_eq!(says(r, VK_LWIN, false, WIN), Some((WIN, String::new(), false, false)));
        says(r, VK_LCONTROL, true, 0);
        assert!(says(r, VK_C, true, CTRL).is_some());
        says(r, VK_C, false, CTRL);
        assert_eq!(says(r, VK_LCONTROL, false, CTRL), None);
    }

    fn caster() -> Runtime<Caster> {
        settings::change(|s| s.cast.on = true);
        let screen = Screen { at: (0, 0), size: (1920, 1080), scale: 1.0 };
        let state = Caster::new(Default::default(), Default::default(), screen, (SIZE.0 as u32, SIZE.1 as u32));
        let mut rt = App::new(AppSpec::<Caster> { poll: Some(poll), ..AppSpec::without_init("cast", SIZE, view) }).with_state(state).headless_runtime(SIZE, Env::default());
        roll_all(&mut rt);
        rt
    }

    /// The metal of the caps goes on for longer than what `roll` waits for
    fn roll_all(rt: &mut Runtime<Caster>) {
        (0..60).for_each(|_| { rt.frame(FRAME); });
    }

    fn press(rt: &mut Runtime<Caster>, mods: u32, label: &str, typed: bool) {
        let p = Press { mods, label: label.into(), typed, again: false };
        rt.update(move |s, tx| {
            s.feed.push(p);
            tx.request_poll();
        });
        roll_all(rt);
    }

    fn seen(rt: &Runtime<Caster>) -> Vec<(String, u32)> {
        let name = |l: &Line| l.caps.iter().map(|c| if c.times > 1 { format!("{}*{}", c.label, c.times) } else { c.label.clone() }).collect::<Vec<_>>().join(" ");
        rt.state.lines.iter().map(|l| (name(l), l.times)).collect()
    }

    /// With the real Windows: cargo test -- --ignored. Opens a small window for a moment, which takes the keyboard
    #[test]
    #[ignore]
    fn a_password_is_known() {
        use windows::core::w;
        sys::init_com();
        let (send, ready) = channel();
        std::thread::spawn(move || unsafe {
            let style = WS_POPUP | WS_VISIBLE | WS_BORDER;
            let open = |more: u32| CreateWindowExW(WS_EX_TOPMOST, w!("EDIT"), w!("abc"), WINDOW_STYLE(style.0 | more), 200, 200, 200, 40, None, None, None, None).unwrap();
            for (more, name) in [(ES_PASSWORD as u32, true), (0, false)] {
                let h = open(more);
                let _ = SetForegroundWindow(h);
                let _ = SetFocus(h);
                let _ = send.send((name, GetForegroundWindow() == h));
                let end = Instant::now() + Duration::from_millis(1200);
                let mut m = MSG::default();
                while Instant::now() < end {
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
                    std::thread::sleep(Duration::from_millis(5));
                }
                let _ = DestroyWindow(h);
            }
        });
        let mut ask = None;
        for (password, front) in ready {
            assert!(front, "Windows did not let it take the keyboard");
            std::thread::sleep(Duration::from_millis(300));
            assert_eq!(secret(&mut ask), password);
        }
    }

    #[test]
    fn it_keeps_the_last_ones() {
        let mut rt = caster();
        for c in ["l", "l", "Enter", "Enter"] {
            press(&mut rt, 0, c, c.len() == 1);
        }
        assert_eq!(seen(&rt), [("l l Enter*2".into(), 1)]);
        press(&mut rt, CTRL, "Z", false);
        press(&mut rt, CTRL, "Z", false);
        press(&mut rt, WIN, "", false);
        assert_eq!(seen(&rt), [("l l Enter*2".into(), 1), ("Ctrl Z".into(), 2), ("Win".into(), 1)]);
        press(&mut rt, 0, "a", true);
        assert_eq!(seen(&rt)[0].0, "Ctrl Z", "only the last three");
        // They go away by themselves
        let old = Instant::now() - Duration::from_secs(60);
        rt.update(move |s, tx| {
            s.lines.iter_mut().for_each(|l| l.at = old);
            tx.request_poll();
        });
        roll_all(&mut rt);
        assert!(rt.state.lines.is_empty());
    }

    #[test]
    fn a_long_text_goes_to_another_line_and_all_fit() {
        let mut rt = caster();
        settings::change(|s| (s.cast.size, s.cast.lines) = (settings::CAP.1, settings::LINES.1));
        for n in 0..80 {
            press(&mut rt, 0, ["a", "Backspace", "b", "Espaço"][n % 4], true);
        }
        press(&mut rt, WIN | CTRL | ALT | SHIFT, "Backspace", false);
        press(&mut rt, WIN | CTRL | ALT | SHIFT, "Backspace", false);
        assert_eq!(rt.state.lines.len(), settings::LINES.1 as usize);
        for l in &rt.state.lines {
            for key in l.caps.iter().map(|c| format!("cap-{}", c.id)).chain((l.times > 1).then(|| format!("times-{}", l.id))) {
                let r = at(&rt, &key).unwrap();
                assert!(r[0] >= -0.5 && r[0] + r[2] <= SIZE.0 + 0.5 && r[1] >= -0.5 && r[1] + r[3] <= SIZE.1 + 0.5, "{key} {r:?}");
            }
        }
    }

    #[test]
    fn each_corner_has_the_newest_at_its_edge() {
        let mut rt = caster();
        press(&mut rt, CTRL, "A", false);
        press(&mut rt, CTRL, "B", false);
        let screen = rt.state.screen;
        let free = screen.free();
        for n in 0..settings::CORNERS.len() {
            settings::change(|s| s.cast.corner = n);
            rt.update(|_, tx| tx.request_poll());
            roll_all(&mut rt);
            let [old, new] = [0, 1].map(|i| {
                // From the first key to the last
                let [first, last] = [0, 1].map(|c| at(&rt, &format!("cap-{}", rt.state.lines[i].caps[c].id)).unwrap());
                [first[0], first[1], last[0] + last[2] - first[0], first[3]]
            });
            assert_eq!(new[1] > old[1], is_bottom(n));
            let gap = if is_right(n) { SIZE.0 - new[0] - new[2] } else { new[0] };
            let end = if is_bottom(n) { SIZE.1 - new[1] - new[3] } else { new[1] };
            assert!(gap.abs() < 0.6 && end.abs() < 0.6, "{n}: {new:?}");
            let at = corner(&screen, (100, 50), n);
            assert_eq!((at.0 > 900, at.1 > 500), (is_right(n), is_bottom(n)));
            assert!(at.0 >= free.left && at.0 + 100 <= free.right && at.1 >= free.top && at.1 + 50 <= free.bottom, "{at:?}");
        }
    }

    #[test]
    fn turned_off_it_forgets_everything() {
        let mut rt = caster();
        press(&mut rt, CTRL, "A", false);
        settings::change(|s| s.cast.on = false);
        rt.update(|_, tx| tx.request_poll());
        roll_all(&mut rt);
        assert!(rt.state.lines.is_empty());
    }
}
