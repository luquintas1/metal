//! The logo, "metal." as a hologram in 3D (`logo.wgsl`). It swings when the mouse comes, and then rests: at rest
//! nothing is drawn.
use crate::look::accent;
use rune::{El, ElementShader, Live, ShaderSpec, el};
use std::f32::consts::TAU;
use std::sync::OnceLock;

pub const SIZE: (f32, f32) = (90.0, 26.0);
/// How far it is turned at rest, and at most when it swings
const REST: f32 = 0.05;
const FAR: f32 = 0.75;
/// Seconds
const SWING: f64 = 1.3;
const FRAME: f64 = 1.0 / 60.0;

pub struct Logo {
    turned: Live<f32>,
    /// `None`: it rests
    began: Option<f64>,
}

impl Default for Logo {
    fn default() -> Self {
        Logo { turned: Live::new(REST), began: None }
    }
}

impl Logo {
    /// Not again while it is still going
    pub fn swing(&mut self, clock: f64) {
        self.began.get_or_insert(clock);
    }

    /// Moves it. When it wants to be called again
    pub fn step(&mut self, clock: f64) -> Option<f64> {
        let k = ((clock - self.began?) / SWING).clamp(0.0, 1.0) as f32;
        // To one side and to the other, less each time
        self.turned.set(REST - FAR * (k * TAU * 1.5).sin() * (1.0 - k).powi(2));
        if k >= 1.0 {
            self.turned.set(REST);
            self.began = None;
        }
        self.began.map(|_| clock + FRAME)
    }

    /// `still` when Windows is told to show no animations
    pub fn view(&self, still: bool) -> El {
        static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
        let shader = ElementShader::new(SPEC.get_or_init(|| ShaderSpec::new(concat!(include_str!("studio.wgsl"), include_str!("letters.wgsl"), include_str!("logo.wgsl"))))).hide_while_compiling();
        let shader = if still { shader.uniform_f32(REST) } else { shader.live_f32(&self.turned) };
        el().size(SIZE.0, SIZE.1).shader(shader.uniform_f32(0.0).uniform_f32(0.0).uniform_f32(0.0).uniform_color(accent()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_swings_and_then_rests() {
        let mut l = Logo::default();
        assert_eq!(l.step(5.0), None);
        l.swing(5.0);
        let (mut clock, mut seen) = (5.0, vec![]);
        while let Some(next) = l.step(clock) {
            // The mouse that comes again does not start it over
            l.swing(clock);
            seen.push(l.turned.get());
            clock = next;
        }
        assert!((SWING - 0.01..SWING + 0.1).contains(&(clock - 5.0)), "{clock}");
        assert!(seen.iter().any(|t| *t < 0.0) && seen.iter().any(|t| *t > REST) && seen.windows(2).all(|w| (w[0] - w[1]).abs() < 0.1), "{seen:?}");
        assert_eq!((l.turned.get(), l.step(clock + 1.0)), (REST, None));
    }
}
