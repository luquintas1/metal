//! `metal --game out.txt`: a window like the one of a game, in a program of its own, and whether the
//! windows of metal and its shortcut go out of its way and come back. The bars of the example are
//! over the ones in use for some seconds, so it waits until nobody is using the computer.
use crate::hub::Hub;
use crate::{sys, worker};
use std::fmt::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

unsafe extern "system" fn window_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// The game: `--a-game left top width height class`, until it is stopped
pub fn pretend(args: &[String]) {
    let n = |i: usize| args.get(i).and_then(|a| a.parse::<i32>().ok()).unwrap_or(0);
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let brush = windows::Win32::Graphics::Gdi::GetSysColorBrush(windows::Win32::Graphics::Gdi::COLOR_HIGHLIGHT);
        let class = HSTRING::from(args.get(4).map_or("A game", |a| a));
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance.into(), lpszClassName: windows::core::PCWSTR(class.as_ptr()), hbrBackground: brush, ..Default::default() });
        let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), &class, w!("Um jogo de teste"), WS_POPUP | WS_VISIBLE, n(0), n(1), n(2), n(3), None, None, instance, None) else { return };
        // It is in the background, and only who had the last input may take the focus
        let input = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
        SendInput(&[input], size_of::<INPUT>() as i32);
        let _ = SetForegroundWindow(h);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    }
}

/// Until nobody uses the computer. `now` at the end: only a moment
pub fn wait() {
    let (start, long) = (Instant::now(), if std::env::args().nth(3).as_deref() == Some("now") { 3 } else { 45 });
    while crate::tiler::trial::idle() < long {
        if start.elapsed() > Duration::from_secs(540) {
            let _ = std::fs::write(std::env::args().nth(2).unwrap_or_default(), "em uso o tempo todo\n");
            std::process::exit(2);
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// The visible windows of this program that are over a monitor
pub fn mine((left, top): (i32, i32)) -> usize {
    unsafe extern "system" fn each(hwnd: HWND, out: LPARAM) -> BOOL {
        unsafe { (*(out.0 as *mut Vec<HWND>)).push(hwnd) };
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
    let size = sys::displays().into_iter().find(|d| d.0 == (left, top)).map_or((0, 0), |d| d.1);
    all.retain(|&h| unsafe {
        let (mut pid, mut r) = (0, RECT::default());
        GetWindowThreadProcessId(h, Some(&mut pid));
        let _ = GetWindowRect(h, &mut r);
        let there = r.right > left && r.left < left + size.0 as i32 && r.bottom > top && r.top < top + size.1 as i32;
        pid == std::process::id() && IsWindowVisible(h).as_bool() && r.right > r.left && there && GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0
    });
    all.len()
}

/// Whether another program could have the shortcut now
fn free() -> bool {
    unsafe {
        let got = RegisterHotKey(None, 77, MOD_CONTROL | MOD_ALT | MOD_SHIFT, VK_F22.0 as u32).is_ok();
        let _ = UnregisterHotKey(None, 77);
        got
    }
}

pub fn run(hub: Arc<Hub>) {
    std::thread::spawn(move || {
        let out = std::env::args().nth(2).unwrap_or_default();
        let mut cover = worker::Cover::default();
        let mut log = String::new();
        let before = sys::foreground();
        let mut see = |log: &mut String, what: &str, ok: &dyn Fn() -> bool| {
            let start = Instant::now();
            let mut good = false;
            // It has to stay so for a moment
            while start.elapsed() < Duration::from_secs(4) && !good {
                for _ in 0..6 {
                    cover.look(&hub, sys::foreground(), &sys::windows(&|_| false));
                    std::thread::sleep(Duration::from_millis(50));
                    good = ok();
                    if !good {
                        break;
                    }
                }
            }
            let _ = writeln!(log, "{} {what}", if good { "ok   " } else { "FALHA" });
        };
        let all = sys::displays();
        let ((one, size), two) = (all[0], all.get(1).copied());
        see(&mut log, "no começo a barra, o dock, a ilha e as notificações estão lá, e o atalho é do metal", &|| mine(one) >= 4 && !free());
        let count = mine(one);
        let exe = std::env::current_exe().unwrap();
        let open = |(at, size): ((i32, i32), (u32, u32)), class: &str| {
            std::process::Command::new(&exe).args(["--a-game", &at.0.to_string(), &at.1.to_string(), &size.0.to_string(), &size.1.to_string(), class]).spawn().unwrap()
        };
        let title = |t: &str| sys::title(HWND(sys::foreground() as _)) == t;
        let mut game = open((one, size), "A game");
        see(&mut log, "o jogo abre: nada do metal fica no monitor dele, e o atalho fica livre", &|| title("Um jogo de teste") && mine(one) == 0 && free());
        if let Some(other) = two {
            see(&mut log, "no outro monitor, tudo continua", &|| mine(other.0) >= 3);
            // Another program is used there
            let mut page = open((other.0, (400, 300)), "Small");
            see(&mut log, "com o foco no outro monitor, o jogo continua sem nada por cima, e o atalho volta", &|| sys::class(HWND(sys::foreground() as _)) == "Small" && mine(one) == 0 && mine(other.0) >= 3 && !free());
            let _ = page.kill();
        }
        let _ = game.kill();
        see(&mut log, "o jogo fecha: tudo volta, por cima de todas", &|| mine(one) == count && !free());
        let mut video = open((one, size), "Chrome_WidgetWin_1");
        see(&mut log, "um vídeo em tela cheia: nada por cima, e o atalho continua do metal", &|| title("Um jogo de teste") && mine(one) == 0 && !free());
        let _ = video.kill();
        see(&mut log, "e volta de novo", &|| mine(one) == count && !free());
        let _ = unsafe { SetForegroundWindow(HWND(before as _)) };
        let _ = std::fs::write(out, log);
        std::process::exit(0);
    });
}
