//! Sums with colors, all of them 0xrrggbb: from the sliders of `/config` to a color, and from the
//! color of the bar to letters that can be read over it.
use crate::themes::Theme;

fn parts(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| (c >> s & 0xff) as f32 / 255.0)
}

fn whole(c: [f32; 3]) -> u32 {
    c.iter().fold(0, |all, c| all << 8 | (c.clamp(0.0, 1.0) * 255.0).round() as u32)
}

/// Hue, saturation and lightness, from 0 to 1
pub fn hsl([h, s, l]: [f32; 3]) -> u32 {
    let a = s * l.min(1.0 - l);
    let of = |n: f32| {
        let k = (n + h * 12.0) % 12.0;
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    whole([of(0.0), of(8.0), of(4.0)])
}

pub fn to_hsl(c: u32) -> [f32; 3] {
    let [r, g, b] = parts(c);
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((high + low) / 2.0, high - low);
    if d < 0.001 {
        return [0.0, 0.0, l];
    }
    let h = if high == r { (g - b) / d + 6.0 } else if high == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    [h / 6.0 % 1.0, d / (1.0 - (2.0 * l - 1.0).abs()), l]
}

/// `t` of the way from one to the other
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let (a, b) = (parts(a), parts(b));
    whole(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
}

/// How well one color is read over another, from 1 to 21
pub fn contrast(a: u32, b: u32) -> f32 {
    let light = |c: u32| {
        let c = rune::Color::srgb(c); // Already linear
        0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b + 0.05
    };
    (light(a) / light(b)).max(light(b) / light(a))
}

/// This color, only as much lighter or darker as it takes to be read over `bg`
pub fn legible(color: u32, bg: u32, least: f32) -> u32 {
    let end = if contrast(0xffffff, bg) > contrast(0, bg) { 0xffffff } else { 0 };
    (0..=25).map(|i| mix(color, end, i as f32 / 25.0)).find(|c| contrast(*c, bg) >= least).unwrap_or(end)
}

/// All that is needed to draw over `bg`, light or dark
pub fn over(bg: u32) -> Theme {
    let [h, s, _] = to_hsl(bg);
    let (dark, light) = (hsl([h, s * 0.6, 0.09]), hsl([h, s * 0.7, 0.96]));
    let ink = legible(if contrast(dark, bg) > contrast(light, bg) { dark } else { light }, bg, 9.0);
    let soft = |t: f32, least: f32| legible(mix(ink, bg, t), bg, least);
    Theme { name: Default::default(), bg, panel: mix(bg, ink, 0.05), raised: mix(bg, ink, 0.13), line: mix(bg, ink, 0.18), ink, muted: soft(0.2, 5.5), faint: soft(0.36, 4.4), glass: false }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        assert_eq!((hsl([0.0, 1.0, 0.5]), hsl([1.0 / 3.0, 1.0, 0.5]), hsl([0.5, 0.0, 1.0])), (0xff0000, 0x00ff00, 0xffffff));
        for c in [0xff8fc7, 0x123456, 0x7ab0ff, 0xff9e64, 0, 0xffffff, 0x808080] {
            assert_eq!(hsl(to_hsl(c)), c, "{c:06x}");
        }
    }

    /// Whatever the sliders choose
    #[test]
    fn letters_are_read_over_any_color() {
        for i in 0..24 * 12 {
            let bg = hsl([(i % 24) as f32 / 24.0, 0.7, 0.06 + (i / 24) as f32 * 0.08]);
            let t = over(bg);
            for (what, least) in [(t.ink, 4.5), (t.muted, 4.5), (t.faint, 4.4), (legible(0xff8fc7, bg, 4.4), 4.4)] {
                assert!(contrast(what, bg) >= least, "{bg:06x} {what:06x}: {}", contrast(what, bg));
            }
        }
        // What can already be read stays as it is
        assert_eq!(legible(0xff8fc7, 0x0a0a0a, 4.4), 0xff8fc7);
    }
}
