//! Alt+Tab. This half hears the keyboard, knows which windows there are, what was typed and where each one goes;
//! `flight.rs` shows it, with live pictures and a drop of metal that runs to the picked one.
//!
//! Windows has Alt+Tab for itself and gives it to nobody, so the keys are caught before they get there. While it is
//! open every key is ours: a letter searches, and does not do what `keys.txt` says of Alt and that letter. The window
//! in use keeps the focus until another one is chosen, so nothing blinks and Esc has nothing to undo.
//!
//! Where a program that runs as administrator has the keyboard, and in a game, Metal hears nothing: there it is still
//! the one of Windows.
use crate::hub::{Hub, Snap};
use crate::keys::{self, Do};
use crate::lang::Tr;
use crate::place::{self, Screen};
use crate::search::fold;
use crate::{flight, settings, sys, tiler};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

type Id = isize;

/// As they are called in `/config`, and in `metal.json`
pub const STYLES: [Tr; 3] = [Tr("Voo", "Flight"), Tr("Fita", "Strip"), Tr("Do Windows", "From Windows")];
pub const STYLE_NAMES: [&str; 3] = ["flight", "strip", "windows"];
pub const STRIP: usize = 1;
const NONE: usize = 2;

/// Who lets Alt go before this only wants the last window, and sees nothing
const TAP: Duration = Duration::from_millis(110);

// ---- The keyboard ----

#[derive(Clone, Copy, Debug)]
pub enum Event {
    Tab { back: bool },
    Key { code: u32, scan: u32, shift: bool },
    /// Alt went up
    Release,
    /// The mouse, in pixels of the screen. Only a click counts: it is often moving while Alt+Tab is used
    Click(i32, i32),
}

static TELL: OnceLock<Mutex<Sender<Event>>> = OnceLock::new();
/// From the first Tab until a window is chosen
static OPEN: AtomicBool = AtomicBool::new(false);
static GAME: AtomicBool = AtomicBool::new(false);
/// The keys that went down here: nobody else hears them go up
static HELD: Mutex<Vec<u32>> = Mutex::new(vec![]);

pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

/// While a game is in front the keys are the game's
pub fn game(on: bool) {
    GAME.store(on, Ordering::Release);
}

pub fn in_game() -> bool {
    GAME.load(Ordering::Acquire)
}

pub fn tell(e: Event) {
    if let Some(tell) = TELL.get() {
        let _ = tell.lock().unwrap_or_else(|e| e.into_inner()).send(e);
    }
}

fn is_alt(code: u32) -> bool {
    [VK_MENU, VK_LMENU, VK_RMENU].iter().any(|k| k.0 as u32 == code)
}

fn is_mod(code: u32) -> bool {
    is_alt(code) || [VK_SHIFT, VK_LSHIFT, VK_RSHIFT, VK_CONTROL, VK_LCONTROL, VK_RCONTROL, VK_CAPITAL, VK_LWIN, VK_RWIN].iter().any(|k| k.0 as u32 == code)
}

unsafe extern "system" fn heard(code: i32, what: WPARAM, about: LPARAM) -> LRESULT {
    let pass = || unsafe { CallNextHookEx(None, code, what, about) };
    if code != HC_ACTION as i32 {
        return pass();
    }
    let k = unsafe { &*(about.0 as *const KBDLLHOOKSTRUCT) };
    let press = matches!(what.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    if !press {
        if is_alt(k.vkCode) && OPEN.swap(false, Ordering::AcqRel) {
            tell(Event::Release);
        }
        let ours = held.iter().position(|h| *h == k.vkCode).map(|i| held.swap_remove(i)).is_some();
        return if ours { LRESULT(1) } else { pass() };
    }
    let mods = keys::mods();
    let shift = mods & MOD_SHIFT.0 != 0;
    let tab = k.vkCode == VK_TAB.0 as u32 && k.flags.contains(LLKHF_ALTDOWN) && mods & (MOD_CONTROL.0 | MOD_WIN.0) == 0;
    let open = is_open();
    if !open && !tab && held.contains(&k.vkCode) {
        return LRESULT(1); // Esc still down: with Alt it would be another way to change windows
    }
    // 0xe8 is what Metal itself presses
    if !(tab && !GAME.load(Ordering::Acquire) || open && !is_mod(k.vkCode) && k.vkCode != 0xe8) {
        return pass();
    }
    crate::cast::hear(what, about);
    if !held.contains(&k.vkCode) {
        held.push(k.vkCode);
    }
    drop(held);
    if tab {
        if !OPEN.swap(true, Ordering::AcqRel) {
            // The program in front has only seen Alt, and would open its menu
            keys::not_alone();
        }
        tell(Event::Tab { back: shift });
    } else {
        tell(Event::Key { code: k.vkCode, scan: k.scanCode, shift });
    }
    LRESULT(1)
}

/// Hears the keyboard only while the settings want it
pub fn follow() {
    static LISTENER: Mutex<u32> = Mutex::new(0);
    if TELL.get().is_none() {
        return; // This Metal only draws pictures
    }
    let mut thread = LISTENER.lock().unwrap_or_else(|e| e.into_inner());
    let on = settings::now().switch != NONE;
    if on == (*thread != 0) {
        return;
    }
    if !on {
        let _ = unsafe { PostThreadMessageW(*thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        *thread = 0;
        return;
    }
    let (send, ready) = channel();
    std::thread::spawn(move || unsafe {
        // The keyboard of the whole computer waits for it
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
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
}

// ---- What there is to choose from ----

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub id: Id,
    pub title: String,
    pub app: String,
    pub icon: String,
    /// The workspace it is in. Empty: Metal does not take care of the windows
    pub space: String,
    /// How much wider than tall it is
    pub aspect: f32,
}

/// All that `flight.rs` has to know. Everything is in pixels of the monitor
#[derive(Clone, Debug)]
pub struct Model {
    pub screen: Screen,
    pub strip: bool,
    pub cards: Arc<Vec<Card>>,
    /// The ones that were found, and where each picture goes
    pub shown: Vec<(usize, [f32; 4])>,
    /// In `shown`
    pub picked: usize,
    pub query: String,
    /// Behind the pictures of the strip. In the flight it is the whole monitor
    pub panel: [f32; 4],
}

impl Model {
    pub fn chosen(&self) -> Option<Id> {
        self.shown.get(self.picked).map(|s| self.cards[s.0].id)
    }

    fn at(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = ((x - self.screen.at.0) as f32, (y - self.screen.at.1) as f32);
        self.shown.iter().position(|(_, r)| x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3])
    }
}

/// The last one used first, and the one in front before all of them. The hub may not know of that one yet
fn cards(snap: &Snap, front: Id) -> Vec<Card> {
    let mut ids = snap.by_use(&snap.windows.iter().map(|w| w.handle).collect::<Vec<_>>());
    if let Some(i) = ids.iter().position(|id| *id == front) {
        ids[..=i].rotate_right(1);
    }
    ids.into_iter().filter_map(|id| {
        let w = snap.windows.iter().find(|w| w.handle == id)?;
        let app = snap.dock.iter().find(|a| a.windows.contains(&id));
        let space = snap.wm.as_ref().and_then(|wm| wm.windows.iter().find(|w| w.0 == id)).map(|w| w.2.clone());
        Some(Card { id, title: w.title.clone(), app: app.map_or_else(String::new, |a| a.name.clone()), icon: app.map_or_else(|| format!("file:{}", w.exe), |a| a.icon.clone()), space: space.unwrap_or_default(), aspect: 1.6 })
    }).collect()
}

/// The ones that have all the words, in their program, title or workspace. First the ones where a word begins with it
fn find(cards: &[Card], query: &str) -> Vec<usize> {
    let query = fold(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut found: Vec<(bool, usize)> = cards.iter().enumerate().filter_map(|(i, c)| {
        let text = fold(&format!("{} {} {}", c.app, c.title, c.space));
        let starts = |w: &&str| text.split(|c: char| !c.is_alphanumeric()).any(|t| t.starts_with(*w));
        words.iter().all(|w| text.contains(w)).then(|| (!words.iter().all(starts), i))
    }).collect();
    found.sort();
    found.into_iter().map(|f| f.1).collect()
}

// ---- Where they go ----

/// Around a picture, and under it for its name, in points
const GAP: f32 = 30.0;
const NAME: f32 = 34.0;
/// Of the strip
const INSIDE: f32 = 26.0;
const FOOT: f32 = 62.0;
const GROWN: f32 = 1.32;

fn sane(aspect: f32) -> f32 {
    if aspect.is_finite() { aspect.clamp(0.55, 2.6) } else { 1.6 }
}

/// Rows of pictures of one height, in as many rows as make them the biggest
fn grid(aspects: &[f32], [x, y, w, h]: [f32; 4], k: f32) -> Vec<[f32; 4]> {
    let (n, gap, name) = (aspects.len(), GAP * k, NAME * k);
    let per = |rows: usize| n.div_ceil(rows);
    let wide = |row: &[f32]| row.iter().map(|a| sane(*a)).sum::<f32>();
    let high = |rows: usize| {
        let room = (h - gap * (rows - 1) as f32) / rows as f32 - name;
        aspects.chunks(per(rows)).map(|r| (w - gap * (r.len() - 1) as f32) / wide(r)).fold(room.min(h * 0.46), f32::min)
    };
    let Some(rows) = (1..=n).max_by(|a, b| high(*a).total_cmp(&high(*b)).then(b.cmp(a))) else { return vec![] };
    let tall = high(rows).max(1.0);
    let count = aspects.chunks(per(rows)).len() as f32;
    let mut top = y + (h - count * (tall + name) - (count - 1.0) * gap) / 2.0;
    let mut out = vec![];
    for row in aspects.chunks(per(rows)) {
        let mut left = x + (w - wide(row) * tall - gap * (row.len() - 1) as f32) / 2.0;
        for a in row {
            out.push([left, top, sane(*a) * tall, tall]);
            left += sane(*a) * tall + gap;
        }
        top += tall + name + gap;
    }
    out
}

/// One row, where the picked one is bigger. When they do not fit it slides under the picked one
fn strip(aspects: &[f32], picked: usize, (w, h): (f32, f32), k: f32) -> ([f32; 4], Vec<[f32; 4]>) {
    let (tall, gap, inside) = (h * 0.15, GAP * k * 0.6, INSIDE * k);
    let wide = |i: usize| sane(aspects[i]).min(1.9) * tall;
    let most = (0..aspects.len()).map(wide).fold(0.0, f32::max);
    // The same whichever is picked, or it would breathe with each Tab
    let all = (0..aspects.len()).map(wide).sum::<f32>() + most * (GROWN - 1.0) + gap * aspects.len().saturating_sub(1) as f32;
    let room = all.clamp(260.0 * k, w * 0.9 - 2.0 * inside);
    let deep = tall * GROWN + 2.0 * inside + FOOT * k;
    let panel = [(w - room) / 2.0 - inside, (h - deep) / 2.0, room + 2.0 * inside, deep];
    let now = |i: usize| wide(i) * if i == picked { GROWN } else { 1.0 };
    let sum = (0..aspects.len()).map(now).sum::<f32>() + gap * aspects.len().saturating_sub(1) as f32;
    let before = (0..picked.min(aspects.len())).map(|i| now(i) + gap).sum::<f32>();
    let mut left = if sum <= room { (w - sum) / 2.0 } else {
        let middle = w / 2.0 - before - now(picked) / 2.0;
        middle.clamp(panel[0] + inside + room - sum, panel[0] + inside)
    };
    let mut out = vec![];
    for i in 0..aspects.len() {
        let high = tall * if i == picked { GROWN } else { 1.0 };
        out.push([left, panel[1] + inside + (tall * GROWN - high) / 2.0, now(i), high]);
        left += now(i) + gap;
    }
    (panel, out)
}

/// What is going on since the first Tab
struct Session {
    model: Model,
    /// Nothing is seen before this
    due: Instant,
    seen: bool,
}

impl Session {
    fn arrange(&mut self) {
        let m = &mut self.model;
        let found = find(&m.cards, &m.query);
        m.picked = m.picked.min(found.len().saturating_sub(1));
        let aspects: Vec<f32> = found.iter().map(|i| m.cards[*i].aspect).collect();
        let (w, h, k) = (m.screen.size.0 as f32, m.screen.size.1 as f32, m.screen.scale as f32);
        let places = if m.strip {
            let (panel, places) = strip(&aspects, m.picked, (w, h), k);
            m.panel = panel;
            places
        } else {
            m.panel = [0.0, 0.0, w, h];
            grid(&aspects, [w * 0.06, h * 0.1, w * 0.88, h * 0.82], k)
        };
        m.shown = found.into_iter().zip(places).collect();
    }

    fn step(&mut self, by: isize) {
        let n = self.model.shown.len() as isize;
        if n > 0 {
            self.model.picked = (self.model.picked as isize + by).rem_euclid(n) as usize;
            self.arrange();
        }
    }

    /// The one in the row above or below that is the nearest
    fn climb(&mut self, down: bool) {
        let Some((_, now)) = self.model.shown.get(self.model.picked).copied() else { return };
        let middle = |r: &[f32; 4]| r[0] + r[2] / 2.0;
        let away = |r: &[f32; 4]| if down { r[1] - now[1] } else { now[1] - r[1] };
        let next = self.model.shown.iter().enumerate().filter(|(_, (_, r))| away(r) > 1.0)
            .min_by(|(_, a), (_, b)| (away(&a.1).round(), (middle(&a.1) - middle(&now)).abs()).partial_cmp(&(away(&b.1).round(), (middle(&b.1) - middle(&now)).abs())).unwrap());
        if let Some((i, _)) = next {
            self.model.picked = i;
            self.arrange();
        }
    }

    fn write(&mut self, change: impl FnOnce(&mut String)) {
        change(&mut self.model.query);
        // Without words it is as it began: the window before this one
        self.model.picked = self.model.query.trim().is_empty() as usize;
        self.arrange();
    }
}

fn begin(hub: &Hub, back: bool) -> Option<Session> {
    let snap = hub.snap();
    let front = sys::foreground();
    let mut all = cards(&snap, front);
    all.retain(|c| unsafe { IsWindow(HWND(c.id as _)) }.as_bool());
    for c in &mut all {
        c.aspect = flight::aspect(c.id);
    }
    let screen = flight::screen_of(front).or(place::screens().first().copied())?;
    // On the desktop none of them is in use, and the first one is the one to go to
    let first = all.first().is_some_and(|c| c.id == front) as usize;
    let picked = if back { all.len().saturating_sub(1) } else { first };
    let model = Model { screen, strip: settings::now().switch == STRIP, cards: Arc::new(all), shown: vec![], picked, query: String::new(), panel: [0.0; 4] };
    let mut s = Session { model, due: Instant::now() + TAP, seen: false };
    s.arrange();
    (!s.model.shown.is_empty()).then_some(s)
}

// ---- Going there ----

/// When the last one was chosen, in milliseconds since 1970
static LEAPT: AtomicU64 = AtomicU64::new(0);

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The windows fly to their places: the monitor does not turn too (`cube.rs`)
pub fn leaps() -> bool {
    now().saturating_sub(LEAPT.load(Ordering::Acquire)) < 400
}

fn go(id: Id) {
    LEAPT.store(now(), Ordering::Release);
    // Only who had the last input may give the focus
    unsafe { SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], size_of::<INPUT>() as i32) };
    if tiler::on() { tiler::tell(Do::Reach(id)) } else { sys::focus(id) }
}

fn alt() -> bool {
    keys::mods() & MOD_ALT.0 != 0
}

fn think(hub: Arc<Hub>, events: Receiver<Event>) {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let mut now: Option<Session> = None;
    loop {
        let event = match &now {
            None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(s) if !s.seen => events.recv_timeout(s.due.saturating_duration_since(Instant::now())),
            // The screen may be locked with Alt down, and then nobody tells that it went up
            Some(_) => events.recv_timeout(Duration::from_millis(250)),
        };
        let event = match event {
            Ok(e) => Some(e),
            Err(RecvTimeoutError::Timeout) => None,
            Err(_) => return,
        };
        let mut chosen = false;
        let mut leave = false;
        match (event, &mut now) {
            (Some(Event::Tab { back }), None) => now = begin(&hub, back),
            (Some(Event::Tab { back }), Some(s)) => s.step(if back { -1 } else { 1 }),
            (Some(Event::Release), Some(_)) => chosen = true,
            (Some(Event::Key { code, scan, shift }), Some(s)) => match VIRTUAL_KEY(code as u16) {
                VK_ESCAPE => leave = true,
                VK_RETURN => chosen = true,
                VK_RIGHT => s.step(1),
                VK_LEFT => s.step(-1),
                VK_DOWN => s.climb(true),
                VK_UP => s.climb(false),
                VK_BACK => s.write(|q| { q.pop(); }),
                VK_SPACE if s.model.query.is_empty() => {}
                VK_SPACE => s.write(|q| q.push(' ')),
                _ => if let Some(text) = crate::cast::letter(code, scan, shift) && s.model.query.chars().count() < 40 {
                    s.write(|q| q.push_str(&text));
                },
            },
            (Some(Event::Click(x, y)), Some(s)) => match s.model.at(x, y) {
                Some(i) => {
                    s.model.picked = i;
                    chosen = true;
                }
                None => leave = true,
            },
            (None, Some(s)) if s.seen => {
                if alt() {
                    continue;
                }
                chosen = true;
            }
            _ => {}
        }
        let Some(s) = &mut now else {
            if !alt() {
                OPEN.store(false, Ordering::Release);
            }
            continue
        };
        if chosen || leave {
            OPEN.store(false, Ordering::Release);
            let to = s.model.chosen().filter(|_| chosen);
            if s.seen {
                flight::leave(&s.model, to);
            }
            if let Some(id) = to {
                go(id);
            }
            now = None;
        } else if s.seen {
            flight::follow(&s.model);
        } else if Instant::now() >= s.due {
            s.seen = true;
            flight::show(&s.model);
        }
    }
}

pub fn run(hub: Arc<Hub>) {
    let (send, events) = channel();
    if TELL.set(Mutex::new(send)).is_ok() {
        flight::host();
        std::thread::spawn(move || think(hub, events));
        follow();
    }
}

/// Windows that are not there, for the pictures
#[cfg(debug_assertions)]
pub fn pretend(screen: Screen, strip: bool, query: &str) -> Model {
    let card = |(i, (app, title, space, aspect)): (usize, &(&str, &str, &str, f32))| Card { id: i as Id + 1, title: title.to_string(), app: app.to_string(), icon: String::new(), space: space.to_string(), aspect: *aspect };
    let all = [("Neovim", "nvim ~/metal/src/main.rs", "1", 1.7), ("Comet", "Documentação do Rune", "1", 0.95), ("Terminal", "cargo build", "2", 1.7), ("Spotify", "Tim Maia", "2", 1.2), ("Explorer", "Downloads", "3", 1.5), ("Notas", "Ideias", "4", 0.8), ("Claude", "Alt-Tab do Metal", "3", 1.7)];
    let model = Model { screen, strip, cards: Arc::new(all.iter().enumerate().map(card).collect()), shown: vec![], picked: 1, query: String::new(), panel: [0.0; 4] };
    let mut s = Session { model, due: Instant::now(), seen: true };
    s.write(|q| q.push_str(query));
    s.model
}

/// `metal --switch <folder> [strip]`: beside a Metal that is in use, without its keys and without changing the focus
#[cfg(debug_assertions)]
pub mod trial {
    use super::*;

    pub fn asked() -> bool {
        std::env::args().nth(1).as_deref() == Some("--switch")
    }

    pub fn run(hub: Arc<Hub>) {
        flight::host();
        std::thread::spawn(move || {
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
            let folder = std::env::args().nth(2).unwrap_or(".".into());
            let _ = std::fs::create_dir_all(&folder);
            settings::change(|s| s.switch = (std::env::args().nth(3).as_deref() == Some("strip")) as usize);
            let start = Instant::now();
            while !flight::ready() && start.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(50));
            }
            std::thread::sleep(Duration::from_millis(500));
            let mut log = format!("pronto={} em {} ms\n", flight::ready(), start.elapsed().as_millis());
            // The real keys, and Esc at the end: nothing changes
            if std::env::args().nth(3).as_deref() == Some("keys") {
                super::run(hub);
                std::thread::sleep(Duration::from_millis(300));
                let key = |code: VIRTUAL_KEY, up: bool| {
                    let ki = KEYBDINPUT { wVk: code, wScan: unsafe { MapVirtualKeyW(code.0 as u32, MAPVK_VK_TO_VSC) } as u16, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() };
                    unsafe { SendInput(&[INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }], size_of::<INPUT>() as i32) };
                    std::thread::sleep(Duration::from_millis(15));
                };
                let front = sys::foreground();
                let mut see = |what: &str, wait: u64| {
                    std::thread::sleep(Duration::from_millis(wait));
                    log += &format!("{what}: aberto={} na tela={} mesmo foco={}\n", is_open(), flight::seen(), sys::foreground() == front);
                };
                see("antes", 0);
                key(VK_MENU, false);
                key(VK_TAB, false);
                key(VK_TAB, true);
                see("logo depois do Tab", 0);
                see("segurando", 200);
                key(VK_C, false);
                key(VK_C, true);
                see("com uma letra", 150);
                key(VK_ESCAPE, false);
                key(VK_ESCAPE, true);
                see("Esc", 20);
                key(VK_MENU, true);
                see("no fim", 600);
                let _ = std::fs::write(format!("{folder}/log.txt"), log);
                return crate::quit();
            }
            // A window made for this, that the workspaces would have hidden
            let hidden: Option<Id> = std::env::args().nth(5).and_then(|a| a.parse().ok());
            if let Some(id) = hidden {
                log += &format!("escondeu: {} {}\n", tiler::hide(id, true), flight::standing(id));
                std::thread::sleep(Duration::from_millis(300));
            }
            if let Some(mut s) = begin(&hub, false) {
                if let Some(id) = hidden {
                    let mut all = s.model.cards.to_vec();
                    all.push(Card { id, title: "Escondida".into(), app: "Escondida".into(), space: "9".into(), aspect: flight::aspect(id), ..Default::default() });
                    s.model.cards = Arc::new(all);
                    s.arrange();
                }
                log += &format!("{} janelas\n", s.model.cards.len());
                for c in s.model.cards.iter() {
                    log += &format!("{} [{}] {}\n", c.app, c.space, flight::standing(c.id));
                }
                let mut kept = vec![];
                let r = { let m = &s.model.screen; RECT { left: m.at.0, top: m.at.1, right: m.at.0 + m.size.0 as i32, bottom: m.at.1 + m.size.1 as i32 } };
                let began = Instant::now();
                let film_it = std::env::args().nth(4).as_deref() != Some("nofilm");
                let mut film = |until: u64| while began.elapsed() < Duration::from_millis(until) {
                    if film_it && let Some(c) = crate::melt::copy(r) {
                        kept.push((began.elapsed().as_millis(), c));
                    }
                    std::thread::sleep(Duration::from_millis(20));
                };
                // How long each picture of the screen takes Windows, with nothing there and then with it
                let beats = std::thread::spawn(|| {
                    let (start, mut all) = (Instant::now(), vec![]);
                    while start.elapsed() < Duration::from_millis(1200) {
                        let _ = unsafe { windows::Win32::Graphics::Dwm::DwmFlush() };
                        all.push(start.elapsed().as_millis());
                    }
                    all
                });
                film(400);
                flight::show(&s.model);
                film(900);
                s.step(1);
                flight::follow(&s.model);
                film(1400);
                let first = fold(&s.model.cards[0].app).chars().next().unwrap_or('a');
                s.write(|q| q.push(first));
                flight::follow(&s.model);
                film(2000);
                // As if the one in front was chosen: it stays where it is
                s.model.picked = s.model.shown.iter().position(|c| c.0 == 0).unwrap_or(0);
                flight::leave(&s.model, Some(s.model.cards[0].id));
                film(2700);
                log += &format!("dwm {:?}\n", beats.join().unwrap_or_default());
                if let Some(id) = hidden {
                    tiler::hide(id, false);
                }
                for (at, (w, h, px)) in kept {
                    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
                    out.extend(px.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]));
                    let _ = std::fs::write(format!("{folder}/{at:04}.ppm"), out);
                }
            }
            let frames = flight::FRAMES.lock().unwrap().clone();
            let first = frames.first().copied().unwrap_or_default();
            log += &frames.iter().map(|f| format!("{:.0} ", (f - first) * 1000.0)).collect::<String>();
            let _ = std::fs::write(format!("{folder}/log.txt"), log);
            crate::quit();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub::{DockApp, Window, Wm};

    fn card(app: &str, title: &str, space: &str) -> Card {
        Card { id: 1, app: app.into(), title: title.into(), space: space.into(), ..Default::default() }
    }

    #[test]
    fn the_one_in_front_is_the_first() {
        let window = |handle| Window { handle, title: format!("t{handle}"), app_id: String::new(), exe: "a.exe".into() };
        let app = DockApp { key: "a".into(), name: "A".into(), icon: "i".into(), launch: String::new(), pinned: false, windows: vec![2] };
        let snap = Snap { windows: vec![window(1), window(2), window(3)], recent: vec![1, 2, 3], dock: vec![app], wm: Some(Wm { windows: vec![(2, "2".into(), "4".into())], ..Default::default() }), ..Default::default() };
        let ids = |front| cards(&snap, front).iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(ids(1), [1, 2, 3]);
        // The hub is a moment late
        assert_eq!(ids(3), [3, 1, 2]);
        assert_eq!(ids(99), [1, 2, 3]);
        let two = cards(&snap, 1)[1].clone();
        assert_eq!((two.app.as_str(), two.icon.as_str(), two.space.as_str()), ("A", "i", "4"));
        assert_eq!(cards(&snap, 1)[0].icon, "file:a.exe");
    }

    #[test]
    fn finds_by_program_title_and_workspace() {
        let all = [card("Edge", "Notícias do dia", "1"), card("Terminal", "cargo edge", "2"), card("Bloco", "conhecedge", "3")];
        assert_eq!(find(&all, ""), [0, 1, 2]);
        assert_eq!(find(&all, "EDGE"), [0, 1, 2]);
        assert_eq!(find(&all, "noticias"), [0]);
        assert_eq!(find(&all, "edge car"), [1]);
        assert_eq!(find(&all, "3"), [2]);
        assert!(find(&all, "nada").is_empty());
        // A word that begins with it goes before one that only has it, whoever was used last
        assert_eq!(find(&[card("a", "xnote", ""), card("b", "note", "")], "note"), [1, 0]);
    }

    fn apart(all: &[[f32; 4]]) {
        for (i, a) in all.iter().enumerate() {
            for b in &all[..i] {
                assert!(a[0] >= b[0] + b[2] || b[0] >= a[0] + a[2] || a[1] >= b[1] + b[3] || b[1] >= a[1] + a[3], "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn the_grid_fits_and_nothing_overlaps() {
        let area = [100.0, 100.0, 1700.0, 850.0];
        for n in 0..40 {
            let aspects: Vec<f32> = (0..n).map(|i| [1.78, 0.9, 0.2, 5.0, f32::NAN][i % 5]).collect();
            let all = grid(&aspects, area, 1.0);
            assert_eq!(all.len(), n);
            for r in &all {
                assert!(r[0] >= 99.0 && r[1] >= 99.0 && r[0] + r[2] <= 1801.0 && r[1] + r[3] + NAME <= 951.0 && r[3] > 20.0, "{n}: {r:?}");
            }
            apart(&all);
        }
    }

    #[test]
    fn the_strip_keeps_the_picked_one_in_sight() {
        for n in 1..40 {
            let aspects = vec![1.78; n];
            let first = strip(&aspects, 0, (1920.0, 1080.0), 1.0).0;
            for picked in 0..n {
                let (panel, all) = strip(&aspects, picked, (1920.0, 1080.0), 1.0);
                assert_eq!(panel, first, "it does not breathe");
                let r = all[picked];
                assert!(r[0] >= panel[0] && r[0] + r[2] <= panel[0] + panel[2] + 0.5 && r[1] >= panel[1], "{n} {picked}: {r:?} {panel:?}");
                assert!(all.iter().enumerate().all(|(i, o)| i == picked || o[3] < r[3]));
                apart(&all);
            }
        }
    }

    #[test]
    fn tab_goes_around_and_words_begin_again() {
        let screen = Screen { at: (0, 0), size: (1920, 1080), scale: 1.0 };
        let all: Vec<Card> = ["Edge", "Terminal", "Editor", "Notas"].iter().enumerate().map(|(i, a)| Card { id: i as Id + 1, aspect: 1.6, ..card(a, "", "") }).collect();
        let model = Model { screen, strip: false, cards: Arc::new(all), shown: vec![], picked: 1, query: String::new(), panel: [0.0; 4] };
        let mut s = Session { model, due: Instant::now(), seen: true };
        s.arrange();
        assert_eq!(s.model.chosen(), Some(2));
        s.step(-2);
        assert_eq!(s.model.chosen(), Some(4));
        s.step(1);
        assert_eq!(s.model.chosen(), Some(1));
        s.write(|q| q.push_str("ed"));
        assert_eq!((s.model.chosen(), s.model.shown.len()), (Some(1), 2));
        s.step(1);
        assert_eq!(s.model.chosen(), Some(3));
        s.write(|q| q.push('x'));
        assert_eq!(s.model.chosen(), None);
        s.step(1);
        s.write(|q| q.clear());
        assert_eq!((s.model.chosen(), s.model.shown.len()), (Some(2), 4));
        // Up and down, where there are two rows
        let r = s.model.shown[0].1;
        assert_eq!(s.model.at(r[0] as i32 + 5, r[1] as i32 + 5), Some(0));
        s.model.picked = 0;
        s.climb(true);
        assert_eq!(s.model.chosen(), Some(3));
        s.climb(false);
        assert_eq!(s.model.chosen(), Some(1));
    }
}
