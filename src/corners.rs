//! Rounds the corners of what the bar and the dock leave free, so windows that fill it look round.
//! Windows 10 can't round the windows themselves: cutting them leaves the title bar square. The
//! corners of windows that don't fill it are in `frames.rs`.
//! Each corner is a tiny picture of the bar's color that lets clicks through.
use crate::place::{self, Screen};
use rune::Pixels;
use std::sync::Mutex;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// One of the four corners of what is free on a monitor
struct Fixed {
    screen: Screen,
    right: bool,
    bottom: bool,
    hwnd: isize,
}

static WINDOWS: Mutex<Vec<Fixed>> = Mutex::new(vec![]);
/// The monitors where something is in full screen
static FULL: Mutex<Vec<(i32, i32)>> = Mutex::new(vec![]);

/// How much of each pixel stays outside the curve, 0 to 255. The curve's center is at the bottom right
pub fn mask(size: usize) -> Vec<u8> {
    const STEPS: usize = 8;
    let r = size as f32;
    let outside = |x: usize, y: usize| {
        let at = |p: usize, s: usize| r - (p as f32 + (s as f32 + 0.5) / STEPS as f32);
        let n = (0..STEPS * STEPS).filter(|s| at(x, s % STEPS).hypot(at(y, s / STEPS)) > r).count();
        (n * 255 / (STEPS * STEPS)) as u8
    };
    (0..size * size).map(|i| outside(i % size, i / size)).collect()
}

/// The radius of the big corners on a monitor of this scale
pub fn pixels(scale: f64) -> i32 {
    (crate::look::radius() as f64 * scale).round() as i32
}

/// The same corner as a picture, for the dock: one that hides brings its own
pub fn picture(size: usize, flip: (bool, bool)) -> Pixels {
    type Made = ((usize, (bool, bool), u32), Pixels);
    static MADE: Mutex<Vec<Made>> = Mutex::new(vec![]);
    let color = crate::themes::bar().bg;
    let key = (size, flip, color);
    let mut all = MADE.lock().unwrap();
    if let Some(m) = all.iter().find(|m| m.0 == key) {
        return m.1.clone();
    }
    let ([_, r, g, b], mask) = (color.to_be_bytes(), mask(size));
    let from = |p: usize, flip: bool| if flip { size - 1 - p } else { p };
    let px = (0..size * size).flat_map(|i| [r, g, b, mask[from(i / size, flip.1) * size + from(i % size, flip.0)]]).collect();
    let made = Pixels::from_rgba(size as u32, size as u32, px);
    all.retain(|m| m.0.2 == color);
    all.push((key, made.clone()));
    made
}

pub fn run() {
    std::thread::spawn(move || unsafe {
        for &screen in place::screens() {
            for (right, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
                if let Some(h) = window(true) {
                    WINDOWS.lock().unwrap().push(Fixed { screen, right, bottom, hwnd: h.0 as isize });
                }
            }
        }
        restyle();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
}

/// Draws them with the radius of now
pub fn restyle() {
    let [_, r, g, b] = crate::themes::bar().bg.to_be_bytes();
    for f in WINDOWS.lock().unwrap().iter() {
        let radius = pixels(f.screen.scale);
        if radius > 0 {
            let area = f.screen.free();
            let x = if f.right { area.right - radius } else { area.left };
            let y = if f.bottom { area.bottom - radius } else { area.top };
            draw(HWND(f.hwnd as _), (x, y), radius, &mask(radius as usize), (f.right, f.bottom), |_, _| [r, g, b]);
        }
    }
    show();
}

fn show() {
    let full = FULL.lock().unwrap().clone();
    for f in WINDOWS.lock().unwrap().iter() {
        let how = if full.contains(&f.screen.at) || pixels(f.screen.scale) < 1 { SW_HIDE } else { SW_SHOWNOACTIVATE };
        let _ = unsafe { ShowWindowAsync(HWND(f.hwnd as _), how) };
    }
}

/// A hidden window for a corner. Its thread has to read messages
pub fn window(topmost: bool) -> Option<HWND> {
    let mut style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    if topmost {
        style |= WS_EX_TOPMOST;
    }
    unsafe { CreateWindowExW(style, w!("Static"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None) }.ok()
}

/// Draws a corner and puts it in its place. `color` gives red, green and blue of a pixel
pub fn draw(hwnd: HWND, (x, y): (i32, i32), size: i32, mask: &[u8], flip: (bool, bool), color: impl Fn(i32, i32) -> [u8; 3]) {
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size, biHeight: -size, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else { return };
        let n = size as usize;
        let px = std::slice::from_raw_parts_mut(bits as *mut [u8; 4], n * n);
        for (i, p) in px.iter_mut().enumerate() {
            let (x, y) = (i % n, i / n);
            let a = mask[if flip.1 { n - 1 - y } else { y } * n + if flip.0 { n - 1 - x } else { x }];
            let [r, g, b] = if a == 0 { [0; 3] } else { color(x as i32, y as i32) };
            let by = |c: u8| (c as u32 * a as u32 / 255) as u8;
            *p = [by(b), by(g), by(r), a];
        }
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, bitmap);
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let (at, size) = (POINT { x, y }, SIZE { cx: size, cy: size });
        let _ = UpdateLayeredWindow(hwnd, None, Some(&at), Some(&size), dc, Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap);
    }
}

/// They go away while something is in full screen
pub fn cover(full: Vec<(i32, i32)>) {
    *FULL.lock().unwrap() = full;
    show();
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_curve_is_smooth() {
        let m = super::mask(16);
        assert_eq!((m[0], m[16 * 16 - 1]), (255, 0));
        assert!(m.iter().any(|a| (1..255).contains(a)));
        assert!((0..16).all(|x| (0..16).all(|y| m[y * 16 + x] == m[x * 16 + y])));
    }
}
