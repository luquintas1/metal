//! How much processor and memory each open program uses, and the end of one. Windows tells about all
//! the processes in one answer, so no program has to be opened to be measured. Another thread asks,
//! and only while somebody is looking.
use crate::lang::{Tr, tr};
use crate::hub::{Hub, Snap};
use crate::mixer::{name_of, path_of};
use rune::Waker;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, FILETIME, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{ALL_PROCESSOR_GROUPS, GetActiveProcessorCount, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, PostMessageW, WM_CLOSE};

/// Between two looks
const EACH: Duration = Duration::from_secs(1);
/// The first number needs two looks, and nobody waits a second for it
const FIRST: Duration = Duration::from_millis(250);

/// Who a program is, when it is not one to end
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub enum Guard {
    #[default]
    Free,
    /// The Explorer: its windows close, but the desktop is in it too
    Windowed,
    Service,
    Windows,
    Metal,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    pub key: String, // Its path, in lowercase
    pub name: String,
    pub icon: String,
    pub cpu: f32,    // 0 to 1, of the whole computer
    pub memory: u64, // Bytes that only it uses
    pub guard: Guard,
    pub windows: Vec<isize>,
    /// Each process, and when it began: Windows uses the numbers again
    pub all: Vec<(u32, i64)>,
}

enum Ask {
    Close(String),
    Force(String),
}

#[derive(Default)]
pub struct Watch {
    programs: Mutex<Vec<Program>>,
    version: AtomicU64,
    waker: OnceLock<Waker>,
    /// While it is open. Without it the thread ends
    ask: Mutex<Option<Sender<Ask>>>,
    /// Why one could not be ended
    refused: Mutex<HashMap<String, Tr>>,
    /// What each file calls itself. It is written in the file, and that is slow
    names: Mutex<HashMap<String, String>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Watch {
    pub fn listen(&self, waker: Waker) {
        let _ = self.waker.set(waker);
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    pub fn programs(&self) -> Vec<Program> {
        lock(&self.programs).clone()
    }

    pub fn refused(&self, key: &str) -> Option<&'static str> {
        lock(&self.refused).get(key).map(|why| why.now())
    }

    pub fn open(self: &Arc<Self>, hub: &Arc<Hub>) {
        let mut ask = lock(&self.ask);
        if ask.is_none() {
            // What was seen the last time is old
            lock(&self.programs).clear();
            lock(&self.refused).clear();
            let (send, asked) = channel();
            *ask = Some(send);
            let (me, hub) = (self.clone(), hub.clone());
            std::thread::spawn(move || me.serve(&hub, asked));
        }
    }

    pub fn close(&self) {
        *lock(&self.ask) = None;
    }

    /// Asks its windows to close, as their own button does
    pub fn ask_to_close(&self, key: &str) {
        self.tell(Ask::Close(key.into()));
    }

    pub fn force(&self, key: &str) {
        self.tell(Ask::Force(key.into()));
    }

    fn tell(&self, what: Ask) {
        if let Some(ask) = lock(&self.ask).as_ref() {
            let _ = ask.send(what);
        }
    }

    pub fn publish(&self, programs: Vec<Program>) {
        *lock(&self.programs) = programs;
        self.changed();
    }

    fn changed(&self) {
        self.version.fetch_add(1, Ordering::Release);
        if let Some(wake) = self.waker.get() {
            wake();
        }
    }

    fn serve(&self, hub: &Hub, asked: Receiver<Ask>) {
        let mut reader = Reader::default();
        reader.read();
        let mut wait = FIRST;
        loop {
            match asked.recv_timeout(wait) {
                Ok(what) => {
                    self.act(what);
                    // To see soon that it is gone
                    wait = FIRST;
                }
                Err(RecvTimeoutError::Timeout) => {
                    let start = Instant::now();
                    let all = reader.read();
                    self.publish(reader.group(all, &hub.snap(), &mut lock(&self.names)));
                    wait = EACH.saturating_sub(start.elapsed());
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn act(&self, what: Ask) {
        let (Ask::Close(key) | Ask::Force(key)) = &what;
        let Some(p) = lock(&self.programs).iter().find(|p| p.key == *key).cloned() else { return };
        let all: Vec<Outcome> = match what {
            Ask::Close(_) if p.guard <= Guard::Windowed => p.windows.iter().map(|w| close(*w, &p.all)).collect(),
            Ask::Force(_) if p.guard == Guard::Free => p.all.iter().map(|&(pid, began)| end(pid, began)).collect(),
            _ => return,
        };
        let why = if all.contains(&Outcome::Denied) {
            Tr("é de um administrador: o Windows não deixa", "belongs to an administrator: Windows won't allow it")
        } else if all.contains(&Outcome::Failed) {
            Tr("o Windows não conseguiu encerrar", "Windows couldn't end it")
        } else {
            return;
        };
        lock(&self.refused).insert(p.key, why);
        self.changed();
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Outcome {
    Done,
    /// It was over before, or its number is of another one now
    Gone,
    Denied,
    Failed,
}

fn failed(e: windows::core::Error) -> Outcome {
    if e.code() == ERROR_ACCESS_DENIED.to_hresult() { Outcome::Denied } else { Outcome::Failed }
}

/// The handle of a window can be of another one by now, as the number of a process
fn close(window: isize, all: &[(u32, i64)]) -> Outcome {
    let (h, mut pid) = (HWND(window as _), 0);
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        // The windows of the apps of the Store belong to another program, that only frames them
        if pid == 0 || !all.iter().any(|p| p.0 == pid) && !path_of(pid).to_lowercase().ends_with(FRAME) {
            return Outcome::Gone;
        }
        PostMessageW(h, WM_CLOSE, WPARAM(0), LPARAM(0)).map_or_else(failed, |_| Outcome::Done)
    }
}

/// Ends the process, only if it is the one that began at that time
fn end(pid: u32, began: i64) -> Outcome {
    if pid == std::process::id() {
        return Outcome::Gone;
    }
    unsafe {
        let process = match OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(p) => p,
            Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => return Outcome::Denied,
            Err(_) => return Outcome::Gone,
        };
        // While it is held the number can't go to another one
        let (mut start, mut a, mut b, mut c) = <(FILETIME, FILETIME, FILETIME, FILETIME)>::default();
        let same = GetProcessTimes(process, &mut start, &mut a, &mut b, &mut c).is_ok() && ((start.dwHighDateTime as i64) << 32 | start.dwLowDateTime as i64) == began;
        // One that is already over answers that it is denied
        let over = (a.dwHighDateTime, a.dwLowDateTime) != (0, 0);
        let out = if !same || over { Outcome::Gone } else { TerminateProcess(process, 1).map_or_else(failed, |_| Outcome::Done) };
        let _ = CloseHandle(process);
        out
    }
}

#[link(name = "ntdll.dll", kind = "raw-dylib", modifiers = "+verbatim")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: u32, out: *mut u8, size: u32, needed: *mut u32) -> i32;
}

const PROCESSES: u32 = 5;
const TOO_SMALL: i32 = 0xC000_0004_u32 as i32;

/// SYSTEM_PROCESS_INFORMATION, with the names of what the headers call reserved. The threads come after it
#[repr(C)]
#[derive(Clone, Copy)]
struct Raw {
    next: u32,
    threads: u32,
    private: i64, // The working set that is only of it: what the Task Manager shows
    faults: u32,
    peak: u32,
    cycles: u64,
    began: i64,
    user: i64,
    kernel: i64,
    name_bytes: u16,
    name_room: u16,
    name: *const u16,
    priority: i32,
    pid: usize,
    parent: usize,
    handles: u32,
    session: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Process {
    pid: u32,
    began: i64,
    used: i64, // Of the processors, in 100 ns
    memory: u64,
    session: u32,
    file: String,
}

fn parse(data: &[u64]) -> Vec<Process> {
    let (start, size) = (data.as_ptr() as usize, size_of_val(data));
    let (mut at, mut out) = (0, vec![]);
    while at + size_of::<Raw>() <= size {
        let r = unsafe { std::ptr::read_unaligned((start + at) as *const Raw) };
        let (name, bytes) = (r.name as usize, r.name_bytes as usize);
        // The name is in the same answer, after the threads
        let inside = name % 2 == 0 && name >= start && name.checked_add(bytes).is_some_and(|end| end <= start + size);
        let file = if inside { String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(r.name, bytes / 2) }) } else { String::new() };
        // Number 0 is the time that nobody used
        if r.pid != 0 {
            out.push(Process { pid: r.pid as u32, began: r.began, used: r.user + r.kernel, memory: r.private.max(0) as u64, session: r.session, file });
        }
        if r.next == 0 {
            break;
        }
        at += r.next as usize;
    }
    out
}

/// What it used since the last look, from 0 to 1. `passed` is the time of all the processors
fn share(p: &Process, before: &HashMap<(u32, i64), i64>, passed: f64) -> f32 {
    // One that was not there before began in between, so all its time is of now
    let used = p.used - before.get(&(p.pid, p.began)).copied().unwrap_or(0);
    if passed <= 0.0 { 0.0 } else { (used.max(0) as f64 / passed).min(1.0) as f32 }
}

#[derive(Default)]
struct Reader {
    data: Vec<u64>,
    before: HashMap<(u32, i64), i64>,
    at: Option<Instant>,
    /// Of the processes that are there. Only the new ones are asked
    paths: HashMap<(u32, i64), String>,
}

impl Reader {
    /// Each process, and its share of the processor since the last time
    fn read(&mut self) -> Vec<(Process, f32)> {
        self.data.resize(self.data.len().max(1 << 16), 0);
        loop {
            let mut needed = 0;
            let size = size_of_val(&self.data[..]);
            match unsafe { NtQuerySystemInformation(PROCESSES, self.data.as_mut_ptr() as _, size as u32, &mut needed) } {
                0 => break,
                // With room for the ones that begin until it asks again
                TOO_SMALL if size < 64 << 20 => self.data.resize((needed as usize).max(size) / 8 * 5 / 4, 0),
                _ => return vec![],
            }
        }
        let now = Instant::now();
        let all = parse(&self.data);
        let cores = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }.max(1);
        // Without a look before, there is nothing to compare with
        let passed = self.at.replace(now).map_or(0.0, |at| (now - at).as_secs_f64() * 1e7 * cores as f64);
        let before = std::mem::replace(&mut self.before, all.iter().map(|p| ((p.pid, p.began), p.used)).collect());
        all.into_iter().map(|p| { let cpu = share(&p, &before, passed); (p, cpu) }).collect()
    }

    fn group(&mut self, all: Vec<(Process, f32)>, snap: &Snap, names: &mut HashMap<String, String>) -> Vec<Program> {
        self.paths.retain(|k, _| self.before.contains_key(k));
        for (p, _) in &all {
            self.paths.entry((p.pid, p.began)).or_insert_with(|| path_of(p.pid));
        }
        let owner = |h: isize| {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(HWND(h as _), Some(&mut pid)) };
            pid
        };
        let windows: Vec<(isize, u32)> = snap.windows.iter().map(|w| (w.handle, owner(w.handle))).collect();
        group(&all, |p| self.paths.get(&(p.pid, p.began)).map_or("", |s| s), &windows, snap, names)
    }
}

/// The program that has the windows of the apps of the Store
const FRAME: &str = r"\applicationframehost.exe";

/// Whether the package of a window is the one a program is in: "Name_publisher!App", and the folder
/// "Name_version_x64__publisher"
fn packaged(app_id: &str, path: &str) -> bool {
    let Some((name, publisher)) = app_id.split('!').next().and_then(|f| f.rsplit_once('_')) else { return false };
    let (start, end) = (format!("{name}_").to_lowercase(), format!("_{publisher}").to_lowercase());
    path.to_lowercase().split('\\').any(|part| part.starts_with(&start) && part.ends_with(&end))
}

/// What the desktop does not live without. The ones that are not of the user are never ended either
const NEEDED: [&str; 34] = [
    "system", "secure system", "registry", "memcompression", "memory compression", "smss", "csrss", "wininit", "winlogon", "services", "lsass", "lsaiso", "svchost", "dwm",
    "fontdrvhost", "sihost", "ctfmon", "logonui", "lockapp", "userinit", "taskhostw", "runtimebroker", "applicationframehost", "shellexperiencehost",
    "startmenuexperiencehost", "textinputhost", "searchhost", "searchapp", "searchui", "shellhost", "conhost", "dllhost", "audiodg", "wudfhost",
];

/// `root`: the folder of Windows
fn guard(file: &str, path: &str, session: u32, root: &str) -> Guard {
    let file = file.to_lowercase();
    let stem = file.strip_suffix(".exe").unwrap_or(&file);
    // Another program can have a name like these
    let own = path.is_empty() || path.to_lowercase().starts_with(&format!("{}\\", root.to_lowercase()));
    match stem {
        "metal" => Guard::Metal,
        _ if own && NEEDED.contains(&stem) => Guard::Windows,
        "explorer" if own => Guard::Windowed,
        _ if session == 0 => Guard::Service,
        _ => Guard::Free,
    }
}

/// The processes of a program together, whatever their order is
fn group<'a>(all: &'a [(Process, f32)], path: impl Fn(&'a Process) -> &'a str, windows: &[(isize, u32)], snap: &Snap, names: &mut HashMap<String, String>) -> Vec<Program> {
    static ROOT: OnceLock<String> = OnceLock::new();
    let root = ROOT.get_or_init(|| std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()));
    let mut out: Vec<Program> = vec![];
    let mut places: HashMap<String, usize> = HashMap::new();
    for (p, cpu) in all {
        let path = path(p);
        // The service of a program can be the same file, and it is not one to end
        let key = format!("{}{}", if path.is_empty() { &p.file } else { path }.to_lowercase(), if p.session == 0 { "|0" } else { "" });
        let i = *places.entry(key).or_insert_with_key(|key| {
            let name = match p.file.to_lowercase().as_str() {
                "system" => tr("Sistema", "System").into(),
                "memcompression" | "memory compression" => tr("Memória comprimida", "Compressed memory").into(),
                _ if path.is_empty() => p.file.trim_end_matches(".exe").into(),
                _ => names.entry(path.into()).or_insert_with(|| name_of(path)).clone(),
            };
            let icon = if path.is_empty() { String::new() } else { format!("file:{path}") };
            out.push(Program { key: key.clone(), name, icon, guard: guard(&p.file, path, p.session, root), ..Default::default() });
            out.len() - 1
        });
        out[i].cpu += cpu;
        out[i].memory += p.memory;
        out[i].all.push((p.pid, p.began));
    }
    for w in &snap.windows {
        let Some(&(_, pid)) = windows.iter().find(|x| x.0 == w.handle) else { continue };
        let Some(mut i) = out.iter().position(|p| p.all.iter().any(|a| a.0 == pid)) else { continue };
        if out[i].key.ends_with(FRAME) {
            let Some(real) = out.iter().position(|p| packaged(&w.app_id, &p.key)) else { continue };
            i = real;
            // These have their names and icons in the package, and not in the file
            if let Some(app) = snap.dock.iter().find(|a| a.windows.contains(&w.handle)) {
                (out[i].name, out[i].icon) = (app.name.clone(), app.icon.clone());
            }
        }
        out[i].windows.push(w.handle);
    }
    // The first one started the others: without it some of them end by themselves
    out.iter_mut().for_each(|p| p.all.sort_by_key(|a| a.1));
    out
}

/// What a program calls the file it is in
pub fn file(key: &str) -> &str {
    Path::new(key.trim_end_matches("|0")).file_name().and_then(|f| f.to_str()).unwrap_or(key)
}

/// For the pictures and the tests
#[cfg(any(test, debug_assertions))]
pub fn pretend() -> Vec<Program> {
    const MB: u64 = 1 << 20;
    let one = |name: &str, cpu, memory, count: u32, windows: &[isize], guard| Program {
        key: format!(r"c:\p\{}.exe", name.to_lowercase()), name: name.into(), icon: String::new(), cpu, memory: memory * MB, guard, windows: windows.to_vec(), all: (0..count).map(|n| (n + 1, 0)).collect(),
    };
    vec![
        one("Firefox", 0.083, 2140, 14, &[1, 2, 3], Guard::Free), one("Visual Studio Code", 0.121, 1310, 11, &[4], Guard::Free), one("Discord", 0.012, 486, 6, &[5], Guard::Free),
        one("Gerenciador de Janelas da Área de Trabalho", 0.031, 212, 1, &[], Guard::Windows), one("Windows Explorer", 0.004, 143, 1, &[6], Guard::Windowed), one("Metal", 0.006, 96, 2, &[], Guard::Metal),
        one("mpv", 0.094, 318, 1, &[7], Guard::Free), one("Steam", 0.002, 402, 7, &[], Guard::Free), one("Processo de Host para Serviços do Windows", 0.007, 688, 82, &[], Guard::Windows),
        one("OneDrive", 0.0, 74, 1, &[], Guard::Free), one("Antimalware Service Executable", 0.018, 251, 1, &[], Guard::Service), one("Windows Terminal", 0.001, 61, 2, &[8], Guard::Free),
        one("Sistema", 0.009, 3, 1, &[], Guard::Windows), one("Soloist", 0.003, 58, 1, &[], Guard::Free),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub::{DockApp, Window};

    fn process(pid: u32, file: &str, memory: u64) -> Process {
        Process { pid, began: pid as i64 * 10, used: 0, memory, session: 1, file: file.into() }
    }

    #[test]
    fn a_program_is_all_its_processes() {
        let all = [(process(5, "firefox.exe", 30), 0.1), (process(2, "firefox.exe", 70), 0.2), (process(3, "csrss.exe", 1), 0.0), (Process { session: 0, ..process(4, "firefox.exe", 9) }, 0.0)];
        let snap = Snap { windows: vec![Window { handle: 77, title: "t".into(), app_id: String::new(), exe: String::new() }], ..Default::default() };
        let out = group(&all, |p| if p.file.starts_with('f') { r"C:\not there\Firefox.exe" } else { "" }, &[(77, 5)], &snap, &mut HashMap::new());
        let [f, csrss, service] = &out[..] else { panic!("{out:?}") };
        assert_eq!((f.name.as_str(), f.memory, f.windows.as_slice(), f.guard), ("Firefox", 100, &[77][..], Guard::Free));
        assert!((f.cpu - 0.3).abs() < 1e-6);
        assert_eq!(f.all, [(2, 20), (5, 50)], "the one that began first goes first");
        assert_eq!((csrss.name.as_str(), csrss.guard), ("csrss", Guard::Windows));
        assert_eq!((service.guard, file(&service.key)), (Guard::Service, "firefox.exe"));
    }

    #[test]
    fn the_apps_of_the_store_have_their_windows() {
        let calc = r"C:\Program Files\WindowsApps\Microsoft.WindowsCalculator_11.2_x64__8wekyb3d8bbwe\CalculatorApp.exe";
        let id = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
        assert!(packaged(id, calc) && !packaged("Microsoft.Windows_8wekyb3d8bbwe!App", calc) && !packaged("", calc) && !packaged("Firefox", calc));
        let all = [(process(1, "ApplicationFrameHost.exe", 1), 0.0), (process(2, "CalculatorApp.exe", 1), 0.0)];
        let snap = Snap {
            windows: vec![Window { handle: 7, title: "t".into(), app_id: id.into(), exe: String::new() }],
            dock: vec![DockApp { key: String::new(), name: "Calculadora".into(), icon: "app:x".into(), launch: String::new(), pinned: false, windows: vec![7] }],
            ..Default::default()
        };
        let out = group(&all, |p| if p.pid == 1 { r"C:\Windows\System32\ApplicationFrameHost.exe" } else { calc }, &[(7, 1)], &snap, &mut HashMap::new());
        assert!(out[0].windows.is_empty() && out[0].guard == Guard::Windows);
        assert_eq!((out[1].name.as_str(), out[1].windows.as_slice()), ("Calculadora", &[7][..]));
    }

    #[test]
    fn what_windows_needs_is_not_one_to_end() {
        let of = |file: &str, path: &str, session| guard(file, path, session, r"C:\Windows");
        for file in ["csrss.exe", "winlogon.exe", "wininit.exe", "services.exe", "lsass.exe", "smss.exe", "dwm.exe", "System", "Registry", "MemCompression", "sihost.exe"] {
            assert_eq!(of(file, "", 1), Guard::Windows, "{file}");
        }
        assert_eq!(of("svchost.exe", r"c:\windows\System32\svchost.exe", 1), Guard::Windows);
        assert_eq!(of("explorer.exe", r"C:\WINDOWS\explorer.exe", 1), Guard::Windowed);
        assert_eq!(of("metal.exe", r"C:\anywhere\metal.exe", 1), Guard::Metal);
        assert_eq!(of("anything.exe", r"C:\a\anything.exe", 0), Guard::Service);
        // Only their names are the same
        assert_eq!(of("csrss.exe", r"C:\WindowsOther\csrss.exe", 1), Guard::Free);
        assert_eq!(of("notepad.exe", r"C:\Windows\notepad.exe", 1), Guard::Free);
    }

    #[test]
    fn the_processor_is_what_was_used_since_the_last_look() {
        let p = Process { used: 1500, ..process(8, "a", 0) };
        let before = |began, used| HashMap::from([((8, began), used)]);
        assert_eq!(share(&p, &before(80, 500), 4000.0), 0.25);
        // The same number, but another process: all its time is of now
        assert_eq!(share(&p, &before(1, 500), 6000.0), 0.25);
        assert_eq!(share(&p, &before(80, 500), 0.0), 0.0);
        assert_eq!(share(&p, &before(80, 9000), 100.0), 0.0);
    }

    #[test]
    fn a_broken_answer_is_not_followed() {
        assert!(parse(&[]).is_empty() && parse(&[0; 4]).is_empty());
        // It goes past the end, and its name is nowhere
        let mut data = vec![0u64; 40];
        data[0] = 1 << 30;
        data[7] = 40;
        data[8] = 0x10;
        assert!(parse(&data).iter().all(|p| p.file.is_empty()));
    }

    /// Only reads
    #[test]
    fn it_finds_itself() {
        let mut reader = Reader::default();
        assert!(reader.read().iter().all(|p| p.1 == 0.0));
        let all = reader.read();
        let me = &all.iter().find(|p| p.0.pid == std::process::id()).unwrap().0;
        assert!(me.memory > 1 << 20 && me.file.starts_with("metal") && me.used >= 0, "{me:?}");
        assert!(all.iter().all(|p| (0.0..=1.0).contains(&p.1)));
    }

    /// Only reads too: cargo test how_long -- --ignored --nocapture
    #[test]
    #[ignore]
    fn how_long_a_look_takes() {
        let (mut reader, mut names, mut meter) = (Reader::default(), HashMap::new(), crate::sys::Meter::default());
        for n in 0..6 {
            let start = Instant::now();
            let all = reader.read();
            let (read, count, sum) = (start.elapsed(), all.len(), all.iter().map(|p| p.1).sum::<f32>());
            let out = reader.group(all, &Snap::default(), &mut names);
            let dwm = out.iter().find(|p| p.key.contains("dwm.exe")).map_or(0, |p| p.memory);
            println!("dwm: {dwm} bytes, the ring says {:.1}%", meter.cpu() * 100.0);
            println!("{n}: read {read:?}, all {:?}, {count} processes, {} programs, {:.1}% of the processor", start.elapsed(), out.len(), sum * 100.0);
            std::thread::sleep(Duration::from_millis(400));
        }
    }

    #[test]
    fn only_the_same_process_is_ended() {
        use std::os::windows::process::CommandExt;
        let mut child = std::process::Command::new("ping").args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).creation_flags(0x0800_0000).spawn().unwrap();
        let began = Reader::default().read().into_iter().find(|p| p.0.pid == child.id()).unwrap().0.began;
        assert_eq!(end(child.id(), began + 1), Outcome::Gone);
        assert!(child.try_wait().unwrap().is_none(), "it was another one");
        assert_eq!(end(child.id(), began), Outcome::Done);
        assert_eq!(child.wait().unwrap().code(), Some(1));
        // Over, but its number is still held by who started it
        assert_eq!(end(child.id(), began), Outcome::Gone);
        assert_eq!(end(std::process::id(), 0), Outcome::Gone);
    }

    #[test]
    fn a_window_that_is_of_another_is_left_alone() {
        use windows::Win32::UI::WindowsAndMessaging::*;
        use windows::core::w;
        unsafe {
            // Never shown
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("metal test"), WINDOW_STYLE(0), 0, 0, 1, 1, None, None, None, None).unwrap();
            let mut m = MSG::default();
            let me = std::process::id();
            assert_eq!(close(h.0 as isize, &[(me + 1, 0)]), Outcome::Gone);
            assert!(!PeekMessageW(&mut m, h, WM_CLOSE, WM_CLOSE, PM_REMOVE).as_bool());
            assert_eq!(close(h.0 as isize, &[(me, 0)]), Outcome::Done);
            assert!(PeekMessageW(&mut m, h, WM_CLOSE, WM_CLOSE, PM_REMOVE).as_bool());
            let _ = DestroyWindow(h);
            assert_eq!(close(h.0 as isize, &[(me, 0)]), Outcome::Gone);
        }
    }
}
