//! The look: the colors of the theme (`themes.rs`) and the font (`fonts.rs`), one accent, round corners.
use crate::{colors, frost, settings, themes};
use rune::tok::motion::{CSS_ENTER, CSS_EXIT};
use rune::{Anim, AnimExt, Color, El, Icon, Spring, TextStyle, Transition, Tween, Tx, el, text};
use std::time::Duration;

pub const BAR: f32 = 32.0;
/// From the top of the screen to the spotlight and the settings
pub const MIDDLE: f32 = 180.0;

pub fn bg() -> Color {
    Color::srgb(themes::now().bg)
}
pub fn panel() -> Color {
    let t = themes::now();
    if t.glass { Color::BLACK.alpha(0.16) } else { Color::srgb(t.panel) }
}
pub fn raised() -> Color {
    let t = themes::now();
    if t.glass { frost::veil(0.11) } else { Color::srgb(t.raised) }
}
/// Under the mouse, in the lists
pub fn hover() -> Color {
    let c = raised();
    c.alpha(c.a * 0.5)
}
/// What is not raised yet. The same color, so that it only fades
pub fn flat() -> Color {
    raised().alpha(0.0)
}
pub fn line() -> Color {
    let t = themes::now();
    if t.glass { frost::veil(0.12) } else { Color::srgb(t.line) }
}
pub fn ink() -> Color {
    Color::srgb(themes::now().ink)
}
pub fn muted() -> Color {
    Color::srgb(themes::now().muted)
}
pub fn faint() -> Color {
    Color::srgb(themes::now().faint)
}

/// From `appearance.json`. Both can change at any time (`settings.rs`). Over a light color it is a bit
/// darker, or it could not be read
pub fn accent() -> Color {
    Color::srgb(colors::legible(settings::now().accent, themes::now().bg, 4.4))
}
/// Of the big corners. Small pieces use a part of it
pub fn radius() -> f32 {
    settings::now().radius as f32
}

pub const SMALL: TextStyle = TextStyle::new(11.0, 400.0).mono();
pub const BODY: TextStyle = TextStyle::new(12.5, 400.0).mono();
pub const STRONG: TextStyle = TextStyle::new(12.5, 500.0).mono();
pub const LARGE: TextStyle = TextStyle::new(17.0, 400.0).mono();

/// How big the letters are, beside how they come
pub fn zoom() -> f32 {
    settings::now().text as f32 / 100.0
}

pub fn sized(font: TextStyle) -> TextStyle {
    TextStyle { size: font.size * zoom(), line_height: font.line_height * zoom(), family: crate::fonts::family(), ..font }
}

pub fn t(s: impl Into<String>, font: TextStyle, color: Color) -> El {
    text(s.into()).font(sized(font)).color(color)
}

/// Makes the change that is being done move: what stays glides to its new place in 0.2 s, never
/// past it. By itself Rune only does it after a click or a key, and with a slower spring. When
/// Windows is told to show no animations, all of them are instant
pub fn animate(tx: &mut Tx) {
    tx.animated();
    // The end of a spring is long and nobody sees it, but each of its frames has to be drawn
    tx.motion_curve(Anim::from(Spring::new(0.2, 0.0)).rest_within(0.4));
    tx.color_motion(Spring::new(0.1, 0.0));
}

/// For what appears and goes away: it grows and fades in 0.15 s, while the rest makes room
pub fn pops(e: El) -> El {
    e.transition(Transition::scale(0.7).allow_small_scale()).transition_motion(CSS_ENTER, CSS_EXIT)
}

pub fn fades(e: El) -> El {
    e.transition(Transition::opacity()).transition_motion(CSS_ENTER, CSS_EXIT)
}

/// How long the metal takes to go around another window (`frames.rs`). Zero makes it jump
pub const RING: Duration = Duration::from_millis(140);

/// Left alone, Rune fades in every new element, for half a second
pub fn at_once(e: El) -> El {
    e.transition(Transition::none())
}

/// The spotlight's way in. A window that comes back always starts at rest, so this can't be a
/// `Transition`: these run by themselves from its first frame. The slide goes on after the fade,
/// that way it seems to slow down
#[derive(Clone)]
pub struct Entrance {
    pub fade: Tween<f32>,
    pub slide: Tween<[f32; 2]>,
}

impl Entrance {
    pub fn new() -> Self {
        let ms = Duration::from_millis;
        Entrance { fade: Tween::linear(0.0, 1.0, ms(90)), slide: Tween::linear([0.0, 8.0], [0.0, 0.0], ms(130)) }
    }
}

// The font has no signs for these
pub static LOCK: Icon = Icon { name: "lock", view: 16.0, body: r#"<path d="M3.5 7.5h9v6h-9zM5.5 7.5V5a2.5 2.5 0 0 1 5 0v2.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"# };
pub static MOON: Icon = Icon { name: "moon", view: 16.0, body: r#"<path d="M13 9.6A5.6 5.6 0 1 1 6.4 3a4.6 4.6 0 0 0 6.6 6.6z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" fill="none"/>"# };
pub static SNOW: Icon = Icon { name: "snow", view: 16.0, body: r#"<path d="M8 2v12M2.8 5l10.4 6M13.2 5L2.8 11M6.4 3L8 4.6L9.6 3M6.4 13L8 11.4L9.6 13" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"# };
pub static LEAVE: Icon = Icon { name: "leave", view: 16.0, body: r#"<path d="M6.5 13.5h-3v-11h3M7 8h6.5M10.8 5.2L13.5 8l-2.7 2.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"# };
pub static AGAIN: Icon = Icon { name: "again", view: 16.0, body: r#"<path d="M13 8a5 5 0 1 1-1.5-3.6L13 5.8M13 2.6v3.2H9.8" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"# };
pub static POWER: Icon = Icon { name: "power", view: 16.0, body: r#"<path d="M8 2v5.5M4.6 4.2a5.2 5.2 0 1 0 6.8 0" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" fill="none"/>"# };
pub static TIMER: Icon = Icon { name: "timer", view: 16.0, body: r#"<path d="M8 4.2a5 5 0 1 1 0 10a5 5 0 0 1 0-10zM8 6.6v2.6l1.6 1M6.4 1.8h3.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"# };
pub static PLAY: Icon = Icon { name: "play", view: 16.0, body: r#"<path d="M4.5 2.8v10.4L13 8z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="currentColor"/>"# };
pub static PAUSE: Icon = Icon { name: "pause", view: 16.0, body: r#"<path d="M5.2 3.2v9.6M10.8 3.2v9.6" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" fill="none"/>"# };
pub static NEXT: Icon = Icon { name: "next", view: 16.0, body: r#"<path d="M3 3.4v9.2L10 8z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="currentColor"/><path d="M12.6 3.4v9.2" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" fill="none"/>"# };
pub static BACK: Icon = Icon { name: "back", view: 16.0, body: r#"<path d="M13 3.4v9.2L6 8z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="currentColor"/><path d="M3.4 3.4v9.2" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" fill="none"/>"# };
pub static CLOSE: Icon = Icon { name: "close", view: 16.0, body: r#"<path d="M3.5 3.5l9 9M12.5 3.5l-9 9" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" fill="none"/>"# };

pub static CARROT: Icon = Icon { name: "carrot", view: 16.0, body: r#"<path d="M9.6 5.2c1.6 1 1.9 2.4 1.2 3.4L3.4 14.2c-.9.6-2-.4-1.5-1.4L6.6 5.6c.7-1 1.9-1.200 3-.4z" fill="currentColor"/><path d="M10.200 5.600c-.1-1.600.2-2.900 1.200-4M10.600 5.700c1-1.200 2.200-1.900 3.800-1.900M10.400 5.600l3-3.600" stroke="currentColor" stroke-opacity="0.75" stroke-width="1.3" stroke-linecap="round" fill="none"/>"# };
pub static HAY: Icon = Icon { name: "hay", view: 16.0, body: r#"<path d="M8 14V3M8 14C7 10 5.500 7 3 4.500M8 14c1-4 2.500-7 5-9.500M8 14C6 11.500 4 10 1.800 9M8 14c2-2.500 4-4 6.200-5M5 10.800h6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" fill="none"/>"# };
pub static DROP: Icon = Icon { name: "drop", view: 16.0, body: r#"<path d="M8 1.800C10.500 5 12.500 7.500 12.500 10a4.500 4.500 0 0 1-9 0C3.500 7.500 5.500 5 8 1.800z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" fill="none"/><path d="M6 10.300a2.100 2.100 0 0 0 1.900 2" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" fill="none"/>"# };
pub static CURE: Icon = Icon { name: "cure", view: 16.0, body: r#"<path d="M6.200 2.500h3.600v3.700h3.700v3.600H9.800v3.700H6.200V9.800H2.500V6.200h3.700z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" fill="none"/>"# };
pub static BALL: Icon = Icon { name: "ball", view: 16.0, body: r#"<path d="M14 8A6 6 0 1 1 2 8a6 6 0 0 1 12 0zM3.200 4.500c3.500.5 6.500 3.500 7 9M7 2.200c3.500 1 6 3.500 6.900 6.800" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" fill="none"/>"# };
pub static MESS: Icon = Icon { name: "mess", view: 16.0, body: r#"<path d="M7 12.500a2.500 2.500 0 1 1-5 0a2.500 2.500 0 0 1 5 0zM13.500 12.400a2.600 2.600 0 1 1-5.200 0a2.600 2.600 0 0 1 5.200 0zM10.300 8.200a2.400 2.400 0 1 1-4.800 0a2.400 2.400 0 0 1 4.800 0z" fill="currentColor"/>"# };

/// Whatever the accent is
pub fn carrot() -> Color {
    Color::srgb(0xff8a2b)
}

pub static GLOBE: Icon = Icon { name: "globe", view: 16.0, body: r#"<path d="M14 8A6 6 0 1 1 2 8a6 6 0 0 1 12 0zM2.2 8h11.6M8 2c-4 3.6-4 8.4 0 12M8 2c4 3.6 4 8.4 0 12" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" fill="none"/>"# };
pub static WIFI: Icon = Icon { name: "wifi", view: 16.0, body: r#"<path d="M1.8 6.4a9 9 0 0 1 12.4 0M4 8.8a5.8 5.8 0 0 1 8 0M6.2 11.1a2.6 2.6 0 0 1 3.6 0M8 13.2v.1" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none"/>"# };
pub static BLUETOOTH: Icon = Icon { name: "bluetooth", view: 16.0, body: r#"<path d="M4.4 5l7 6L8 14V2l3.4 3l-7 6" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"# };
pub static SLIDERS: Icon = Icon { name: "sliders", view: 16.0, body: r#"<path d="M2.5 5h6M12 5h1.5M2.5 11H4M7.5 11h6M12 5a1.7 1.7 0 1 1-3.4 0a1.7 1.7 0 0 1 3.4 0zM7.5 11a1.7 1.7 0 1 1-3.4 0a1.7 1.7 0 0 1 3.4 0z" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" fill="none"/>"# };

pub static CHIP: Icon = Icon { name: "chip", view: 16.0, body: r#"<path d="M4 4h8v8H4zM6.2 1.5V4M9.8 1.5V4M6.2 12v2.5M9.8 12v2.5M1.5 6.2H4M1.5 9.8H4M12 6.2h2.5M12 9.8h2.5" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"# };
pub static MEMORY: Icon = Icon { name: "memory", view: 16.0, body: r#"<path d="M1.5 4.5h13v7h-13zM4.6 7v2M8 7v2M11.4 7v2M4 11.5v2M8 11.5v2M12 11.5v2" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"# };
pub static SPEAKER: Icon = Icon { name: "speaker", view: 16.0, body: r#"<path d="M2 6v4h2.6L8.4 13V3L4.6 6z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="currentColor"/><path d="M11 5.6a3.6 3.6 0 0 1 0 4.8M13 3.6a6.4 6.4 0 0 1 0 8.8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" fill="none"/>"# };
pub static MUTE: Icon = Icon { name: "mute", view: 16.0, body: r#"<path d="M2 6v4h2.6L8.4 13V3L4.6 6z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="currentColor"/><path d="M11.2 6.2l3.4 3.6M14.6 6.2l-3.4 3.6" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" fill="none"/>"# };
pub static BATTERY: Icon = Icon { name: "battery", view: 16.0, body: r#"<path d="M4.5 3.5h7v11h-7z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" fill="currentColor"/><path d="M6.8 1.6h2.4" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" fill="none"/>"# };
pub static BOLT: Icon = Icon { name: "bolt", view: 16.0, body: r#"<path d="M9 1.5L3.5 9H8l-1 5.5L12.5 7H8z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="currentColor"/>"# };

pub fn rule() -> El {
    el().w_full().h(1.0).fill(line())
}

/// Runs a window without a screen, to see what moves in it
#[cfg(test)]
pub mod film {
    use rune::Runtime;

    pub const STEP: f64 = 1.0 / 60.0;

    pub fn at<S: 'static>(rt: &Runtime<S>, key: &str) -> Option<[f32; 4]> {
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).map(|e| e.rect)
    }

    /// Frames until nothing moves, with where `key` was in each one
    pub fn roll<S: 'static>(rt: &mut Runtime<S>, key: &str) -> Vec<Option<[f32; 4]>> {
        let mut out = vec![];
        loop {
            rt.frame(STEP);
            out.push(at(rt, key));
            if !rt.animating() {
                return out;
            }
            assert!(out.len() < 20, "still moving after 0.3 s");
        }
    }

    /// `values` go from one end to the other, stop between them and never pass them
    pub fn glides(values: &[f32], from: f32, to: f32) {
        assert_eq!(values.last(), Some(&to), "{values:?}");
        let (low, high) = (from.min(to), from.max(to));
        assert!(values.iter().all(|v| (low..=high).contains(v)), "{values:?}");
        assert!(values.iter().filter(|v| **v > low + 0.5 && **v < high - 0.5).count() > 3, "{values:?}");
    }
}
