//! The shortcuts of the windows. They are in `keys.txt`, for who likes files, and `/config` changes
//! the same file (`shortcuts.rs`): only the keys of a line, everything else in it stays as it is.
//! Saved by any program, it counts right away.
use crate::lang::{Tr, tr};
use crate::tiler;
use crate::tree::{Dir, Id, Layout, State};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

// ---- What the keys do ----

#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Focus(Dir),
    Move(Dir),
    /// The whole workspace, to another monitor
    Monitor(Dir),
    Width(f32),
    Height(f32),
    Space(usize),
    Send(usize),
    Layout(Layout),
    Next(i32),
    Last,
    Toggle(State),
    Cycle,
    Promote,
    Close,
    Pause,
    Redraw,
    Reload,
    Mode(String),
    Off,
    /// Mutes the microphone, or opens it
    Mic,
    /// What each program uses (`charts.rs`)
    Programs,
    /// The notifications that came before (`notices.rs`)
    Notices,
    /// What is being said, on the screen (`captions.rs`)
    Captions,
    /// The mixer over the whole screen (`lava.rs`)
    Mixer,
    Run(String),
    /// Of the screen (`shot.rs`), and not of the windows
    Shot,
    /// A video of the screen, with the microphone or not (`record.rs`). Again, it stops
    Record(bool),
    /// Goes to a window, wherever it is
    Reach(Id),
}

impl Do {
    fn read(text: &str) -> Option<Do> {
        let (name, rest) = text.trim().split_once(' ').map_or((text.trim(), ""), |(a, b)| (a, b.trim()));
        let dir = || Some(match rest { "left" => Dir::Left, "right" => Dir::Right, "up" => Dir::Up, "down" => Dir::Down, _ => return None });
        let by = || rest.parse::<f32>().ok().filter(|n| n.abs() <= 100.0);
        let space = || rest.parse::<usize>().ok().filter(|n| (1..=crate::tree::SPACES).contains(n)).map(|n| n - 1);
        let alone = |d: Do| rest.is_empty().then_some(d);
        match name {
            "focus" => dir().map(Do::Focus),
            "move" => dir().map(Do::Move),
            "monitor" => dir().map(Do::Monitor),
            "width" => by().map(Do::Width),
            "height" => by().map(Do::Height),
            "space" => space().map(Do::Space),
            "send" => space().map(Do::Send),
            "layout" => Layout::read(rest).map(Do::Layout),
            "next" => alone(Do::Next(1)),
            "previous" => alone(Do::Next(-1)),
            "last" => alone(Do::Last),
            "max" => alone(Do::Toggle(State::Max)),
            "full" => alone(Do::Toggle(State::Full)),
            "float" => alone(Do::Toggle(State::Float)),
            "min" => alone(Do::Toggle(State::Min)),
            "cycle" => alone(Do::Cycle),
            "promote" => alone(Do::Promote),
            "close" => alone(Do::Close),
            "pause" => alone(Do::Pause),
            "redraw" => alone(Do::Redraw),
            "reload" => alone(Do::Reload),
            "off" => alone(Do::Off),
            "mic" => alone(Do::Mic),
            "programs" => alone(Do::Programs),
            "notices" => alone(Do::Notices),
            "captions" => alone(Do::Captions),
            "mixer" => alone(Do::Mixer),
            "shot" => alone(Do::Shot),
            "record" => match rest { "" => Some(Do::Record(false)), "mic" => Some(Do::Record(true)), _ => None },
            "mode" => Some(Do::Mode(rest.into())),
            "run" => (!rest.is_empty()).then(|| Do::Run(rest.into())),
            _ => None,
        }
    }

    /// Whether holding the key does it again and again
    pub fn repeats(&self) -> bool {
        matches!(self, Do::Focus(_) | Do::Width(_) | Do::Height(_) | Do::Next(_))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub name: String,
    /// Where it counts. Empty: always, but for the time of another mode
    pub mode: String,
    pub mods: u32,
    pub code: u32,
    pub what: Do,
}

// ---- Their names ----

const MODS: [(&str, HOT_KEY_MODIFIERS); 4] = [("ctrl", MOD_CONTROL), ("alt", MOD_ALT), ("shift", MOD_SHIFT), ("win", MOD_WIN)];
/// Beside the letters, the digits, `f1` to `f24` and `num0` to `num9`
const NAMES: [(&str, VIRTUAL_KEY); 19] = [
    ("left", VK_LEFT), ("right", VK_RIGHT), ("up", VK_UP), ("down", VK_DOWN), ("enter", VK_RETURN), ("escape", VK_ESCAPE), ("space", VK_SPACE), ("tab", VK_TAB),
    ("home", VK_HOME), ("end", VK_END), ("pageup", VK_PRIOR), ("pagedown", VK_NEXT), ("delete", VK_DELETE), ("insert", VK_INSERT), ("backspace", VK_BACK),
    ("comma", VK_OEM_COMMA), ("period", VK_OEM_PERIOD), ("minus", VK_OEM_MINUS), ("equal", VK_OEM_PLUS),
];

/// "alt+shift+h" as Windows wants it
pub fn key(text: &str) -> Option<(u32, u32)> {
    let mut mods = 0;
    let mut parts: Vec<&str> = text.split('+').collect();
    let last = parts.pop()?;
    for p in parts {
        mods |= MODS.iter().find(|m| m.0 == p)?.1.0;
    }
    let number = |start: &str, all: std::ops::RangeInclusive<u16>| last.strip_prefix(start)?.parse::<u16>().ok().filter(|n| all.contains(n));
    let code = match last.as_bytes() {
        [c] if c.is_ascii_alphanumeric() => c.to_ascii_uppercase() as u16,
        _ => NAMES.iter().find(|n| n.0 == last).map(|n| n.1.0).or_else(|| Some(VK_F1.0 + number("f", 1..=24)? - 1)).or_else(|| Some(VK_NUMPAD0.0 + number("num", 0..=9)?))?,
    };
    Some((mods, code as u32))
}

/// The other way. Not every key has a name
pub fn name(mods: u32, code: u32) -> Option<String> {
    let at = |first: VIRTUAL_KEY, last: VIRTUAL_KEY| (first.0 as u32..=last.0 as u32).contains(&code).then(|| code - first.0 as u32);
    let last = match u8::try_from(code) {
        Ok(c) if c.is_ascii_digit() || c.is_ascii_uppercase() => (c.to_ascii_lowercase() as char).to_string(),
        _ => NAMES.iter().find(|n| n.1.0 as u32 == code).map(|n| n.0.to_string())
            .or_else(|| at(VK_F1, VK_F24).map(|n| format!("f{}", n + 1))).or_else(|| at(VK_NUMPAD0, VK_NUMPAD9).map(|n| format!("num{n}")))?,
    };
    Some(MODS.iter().filter(|m| mods & m.1.0 != 0).map(|m| m.0).chain([last.as_str()]).collect::<Vec<_>>().join("+"))
}

// ---- The file ----

/// One that does something. Without keys it only waits for them
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Which one in the file
    pub at: usize,
    pub names: Vec<String>,
    pub mode: String,
    pub what: Do,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    text: String,
    pub keys: Vec<Key>,
    pub lines: Vec<Line>,
    /// The first that makes no sense, counted from 1
    pub wrong: Option<usize>,
}

pub fn read(text: &str) -> File {
    let mut out = File { text: text.into(), ..Default::default() };
    let mut mode = String::new();
    for (at, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            mode = name.trim().into();
            continue;
        }
        let read = || {
            let (names, what) = line.split_once('=')?;
            let what = Do::read(what)?;
            let one = |name: &str| key(name).map(|(mods, code)| Key { name: name.into(), mode: mode.clone(), mods, code, what: what.clone() });
            Some((names.split_whitespace().map(one).collect::<Option<Vec<_>>>()?, what))
        };
        match read() {
            Some((keys, what)) => {
                out.lines.push(Line { at, names: keys.iter().map(|k| k.name.clone()).collect(), mode: mode.clone(), what });
                out.keys.extend(keys);
            }
            None => out.wrong = out.wrong.or(Some(at + 1)),
        }
    }
    out
}

/// The text with other keys in some of the lines
fn write(text: &str, changes: &[(usize, Vec<String>)]) -> String {
    let one = |(at, line): (usize, &str)| {
        let Some((_, names)) = changes.iter().find(|c| c.0 == at) else { return line.to_string() };
        let Some(equal) = line.find('=') else { return line.to_string() };
        let start = &line[..line.len() - line.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}').len()];
        // Before the keys, and not the space that was after them
        let start = if start.len() > equal { "" } else { start };
        let space = if names.is_empty() { "" } else { " " };
        format!("{start}{}{space}{}", names.join(" "), &line[equal..])
    };
    text.split_inclusive('\n').enumerate().map(one).collect()
}

pub fn path() -> PathBuf {
    let (dir, old) = (crate::folder(), r"metal\keys.txt");
    dir.join(if dir.join(old).exists() { old } else { "keys.txt" })
}

/// The file of who has none yet. The keys are the same, and only what explains them changes
const FIRST: Tr = Tr(include_str!("keys.txt"), include_str!("keys.en.txt"));

fn read_file(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(FIRST.now().into()),
        other => other.map_err(|e| e.to_string()),
    }
}

/// What had Alt+Shift+S before the screenshots, exactly as it came
const OLD: &str = "alt+shift+s = monitor down";

/// A file from before the screenshots, with them. `None` if it already has them. The old line gives
/// its keys away, if nobody changed it. Someone who did something else with the keys keeps them, and
/// finds the action without any in `/config`
fn with_shot(text: &str) -> Option<String> {
    let file = read(text);
    if file.lines.iter().any(|l| l.what == Do::Shot) {
        return None;
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let is_free = |name: &&str| !file.keys.iter().any(|k| k.mode.is_empty() && Some((k.mods, k.code)) == key(name));
    let old = file.lines.iter().find(|l| l.mode.is_empty() && lines[l.at].trim_start_matches('\u{feff}').trim_end() == OLD);
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let (text, at) = match old {
        Some(l) => {
            let other = ["alt+shift+x", "alt+shift+z", "alt+shift+c", "alt+shift+v"].into_iter().find(is_free);
            (write(text, &[(l.at, other.map(String::from).into_iter().collect())]), l.at + 1)
        }
        // Before the modes: it is for always
        None => (text.into(), lines.iter().position(|l| l.trim().starts_with('[')).unwrap_or(lines.len())),
    };
    let name = if old.is_some() || is_free(&"alt+shift+s") { "alt+shift+s = shot" } else { "= shot" };
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    let start = lines[..at].concat();
    let gap = if start.is_empty() || start.ends_with('\n') { "" } else { end };
    Some(format!("{start}{gap}{name}{end}{}", lines.split_off(at).concat()))
}

/// What had Alt+K before the charts, exactly as it came
const UP: &str = "alt+k alt+up = focus up";

/// The same for the charts of the processes: Alt+K is theirs, and the focus still goes up with the arrow
fn with_programs(text: &str) -> Option<String> {
    let file = read(text);
    if file.lines.iter().any(|l| l.what == Do::Programs) {
        return None;
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let old = file.lines.iter().find(|l| l.mode.is_empty() && lines[l.at].trim_start_matches('\u{feff}').trim_end() == UP);
    let text = old.map_or(text.into(), |l| write(text, &[(l.at, vec!["alt+up".into()])]));
    let taken = old.is_none() && file.keys.iter().any(|k| k.mode.is_empty() && Some((k.mods, k.code)) == key("alt+k"));
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    // Before the modes: it is for always
    let mut start: Vec<&str> = text.split_inclusive('\n').collect();
    let rest = start.split_off(start.iter().position(|l| l.trim().starts_with('[')).unwrap_or(start.len())).concat();
    let start = start.concat();
    let gap = if start.is_empty() || start.ends_with('\n') { "" } else { end };
    Some(format!("{start}{gap}{}{end}{rest}", if taken { "= programs" } else { "alt+k = programs" }))
}

/// The same for the recorder. Someone who did something else with its keys keeps them
fn with_record(text: &str) -> Option<String> {
    let file = read(text);
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut new = String::new();
    for (what, name, action) in [(Do::Record(false), "alt+shift+g", "record"), (Do::Record(true), "alt+shift+m", "record mic")] {
        if !file.lines.iter().any(|l| l.what == what) {
            let taken = file.keys.iter().any(|k| k.mode.is_empty() && Some((k.mods, k.code)) == key(name));
            new += &if taken { format!("= {action}{end}") } else { format!("{name} = {action}{end}") };
        }
    }
    if new.is_empty() {
        return None;
    }
    // Before the modes: it is for always
    let mut start: Vec<&str> = text.split_inclusive('\n').collect();
    let rest = start.split_off(start.iter().position(|l| l.trim().starts_with('[')).unwrap_or(start.len())).concat();
    let start = start.concat();
    let gap = if start.is_empty() || start.ends_with('\n') { "" } else { end };
    Some(format!("{start}{gap}{new}{rest}"))
}

/// The same for the notifications. Of the two keys, somebody may already use one
fn with_notices(text: &str) -> Option<String> {
    let file = read(text);
    if file.lines.iter().any(|l| l.what == Do::Notices) {
        return None;
    }
    let is_free = |name: &&str| !file.keys.iter().any(|k| k.mode.is_empty() && Some((k.mods, k.code)) == key(name));
    let free: String = ["alt+n", "win+a"].into_iter().filter(is_free).map(|n| format!("{n} ")).collect();
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    // Before the modes: it is for always
    let mut start: Vec<&str> = text.split_inclusive('\n').collect();
    let rest = start.split_off(start.iter().position(|l| l.trim().starts_with('[')).unwrap_or(start.len())).concat();
    let start = start.concat();
    let gap = if start.is_empty() || start.ends_with('\n') { "" } else { end };
    Some(format!("{start}{gap}{free}= notices{end}{rest}"))
}

/// The same for the captions
fn with_captions(text: &str) -> Option<String> {
    with_one(text, Do::Captions, "alt+shift+t", "captions")
}

/// The same for the mixer
fn with_mixer(text: &str) -> Option<String> {
    with_one(text, Do::Mixer, "alt+v", "mixer")
}

/// An action with one key, or without any if somebody uses it
fn with_one(text: &str, what: Do, name: &str, action: &str) -> Option<String> {
    let file = read(text);
    if file.lines.iter().any(|l| l.what == what) {
        return None;
    }
    let taken = file.keys.iter().any(|k| k.mode.is_empty() && Some((k.mods, k.code)) == key(name));
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    // Before the modes: it is for always
    let mut start: Vec<&str> = text.split_inclusive('\n').collect();
    let rest = start.split_off(start.iter().position(|l| l.trim().starts_with('[')).unwrap_or(start.len())).concat();
    let start = start.concat();
    let gap = if start.is_empty() || start.ends_with('\n') { "" } else { end };
    let line = if taken { format!("= {action}") } else { format!("{name} = {action}") };
    Some(format!("{start}{gap}{line}{end}{rest}"))
}

/// Once for each computer: `mark` is there from then on, and who takes the action out stays without it
fn renew_file(path: &Path, mark: &Path, with: fn(&str) -> Option<String>) {
    if mark.exists() {
        return;
    }
    // Who has no file has the one that comes with Metal
    let Ok(text) = std::fs::read_to_string(path) else { return };
    let done = match with(&text) {
        Some(new) => std::fs::write(path, new).is_ok(),
        None => true,
    };
    if done {
        let _ = mark.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(mark, "");
    }
}

/// Before anybody reads the file. Only the Metal in use does it, and never the one that draws pictures
pub fn renew() {
    renew_file(&path(), &crate::local().join("keys-shot"), with_shot);
    renew_file(&path(), &crate::local().join("keys-programs"), with_programs);
    renew_file(&path(), &crate::local().join("keys-record"), with_record);
    renew_file(&path(), &crate::local().join("keys-notices"), with_notices);
    renew_file(&path(), &crate::local().join("keys-captions"), with_captions);
    renew_file(&path(), &crate::local().join("keys-mixer"), with_mixer);
}

struct Known {
    /// `None` leaves the disk alone
    path: Option<PathBuf>,
    file: Arc<File>,
    /// When it was saved
    at: Option<SystemTime>,
}

#[cfg(not(test))]
fn with<T>(f: impl FnOnce(&mut Known) -> T) -> T {
    static NOW: OnceLock<Mutex<Known>> = OnceLock::new();
    let start = || {
        let (path, at) = (path(), saved_at(&path()));
        let text = read_file(&path).unwrap_or_else(|_| FIRST.now().into());
        Mutex::new(Known { path: Some(path), file: Arc::new(read(&text)), at })
    };
    f(&mut NOW.get_or_init(start).lock().unwrap())
}

/// Tests run at the same time, and each has its own, in no file
#[cfg(test)]
fn with<T>(f: impl FnOnce(&mut Known) -> T) -> T {
    thread_local!(static NOW: RefCell<Known> = RefCell::new(Known { path: None, file: Arc::new(read(FIRST.0)), at: None }));
    NOW.with(|now| f(&mut now.borrow_mut()))
}

pub fn now() -> Arc<File> {
    with(|k| k.file.clone())
}

/// Goes up with each change
static VERSION: AtomicU64 = AtomicU64::new(0);

pub fn version() -> u64 {
    VERSION.load(Ordering::Acquire)
}

fn saved_at(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// They count from now on
fn changed() {
    VERSION.fetch_add(1, Ordering::Release);
    crate::shot::rebind();
    if tiler::on() {
        tiler::tell(Do::Reload);
    }
}

/// Whether another program has saved the file. Cheap: it asks for the date, twice a second
pub fn look() {
    let new = with(|k| {
        let Some(path) = &k.path else { return false };
        let at = saved_at(path);
        if at == k.at {
            return false;
        }
        // Some editors empty it before they write
        let Ok(text) = read_file(path) else { return false };
        if text.is_empty() {
            return false;
        }
        k.at = at;
        let new = text != k.file.text;
        if new {
            k.file = Arc::new(read(&text));
        }
        new
    });
    if new {
        changed();
    }
}

/// Other keys for some lines of `old`, which is what was on the screen
pub fn save(old: &File, changes: &[(usize, Vec<String>)]) -> Result<(), String> {
    let done = with(|k| {
        let mut text = write(&old.text, changes);
        let mut done = true;
        if let Some(path) = &k.path {
            let there = read_file(path)?;
            // Still in no file, and the language changed since it was read
            let none = |text: &String| [FIRST.0, FIRST.1].contains(&text.as_str());
            done = there == old.text || none(&there) && none(&old.text);
            if done {
                std::fs::write(path, &text).map_err(|e| e.to_string())?;
            } else {
                text = there;
            }
            k.at = saved_at(path);
        }
        k.file = Arc::new(read(&text));
        Ok::<_, String>(done)
    });
    let done = done?;
    changed();
    if done { Ok(()) } else { Err(tr("O arquivo mudou enquanto isso. Tente de novo", "The file changed meanwhile. Try again").into()) }
}

// ---- The keyboard ----

fn down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) as u16 & 0x8000 != 0 }
}

/// The ones being held
pub fn mods() -> u32 {
    [(VK_MENU, MOD_ALT), (VK_SHIFT, MOD_SHIFT), (VK_CONTROL, MOD_CONTROL), (VK_LWIN, MOD_WIN), (VK_RWIN, MOD_WIN)].iter().filter(|(k, _)| down(*k)).fold(0, |all, (_, m)| all | m.0)
}

/// Means nothing to any program
const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xe8);

/// Presses these, one after the other and with nothing between them, for who hears the keyboard. It can't do it by
/// itself: Metal hears it in more than one place, what is pressed goes by all of them, and one would wait for another
/// that waits for it. Windows gives up after 0.3 s for each key, and then never calls that one again
pub fn press(all: Vec<INPUT>) {
    static HAND: OnceLock<Mutex<Sender<Vec<INPUT>>>> = OnceLock::new();
    let start = || {
        let (send, asked) = channel::<Vec<INPUT>>();
        std::thread::spawn(move || asked.iter().for_each(|all| { unsafe { SendInput(&all, size_of::<INPUT>() as i32) }; }));
        Mutex::new(send)
    };
    let _ = HAND.get_or_init(start).lock().unwrap_or_else(|e| e.into_inner()).send(all);
}

/// Alt alone opens the menu of a window, and Win the one of Windows. When the key that came with
/// them was held back, they need another one
pub fn not_alone() {
    let nothing = |up| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: NOTHING, dwFlags: up, ..Default::default() } } };
    press(vec![nothing(KEYBD_EVENT_FLAGS(0)), nothing(KEYEVENTF_KEYUP)]);
}

/// Waits for one combination, which no other program gets, not even the one that has it as its
/// shortcut. Hears the keyboard only until then, or until this is dropped
pub struct Catch(u32);

type Tell = Box<dyn FnOnce(u32, u32)>;
thread_local!(static WAITS: RefCell<(Option<Tell>, u32)> = const { RefCell::new((None, 0)) });
const ENOUGH: u32 = WM_APP + 1;

impl Catch {
    pub fn new(tell: impl FnOnce(u32, u32) + Send + 'static) -> Option<Catch> {
        let (send, ready) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            WAITS.with(|w| w.borrow_mut().0 = Some(Box::new(tell)));
            let mut m = MSG::default();
            let _ = PeekMessageW(&mut m, None, WM_USER, WM_USER, PM_NOREMOVE);
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(caught), None, 0);
            let _ = send.send(hook.is_ok().then(|| GetCurrentThreadId()));
            let Ok(hook) = hook else { return };
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                match m.message {
                    // While it is held it would already do what it was given to do
                    ENOUGH if WAITS.with(|w| w.borrow().1 != 0) => { SetTimer(None, 0, 2000, None); }
                    ENOUGH | WM_TIMER => break,
                    _ => {}
                }
            }
            let _ = UnhookWindowsHookEx(hook);
        });
        ready.recv().ok().flatten().map(Catch)
    }
}

impl Drop for Catch {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.0, ENOUGH, WPARAM(0), LPARAM(0)) };
    }
}

fn is_mod(code: u32) -> bool {
    [VK_SHIFT, VK_LSHIFT, VK_RSHIFT, VK_CONTROL, VK_LCONTROL, VK_RCONTROL, VK_MENU, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN, VK_CAPITAL, NOTHING].iter().any(|k| k.0 as u32 == code)
}

unsafe extern "system" fn caught(code: i32, what: WPARAM, about: LPARAM) -> LRESULT {
    let pass = || unsafe { CallNextHookEx(None, code, what, about) };
    if code != HC_ACTION as i32 {
        return pass();
    }
    let key = unsafe { (*(about.0 as *const KBDLLHOOKSTRUCT)).vkCode };
    if is_mod(key) {
        return pass();
    }
    let press = matches!(what.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let (tell, held) = WAITS.with(|w| {
        let mut w = w.borrow_mut();
        let tell = if press { w.0.take() } else { None };
        if tell.is_some() {
            w.1 = key;
        }
        (tell, w.1)
    });
    if held != key {
        return pass();
    }
    if let Some(tell) = tell {
        let mods = mods();
        if mods != 0 {
            not_alone();
        }
        tell(mods, key);
    } else if !press {
        unsafe { PostQuitMessage(0) };
    }
    LRESULT(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How `trial.rs` and the tests want them
    fn read_keys(text: &str) -> (Vec<Key>, Option<usize>) {
        let f = read(text);
        (f.keys, f.wrong)
    }

    #[test]
    fn the_keys_make_sense() {
        let (keys, wrong) = read_keys(include_str!("keys.txt"));
        assert_eq!(wrong, None);
        let what = |mode: &str, name: &str| keys.iter().find(|k| k.mode == mode && k.name == name).map(|k| k.what.clone());
        assert_eq!(what("", "alt+t"), Some(Do::Toggle(State::Max)));
        assert_eq!(what("", "alt+9"), Some(Do::Space(8)));
        assert_eq!(what("", "alt+win+2"), Some(Do::Layout(Layout::Main)));
        assert_eq!(what("resize", "enter"), Some(Do::Mode(String::new())));
        assert_eq!(what("", "alt+enter"), Some(Do::Run("wt".into())));
        assert_eq!(read(r#"alt+x = run wt -p "Two words""#).keys[0].what, Do::Run("wt -p \"Two words\"".into()));
        // None twice, and the way out of each mode is there
        for (i, k) in keys.iter().enumerate() {
            assert!(!keys[..i].iter().any(|o| (o.mods, o.code, &o.mode) == (k.mods, k.code, &k.mode)), "{}", k.name);
            if let Do::Mode(m) = &k.what && !m.is_empty() {
                assert!(keys.iter().any(|k| k.mode == *m && k.what == Do::Mode(String::new())), "{m}");
            }
        }
        assert_eq!(key("alt+shift+h"), Some((MOD_ALT.0 | MOD_SHIFT.0, 'H' as u32)));
        assert_eq!((key("f24"), key("alt+f")), (Some((0, VK_F24.0 as u32)), Some((MOD_ALT.0, 'F' as u32))));
        for bad in ["alt+h = focus north", "alt+x", "hyper+x = max", "alt+0 = space 10", "alt+x = layout", "alt+x = layout spiral", "alt+f99 = max", "alt+x = max 3"] {
            assert_eq!(read_keys(&format!("# ok\n{bad}\nalt+z = max")).1, Some(2), "{bad}");
        }
    }

    #[test]
    fn a_name_is_the_same_both_ways() {
        let all = read(include_str!("keys.txt")).keys;
        for k in all.iter().map(|k| k.name.as_str()).chain(["ctrl+alt+shift+win+f24", "win+num7", "alt+comma", "alt+equal"]) {
            let (mods, code) = key(k).unwrap();
            assert_eq!(name(mods, code).as_deref(), Some(k));
        }
        assert_eq!((name(0, VK_VOLUME_UP.0 as u32), key("num10"), key("f0"), key("")), (None, None, None, None));
    }

    #[test]
    fn only_the_keys_of_the_line_change() {
        let text = "\u{feff}# top = x\r\n\r\nalt+t = max   \r\n  alt+h alt+left=focus left\r\n[resize]\r\nenter = mode";
        let old = read(text);
        assert_eq!(old.lines.iter().map(|l| l.at).collect::<Vec<_>>(), [2, 3, 5]);
        let new = write(text, &[(2, vec![]), (3, vec!["alt+x".into(), "alt+left".into()])]);
        assert_eq!(new, "\u{feff}# top = x\r\n\r\n= max   \r\n  alt+x alt+left =focus left\r\n[resize]\r\nenter = mode");
        // Without keys it is still there, to be given others
        let empty = read(&new);
        assert_eq!((empty.wrong, empty.lines.len(), empty.lines[0].names.len()), (None, 3, 0));
        assert_eq!(write(&new, &[(2, vec!["alt+t".into()]), (3, vec!["alt+h".into(), "alt+left".into()])]), text.replace("left=", "left ="));
        assert_eq!(write(text, &[]), text);
        // In the very first line too
        assert_eq!(write("\u{feff}alt+t = max", &[(0, vec!["alt+y".into()])]), "\u{feff}alt+y = max");
        assert_eq!(write("= max", &[(0, vec!["alt+y".into()])]), "alt+y = max");
    }

    #[test]
    fn the_file_and_the_panel_change_the_same_thing() {
        let path = std::env::temp_dir().join(format!("metal-keys-{}.txt", std::process::id()));
        std::fs::write(&path, "# mine\r\nalt+t = max\r\n").unwrap();
        with(|k| (k.path, k.at) = (Some(path.clone()), None));
        look();
        assert_eq!(now().keys.len(), 1);
        save(&now(), &[(1, vec!["alt+y".into()])]).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "# mine\r\nalt+y = max\r\n");
        // Another program saves it while the panel is open: nothing of that is lost
        let old = now();
        std::fs::write(&path, "alt+z = full\nalt+y = max\n").unwrap();
        assert!(save(&old, &[(1, vec!["alt+x".into()])]).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "alt+z = full\nalt+y = max\n");
        assert_eq!(now().keys[0].name, "alt+z");
        // And half of it is not all of it
        with(|k| k.at = None);
        std::fs::write(&path, "").unwrap();
        look();
        assert_eq!(now().keys.len(), 2);
        std::fs::remove_file(&path).unwrap();
        save(&now(), &[]).unwrap_err();
    }

    #[test]
    fn old_files_get_the_screenshots() {
        let what = |text: &str, name: &str| read(text).keys.iter().find(|k| k.name == name && k.mode.is_empty()).map(|k| k.what.clone());
        // Only that line is another one, and the rest stays as it is, to the last byte
        let old = "\u{feff}# mine\r\nalt+shift+d = monitor up\r\nalt+shift+s = monitor down\r\n\r\n# end\r\n[resize]\r\nenter = mode\r\n";
        let new = with_shot(old).unwrap();
        assert_eq!(new, old.replace("alt+shift+s = monitor down\r\n", "alt+shift+x = monitor down\r\nalt+shift+s = shot\r\n"));
        assert_eq!((with_shot(&new), read(&new).wrong), (None, None));
        // The one that came before: the same as the one that comes now, but for the order
        let before = include_str!("keys.txt").replace("alt+shift+s = shot\n", "").replace("alt+shift+x = monitor down", OLD);
        let new = with_shot(&before).unwrap();
        let sorted = |text: &str| { let mut l: Vec<String> = text.lines().map(String::from).collect(); l.sort(); l };
        assert_eq!(sorted(&new), sorted(include_str!("keys.txt")));
        // Keys that somebody already uses are not taken
        let new = with_shot("alt+shift+x = close\nalt+shift+s = monitor down").unwrap();
        assert_eq!(new, "alt+shift+x = close\nalt+shift+z = monitor down\nalt+shift+s = shot\n");
        for own in ["alt+shift+s = max\n", "alt+shift+s alt+x = monitor down\n", "shift+alt+s = max\n"] {
            let new = with_shot(&format!("{own}[resize]\nenter = mode\n")).unwrap();
            assert_eq!(new, format!("{own}= shot\n[resize]\nenter = mode\n"));
        }
        // They were free
        assert_eq!(what(&with_shot("alt+t = max").unwrap(), "alt+shift+s"), Some(Do::Shot));
        assert_eq!(with_shot("[resize]\nalt+shift+s = max\n").unwrap(), "alt+shift+s = shot\n[resize]\nalt+shift+s = max\n");
    }

    #[test]
    fn old_files_get_the_charts() {
        let old = "\u{feff}# mine\r\nalt+k alt+up = focus up\r\n\r\n[resize]\r\nk up = height +2\r\n";
        let new = with_programs(old).unwrap();
        assert_eq!(new, "\u{feff}# mine\r\nalt+up = focus up\r\n\r\nalt+k = programs\r\n[resize]\r\nk up = height +2\r\n");
        assert_eq!((with_programs(&new), read(&new).wrong), (None, None));
        // Who gave the key something else keeps it, and who has it free gets it
        assert_eq!(with_programs("alt+k = max").unwrap(), "alt+k = max\n= programs\n");
        assert_eq!(with_programs("alt+t = max\n").unwrap(), "alt+t = max\nalt+k = programs\n");
        assert_eq!((with_programs(FIRST.0), with_programs(FIRST.1)), (None, None));
    }

    #[test]
    fn old_files_get_the_recorder() {
        let new = with_record("alt+t = max\r\n[resize]\r\nh = width -2\r\n").unwrap();
        assert_eq!(new, "alt+t = max\r\nalt+shift+g = record\r\nalt+shift+m = record mic\r\n[resize]\r\nh = width -2\r\n");
        assert_eq!((with_record(&new), read(&new).wrong), (None, None));
        // Who gave a key something else keeps it, and only what is missing comes
        assert_eq!(with_record("alt+shift+g = max").unwrap(), "alt+shift+g = max\n= record\nalt+shift+m = record mic\n");
        assert_eq!(with_record("alt+x = record\n").unwrap(), "alt+x = record\nalt+shift+m = record mic\n");
        assert_eq!((with_record(FIRST.0), with_record(FIRST.1)), (None, None));
    }

    #[test]
    fn old_files_get_the_notifications() {
        let new = with_notices("alt+t = max\r\n[resize]\r\nh = width -2\r\n").unwrap();
        assert_eq!(new, "alt+t = max\r\nalt+n win+a = notices\r\n[resize]\r\nh = width -2\r\n");
        assert_eq!((with_notices(&new), read(&new).wrong), (None, None));
        assert_eq!(with_notices("alt+n = max").unwrap(), "alt+n = max\nwin+a = notices\n");
        assert_eq!(with_notices("win+a alt+n = max\n").unwrap(), "win+a alt+n = max\n= notices\n");
        assert_eq!((with_notices(FIRST.0), with_notices(FIRST.1)), (None, None));
    }

    #[test]
    fn old_files_get_the_captions() {
        let new = with_captions("alt+t = max\r\n[resize]\r\nh = width -2\r\n").unwrap();
        assert_eq!(new, "alt+t = max\r\nalt+shift+t = captions\r\n[resize]\r\nh = width -2\r\n");
        assert_eq!((with_captions(&new), read(&new).wrong), (None, None));
        assert_eq!(with_captions("alt+shift+t = max").unwrap(), "alt+shift+t = max\n= captions\n");
        assert_eq!((with_captions(FIRST.0), with_captions(FIRST.1)), (None, None));
    }

    #[test]
    fn old_files_get_the_mixer() {
        let new = with_mixer("alt+t = max\n[resize]\nh = width -2\n").unwrap();
        assert_eq!(new, "alt+t = max\nalt+v = mixer\n[resize]\nh = width -2\n");
        assert_eq!((with_mixer(&new), read(&new).wrong), (None, None));
        assert_eq!(with_mixer("alt+v = max").unwrap(), "alt+v = max\n= mixer\n");
        assert_eq!((with_mixer(FIRST.0), with_mixer(FIRST.1)), (None, None));
    }

    #[test]
    fn they_get_them_only_once() {
        let dir = std::env::temp_dir().join(format!("metal-renew-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (path, mark) = (dir.join("keys.txt"), dir.join("Metal").join("keys-shot"));
        renew_file(&path, &mark, with_shot);
        assert!(!path.exists() && !mark.exists(), "there was nothing to change");
        std::fs::write(&path, format!("{OLD}\n")).unwrap();
        renew_file(&path, &mark, with_shot);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "alt+shift+x = monitor down\nalt+shift+s = shot\n");
        // Who does not want it takes it out, and it does not come back
        std::fs::write(&path, format!("{OLD}\n")).unwrap();
        renew_file(&path, &mark, with_shot);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), format!("{OLD}\n"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Presses keys for real: `cargo test catches -- --ignored`
    #[test]
    #[ignore]
    fn catches_before_the_others() {
        use std::time::Duration;
        let press = |keys: &[VIRTUAL_KEY], up: bool| {
            let one = |k: &VIRTUAL_KEY| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *k, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
            unsafe { SendInput(&keys.iter().map(one).collect::<Vec<_>>(), size_of::<INPUT>() as i32) };
            std::thread::sleep(Duration::from_millis(30));
        };
        let hotkey = || unsafe {
            std::thread::sleep(Duration::from_millis(100));
            let mut m = MSG::default();
            PeekMessageW(&mut m, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE).as_bool()
        };
        let all = MOD_CONTROL | MOD_ALT | MOD_SHIFT;
        let held = [VK_CONTROL, VK_SHIFT, VK_MENU];
        unsafe { RegisterHotKey(None, 1, all, VK_F23.0 as u32).unwrap() };
        let (send, got) = std::sync::mpsc::channel();
        let catch = Catch::new(move |mods, code| { let _ = send.send((mods, code)); }).unwrap();
        press(&held, false);
        press(&[VK_F23], false);
        let first = got.recv_timeout(Duration::from_secs(1));
        // What it was given counts at once, but not for who still holds it
        drop(catch);
        press(&[VK_F23], false);
        let early = hotkey();
        press(&[VK_F23], true);
        std::thread::sleep(Duration::from_millis(50));
        press(&[VK_F23], false);
        press(&[VK_F23], true);
        let late = hotkey();
        press(&held, true);
        let _ = unsafe { UnregisterHotKey(None, 1) };
        assert_eq!((first, early, late), (Ok((all.0, VK_F23.0 as u32)), false, true));
    }

    /// Only the comments are others
    #[test]
    fn the_first_file_does_the_same_in_both_languages() {
        let keys = |text: &str| read(text).keys.into_iter().map(|k| (k.mode, k.name, k.what)).collect::<Vec<_>>();
        assert_eq!((keys(FIRST.0), read(FIRST.1).wrong), (keys(FIRST.1), None));
        assert_eq!((with_shot(FIRST.0), with_shot(FIRST.1)), (None, None));
        let before = FIRST.1.replace("alt+shift+s = shot\n", "").replace("alt+shift+x = monitor down", OLD);
        // In another order
        let (new, mut old) = (keys(&with_shot(&before).unwrap()), keys(FIRST.1));
        assert_eq!(new.len(), old.len());
        old.retain(|k| !new.contains(k));
        assert!(old.is_empty(), "{old:?}");
    }
}
