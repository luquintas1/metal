//! The accents of a letter, for who holds its key, as on a Mac: "a" held shows á ã à â, each with a number, and the
//! number changes the letter that was written. It is off until `/acentos` or `/config` turns it on, and only then
//! something hears the keyboard.
//!
//! The letter is written at once, as always, and only what repeats is kept back. So nobody who types waits for
//! anything, and the program in front is only asked about once a key is held: where the text goes, and whether there
//! is a text at all. Where there is none, as in a game or in Neovim, the key repeats as before.
//!
//! Nothing of what is heard is kept or written anywhere.
use crate::look::{BODY, SMALL, accent, bg, faint, ink, line, raised, sized};
use crate::place::Screen;
use crate::{cast, keys, settings, switch, sys};
use rune::tok::motion::{CSS_ENTER, CSS_EXIT};
use rune::{Cx, El, TextStyle, Transition, Tx, Waker, WindowHandle, col, el, row, text};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{CoTaskMemFree, SAFEARRAY};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Interface;

/// What each letter can be, in the order of a Mac in Portuguese (its `Keyboard-pt_BR.plist`), so that the numbers are the
/// same for who uses both. It has the letter itself in the middle of them, but does not show it
const LETTERS: [(char, &str); 7] = [('a', "áãàâªäåæ"), ('e', "éêèęėēë"), ('i', "íîìïįī"), ('o', "óõôòºöœøō"), ('u', "úüùûū"), ('c', "ç"), ('n', "ñ")];

/// How long it waits for a number
const PATIENCE: Duration = Duration::from_secs(8);

/// How often it begins to hear the keyboard again, in milliseconds
const RENEWS: u32 = 15_000;

fn options(code: u32, upper: bool) -> Vec<char> {
    let Some(letter) = char::from_u32(code).filter(char::is_ascii_uppercase).map(|c| c.to_ascii_lowercase()) else { return vec![] };
    let all = LETTERS.iter().find(|l| l.0 == letter).map_or("", |l| l.1);
    all.chars().map(|c| if upper { c.to_uppercase().next().unwrap_or(c) } else { c }).collect()
}

// ---- What the keys mean ----

#[derive(Clone, Debug, Default, PartialEq)]
enum State {
    #[default]
    Rest,
    /// Held, and the program in front was asked where the text is. The number tells this question from the others
    Asking(u32, Vec<char>, u32),
    /// The accents are on the screen, and which one the arrows are at
    Open(u32, Vec<char>, Option<usize>, u32),
    /// There is no text there: the key repeats until it goes up
    Refused,
}

#[derive(Clone, Debug, PartialEq)]
enum Act {
    Pass,
    Eat,
    Ask(u32),
    /// Another place for the arrows
    Move,
    /// The accents go away. Whether the key goes on to the program
    Close(bool),
    Put(char),
}

#[derive(Default)]
struct Hand {
    state: State,
    /// The last key that went down and is still there
    last: u32,
    /// The keys that nobody else heard go down
    eaten: Vec<u32>,
    turn: u32,
}

fn is(code: u32, all: &[VIRTUAL_KEY]) -> bool {
    all.iter().any(|k| k.0 as u32 == code)
}

impl Hand {
    const fn new() -> Hand {
        Hand { state: State::Rest, last: 0, eaten: vec![], turn: 0 }
    }

    /// `held`: Windows knows that it was already down. `free`: neither Ctrl, Alt nor Win is
    fn down(&mut self, code: u32, held: bool, free: bool, upper: bool) -> Act {
        if is(code, &[VK_SHIFT, VK_LSHIFT, VK_RSHIFT, VK_CAPITAL]) {
            return Act::Pass;
        }
        // One that went up where nobody hears it is not being held
        let again = self.last == code && (held || self.eaten.contains(&code));
        self.last = code;
        if again && self.eaten.contains(&code) && !matches!(self.state, State::Open(..)) {
            return Act::Eat;
        }
        match &mut self.state {
            State::Open(own, ..) | State::Asking(own, ..) if again && *own == code => Act::Eat,
            State::Refused if again => Act::Pass,
            State::Open(_, all, picked, _) => {
                let n = all.len();
                let digit = match code {
                    0x31..=0x39 => Some(code as usize - 0x31),
                    0x61..=0x69 => Some(code as usize - 0x61), // The ones at the side
                    _ => None,
                };
                let act = match VIRTUAL_KEY(code as u16) {
                    _ if !free => Act::Close(true),
                    _ if digit.is_some_and(|d| d < n) => Act::Put(all[digit.unwrap_or(0)]),
                    VK_RIGHT => { *picked = Some(picked.map_or(0, |p| (p + 1) % n)); Act::Move }
                    VK_LEFT => { *picked = Some(picked.map_or(n - 1, |p| (p + n - 1) % n)); Act::Move }
                    VK_RETURN | VK_SPACE if picked.is_some() => Act::Put(all[picked.unwrap_or(0)]),
                    VK_ESCAPE => Act::Close(false),
                    _ => Act::Close(true),
                };
                if act != Act::Move {
                    self.state = State::Rest;
                }
                if act != Act::Close(true) && !self.eaten.contains(&code) {
                    self.eaten.push(code);
                }
                act
            }
            _ => {
                self.state = State::Rest;
                let all = if again && free { options(code, upper) } else { vec![] };
                if all.is_empty() {
                    return Act::Pass;
                }
                self.turn = self.turn.wrapping_add(1);
                self.state = State::Asking(code, all, self.turn);
                Act::Ask(self.turn)
            }
        }
    }

    fn up(&mut self, code: u32) -> Act {
        if self.last == code {
            self.last = 0;
        }
        if self.state == State::Refused {
            self.state = State::Rest;
        }
        match self.eaten.iter().position(|e| *e == code) {
            Some(i) => { self.eaten.swap_remove(i); Act::Eat }
            None => Act::Pass,
        }
    }

    /// What the program in front said. Tells whether the accents can be shown
    fn answer(&mut self, turn: u32, text: bool) -> Option<Vec<char>> {
        let State::Asking(code, all, _) = self.state.clone() else { return None };
        if self.turn != turn {
            return None;
        }
        self.state = if text { State::Open(code, all.clone(), None, turn) } else { State::Refused };
        text.then_some(all)
    }

    fn is_open(&self, turn: u32) -> bool {
        matches!(self.state, State::Open(.., t) if t == turn)
    }
}

// ---- The keyboard ----

static HAND: Mutex<Hand> = Mutex::new(Hand::new());
static ASK: OnceLock<Sender<u32>> = OnceLock::new();
static FEED: OnceLock<Arc<Feed>> = OnceLock::new();
/// The window that had the letter
static FRONT: AtomicIsize = AtomicIsize::new(0);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn front() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

unsafe extern "system" fn heard(code: i32, what: WPARAM, about: LPARAM) -> LRESULT {
    let pass = || unsafe { CallNextHookEx(None, code, what, about) };
    if code != HC_ACTION as i32 {
        return pass();
    }
    let k = unsafe { &*(about.0 as *const KBDLLHOOKSTRUCT) };
    // 0xe8 is what Metal presses to keep a menu closed
    if k.dwExtraInfo == cast::MINE || k.vkCode == 0xe8 {
        return pass();
    }
    let act = if matches!(what.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        let held = unsafe { GetAsyncKeyState(k.vkCode as i32) } as u16 & 0x8000 != 0;
        let mods = keys::mods();
        let upper = (mods & MOD_SHIFT.0 != 0) != (unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0);
        // While Alt+Tab or a game is in front the keys are theirs
        let free = mods & !MOD_SHIFT.0 == 0 && !switch::is_open() && !switch::in_game();
        lock(&HAND).down(k.vkCode, held, free, upper)
    } else {
        lock(&HAND).up(k.vkCode)
    };
    let hide = || if let Some(f) = FEED.get() { f.set(None) };
    match act {
        Act::Pass => return pass(),
        Act::Eat => {}
        Act::Ask(turn) => if let Some(ask) = ASK.get() { let _ = ask.send(turn); },
        Act::Move => if let (Some(f), State::Open(_, _, picked, _)) = (FEED.get(), lock(&HAND).state.clone()) { f.pick(picked) },
        Act::Close(on) => {
            hide();
            if on { return pass() }
        }
        Act::Put(c) => {
            hide();
            // Another window has no letter to be changed
            if front() == FRONT.load(Ordering::Relaxed) { put(c) }
        }
    }
    cast::hear(what, about);
    LRESULT(1)
}

/// In place of the letter that was already written
fn put(c: char) {
    let key = |k: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, wScan: scan, dwFlags: flags, dwExtraInfo: cast::MINE, ..Default::default() } } };
    let back = unsafe { MapVirtualKeyW(VK_BACK.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    let mut all = vec![key(VK_BACK, back, KEYBD_EVENT_FLAGS(0)), key(VK_BACK, back, KEYEVENTF_KEYUP)];
    for unit in c.encode_utf16(&mut [0; 2]) {
        all.extend([key(VIRTUAL_KEY(0), *unit, KEYEVENTF_UNICODE), key(VIRTUAL_KEY(0), *unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]);
    }
    keys::press(all);
}

/// Hears the keyboard only while the settings want it
pub fn follow() {
    static LISTENER: Mutex<u32> = Mutex::new(0);
    if ASK.get().is_none() {
        return; // This Metal only draws pictures
    }
    let mut thread = lock(&LISTENER);
    let on = settings::now().accents;
    if on == (*thread != 0) {
        return;
    }
    if !on {
        let _ = unsafe { PostThreadMessageW(*thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        *thread = 0;
        *lock(&HAND) = Hand::new();
        if let Some(f) = FEED.get() { f.set(None) }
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
            // Windows takes it away from who was slow once too often, as when the computer is very busy, and tells
            // nobody. So it is put again from time to time
            let mut hook = hook;
            SetTimer(None, 0, RENEWS, None);
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                if m.message == WM_TIMER && let Ok(new) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(heard), None, 0) {
                    let _ = UnhookWindowsHookEx(std::mem::replace(&mut hook, new));
                }
            }
            let _ = UnhookWindowsHookEx(hook);
        }
    });
    *thread = ready.recv().ok().flatten().unwrap_or(0);
}

/// From now on `feed` has the accents of what is held, when the settings want it
pub fn run(feed: Arc<Feed>) {
    let (send, asked) = channel();
    if FEED.set(feed.clone()).is_ok() && ASK.set(send).is_ok() {
        std::thread::spawn(move || watch(&feed, asked));
        follow();
    }
}

/// Answers for the program in front, and then waits for what makes the accents go away without a key
fn watch(feed: &Feed, asked: Receiver<u32>) {
    sys::init_com();
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let mut ask = None;
    for turn in asked {
        let window = front();
        let spot = find(&mut ask);
        // It was slow, and somebody has already gone to another one
        let spot = spot.filter(|_| front() == window);
        FRONT.store(window, Ordering::Relaxed);
        let clicked = || [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().fold(false, |any, b| unsafe { GetAsyncKeyState(b.0 as i32) } != 0 || any);
        clicked();
        {
            // Together, so that a key does not close it before it opens
            let mut hand = lock(&HAND);
            let Some(letters) = hand.answer(turn, spot.is_some()) else { continue };
            feed.set(spot.map(|at| Shown { at, letters, picked: None }));
        }
        let start = Instant::now();
        while lock(&HAND).is_open(turn) {
            std::thread::sleep(Duration::from_millis(25));
            if clicked() || front() != window || start.elapsed() > PATIENCE {
                let mut hand = lock(&HAND);
                if hand.is_open(turn) {
                    hand.state = State::Rest;
                    feed.set(None);
                }
            }
        }
    }
}

// ---- Where the text is ----

/// How long a program can take to know where its text is. The browsers, and all that is made with them, only begin to
/// look when they are asked for the first time, and until then they tell that there is none
const LEARNS: Duration = Duration::from_millis(250);

/// The line where the next letter goes, as soon as the program knows it. `None`: there is no text
fn find(ask: &mut Option<IUIAutomation2>) -> Option<RECT> {
    let (start, window) = (Instant::now(), front());
    let h = HWND(window as *mut _);
    loop {
        match caret(ask) {
            Text::At(r) => return Some(r),
            Text::Secret => return None,
            Text::Nowhere if !is_web(h) || front() != window => return None,
            // What they tell is often wrong: Firefox knows of no text while somebody writes in it. Accents that nobody
            // needs do less harm than the ones that sometimes do not come
            Text::Nowhere if start.elapsed() > LEARNS => return somewhere(h),
            Text::Nowhere => std::thread::sleep(Duration::from_millis(40)),
        }
    }
}

/// For who does not tell where the text is: low in the middle of the window
fn somewhere(window: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(window, &mut r) }.ok()?;
    let (x, y) = ((r.left + r.right) / 2, r.bottom - (r.bottom - r.top) / 5);
    Some(RECT { left: x, top: y, right: x, bottom: y + 1 })
}

enum Text {
    /// In pixels of the screen
    At(RECT),
    Nowhere,
    /// It is a password
    Secret,
}

fn class(window: HWND) -> String {
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(window, &mut name) } as usize;
    String::from_utf16_lossy(&name[..n])
}

fn process(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

/// Whether `child` was started by `parent`
fn is_child(child: u32, parent: u32) -> bool {
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut p).is_ok();
        while more && p.th32ProcessID != child {
            more = Process32NextW(all, &mut p).is_ok();
        }
        let _ = CloseHandle(all);
        more && p.th32ParentProcessID == parent
    }
}

/// The pages in a window that only borrows a browser, which are of another program. Some are inside it, and the ones of
/// WhatsApp are windows by themselves, that are drawn into it and stay unseen over the same place
fn pages(window: HWND) -> Vec<HWND> {
    unsafe extern "system" fn page(w: HWND, all: LPARAM) -> BOOL {
        if class(w) == "Chrome_RenderWidgetHostHWND" && unsafe { IsWindowVisible(w) }.as_bool() {
            unsafe { &mut *(all.0 as *mut Vec<HWND>) }.push(w);
        }
        TRUE
    }
    unsafe extern "system" fn top(w: HWND, all: LPARAM) -> BOOL {
        if unsafe { IsWindowVisible(w) }.as_bool() && class(w) == "Chrome_WidgetWin_1" {
            unsafe { &mut *(all.0 as *mut Vec<HWND>) }.push(w);
        }
        TRUE
    }
    let mut all: Vec<HWND> = vec![];
    let mut alone: Vec<HWND> = vec![];
    let inside = |w: HWND, all: &mut Vec<HWND>| unsafe { let _ = EnumChildWindows(w, Some(page), LPARAM(all as *mut _ as isize)); };
    inside(window, &mut all);
    if all.is_empty() {
        let rect = |w: HWND| {
            let mut r = RECT::default();
            let _ = unsafe { GetWindowRect(w, &mut r) };
            r
        };
        let (owner, r) = (process(window), rect(window));
        let _ = unsafe { EnumWindows(Some(top), LPARAM(&mut alone as *mut _ as isize)) };
        alone.retain(|w| {
            let p = rect(*w);
            p.left >= r.left && p.top >= r.top && p.right <= r.right && p.bottom <= r.bottom && process(*w) != owner && is_child(process(*w), owner)
        });
        alone.into_iter().for_each(|w| inside(w, &mut all));
    }
    all
}

fn is_web(window: HWND) -> bool {
    let name = class(window);
    name.starts_with("Chrome_WidgetWin") || name.starts_with("Mozilla") || !pages(window).is_empty()
}

fn caret(ask: &mut Option<IUIAutomation2>) -> Text {
    if cast::secret(ask) {
        return Text::Secret;
    }
    line_of(ask).map_or(Text::Nowhere, Text::At)
}

fn line_of(ask: &Option<IUIAutomation2>) -> Option<RECT> {
    unsafe {
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        let window = GetForegroundWindow();
        let _ = GetGUIThreadInfo(GetWindowThreadProcessId(window, None), &mut info);
        // Of Windows itself: the Notepad and most of the old programs
        let r = info.rcCaret;
        if !info.hwndCaret.is_invalid() && r.bottom - r.top > 1 {
            let (mut a, mut b) = (POINT { x: r.left, y: r.top }, POINT { x: r.right, y: r.bottom });
            if ClientToScreen(info.hwndCaret, &mut a).as_bool() && ClientToScreen(info.hwndCaret, &mut b).as_bool() {
                return Some(RECT { left: a.x, top: a.y, right: b.x, bottom: b.y });
            }
        }
        // The one that a program draws, and tells about: the browsers and all that is made with them
        let focus = if info.hwndFocus.is_invalid() { window } else { info.hwndFocus };
        told(focus).or_else(|| ask.as_ref().and_then(|a| asked(a, window).ok().flatten()))
    }
}

unsafe fn told(window: HWND) -> Option<RECT> {
    let mut found = std::ptr::null_mut();
    unsafe {
        AccessibleObjectFromWindow(window, OBJID_CARET.0 as u32, &IAccessible::IID, &mut found).ok()?;
        let caret = (!found.is_null()).then(|| IAccessible::from_raw(found))?;
        let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
        caret.accLocation(&mut x, &mut y, &mut w, &mut h, &windows::core::VARIANT::from(0i32)).ok()?;
        (h > 1).then_some(RECT { left: x, top: y, right: x + w, bottom: y + h })
    }
}

/// By the way that everything newer answers: the programs of the store, and the Terminal
unsafe fn asked(ask: &IUIAutomation2, window: HWND) -> windows::core::Result<Option<RECT>> {
    unsafe {
        let e = ask.GetFocusedElement()?;
        if let Some(r) = written(ask, &e)? {
            return Ok(Some(r));
        }
        // The one that borrows a browser only knows that the page has the keyboard, and the page knows the rest
        if class(window).starts_with("Chrome_WidgetWin") {
            return Ok(None);
        }
        let focused = ask.CreatePropertyCondition(UIA_HasKeyboardFocusPropertyId, &windows::core::VARIANT::from(true))?;
        for page in pages(window) {
            let inner = ask.ElementFromHandle(page).and_then(|p| p.FindFirst(TreeScope_Subtree, &focused));
            if let Ok(e) = inner && !e.CurrentIsPassword().is_ok_and(|p| p.as_bool()) && let Ok(Some(r)) = written(ask, &e) {
                return Ok(Some(r));
            }
        }
        Ok(None)
    }
}

/// Where the text of `e` goes on, if it is a place to write
unsafe fn written(ask: &IUIAutomation2, e: &IUIAutomationElement) -> windows::core::Result<Option<RECT>> {
    unsafe {
        let writes = || e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|v| v.CurrentIsReadOnly()).is_ok_and(|no| !no.as_bool());
        let text = || e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId);
        let field = e.CurrentControlType()? == UIA_EditControlTypeId || writes() && text().is_ok();
        let terminal = e.CurrentClassName()?.to_string().contains("TermControl");
        let mut active = BOOL(0);
        let exact = e.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id).and_then(|p| p.GetCaretRange(&mut active)).ok().filter(|_| active.as_bool() || field);
        // A page that is only read has a text too, but no place to write
        if exact.is_none() && !field && !terminal {
            return Ok(None);
        }
        let whole = e.CurrentBoundingRectangle()?;
        let range = exact.or_else(|| text().and_then(|p| p.GetSelection()?.GetElement(0)).ok());
        if let Some(range) = range {
            if let Some(r) = first(ask, &range) {
                return Ok(Some(r));
            }
            // Between two letters there is nothing to measure. The one before is the one that is held
            let _ = range.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -1);
            if let Some(r) = first(ask, &range) {
                return Ok(Some(RECT { left: r.right, ..r }));
            }
        }
        Ok((whole.bottom - whole.top > 1).then_some(RECT { right: whole.left, ..whole }))
    }
}

#[link(name = "oleaut32")]
unsafe extern "system" {
    fn SafeArrayDestroy(array: *const SAFEARRAY) -> i32;
}

unsafe fn first(ask: &IUIAutomation2, range: &IUIAutomationTextRange) -> Option<RECT> {
    unsafe {
        let array = range.GetBoundingRectangles().ok().filter(|a| !a.is_null())?;
        let mut all = std::ptr::null_mut();
        let n = ask.SafeArrayToRectNativeArray(array, &mut all).unwrap_or(0);
        let found = (n > 0 && !all.is_null()).then(|| *all);
        CoTaskMemFree(Some(all as *const _));
        SafeArrayDestroy(array);
        found.filter(|r| r.bottom - r.top > 1)
    }
}

// ---- What is seen ----

#[derive(Clone, Debug)]
struct Shown {
    at: RECT,
    letters: Vec<char>,
    picked: Option<usize>,
}

/// What is on the screen now, for the windows of all the monitors
#[derive(Default)]
pub struct Feed {
    now: Mutex<(u64, Option<Shown>)>,
    wakers: Mutex<Vec<Waker>>,
}

impl Feed {
    fn change(&self, how: impl FnOnce(&mut Option<Shown>)) {
        {
            let mut now = lock(&self.now);
            now.0 += 1;
            how(&mut now.1);
        }
        lock(&self.wakers).iter().for_each(|w| w());
    }

    fn set(&self, new: Option<Shown>) {
        self.change(|now| *now = new);
    }

    fn pick(&self, picked: Option<usize>) {
        self.change(|now| if let Some(s) = now { s.picked = picked });
    }
}

/// In points: a letter with its number, what is around all of them, and from them to the text
const CELL: (f32, f32) = (40.0, 54.0);
const INSIDE: f32 = 5.0;
const AWAY: f32 = 6.0;
const MOST: usize = 9;

fn wide(n: usize) -> f32 {
    n as f32 * CELL.0 + 2.0 * INSIDE
}

pub const SIZE: (f32, f32) = (MOST as f32 * CELL.0 + 2.0 * INSIDE, CELL.1 + 2.0 * INSIDE);

pub struct Accents {
    feed: Arc<Feed>,
    screen: Screen,
    pub window: Arc<OnceLock<WindowHandle>>,
    seen: u64,
    now: Option<Shown>,
    visible: bool,
}

impl Accents {
    pub fn new(feed: Arc<Feed>, screen: Screen) -> Self {
        Accents { feed, screen, window: Default::default(), seen: 0, now: None, visible: false }
    }
}

fn has(s: &Screen, r: &RECT) -> bool {
    let (x, y) = (r.left, (r.top + r.bottom) / 2);
    x >= s.at.0 && y >= s.at.1 && x < s.at.0 + s.size.0 as i32 && y < s.at.1 + s.size.1 as i32
}

/// Over the text, or under it when there is no room, and never out of the monitor
fn place(s: &Screen, r: &RECT, n: usize) -> (i32, i32) {
    let px = |points: f32| (points as f64 * s.scale).round() as i32;
    let (w, h, away) = (px(wide(n)), px(SIZE.1), px(AWAY));
    let over = r.top - away - h;
    let y = if over >= s.at.1 { over } else { r.bottom + away };
    let x = r.left - px(INSIDE + CELL.0 / 2.0);
    (x.min(s.at.0 + s.size.0 as i32 - w).max(s.at.0), y.min(s.at.1 + s.size.1 as i32 - h).max(s.at.1))
}

pub fn setup(s: &mut Accents, waker: Waker) {
    lock(&s.feed.wakers).push(waker);
}

pub fn poll(s: &mut Accents, clock: f64, tx: &mut Tx) -> bool {
    let (version, new) = lock(&s.feed.now).clone();
    let changed = std::mem::replace(&mut s.seen, version) != version;
    if changed {
        s.now = new.filter(|n| has(&s.screen, &n.at));
    }
    if s.visible != s.now.is_some() {
        match s.window.get() {
            Some(w) => {
                if let Some(n) = &s.now {
                    w.set_position(place(&s.screen, &n.at, n.letters.len()));
                }
                w.set_visible(s.now.is_some());
                s.visible = s.now.is_some();
            }
            None if !rune::is_headless() => tx.wake_at(clock + 0.05), // There is no window yet
            None => {}
        }
    } else if changed && let (Some(n), Some(w)) = (&s.now, s.window.get()) {
        w.set_position(place(&s.screen, &n.at, n.letters.len()));
    }
    changed
}

pub fn view(s: &Accents, _: &mut Cx<Accents>) -> El {
    let all = el().w_full().h_full();
    let Some(now) = &s.now else { return all };
    let cell = |(i, c): (usize, &char)| {
        let on = now.picked == Some(i);
        let letter = TextStyle { family: crate::fonts::family(), ..TextStyle::new(21.0, 500.0) };
        let cell = col().key(format!("accent-{i}")).label(c.to_string()).size(CELL.0, CELL.1).radius(7.0).center()
            .child(text(c.to_string()).font(letter).color(if on { accent() } else { ink() }))
            .child(text((i + 1).to_string()).font(sized(if on { BODY } else { SMALL })).color(if on { accent() } else { faint() }));
        if on { cell.fill(raised()) } else { cell }
    };
    let panel = row().key("accents").absolute(0.0, 0.0).size(wide(now.letters.len()), SIZE.1).px(INSIDE).center_y().radius(12.0).fill(bg()).border(1.0, line())
        .children(now.letters.iter().enumerate().map(cell).collect::<Vec<_>>());
    all.child(panel.transition(Transition::opacity()).transition_motion(CSS_ENTER, CSS_EXIT))
}

/// Without a keyboard
#[cfg(debug_assertions)]
pub fn pretend(s: &mut Accents) {
    let at = RECT { left: s.screen.at.0 + 300, top: s.screen.at.1 + 300, right: s.screen.at.0 + 301, bottom: s.screen.at.1 + 320 };
    s.feed.set(Some(Shown { at, letters: options(VK_A.0 as u32, false), picked: Some(1) }));
}

/// `metal --accents out.txt`: opens a small window of its own with a text, holds some keys there, and tells what was
/// written. It takes the keyboard, so it waits until nobody is using the computer
#[cfg(debug_assertions)]
pub fn trial(feed: Arc<Feed>, out: String) {
    use windows::core::w;
    settings::change(|s| s.accents = true);
    std::thread::spawn(move || {
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        let start = Instant::now();
        while crate::tiler::trial::idle() < 4 {
            if start.elapsed() > Duration::from_secs(90) {
                let _ = std::fs::write(&out, "the computer was in use\n");
                std::process::exit(1);
            }
            wait(200);
        }
        run(feed.clone());
        let (send, ready) = channel();
        std::thread::spawn(move || unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let style = WINDOW_STYLE(WS_POPUP.0 | WS_VISIBLE.0 | WS_BORDER.0);
            let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("EDIT"), w!(""), style, 400, 400, 400, 40, None, None, None, None).unwrap();
            let _ = SetForegroundWindow(h);
            let _ = SetFocus(h);
            let _ = send.send(h.0 as isize);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        });
        let window = HWND(ready.recv().unwrap() as *mut _);
        wait(400);
        let mut log = String::new();
        let key = |k: VIRTUAL_KEY, up: bool| {
            // Never in the window of somebody else
            if unsafe { GetForegroundWindow() } != window {
                let _ = std::fs::write(&out, "another window took the keyboard\n");
                std::process::exit(1);
            }
            let flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
            let one = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: flags, ..Default::default() } } };
            unsafe { SendInput(&[one], size_of::<INPUT>() as i32) };
            wait(15);
        };
        let tap = |k| { key(k, false); key(k, true); };
        let hold = |k| {
            (0..12).for_each(|_| { key(k, false); wait(25); });
            key(k, true);
            wait(150);
        };
        let written = || {
            let mut text = [0u16; 128];
            let n = unsafe { SendMessageW(window, WM_GETTEXT, WPARAM(text.len()), LPARAM(text.as_mut_ptr() as isize)) }.0 as usize;
            String::from_utf16_lossy(&text[..n])
        };
        let shown = || lock(&feed.now).1.as_ref().map(|s| (s.letters.iter().collect::<String>(), (s.at.left, s.at.top, s.at.bottom)));
        let seen = || {
            let mut all = vec![];
            let mut last = None;
            while let Ok(w) = unsafe { FindWindowExW(None, last.map_or(HWND::default(), HWND), None, w!("Metal accents")) } {
                last = Some(w.0);
                let mut r = RECT::default();
                let _ = unsafe { GetWindowRect(w, &mut r) };
                if unsafe { IsWindowVisible(w) }.as_bool() { all.push((r.left, r.top, r.right, r.bottom)) }
            }
            all
        };
        // "não é ação": held, picked by number, by the arrows, and a letter that only repeats
        tap(VK_N);
        hold(VK_A);
        log += &format!("held a: {:?} windows {:?} text {:?}\n", shown(), seen(), written());
        tap(VK_2);
        wait(150);
        log += &format!("after 2: {:?} windows {:?} text {:?}\n", shown(), seen(), written());
        tap(VK_O);
        tap(VK_SPACE);
        hold(VK_E);
        tap(VK_RIGHT);
        tap(VK_RETURN);
        tap(VK_SPACE);
        tap(VK_A);
        hold(VK_C);
        tap(VK_1);
        hold(VK_A);
        tap(VK_NUMPAD2);
        tap(VK_O);
        tap(VK_SPACE);
        key(VK_LSHIFT, false);
        hold(VK_A);
        key(VK_LSHIFT, true);
        tap(VK_1);
        hold(VK_E);
        tap(VK_ESCAPE);
        hold(VK_O);
        tap(VK_B);
        hold(VK_S);
        tap(VK_2);
        wait(150);
        log += &format!("all: {:?}\n", written());
        log += &format!("right: {}\n", written().starts_with("não é ação Áeob") && written().ends_with("sss2"));
        let _ = std::fs::write(&out, log);
        std::process::exit(0);
    });
}

/// `metal --caret out.txt [seconds]`: what the program in front tells about where its text is, each time that it is another
/// answer. Never the text
#[cfg(debug_assertions)]
pub fn probe(out: &str, seconds: u64) {
    sys::init_com();
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let (mut ask, mut all, mut times, begin) = (None, vec![], vec![], Instant::now());
    while begin.elapsed().as_secs() < seconds {
        let secret = cast::secret(&mut ask);
        let window = unsafe { GetForegroundWindow() };
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        let _ = unsafe { GetGUIThreadInfo(0, &mut info) };
        let mut log = format!("{} focus={} secret={secret} caret={:?} told={:?}\n", class(window), class(info.hwndFocus), info.rcCaret, unsafe { told(info.hwndFocus) });
        if let Some(a) = &ask {
            unsafe {
                match a.GetFocusedElement() {
                    Ok(e) => {
                        let two = e.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id);
                        let one = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId);
                        let value = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|v| v.CurrentIsReadOnly());
                        let mut active = BOOL(0);
                        let exact = two.as_ref().is_ok_and(|p| p.GetCaretRange(&mut active).is_ok());
                        log += &format!("  type={} class={:?} by={:?} two={exact} active={active:?} one={} readonly={:?} at={:?}\n  asked={:?}\n", e.CurrentControlType().unwrap_or_default().0, e.CurrentClassName().unwrap_or_default(), e.CurrentFrameworkId().unwrap_or_default(), one.is_ok(), value.ok(), e.CurrentBoundingRectangle().unwrap_or_default(), asked(a, window));
                    }
                    Err(e) => log += &format!("  focused: {e:?}\n"),
                }
            }
        }
        let began = Instant::now();
        let got = find(&mut ask);
        times.push(began.elapsed().as_millis());
        log += &format!("  all={got:?}\n");
        if !all.contains(&log) {
            let _ = std::fs::write(out, all.concat() + &log);
            all.push(log);
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    let _ = std::fs::write(out, all.concat() + &format!("ms to find: {times:?}\n"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::film::at;
    use rune::{App, AppSpec, Env, Runtime};

    fn press(h: &mut Hand, k: VIRTUAL_KEY, held: bool) -> Act {
        h.down(k.0 as u32, held, true, false)
    }

    /// Held until the accents are there
    fn open(h: &mut Hand, k: VIRTUAL_KEY) {
        assert_eq!(press(h, k, false), Act::Pass, "the letter is written at once");
        let Act::Ask(turn) = press(h, k, true) else { panic!("nobody asked") };
        assert_eq!(press(h, k, true), Act::Eat);
        assert!(h.answer(turn, true).is_some());
        assert_eq!(press(h, k, true), Act::Eat);
        assert_eq!(h.up(k.0 as u32), Act::Pass);
    }

    #[test]
    fn a_number_picks_the_accent() {
        let mut h = Hand::new();
        for (key, number, letter) in [(VK_A, VK_1, 'á'), (VK_A, VK_2, 'ã'), (VK_A, VK_NUMPAD3, 'à'), (VK_E, VK_2, 'ê'), (VK_O, VK_2, 'õ'), (VK_O, VK_9, 'ō'), (VK_C, VK_1, 'ç')] {
            open(&mut h, key);
            assert_eq!(press(&mut h, number, false), Act::Put(letter));
            // Neither the number that is held nor the end of it goes to the program
            assert_eq!(press(&mut h, number, false), Act::Eat);
            assert_eq!(h.up(number.0 as u32), Act::Eat);
            assert_eq!(press(&mut h, number, false), Act::Pass, "and then it is a number again");
            assert_eq!(h.up(number.0 as u32), Act::Pass);
        }
    }

    #[test]
    fn the_arrows_pick_too() {
        let mut h = Hand::new();
        open(&mut h, VK_A);
        assert_eq!(press(&mut h, VK_RIGHT, false), Act::Move);
        assert_eq!(press(&mut h, VK_RIGHT, false), Act::Move, "held");
        assert_eq!(h.up(VK_RIGHT.0 as u32), Act::Eat);
        assert_eq!(press(&mut h, VK_RETURN, false), Act::Put('ã'));
        assert_eq!(h.up(VK_RETURN.0 as u32), Act::Eat);
        open(&mut h, VK_A);
        assert_eq!(press(&mut h, VK_RETURN, false), Act::Close(true), "nothing was picked");
    }

    #[test]
    fn who_goes_on_typing_loses_nothing() {
        let mut h = Hand::new();
        open(&mut h, VK_A);
        assert_eq!(press(&mut h, VK_B, false), Act::Close(true));
        open(&mut h, VK_C);
        assert_eq!(press(&mut h, VK_2, false), Act::Close(true), "there is only one");
        open(&mut h, VK_A);
        assert_eq!(press(&mut h, VK_ESCAPE, false), Act::Close(false));
        assert_eq!(h.up(VK_ESCAPE.0 as u32), Act::Eat);
        // Another letter before the answer
        press(&mut h, VK_A, false);
        let Act::Ask(turn) = press(&mut h, VK_A, true) else { panic!() };
        assert_eq!(press(&mut h, VK_B, false), Act::Pass);
        assert!(h.answer(turn, true).is_none());
        // The same letter twice is not a letter that is held
        h.up(VK_B.0 as u32);
        press(&mut h, VK_A, false);
        h.up(VK_A.0 as u32);
        assert_eq!(press(&mut h, VK_A, false), Act::Pass);
        // It went up where nobody heard it
        assert_eq!(press(&mut h, VK_A, false), Act::Pass);
    }

    #[test]
    fn without_a_text_the_key_repeats() {
        let mut h = Hand::new();
        press(&mut h, VK_A, false);
        let Act::Ask(turn) = press(&mut h, VK_A, true) else { panic!() };
        assert!(h.answer(turn, false).is_none());
        assert_eq!(press(&mut h, VK_A, true), Act::Pass);
        assert_eq!(press(&mut h, VK_A, true), Act::Pass);
        h.up(VK_A.0 as u32);
        open(&mut h, VK_A);
        // The ones without accents, and the shortcuts
        let mut h = Hand::new();
        press(&mut h, VK_S, false);
        assert_eq!(press(&mut h, VK_S, true), Act::Pass);
        press(&mut h, VK_A, false);
        assert_eq!(h.down(VK_A.0 as u32, true, false, false), Act::Pass);
    }

    #[test]
    fn big_letters_have_big_accents() {
        assert_eq!(options(VK_A.0 as u32, true), ['Á', 'Ã', 'À', 'Â', 'ª', 'Ä', 'Å', 'Æ']);
        assert_eq!(options(VK_C.0 as u32, true), ['Ç']);
        assert!(options(VK_NUMPAD1.0 as u32, false).is_empty());
        assert!(LETTERS.iter().all(|l| l.1.chars().count() <= MOST));
    }

    #[test]
    fn it_stays_in_the_monitor() {
        let s = Screen { at: (1920, 0), size: (1920, 1080), scale: 1.5 };
        let text = |x: i32, y: i32| RECT { left: x, top: y, right: x + 1, bottom: y + 20 };
        let (_, y) = place(&s, &text(2500, 500), 6);
        assert!(y + (SIZE.1 * 1.5) as i32 <= 500, "over the text");
        assert!(place(&s, &text(2500, 10), 6).1 >= 30, "under it, at the top");
        assert_eq!(place(&s, &text(1921, 500), 6).0, 1920);
        assert!(place(&s, &text(3839, 500), 6).0 + (wide(6) * 1.5) as i32 <= 3840);
        assert!(has(&s, &text(1920, 0)) && !has(&s, &text(1919, 0)));
    }

    #[test]
    fn shows_one_for_each_letter() {
        let screen = Screen { at: (0, 0), size: (1920, 1080), scale: 1.0 };
        let spec = AppSpec::<Accents> { poll: Some(poll), ..AppSpec::without_init("accents", SIZE, view) };
        let mut rt: Runtime<Accents> = App::new(spec).with_state(Accents::new(Default::default(), screen)).headless_runtime(SIZE, Env::default());
        let mut turn = |shown: Option<Vec<char>>| {
            rt.update(move |s, tx| {
                s.feed.set(shown.map(|letters| Shown { at: RECT { left: 300, top: 300, right: 301, bottom: 320 }, letters, picked: None }));
                tx.request_poll();
            });
            (0..40).for_each(|_| { rt.frame(1.0 / 60.0); });
            (0..MOST).filter_map(|i| at(&rt, &format!("accent-{i}"))).collect::<Vec<_>>()
        };
        let all = turn(Some(options(VK_A.0 as u32, false)));
        assert_eq!(all.len(), 8);
        assert!(all.iter().all(|r| r[0] >= 0.0 && r[0] + r[2] <= SIZE.0 && r[1] + r[3] <= SIZE.1), "{all:?}");
        assert_eq!(turn(Some(options(VK_C.0 as u32, false))).len(), 1);
        assert!(turn(None).is_empty());
    }
}
