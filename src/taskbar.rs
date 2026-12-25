//! Windows' own taskbar, and the space the bar and the dock reserve in its place.
use crate::place;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

fn all() -> Vec<HWND> {
    let mut out = vec![];
    unsafe {
        if let Ok(h) = FindWindowW(w!("Shell_TrayWnd"), None) {
            out.push(h);
        }
        let mut last = HWND::default();
        while let Ok(h) = FindWindowExW(None, last, w!("Shell_SecondaryTrayWnd"), None) {
            out.push(h);
            last = h;
        }
    }
    out
}

fn data() -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() }
}

/// ABS_AUTOHIDE and ABS_ALWAYSONTOP
fn state() -> u32 {
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data()) as u32 }
}

/// The state to go back to. A hidden taskbar at the start was left by a `metal` that ended without
/// its guard, and then hiding by itself was not the user's choice
pub fn original() -> u32 {
    let shown = all().first().is_none_or(|&h| unsafe { IsWindowVisible(h) }.as_bool());
    if shown { state() } else { state() & !ABS_AUTOHIDE }
}

fn set_state(state: u32) {
    let mut d = APPBARDATA { lParam: LPARAM(state as isize), hWnd: all().first().copied().unwrap_or_default(), ..data() };
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut d) };
}

/// Explorer shows it again by itself now and then, so this is called often
pub fn hide() {
    for h in all() {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                // Without this it would keep its space even while hidden
                if state() & ABS_AUTOHIDE == 0 {
                    set_state(ABS_AUTOHIDE);
                }
                let _ = ShowWindow(h, SW_HIDE);
            }
        }
    }
}

pub fn show(state: u32) {
    set_state(state);
    for h in all() {
        let _ = unsafe { ShowWindow(h, SW_SHOWNA) };
    }
}

/// Another `metal` that waits for this one to end, however it ends, and gives the taskbar back
pub fn guard(state: u32) {
    use std::os::windows::process::CommandExt;
    let Ok(exe) = std::env::current_exe() else { return };
    let args = ["--guard".to_string(), std::process::id().to_string(), state.to_string()];
    let _ = std::process::Command::new(exe).args(args).creation_flags(0x0800_0000).spawn();
}

pub fn run_guard(pid: u32, state: u32) {
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(p, INFINITE);
        }
    }
    show(state);
}

/// The thread that keeps the space
static KEEPER: AtomicU32 = AtomicU32::new(0);
const AGAIN: u32 = WM_APP + 1;

/// The dock moved or has another size
pub fn restyle() {
    let _ = unsafe { PostThreadMessageW(KEEPER.load(Ordering::Acquire), AGAIN, WPARAM(0), LPARAM(0)) };
}

static DIRTY: OnceLock<std::sync::mpsc::Sender<()>> = OnceLock::new();

/// Something changed that Windows doesn't tell
pub fn nudge() {
    if let Some(d) = DIRTY.get() {
        let _ = d.send(());
    }
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 && !hwnd.is_invalid() && let Some(d) = DIRTY.get() {
        let _ = d.send(());
    }
}

unsafe extern "system" fn window_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// Asks Windows to keep `rect` free. An empty one gives the space back
unsafe fn reserve(hwnd: HWND, edge: u32, rect: RECT) {
    let mut d = APPBARDATA { hWnd: hwnd, uCallbackMessage: WM_APP, uEdge: edge, rc: rect, ..data() };
    unsafe {
        SHAppBarMessage(ABM_REMOVE, &mut d);
        if rect.right > rect.left && rect.bottom > rect.top {
            SHAppBarMessage(ABM_NEW, &mut d);
            d.rc = rect;
            SHAppBarMessage(ABM_SETPOS, &mut d);
        }
    }
}

/// Keeps the space free and tells `dirty` when windows open, close, change name or take the focus.
/// Windows needs a window for each side: these are never shown
pub fn run(dirty: std::sync::mpsc::Sender<()>) {
    let _ = DIRTY.set(dirty);
    std::thread::spawn(move || unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = w!("MetalReserve");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance.into(), lpszClassName: class, ..Default::default() });
        let window = || CreateWindowExW(WS_EX_TOOLWINDOW, class, PCWSTR::null(), WS_POPUP, 0, 0, 0, 0, None, None, instance, None).unwrap_or_default();
        let docks: Vec<_> = place::screens().iter().map(|s| (*s, window())).collect();
        for s in place::screens() {
            reserve(window(), ABE_TOP, s.bar());
        }
        let keep = || {
            for (s, hwnd) in &docks {
                let (rect, bottom) = s.dock();
                reserve(*hwnd, if bottom { ABE_BOTTOM } else { ABE_RIGHT }, rect);
            }
        };
        keep();
        for (first, last) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
        ] {
            SetWinEventHook(first, last, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        }
        let mut msg = MSG::default();
        // Its queue exists by now
        KEEPER.store(GetCurrentThreadId(), Ordering::Release);
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.hwnd.is_invalid() && msg.message == AGAIN {
                keep();
            }
            DispatchMessageW(&msg);
        }
    });
}
