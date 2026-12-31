//! `metal --cube <folder>`: turns the main monitor once, beside a Metal that is in use, and keeps what was on the
//! screen. A window of its own that appears behind the block takes the place of another workspace. It waits until
//! nobody has used the computer for some seconds, and takes neither the focus nor the mouse.
use super::*;
use crate::melt::copy;
use std::fmt::Write;
use std::time::Instant;
use windows::Win32::Graphics::Gdi::{COLOR_HIGHLIGHT, GetSysColorBrush};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::core::w;

pub fn asked() -> bool {
    std::env::args().nth(1).as_deref() == Some("--cube")
}

pub fn run(monitor: (i32, i32)) {
    std::thread::spawn(move || {
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let folder = std::env::args().nth(2).unwrap_or(".".into());
        let _ = std::fs::create_dir_all(&folder);
        let log = turn(monitor, &folder);
        let _ = std::fs::write(format!("{folder}/log.txt"), log);
        crate::quit();
    });
}

/// It has to be pumped by the thread that made it
fn stand_in(r: RECT) -> isize {
    let (send, made) = channel();
    std::thread::spawn(move || unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        unsafe extern "system" fn proc(h: HWND, m: u32, w: windows::Win32::Foundation::WPARAM, l: windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::LRESULT {
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        let instance = GetModuleHandleW(None).unwrap_or_default();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: w!("MetalStandIn"), hbrBackground: GetSysColorBrush(COLOR_HIGHLIGHT), ..Default::default() });
        let h = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, w!("MetalStandIn"), w!(""), WS_POPUP, r.left, r.top, r.right - r.left, r.bottom - r.top, None, None, instance, None);
        let _ = send.send(h.map_or(0, |h| h.0 as isize));
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
    made.recv().unwrap_or(0)
}

fn apart(a: &[u8], b: &[u8]) -> f32 {
    let sum: u64 = a.chunks_exact(4).zip(b.chunks_exact(4)).map(|(a, b)| (0..3).map(|i| a[i].abs_diff(b[i]) as u64).max().unwrap_or(0)).sum();
    sum as f32 / (a.len() / 4).max(1) as f32
}

fn turn(monitor: (i32, i32), folder: &str) -> String {
    let (mut log, start) = (String::new(), Instant::now());
    let Some((screen, shared, _)) = on(monitor) else { return "sem monitor".into() };
    while !shared.ready.load(Ordering::Acquire) || shared.busy.load(Ordering::Acquire) || crate::tiler::trial::idle() < 3 {
        if start.elapsed() > Duration::from_secs(50) {
            return format!("não começou: pronto={} parado há {} s\n", shared.ready.load(Ordering::Acquire), crate::tiler::trial::idle());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // Only a part of the screen, that the stand-in covers later
    let (w, h) = (screen.size.0 as i32, screen.size.1 as i32);
    let part = RECT { left: monitor.0 + w / 4, top: monitor.1 + h / 4, right: monitor.0 + w * 3 / 4, bottom: monitor.1 + h * 3 / 4 };
    let all = RECT { left: monitor.0, top: monitor.1, right: monitor.0 + w, bottom: monitor.1 + h };
    let other = stand_in(part);
    let before = copy(part).unwrap().2;
    let began = Instant::now();
    let ok = cover(monitor, 1.0);
    let _ = writeln!(log, "cover={ok} em {} ms", began.elapsed().as_millis());
    let _ = writeln!(log, "coberta e igual: diferença {:.2}", apart(&before, &copy(part).unwrap().2));
    let _ = unsafe { SetWindowPos(HWND(other as _), None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW) };
    uncover(monitor);
    let mut kept = vec![];
    while shared.busy.load(Ordering::Acquire) && began.elapsed() < Duration::from_secs(4) {
        if let Some(c) = copy(all) {
            kept.push((began.elapsed().as_millis(), c));
        }
        std::thread::sleep(Duration::from_millis(45));
    }
    let _ = writeln!(log, "livre={} depois de {} ms", !shared.busy.load(Ordering::Acquire), began.elapsed().as_millis());
    std::thread::sleep(Duration::from_millis(60));
    let blue = copy(part).unwrap().2;
    let mean = |px: &[u8]| (0..3).map(|i| px.iter().skip(i).step_by(4).map(|c| *c as u64).sum::<u64>() / (px.len() as u64 / 4)).collect::<Vec<_>>();
    let _ = writeln!(log, "no fim, o que está atrás: {:?}", mean(&blue));
    for (at, (w, h, px)) in kept {
        let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
        out.extend(px.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]));
        let _ = std::fs::write(format!("{folder}/{at:04}.ppm"), out);
    }
    log
}
