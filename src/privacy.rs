//! Who is using the microphone and the camera, and the mute of the microphone. Windows writes down
//! in the registry when each program starts and stops using them, and tells when that changes, so
//! nobody has to ask it all the time.
//!
//! The camera has no switch here. Windows only asks for permission when a program opens it, and
//! programs of the desktop may get around even that: a switch would say "off" with the camera on.
use crate::lang::tr;
use crate::bar::Bar;
use crate::hub::{Hub, Snap};
use crate::look::*;
use crate::mixer;
use crate::panel::{self, Kind, Panel, button, switch};
use crate::{dock, quick, sys};
use rune::{El, Icon, PointerPress, Tx, col, el, icon, row};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl};
use windows::Win32::Media::Audio::*;
use windows::Win32::Storage::Packaging::Appx::{GetApplicationUserModelId, GetPackageFamilyName};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};
use windows::core::{HSTRING, PCWSTR, PWSTR, implement};

static MIC: Icon = Icon { name: "mic", view: 16.0, body: r#"<path d="M8 1.8a2.2 2.2 0 0 1 2.2 2.2v3.4a2.2 2.2 0 0 1-4.4 0V4A2.2 2.2 0 0 1 8 1.800z" stroke="currentColor" stroke-width="1.2" fill="currentColor"/><path d="M3.400 7.400a4.600 4.600 0 0 0 9.200 0M8 12v2.400" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"# };
static MIC_OFF: Icon = Icon { name: "mic-off", view: 16.0, body: r#"<path d="M5.800 6.200V4A2.200 2.200 0 0 1 10.200 4v3M3.400 7.400a4.600 4.600 0 0 0 7.600 3.400M8 12v2.400M2.400 2.400l11.200 11.200" stroke="currentColor" stroke-width="1.500" stroke-linecap="round" fill="none"/>"# };
static CAMERA: Icon = Icon { name: "camera", view: 16.0, body: r#"<path d="M1.800 4.200h8.400v7.600H1.800zM10.400 8l3.800-2.800v5.600z" stroke="currentColor" stroke-width="1.300" stroke-linejoin="round" fill="currentColor"/>"# };

// ---- What the windows show ----

#[derive(Clone, Debug, Default, PartialEq)]
pub struct User {
    pub name: String,
    pub icon: String,
    /// The path of the program, or its id for one with a package
    pub at: String,
    pub mic: bool,
    pub camera: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub users: Vec<User>,
    /// How many microphones there are, and how many of them are muted
    pub mics: (usize, usize),
    /// The mute has just changed. Without anybody using the microphone nothing else would tell
    pub fresh: bool,
    /// Metal muted them, and not somebody else
    held: bool,
}

impl Look {
    fn mic(&self) -> bool {
        self.users.iter().any(|u| u.mic)
    }

    fn camera(&self) -> bool {
        self.users.iter().any(|u| u.camera)
    }

    /// One that still hears is enough to say no
    fn muted(&self) -> bool {
        self.mics.0 > 0 && self.mics.0 == self.mics.1
    }

    /// "Discord", or "Discord +1"
    fn names(&self, of: impl Fn(&User) -> bool) -> String {
        let mut all = self.users.iter().filter(|u| of(u));
        let first = all.next().map_or(String::new(), |u| u.name.clone());
        match all.count() {
            0 => first,
            n => format!("{first} +{n}"),
        }
    }
}

#[cfg(not(test))]
fn with<T>(f: impl FnOnce(&mut Look) -> T) -> T {
    static NOW: Mutex<Look> = Mutex::new(Look { users: vec![], mics: (0, 0), fresh: false, held: false });
    f(&mut NOW.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Tests run at the same time, and each has its own
#[cfg(test)]
fn with<T>(f: impl FnOnce(&mut Look) -> T) -> T {
    thread_local!(static NOW: std::cell::RefCell<Look> = Default::default());
    NOW.with(|now| f(&mut now.borrow_mut()))
}

pub fn now() -> Look {
    with(|l| l.clone())
}

/// What the bar shows. With the sign turned off, a microphone that Metal muted still has it: without
/// it nobody would know, or could open it again
pub fn seen(sign: bool) -> Look {
    let l = now();
    match sign {
        true => l,
        false if l.held && l.muted() => Look { users: vec![], fresh: true, ..l },
        false => Look::default(),
    }
}

// ---- What the user asks ----

/// A handle, for the thread that watches. Without it there are only pictures
static WAKE: OnceLock<isize> = OnceLock::new();
const MUTE: u8 = 1;
const UNMUTE: u8 = 2;
static ORDER: AtomicU8 = AtomicU8::new(0);

fn wake() {
    if let Some(event) = WAKE.get() {
        let _ = unsafe { SetEvent(HANDLE(*event as _)) };
    }
}

/// Says which one, and not only "the other": a click on what has just changed would open the
/// microphone of who wanted to close it
fn mute(on: bool) {
    if WAKE.get().is_none() {
        return with(|l| (l.mics.1, l.held) = (if on { l.mics.0 } else { 0 }, on));
    }
    ORDER.store(if on { MUTE } else { UNMUTE }, Ordering::Release);
    wake();
}

/// For the keyboard
pub fn toggle() {
    mute(!now().muted());
}

// ---- In the bar ----

/// The microphone and the camera while something uses them, with the name of the program. It is in
/// the bar and not in the island, which can be turned off and has the music to show
pub fn sign(x: &Snap, roomy: bool) -> Option<El> {
    let l = &x.privacy;
    let (mic, camera, muted) = (l.mic(), l.camera(), l.muted());
    if !(mic || camera || l.fresh) {
        return None;
    }
    let cell = |key: &'static str, label: String, what: &'static Icon, open: bool| {
        let out = el().key(key).role("button").label(label).size(24.0, 18.0).radius(radius() * 0.4).center().child(icon(what, 13.0).color(if open { bg() } else { accent() }));
        if open { out.fill(accent()) } else { out.border(1.0, accent()) }
    };
    let mut out = row().key("privacy").role("group").label(tr("Microfone e câmera em uso", "Microphone and camera in use")).h(22.0).px(3.0).gap(5.0).radius(radius() * 0.5).center_y().fill(raised())
        .on_secondary_press(|s: &mut Bar, _: PointerPress, _| show(s));
    if mic || l.fresh {
        let by = if mic { tr!(", em uso por {}", ", in use by {}", l.names(|u| u.mic)) } else { String::new() };
        let label = if muted { tr!("Microfone mudo{by}. Ligar", "Microphone muted{by}. Turn on") } else { tr!("Microfone ligado{by}. Silenciar", "Microphone on{by}. Mute") };
        out = out.child(cell("privacy-mic", label, if muted { &MIC_OFF } else { &MIC }, !muted).on_press(move |s: &mut Bar| {
            mute(!muted);
            s.hub.restyle();
        }));
    }
    if camera {
        out = out.child(cell("privacy-camera", tr!("Câmera em uso por {}", "Camera in use by {}", l.names(|u| u.camera)), &CAMERA, true).on_press(show));
    }
    let who = if mic || camera { l.names(|_| true) } else if muted { tr("mudo", "muted").into() } else { tr("ligado", "on").into() };
    let width = if roomy { 120.0 } else { 64.0 };
    Some(pops(out.child(row().key("privacy-who").role("button").label(tr!("Quem usa: {who}", "In use by: {who}")).h_full().pr(6.0).center_y().on_press(show)
        .child(t(who, BODY, ink()).max_w(width * zoom()).truncate()))))
}

fn show(s: &mut Bar) {
    if let Some(p) = &s.panel {
        p.update(|s, tx| panel::toggle(s, tx, Kind::Privacy));
    }
}

// ---- The panel ----

fn web(page: &'static str) -> impl Fn(&mut Panel, &mut Tx) {
    move |_, tx| {
        sys::open(page, "");
        tx.close_window();
    }
}

/// The last window that was used of this program
fn window(x: &Snap, at: &str) -> Option<isize> {
    let all: Vec<isize> = x.windows.iter().filter(|w| !at.is_empty() && (w.exe.eq_ignore_ascii_case(at) || w.app_id.eq_ignore_ascii_case(at))).map(|w| w.handle).collect();
    x.by_use(&all).first().copied()
}

/// A click goes to the program, if it has a window
fn user(s: &Panel, x: &Snap, what: &str, u: &User) -> El {
    let to = window(x, &u.at);
    let out = at_once(row().key(format!("{what}-{}", u.at))).w_full().h(32.0).px(8.0).gap(10.0).center_y().radius(radius() * 0.4)
        .child(dock::picture(&s.hub, &u.icon, &u.name, 18.0)).child(t(u.name.clone(), BODY, ink()).min_w(0.0).grow(1.0).truncate());
    let Some(to) = to else { return out };
    out.role("button").label(tr!("Ir para {}", "Go to {}", u.name)).hover_fill(hover()).child(t(tr("ir", "go"), SMALL, faint())).on_press(move |s: &mut Panel, tx: &mut Tx| {
        dock::go(&s.hub.snap(), to);
        tx.close_window();
    })
}

pub fn view(s: &Panel) -> El {
    let x = s.hub.snap();
    let l = &x.privacy;
    let list = |what: &'static str, of: fn(&User) -> bool| {
        let all = l.users.iter().filter(|u| of(u)).take(6).map(|u| user(s, &x, what, u)).collect::<Vec<_>>();
        (!all.is_empty()).then(|| at_once(col().key(what)).w_full().children(all))
    };
    let (mic, muted) = (l.mic(), l.muted());
    let title = match (l.mics.0, muted, mic) {
        (0, _, false) => tr("Nenhum microfone", "No microphone"),
        (_, true, _) => tr("Microfone mudo", "Microphone muted"),
        (_, _, true) => tr("Microfone em uso", "Microphone in use"),
        _ => tr("Microfone livre", "Microphone not in use"),
    };
    let about = match l.mics {
        (all, some) if some > 0 && some < all => tr!("Mudo em {some} de {all}", "Muted in {some} of {all}"),
        (_, _) if muted && mic => tr("Mudo no Windows, para todos", "Muted in Windows, for everyone").into(),
        (_, _) if muted => tr("Continua assim quando alguém for usar", "Stays that way when something uses it").into(),
        (_, _) if mic => String::new(),
        _ => tr("Ninguém está usando", "Nothing is using it").into(),
    };
    let head = quick::head(if muted { &MIC_OFF } else { &MIC }, mic && !muted, title, about, ink());
    let turn = (l.mics.0 > 0).then(|| el().key("privacy-turn").role("switch").label(tr("Microfone", "Microphone")).h(36.0).pl(8.0).center().hit()
        .on_press(move |s: &mut Panel| {
            mute(!muted);
            s.hub.restyle();
        }).child(switch(!muted)));
    let first = quick::card("privacy-mic").child(row().key("head").w_full().center_y().child(el().grow(1.0).min_w(0.0).child(head)).children(turn))
        .children(list("mic", |u| u.mic))
        .child(row().key("page").child(button("privacy-mic-page", tr("Permissões ↗", "Permissions ↗"), false, web("ms-settings:privacy-microphone"))));
    let camera = l.camera();
    let about = if camera { tr("Só quem está usando pode desligar", "Only its program can turn it off") } else { tr("Ninguém está usando", "Nothing is using it") };
    let second = quick::card("privacy-camera").child(quick::head(&CAMERA, camera, if camera { tr("Câmera em uso", "Camera in use") } else { tr("Câmera livre", "Camera not in use") }, about.into(), ink()).key("head"))
        .children(list("camera", |u| u.camera))
        .child(row().key("page").child(button("privacy-camera-page", tr("Permissões ↗", "Permissions ↗"), false, web("ms-settings:privacy-webcam"))));
    at_once(col().key("privacy")).w_full().padding(12.0).gap(10.0).child(first).child(second)
}

// ---- Who is using them ----

const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
/// Of the user, and of what Windows itself runs
const ROOTS: [HKEY; 2] = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE];
const KINDS: [&str; 2] = ["microphone", "webcam"];
const LOOSE: &str = "NonPackaged";

/// What the registry says of a program
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    camera: bool,
    /// Its path with `#` in place of `\`, or the family of its package
    key: String,
    loose: bool,
    start: u64,
    stop: u64,
}

impl Entry {
    fn open(&self) -> bool {
        self.start != 0 && self.stop == 0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Process {
    pid: u32,
    /// Only the name of the file
    file: String,
    /// Empty when Windows does not tell
    path: String,
    family: String,
    /// The id of the app, for one with a package
    id: String,
    /// As the times of the registry
    born: u64,
}

/// The process of an entry that is in use. A program that crashed, or a computer that lost its
/// power, leaves the entry open: nobody that lives now was already there when it began
fn owner<'a>(e: &Entry, all: &'a [Process]) -> Option<&'a Process> {
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let is = |p: &&Process| match e.loose {
        false => same(&p.family, &e.key),
        // The way back from `#` is not known: a folder can have one in its name
        true if !p.path.is_empty() => same(&p.path.replace('\\', "#"), &e.key),
        // Better to tell about one that may not be, than to stay quiet
        true => same(&p.file, e.key.rsplit('#').next().unwrap_or_default()),
    };
    all.iter().filter(is).filter(|p| p.born <= e.start).min_by_key(|p| p.born)
}

/// The programs that are using something now, each with one process of it
fn users(entries: &[Entry], all: &[Process], me: &str, name: &mut dyn FnMut(&Entry, &Process) -> (String, String)) -> Vec<(User, u32)> {
    let mut out: Vec<(User, u32)> = vec![];
    for e in entries.iter().filter(|e| e.open()) {
        let Some(p) = owner(e, all) else { continue };
        if !me.is_empty() && p.path.eq_ignore_ascii_case(me) {
            continue;
        }
        let at = match (e.loose, p.path.is_empty()) {
            (false, _) => p.id.clone(),
            (_, true) => e.key.replace('#', r"\"),
            _ => p.path.clone(),
        };
        let i = out.iter().position(|(u, _)| u.at.eq_ignore_ascii_case(&at)).unwrap_or_else(|| {
            let (name, icon) = name(e, p);
            out.push((User { name, icon, at, ..Default::default() }, p.pid));
            out.len() - 1
        });
        if e.camera { out[i].0.camera = true } else { out[i].0.mic = true }
    }
    out.sort_by_key(|(u, _)| u.name.to_lowercase());
    out
}

/// A key of the registry, that only reads
struct Reg(HKEY);

impl Reg {
    fn open(root: HKEY, path: &str) -> Option<Reg> {
        let mut key = HKEY::default();
        unsafe { RegOpenKeyExW(root, &HSTRING::from(path), 0, KEY_READ, &mut key) }.is_ok().then_some(Reg(key))
    }

    fn names(&self) -> Vec<String> {
        let mut out = vec![];
        loop {
            let (mut text, mut n) = ([0u16; 512], 512);
            let done = unsafe { RegEnumKeyExW(self.0, out.len() as u32, PWSTR(text.as_mut_ptr()), &mut n, None, PWSTR::null(), None, None) };
            if done.is_err() {
                return out;
            }
            out.push(String::from_utf16_lossy(&text[..n as usize]));
        }
    }

    fn number(&self, name: &str) -> Option<u64> {
        let (mut value, mut size) = (0u64, 8);
        let done = unsafe { RegGetValueW(self.0, PCWSTR::null(), &HSTRING::from(name), RRF_RT_REG_QWORD, None, Some(&mut value as *mut _ as _), Some(&mut size)) };
        done.is_ok().then_some(value)
    }
}

impl Drop for Reg {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn entries(root: HKEY, kind: usize) -> Vec<Entry> {
    let mut out = vec![];
    let base = format!(r"{STORE}\{}", KINDS[kind]);
    for (path, loose) in [(base.clone(), false), (format!(r"{base}\{LOOSE}"), true)] {
        let Some(all) = Reg::open(root, &path) else { continue };
        for key in all.names() {
            let Some(one) = Reg::open(all.0, &key) else { continue };
            if let Some(start) = one.number("LastUsedTimeStart") {
                // Without an end it did not end
                out.push(Entry { camera: kind == 1, key, loose, start, stop: one.number("LastUsedTimeStop").unwrap_or(0) });
            }
        }
    }
    out
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The processes that these entries may be about. The others are not even opened
fn processes(open: &[Entry]) -> Vec<Process> {
    let mut out = vec![];
    let files: Vec<String> = open.iter().filter(|e| e.loose).map(|e| e.key.rsplit('#').next().unwrap_or_default().to_lowercase()).collect();
    let packages = open.iter().any(|e| !e.loose);
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map(Handle) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all.0, &mut e).is_ok();
        while more {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            let file = String::from_utf16_lossy(&e.szExeFile[..n]);
            let named = files.contains(&file.to_lowercase());
            if named || packages {
                let p = Process { pid: e.th32ProcessID, file, ..Default::default() };
                out.extend(about(p).filter(|p| named || !p.family.is_empty()));
            }
            more = Process32NextW(all.0, &mut e).is_ok();
        }
    }
    out
}

/// Fills in what Windows tells about it. `None` when it is already gone
fn about(mut p: Process) -> Option<Process> {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, p.pid).map(Handle) else { return Some(p) };
        let (mut born, mut gone, mut kernel, mut user) = Default::default();
        if GetProcessTimes(h.0, &mut born, &mut gone, &mut kernel, &mut user).is_ok() {
            let n = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
            // It stays on the list while anybody holds it
            if WaitForSingleObject(h.0, 0) == WAIT_OBJECT_0 || n(gone) != 0 {
                return None;
            }
            p.born = n(born);
        }
        let mut text = [0u16; 1024];
        let mut n = text.len() as u32;
        if QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(text.as_mut_ptr()), &mut n).is_ok() {
            p.path = String::from_utf16_lossy(&text[..n as usize]);
        }
        let mut n = text.len() as u32;
        if GetPackageFamilyName(h.0, &mut n, PWSTR(text.as_mut_ptr())) == ERROR_SUCCESS {
            p.family = String::from_utf16_lossy(&text[..n.saturating_sub(1) as usize]);
            let mut n = text.len() as u32;
            if GetApplicationUserModelId(h.0, &mut n, PWSTR(text.as_mut_ptr())) == ERROR_SUCCESS {
                p.id = String::from_utf16_lossy(&text[..n.saturating_sub(1) as usize]);
            }
        }
    }
    Some(p)
}

/// The name of the program and the key of its icon
fn called(e: &Entry, p: &Process) -> (String, String) {
    if e.loose {
        let path = if p.path.is_empty() { e.key.replace('#', r"\") } else { p.path.clone() };
        return (mixer::name_of(&path), format!("file:{path}"));
    }
    let name = || unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(format!(r"shell:AppsFolder\{}", p.id)), None).ok()?;
        let text = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let name = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as _));
        name
    };
    // "Microsoft.WindowsCamera_8wekyb3d8bbwe"
    let short = || e.key.split('_').next().unwrap_or_default().rsplit('.').next().unwrap_or_default().to_string();
    (name().filter(|n| !p.id.is_empty() && !n.is_empty()).unwrap_or_else(short), format!("app:{}", p.id))
}

/// Everybody, and the processes to wait for. True when one of them can't be waited for
fn look(names: &mut HashMap<String, (String, String)>) -> (Vec<User>, Vec<Handle>, bool) {
    let mut open = vec![];
    for root in ROOTS {
        for kind in 0..KINDS.len() {
            open.extend(entries(root, kind).into_iter().filter(Entry::open));
        }
    }
    if open.is_empty() {
        return Default::default();
    }
    let me = std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned();
    let all = users(&open, &processes(&open), &me, &mut |e, p| names.entry(format!("{} {}", e.key, p.id)).or_insert_with(|| called(e, p)).clone());
    let mut wait: Vec<Handle> = vec![];
    let mut blind = false;
    for (_, pid) in all.iter().take(32) {
        match unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, *pid) } {
            Ok(h) => wait.push(Handle(h)),
            Err(_) => blind = true,
        }
    }
    (all.into_iter().map(|a| a.0).collect(), wait, blind)
}

/// Tells when something below a key changes. Counts once, and has to be asked again
struct Watch {
    root: HKEY,
    kind: usize,
    key: Option<Reg>,
    event: Handle,
}

impl Watch {
    fn new(root: HKEY, kind: usize) -> Option<Watch> {
        let event = Handle(unsafe { CreateEventW(None, false, false, None) }.ok()?);
        let mut out = Watch { root, kind, key: None, event };
        out.arm();
        Some(out)
    }

    fn arm(&mut self) {
        // The second time is for a key that was made again
        for _ in 0..2 {
            if self.key.is_none() {
                self.key = Reg::open(self.root, &format!(r"{STORE}\{}", KINDS[self.kind]));
            }
            let Some(key) = &self.key else { return };
            if unsafe { RegNotifyChangeKeyValue(key.0, true, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, self.event.0, true) }.is_ok() {
                return;
            }
            self.key = None;
        }
    }
}

// ---- The mute ----

#[derive(Clone, Debug, PartialEq)]
struct Mic {
    id: String,
    muted: bool,
    /// Programs use it when they are not told another one
    main: bool,
}

/// Which microphones Metal has muted. A program may use any of them, so "muted" is all of them,
/// and the ones that were already muted before stay like that afterwards
#[derive(Clone, Debug, Default, PartialEq)]
struct Hold {
    on: bool,
    ours: Vec<String>,
    /// The ones that were there the last time
    known: Vec<String>,
}

impl Hold {
    /// From the file, with the microphones there are when Metal opens. Who has turned one on while
    /// it was closed meant it
    fn start(on: bool, ours: Vec<String>, mics: &[Mic]) -> Hold {
        Hold { on: on && mics.iter().all(|m| m.muted), ours, known: mics.iter().map(|m| m.id.clone()).collect() }
    }

    /// The ones to mute
    fn mute(&mut self, mics: &[Mic]) -> Vec<String> {
        self.forget(mics);
        let out: Vec<String> = mics.iter().filter(|m| !m.muted).map(|m| m.id.clone()).collect();
        self.ours.extend(out.iter().cloned());
        self.on = true;
        out
    }

    /// The ones to unmute. One that is not here now has its turn when it comes back
    fn unmute(&mut self, mics: &[Mic]) -> Vec<String> {
        self.on = false;
        let muted = |of: &dyn Fn(&Mic) -> bool| mics.iter().filter(|m| m.muted && of(m)).map(|m| m.id.clone()).collect::<Vec<_>>();
        // Muted by another program: a click that does nothing would be worse
        let out = [muted(&|m| self.ours.contains(&m.id)), muted(&|m| m.main), muted(&|_| true)].into_iter().find(|l| !l.is_empty()).unwrap_or_default();
        self.ours.retain(|id| !mics.iter().any(|m| m.id == *id));
        out
    }

    /// The ones that somebody turned on are not ours any more
    fn forget(&mut self, mics: &[Mic]) {
        self.ours.retain(|id| !mics.iter().any(|m| m.id == *id && !m.muted));
    }

    /// What to do after something changed: the ones to mute, and to unmute
    fn follow(&mut self, mics: &[Mic]) -> (Vec<String>, Vec<String>) {
        let new = |m: &&Mic| !self.known.contains(&m.id);
        if mics.iter().any(|m| !m.muted && !new(&m)) {
            // Somebody turned one on somewhere else, and Metal does not fight
            self.on = false;
        }
        let of = |f: &dyn Fn(&Mic) -> bool| mics.iter().filter(new).filter(|m| f(m)).map(|m| m.id.clone()).collect::<Vec<_>>();
        // Headphones that arrive with the microphone muted do not open it
        let out = if self.on { (of(&|m| !m.muted), vec![]) } else { (vec![], of(&|m| m.muted && self.ours.contains(&m.id))) };
        self.forget(mics);
        self.ours.retain(|id| !out.1.contains(id));
        self.ours.extend(out.0.iter().cloned());
        self.known = mics.iter().map(|m| m.id.clone()).collect();
        out
    }
}

fn file() -> PathBuf {
    crate::local().join("mic.json")
}

/// The mute outlives Metal, so what it was before has to too
fn load(file: &Path) -> (bool, Vec<String>) {
    let v: Value = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let ours = v["ours"].as_array().into_iter().flatten().filter_map(|id| id.as_str().map(Into::into)).take(64).collect();
    (v["on"].as_bool().unwrap_or(false), ours)
}

fn save(file: &Path, h: &Hold) {
    let _ = file.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(file, json!({ "on": h.on, "ours": h.ours }).to_string() + "\n");
}

/// Hears the mute of one microphone, whoever changes it
#[implement(IAudioEndpointVolumeCallback)]
struct Ear(Mutex<bool>);

impl IAudioEndpointVolumeCallback_Impl for Ear_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        if let Some(d) = unsafe { data.as_ref() } {
            let new = d.bMuted.as_bool();
            // Programs that adjust the level by themselves change it all the time
            if std::mem::replace(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()), new) != new {
                wake();
            }
        }
        Ok(())
    }
}

/// Hears microphones that come and go
#[implement(IMMNotificationClient)]
struct Devices;

impl IMMNotificationClient_Impl for Devices_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
        wake();
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        wake();
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        wake();
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, _: ERole, _: &PCWSTR) -> windows::core::Result<()> {
        if flow == eCapture {
            wake();
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

struct Heard {
    id: String,
    volume: IAudioEndpointVolume,
    ear: IAudioEndpointVolumeCallback,
}

impl Drop for Heard {
    fn drop(&mut self) {
        let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.ear) };
    }
}

fn id_of(d: &IMMDevice) -> windows::core::Result<String> {
    unsafe {
        let id = d.GetId()?;
        let out = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.0 as _));
        Ok(out)
    }
}

/// The microphones that are plugged in, each with an ear on it
fn mics(all: &IMMDeviceEnumerator, heard: &mut Vec<Heard>) -> windows::core::Result<Vec<Mic>> {
    unsafe {
        let main: Vec<String> = [eConsole, eCommunications].iter().filter_map(|role| id_of(&all.GetDefaultAudioEndpoint(eCapture, *role).ok()?).ok()).collect();
        let list = all.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        let mut there = vec![];
        // After sleeping, or with another driver, the old ones answer nothing and hear nothing
        heard.retain(|h| h.volume.GetMute().is_ok());
        for i in 0..list.GetCount()? {
            let Ok(device) = list.Item(i) else { continue };
            let Ok(id) = id_of(&device) else { continue };
            if !heard.iter().any(|h| h.id == id) {
                let listen = || {
                    let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
                    let ear: IAudioEndpointVolumeCallback = Ear(Mutex::new(volume.GetMute()?.as_bool())).into();
                    volume.RegisterControlChangeNotify(&ear)?;
                    windows::core::Result::Ok(Heard { id: id.clone(), volume, ear })
                };
                // One that Windows does not let us mute still hears
                heard.extend(listen().ok());
            }
            there.push(id);
        }
        heard.retain(|h| there.contains(&h.id));
        let muted = |id: &String| heard.iter().find(|h| h.id == *id).is_some_and(|h| h.volume.GetMute().is_ok_and(|m| m.as_bool()));
        Ok(there.into_iter().map(|id| Mic { muted: muted(&id), main: main.contains(&id), id }).collect())
    }
}

fn set(heard: &[Heard], ids: &[String], on: bool) {
    for h in heard.iter().filter(|h| ids.contains(&h.id)) {
        let _ = unsafe { h.volume.SetMute(on, std::ptr::null()) };
    }
}

/// Opens the ones that Metal muted, for when it goes away for good: nobody would know why they are mute
pub fn give_back() {
    let (_, ours) = load(&file());
    if ours.is_empty() {
        return;
    }
    sys::init_com();
    let all: windows::core::Result<IMMDeviceEnumerator> = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) };
    let mut heard = vec![];
    if all.and_then(|all| mics(&all, &mut heard)).is_ok() {
        set(&heard, &ours, false);
        // One that is not here now has its turn if Metal ever comes back
        let ours = ours.into_iter().filter(|id| !heard.iter().any(|h| h.id == *id)).collect();
        save(&file(), &Hold { ours, ..Default::default() });
    }
}

// ---- The thread ----

/// How long the bar tells about the mute when nobody uses the microphone
const FRESH: Duration = Duration::from_secs(3);

pub fn run(hub: Arc<Hub>) {
    std::thread::spawn(move || {
        sys::init_com();
        let Ok(event) = (unsafe { CreateEventW(None, false, false, None) }) else { return };
        let all: Option<IMMDeviceEnumerator> = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok();
        let _ = WAKE.set(event.0 as isize);
        let ear: IMMNotificationClient = Devices.into();
        if let Some(all) = &all {
            let _ = unsafe { all.RegisterEndpointNotificationCallback(&ear) };
        }
        watch(&hub, event, all.as_ref());
    });
}

fn watch(hub: &Hub, event: HANDLE, all: Option<&IMMDeviceEnumerator>) {
    let mut watches: Vec<Watch> = ROOTS.iter().flat_map(|root| (0..KINDS.len()).filter_map(|kind| Watch::new(*root, kind))).collect();
    let (mut names, mut heard) = (HashMap::new(), vec![]);
    let mut there = all.and_then(|a| mics(a, &mut heard).ok()).unwrap_or_default();
    let (on, ours) = load(&file());
    let mut hold = Hold::start(on, ours, &there);
    let (mut users, mut wait, mut blind) = look(&mut names);
    let mut fresh: Option<Instant> = None;
    let mut told = false;
    loop {
        let was = with(|l| l.muted());
        let counts = (there.len(), there.iter().filter(|m| m.muted).count());
        let now = Look { mics: counts, ..Default::default() }.muted();
        if told && now != was {
            fresh = Some(Instant::now() + FRESH);
        }
        told = true;
        fresh.take_if(|until| *until <= Instant::now());
        let new = Look { users: users.clone(), mics: counts, fresh: fresh.is_some() && !users.iter().any(|u| u.mic), held: hold.on };
        if with(|l| std::mem::replace(l, new.clone())) != new {
            hub.restyle();
        }

        let events: Vec<HANDLE> = [event].into_iter().chain(watches.iter().map(|w| w.event.0)).chain(wait.iter().map(|h| h.0)).collect();
        // Only a program that does not let itself be waited for has to be looked at again
        let rest = [fresh.map(|f| f.saturating_duration_since(Instant::now())), blind.then_some(Duration::from_secs(10))].into_iter().flatten().min();
        let first = unsafe { WaitForMultipleObjects(&events, false, rest.map_or(INFINITE, |d| d.as_millis() as u32 + 1)) };
        if first == WAIT_FAILED {
            std::thread::sleep(Duration::from_secs(5)); // Better late than all the time
        }
        match first.0.checked_sub(WAIT_OBJECT_0.0).map(|i| i as usize) {
            Some(0) => {
                let Some(all) = all else { continue };
                there = mics(all, &mut heard).unwrap_or_default();
                let old = (hold.on, hold.ours.clone());
                let (mut close, mut open) = hold.follow(&there);
                match ORDER.swap(0, Ordering::AcqRel) {
                    MUTE => (close, open) = (hold.mute(&there), vec![]),
                    UNMUTE => {
                        close.clear();
                        open.extend(hold.unmute(&there));
                    }
                    _ => {}
                }
                // Before the change: if Metal falls in the middle, it knows what it did
                if old != (hold.on, hold.ours.clone()) {
                    save(&file(), &hold);
                }
                set(&heard, &close, true);
                set(&heard, &open, false);
                // How they really are, and not how they were asked to be
                if !close.is_empty() || !open.is_empty() {
                    there = mics(all, &mut heard).unwrap_or_default();
                }
            }
            i => {
                if let Some(w) = i.and_then(|i| watches.get_mut(i - 1)) {
                    w.arm();
                }
                let timed = first == WAIT_TIMEOUT && !blind;
                if !timed {
                    // They would keep on the list a process that has ended
                    wait.clear();
                    (users, wait, blind) = look(&mut names);
                }
            }
        }
    }
}

/// For the pictures and the tests: a call, and something recording it
#[cfg(any(test, debug_assertions))]
pub fn pretend(hub: &Hub, muted: bool, camera: bool) {
    let user = |name: &str, at: &str, mic, camera| User { name: name.into(), icon: String::new(), at: at.into(), mic, camera };
    with(|l| {
        *l = Look { users: vec![user("Discord", r"C:\d\Discord.exe", true, camera), user("OBS Studio", r"C:\o\obs64.exe", true, false)], mics: (2, if muted { 2 } else { 0 }), fresh: false, held: muted }
    });
    let mut snap = (*hub.snap()).clone();
    snap.windows.push(crate::hub::Window { handle: 77, title: "Discord".into(), app_id: String::new(), exe: r"C:\d\Discord.exe".into() });
    hub.publish(snap);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str, loose: bool, camera: bool, start: u64, stop: u64) -> Entry {
        Entry { camera, key: key.into(), loose, start, stop }
    }

    fn process(pid: u32, path: &str, born: u64) -> Process {
        Process { pid, file: path.rsplit('\\').next().unwrap().into(), path: path.into(), born, ..Default::default() }
    }

    #[test]
    fn only_who_is_still_running_counts() {
        let all = [process(5, r"C:\C#\Call.exe", 100), process(6, r"C:\C#\Call.exe", 150), Process { pid: 9, family: "Cam_1".into(), id: "Cam_1!App".into(), born: 10, ..Default::default() }];
        let who = |e: Entry| owner(&e, &all).map(|p| p.pid);
        assert_eq!(who(entry("c:#C##call.exe", true, false, 200, 0)), Some(5));
        // It crashed, and was opened again without using anything
        assert_eq!(who(entry("C:#C##Call.exe", true, false, 90, 0)), None);
        // Another program with the same name
        assert_eq!(who(entry("C:#other#Call.exe", true, false, 200, 0)), None);
        assert_eq!((who(entry("cam_1", false, true, 50, 0)), who(entry("Cam_2", false, true, 50, 0))), (Some(9), None));
        // Windows does not tell where this one is
        let hidden = [Process { pid: 3, file: "Call.exe".into(), ..Default::default() }];
        assert_eq!(owner(&entry("C:#other#Call.exe", true, false, 200, 0), &hidden).map(|p| p.pid), Some(3));
    }

    #[test]
    fn a_program_that_uses_both_is_there_once() {
        let all = [process(5, r"C:\Zoom.exe", 1), process(6, r"C:\app.exe", 1), process(7, r"C:\metal.exe", 1)];
        let entries = [
            entry("C:#Zoom.exe", true, false, 9, 0), entry("C:#Zoom.exe", true, true, 9, 0), entry("C:#app.exe", true, false, 9, 0),
            // Ended, never used, and Metal itself
            entry("C:#app.exe", true, true, 9, 12), entry("C:#app.exe", true, true, 0, 0), entry("C:#metal.exe", true, false, 9, 0),
        ];
        let found = users(&entries, &all, r"c:\Metal.exe", &mut |_, p| (p.file.clone(), String::new()));
        let found: Vec<_> = found.iter().map(|(u, pid)| (u.name.as_str(), u.mic, u.camera, *pid)).collect();
        assert_eq!(found, [("app.exe", true, false, 6), ("Zoom.exe", true, true, 5)]);
    }

    fn mic(id: &str, muted: bool) -> Mic {
        Mic { id: id.into(), muted, main: id == "main" }
    }

    #[test]
    fn what_was_muted_before_stays_muted() {
        let mut h = Hold::start(false, vec![], &[mic("main", false), mic("old", true)]);
        assert_eq!(h.mute(&[mic("main", false), mic("old", true)]), ["main"]);
        assert_eq!(h.follow(&[mic("main", true), mic("old", true)]), (vec![], vec![]));
        assert!(h.on);
        assert_eq!(h.unmute(&[mic("main", true), mic("old", true)]), ["main"]);
        // Muted by another program, a click still opens the one that is used
        assert_eq!(h.unmute(&[mic("main", true), mic("old", true)]), ["main"]);
        assert_eq!(h.unmute(&[mic("old", true)]), ["old"]);
    }

    #[test]
    fn headphones_that_arrive_do_not_open_it() {
        let mut h = Hold::start(false, vec![], &[mic("main", false)]);
        h.mute(&[mic("main", false)]);
        assert_eq!(h.follow(&[mic("main", true), mic("new", false)]).0, ["new"]);
        assert_eq!(h.follow(&[mic("main", true), mic("new", true)]), (vec![], vec![]));
        // They leave, the microphone is opened, and they come back
        h.follow(&[mic("main", true)]);
        assert_eq!(h.unmute(&[mic("main", true)]), ["main"]);
        assert_eq!(h.follow(&[mic("main", false), mic("new", true)]), (vec![], vec!["new".into()]));
        assert!(h.ours.is_empty());
    }

    #[test]
    fn it_does_not_fight_with_who_opens_it_elsewhere() {
        let mut h = Hold::start(false, vec![], &[mic("main", false), mic("b", false)]);
        h.mute(&[mic("main", false), mic("b", false)]);
        assert_eq!(h.follow(&[mic("main", false), mic("b", true)]), (vec![], vec![]));
        assert_eq!((h.on, h.ours.clone()), (false, vec!["b".into()]));
        // From then on another one is not muted either
        assert_eq!(h.follow(&[mic("main", false), mic("b", true), mic("c", false)]).0, Vec::<String>::new());
        // Nor when it was opened while Metal was closed
        assert!(!Hold::start(true, vec!["b".into()], &[mic("main", false), mic("b", true)]).on);
        assert!(Hold::start(true, vec!["b".into()], &[mic("b", true)]).on);
    }

    #[test]
    fn what_metal_muted_is_kept() {
        let file = std::env::temp_dir().join(format!("metal-mic-{}.json", std::process::id()));
        assert_eq!(load(&file), (false, vec![]));
        save(&file, &Hold { on: true, ours: vec!["{0.0.1}".into()], known: vec![] });
        assert_eq!(load(&file), (true, vec!["{0.0.1}".into()]));
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn one_open_microphone_is_not_muted() {
        let l = |all, some| Look { mics: (all, some), ..Default::default() }.muted();
        assert_eq!([l(0, 0), l(2, 0), l(2, 1), l(2, 2)], [false, false, false, true]);
    }

    /// Only reads: `cargo test says_who -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn says_who_is_using_them() {
        sys::init_com();
        let (users, wait, blind) = look(&mut HashMap::new());
        println!("{users:#?}, waits for {}, blind: {blind}", wait.len());
        for root in ROOTS {
            let open: Vec<Entry> = (0..2).flat_map(|k| entries(root, k)).filter(Entry::open).collect();
            println!("open in the registry: {}", open.len());
        }
        let all: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap() };
        let mut heard = vec![];
        let found = mics(&all, &mut heard).unwrap();
        println!("microphones: {:?}", found.iter().map(|m| (m.muted, m.main)).collect::<Vec<_>>());
        assert_eq!(found.len(), heard.len());
    }
}
