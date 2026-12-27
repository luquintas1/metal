//! The icons of the dock. Programs draw them in every shape: a square of one color with a small
//! sign in it, a circle, a loose drawing. Here each becomes a picture that fills a tile, and
//! `dock.rs` cuts the corners of all of them in the same way.
use rune::Pixels;

/// Side of the picture, and how much of it a loose drawing takes
const SIDE: usize = 160;
const LOOSE: f32 = 0.78;
/// The same for a sign on a color
const SIGN: f32 = 0.62;

type Px = [f32; 4]; // Red, green, blue multiplied by alpha, 0 to 1

pub fn load(key: &str) -> Option<Pixels> {
    Some(Pixels::from_rgba(SIDE as u32, SIDE as u32, draw(key)?))
}

fn draw(key: &str) -> Option<Vec<u8>> {
    let i = crate::search::load_icon(key, 256)?;
    let px = i.px.chunks_exact(4).map(|p| [p[2], p[1], p[0], p[3]].map(|c| c as f32 / 255.0)).collect();
    Some(make(&Picture { w: i.w as usize, h: i.h as usize, px }))
}

/// Where the outline starts and ends, in pixels away from the icon
const NEAR: f32 = 5.0;
const FAR: f32 = 14.0;
/// The picture of the outline is this much bigger than the tile, on each side
pub const EDGE: f32 = 16.0 / SIDE as f32;

/// How much of the outline there is at this distance from the icon: 1.0 is all, 0.0 is nothing
fn strength(distance: f32) -> f32 {
    if distance > NEAR && distance < FAR { 1.0 } else { 0.0 }
}

/// The outline of an icon, by "color|corner|icon"
pub fn ring(key: &str) -> Option<Pixels> {
    let mut parts = key.splitn(3, '|');
    let color = u32::from_str_radix(parts.next()?, 16).ok()?;
    let corner = parts.next()?.parse().ok()?;
    let side = SIDE as u32 + 32;
    Some(Pixels::from_rgba(side, side, outline(&draw(parts.next()?)?, color, corner)))
}

fn outline(tile: &[u8], color: u32, corner: f32) -> Vec<u8> {
    let (side, edge) = (SIDE as i32, 16);
    // Whether the icon is here. `dock.rs` cuts the corners of the tile
    let solid = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= side || y >= side { return false }
        let out = |v: i32| (corner - (v.min(side - 1 - v) as f32 + 0.5)).max(0.0);
        tile[((y * side + x) * 4 + 3) as usize] > 128 && out(x).hypot(out(y)) <= corner
    };
    // Only the edge of the icon can be the closest part of it
    let shore: Vec<(i32, i32)> = (0..side * side).map(|i| (i % side, i / side))
        .filter(|&(x, y)| solid(x, y) && !(solid(x - 1, y) && solid(x + 1, y) && solid(x, y - 1) && solid(x, y + 1))).collect();
    let [_, r, g, b] = color.to_be_bytes();
    let wide = side + 2 * edge;
    // From the corner to all that is around the icon, so that its holes get no outline
    let (mut around, mut next) = (vec![false; (wide * wide) as usize], vec![(0, 0)]);
    while let Some((x, y)) = next.pop() {
        let i = (y * wide + x) as usize;
        if x < 0 || y < 0 || x >= wide || y >= wide || around[i] || solid(x - edge, y - edge) { continue }
        around[i] = true;
        next.extend([(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]);
    }
    (0..wide * wide).flat_map(|i| {
        let (x, y) = (i % wide - edge, i / wide - edge);
        let near = || shore.iter().map(|(a, b)| (a - x).pow(2) + (b - y).pow(2)).min().unwrap_or(i32::MAX);
        let alpha = if around[i as usize] { strength((near() as f32).sqrt()) } else { 0.0 };
        [r, g, b, (alpha * 255.0) as u8]
    }).collect()
}

struct Picture {
    w: usize,
    h: usize,
    px: Vec<Px>,
}

/// left, top, right, bottom
type Box4 = [f32; 4];

impl Picture {
    fn at(&self, x: isize, y: isize) -> Px {
        if x < 0 || y < 0 || x >= self.w as isize || y >= self.h as isize { [0.0; 4] } else { self.px[y as usize * self.w + x as usize] }
    }

    /// The smallest box with everything that `is` something
    fn bounds(&self, is: impl Fn(&Px) -> bool) -> Option<Box4> {
        let (mut l, mut t, mut r, mut b) = (self.w, self.h, 0, 0);
        for (i, _) in self.px.iter().enumerate().filter(|p| is(p.1)) {
            let (x, y) = (i % self.w, i / self.w);
            (l, t, r, b) = (l.min(x), t.min(y), r.max(x + 1), b.max(y + 1));
        }
        (r > l).then_some([l as f32, t as f32, r as f32, b as f32])
    }

    /// The color of all of its edge, when it is a square of one color
    fn ground(&self, [l, t, r, b]: Box4) -> Option<Px> {
        let (l, t, r, b) = (l as isize, t as isize, r as isize - 1, b as isize - 1);
        // The corners may be round
        let (cut_x, cut_y) = ((r - l) / 4, (b - t) / 4);
        let edge = (l + cut_x..=r - cut_x).flat_map(|x| [(x, t + 1), (x, b - 1)]).chain((t + cut_y..=b - cut_y).flat_map(|y| [(l + 1, y), (r - 1, y)]));
        let first = self.at((l + r) / 2, t + 1);
        edge.into_iter().all(|(x, y)| near(&self.at(x, y), &first)).then_some(first).filter(|c| c[3] > 0.95)
    }

    /// The sign in `s`, when it is itself a square with its own color: then that one is the tile
    fn inner(&self, s: Box4, ground: &Px) -> Option<Picture> {
        let (l, t, w, h) = (s[0] as usize, s[1] as usize, (s[2] - s[0]) as usize, (s[3] - s[1]) as usize);
        let px: Vec<Px> = (0..w * h).map(|i| self.px[(t + i / w) * self.w + l + i % w]).map(|c| if near(&c, ground) { [0.0; 4] } else { c }).collect();
        let full = px.iter().filter(|c| c[3] > 0.5).count() as f32 / (w * h) as f32;
        ((w as f32 / h as f32 - 1.0).abs() < 0.06 && full > 0.88).then_some(Picture { w, h, px })
    }

    /// The mean of what is under a square of the result, so that small ones stay smooth
    fn sample(&self, x: f32, y: f32, step: f32) -> Px {
        let n = (step.ceil() as usize).clamp(1, 4) * 2;
        let mut sum = [0.0; 4];
        for i in 0..n * n {
            let at = |k: usize| (k as f32 + 0.5) / n as f32 - 0.5;
            let (x, y) = (x + at(i % n) * step - 0.5, y + at(i / n) * step - 0.5);
            let (fx, fy) = (x - x.floor(), y - y.floor());
            let (x, y) = (x.floor() as isize, y.floor() as isize);
            for (dx, dy, k) in [(0, 0, (1.0 - fx) * (1.0 - fy)), (1, 0, fx * (1.0 - fy)), (0, 1, (1.0 - fx) * fy), (1, 1, fx * fy)] {
                let p = self.at(x + dx, y + dy);
                (0..4).for_each(|c| sum[c] += p[c] * k);
            }
        }
        sum.map(|c| c / (n * n) as f32)
    }
}

fn near(a: &Px, b: &Px) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.05)
}

/// Red, green, blue and alpha of each pixel of the tile
fn make(p: &Picture) -> Vec<u8> {
    let mut out = vec![[0.0f32; 4]; SIDE * SIDE];
    if let Some(all @ [l, t, r, b]) = p.bounds(|c| c[3] > 0.06) {
        let (wide, tall) = (r - l, b - t);
        let full = p.px.iter().filter(|c| c[3] > 0.5).count() as f32 / (wide * tall);
        let square = (wide / tall - 1.0).abs() < 0.06 && full > 0.88;
        let ground = p.ground(all).filter(|_| square);
        let sign = ground.and_then(|g| p.bounds(|c| c[3] > 0.5 && !near(c, &g))).filter(|s| (s[2] - s[0]).max(s[3] - s[1]) < wide * SIGN);
        if let (Some(g), Some(s)) = (ground, sign)
            && let Some(inner) = p.inner(s, &g)
        {
            return make(&inner);
        }
        // What part of the icon goes to the tile, by its middle and its side
        let (from, side) = match (sign, square) {
            (Some(s), _) => (s, (s[2] - s[0]).max(s[3] - s[1]) / SIGN),
            // A bit less than all of it, without its own round corners
            (None, true) => (all, wide * 0.97),
            (None, false) => (all, wide.max(tall) / LOOSE),
        };
        let (x, y) = ((from[0] + from[2]) / 2.0, (from[1] + from[3]) / 2.0);
        let step = side / SIDE as f32;
        for (i, o) in out.iter_mut().enumerate() {
            let at = |k: usize| (k as f32 + 0.5 - SIDE as f32 / 2.0) * step;
            let c = p.sample(x + at(i % SIDE), y + at(i / SIDE), step);
            // The color goes on under the corners that were cut
            *o = ground.map_or(c, |g| std::array::from_fn(|k| c[k] + g[k] * (1.0 - c[3])));
        }
    }
    out.iter().flat_map(|c| {
        let a = c[3].clamp(0.0, 1.0);
        let by = |v: f32| if a > 0.0 { (v / a * 255.0 + 0.5) as u8 } else { 0 };
        [by(c[0]), by(c[1]), by(c[2]), (a * 255.0 + 0.5) as u8]
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Px = [1.0, 0.0, 0.0, 1.0];
    const GRAY: Px = [0.3, 0.3, 0.3, 1.0];

    fn picture(of: impl Fn(f32, f32) -> Px) -> Picture {
        Picture { w: 100, h: 100, px: (0..10_000).map(|i| of((i % 100) as f32 - 49.5, (i / 100) as f32 - 49.5)).collect() }
    }

    /// The color at a place of the tile, from -1 to 1 in both directions
    fn at(p: &[u8], x: f32, y: f32) -> [u8; 4] {
        let k = |v: f32| ((v + 1.0) / 2.0 * (SIDE - 1) as f32) as usize;
        let i = (k(y) * SIDE + k(x)) * 4;
        p[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn the_outline_goes_around_and_not_into_holes() {
        // A ring in the middle of the tile
        let shape = make(&picture(|x, y| if (20.0..30.0).contains(&x.hypot(y)) { RED } else { [0.0; 4] }));
        let line = outline(&shape, 0x336699, 0.0);
        let wide = SIDE + 32;
        let middle = |x: usize| -> [u8; 4] { line[(wide / 2 * wide + x) * 4..][..4].try_into().unwrap() };
        let first = (0..wide).find(|x| middle(*x)[3] > 0).unwrap();
        assert_eq!(middle(first + 2), [0x33, 0x66, 0x99, 255]);
        // As thick as it was asked, with nothing between it and the other side
        let filled: Vec<usize> = (0..wide).filter(|x| middle(*x)[3] > 0).collect();
        assert!((filled.len() as f32 - 2.0 * (FAR - NEAR)).abs() <= 4.0, "{filled:?}");
        assert_eq!(middle(wide / 2)[3], 0);
    }

    #[test]
    fn every_shape_fills_its_tile() {
        // A circle stays one, with space around it
        let loose = make(&picture(|x, y| if x.hypot(y) < 30.0 { RED } else { [0.0; 4] }));
        assert_eq!((at(&loose, 0.7, 0.0), at(&loose, 0.9, 0.0)[3], at(&loose, 0.7, 0.7)[3]), ([255, 0, 0, 255], 0, 0));
        // A small sign on a color grows, and the color goes to the corners
        let round = |x: f32, y: f32| x.abs().max(y.abs()) < 40.0 && (x.abs().min(y.abs()) < 34.0 || x.abs().max(y.abs()) < 34.0);
        let sign = make(&picture(|x, y| if x.hypot(y) < 10.0 { RED } else if round(x, y) { GRAY } else { [0.0; 4] }));
        assert_eq!((at(&sign, 0.55, 0.0)[0], at(&sign, 0.0, 0.0)[0]), (255, 255));
        assert_eq!((at(&sign, 1.0, 1.0)[3], at(&sign, 0.9, 0.0)[0]), (255, 77));
        // A sign that is itself a tile takes the place of the other
        let twice = make(&picture(|x, y| if x.abs().max(y.abs()) < 15.0 { RED } else { GRAY }));
        assert_eq!((at(&twice, 0.98, 0.98), at(&twice, -0.98, 0.0)), ([255, 0, 0, 255], [255, 0, 0, 255]));
        // Nothing in it
        assert_eq!(at(&make(&picture(|_, _| [0.0; 4])), 0.0, 0.0)[3], 0);
    }
}
