//! Metal's own screenshots, on Alt+Shift+S (`shot` in `keys.txt`): the screen freezes, and an area,
//! a window or a whole monitor of it goes to the clipboard. What is seen meanwhile is in `still.rs`.
//! With T, what goes there is the text in it (`words.rs`).
//!
//! It has to feel instant, so there is no Rune here: plain windows wait hidden, one for each
//! monitor, and are filled with GDI. Copying the screen is most of the time, and with BitBlt it takes
//! as long as with the duplication of DXGI, that would have to keep a device of the graphics card
//! for it. The monitor with the mouse goes first, and the others follow a moment later.
//!
//! Its thread has nothing to do until the shortcut. The big pictures only exist while it is open.
use crate::lang::tr;
use crate::keys::{self, Do};
use crate::still::{self, Aim, Cut, Paper, Still};
use crate::toasts::{Feed, Toast};
use crate::{record, sys, words};
use rune::Pixels;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, STATFLAG_NONAME, STATSTG};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI, SetThreadDpiAwarenessContext};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DROPFILES, FOLDERID_Screenshots, KF_FLAG_CREATE, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;

// ---- What was taken ----

pub struct Shot {
    id: u32,
    thumb: Pixels,
    /// Made after the clipboard already has the picture. `None` if it can't be
    png: OnceLock<Option<Vec<u8>>>,
}

/// The last one, for as long as it can be saved
static LAST: Mutex<Option<Arc<Shot>>> = Mutex::new(None);
/// Of its notifications. Windows counts its own from 1
const FIRST: u32 = 0xf0f0_0000;

/// Whether a notification is about a screenshot or a recording, and not from Windows
pub fn mine(id: u32) -> bool {
    id & 0xffff_0000 == FIRST
}

pub fn new_id() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    FIRST | NEXT.fetch_add(1, Ordering::Relaxed) & 0xffff
}

/// The small picture of a notification
pub fn thumb(id: u32) -> Option<Pixels> {
    LAST.lock().unwrap().as_ref().filter(|s| s.id == id).map(|s| s.thumb.clone())
}

fn says(id: u32, title: String, body: &str) -> Toast {
    Toast { id, app: String::new(), name: tr("Foto da tela", "Screenshot").into(), title, body: body.into(), ..Default::default() }
}

fn small_picture(cut: &Cut) -> Pixels {
    let (wide, tall, px) = small(cut, THUMB);
    Pixels::from_rgba(wide, tall, px)
}

/// Fits in these pixels, with the mean of the ones under each. Never bigger than it was
fn small(cut: &Cut, (wide, tall): (i32, i32)) -> (u32, u32, Vec<u8>) {
    let by = (wide as f64 / cut.wide as f64).min(tall as f64 / cut.tall as f64).min(1.0);
    let side = |n: i32| ((n as f64 * by).round() as usize).max(1);
    let (w, h) = (side(cut.wide), side(cut.tall));
    let (from_w, from_h) = (cut.wide as usize, cut.tall as usize);
    let mut out = Vec::with_capacity(w * h * 4);
    for i in 0..w * h {
        let (x, y) = (i % w, i / w);
        let (mut sum, mut n) = ([0u32; 3], 0);
        for line in y * from_h / h..((y + 1) * from_h / h).max(y * from_h / h + 1) {
            let (a, b) = (x * from_w / w, ((x + 1) * from_w / w).max(x * from_w / w + 1));
            for p in cut.px[(line * from_w + a) * 4..(line * from_w + b) * 4].chunks_exact(4) {
                sum = [sum[0] + p[2] as u32, sum[1] + p[1] as u32, sum[2] + p[0] as u32];
                n += 1;
            }
        }
        out.extend(sum.map(|c| (c / n) as u8));
        out.push(255);
    }
    (w as u32, h as u32, out)
}

/// With what Windows has for it. Needs COM
pub fn png(cut: &Cut) -> windows::core::Result<Vec<u8>> {
    unsafe {
        let all: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let out = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
        let encoder = all.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&out, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or(E_POINTER)?;
        frame.Initialize(None)?;
        frame.SetSize(cut.wide as u32, cut.tall as u32)?;
        // Without transparency, which there is none of, it is smaller
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        if format != GUID_WICPixelFormat24bppBGR {
            return Err(E_UNEXPECTED.into());
        }
        // A few lines at a time, or there would be one more picture in memory
        let wide = cut.wide as usize;
        for part in cut.px.chunks(wide * 4 * 64) {
            let px: Vec<u8> = part.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
            frame.WritePixels((part.len() / (wide * 4)) as u32, wide as u32 * 3, &px)?;
        }
        frame.Commit()?;
        encoder.Commit()?;
        let mut about = STATSTG::default();
        out.Stat(&mut about, STATFLAG_NONAME)?;
        let memory = GetHGlobalFromStream(&out)?;
        let from = GlobalLock(memory) as *const u8;
        if from.is_null() {
            return Err(windows::core::Error::from_win32());
        }
        let bytes = std::slice::from_raw_parts(from, about.cbSize as usize).to_vec();
        let _ = GlobalUnlock(memory);
        Ok(bytes)
    }
}

// ---- The clipboard ----

/// Memory for the clipboard, that `write` fills
fn global(len: usize, write: impl FnOnce(&mut [u8])) -> Option<HGLOBAL> {
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, len).ok()?;
        let to = GlobalLock(memory) as *mut u8;
        if to.is_null() {
            let _ = GlobalFree(memory);
            return None;
        }
        write(std::slice::from_raw_parts_mut(to, len));
        let _ = GlobalUnlock(memory);
        Some(memory)
    }
}

const HEADER: usize = size_of::<BITMAPINFOHEADER>();

/// As every program knows it, from the bottom to the top. Windows makes CF_BITMAP and CF_DIBV5 of it
fn write_dib(cut: &Cut, to: &mut [u8]) {
    let header = BITMAPINFOHEADER { biSize: HEADER as u32, biWidth: cut.wide, biHeight: cut.tall, biPlanes: 1, biBitCount: 32, biSizeImage: cut.px.len() as u32, ..Default::default() };
    to[..HEADER].copy_from_slice(unsafe { std::slice::from_raw_parts(&header as *const _ as *const u8, HEADER) });
    let wide = cut.wide as usize * 4;
    for (to, from) in to[HEADER..].chunks_exact_mut(wide).zip(cut.px.chunks_exact(wide).rev()) {
        to.copy_from_slice(from);
    }
}

fn dib(cut: &Cut) -> Option<HGLOBAL> {
    global(HEADER + cut.px.len(), |to| write_dib(cut, to))
}

fn png_format() -> u32 {
    static FORMAT: OnceLock<u32> = OnceLock::new();
    *FORMAT.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("PNG")) })
}

/// A file, as the Explorer copies it
fn drop_files(path: &Path) -> Option<HGLOBAL> {
    use std::os::windows::ffi::OsStrExt;
    const START: usize = size_of::<DROPFILES>();
    // The list ends with an empty one
    let name: Vec<u8> = path.as_os_str().encode_wide().chain([0, 0]).flat_map(u16::to_le_bytes).collect();
    global(START + name.len(), |to| {
        let header = DROPFILES { pFiles: START as u32, fWide: true.into(), ..Default::default() };
        to[..START].copy_from_slice(unsafe { std::slice::from_raw_parts(&header as *const _ as *const u8, START) });
        to[START..].copy_from_slice(&name);
    })
}

fn text(text: &str) -> Option<HGLOBAL> {
    let bytes: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    global(bytes.len(), |to| to.copy_from_slice(&bytes))
}

/// A picture goes at once, and its PNG is only promised (`WM_RENDERFORMAT`): it is still to be made,
/// and giving it later would be one more change for who keeps a history of the clipboard
fn hand(owner: HWND, format: u32, picture: HGLOBAL) -> bool {
    unsafe {
        // Another program may be reading it
        let start = Instant::now();
        while OpenClipboard(owner).is_err() {
            if start.elapsed() > Duration::from_millis(400) {
                let _ = GlobalFree(picture);
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = EmptyClipboard();
        if format == CF_DIB {
            let _ = SetClipboardData(png_format(), HANDLE::default());
        }
        let done = SetClipboardData(format, HANDLE(picture.0)).is_ok();
        if !done {
            let _ = GlobalFree(picture);
        }
        let _ = CloseClipboard();
        done
    }
}

// ---- Looking at the screen ----

/// Each monitor and its scale. Asked each time: they come and go
fn monitors() -> Vec<(RECT, f64)> {
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, area: *mut RECT, out: LPARAM) -> BOOL {
        let (mut x, mut y) = (96, 96);
        unsafe {
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            (*(out.0 as *mut Vec<(RECT, f64)>)).push((*area, x as f64 / 96.0));
        }
        true.into()
    }
    let mut all = vec![];
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut all as *mut _ as isize)) };
    all
}

/// What a click can take, from the front to the back. Not what only draws over the others, as the
/// round corners of Metal, nor its bar and dock, whose windows are bigger than what is seen
fn standing() -> Vec<RECT> {
    unsafe extern "system" fn each(hwnd: HWND, out: LPARAM) -> BOOL {
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return true.into();
            }
            let ex = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
            let (mut pid, mut cloaked, mut r) = (0, 0u32, RECT::default());
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if ex.contains(WS_EX_TRANSPARENT) || (pid == std::process::id() && ex.contains(WS_EX_NOACTIVATE)) {
                return true.into();
            }
            let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
            if cloaked != 0 || matches!(sys::class(hwnd).as_str(), "Progman" | "WorkerW") {
                return true.into();
            }
            if ex.contains(WS_EX_LAYERED) {
                let (mut alpha, mut how) = (255, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
                if GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut how)).is_ok() && how.contains(LWA_ALPHA) && alpha == 0 {
                    return true.into();
                }
            }
            // Without the edges that can't be seen
            if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_err() {
                let _ = GetWindowRect(hwnd, &mut r);
            }
            if r.right - r.left > 8 && r.bottom - r.top > 8 {
                (*(out.0 as *mut Vec<RECT>)).push(r);
            }
        }
        true.into()
    }
    let mut all: Vec<RECT> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
    all
}

fn mouse() -> (i32, i32) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Copies a part of the screen as it is seen, with the bar and the dock, to a picture of `all`
fn photograph(to: HDC, all: &RECT, part: &RECT) -> bool {
    let (wide, tall) = still::size(part);
    unsafe {
        // It has a thread of its own
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let screen = GetDC(None);
        let done = BitBlt(to, part.left - all.left, part.top - all.top, wide, tall, screen, part.left, part.top, SRCCOPY).is_ok();
        let _ = GdiFlush();
        ReleaseDC(None, screen);
        done
    }
}

// ---- Its windows ----

const CLASS: PCWSTR = w!("MetalShot");

/// Hidden, until there is something to show. Cloaked too: it only shows when it is all drawn
fn window() -> Option<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, CLASS, None, WS_POPUP, 0, 0, 0, 0, None, None, instance, None).ok()?;
        cloak(hwnd, true);
        Some(hwnd)
    }
}

fn cloak(hwnd: HWND, on: bool) {
    let on = BOOL::from(on);
    let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_CLOAK, &on as *const _ as _, 4) };
}

struct Open {
    still: Still,
    /// What is being drawn, before it goes to a window
    back: Paper,
    /// Each window, and the monitor under it
    windows: Vec<(HWND, RECT)>,
    /// Who had the keyboard
    before: HWND,
    /// The key that went down. It only counts when it goes up: if held, the program that comes back
    /// would get it again and again
    key: u16,
    /// It is for a recording: with the microphone, or not
    film: Option<bool>,
}

impl Open {
    /// Freezes the screen. `show` puts a window over a monitor when its picture is ready
    fn new(windows: &[HWND], show: impl Fn(HWND, &RECT, &mut dyn FnMut()), film: Option<bool>, mut step: impl FnMut(&str)) -> Option<Open> {
        let (screens, mouse) = (monitors(), mouse());
        if windows.is_empty() {
            return None;
        }
        let mut still = Still::new(&screens, standing(), mouse)?;
        if film.is_some() {
            still.redden();
        }
        let most = |side: fn(&RECT) -> i32| screens.iter().map(|s| side(&s.0)).max().unwrap_or(0);
        let back = Paper::new(most(|r| r.right - r.left), most(|r| r.bottom - r.top))?;
        let windows = windows.iter().copied().zip(screens.iter().map(|s| s.0)).collect::<Vec<_>>();
        step("windows found");
        // First the one that is being looked at
        let at = still.screens[still.screen()].0;
        let mut order = windows.clone();
        order.sort_by_key(|w| w.1 != at);
        let mut open = Open { still, back, windows, before: unsafe { GetForegroundWindow() }, key: 0, film };
        let (send, ready) = channel();
        let (dc, all, areas) = (open.still.shot.dc.0 as isize, open.still.all, order.iter().map(|w| w.1).collect::<Vec<_>>());
        std::thread::scope(|s| {
            // The next one is copied while the last one is drawn
            s.spawn(move || areas.iter().all(|area| send.send(photograph(HDC(dc as _), &all, area)).is_ok()));
            // Windows only gives memory when it is first written, and that takes a while too
            open.still.dim.px_mut().fill(0);
            open.back.px_mut().fill(0);
            for (hwnd, area) in order {
                if ready.recv() != Ok(true) {
                    return false;
                }
                step("photographed");
                open.still.darken(&area);
                step("darkened");
                show(hwnd, &area, &mut || open.draw(hwnd, &area, &area));
                step("shown");
            }
            true
        }).then_some(()).or_else(|| { open.close(); None })?;
        Some(open)
    }

    /// A part of the screen, on the window that is over that monitor
    fn draw(&mut self, hwnd: HWND, area: &RECT, part: &RECT) {
        self.still.draw(&mut self.back, part);
        let (wide, tall) = still::size(part);
        unsafe {
            let dc = GetDC(hwnd);
            let _ = BitBlt(dc, part.left - area.left, part.top - area.top, wide, tall, self.back.dc, 0, 0, SRCCOPY);
            let _ = GdiFlush();
            ReleaseDC(hwnd, dc);
        }
    }

    /// What changed has to be drawn again
    fn change(&mut self, change: impl FnOnce(&mut Still)) {
        let old = self.still.marked();
        change(&mut self.still);
        let new = self.still.marked();
        for (hwnd, area) in &self.windows {
            for part in [old, new].map(|r| still::common(&r, area)).iter().filter(|r| !still::empty(r)) {
                let r = RECT { left: part.left - area.left, top: part.top - area.top, right: part.right - area.left, bottom: part.bottom - area.top };
                let _ = unsafe { InvalidateRect(*hwnd, Some(&r), false) };
            }
        }
    }

    fn close(&self) {
        unsafe {
            self.windows.iter().for_each(|w| cloak(w.0, true));
            // It may have lost the keyboard to another one already
            let front = GetForegroundWindow();
            if self.windows.iter().any(|w| w.0 == front) && IsWindowVisible(self.before).as_bool() {
                let _ = SetForegroundWindow(self.before);
            }
            self.windows.iter().for_each(|w| { let _ = ShowWindow(w.0, SW_HIDE); });
        }
    }
}

/// Over everything on its monitor, and only seen after it is drawn
fn show(hwnd: HWND, area: &RECT, draw: &mut dyn FnMut()) {
    let (wide, tall) = still::size(area);
    unsafe {
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, area.left, area.top, wide, tall, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        draw();
        let _ = ValidateRect(hwnd, None);
        cloak(hwnd, false);
    }
}

// ---- The thread ----

/// The window that hears everything. Zero while there is none
static OWNER: AtomicIsize = AtomicIsize::new(0);
const SHOOT: u32 = WM_APP + 1;
const BIND: u32 = WM_APP + 2;
const GAME: u32 = WM_APP + 3;
const LEAVE: u32 = WM_APP + 4;
const RECORDING: u32 = WM_APP + 5;
const READ: u32 = WM_APP + 6;

#[derive(Default)]
struct State {
    open: Option<Open>,
    windows: Vec<HWND>,
    feed: Option<Arc<Feed>>,
    /// What the clipboard was promised
    promised: Option<Arc<Shot>>,
    game: bool,
    /// Shortcuts that are registered, and the times it could not be done
    keys: Vec<Do>,
    tries: u32,
    /// Around what is being recorded
    frame: Option<HWND>,
}

thread_local!(static STATE: RefCell<State> = Default::default());

fn tell(message: u32, what: usize) {
    let owner = OWNER.load(Ordering::Acquire);
    if owner != 0 {
        let _ = unsafe { PostMessageW(HWND(owner as _), message, WPARAM(what), LPARAM(0)) };
    }
}

/// From the shortcuts of a mode, which belong to `tiler.rs`
pub fn shoot(what: &Do) {
    tell(SHOOT, match what { Do::Record(false) => 1, Do::Record(true) => 2, _ => 0 });
}

/// A recording has started or ended
pub fn recording() {
    tell(RECORDING, 0);
}

static FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Puts a recording in the clipboard, with the next `recording`
pub fn copy_file(path: PathBuf) {
    *FILE.lock().unwrap() = Some(path);
}

/// While a game is in front the keys are the game's
pub fn game(on: bool) {
    tell(GAME, on as usize);
}

/// The shortcuts are others. Waits for the old ones to be free, for whoever has them now
pub fn rebind() {
    let owner = OWNER.load(Ordering::Acquire);
    if owner != 0 {
        unsafe { SendMessageTimeoutW(HWND(owner as _), BIND, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 300, None) };
    }
}

/// The ones that are always there, whether or not Metal takes care of the windows
pub fn always(key: &keys::Key) -> bool {
    matches!(key.what, Do::Shot | Do::Record(_)) && key.mode.is_empty()
}

fn bind(owner: HWND, again: bool) {
    let wanted: Vec<keys::Key> = keys::now().keys.iter().filter(|k| always(k)).cloned().collect();
    STATE.with_borrow_mut(|s| unsafe {
        (0..s.keys.len()).for_each(|i| { let _ = UnregisterHotKey(owner, i as i32); });
        s.keys.clear();
        let _ = KillTimer(owner, 1);
        s.tries = if again { s.tries + 1 } else { 0 };
        // What was started before the game can still be stopped
        let stops = record::on();
        let wanted: Vec<keys::Key> = wanted.into_iter().filter(|k| !s.game || stops && k.what != Do::Shot).collect();
        s.keys = wanted.iter().map(|k| k.what.clone()).collect();
        let mut busy = false;
        for (i, k) in wanted.iter().enumerate() {
            busy |= RegisterHotKey(owner, i as i32, HOT_KEY_MODIFIERS(k.mods) | MOD_NOREPEAT, k.code).is_err();
        }
        // Whoever has it may be about to let it go, as the window manager after the keys changed
        if busy {
            SetTimer(owner, 1, if s.tries < 10 { 200 } else { 5000 }, None);
        }
    });
}

pub fn run(feed: Arc<Feed>) {
    std::thread::spawn(move || unsafe {
        // Every number here is in real pixels
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        still::load_font();
        register();
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let Ok(owner) = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, None, WINDOW_STYLE(0), 0, 0, 0, 0, HWND_MESSAGE, None, instance, None) else { return };
        STATE.with_borrow_mut(|s| {
            s.feed = Some(feed);
            s.windows = monitors().iter().filter_map(|_| window()).collect();
        });
        OWNER.store(owner.0 as isize, Ordering::Release);
        bind(owner, false);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
}

fn register() {
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let cursor = LoadCursorW(None, IDC_CROSS).unwrap_or_default();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance.into(), lpszClassName: CLASS, hCursor: cursor, ..Default::default() });
    }
}

/// The same keys start a recording and stop it
fn act(what: Do) {
    match what {
        Do::Record(_) if record::on() => record::stop(),
        Do::Record(mic) => open(Some(mic)),
        _ => open(None),
    }
}

fn open(film: Option<bool>) {
    let windows = STATE.with_borrow_mut(|s| {
        while s.windows.len() < monitors().len() {
            let Some(w) = window() else { break };
            s.windows.push(w);
        }
        s.open.is_none().then(|| s.windows.clone())
    });
    let Some(windows) = windows else { return };
    let Some(open) = Open::new(&windows, show, film, |_| {}) else { return };
    let first = open.windows[open.still.screen().min(open.windows.len() - 1)].0;
    // The mouse went on moving
    STATE.with_borrow_mut(|s| s.open.insert(open).change(|still| still.move_to(mouse())));
    unsafe {
        if !SetForegroundWindow(first).as_bool() {
            // Only who had the last input may take the keyboard
            SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(first);
        }
    }
}

fn leave() {
    let open = STATE.with_borrow_mut(|s| s.open.take());
    if let Some(open) = open {
        open.close();
    }
}

/// Copies `part` and closes
fn take(owner: HWND, part: impl FnOnce(&Still) -> RECT) {
    let Some(open) = STATE.with_borrow_mut(|s| s.open.take()) else { return };
    let part = part(&open.still);
    let Some(feed) = STATE.with_borrow(|s| s.feed.clone()) else { return };
    if let Some(mic) = open.film {
        open.close();
        let screens: Vec<RECT> = open.still.screens.iter().map(|s| s.0).collect();
        if let Some(area) = crate::grab::fit(&part, &screens) {
            record::start(area, mic, feed);
        }
        return;
    }
    let cut = open.still.cut(&part);
    open.close();
    let Some(cut) = cut else { return };
    if open.still.aim() == Aim::Words {
        std::thread::spawn(move || read(&feed, cut));
        return;
    }
    // The promise made before ends here: it is told by `WM_DESTROYCLIPBOARD`
    if !dib(&cut).is_some_and(|picture| hand(owner, CF_DIB, picture)) {
        return feed.show(busy(), Instant::now());
    }
    drop(open);
    let shot = Arc::new(Shot { id: new_id(), thumb: small_picture(&cut), png: OnceLock::new() });
    STATE.with_borrow_mut(|s| s.promised = Some(shot.clone()));
    std::thread::spawn(move || after(&feed, &shot, cut));
}

fn busy() -> Toast {
    says(new_id(), tr("Não deu para copiar", "Couldn't copy it").into(), tr("Outro programa está usando a área de transferência", "Another program is using the clipboard"))
}

/// What was read, on its way to the clipboard
static TEXT: Mutex<Option<String>> = Mutex::new(None);

/// Finds the text of a picture. Without any, what was copied before stays
fn read(feed: &Feed, cut: Cut) {
    sys::init_com();
    let (title, body) = match words::read(&cut) {
        Ok(text) if !text.is_empty() => {
            *TEXT.lock().unwrap() = Some(text);
            return tell(READ, 0);
        }
        Ok(_) => (tr("Nenhum texto encontrado", "No text found"), tr("Tente uma área maior em volta dele", "Try a bigger area around it")),
        Err(_) => (tr("Não deu para ler o texto", "Couldn't read the text"), tr("Veja se o seu idioma está instalado no Windows, com o reconhecimento de texto", "See if your language is installed in Windows, with its text recognition")),
    };
    feed.show(says(new_id(), title.into(), body), Instant::now());
}

/// The clipboard belongs to the window of this thread
fn copy_text(owner: HWND) {
    let Some(found) = TEXT.lock().unwrap().take() else { return };
    let Some(feed) = STATE.with_borrow(|s| s.feed.clone()) else { return };
    let done = text(&found).is_some_and(|memory| hand(owner, CF_UNICODETEXT, memory));
    feed.show(if done { says(new_id(), tr("Texto copiado", "Text copied").into(), &found.replace("\r\n", " ")) } else { busy() }, Instant::now());
}

/// What changes when a recording starts or ends: its frame, the keys and the clipboard
fn follow_recording(owner: HWND) {
    if let Some(old) = STATE.with_borrow_mut(|s| s.frame.take()) {
        let _ = unsafe { DestroyWindow(old) };
    }
    // Around a whole monitor nobody would see it
    let new = record::area().filter(|a| !monitors().iter().any(|m| still::common(&m.0, a) == m.0)).and_then(|a| frame(&a));
    STATE.with_borrow_mut(|s| s.frame = new);
    bind(owner, false);
    let file = FILE.lock().unwrap().take();
    if let Some(memory) = file.and_then(|path| drop_files(&path)) {
        hand(owner, CF_HDROP, memory);
    }
}

/// A red line around this area. It is out of it, so it is never in the video, and the mouse goes through
fn frame(area: &RECT) -> Option<HWND> {
    const CLASS: PCWSTR = w!("MetalRecording");
    const THICK: i32 = 2;
    unsafe extern "system" fn proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, message, w, l) }
    }
    let (wide, tall) = still::size(area);
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let [_, r, g, b] = record::RED.to_be_bytes();
        // Only the first time does something
        static BRUSH: OnceLock<isize> = OnceLock::new();
        BRUSH.get_or_init(|| {
            let brush = CreateSolidBrush(COLORREF(u32::from_le_bytes([r, g, b, 0])));
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: CLASS, hbrBackground: brush, ..Default::default() });
            brush.0 as isize
        });
        let how = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
        let hwnd = CreateWindowExW(how, CLASS, None, WS_POPUP, area.left - THICK, area.top - THICK, wide + 2 * THICK, tall + 2 * THICK, None, None, instance, None).ok()?;
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        let (around, inside) = (CreateRectRgn(0, 0, wide + 2 * THICK, tall + 2 * THICK), CreateRectRgn(THICK, THICK, wide + THICK, tall + THICK));
        CombineRgn(around, around, inside, RGN_DIFF);
        let _ = DeleteObject(inside);
        // From here on it belongs to the window
        SetWindowRgn(hwnd, around, false);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        Some(hwnd)
    }
}

/// The biggest small picture, in pixels
const THUMB: (i32, i32) = (192, 136);

/// What nobody has to wait for
fn after(feed: &Feed, shot: &Arc<Shot>, cut: Cut) {
    *LAST.lock().unwrap() = Some(shot.clone());
    feed.show(says(shot.id, tr!("{} × {} copiada", "{} × {} copied", cut.wide, cut.tall), tr("Clique para salvar", "Click to save")), Instant::now());
    sys::init_com();
    let _ = shot.png.set(png(&cut).ok());
    drop(cut);
    // The clipboard may still have it, but nobody can save it any more
    while feed.has(shot.id) {
        std::thread::sleep(Duration::from_secs(5));
    }
    LAST.lock().unwrap().take_if(|s| s.id == shot.id);
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let owner = HWND(OWNER.load(Ordering::Acquire) as _);
    let done = LRESULT(0);
    match message {
        WM_HOTKEY => {
            let what = STATE.with_borrow(|s| s.keys.get(w.0).cloned());
            what.into_iter().for_each(act);
        }
        SHOOT => act(match w.0 { 1 => Do::Record(false), 2 => Do::Record(true), _ => Do::Shot }),
        RECORDING => follow_recording(hwnd),
        READ => copy_text(hwnd),
        BIND => bind(hwnd, false),
        WM_TIMER => bind(hwnd, true),
        GAME => {
            STATE.with_borrow_mut(|s| s.game = w.0 != 0);
            bind(hwnd, false);
        }
        LEAVE => leave(),
        WM_RENDERFORMAT if w.0 as u32 == png_format() => {
            let shot = STATE.with_borrow(|s| s.promised.clone());
            if let Some(Some(png)) = shot.as_ref().map(|s| s.png.wait()) && let Some(memory) = global(png.len(), |to| to.copy_from_slice(png))
                && unsafe { SetClipboardData(png_format(), HANDLE(memory.0)) }.is_err()
            {
                let _ = unsafe { GlobalFree(memory) };
            }
        }
        WM_DESTROYCLIPBOARD => { let _ = STATE.try_with(|s| s.try_borrow_mut().map(|mut s| s.promised = None)); }
        WM_PAINT => STATE.with_borrow_mut(|s| unsafe {
            let mut about = PAINTSTRUCT::default();
            BeginPaint(hwnd, &mut about);
            // The region is ours from here, and this draws on the window without it
            let _ = EndPaint(hwnd, &about);
            if let Some(open) = &mut s.open && let Some((_, area)) = open.windows.iter().find(|w| w.0 == hwnd).copied() {
                let r = about.rcPaint;
                let part = RECT { left: r.left + area.left, top: r.top + area.top, right: r.right + area.left, bottom: r.bottom + area.top };
                if !still::empty(&part) {
                    open.draw(hwnd, &area, &part);
                }
            }
        }),
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEMOVE | WM_LBUTTONDOWN => STATE.with_borrow_mut(|s| {
            let Some(open) = &mut s.open else { return };
            let Some(area) = open.windows.iter().find(|w| w.0 == hwnd).map(|w| w.1) else { return };
            // Under zero at the left of the window, while the button is down
            let at = |n: isize| n as u16 as i16 as i32;
            let mouse = (area.left + at(l.0), area.top + at(l.0 >> 16));
            let down = message == WM_LBUTTONDOWN;
            open.change(|still| {
                still.move_to(mouse);
                if down {
                    still.press();
                }
            });
            if down {
                unsafe { SetCapture(hwnd) };
            }
        }),
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            // The one of a click from before the screen froze does not count
            if STATE.with_borrow(|s| s.open.as_ref().is_some_and(|o| o.still.pressed())) {
                take(owner, Still::picked);
            }
        }
        // When it goes up, or the program under it would get that and open its menu
        WM_RBUTTONUP => leave(),
        // Alt may still be held, from the shortcut
        WM_KEYDOWN | WM_SYSKEYDOWN => STATE.with_borrow_mut(|s| if let Some(o) = &mut s.open {
            o.key = w.0 as u16;
            // It closes nothing, so it does not have to wait to go up. Held, it repeats
            if w.0 as u16 == VK_T.0 && l.0 >> 30 & 1 == 0 {
                o.change(Still::turn);
            }
        }),
        WM_KEYUP | WM_SYSKEYUP => {
            let key = STATE.with_borrow_mut(|s| s.open.as_mut().map(|o| std::mem::take(&mut o.key)));
            match VIRTUAL_KEY(w.0 as u16) {
                k if key != Some(k.0) => {}
                VK_ESCAPE => leave(),
                VK_RETURN | VK_SPACE => take(owner, |s| s.screens[s.screen()].0),
                _ => {}
            }
        }
        // Another program came to the front, and not another of these
        WM_ACTIVATE if w.0 as u32 & 0xffff == WA_INACTIVE => {
            if !STATE.try_with(|s| s.try_borrow().is_ok_and(|s| s.windows.iter().any(|w| w.0 as isize == l.0))).unwrap_or(false) {
                tell(LEAVE, 0);
            }
        }
        WM_DISPLAYCHANGE => tell(LEAVE, 0),
        _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
    done
}

// ---- Saving ----

/// "Captura de tela 2026-12-24 154210", as Windows calls its own
fn name() -> String {
    let t = unsafe { GetLocalTime() };
    tr!("Captura de tela {}-{:02}-{:02} {:02}{:02}{:02}", "Screenshot {}-{:02}-{:02} {:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// Never over another one
fn store(folder: &Path, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::{ErrorKind, Write};
    for n in 1.. {
        let path = folder.join(if n == 1 { format!("{name}.png") } else { format!("{name} ({n}).png") });
        match std::fs::File::create_new(&path) {
            Ok(mut file) => return file.write_all(bytes).map(|_| path),
            Err(e) if e.kind() == ErrorKind::AlreadyExists && n < 100 => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

/// Where Windows keeps them, wherever the user has put that
fn folder() -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Screenshots, KF_FLAG_CREATE, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as _));
        text.map(PathBuf::from)
    }
}

/// The click on the notification: saves it, and opens it
pub fn save(feed: &Arc<Feed>, id: u32) {
    let Some(shot) = LAST.lock().unwrap().clone().filter(|s| s.id == id) else { return };
    let feed = feed.clone();
    std::thread::spawn(move || {
        let saved = shot.png.wait().as_ref().and_then(|png| store(&folder()?, &name(), png).ok());
        match saved {
            Some(path) => sys::open(path.to_string_lossy(), ""),
            None => feed.show(says(new_id(), tr("Não deu para salvar", "Couldn't save it").into(), tr("A foto continua copiada", "The picture is still copied")), Instant::now()),
        }
    });
}

// ---- To see it without a screen ----

/// `metal --shot out.png [janela|arrastar|dois|texto] [theme]`: the frozen screen over a made-up picture
#[cfg(debug_assertions)]
pub fn draw_to(args: &[String]) {
    sys::init_com();
    still::load_font();
    if let Some(theme) = args.get(2).and_then(|t| crate::themes::find(t)) {
        crate::settings::change(|s| s.theme = theme);
    }
    let main = (RECT { left: 0, top: 0, right: 1920, bottom: 1080 }, 1.0);
    let other = (RECT { left: -1500, top: 100, right: 0, bottom: 1080 }, 1.5);
    let scene = args.get(1).map_or("", |s| s);
    let screens = if scene == "dois" { vec![main, other] } else { vec![main] };
    let mut still = still::pretend(&screens, (860, 520));
    if scene != "janela" {
        still.move_to(if scene == "dois" { (-420, 380) } else { (420, 300) });
        still.press();
        still.move_to((1240, 660));
    }
    if scene == "texto" {
        still.turn();
    }
    let (wide, tall) = still::size(&still.all);
    let mut paper = Paper::new(wide, tall).unwrap();
    still.draw(&mut paper, &still.all);
    let px = paper.px().iter().flat_map(|p| (p | 0xff00_0000).to_le_bytes()).collect();
    if let (Ok(bytes), Some(path)) = (png(&Cut { wide, tall, px }), args.first()) {
        let _ = std::fs::write(path, bytes);
    }
}

/// A notification, without a shot
#[cfg(debug_assertions)]
pub fn pretend(feed: &Feed) {
    let still = still::pretend(&[(RECT { left: 0, top: 0, right: 1920, bottom: 1080 }, 1.0)], (0, 0));
    let cut = still.cut(&RECT { left: 200, top: 80, right: 1540, bottom: 800 }).unwrap();
    let shot = Shot { id: new_id(), thumb: small_picture(&cut), png: OnceLock::new() };
    feed.show(says(shot.id, tr!("{} × {} copiada", "{} × {} copied", cut.wide, cut.tall), tr("Clique para salvar", "Click to save")), Instant::now());
    *LAST.lock().unwrap() = Some(Arc::new(shot));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(wide: i32, tall: i32) -> Cut {
        Cut { wide, tall, px: (0..wide * tall).flat_map(|i| [(i % 251) as u8, (i % 13 * 9) as u8, (i % 7 * 30) as u8, 255]).collect() }
    }

    /// Size, and blue, green and red of a PNG
    fn read_png(bytes: &[u8]) -> ((u32, u32), Vec<u8>) {
        unsafe {
            let all: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let stream = all.CreateStream().unwrap();
            stream.InitializeFromMemory(bytes).unwrap();
            let frame = all.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).unwrap().GetFrame(0).unwrap();
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h).unwrap();
            assert_eq!(frame.GetPixelFormat().unwrap(), GUID_WICPixelFormat24bppBGR);
            let mut px = vec![0; (w * h * 3) as usize];
            frame.CopyPixels(std::ptr::null(), w * 3, &mut px).unwrap();
            ((w, h), px)
        }
    }

    #[test]
    fn the_png_has_the_same_pixels() {
        sys::init_com();
        // Lines that are no multiple of four bytes, and more of them than are written at a time
        for (w, h) in [(1, 1), (7, 3), (101, 150)] {
            let c = cut(w, h);
            let (size, px) = read_png(&png(&c).unwrap());
            assert_eq!(size, (w as u32, h as u32));
            assert!(px == c.px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect::<Vec<_>>());
        }
    }

    #[test]
    fn the_clipboard_gets_it_from_the_bottom_up() {
        let c = cut(5, 3);
        let mut out = vec![0; HEADER + c.px.len()];
        write_dib(&c, &mut out);
        let number = |at: usize| i32::from_le_bytes(out[at..at + 4].try_into().unwrap());
        assert_eq!((number(0), number(4), number(8), out[14], number(16), number(20)), (40, 5, 3, 32, 0, 60));
        assert_eq!(out[HEADER..HEADER + 20], c.px[40..]);
        assert_eq!(out[HEADER + 40..], c.px[..20]);
    }

    #[test]
    fn the_small_picture_keeps_its_shape() {
        let size = |w, h| { let p = small(&cut(w, h), (192, 136)); assert_eq!(p.2.len() as u32, p.0 * p.1 * 4); (p.0, p.1) };
        assert_eq!((size(1920, 1080), size(100, 3000), size(9000, 2), size(20, 10)), ((192, 108), (5, 136), (192, 1), (20, 10)));
    }

    #[test]
    fn a_saved_one_never_goes_over_another() {
        let dir = std::env::temp_dir().join(format!("metal-shot-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let names: Vec<_> = [b"a", b"b"].iter().map(|b| store(&dir, "Foto", *b).unwrap()).collect();
        assert_eq!(names, [dir.join("Foto.png"), dir.join("Foto (2).png")]);
        assert_eq!(std::fs::read(&names[0]).unwrap(), b"a");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(store(&dir, "Foto", b"c").is_err());
    }

    #[test]
    fn its_notifications_are_known() {
        assert!(mine(new_id()) && mine(new_id()) && new_id() != new_id());
        assert!(![1, 99_999, u32::MAX, u32::MAX - 2].into_iter().any(mine));
    }

    /// The messages of a mouse and of keys, to windows that are cloaked and far from the monitors. It
    /// always ends by giving up, so nothing goes to the clipboard: `cargo test gives_up -- --ignored`
    #[test]
    #[ignore]
    fn drags_and_gives_up() {
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        register();
        let windows: Vec<HWND> = monitors().iter().filter_map(|_| window()).collect();
        let front = sys::foreground();
        let far = |hwnd: HWND, area: &RECT, draw: &mut dyn FnMut()| {
            let (wide, tall) = still::size(area);
            let _ = unsafe { SetWindowPos(hwnd, None, -32000, -32000, wide, tall, SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW) };
            draw();
        };
        let send = |hwnd: HWND, message: u32, w: usize, (x, y): (i32, i32)| unsafe { SendMessageW(hwnd, message, WPARAM(w), LPARAM(((y as u16 as isize) << 16) | x as u16 as isize)) };
        let is_open = || STATE.with_borrow(|s| s.open.is_some());
        for end in [(WM_RBUTTONUP, 0), (WM_KEYUP, VK_ESCAPE.0 as usize)] {
            let open = Open::new(&windows, far, None, |_| {}).unwrap();
            let (hwnd, area) = *open.windows.last().unwrap();
            let all = open.still.all;
            STATE.with_borrow_mut(|s| s.open = Some(open));
            // Let go without having been pressed here
            send(hwnd, WM_LBUTTONUP, 0, (50, 50));
            assert!(is_open());
            send(hwnd, WM_LBUTTONDOWN, 0, (30, 40));
            // To the left of its own window
            send(hwnd, WM_MOUSEMOVE, 0, (-20, 90));
            let picked = STATE.with_borrow(|s| s.open.as_ref().unwrap().still.picked());
            assert_eq!(picked, RECT { left: (area.left - 20).max(all.left), top: area.top + 40, right: area.left + 31, bottom: area.top + 91 });
            let _ = unsafe { ReleaseCapture() };
            // It is drawn again only where it changed
            let mut dirty = RECT::default();
            assert!(unsafe { GetUpdateRect(hwnd, Some(&mut dirty), false) }.as_bool() || area == all);
            let _ = unsafe { UpdateWindow(hwnd) };
            assert!(!unsafe { GetUpdateRect(hwnd, None, false) }.as_bool());
            // T goes to the text, and only once while it is held
            let aim = || STATE.with_borrow(|s| s.open.as_ref().unwrap().still.aim());
            send(hwnd, WM_KEYDOWN, VK_T.0 as usize, (0, 0));
            send(hwnd, WM_KEYDOWN, VK_T.0 as usize, (0, 0x4000));
            send(hwnd, WM_KEYUP, VK_T.0 as usize, (0, 0));
            assert!(aim() == Aim::Words && is_open());
            // A key that was already down before does not count
            send(hwnd, WM_KEYUP, VK_ESCAPE.0 as usize, (0, 0));
            assert!(is_open());
            send(hwnd, WM_KEYDOWN, VK_ESCAPE.0 as usize, (0, 0));
            send(hwnd, end.0, end.1, (0, 0));
            assert!(!is_open() && windows.iter().all(|w| !unsafe { IsWindowVisible(*w) }.as_bool()));
        }
        assert_eq!(sys::foreground(), front, "the keyboard stayed where it was");
        assert!(windows.iter().all(|w| unsafe { DestroyWindow(*w) }.is_ok()));
    }

    #[test]
    fn the_text_ends_with_a_zero() {
        let memory = text("ã\r\nb").unwrap();
        let units = unsafe { std::slice::from_raw_parts(GlobalLock(memory) as *const u16, 5) };
        assert_eq!(units, [0xe3, 13, 10, 98, 0]);
        unsafe { let _ = GlobalUnlock(memory); let _ = GlobalFree(memory); }
    }

    #[test]
    fn a_file_goes_as_the_explorer_copies_it() {
        let memory = drop_files(Path::new(r"C:\ã.mp4")).unwrap();
        let bytes = unsafe { std::slice::from_raw_parts(GlobalLock(memory) as *const u8, 20 + 10 * 2) };
        assert_eq!((bytes[0], bytes[16]), (20, 1));
        let name: Vec<u16> = bytes[20..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        assert_eq!(String::from_utf16_lossy(&name), "C:\\ã.mp4\0\0");
        unsafe { let _ = GlobalUnlock(memory); let _ = GlobalFree(memory); }
    }

    /// Shows it for a moment, and looks at the screen: `cargo test the_frame -- --ignored`
    #[test]
    #[ignore]
    fn the_frame_is_only_around() {
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let area = RECT { left: 300, top: 300, right: 700, bottom: 600 };
        let front = sys::foreground();
        let hwnd = frame(&area).unwrap();
        unsafe {
            let mut m = MSG::default();
            for _ in 0..10 {
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                let _ = windows::Win32::Graphics::Dwm::DwmFlush();
            }
            let screen = GetDC(None);
            let red = |x, y| GetPixel(screen, x, y).0 == u32::from_be_bytes([0, record::RED as u8, (record::RED >> 8) as u8, (record::RED >> 16) as u8]);
            let (edge, inside) = ([(299, 450), (700, 450), (500, 299), (500, 600)].map(|p| red(p.0, p.1)), [(300, 450), (699, 450), (500, 300), (500, 599)].map(|p| red(p.0, p.1)));
            ReleaseDC(None, screen);
            let _ = DestroyWindow(hwnd);
            assert_eq!((edge, inside), ([true; 4], [false; 4]));
        }
        assert_eq!(sys::foreground(), front);
    }

    /// Reads the screen into memory and forgets it. Its windows are far from the monitors and never
    /// seen, the keyboard stays where it is, and the clipboard is not touched:
    /// `cargo test how_long -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn how_long_it_takes() {
        use std::collections::BTreeMap;
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        still::load_font();
        register();
        sys::init_com();
        let windows: Vec<HWND> = monitors().iter().filter_map(|_| window()).collect();
        let mut times: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        let ms = |start: Instant| start.elapsed().as_secs_f64() * 1000.0;
        for round in 0..30 {
            std::thread::sleep(Duration::from_millis(73));
            let mut note = |name: String, time: f64| if round > 0 { times.entry(name).or_default().push(time) };
            let (start, mut n) = (Instant::now(), 0);
            // They stay cloaked too
            let far = |hwnd: HWND, area: &RECT, draw: &mut dyn FnMut()| unsafe {
                let (wide, tall) = still::size(area);
                let _ = SetWindowPos(hwnd, None, -32000, -32000, wide, tall, SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW);
                draw();
                let _ = ValidateRect(hwnd, None);
            };
            let mut open = Open::new(&windows, far, None, |what| {
                n += 1;
                note(format!("{n}. {what}, since the key"), ms(start));
            }).unwrap();
            let _ = unsafe { windows::Win32::Graphics::Dwm::DwmFlush() };
            note("9. all of them went to the screen, since the key".into(), ms(start));
            // A drag: how long each new picture of it takes
            let (hwnd, area) = open.windows[0];
            open.still.move_to((area.left + 200, area.top + 200));
            open.still.press();
            open.still.move_to((area.left + 1400, area.top + 875));
            let marked = still::common(&open.still.marked(), &area);
            let start = Instant::now();
            open.draw(hwnd, &area, &marked);
            note("a. drawing a drag of 1200x675".into(), ms(start));
            // Letting go
            let start = Instant::now();
            let cut = open.still.cut(&RECT { left: area.left, top: area.top, right: area.left + 1200, bottom: area.top + 675 }).unwrap();
            let picture = dib(&cut).unwrap();
            note("b. release to clipboard, 1200x675".into(), ms(start));
            let _ = unsafe { GlobalFree(picture) };
            let start = Instant::now();
            let cut = open.still.cut(&area).unwrap();
            let picture = dib(&cut).unwrap();
            note("c. release to clipboard, a monitor".into(), ms(start));
            let _ = unsafe { GlobalFree(picture) };
            windows.iter().for_each(|w| { let _ = unsafe { ShowWindow(*w, SW_HIDE) }; });
            if round % 5 == 0 {
                let start = Instant::now();
                png(&cut).unwrap();
                note("d. PNG of a monitor, after it".into(), ms(start));
            }
        }
        for (name, mut t) in times {
            t.sort_by(f64::total_cmp);
            println!("{name:55} median {:6.1} ms, worst {:6.1} ms, {} times", t[t.len() / 2], t[t.len() - 1], t.len());
        }
        assert!(windows.iter().all(|w| unsafe { DestroyWindow(*w) }.is_ok()));
    }
}
