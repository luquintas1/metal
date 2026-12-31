//! `metal --melt`: the dock and a window to try it on, beside a Metal that is in use. It ends when that window is
//! closed. `slow` makes it five times longer, and `check <folder>` clicks by itself and keeps what was seen where that
//! window is. With a title after the folder, the window with it is used, and not one of its own.
use super::*;
use crate::hub::Hub;
use crate::{dock, sys, worker};
use std::fmt::Write;
use windows::Win32::Foundation::{COLORREF, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, SendInput};
use windows::core::w;

pub fn asked() -> bool {
    std::env::args().nth(1).as_deref() == Some("--melt")
}

const TITLE: windows::core::PCWSTR = w!("Janela de teste do metal");

/// A program of its own, with a page in it: `--a-page left top width height`
pub fn page(args: &[String]) {
    let n = |i: usize| args.get(i).and_then(|a| a.parse::<i32>().ok()).unwrap_or(0);
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW { style: CS_HREDRAW | CS_VREDRAW, lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: w!("MetalPage"), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&class);
        let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("MetalPage"), TITLE, WS_OVERLAPPEDWINDOW | WS_VISIBLE, n(0), n(1), n(2), n(3), None, None, instance, None) else { return };
        let _ = SetForegroundWindow(h);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_DESTROY => PostQuitMessage(0),
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let (dc, mut r) = (BeginPaint(h, &mut p), RECT::default());
                let _ = GetClientRect(h, &mut r);
                paint(dc, r);
                let _ = EndPaint(h, &p);
            }
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        LRESULT(0)
    }
}

fn paint(dc: HDC, r: RECT) {
    let fill = |r: RECT, c: u32| unsafe {
        let brush = CreateSolidBrush(COLORREF(c));
        FillRect(dc, &r, brush);
        let _ = DeleteObject(brush);
    };
    let write = |x: i32, y: i32, size: i32, c: u32, text: &str| unsafe {
        let font = CreateFontW(-size, 0, 0, 0, if size > 24 { 700 } else { 400 }, 0, 0, 0, 0, 0, 0, 5, 0, w!("Segoe UI"));
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(c));
        let _ = TextOutW(dc, x, y, &text.encode_utf16().collect::<Vec<_>>());
        SelectObject(dc, old);
        let _ = DeleteObject(font);
    };
    fill(r, 0xfaf8f7);
    for i in 0..r.right.max(1) / 4 + 1 {
        let k = (i * 4 * 255 / r.right.max(1)) as u32;
        fill(RECT { left: i * 4, right: i * 4 + 4, top: 0, bottom: 190 }, (210 - k / 3) << 16 | (70 + k / 3) << 8 | (40 + k / 2));
    }
    write(44, 46, 46, 0xffffff, "Uma janela de verdade");
    write(46, 112, 20, 0xffffff, "Clique no ícone dela no dock para derreter, e de novo para voltar.");
    for (i, c) in [0x5a4be2u32, 0x23ac0a, 0xed8c33].into_iter().enumerate() {
        let left = 44 + i as i32 * 236;
        fill(RECT { left, right: left + 212, top: 222, bottom: 352 }, c);
        write(left + 18, 238, 30, 0xffffff, ["128", "4,2 GB", "99%"][i]);
        write(left + 18, 314, 16, 0xffffff, ["programas", "memória", "bateria"][i]);
    }
    let lines = ["O Windows não deixa desenhar na janela de outro programa.", "O que derrete é uma foto dela, posta por cima no mesmo lugar.", "A de verdade sai por trás, e volta quando o metal esfria.", "Se deu para ver a troca, o protótipo ainda não está bom."];
    for (i, l) in lines.iter().enumerate() {
        write(44, 384 + i as i32 * 34, 19, 0x4a403a, l);
    }
}

/// After there are windows. `docks`: only the one of the main monitor
pub fn run(hub: Arc<Hub>, docks: AppHandle<dock::Dock>, screen: Screen) {
    let args: Vec<String> = std::env::args().skip(2).collect();
    if args.first().is_some_and(|a| a == "slow") {
        LONG.store(3100, Ordering::Relaxed);
    }
    watch();
    std::thread::spawn(move || {
        sys::init_com();
        let f = screen.free();
        let (w, h) = ((f.right - f.left) * 3 / 5, (f.bottom - f.top) * 7 / 10);
        let at = [f.left + (f.right - f.left - w) / 3, f.top + (f.bottom - f.top - h) / 3, w, h].map(|n| n.to_string());
        let title = args.get(2).map(|c| windows::core::HSTRING::from(c.as_str()));
        let mut command = std::process::Command::new(if title.is_some() { "hostname".into() } else { std::env::current_exe().unwrap() });
        if title.is_none() {
            command.arg("--a-page").args(at);
        }
        let Ok(mut child) = command.spawn() else { return crate::quit() };
        let start = Instant::now();
        let window = loop {
            match unsafe { title.as_ref().map_or_else(|| FindWindowW(w!("MetalPage"), TITLE), |c| FindWindowW(None, c)) } {
                Ok(h) if !h.is_invalid() => break h.0 as isize,
                _ if start.elapsed() > Duration::from_secs(5) => {
                    let _ = child.kill();
                    return crate::quit();
                }
                _ => std::thread::sleep(Duration::from_millis(50)),
            }
        };
        let mut snap = (*hub.snap()).clone();
        snap.dock = worker::look();
        // The Metal in use may be on the dock too, by the same name
        for a in snap.dock.iter_mut().filter(|a| a.windows.contains(&window)) {
            a.windows = vec![window];
        }
        let key = snap.dock.iter().find(|a| a.windows.contains(&window)).map(|a| a.key.clone()).unwrap_or_default();
        let mut watch = {
            let hub = hub.clone();
            move || {
                snap.focused = 0;
                while unsafe { IsWindow(HWND(window as _)) }.as_bool() {
                    let now = sys::foreground();
                    if now != snap.focused {
                        snap.focused = now;
                        hub.publish(snap.clone());
                    }
                    std::thread::sleep(Duration::from_millis(60));
                }
            }
        };
        if args.first().is_some_and(|a| a == "check") {
            std::thread::spawn(watch);
            check(&hub, &docks, window, &key, screen, args.get(1).map_or(".", |a| a));
            let _ = child.kill();
        } else {
            watch();
        }
        crate::quit()
    });
}

/// How different two pictures are, in the worst of their pixels and on average
fn apart(a: &[u8], b: &[u8]) -> (u8, f32) {
    let (mut most, mut sum) = (0u8, 0u64);
    for (a, b) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        let d = (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0);
        (most, sum) = (most.max(d), sum + d as u64);
    }
    (most, sum as f32 / (a.len() / 4) as f32)
}

fn mouse(what: MOUSE_EVENT_FLAGS) {
    let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: what, ..Default::default() } } };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

fn check(hub: &Hub, docks: &AppHandle<dock::Dock>, window: isize, key: &str, screen: Screen, folder: &str) {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let _ = std::fs::create_dir_all(folder);
    let start = Instant::now();
    while !READY.load(Ordering::Acquire) && start.elapsed() < Duration::from_secs(12) {
        std::thread::sleep(Duration::from_millis(20));
    }
    // Who is using the computer may have clicked somewhere else
    if hub.snap().focused != window {
        let key = key.to_string();
        docks.update(move |s, tx| dock::press(s, &key, tx));
    }
    let mut log = format!("shader pronto={} em {} ms\n", READY.load(Ordering::Acquire), start.elapsed().as_millis());
    std::thread::sleep(Duration::from_millis(1500));
    let mut place = RECT::default();
    let _ = unsafe { DwmGetWindowAttribute(HWND(window as _), DWMWA_EXTENDED_FRAME_BOUNDS, &mut place as *mut _ as _, size_of::<RECT>() as u32) };
    let _ = writeln!(log, "monitor {:?} escala {} janela {place:?} foco={} icone={key}", screen.size, screen.scale, hub.snap().focused == window);
    // A part of the page, that nothing covers and no program changes
    let part = RECT { left: place.left + 40, top: place.top + 60, right: place.right - 40, bottom: place.top + 460 };
    let before = copy(part).map(|c| c.2).unwrap_or_default();
    let (mut three, mut outer) = (RECT::default(), RECT::default());
    unsafe {
        let _ = DwmGetWindowAttribute(HWND(window as _), DWMWA_CAPTION_BUTTON_BOUNDS, &mut three as *mut _ as _, size_of::<RECT>() as u32);
        let _ = GetWindowRect(HWND(window as _), &mut outer);
    }
    let button = POINT { x: outer.left + three.left + (three.right - three.left) / 6, y: place.top + 14 };
    let _ = writeln!(log, "botoes {three:?} clique {button:?}");
    let mut old = POINT::default();
    let _ = unsafe { GetCursorPos(&mut old) };
    // The mouse is only taken from who is not using it
    let start = Instant::now();
    while tiler::trial::idle() < 3 && start.elapsed() < Duration::from_secs(15) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let free = tiler::trial::idle() >= 3;
    let steps: &[(&str, u64)] = if free { &[("ida", 1000), ("volta", 1100), ("solta", 700), ("botao", 1100), ("retorno", 1100), ("maior", 1100), ("menor", 1100)] } else { &[("ida", 1000), ("volta", 1100)] };
    let _ = writeln!(log, "com o mouse: {free}");
    for &(name, long) in steps {
        let (start, pressed) = (Instant::now(), key.to_string());
        match name {
            "ida" | "volta" | "retorno" => docks.update(move |s, tx| dock::press(s, &pressed, tx)),
            _ => {
                let mut button = button;
                if matches!(name, "maior" | "menor") {
                    // The one beside it, wherever it is by now
                    let mut now = RECT::default();
                    let _ = unsafe { GetWindowRect(HWND(window as _), &mut now) };
                    let _ = unsafe { DwmGetWindowAttribute(HWND(window as _), DWMWA_CAPTION_BUTTON_BOUNDS, &mut three as *mut _ as _, size_of::<RECT>() as u32) };
                    button = POINT { x: now.left + (three.left + three.right) / 2, y: now.top + 18 };
                }
                let there = unsafe { GetAncestor(WindowFromPoint(button), GA_ROOT) }.0 as isize == window;
                let _ = writeln!(log, "{name}: clique em {button:?}, na janela: {there}");
                if !there {
                    continue;
                }
                let up = if name == "solta" { POINT { x: place.left + 300, y: place.bottom - 60 } } else { button };
                // Never on the window of another program
                if iconic(window) || sys::foreground() != window {
                    let _ = writeln!(log, "{name}: pulado");
                    continue;
                }
                std::thread::spawn(move || unsafe {
                    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                    let _ = SetCursorPos(button.x, button.y);
                    mouse(MOUSEEVENTF_LEFTDOWN);
                    std::thread::sleep(Duration::from_millis(100));
                    let _ = SetCursorPos(up.x, up.y);
                    std::thread::sleep(Duration::from_millis(60));
                    mouse(MOUSEEVENTF_LEFTUP);
                    std::thread::sleep(Duration::from_millis(40));
                    let _ = SetCursorPos(old.x, old.y);
                });
            }
        }
        let (mut n, mut kept, mut times) = (0, vec![], vec![]);
        while start.elapsed() < Duration::from_millis(long) {
            let at = start.elapsed().as_millis();
            if let Some(c) = copy(part) {
                times.push((at, apart(&before, &c.2), iconic(window)));
            }
            // All of it now and then: it takes longer. Never what is around, that is nobody's business
            if at >= n * 110 && let Some(c) = copy(place) {
                kept.push((at, c));
                n = at / 110 + 1;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        for (at, (most, mean), away) in times {
            let _ = writeln!(log, "{name} {at:>5} ms  pior={most:>3} media={mean:>6.2} minimizada={away}");
        }
        for (at, (w, h, px)) in kept {
            let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
            out.extend(px.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]));
            let _ = std::fs::write(format!("{folder}/{name}-{at:04}.ppm"), out);
        }
    }
    let ex = unsafe { GetWindowLongW(HWND(window as _), GWL_EXSTYLE) } as u32;
    let _ = writeln!(log, "no fim: minimizada={} transparente={} foco={}", iconic(window), ex & WS_EX_LAYERED.0 != 0, sys::foreground() == window);
    let _ = std::fs::write(format!("{folder}/log.txt"), log);
}
