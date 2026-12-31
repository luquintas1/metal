//! The glass of the Frosted theme. Rune blurs what is inside its own windows, and only asks for
//! what is behind them on Windows 11. So the spotlight and the panels take a picture of the
//! screen just before they open, and show it blurred: it stands still, and costs nothing after.
//! The bar and the dock never have windows behind: their glass is a soft light with the accent.
use crate::{look, themes};
use rune::{Color, El, Pixels, SurfaceFit, el};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

type Rgb = [f32; 3]; // 0 to 1, as they are on the screen

/// Side of the squares the picture is made of before the blur, in points
const CELL: usize = 8;

/// Small, and already blurred
struct Scene {
    wide: usize,
    px: Vec<Rgb>,
}

/// Where something opens
#[derive(Clone, Copy, PartialEq)]
pub enum Place {
    Middle,
    /// The settings, in the middle of the screen. They come after the spotlight, that would be in the picture
    Settings,
    /// Under the end of the bar
    Corner,
    /// The menu of the dock, from the corner of the monitor, in points
    At(i32, i32),
}

impl Place {
    fn size(self) -> (f32, f32) {
        match self {
            Place::Middle => crate::spot::SIZE,
            Place::Corner => crate::panel::SIZE,
            Place::Settings => crate::panel::ROOM,
            Place::At(..) => crate::menu::SIZE,
        }
    }
}

struct Shot {
    place: Place,
    scene: Scene,
    /// What was made of it, for each width
    made: Vec<(u32, Pixels)>,
}

static SHOTS: Mutex<Vec<Shot>> = Mutex::new(vec![]);
/// Where each monitor starts, and its scale
static SCREENS: OnceLock<Vec<((i32, i32), f64)>> = OnceLock::new();

pub fn screens(all: Vec<((i32, i32), f64)>) {
    let _ = SCREENS.set(all);
}

/// Before something opens. In the other themes only the settings need it, because that is where
/// the theme is changed, and nothing waits for it: what opens is still invisible at first
pub fn shoot(place: Place) {
    let shoot = move || {
        let scene = take(place);
        let mut all = SHOTS.lock().unwrap();
        // The one of the settings waits for them
        all.retain(|s| s.place != place && s.place == Place::Settings);
        all.extend(scene.map(|scene| Shot { place, scene, made: vec![] }));
    };
    if themes::now().glass {
        shoot();
    } else if place == Place::Settings {
        std::thread::spawn(shoot);
    }
}

fn take(place: Place) -> Option<Scene> {
    let (mut w, mut h) = place.size();
    unsafe {
        let (mut mouse, mut info) = (POINT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
        GetCursorPos(&mut mouse).ok()?;
        if !GetMonitorInfoW(MonitorFromPoint(mouse, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
            return None;
        }
        let r = info.rcMonitor;
        let scale = SCREENS.get()?.iter().find(|s| s.0 == (r.left, r.top))?.1;
        let px = |points: f32| (points as f64 * scale).round() as i32;
        // The same places as in `spot.rs` and `panel.rs`
        let (x, y) = match place {
            Place::Middle => ((r.left + r.right - px(w)) / 2, r.top + px(look::MIDDLE)),
            Place::Settings => {
                let screen = ((r.right - r.left) as f64 / scale, (r.bottom - r.top) as f64 / scale);
                let [x, y, wide, tall] = crate::panel::modal((screen.0 as f32, screen.1 as f32));
                (w, h) = (wide, tall);
                (r.left + px(x), r.top + px(y))
            }
            Place::Corner => (r.right - px(crate::place::right() + 8.0 + w), r.top + px(look::BAR + 8.0)),
            Place::At(x, y) => (r.left + px(x as f32), r.top + px(y as f32)),
        };
        let (wide, tall) = (px(w), px(h).min(r.bottom - y));
        let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: wide, biHeight: -tall, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &BITMAPINFO { bmiHeader: header, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(screen);
        let old = SelectObject(dc, bitmap);
        let done = BitBlt(dc, 0, 0, wide, tall, screen, x, y, SRCCOPY).is_ok();
        let _ = GdiFlush();
        let scene = done.then(|| scene(std::slice::from_raw_parts(bits as *const [u8; 4], (wide * tall) as usize), wide as usize, CELL as f64 * scale));
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        let _ = DeleteObject(bitmap);
        scene
    }
}

/// `px` are blue, green, red
fn scene(px: &[[u8; 4]], wide: usize, cell: f64) -> Scene {
    let tall = px.len() / wide;
    let count = |n: usize| ((n as f64 / cell).ceil() as usize).max(1);
    let edge = |i: usize, n: usize| ((i as f64 * cell).round() as usize).min(n);
    let (w, h) = (count(wide), count(tall));
    let square = |x: usize, y: usize| {
        let (mut sum, mut n) = ([0u32; 3], 0);
        for row in edge(y, tall)..edge(y + 1, tall) {
            for p in &px[row * wide..][edge(x, wide)..edge(x + 1, wide)] {
                sum = [sum[0] + p[2] as u32, sum[1] + p[1] as u32, sum[2] + p[0] as u32];
                n += 1;
            }
        }
        sum.map(|c| c as f32 / (n.max(1) as f32 * 255.0))
    };
    let mut px: Vec<Rgb> = (0..w * h).map(|i| square(i % w, i / w)).collect();
    // Three of these look the same as a real blur, of 20 points
    for _ in 0..3 {
        px = smear(&px, w, h, 1, w);
        px = smear(&px, h, w, w, 1);
    }
    Scene { wide: w, px }
}

/// The mean of each five in a line of `n`, for all the `lines`
fn smear(px: &[Rgb], n: usize, lines: usize, step: usize, next: usize) -> Vec<Rgb> {
    let mut out = px.to_vec();
    for line in 0..lines {
        for i in 0..n {
            let mut sum = [0.0; 3];
            for k in 0..5 {
                let from = px[line * next + (i + k).saturating_sub(2).min(n - 1) * step];
                sum = std::array::from_fn(|c| sum[c] + from[c] / 5.0);
            }
            out[line * next + i * step] = sum;
        }
    }
    out
}

fn rgb(c: u32) -> Rgb {
    [c >> 16, c >> 8, c].map(|c| (c & 0xff) as f32 / 255.0)
}

fn lit(c: Rgb) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// How much of what is behind comes through, and how bright that can be: letters have to be read
/// also over a white page
const THROUGH: f32 = 0.54;
const BRIGHTEST: f32 = 0.33;

fn glass(behind: Rgb, base: Rgb) -> Rgb {
    let light = lit(behind);
    let less = if light > BRIGHTEST { BRIGHTEST / light } else { 1.0 };
    // Blurred colors look tired
    std::array::from_fn(|c| base[c] * (1.0 - THROUGH) + ((light + (behind[c] - light) * 1.3) * less).clamp(0.0, 1.0) * THROUGH)
}

/// The grain of the glass. It also hides the steps between dark colors
fn grain(x: usize, y: usize) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
    n = (n ^ (n >> 15)).wrapping_mul(0x2c1b_3c6d);
    n ^= n >> 12;
    ((n & 0xff) as f32 / 255.0 - 0.5) * 3.5 / 255.0
}

/// `color` is asked for one row at a time
fn paint<C: Fn(usize) -> Rgb>(w: usize, h: usize, row: impl Fn(usize) -> C) -> Pixels {
    let mut out = vec![255; w * h * 4];
    for (y, line) in out.chunks_exact_mut(w * 4).enumerate() {
        let color = row(y);
        for (x, p) in line.chunks_exact_mut(4).enumerate() {
            let (c, g) = (color(x), grain(x, y));
            for i in 0..3 {
                p[i] = ((c[i] + g) * 255.0 + 0.5) as u8; // Stops at 0 and 255 by itself
            }
        }
    }
    Pixels::from_rgba(w as u32, h as u32, out)
}

fn between(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t)
}

/// The two squares of `n` around a point, and how far it is from the first to the second
fn around(at: f32, n: usize) -> (usize, usize, f32) {
    let at = (at / CELL as f32 - 0.5).clamp(0.0, (n - 1) as f32);
    (at as usize, (at as usize + 1).min(n - 1), at.fract())
}

impl Scene {
    /// The squares at a height
    fn row(&self, y: f32) -> Vec<Rgb> {
        let (a, b, t) = around(y, self.px.len() / self.wide);
        (0..self.wide).map(|x| between(self.px[a * self.wide + x], self.px[b * self.wide + x], t)).collect()
    }

    #[cfg(test)]
    fn at(&self, x: f32, y: f32) -> Rgb {
        let (row, (a, b, t)) = (self.row(y), around(x, self.wide));
        between(row[a], row[b], t)
    }
}

/// For when there is no picture: the accent and a cold light, from somewhere behind
fn made_up(w: f32, h: f32) -> Scene {
    let accent = rgb(crate::settings::now().accent);
    let (wide, tall) = ((w / CELL as f32).ceil() as usize, (h / CELL as f32).ceil() as usize);
    let spot = |x: f32, y: f32, at: (f32, f32)| (-((x - at.0).powi(2) + (y - at.1).powi(2)) / 0.08).exp();
    let px = (0..wide * tall).map(|i| {
        let (x, y) = ((i % wide) as f32 / wide as f32, (i / wide) as f32 / wide as f32);
        let (a, b) = (spot(x, y, (0.15, 0.0)), spot(x, y, (0.85, 0.4)));
        std::array::from_fn(|c| 0.05 + accent[c] * a * 0.6 + [0.35, 0.45, 0.6][c] * b * 0.6)
    });
    Scene { wide, px: px.collect() }
}

/// Behind everything in the spotlight and the panels, `size` big. Nothing in the other themes
pub fn sheet(place: Place, size: (f32, f32)) -> Option<El> {
    let theme = themes::now();
    if !theme.glass {
        return None;
    }
    let base = rgb(theme.bg);
    let make = |scene: &Scene| {
        // Something smaller is in the middle of the picture. The one of the settings is as big as them
        let left = if place == Place::Settings { 0.0 } else { (place.size().0 - size.0) / 2.0 };
        let columns: Vec<_> = (0..size.0 as usize).map(|x| around(left + x as f32 + 0.5, scene.wide)).collect();
        paint(size.0 as usize, size.1 as usize, |y| {
            let edge = 0.05 * (1.0 - y as f32 / 140.0).max(0.0).powi(2);
            let row: Vec<Rgb> = scene.row(y as f32 + 0.5).into_iter().map(|c| glass(c, base).map(|c| c + edge)).collect();
            let columns = &columns;
            move |x| {
                let (a, b, t) = columns[x];
                between(row[a], row[b], t)
            }
        })
    };
    let mut shots = SHOTS.lock().unwrap();
    let pixels = match shots.iter_mut().find(|s| s.place == place) {
        Some(s) => match s.made.iter().find(|m| m.0 == size.0 as u32) {
            Some(made) => made.1.clone(),
            None => {
                let made = make(&s.scene);
                s.made.push((size.0 as u32, made.clone()));
                made
            }
        },
        None => {
            drop(shots);
            kept((size.0 as u32, size.1 as u32), || make(&made_up(place.size().0, place.size().1)))
        }
    };
    Some(el().absolute(0.0, 0.0).size(size.0, size.1).pixels_fit(&pixels, SurfaceFit::Stretch))
}

/// The ones that only change with the accent. Drawn again only then, for each size
fn kept(size: (u32, u32), make: impl FnOnce() -> Pixels) -> Pixels {
    static KEPT: Mutex<Vec<((u32, u32), u32, Pixels)>> = Mutex::new(vec![]);
    let accent = crate::settings::now().accent;
    let mut all = KEPT.lock().unwrap();
    if let Some(k) = all.iter().find(|k| (k.0, k.1) == (size, accent)) {
        return k.2.clone();
    }
    all.retain(|k| k.0 != size);
    let made = make();
    all.push((size, accent, made.clone()));
    made
}

/// Behind the bar, and the dock at the right. The light comes from the edge of the screen and ends
/// before the windows, where the round corners (`corners.rs`) have the plain color
pub fn light(size: (f32, f32)) -> Option<El> {
    light_from(size, false)
}

/// `low`: at the bottom of the screen
pub fn light_from((w, h): (f32, f32), low: bool) -> Option<El> {
    let theme = themes::now();
    if !theme.glass || w < 1.0 || h < 1.0 {
        return None;
    }
    let (base, accent) = (rgb(theme.bg), rgb(crate::settings::now().accent));
    let size = (w.round() as u32, h.round() as u32);
    let pixels = kept(size, || {
        let wide = w > h;
        paint(size.0 as usize, size.1 as usize, |y| move |x| {
            let (x, y) = ((x as f32 + 0.5) / w, (y as f32 + 0.5) / h);
            let (along, near) = if wide { (x, if low { y } else { 1.0 - y }) } else { (y, x) };
            let spot = |at: f32, size: f32| (-((along - at) / size).powi(2)).exp();
            let (warm, cold) = if wide { (spot(0.08, 0.16) + spot(0.72, 0.2), spot(0.4, 0.22) + spot(1.0, 0.12)) } else { (spot(0.55, 0.2), spot(0.0, 0.25) + spot(1.0, 0.2)) };
            let near = near * near;
            std::array::from_fn(|c| base[c] + near * (accent[c] * warm * 0.26 + [0.16, 0.2, 0.26][c] * cold + 0.03))
        })
    });
    Some(el().absolute(0.0, 0.0).size(w, h).pixels_fit(&pixels, SurfaceFit::Stretch))
}

/// A bit of light over the glass
pub fn veil(a: f32) -> Color {
    Color::WHITE.alpha(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::themes::{THEMES, contrast};

    #[test]
    fn letters_are_read_over_anything() {
        let theme = THEMES.iter().find(|t| t.glass).unwrap();
        for behind in [0x000000, 0xffffff, 0xffff00, 0x00ff00, 0x0000ff, 0xff0000, 0x808080] {
            let c = glass(rgb(behind), rgb(theme.bg)).map(|c| ((c + 0.05) * 255.0) as u32);
            let over = c[0] << 16 | c[1] << 8 | c[2];
            for (color, least) in [(theme.ink, 7.0), (theme.muted, 4.5), (theme.faint, 3.0)] {
                assert!(contrast(color, over) >= least, "{color:06x} over {behind:06x} ({over:06x}): {}", contrast(color, over));
            }
        }
    }

    #[test]
    fn the_blur_keeps_the_light_and_loses_the_shapes() {
        // Stripes of 4 pixels, white at the left half and black at the right one
        let (w, h) = (320, 160);
        let px: Vec<[u8; 4]> = (0..w * h).map(|i| if i % w < w / 2 && i / w % 8 < 4 { [255; 4] } else { [0; 4] }).collect();
        let s = scene(&px, w, CELL as f64);
        assert_eq!((s.wide, s.px.len()), (40, 40 * 20));
        assert!((s.at(20.0, 80.0)[0] - 0.5).abs() < 0.01 && s.at(300.0, 80.0)[0] < 0.01);
        let across: Vec<f32> = (0..w).map(|x| s.at(x as f32, 80.0)[1]).collect();
        assert!(across.windows(2).all(|p| p[1] <= p[0] + 1e-5 && p[0] - p[1] < 0.02), "it goes down slowly");
        // Red and blue are not swapped
        let red = scene(&[[0, 0, 255, 255]; 64], 8, CELL as f64);
        assert_eq!(red.px, [[1.0, 0.0, 0.0]]);
    }

    /// How long opening the spotlight waits for the picture. Needs a screen
    #[test]
    #[ignore]
    fn takes_little_time() {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut mouse = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut mouse);
            let _ = GetMonitorInfoW(MonitorFromPoint(mouse, MONITOR_DEFAULTTONEAREST), &mut info);
        }
        screens(vec![((info.rcMonitor.left, info.rcMonitor.top), 1.0)]);
        crate::settings::change(|s| s.theme = themes::find("Frosted").unwrap());
        for _ in 0..8 {
            let start = std::time::Instant::now();
            shoot(Place::Middle);
            let taken = start.elapsed();
            assert!(!SHOTS.lock().unwrap().is_empty());
            sheet(Place::Middle, crate::spot::SIZE);
            println!("picture {taken:?}, with the glass {:?}", start.elapsed());
        }
    }
}
