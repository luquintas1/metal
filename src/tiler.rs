//! Metal's own window manager: does on the screen what `tree.rs` decides. One thread hears what
//! happens to the windows and the shortcuts of `keys.txt`, looks at how everything is, and moves
//! what is not in its place. It never trusts the order of the events, only what it sees.
//!
//! `/janelas` turns it off and on (`wm.rs`).
//!
//! Windows of other workspaces are cloaked, as Windows does with its virtual desktops. If Metal
//! ends in a bad way they would stay like that, so all of them are in a file, and the guard
//! (`metal --guard`) brings them back.
use crate::lang::{Said, Tr};
use crate::hub::{Wm, Workspace};
use crate::keys::{self, Do, Key};
use crate::tree::{Id, Place, Rect, Screen, State, World};
use crate::{cube, open, place, settings, slide, sys};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IServiceProvider};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl};

/// How long a program has to do what it was asked before being asked again
const GRACE: Duration = Duration::from_millis(150);
/// Some never do: they have a size they don't leave
const TRIES: u32 = 4;
/// After this a program that moves by itself is put back again
const CALM: Duration = Duration::from_secs(5);
/// Dragging a window tells hundreds of things each second
const REST: Duration = Duration::from_millis(8);

// ---- What the keys run ----

/// `%NAME%` becomes what it is in the environment
fn expand(text: &str) -> String {
    let mut parts = text.split('%');
    let mut out = parts.next().unwrap_or_default().to_string();
    let rest: Vec<&str> = parts.collect();
    for pair in rest.chunks(2) {
        match pair {
            [name, after] => {
                out += &std::env::var(name).unwrap_or_else(|_| format!("%{name}%"));
                out += after;
            }
            _ => { out.push('%'); out += pair[0] }
        }
    }
    out
}

fn run(line: &str) {
    // Before knowing the folders, which may have spaces
    let (program, args) = line.split_once(' ').unwrap_or((line, ""));
    sys::open(expand(program), &expand(args));
}

/// A shortcut that another program has registered
#[derive(Clone, Copy)]
struct Taken {
    mods: u32,
    code: u32,
    /// In `Tiler::keys`
    at: usize,
    repeats: bool,
}

/// Windows gives a shortcut to whoever asks first, and the overlay of NVIDIA wants Alt-R. These are
/// caught before they get there. All the keys go by here, so it only listens while there is one of
/// them, looks for nothing else, and has a thread of its own: a slow one would hold the keyboard
mod taken {
    use super::*;

    static KEYS: Mutex<Vec<Taken>> = Mutex::new(vec![]);
    static LISTENER: AtomicU32 = AtomicU32::new(0);
    /// The one being held
    static HELD: AtomicU32 = AtomicU32::new(0);

    /// From now on these ones. Tells whether it can
    pub fn hold(keys: Vec<Taken>) -> bool {
        let none = keys.is_empty();
        *KEYS.lock().unwrap() = keys;
        let now = LISTENER.load(Ordering::Acquire);
        if none {
            if now != 0 {
                LISTENER.store(0, Ordering::Release);
                let _ = unsafe { PostThreadMessageW(now, WM_QUIT, WPARAM(0), LPARAM(0)) };
            }
            return true;
        }
        if now != 0 {
            return true;
        }
        let (send, ready) = std::sync::mpsc::channel();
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
        let thread = ready.recv().ok().flatten().unwrap_or(0);
        LISTENER.store(thread, Ordering::Release);
        thread != 0
    }

    unsafe extern "system" fn heard(code: i32, what: WPARAM, about: LPARAM) -> LRESULT {
        let pass = || unsafe { CallNextHookEx(None, code, what, about) };
        if code != HC_ACTION as i32 {
            return pass();
        }
        let key = unsafe { (*(about.0 as *const KBDLLHOOKSTRUCT)).vkCode };
        let held = HELD.load(Ordering::Relaxed) == key;
        if !matches!(what.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
            // Who did not hear it go down does not hear it go up
            return if held { crate::cast::hear(what, about); HELD.store(0, Ordering::Relaxed); LRESULT(1) } else { pass() };
        }
        // While it is open the letters search
        if crate::switch::is_open() {
            return pass();
        }
        let Ok(keys) = KEYS.try_lock() else { return pass() };
        if !keys.iter().any(|k| k.code == key) {
            return pass();
        }
        let mods = keys::mods();
        let Some(k) = keys.iter().find(|k| (k.code, k.mods) == (key, mods)) else { return pass() };
        // Nobody else hears of it
        crate::cast::hear(what, about);
        HELD.store(key, Ordering::Relaxed);
        if !held || k.repeats {
            let _ = unsafe { PostThreadMessageW(THREAD.load(Ordering::Acquire), WM_HOTKEY, WPARAM(k.at), LPARAM(0)) };
            keys::not_alone();
        }
        LRESULT(1)
    }
}

// ---- Hiding ----

const SHELL: GUID = GUID::from_u128(0xc2f03a33_21f5_47fa_b4bb_156362a2f239);

/// How Explorer sees the windows. Not documented: what comes before each function is only here to
/// give it its place
#[windows_core::interface("1841c6d7-4f9d-42c0-af41-8747538f10e5")]
unsafe trait IViews: IUnknown {
    unsafe fn a(&self) -> HRESULT;
    unsafe fn b(&self) -> HRESULT;
    unsafe fn c(&self) -> HRESULT;
    unsafe fn of(&self, window: HWND, out: *mut Option<IView>) -> HRESULT;
}

#[windows_core::interface("372e1d3b-38d3-42e4-a15b-8ab2b178f513")]
unsafe trait IView: IUnknown {
    unsafe fn a(&self) -> HRESULT;
    unsafe fn b(&self) -> HRESULT;
    unsafe fn c(&self) -> HRESULT;
    unsafe fn d(&self) -> HRESULT;
    unsafe fn e(&self) -> HRESULT;
    unsafe fn f(&self) -> HRESULT;
    unsafe fn g(&self) -> HRESULT;
    unsafe fn h(&self) -> HRESULT;
    unsafe fn i(&self) -> HRESULT;
    unsafe fn cloak(&self, kind: u32, how: i32) -> HRESULT;
}

/// Hides windows of other programs, which DWM itself does not let us do
#[derive(Default)]
struct Views(Option<IViews>);

impl Views {
    fn cloak(&mut self, id: Id, on: bool) -> bool {
        // Explorer may have started again since the last time
        for _ in 0..2 {
            if self.0.is_none() {
                self.0 = unsafe { CoCreateInstance::<_, IServiceProvider>(&SHELL, None, CLSCTX_ALL).and_then(|s| s.QueryService(&<IViews as windows::core::Interface>::IID)) }.ok();
            }
            if let Some(views) = &self.0 {
                let mut view = None;
                let ok = unsafe { views.of(win(id), &mut view) }.is_ok();
                if ok && view.is_some_and(|v| unsafe { v.cloak(1, if on { 2 } else { 0 }) }.is_ok()) {
                    return true;
                }
            }
            self.0 = None;
        }
        false
    }
}

fn win(id: Id) -> HWND {
    HWND(id as _)
}

/// Hides a window as the workspaces do, for `--switch`
#[cfg(debug_assertions)]
pub fn hide(id: Id, on: bool) -> bool {
    start_com();
    Views::default().cloak(id, on)
}

fn cloaked(id: Id) -> bool {
    let mut c = 0u32;
    let _ = unsafe { DwmGetWindowAttribute(win(id), DWMWA_CLOAKED, &mut c as *mut _ as _, 4) };
    c != 0
}

/// Windows without the focus let a little of what is behind through
/// Whether it could not be seen through before
pub fn set_alpha(id: Id, alpha: u8) -> bool {
    unsafe {
        let ex = GetWindowLongPtrW(win(id), GWL_EXSTYLE);
        if ex & WS_EX_LAYERED.0 as isize == 0 {
            if alpha == 255 {
                return false;
            }
            SetWindowLongPtrW(win(id), GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
        } else {
            // One that draws its own transparency
            let mut how = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
            if GetLayeredWindowAttributes(win(id), None, None, Some(&mut how)).is_err() || how.contains(LWA_COLORKEY) {
                return false;
            }
        }
        let _ = SetLayeredWindowAttributes(win(id), COLORREF(0), alpha, LWA_ALPHA);
        ex & WS_EX_LAYERED.0 as isize == 0
    }
}

/// As it was before us
pub fn unveil(id: Id) {
    unsafe {
        let ex = GetWindowLongPtrW(win(id), GWL_EXSTYLE);
        SetWindowLongPtrW(win(id), GWL_EXSTYLE, ex & !(WS_EX_LAYERED.0 as isize));
        let _ = RedrawWindow(win(id), None, None, RDW_ERASE | RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN);
    }
}

// ---- How things are ----

fn rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

/// With the edges that can't be seen, but can be dragged
fn outer(id: Id) -> Rect {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(win(id), &mut r) };
    rect(r)
}

/// What can be seen of it
fn inner(id: Id) -> Rect {
    let mut r = RECT::default();
    let found = unsafe { DwmGetWindowAttribute(win(id), DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32) };
    if found.is_ok() && r.right > r.left { rect(r) } else { outer(id) }
}

fn near(a: &Rect, b: &Rect) -> bool {
    [(a.x, b.x), (a.y, b.y), (a.w, b.w), (a.h, b.h)].iter().all(|(a, b)| (a - b).abs() <= 2)
}

fn iconic(id: Id) -> bool {
    unsafe { IsIconic(win(id)) }.as_bool()
}
fn zoomed(id: Id) -> bool {
    unsafe { IsZoomed(win(id)) }.as_bool()
}

fn pid(id: Id) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(win(id), Some(&mut pid)) };
    pid
}

fn is_desktop(id: Id) -> bool {
    id == 0 || matches!(sys::class(win(id)).as_str(), "Progman" | "WorkerW")
}

fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Whether Windows does not let us change it: the program runs as administrator, and metal does not.
/// It is asked for a change that changes nothing, only to see the answer
pub fn locked(id: Id) -> bool {
    let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE | SWP_NOSENDCHANGING | SWP_ASYNCWINDOWPOS;
    unsafe { SetWindowPos(win(id), None, 0, 0, 0, 0, how) }.is_err_and(|e| e.code() == ERROR_ACCESS_DENIED.to_hresult())
}

/// Windows that are left alone (`None`), and the small ones that float
fn rule(id: Id) -> Option<State> {
    let (_, exe) = open::owner(win(id));
    let name = exe.rsplit('\\').next().unwrap_or_default().to_lowercase();
    let (class, title) = (sys::class(win(id)), sys::title(win(id)));
    let title_has = |t: &str| title.to_lowercase().replace('-', " ").contains(t);
    let alone = match name.as_str() {
        "flow.launcher.exe" | "vidro.exe" | "metal.exe" => true,
        "powertoys.exe" | "powertoys.poweraccent.exe" => class.contains("PowerAccent") || title.ends_with(" - Peek"),
        "lively.exe" => class.starts_with("HwndWrapper"),
        "excel.exe" => class != "XLMAIN",
        "winword.exe" => class != "OpusApp",
        "powerpnt.exe" => class != "PPTFrameClass",
        _ => title == "Command Palette" || (title_has("picture in picture") && (class.starts_with("Chrome_WidgetWin") || class.starts_with("Mozilla"))),
    };
    if alone || locked(id) {
        return None;
    }
    let style = unsafe { GetWindowLongPtrW(win(id), GWL_STYLE) } as u32;
    Some(if style & WS_THICKFRAME.0 == 0 || name == "sndvol.exe" { State::Float } else { State::Tiled })
}

/// Neither its edges nor a button change its size: it only draws the one it has, and with another it
/// is cut or has rubbish around it
fn fixed(id: Id) -> bool {
    let style = unsafe { GetWindowLongPtrW(win(id), GWL_STYLE) } as u32;
    style & (WS_THICKFRAME.0 | WS_MAXIMIZEBOX.0) == 0
}

/// A browser also takes its edges off for a moment, on its way out of full screen
const BARE: Duration = Duration::from_millis(300);

// ---- The thread ----

/// Zero when Metal is not the window manager
static THREAD: AtomicU32 = AtomicU32::new(0);
static ORDERS: Mutex<Vec<Do>> = Mutex::new(vec![]);
/// The line of the file that makes no sense
const WRONG: Tr = Tr("keys.txt linha {}", "keys.txt line {}");
const LOOK: u32 = WM_APP + 1;
const STOP: u32 = WM_APP + 2;

pub fn on() -> bool {
    THREAD.load(Ordering::Acquire) != 0
}

fn post(message: u32) {
    let thread = THREAD.load(Ordering::Acquire);
    if thread != 0 {
        let _ = unsafe { PostThreadMessageW(thread, message, WPARAM(0), LPARAM(0)) };
    }
}

pub fn tell(what: Do) {
    ORDERS.lock().unwrap().push(what);
    post(LOOK);
}

/// The settings are others
pub fn restyle() {
    post(LOOK);
}

/// What the events said since the last look
#[derive(Default)]
struct Heard {
    dirty: bool,
    dragging: Option<Id>,
    dropped: Option<Id>,
    /// Only these matter when something moves
    known: HashSet<Id>,
}

thread_local!(static HEARD: RefCell<Heard> = Default::default());

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || child != 0 || hwnd.is_invalid() {
        return;
    }
    let id = hwnd.0 as Id;
    HEARD.with(|h| {
        // Never while it is being read, but a panic here would end the program
        let Ok(mut h) = h.try_borrow_mut() else { return };
        match event {
            EVENT_OBJECT_LOCATIONCHANGE if !h.known.contains(&id) => return,
            EVENT_SYSTEM_MOVESIZESTART => h.dragging = Some(id),
            EVENT_SYSTEM_MOVESIZEEND => (h.dragging, h.dropped) = (None, Some(id)),
            _ => {}
        }
        h.dirty = true;
    });
}

/// A window and what was asked of it
struct Seen {
    wanted: Place,
    asked: Option<Instant>,
    tries: u32,
    done: bool,
    /// It has a size of its own and does not leave it
    stubborn: bool,
    /// It was in full screen when it was asked
    full: bool,
}

struct Tiler {
    world: World,
    seen: HashMap<Id, Seen>,
    /// Cloaked by us, and the ones that were until a moment ago
    hidden: HashSet<Id>,
    back: HashMap<Id, Instant>,
    alone: HashSet<Id>,
    alpha: HashMap<Id, u8>,
    /// The ones that can be seen through because of us
    veiled: HashSet<Id>,
    /// The ones with a place that turned out to be `fixed`, and since when
    bare: HashMap<Id, Instant>,
    /// Where each one opened, with the edges that can't be seen: without them this is its size
    first: HashMap<Id, Rect>,
    /// The same of where we put it
    laid: HashMap<Id, Rect>,
    /// A game has the screen, and all the keys
    game: bool,
    /// The cube is over a monitor, and shows the change by itself
    turning: bool,
    views: Views,
    front: Id,
    /// When we gave the focus to the desktop, because the workspace is empty
    emptied: Option<Instant>,
    dragging: Option<Id>,
    keys: Vec<Key>,
    problem: Option<Said>,
    mode: String,
    paused: bool,
    due: Option<Instant>,
    saved: (String, Option<Instant>),
    out: Box<dyn Fn(Option<Wm>)>,
    names: Vec<(i32, i32)>,
    screens: fn() -> Vec<Screen>,
    list: fn(&dyn Fn(Id) -> bool) -> Vec<Id>,
    rule: fn(Id) -> Option<State>,
    file: Option<PathBuf>,
}

/// The monitor that shows another workspace now, and the side it comes from: 1 is the right. `step`: from one to the
/// next, that after the last one is the first. Two that change places do not turn
fn turned(was: &[usize], now: &[usize], step: Option<i32>) -> Option<(usize, f32)> {
    let mut all = was.iter().zip(now).enumerate().filter(|(_, (a, b))| a != b);
    let (screen, (a, b)) = all.next()?;
    let right = step.map_or(b > a, |by| by > 0);
    all.next().is_none().then_some((screen, if right { 1.0 } else { -1.0 }))
}

/// The monitors as they are now, without the bar and the dock
fn screens() -> Vec<Screen> {
    let gap = settings::now().gap as f64;
    let of = |s: &place::Screen| Screen { all: Rect::new(s.at.0, s.at.1, s.size.0 as i32, s.size.1 as i32), free: rect(s.free()), gap: (gap * s.scale).round() as i32 };
    place::screens().iter().map(of).collect()
}

fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Metal\windows.json"))
}

impl Tiler {
    fn new(world: World, out: Box<dyn Fn(Option<Wm>)>) -> Self {
        let names = world.screens.iter().map(|s| (s.all.x, s.all.y)).collect();
        // What was in other workspaces is still cloaked
        let hidden = world.ids().into_iter().filter(|id| !world.is_shown(*id)).collect();
        Tiler {
            world, hidden, out, names, seen: HashMap::new(), back: HashMap::new(), alone: HashSet::new(), alpha: HashMap::new(), veiled: HashSet::new(), bare: HashMap::new(), first: HashMap::new(), laid: HashMap::new(), game: false, turning: false, views: Views::default(),
            front: 0, emptied: None, dragging: None, keys: vec![], problem: None, mode: String::new(), paused: false, due: None, saved: Default::default(),
            screens, list: sys::windows, rule, file: file(),
        }
    }

    // ---- Keys ----

    fn bind(&mut self) {
        let mut busy = vec![];
        for (i, k) in self.keys.iter().enumerate() {
            unsafe {
                let _ = UnregisterHotKey(None, i as i32);
                let on = !crate::shot::always(k) && !self.game && if self.paused { k.what == Do::Pause } else { k.mode == self.mode };
                let mods = k.mods | if k.what.repeats() { 0 } else { MOD_NOREPEAT.0 };
                if on && RegisterHotKey(None, i as i32, HOT_KEY_MODIFIERS(mods), k.code).is_err() {
                    busy.push(Taken { mods: k.mods, code: k.code, at: i, repeats: k.what.repeats() });
                }
            }
        }
        let first = busy.first().map(|b| Said::About(Tr("{} ocupado", "{} taken"), self.keys[b.at].name.clone()));
        let busy = if taken::hold(busy) { None } else { first };
        if self.mode.is_empty() && !self.paused {
            self.problem = self.problem.take().filter(|p| matches!(p, Said::About(what, _) if *what == WRONG)).or(busy);
        }
    }

    fn read_keys(&mut self) {
        for i in 0..self.keys.len() {
            let _ = unsafe { UnregisterHotKey(None, i as i32) };
        }
        taken::hold(vec![]);
        let file = keys::now();
        self.keys = file.keys.clone();
        self.problem = file.wrong.map(|n| Said::About(WRONG, n.to_string()));
        // Without its keys there would be no way out of it
        if !self.keys.iter().any(|k| k.mode == self.mode) {
            self.mode.clear();
        }
        self.bind();
    }

    fn act(&mut self, what: Do) {
        match &what {
            Do::Pause => {
                self.paused = !self.paused;
                self.mode.clear();
                self.bind();
                return self.sync();
            }
            Do::Run(line) => return run(line),
            Do::Mic => return crate::privacy::toggle(),
            Do::Programs => return crate::charts::summon(),
            Do::Notices => return crate::notices::summon(),
            Do::Captions => return crate::captions::toggle(),
            Do::Mixer => return crate::lava::summon(),
            Do::Off => return settings::change(|s| s.tiles = false),
            Do::Shot | Do::Record(_) => return crate::shot::shoot(&what),
            Do::Reload => {
                self.read_keys();
                return self.sync();
            }
            // `wm.rs` tells nobody that it can't: at least the window comes to the front
            // It comes back by itself, as something that the user did
            Do::Toggle(State::Min) if !self.paused && self.world.focused.is_some_and(|id| id == sys::foreground() && crate::melt::away(id)) => return,
            // The same order comes again when the window can't be seen, to be done
            Do::Toggle(state @ (State::Max | State::Full)) if !self.paused && self.world.focused.is_some_and(|id| {
                let again = Do::Toggle(*state);
                id == sys::foreground() && !fixed(id) && crate::melt::grow(id, move || tell(again))
            }) => return,
            Do::Reach(id) if self.paused => return sys::focus(*id),
            _ if self.paused => return,
            _ => {}
        }
        // From how things are, not from how they were
        self.look();
        let (screen, old) = (self.world.here(), self.world.focused);
        let rigid = old.is_some_and(fixed);
        let was: Vec<usize> = (0..self.world.screens.len()).map(|s| self.world.on(s)).collect();
        let step = if let Do::Next(by) = &what { Some(*by) } else { None };
        let w = &mut self.world;
        match what {
            Do::Width(_) | Do::Height(_) | Do::Toggle(State::Tiled | State::Float | State::Max | State::Full) if rigid => {}
            Do::Focus(d) => w.look(d),
            Do::Move(d) => w.carry(d),
            Do::Monitor(d) => w.carry_space(d),
            Do::Width(by) => w.grow(false, by),
            Do::Height(by) => w.grow(true, by),
            Do::Space(n) => w.go(n),
            Do::Send(n) => if let Some(id) = w.focused {
                w.send(id, n);
                w.focus(id);
            },
            Do::Layout(l) => w.arrange(l),
            Do::Next(by) => w.go_next(by),
            Do::Last => w.go_back(),
            Do::Toggle(s) => w.toggle(s),
            Do::Cycle => w.cycle(),
            Do::Promote => w.promote(),
            Do::Reach(id) => if w.has(id) {
                if w.state(id) == Some(State::Min) { w.back(id) }
                w.focus(id);
            } else {
                sys::focus(id);
            },
            // The one in front may be another, that is left alone
            Do::Close => if let Some(id) = w.focused && id == sys::foreground() { sys::close(id) },
            Do::Redraw => {
                self.seen.clear();
                self.alpha.clear();
            }
            Do::Mode(name) => {
                self.mode = name;
                self.bind();
            }
            Do::Pause | Do::Reload | Do::Run(_) | Do::Off | Do::Mic | Do::Programs | Do::Notices | Do::Captions | Do::Mixer | Do::Shot | Do::Record(_) => {}
        }
        let now: Vec<usize> = (0..self.world.screens.len()).map(|s| self.world.on(s)).collect();
        let turns = turned(&was, &now, step).filter(|_| !self.game && !crate::switch::leaps()).map(|(s, side)| (self.names[s], side)).filter(|(at, side)| cube::cover(*at, *side));
        self.turning = turns.is_some();
        self.apply();
        self.turning = false;
        if self.world.focused != old || self.world.focused.is_some_and(|f| f != sys::foreground()) {
            self.to_front();
        }
        if self.world.here() != screen {
            let at = self.world.focused.and_then(|f| self.world.tile(f)).unwrap_or(self.world.screens[self.world.here()].free).middle();
            let _ = unsafe { SetCursorPos(at.0, at.1) };
        }
        self.tell();
        if let Some((at, _)) = turns {
            cube::uncover(at);
        }
    }

    /// Gives the focus to the window in use, or to the desktop
    fn to_front(&mut self) {
        unsafe {
            let to = self.world.focused.map_or_else(|| GetShellWindow(), win);
            // Only who had the last input may take the focus
            let input = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
            SendInput(&[input], size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(to);
        }
        self.front = sys::foreground();
        self.emptied = self.world.focused.is_none().then(Instant::now);
    }

    // ---- Looking ----

    fn sync(&mut self) {
        let game = sys::game(sys::foreground());
        if std::mem::replace(&mut self.game, game) != game {
            self.mode.clear();
            self.bind();
        }
        if !self.paused {
            self.look();
            self.apply();
        }
        self.tell();
    }

    /// Finds what the user and the programs did since the last time
    fn look(&mut self) {
        let new = (self.screens)();
        if new.len() == self.world.screens.len() {
            self.world.screens = new;
        }
        self.back.retain(|_, t| t.elapsed() < Duration::from_secs(1));
        let ids = (self.list)(&|h| self.hidden.contains(&h) || self.back.contains_key(&h));
        let was = self.world.focused;
        for id in self.world.ids() {
            if !ids.contains(&id) {
                self.world.close(id);
                self.forget(id);
            }
        }
        self.alone.retain(|id| ids.contains(id));
        let mut born = vec![];
        for &id in &ids {
            if !self.world.has(id) && !self.alone.contains(&id) {
                match (self.rule)(id) {
                    Some(state) => {
                        self.adopt(id, state, None);
                        // A game opens like this, and has to stay so
                        if self.is_full(id) && !iconic(id) {
                            self.world.set(id, State::Full);
                        }
                        born.push(id);
                    }
                    None => { self.alone.insert(id); }
                }
            }
        }

        let (dragging, dropped) = HEARD.with(|h| {
            let mut h = h.borrow_mut();
            (h.dirty, h.known) = (false, self.world.ids().into_iter().collect());
            (h.dragging.filter(|d| unsafe { IsWindow(win(*d)) }.as_bool()), h.dropped.take())
        });
        self.dragging = dragging;
        if let Some(id) = dropped {
            self.dropped(id);
        }
        for id in self.world.ids() {
            let min = self.world.state(id) == Some(State::Min);
            if Some(id) != dragging && (min || self.world.is_shown(id)) && self.seen.get(&id).is_some_and(|s| s.done || (s.asked.is_some() && !s.full && self.is_full(id))) {
                self.read(id);
            }
        }

        // The client of League of Legends opens like any other window, and only then takes its edges off
        for id in self.world.ids() {
            let placed = matches!(self.world.state(id), Some(State::Tiled | State::Max)) && self.world.is_shown(id);
            if !placed || !fixed(id) || iconic(id) || self.is_full(id) {
                self.bare.remove(&id);
            } else if self.bare.entry(id).or_insert_with(Instant::now).elapsed() >= BARE {
                self.bare.remove(&id);
                // If it is not where we put it, it has chosen a size since then
                let ours = zoomed(id) || self.laid.get(&id).is_none_or(|l| near(&outer(id), l));
                let size = if ours { self.first.get(&id).copied() } else { Some(outer(id)) };
                self.world.loosen(id, size);
            }
        }

        let front = sys::foreground();
        let changed = front != self.front;
        // The desktop is more than one window, and they pass the focus to each other. Only a click
        // on it means the monitor under the mouse: not when it was us
        let clicked = changed && is_desktop(front) && !is_desktop(self.front) && self.emptied.is_none_or(|t| t.elapsed() > Duration::from_millis(500));
        self.front = front;
        // The window in use closed or was minimized. Windows gives the focus to any other, even to
        // one that can't be seen
        let lost = was.is_some() && self.world.focused != was;
        if self.game && self.world.has(front) {
            // What opens behind a game stays behind it
            self.world.focus(front);
        } else if lost && !born.contains(&front) {
            let ours = front != 0 && pid(front) == std::process::id() && !self.world.has(front);
            if (self.world.has(front) || is_desktop(front)) && Some(front) != self.world.focused && !ours {
                self.to_front();
            }
        } else if changed && self.world.has(front) {
            self.world.focus(front);
        } else if clicked && front != 0 && let Some(s) = self.world.screen_at(cursor()) {
            self.world.enter(s);
        }
    }

    /// A new window, in the workspace in use or in another
    fn adopt(&mut self, id: Id, state: State, space: Option<usize>) {
        if !iconic(id) && !zoomed(id) {
            self.first.insert(id, outer(id));
        }
        let mut r = inner(id);
        let screen = space.and_then(|_| self.world.screen_at(r.middle())).unwrap_or(self.world.here());
        let free = self.world.screens[screen].free;
        if state == State::Float && (r.y < free.y || iconic(id)) {
            // Under the bar there is no way to drag it
            r = r.centered(&free);
        }
        self.world.open(id, state, r, space);
    }

    fn forget(&mut self, id: Id) {
        self.seen.remove(&id);
        self.hidden.remove(&id);
        self.alpha.remove(&id);
        self.veiled.remove(&id);
        self.bare.remove(&id);
        self.first.remove(&id);
        self.laid.remove(&id);
    }

    fn is_full(&self, id: Id) -> bool {
        let r = outer(id);
        // A game may have changed the size of the screen
        self.world.screens.iter().any(|s| r.covers(&s.all)) || sys::full_screen(id).is_some()
    }

    /// One that was in its place may have been changed by the user, or by its program
    fn read(&mut self, id: Id) {
        let Some(old) = self.world.state(id) else { return };
        let now = if iconic(id) { Some(State::Min) } else if self.is_full(id) { Some(State::Full) } else if zoomed(id) { Some(State::Max) } else { None };
        match now {
            Some(s) => self.world.set(id, s),
            None if matches!(old, State::Min | State::Max | State::Full) => self.world.back(id),
            None if old == State::Float => self.world.put(id, inner(id)),
            None => {}
        }
    }

    /// The user let a window go, after moving it or changing its size
    fn dropped(&mut self, id: Id) {
        let Some(state) = self.world.state(id) else { return };
        let (new, at) = (inner(id), cursor());
        if let Some(s) = self.seen.get_mut(&id) {
            // It is not in its place, and has to go back even if it did not want to before
            (s.done, s.asked, s.tries, s.stubborn) = (false, None, 0, false);
        }
        match state {
            // A double click on the title, or let go at the top of the screen
            State::Tiled | State::Float if zoomed(id) => self.world.set(id, State::Max),
            State::Float => {
                if let Some(to) = self.world.screen_at(at).map(|s| self.world.on(s)) && self.world.space(id) != Some(to) {
                    self.world.send(id, to);
                    self.world.focus(id);
                }
                self.world.put(id, new);
            }
            State::Max if !zoomed(id) => {
                self.world.back(id);
                self.world.drop_at(id, at);
            }
            State::Tiled => match self.world.tile(id) {
                Some(old) if (old.w - new.w).abs() > 2 || (old.h - new.h).abs() > 2 => self.world.resized(id, new),
                _ => self.world.drop_at(id, at),
            },
            _ => {}
        }
    }

    // ---- Doing ----

    fn matches(&self, id: Id, place: &Place) -> bool {
        match place {
            Place::Min => iconic(id),
            Place::Away => cloaked(id),
            _ if iconic(id) || cloaked(id) => false,
            Place::Tile(r) | Place::Float(r) => !zoomed(id) && near(&inner(id), r),
            Place::Max(r) => zoomed(id) && self.world.screen_at(inner(id).middle()) == self.world.screen_at(r.middle()),
            Place::Full(r) => outer(id).covers(r) || sys::full_screen(id).is_some(),
        }
    }

    /// Puts everything that is not in its place there
    fn apply(&mut self) {
        let now = Instant::now();
        let mut places: Vec<(Id, Place)> = self.world.places().into_iter().collect();
        // What comes appears before what goes, or the desktop would blink between them
        places.sort_by_key(|(id, p)| (*p == Place::Away, *id));
        self.save(&places);
        self.slide(&places, now);
        self.due = None;
        let later = |due: &mut Option<Instant>, at: Instant| *due = Some(due.map_or(at, |d| d.min(at)));
        for (id, place) in places {
            if self.dragging == Some(id) || self.bare.contains_key(&id) {
                continue;
            }
            let fresh = Seen { wanted: place, asked: None, tries: 0, done: false, stubborn: false, full: false };
            let mut s = self.seen.remove(&id).filter(|s| s.wanted == place).unwrap_or(fresh);
            let waiting = s.asked.is_some_and(|t| now - t < GRACE);
            if self.matches(id, &place) {
                (s.done, s.stubborn) = (true, false);
                self.laid.insert(id, outer(id));
            } else if s.stubborn {
            } else if waiting {
                later(&mut self.due, s.asked.unwrap() + GRACE);
            } else {
                if s.done && s.asked.is_none_or(|t| now - t > CALM) {
                    s.tries = 0;
                }
                if s.tries >= TRIES {
                    (s.done, s.stubborn) = (true, true);
                } else {
                    (s.done, s.asked, s.tries, s.full) = (false, Some(now), s.tries + 1, self.is_full(id));
                    self.put(id, &place);
                    later(&mut self.due, now + GRACE);
                }
            }
            self.seen.insert(id, s);
        }
        self.dim();
        if self.saved.1.is_some() {
            later(&mut self.due, now + Duration::from_secs(1));
        }
        if !self.bare.is_empty() {
            later(&mut self.due, now + BARE);
        }
    }

    /// The ones that are about to change places go there gliding (`slide.rs`)
    fn slide(&self, places: &[(Id, Place)], now: Instant) {
        if self.turning || self.game || self.dragging.is_some() || !slide::wanted() {
            return;
        }
        for (n, s) in self.world.screens.iter().enumerate() {
            let on = |r: &Rect| self.world.screen_at(r.middle()) == Some(n);
            // One that covers the others has nothing gliding behind it
            if places.iter().any(|(_, p)| matches!(p, Place::Max(r) | Place::Full(r) if on(r))) {
                continue;
            }
            let (mut moves, mut gone) = (vec![], HashSet::new());
            for (id, place) in places {
                let r = match place {
                    Place::Tile(r) | Place::Float(r) if on(r) => *r,
                    _ => { gone.insert(*id); continue }
                };
                // Only the first time that it is asked. One that does not obey would glide again and again
                let first = self.seen.get(id).filter(|s| s.wanted == *place).is_none_or(|s| s.tries == 0 || (s.done && s.asked.is_none_or(|t| now - t > CALM)));
                if !first || self.bare.contains_key(id) || crate::melt::holds(*id) || self.matches(*id, place) {
                    continue;
                }
                let is = inner(*id);
                let comes = iconic(*id) || cloaked(*id) || !on(&is);
                if comes || zoomed(*id) || slide::far(&is, &r) {
                    moves.push(slide::Move { id: *id, to: r, comes });
                }
            }
            if moves.iter().any(|m| !m.comes) {
                slide::go(s.free, moves, gone);
            }
        }
    }

    fn put(&mut self, id: Id, place: &Place) {
        let h = win(id);
        unsafe {
            // Waiting for it would stop all the others
            if IsHungAppWindow(h).as_bool() {
                return;
            }
            match place {
                Place::Away => {
                    if self.views.cloak(id, true) {
                        self.hidden.insert(id);
                    }
                    return;
                }
                Place::Min => { let _ = ShowWindow(h, SW_MINIMIZE); }
                Place::Tile(r) | Place::Float(r) | Place::Full(r) => self.set(id, r),
                Place::Max(r) => {
                    if !zoomed(id) || self.world.screen_at(inner(id).middle()) != self.world.screen_at(r.middle()) {
                        if !iconic(id) || self.world.screen_at(outer(id).middle()).is_some() {
                            self.set(id, r);
                        }
                        let _ = ShowWindow(h, SW_SHOWMAXIMIZED);
                    }
                }
            }
        }
        if self.hidden.contains(&id) || cloaked(id) {
            self.views.cloak(id, false);
            self.hidden.remove(&id);
            self.back.insert(id, Instant::now());
        }
    }

    /// Neither maximized nor minimized, with what can be seen of it exactly here
    fn set(&self, id: Id, r: &Rect) {
        let h = win(id);
        unsafe {
            if iconic(id) || zoomed(id) {
                // It goes straight to its place, and not first to where it was long ago
                let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(h, &mut p);
                // This counts from the corner of what the bar leaves free
                let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
                let (x, y) = (r.x - (m.rcWork.left - m.rcMonitor.left), r.y - (m.rcWork.top - m.rcMonitor.top));
                p.rcNormalPosition = RECT { left: x, top: y, right: x + r.w, bottom: y + r.h };
                (p.flags, p.showCmd) = (WINDOWPLACEMENT_FLAGS(0), SW_SHOWNOACTIVATE.0 as u32);
                let _ = SetWindowPlacement(h, &p);
            }
            let (out, seen) = (outer(id), inner(id));
            let edge = |n: i32| if (0..=24).contains(&n) { n } else { 0 };
            let (left, top) = (edge(seen.x - out.x), edge(seen.y - out.y));
            let (right, bottom) = (edge(out.right() - seen.right()), edge(out.bottom() - seen.bottom()));
            let how = SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOCOPYBITS | SWP_NOSENDCHANGING | SWP_ASYNCWINDOWPOS;
            let _ = SetWindowPos(h, None, r.x - left, r.y - top, r.w + left + right, r.h + top + bottom, how);
        }
    }

    fn dim(&mut self) {
        let low = (settings::now().dim.min(100) * 255 / 100) as u8;
        for id in self.world.ids() {
            if self.world.is_shown(id) {
                // It has its own reasons not to be seen, and tells when it is over
                if crate::melt::holds(id) {
                    self.alpha.remove(&id);
                    continue;
                }
                let tiled = self.world.state(id) == Some(State::Tiled);
                // Behind the others there would be another window, and not the desktop, to be seen
                let alpha = if !tiled || Some(id) == self.world.focused { 255 } else { low };
                // Not even at 100%: with this Windows has to draw a game twice
                if !tiled && self.veiled.remove(&id) {
                    unveil(id);
                    self.alpha.insert(id, 255);
                }
                if self.alpha.get(&id).copied() != Some(alpha) {
                    if set_alpha(id, alpha) {
                        self.veiled.insert(id);
                    }
                    self.alpha.insert(id, alpha);
                }
            }
        }
    }

    // ---- Telling ----

    /// Before hiding anything, so that the guard always knows
    fn save(&mut self, places: &[(Id, Place)]) {
        let Some(file) = &self.file else { return };
        let pids: Vec<_> = self.world.ids().iter().map(|id| (*id, pid(*id))).collect::<std::collections::BTreeMap<_, _>>().into_iter().collect();
        let text = json!({ "world": self.world.save(), "pids": pids }).to_string();
        let hides = places.iter().any(|(id, p)| *p == Place::Away && !self.hidden.contains(id));
        if text == self.saved.0 {
            self.saved.1 = None;
        } else if hides || self.saved.1.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
            let _ = std::fs::create_dir_all(file.parent().unwrap());
            if std::fs::write(file, &text).is_ok() {
                self.saved = (text, Some(Instant::now()));
            }
        }
    }

    fn tell(&self) {
        let name = |s: usize| (s + 1).to_string();
        let current = self.world.current();
        let workspaces = self.world.overview().into_iter().enumerate()
            .map(|(i, (used, shown, screen))| Workspace { name: name(i), focused: i == current, shown, used, monitor: self.names[screen] }).collect();
        let mut windows: Vec<_> = self.world.ids().into_iter().map(|id| (id, id.to_string(), name(self.world.space(id).unwrap_or_default()))).collect();
        windows.sort();
        let mode = if self.mode.is_empty() { self.problem.as_ref().map(Said::now).unwrap_or_default() } else { self.mode.clone() };
        (self.out)(Some(Wm { workspaces, mode, paused: self.paused, windows }));
    }

    /// Until `stop`
    fn run(&mut self, own: bool) {
        let skip = if own { 0 } else { WINEVENT_SKIPOWNPROCESS };
        let hooks: Vec<_> = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ].map(|(a, b)| unsafe { SetWinEventHook(a, b, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | skip) }).into();
        self.sync();
        let mut last = Instant::now();
        'all: loop {
            let dirty = HEARD.with(|h| h.borrow().dirty);
            let due = if dirty { Some(last + REST) } else { self.due };
            let wait = due.map_or(INFINITE, |d| d.saturating_duration_since(Instant::now()).as_millis() as u32);
            unsafe {
                if wait > 0 {
                    MsgWaitForMultipleObjects(None, false, wait, QS_ALLINPUT);
                }
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    match m.message {
                        WM_HOTKEY => if let Some(what) = self.keys.get(m.wParam.0).map(|k| k.what.clone()) { self.act(what) },
                        LOOK if m.hwnd.is_invalid() => {
                            for what in std::mem::take(&mut *ORDERS.lock().unwrap()) {
                                self.act(what);
                            }
                            HEARD.with(|h| h.borrow_mut().dirty = true);
                        }
                        STOP if m.hwnd.is_invalid() => break 'all,
                        _ => { DispatchMessageW(&m); }
                    }
                }
            }
            let now = Instant::now();
            let dirty = HEARD.with(|h| h.borrow().dirty);
            if (dirty && now >= last + REST) || self.due.is_some_and(|d| now >= d) {
                self.due = None;
                self.sync();
                last = Instant::now();
            }
        }
        taken::hold(vec![]);
        for h in hooks {
            let _ = unsafe { UnhookWinEvent(h) };
        }
        for i in 0..self.keys.len() {
            let _ = unsafe { UnregisterHotKey(None, i as i32) };
        }
        give_back(&self.world.ids());
        if let Some(f) = &self.file {
            let _ = std::fs::remove_file(f);
        }
    }
}

#[cfg(debug_assertions)]
#[path = "trial.rs"]
pub mod trial;

const INFINITE: u32 = u32::MAX;

/// Shows them all, without transparency
fn give_back(ids: &[Id]) {
    let mut views = Views::default();
    for &id in ids {
        if cloaked(id) {
            views.cloak(id, false);
        }
        set_alpha(id, 255);
    }
}

fn start_com() {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
}

/// The windows in the file that are still the same ones
fn left(v: &Value) -> Vec<Id> {
    let pair = |p: &Value| Some((p[0].as_i64()? as Id, p[1].as_u64()? as u32));
    v["pids"].as_array().into_iter().flatten().filter_map(pair).filter(|(id, p)| pid(*id) == *p && *p != 0).map(|(id, _)| id).collect()
}

fn read_file() -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(file()?).ok()?).ok()
}

/// Metal ended without giving the windows back
pub fn rescue() {
    if let Some(v) = read_file() {
        start_com();
        give_back(&left(&v));
    }
}

/// The windows of the Metal in use, and the name of the workspace of each one
#[cfg(debug_assertions)]
pub fn saved() -> Vec<(Id, String)> {
    let all = read_file().and_then(|v| v["world"]["wins"].as_array().cloned()).unwrap_or_default();
    all.iter().filter_map(|w| Some((w[0].as_i64()? as Id, (w[1].as_u64()? + 1).to_string()))).collect()
}

/// As it was when Metal ended, if the windows are still there
fn again(screens: Vec<Screen>) -> Option<World> {
    let v = read_file()?;
    let mut w = World::load(&v["world"], screens)?;
    let same = left(&v);
    for id in w.ids() {
        if !same.contains(&id) {
            w.close(id);
        }
    }
    (!w.ids().is_empty()).then_some(w)
}

pub fn start(out: impl Fn(Option<Wm>) + Send + 'static) {
    if on() || screens().is_empty() {
        return;
    }
    let ready = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    let tell = ready.clone();
    std::thread::spawn(move || {
        start_com();
        let mut m = MSG::default();
        // The first question makes its queue
        let _ = unsafe { PeekMessageW(&mut m, None, WM_USER, WM_USER, PM_NOREMOVE) };
        THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::Release);
        *tell.0.lock().unwrap() = true;
        tell.1.notify_all();
        let old = again(screens());
        let is_new = old.is_none();
        let mut t = Tiler::new(old.unwrap_or_else(|| World::new(screens())), Box::new(out));
        if is_new {
            t.take_over();
        }
        t.read_keys();
        t.run(false);
        THREAD.store(0, Ordering::Release);
        (t.out)(None);
    });
    let _unused = ready.1.wait_while(ready.0.lock().unwrap(), |r| !*r);
}

impl Tiler {
    /// All that is open, in the order it is on the screen: the line starts at the left
    fn take_over(&mut self) {
        let mut all: Vec<(Rect, Id)> = (self.list)(&|_| false).into_iter().map(|id| (inner(id), id)).collect();
        all.sort_by_key(|(r, _)| (r.x, r.y));
        for (r, id) in all {
            let Some(state) = (self.rule)(id) else {
                self.alone.insert(id);
                continue;
            };
            let state = if iconic(id) { State::Min } else if self.is_full(id) { State::Full } else if zoomed(id) { State::Max } else { state };
            let space = self.world.on(self.world.screen_at(r.middle()).unwrap_or(0));
            self.adopt(id, state, Some(space));
            self.world.touch(id);
        }
        self.world.focus(sys::foreground());
    }
}

pub fn stop() {
    post(STOP);
    for _ in 0..100 {
        if !on() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_monitor_turns_to_the_side_of_the_workspace() {
        assert_eq!(turned(&[0, 1], &[0, 1], None), None);
        assert_eq!(turned(&[0, 1], &[4, 1], None), Some((0, 1.0)));
        assert_eq!(turned(&[0, 4], &[0, 2], None), Some((1, -1.0)));
        assert_eq!(turned(&[8, 1], &[0, 1], Some(1)), Some((0, 1.0)), "after the last one comes the first");
        assert_eq!(turned(&[0, 1], &[1, 0], None), None);
    }

    #[test]
    fn finds_the_folders() {
        let root = std::env::var("SystemRoot").unwrap();
        assert_eq!(expand(r"%SystemRoot%\a b.exe"), format!(r"{root}\a b.exe"));
        assert_eq!((expand("50%"), expand("%nothing here%x"), expand("")), ("50%".into(), "%nothing here%x".into(), "".into()));
    }
}
