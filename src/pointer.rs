//! The mouse pointer, of liquid metal. Windows draws it, as it draws any other, so it is never late:
//! Metal only paints its pictures and gives them to `SetSystemCursor`. The arrow melts into the hand and
//! back, and what loads is the dot of the logo: a small planet with its ring turning.
//!
//! Windows forgets these pictures when it reads its own again (`give_back`). The guard asks for that when
//! Metal ends, however it ends. Nothing is written in the settings of Windows.
use crate::{place, settings};
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

pub type V2 = [f32; 2];
pub type V3 = [f32; 3];

/// Every pointer is drawn in a square of this side, and then made as large as Windows has them
const BOX: f32 = 32.0;
/// Where the arrow and the hand point, the same in both or it would jump when one becomes the other
const TIP: V2 = [9.0, 3.0];
const MIDDLE: V2 = [16.0, 16.0];
/// Rays in each direction, for each pixel
const RAYS: usize = 4;
/// Pictures of the arrow becoming the hand. Each one stays for 1/60 s
const MELT: usize = 20;
/// Of half a turn of the ring, after which it looks the same
const TURN: usize = 60;
/// How many times the last picture of what melts comes again, or Windows would start it over before `rest`.
/// Not one that stays for long: the next pointer that moves only starts when Windows is done waiting for it
const HOLD: usize = 180;
/// In milliseconds, after which one that melted is changed for the one that is still
const REST: u32 = 600;

// ---- The shapes: how far a point is from their edge, less than 0 inside ----

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Arrow,
    Hand,
    Help,
    Beam,
    Cross,
    Up,
    /// Two points, turned by this
    Both(f32),
    All,
    No,
}

fn sub(a: V2, b: V2) -> V2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn dot(a: V2, b: V2) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
pub fn len(a: V2) -> f32 {
    dot(a, a).sqrt()
}
pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn smooth(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn turned(p: V2, a: f32) -> V2 {
    let (s, c) = a.sin_cos();
    [c * p[0] + s * p[1], c * p[1] - s * p[0]]
}

pub fn line(p: V2, a: V2, b: V2, r: f32) -> f32 {
    let (q, v) = (sub(p, a), sub(b, a));
    let t = (dot(q, v) / dot(v, v)).clamp(0.0, 1.0);
    len([q[0] - v[0] * t, q[1] - v[1] * t]) - r
}

/// With corners of `r`, which goes around `all`
fn polygon(p: V2, all: &[V2], r: f32) -> f32 {
    let (mut near, mut side) = (f32::MAX, 1.0);
    for i in 0..all.len() {
        let (a, b) = (all[i], all[(i + 1) % all.len()]);
        near = near.min(line(p, a, b, 0.0));
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            side = -side;
        }
    }
    near * side - r
}

/// The two as drops that touch
fn join(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

fn arrow(p: V2) -> f32 {
    polygon(sub(p, TIP), &[[1.1, 2.2], [1.1, 15.6], [4.9, 12.0], [10.6, 11.7]], 1.3)
}

fn hand(p: V2) -> f32 {
    let p = sub(p, TIP);
    let mut d = line(p, [0.6, 2.0], [0.6, 12.0], 1.95);
    for (x, y) in [(4.3, 8.2), (7.7, 8.9), (10.8, 10.0)] {
        d = join(d, line(p, [x, y], [x, 14.0], 1.8), 0.7);
    }
    let palm = polygon(p, &[[1.0, 13.0], [10.2, 13.0], [9.6, 17.6], [7.8, 19.6], [2.8, 19.6], [0.2, 16.6]], 2.3);
    let thumb = line(p, [-4.0, 11.6], [0.2, 16.4], 1.75);
    join(join(d, thumb, 1.2), palm, 1.6)
}

fn point_up(p: V2, top: f32) -> f32 {
    polygon(p, &[[0.0, top + 1.0], [3.2, top + 4.6], [-3.2, top + 4.6]], 0.9)
}

fn shape(s: Shape, p: V2) -> f32 {
    let m = sub(p, MIDDLE);
    match s {
        Shape::Arrow => arrow(p),
        Shape::Hand => hand(p),
        Shape::Help => {
            let q = sub(p, [25.0, 14.5]);
            // Three quarters of a ring, its tail and its dot
            let bow = if q[0] < 0.0 && q[1] > 0.0 { len(sub(q, [-2.7, 0.0])).min(len(sub(q, [0.0, 2.7]))) } else { (len(q) - 2.7).abs() } - 1.15;
            arrow(p).min(join(bow, line(q, [0.0, 2.7], [0.0, 4.4], 1.15), 0.4)).min(len(sub(q, [0.0, 8.0])) - 1.4)
        }
        Shape::Beam => {
            let q = [m[0].abs(), m[1].abs()];
            join(line(q, [0.0, 0.0], [0.0, 7.2], 0.85), line(q, [0.4, 8.0], [2.8, 8.8], 0.8), 1.2)
        }
        Shape::Cross => line(m, [-9.0, 0.0], [9.0, 0.0], 0.85).min(line(m, [0.0, -9.0], [0.0, 9.0], 0.85)),
        Shape::Up => join(point_up(m, -11.0), line(m, [0.0, -6.0], [0.0, 9.0], 1.4), 1.0),
        Shape::Both(a) => {
            let q = turned(m, a);
            let q = [q[0], -q[1].abs()];
            join(point_up(q, -11.0), line(q, [0.0, -6.0], [0.0, 0.0], 1.3), 1.0)
        }
        Shape::All => {
            let q = [m[0].abs(), m[1].abs()];
            let q = if q[0] > q[1] { [q[1], -q[0]] } else { [q[0], -q[1]] };
            join(point_up(q, -12.0), line(q, [0.0, -7.0], [0.0, 0.0], 1.2), 1.0)
        }
        Shape::No => {
            let q = turned(m, std::f32::consts::FRAC_PI_4);
            join((len(m) - 8.0).abs() - 1.6, line(q, [0.0, -8.0], [0.0, 8.0], 1.4), 0.8)
        }
    }
}

// ---- The metal ----

/// The studio of `studio.wgsl`, so the pointer is of the same metal as the rest. Here up is up
fn studio(r: V3) -> V3 {
    let bell = |x: f32| (-x * x).exp();
    let e = r[1] + 0.1;
    let sky = 0.26 + 0.6 * (-e.max(0.0) * 3.2).exp() + 0.4 * (-e.max(0.0) * 24.0).exp();
    let above = smooth(0.78, 0.95, (r[0] * -0.3 + r[1] * 0.82 + r[2] * 0.5) / 1.006) * 2.2;
    let right = bell((r[0] - 0.6) / 0.1) * smooth(-0.05, 0.2, e) * 1.5;
    let left = bell((r[0] + 0.72) / 0.08) * smooth(0.0, 0.25, e) * 0.8;
    let far = smooth(0.05, 1.0, -e);
    let ground = 0.1 + 0.36 * far * far + 0.16 * bell((r[0] + 0.25) / 0.35) * smooth(0.25, 0.9, -e);
    let (up, all) = (smooth(-0.03, 0.03, e), sky + above + right + left);
    [mix(ground * 1.04, all * 0.97, up), mix(ground, all * 0.99, up), mix(ground * 0.95, all * 1.03, up)]
}

fn metal(n: V3, tint: V3) -> V3 {
    let edge = (1.0 - n[2]).clamp(0.0, 1.0).powi(5);
    let light = studio([2.0 * n[2] * n[0], 2.0 * n[2] * n[1], 2.0 * n[2] * n[2] - 1.0]);
    std::array::from_fn(|i| {
        let c = (tint[i] + (1.0 - tint[i]) * edge) * light[i];
        if c > 0.78 { 0.78 + 0.22 * (1.0 - ((0.78 - c) / 0.22).exp()) } else { c }
    })
}

pub fn linear(c: u32) -> V3 {
    [16, 8, 0].map(|at| {
        let c = (c >> at & 255) as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    })
}

pub fn srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    (if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 } * 255.0).round() as u8
}

/// Its colors are already multiplied by how much it covers
pub type Light = [f32; 4];

pub fn solid(c: V3, a: f32) -> Light {
    [c[0] * a, c[1] * a, c[2] * a, a]
}
pub fn over(front: Light, back: Light) -> Light {
    std::array::from_fn(|i| front[i] + back[i] * (1.0 - front[3]))
}

/// The dark line around everything, so it is seen over any color
const LINE: V3 = [0.006, 0.006, 0.008];
const WIDE: f32 = 1.05;

/// A piece of metal with the shape of `d`. `wave`: how much it moves, and where the wave is
pub fn poured(d: &dyn Fn(V2) -> f32, p: V2, tint: V3, wave: (f32, f32)) -> Light {
    let here = d(p);
    if here > 0.0 {
        return if here < WIDE { solid(LINE, 0.9) } else { [0.0; 4] };
    }
    // As round as a drop near the edge, and almost flat far from it
    let tall = |p: V2| {
        let x = (-d(p) / 3.4).clamp(0.0, 1.0);
        (1.0 - (1.0 - x) * (1.0 - x)).sqrt() * 2.6
    };
    // While it moves it is smoother: nothing sharp stays in a liquid
    let e = 0.45 + 1.5 * wave.0;
    let slope = |a: V2| (tall([p[0] + a[0], p[1] + a[1]]) - tall([p[0] - a[0], p[1] - a[1]])) / (2.0 * e);
    let mut n = [-slope([e, 0.0]), slope([0.0, e])];
    // Never quite flat, or it would be of one color
    n[0] += 0.12 * (p[1] * 0.42 + p[0] * 0.2 + wave.1).sin() + wave.0 * (p[1] * 0.75 + wave.1).sin();
    n[1] += 0.2 + 0.16 * (p[0] * 0.38 - p[1] * 0.3 + 0.6 - wave.1).sin() + wave.0 * (p[0] * 0.6 - wave.1 * 1.3).cos();
    let l = (dot(n, n) + 1.0).sqrt();
    solid(metal([n[0] / l, n[1] / l, 1.0 / l], tint), 1.0)
}

/// The dot of the logo, `r` from its middle to the end of the ring. `turn`: 0..1 of half a turn
fn planet(p: V2, r: f32, turn: f32, tint: V3) -> Light {
    const RING: f32 = 0.8;
    const TUBE: f32 = 0.15;
    const CORE: f32 = 0.38;
    let out = len(p) / r;
    let line = WIDE / r;
    if out > 1.0 + line {
        return [0.0; 4];
    }
    // The ring turns around a line that leans a little, like a gyroscope. After half a turn it is the same
    let (s, c) = (turn * std::f32::consts::PI + 0.6).sin_cos();
    let flat = [s, 0.0, c];
    let ring = |q: V3| {
        let off: f32 = (0..3).map(|i| q[i] * flat[i]).sum();
        let all: f32 = q.iter().map(|c| c * c).sum();
        let around = (all - off * off).max(0.0).sqrt() - RING;
        ((around * around + off * off).sqrt(), around, off)
    };
    let at = turned([p[0] / r, -p[1] / r], -0.35);
    let ball = |q: V3| q.iter().map(|c| c * c).sum::<f32>().sqrt() - CORE;
    let (mut z, mut near) = (1.1, f32::MAX);
    while z > -1.1 {
        let q = [at[0], at[1], z];
        let (a, b) = (ring(q).0 - TUBE, ball(q));
        if a.min(b) < 0.004 {
            let up = |n: [f32; 2]| turned(n, 0.35);
            if b < a {
                // Of light, like in the logo, and round enough to be a planet
                let n = q.map(|c| c / CORE);
                let u = up([n[0], n[1]]);
                let lit = 0.5 + 0.5 * smooth(-0.7, 0.8, u[1] * 0.6 - u[0] * 0.4 + n[2] * 0.6);
                return solid(tint.map(|t| mix(t, 1.0, 0.8) * lit), 1.0);
            }
            let (far, around, off) = ring(q);
            let flat_part: V3 = std::array::from_fn(|i| q[i] - flat[i] * off);
            let n: V3 = std::array::from_fn(|i| (flat_part[i] / (around + RING) * around + flat[i] * off) / far);
            let u = up([n[0], n[1]]);
            let shine = metal([u[0], u[1], n[2].max(0.0)], tint);
            // So thin that metal alone would be lost: it also has light of its own
            return solid(std::array::from_fn(|i| mix(shine[i], tint[i], 0.45)), 1.0);
        }
        near = near.min(a.min(b));
        z -= a.min(b).max(0.01);
    }
    if near < line { solid(LINE, 0.9) } else { [0.0; 4] }
}

// ---- The pictures ----

/// Straight BGRA, from the top
#[derive(Clone, PartialEq)]
struct Picture {
    side: usize,
    px: Vec<u8>,
}

fn paint(side: usize, f: impl Fn(V2) -> Light) -> Picture {
    let one = BOX / side as f32;
    let mut px = Vec::with_capacity(side * side * 4);
    for i in 0..side * side {
        let mut sum = [0.0; 4];
        for ray in 0..RAYS * RAYS {
            let in_pixel = |i: usize| (i as f32 + 0.5) / RAYS as f32;
            let c = f([((i % side) as f32 + in_pixel(ray % RAYS)) * one, ((i / side) as f32 + in_pixel(ray / RAYS)) * one]);
            (0..4).for_each(|k| sum[k] += c[k]);
        }
        let a = sum[3].max(1e-6);
        px.extend([srgb(sum[2] / a), srgb(sum[1] / a), srgb(sum[0] / a), (sum[3] / (RAYS * RAYS) as f32 * 255.0).round() as u8]);
    }
    Picture { side, px }
}

fn still(side: usize, s: Shape, tint: V3) -> Picture {
    paint(side, |p| poured(&|p| shape(s, p), p, tint, (0.0, 0.0)))
}

/// One shape melting into the other. The last one is `to`, at rest
fn melt(side: usize, from: Shape, to: Shape, tint: V3) -> Vec<Picture> {
    let frame = |i: usize| {
        if i == MELT {
            return still(side, to, tint);
        }
        let t = i as f32 / MELT as f32;
        let left = 1.0 - t;
        // Goes a little too far and comes back, like something heavy
        let k = smooth(-0.12, 0.72, t) + 0.05 * (((t - 0.6) / 0.4).max(0.0) * std::f32::consts::PI).sin();
        // Fat while it is neither of the two, with a wave that goes down along it
        let loose = (t * std::f32::consts::PI).sin() * left.sqrt();
        let d = |p: V2| {
            let wave = (p[1] * 0.55 - t * 9.0).sin() * 0.7 * loose;
            // The tip stays where it is: it is what the user is looking at
            let near = smooth(1.0, 7.0, len(sub(p, TIP)));
            mix(shape(from, p), shape(to, p), k) - (0.5 * loose + wave) * near
        };
        paint(side, |p| poured(&d, p, tint, (0.4 * loose, t * 5.0 * left)))
    };
    (1..=MELT).map(frame).collect()
}

fn spin(side: usize, tint: V3, busy: bool) -> Vec<Picture> {
    let frame = |i: usize| {
        let turn = i as f32 / TURN as f32;
        paint(side, |p| {
            if busy {
                return planet(sub(p, MIDDLE), 11.5, turn, tint);
            }
            over(poured(&arrow, p, tint, (0.0, 0.0)), planet(sub(p, [24.0, 23.0]), 6.5, turn, tint))
        })
    };
    (0..TURN).map(frame).collect()
}

// ---- As Windows wants them ----

/// A bitmap the way it is inside of a `.cur`: from the bottom, and followed by a mask that nothing uses
fn bitmap(p: &Picture) -> Vec<u8> {
    let side = p.side as u32;
    let mut out = vec![];
    for n in [40, side, side * 2, 32 << 16 | 1, 0, side * side * 4, 0, 0, 0, 0] {
        out.extend(n.to_le_bytes());
    }
    p.px.chunks_exact(p.side * 4).rev().for_each(|row| out.extend(row));
    out.resize(out.len() + p.side.div_ceil(32) * 4 * p.side, 0);
    out
}

/// A pointer as it is in the resources of a program
struct Cursor {
    bytes: Vec<u8>,
    side: i32,
}

impl Cursor {
    fn new(frames: &[Picture], hot: V2, holds: bool) -> Cursor {
        let side = frames[0].side;
        let hot = hot.map(|h| (h * side as f32 / BOX) as u16);
        let bytes = if let [one] = frames { [&hot[0].to_le_bytes()[..], &hot[1].to_le_bytes(), &bitmap(one)].concat() } else { moving(frames, hot, holds) };
        Cursor { bytes, side: side as i32 }
    }

    fn load(&self) -> windows::core::Result<HCURSOR> {
        // The version of the format, the same since Windows 3
        let icon = unsafe { CreateIconFromResourceEx(&self.bytes, false, 0x0003_0000, self.side, self.side, LR_DEFAULTCOLOR)? };
        Ok(HCURSOR(icon.0))
    }

    fn give(&self, id: SYSTEM_CURSOR_ID) -> windows::core::Result<()> {
        // It keeps the one it is given, which is not ours to destroy
        unsafe { SetSystemCursor(self.load()?, id) }
    }
}

/// An `.ani`
fn moving(frames: &[Picture], hot: [u16; 2], holds: bool) -> Vec<u8> {
    let chunk = |name: &[u8; 4], data: &[u8]| {
        let mut out = [&name[..], &(data.len() as u32).to_le_bytes(), data].concat();
        out.resize(out.len().next_multiple_of(2), 0);
        out
    };
    let words = |all: &[u32]| all.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
    let count = frames.len() as u32;
    let mut steps: Vec<u32> = (0..count).collect();
    if holds {
        steps.extend([count - 1; HOLD]);
    }
    let mut list = b"fram".to_vec();
    for f in frames {
        let (side, map) = (f.side as u8, bitmap(f)); // 256 is written as 0
        let mut file = vec![0, 0, 2, 0, 1, 0, side, side, 0, 0];
        file.extend(hot.iter().flat_map(|h| h.to_le_bytes()));
        file.extend(words(&[map.len() as u32, 22]));
        file.extend(map);
        list.extend(chunk(b"icon", &file));
    }
    let head = words(&[36, count, steps.len() as u32, 0, 0, 0, 0, 1, 3]);
    chunk(b"RIFF", &[b"ACON".to_vec(), chunk(b"anih", &head), chunk(b"rate", &words(&vec![1; steps.len()])), chunk(b"seq ", &words(&steps)), chunk(b"LIST", &list)].concat())
}

// ---- Giving them to Windows ----

/// What they are drawn from
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    side: usize,
    accent: u32,
    moves: bool,
}

impl Look {
    /// None: the user wants the ones of Windows
    fn now() -> Option<Look> {
        let s = settings::now();
        let scale = place::screens().first().map_or(1.0, |s| s.scale);
        s.pointer.then(|| Look { side: ((size() as f64 * scale).round() as usize).clamp(32, 256), accent: s.accent, moves: s.flow && crate::frames::animations() })
    }
}

/// How large the user has them, in the settings of accessibility
fn size() -> u32 {
    let (mut value, mut size) = (0u32, 4u32);
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Control Panel\\Cursors"), w!("CursorBaseSize"), RRF_RT_REG_DWORD, None, Some(&mut value as *mut _ as _), Some(&mut size)) };
    if found.is_ok() && value >= 32 { value } else { 32 }
}

/// The two that melt, each at rest and coming from the other
struct Pair {
    arrow: [Cursor; 2],
    hand: [Cursor; 2],
    /// Whether the one of now is the one that melts
    melts: (bool, bool),
    /// The one on the screen
    now: Option<SYSTEM_CURSOR_ID>,
    timer: usize,
}

impl Pair {
    /// Gets the next one ready while another is on the screen. Who comes to a link from a text would see
    /// an arrow that was never there, so only the arrow and the hand melt, and only into each other
    fn follow(&mut self, now: Option<SYSTEM_CURSOR_ID>) {
        // It is also told of each picture of one that moves
        if std::mem::replace(&mut self.now, now) != now {
            self.wait();
        }
        let wanted = (now == Some(OCR_HAND), now == Some(OCR_NORMAL));
        // The one that is on the screen stays as it is
        if now != Some(OCR_NORMAL) && wanted.0 != self.melts.0 && self.arrow[wanted.0 as usize].give(OCR_NORMAL).is_ok() {
            self.melts.0 = wanted.0;
        }
        if now != Some(OCR_HAND) && wanted.1 != self.melts.1 && self.hand[wanted.1 as usize].give(OCR_HAND).is_ok() {
            self.melts.1 = wanted.1;
        }
    }

    fn wait(&mut self) {
        self.stop();
        if matches!((self.now, self.melts), (Some(OCR_NORMAL), (true, _)) | (Some(OCR_HAND), (_, true))) {
            self.timer = unsafe { SetTimer(None, 0, REST, Some(on_rest)) };
        }
    }

    fn stop(&mut self) {
        if self.timer != 0 {
            let _ = unsafe { KillTimer(None, std::mem::take(&mut self.timer)) };
        }
    }

    /// It has melted: the same picture, but Windows has nothing more to do for it
    fn rest(&mut self) {
        self.stop();
        match self.now {
            Some(OCR_NORMAL) if self.melts.0 => self.melts.0 = self.arrow[0].give(OCR_NORMAL).is_err(),
            Some(OCR_HAND) if self.melts.1 => self.melts.1 = self.hand[0].give(OCR_HAND).is_err(),
            _ => {}
        }
    }
}

/// The one on the screen
fn shown() -> Option<SYSTEM_CURSOR_ID> {
    let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    unsafe { GetCursorInfo(&mut info).ok()? };
    let is = |name: PCWSTR| unsafe { LoadCursorW(None, name) }.is_ok_and(|c| c == info.hCursor);
    [(IDC_ARROW, OCR_NORMAL), (IDC_HAND, OCR_HAND)].into_iter().find(|c| is(c.0)).map(|c| c.1)
}

fn others(look: Look) -> Vec<(SYSTEM_CURSOR_ID, Cursor)> {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
    let tint = linear(look.accent);
    let mut out: Vec<_> = [
        (OCR_HELP, Shape::Help, TIP), (OCR_IBEAM, Shape::Beam, MIDDLE), (OCR_CROSS, Shape::Cross, MIDDLE), (OCR_UP, Shape::Up, [16.0, 5.0]),
        (OCR_SIZENS, Shape::Both(0.0), MIDDLE), (OCR_SIZEWE, Shape::Both(FRAC_PI_2), MIDDLE), (OCR_SIZENWSE, Shape::Both(-FRAC_PI_4), MIDDLE),
        (OCR_SIZENESW, Shape::Both(FRAC_PI_4), MIDDLE), (OCR_SIZEALL, Shape::All, MIDDLE), (OCR_NO, Shape::No, MIDDLE),
    ].into_iter().map(|(id, s, hot)| (id, Cursor::new(&[still(look.side, s, tint)], hot, false))).collect();
    // These always turn, as the ones of Windows do: it is how they say that something is loading
    out.push((OCR_WAIT, Cursor::new(&spin(look.side, tint, true), MIDDLE, false)));
    out.push((OCR_APPSTARTING, Cursor::new(&spin(look.side, tint, false), TIP, false)));
    out
}

fn pair(look: Look) -> Pair {
    let tint = linear(look.accent);
    let both = |from, to| {
        let rest = Cursor::new(&[still(look.side, to, tint)], TIP, false);
        [rest, Cursor::new(&melt(look.side, from, to, tint), TIP, true)]
    };
    Pair { arrow: both(Shape::Hand, Shape::Arrow), hand: both(Shape::Arrow, Shape::Hand), melts: (false, false), now: None, timer: 0 }
}

/// The pointers of Windows again, as the user has them
pub fn give_back() {
    let _ = unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, None, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
}

#[derive(Default)]
struct Pointers {
    look: Option<Look>,
    pair: Option<Pair>,
    hook: HWINEVENTHOOK,
}

impl Pointers {
    /// `again`: Windows has read its own, and ours are gone
    fn change(&mut self, again: bool) {
        let look = Look::now();
        if look == self.look && !(again && look.is_some()) {
            return;
        }
        self.look = look;
        let _ = unsafe { UnhookWinEvent(std::mem::take(&mut self.hook)) };
        if let Some(mut pair) = self.pair.take() {
            pair.stop();
        }
        let Some(look) = look else { return give_back() };
        for (id, cursor) in others(look) {
            let _ = cursor.give(id);
        }
        let mut pair = pair(look);
        let _ = pair.arrow[0].give(OCR_NORMAL);
        let _ = pair.hand[0].give(OCR_HAND);
        if look.moves {
            pair.follow(shown());
            self.pair = Some(pair);
            self.hook = unsafe { SetWinEventHook(EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT) };
        }
    }
}

thread_local!(static MINE: std::cell::RefCell<Pointers> = Default::default());
static WINDOW: AtomicIsize = AtomicIsize::new(0);
const FOLLOW: u32 = WM_APP + 1;
const AGAIN: usize = 2;
/// The slider of the color would have all of them drawn for each pixel
const SETTLE: u32 = 250;

/// The pointer has no window: its events come as if its shape were a name that changes
unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _: u32, _: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == OBJID_CURSOR.0 {
        MINE.with(|m| {
            if let Ok(mut m) = m.try_borrow_mut() && let Some(pair) = &mut m.pair {
                pair.follow(shown());
            }
        });
    }
}

unsafe extern "system" fn on_rest(_: HWND, _: u32, _: usize, _: u32) {
    MINE.with(|m| {
        if let Ok(mut m) = m.try_borrow_mut() && let Some(pair) = &mut m.pair {
            pair.rest();
        }
    });
}

unsafe extern "system" fn window_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    /// What the slider of the size of the pointer asks for. It has no name in the headers
    const SIZE: usize = 0x2029;
    unsafe {
        match m {
            FOLLOW => { SetTimer(h, 1, SETTLE, None); }
            WM_SETTINGCHANGE if w.0 == SIZE || w.0 == SPI_SETCURSORS.0 as usize => { SetTimer(h, AGAIN, SETTLE, None); }
            WM_DISPLAYCHANGE => { SetTimer(h, AGAIN, SETTLE * 4, None); }
            WM_TIMER => {
                let _ = KillTimer(h, w.0);
                MINE.with(|p| if let Ok(mut p) = p.try_borrow_mut() { p.change(w.0 == AGAIN) });
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
    }
    LRESULT(0)
}

/// The settings changed
pub fn follow() {
    let window = HWND(WINDOW.load(Ordering::Acquire) as _);
    if !window.is_invalid() {
        let _ = unsafe { PostMessageW(window, FOLLOW, WPARAM(0), LPARAM(0)) };
    }
}

pub fn run() {
    std::thread::spawn(|| unsafe {
        let class = w!("MetalPointer");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window_proc), lpszClassName: class, ..Default::default() });
        // Never shown. Not one of `HWND_MESSAGE`: those don't hear that a setting of Windows changed
        let Ok(me) = CreateWindowExW(WS_EX_TOOLWINDOW, class, PCWSTR::null(), WS_POPUP, 0, 0, 0, 0, None, None, None, None) else { return };
        WINDOW.store(me.0 as isize, Ordering::Release);
        MINE.with(|m| m.borrow_mut().change(false));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
}

/// `metal --pointer out.png [side]`: all of them, over dark and over light, without giving any to Windows
#[cfg(debug_assertions)]
pub fn draw_to(args: &[String]) {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
    crate::sys::init_com();
    let side = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(32usize);
    let tint = linear(settings::now().accent);
    let shapes = [Shape::Arrow, Shape::Hand, Shape::Help, Shape::Beam, Shape::Cross, Shape::Up, Shape::Both(0.0), Shape::Both(FRAC_PI_2), Shape::Both(FRAC_PI_4), Shape::All];
    let mut rows = vec![shapes.map(|s| still(side, s, tint)).to_vec()];
    rows[0][8] = still(side, Shape::No, tint);
    rows.extend(melt(side, Shape::Arrow, Shape::Hand, tint).chunks(10).map(<[_]>::to_vec));
    rows.push(melt(side, Shape::Hand, Shape::Arrow, tint).into_iter().step_by(2).collect());
    rows.push(spin(side, tint, true).into_iter().step_by(6).collect());
    rows.push(spin(side, tint, false).into_iter().step_by(6).collect());
    let zoom = (128 / side).max(1);
    let (wide, half) = (10 * side * zoom, rows.len() * side * zoom);
    let mut px = Vec::with_capacity(wide * half * 8);
    for i in 0..wide * half * 2 {
        let (x, y) = (i % wide / zoom, i / wide % half / zoom);
        let (back, p) = (if i / wide < half { 24 } else { 244 }, &rows[y / side][x / side]);
        let at = (y % side * side + x % side) * 4;
        let a = p.px[at + 3] as u32;
        px.extend((0..3).map(|k| ((p.px[at + k] as u32 * a + back * (255 - a)) / 255) as u8));
        px.push(255);
    }
    if let (Ok(bytes), Some(path)) = (crate::shot::png(&crate::still::Cut { wide: wide as i32, tall: half as i32 * 2, px }), args.first()) {
        let _ = std::fs::write(path, bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TINT: V3 = [1.0, 0.35, 0.13];

    fn alpha(p: &Picture, at: V2) -> u8 {
        let k = p.side as f32 / BOX;
        p.px[((at[1] * k) as usize * p.side + (at[0] * k) as usize) * 4 + 3]
    }

    #[test]
    fn both_point_to_the_same_place() {
        for s in [Shape::Arrow, Shape::Hand] {
            let p = still(32, s, TINT);
            assert!(alpha(&p, [TIP[0] + 0.5, TIP[1] + 1.5]) > 200, "{s:?}");
            assert_eq!(alpha(&p, [TIP[0], 0.0]), 0, "{s:?}");
        }
        assert_eq!(alpha(&still(32, Shape::No, TINT), [1.0, 1.0]), 0);
    }

    #[test]
    fn nothing_is_cut_by_the_edge() {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
        let shapes = [Shape::Arrow, Shape::Hand, Shape::Help, Shape::Beam, Shape::Cross, Shape::Up, Shape::Both(0.0), Shape::Both(FRAC_PI_2), Shape::Both(FRAC_PI_4), Shape::All, Shape::No];
        let mut all: Vec<_> = shapes.map(|s| (format!("{s:?}"), still(64, s, TINT))).into();
        all.extend(melt(64, Shape::Arrow, Shape::Hand, TINT).into_iter().enumerate().map(|(i, p)| (format!("melt {i}"), p)));
        all.extend(spin(64, TINT, true).into_iter().chain(spin(64, TINT, false)).step_by(5).enumerate().map(|(i, p)| (format!("spin {i}"), p)));
        for (name, p) in all {
            let edge = (0..64).flat_map(|i| [(i, 0), (i, 63), (0, i), (63, i)]).map(|(x, y)| p.px[(y * 64 + x) * 4 + 3]).max();
            assert_eq!(edge, Some(0), "{name}");
        }
    }

    #[test]
    fn melting_ends_at_rest_and_the_ring_has_no_jump() {
        let far = |a: &Picture, b: &Picture| a.px.iter().zip(&b.px).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>();
        let all = melt(32, Shape::Arrow, Shape::Hand, TINT);
        assert_eq!(all.len(), MELT);
        assert!(all.last() == Some(&still(32, Shape::Hand, TINT)));
        let turn = spin(32, TINT, true);
        let most = turn.windows(2).map(|w| far(&w[0], &w[1])).max().unwrap();
        assert!(far(&turn[TURN - 1], &turn[0]) <= most, "from the end to the start as between any two");
    }

    /// Windows reads them, with every picture. This gives none of them to the user
    #[test]
    fn windows_takes_them() {
        #[link(name = "user32", kind = "raw-dylib")]
        unsafe extern "system" {
            fn GetCursorFrameInfo(cursor: HCURSOR, name: PCWSTR, frame: u32, rate: *mut u32, count: *mut u32) -> HCURSOR;
        }
        for side in [32, 48, 256] {
            let frames = [still(side, Shape::Arrow, TINT), still(side, Shape::Hand, TINT)];
            for (n, holds) in [(1, false), (2, false), (2, true)] {
                let c = Cursor::new(&frames[..n], TIP, holds).load().unwrap();
                let (mut rate, mut count, mut info) = (0, 0, ICONINFO::default());
                unsafe {
                    assert!(!GetCursorFrameInfo(c, PCWSTR::null(), n as u32 - 1, &mut rate, &mut count).is_invalid());
                    GetIconInfo(HICON(c.0), &mut info).unwrap();
                    let _ = windows::Win32::Graphics::Gdi::DeleteObject(info.hbmColor);
                    let _ = windows::Win32::Graphics::Gdi::DeleteObject(info.hbmMask);
                    DestroyCursor(c).unwrap();
                }
                let steps = if n == 1 { 1 } else if holds { 2 + HOLD as u32 } else { 2 };
                assert_eq!((count, info.xHotspot, info.yHotspot), (steps, 9 * side as u32 / 32, 3 * side as u32 / 32));
                if n == 2 {
                    assert_eq!(rate, 1);
                }
            }
        }
    }

    /// Gives them to Windows for some seconds, over a small window under the mouse, and takes them back:
    /// `cargo test melts_for_real -- --ignored`
    #[test]
    #[ignore = "changes the pointer of the user for some seconds"]
    fn melts_for_real() {
        struct Back;
        impl Drop for Back {
            fn drop(&mut self) {
                give_back();
            }
        }
        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == WM_SETCURSOR { LRESULT(1) } else { unsafe { DefWindowProcW(h, m, w, l) } }
        }
        settings::change(|s| s.pointer = true);
        let _back = Back;
        let mut mouse = POINT::default();
        unsafe {
            GetCursorPos(&mut mouse).unwrap();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("MetalPointerTrial"), ..Default::default() });
            let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, w!("MetalPointerTrial"), PCWSTR::null(), WS_POPUP, mouse.x - 150, mouse.y - 150, 300, 300, None, None, None, None).unwrap();
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            let mut now = Pointers::default();
            now.change(false);
            now.look.unwrap();
            MINE.set(now);
            let mut said = vec![];
            for (name, id) in [(IDC_ARROW, "arrow"), (IDC_HAND, "hand"), (IDC_ARROW, "arrow"), (IDC_IBEAM, "beam"), (IDC_HAND, "hand"), (IDC_IBEAM, "beam"), (IDC_ARROW, "arrow"), (IDC_WAIT, "wait")] {
                SetCursor(LoadCursorW(None, name).unwrap());
                let start = std::time::Instant::now();
                while start.elapsed().as_millis() < 900 {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    }
                    // The user may be using it
                    GetCursorPos(&mut mouse).unwrap();
                    let _ = SetWindowPos(h, HWND_TOPMOST, mouse.x - 150, mouse.y - 150, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                said.push((id, MINE.with(|m| m.borrow().pair.as_ref().unwrap().melts)));
            }
            let _ = DestroyWindow(h);
            // Which of the two would melt if it came next. The one on the screen is at rest by now
            assert_eq!(said, [
                ("arrow", (false, true)), ("hand", (true, false)), ("arrow", (false, true)), ("beam", (false, false)),
                ("hand", (true, false)), ("beam", (false, false)), ("arrow", (false, true)), ("wait", (false, false)),
            ]);
        }
    }
}
