//! The themes of `/config`: every color but the accent, which each one keeps as it was chosen.
//! They are only Metal's. In `metal.json` they go by their names in Portuguese.
use crate::lang::Tr;
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub name: Tr,
    pub bg: u32, // 0xrrggbb, as all of them
    pub panel: u32,
    pub raised: u32,
    pub line: u32,
    pub ink: u32,
    pub muted: u32,
    pub faint: u32,
    /// Frosted glass (`frost.rs`). `panel`, `raised` and `line` are then a bit of light over it
    pub glass: bool,
}

const fn solid(name: Tr, [bg, panel, raised, line]: [u32; 4], [ink, muted, faint]: [u32; 3]) -> Theme {
    Theme { name, bg, panel, raised, line, ink, muted, faint, glass: false }
}

/// Some of the `faint` ones are lighter than in the originals, where small letters can't be read
pub static THEMES: [Theme; 12] = [
    solid(Tr::same("OpenCode"), [0x0a0a0a, 0x161616, 0x242424, 0x282828], [0xfafafa, 0xaeaeae, 0x808080]),
    Theme { name: Tr::same("Frosted"), bg: 0x11151b, panel: 0x171c23, raised: 0x262c35, line: 0x2a313a, ink: 0xf4f7fb, muted: 0xc0cad6, faint: 0x97a3b2, glass: true },
    solid(Tr("Preto", "Black"), [0x000000, 0x0c0c0c, 0x1c1c1c, 0x222222], [0xffffff, 0xa8a8a8, 0x7c7c7c]),
    solid(Tr::same("Tokyo Night"), [0x1a1b26, 0x16161e, 0x292e42, 0x2f3549], [0xc0caf5, 0xa9b1d6, 0x7f87ad]),
    solid(Tr::same("Catppuccin"), [0x1e1e2e, 0x181825, 0x313244, 0x363a4f], [0xcdd6f4, 0xa6adc8, 0x868ba3]),
    solid(Tr::same("Rosé Pine"), [0x191724, 0x1f1d2e, 0x2a273f, 0x302d41], [0xe0def4, 0xaaa6c3, 0x827e9f]),
    solid(Tr::same("Gruvbox"), [0x1d2021, 0x282828, 0x3c3836, 0x3c3836], [0xebdbb2, 0xbdae93, 0x928374]),
    solid(Tr::same("Nord"), [0x2e3440, 0x292e39, 0x3b4252, 0x434c5e], [0xeceff4, 0xcbd2de, 0x9ca7bb]),
    solid(Tr("Rosa", "Pink"), [0x1c1017, 0x24141d, 0x3a1f2e, 0x42253a], [0xffe6f1, 0xdfb3c8, 0xb0839a]),
    solid(Tr("Cereja", "Cherry"), [0x2b0a18, 0x330d1d, 0x4c152c, 0x541a32], [0xffe3ec, 0xe8aebf, 0xc78c9d]),
    solid(Tr("Algodão-doce", "Cotton candy"), [0xffe3ef, 0xffd6e7, 0xffc4dc, 0xf2b3ce], [0x3a1026, 0x6f3450, 0x8c4b6a]),
    solid(Tr("Claro", "Light"), [0xfafafa, 0xf0f0f0, 0xe2e2e2, 0xd6d6d6], [0x111111, 0x4a4a4a, 0x6b6b6b]),
];

pub fn find(name: &str) -> Option<usize> {
    THEMES.iter().position(|t| t.name.0 == name)
}

thread_local!(static ON_BAR: Cell<bool> = const { Cell::new(false) });

/// What is drawn inside `f` is part of the bar, which can have a color of its own (`/config`)
pub fn on_bar<T>(f: impl FnOnce() -> T) -> T {
    let old = ON_BAR.replace(true);
    let out = f();
    ON_BAR.set(old);
    out
}

/// Of what is being drawn
pub fn now() -> Theme {
    if ON_BAR.get() { bar() } else { THEMES[crate::settings::now().theme] }
}

/// Of the bar, the dock and the island, which are one piece
pub fn bar() -> Theme {
    let s = crate::settings::now();
    if s.bar == crate::settings::OF_THEME { THEMES[s.theme] } else { crate::colors::over(s.bar) }
}

#[cfg(test)]
pub use crate::colors::contrast;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_can_have_another_color() {
        crate::settings::change(|s| s.bar = 0xff8fc7);
        assert_eq!((now().bg, on_bar(|| now().bg), now().bg), (THEMES[0].bg, 0xff8fc7, THEMES[0].bg));
        assert!(contrast(on_bar(|| now().ink), 0xff8fc7) > 7.0);
        crate::settings::change(|s| s.bar = crate::settings::OF_THEME);
        assert_eq!(on_bar(now), THEMES[0]);
    }

    #[test]
    fn everything_can_be_read() {
        for t in &THEMES {
            assert_eq!(find(t.name.0).map(|i| THEMES[i].name), Some(t.name));
            for (color, least) in [(t.ink, 9.0), (t.muted, 6.0), (t.faint, 4.4)] {
                assert!(contrast(color, t.bg) >= least, "{} {color:06x}: {}", t.name.0, contrast(color, t.bg));
            }
            // The rows in use, and the accents, which are also letters
            assert!(contrast(t.ink, t.raised) >= 7.0, "{}", t.name.0);
            for (name, accent) in crate::settings::COLORS {
                // A light theme makes them darker, but a dark one leaves them as they are
                let seen = crate::colors::legible(accent, t.bg, 4.4);
                assert!(contrast(seen, t.bg) >= 4.4, "{} {name:?}", t.name.0);
                assert!(seen == accent || contrast(0, t.bg) > 10.0, "{} {name:?}: {}", t.name.0, contrast(accent, t.bg));
            }
        }
    }
}
