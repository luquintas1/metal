//! The numbers of the bar, drawn: a ring around the icon, or a straight bar beside it. What changes now
//! and then glides. What changes every second does not: it would never let the graphics card rest.
use crate::hub::Snap;
use crate::look::*;
use crate::net::{By, Level};
use rune::{Color, El, ElementShader, Icon, Live, ShaderSpec, el, icon, row};
use std::sync::OnceLock;

const SIZE: f32 = 22.0;
const THICK: f32 = 2.0;
/// How high the straight ones are
const METER: f32 = 4.0;
/// Seconds
const GLIDE: f64 = 0.45;
const FRAME: f64 = 1.0 / 60.0;

/// When the color says that it is too much, or too little
#[derive(Clone, Copy, PartialEq)]
pub enum Bad {
    Never,
    Full,
    Empty,
}

pub struct Gauge {
    drawn: Live<f32>,
    from: f32,
    to: f32,
    /// `None`: it is there
    began: Option<f64>,
}

impl Default for Gauge {
    fn default() -> Self {
        Gauge { drawn: Live::new(0.0), from: 0.0, to: 0.0, began: None }
    }
}

impl Gauge {
    fn go(&mut self, to: f32, clock: f64) {
        let to = to.clamp(0.0, 1.0);
        // From where it is, also when it was still on its way. Less than this nobody sees
        if (to - self.to).abs() >= 0.005 {
            (self.from, self.to, self.began) = (self.drawn.get(), to, Some(clock));
        }
    }

    /// There, at once
    fn jump(&mut self, to: f32) {
        self.to = to.clamp(0.0, 1.0);
        self.drawn.set(self.to);
        self.began = None;
    }

    /// Whether it is still on its way
    fn step(&mut self, clock: f64) -> bool {
        let Some(began) = self.began else { return false };
        let k = ((clock - began) / GLIDE).clamp(0.0, 1.0) as f32;
        // Slower and slower
        self.drawn.set(self.from + (self.to - self.from) * (1.0 - (1.0 - k).powi(3)));
        if k >= 1.0 {
            self.began = None;
        }
        self.began.is_some()
    }

    /// `still` when Windows is told to show no animations
    pub fn view(&self, sign: &'static Icon, bad: Bad, quiet: bool, still: bool) -> El {
        static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
        let shader = ElementShader::new(SPEC.get_or_init(|| ShaderSpec::new(include_str!("gauge.wgsl")))).hide_while_compiling();
        let shader = if still { shader.uniform_f32(self.to) } else { shader.live_f32(&self.drawn) };
        let color = if quiet { muted() } else { ink() };
        let shader = shader.uniform_f32(bad as u32 as f32).uniform_f32(THICK / SIZE).uniform_f32(0.0)
            .uniform_color(color).uniform_color(accent()).uniform_color(ink().alpha(0.22));
        el().size(SIZE, SIZE).center().child(el().absolute(0.0, 0.0).size(SIZE, SIZE).shader(shader)).child(icon(sign, 12.0).color(color))
    }

    /// Straight, and growing to the right
    pub fn meter(&self, long: f32, color: Color, still: bool) -> El {
        static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
        let shader = ElementShader::new(SPEC.get_or_init(|| ShaderSpec::new(include_str!("meter.wgsl")))).hide_while_compiling();
        let shader = if still { shader.uniform_f32(self.to) } else { shader.live_f32(&self.drawn) };
        let shader = shader.uniform_f32(0.0).uniform_f32(0.0).uniform_f32(0.0).uniform_color(color).uniform_color(ink().alpha(0.22));
        el().size(long, METER).shader(shader)
    }
}

/// The clock is in 3D (`dial.wgsl`): smaller than this it would only be a stain
const DIAL: f32 = 24.0;

/// How far around the rings of the hours and of the minutes are, for a time like `15:42`
fn turns(time: &str) -> (f32, f32) {
    let mut parts = time.split(':').map(|p| p.parse::<f32>().unwrap_or(0.0));
    let (hour, minute) = (parts.next().unwrap_or(0.0), parts.next().unwrap_or(0.0));
    ((hour % 12.0 + minute / 60.0) / 12.0, minute / 60.0)
}

/// The day, two rings that light up with it, and the time. The bar and the island over it both draw
/// this one, in the same place
pub fn clock(x: &Snap) -> El {
    static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
    let (hour, minute) = turns(&x.time);
    let dial = ElementShader::new(SPEC.get_or_init(|| ShaderSpec::new(concat!(include_str!("studio.wgsl"), include_str!("dial.wgsl"))))).hide_while_compiling()
        .uniform_f32(hour).uniform_f32(minute).uniform_f32(0.0).uniform_f32(0.0).uniform_color(accent());
    row().key("clock").center_y().gap(10.0).px(24.0).child(t(x.date.clone(), BODY, faint()))
        .child(row().center_y().gap(6.0).child(el().size(DIAL, DIAL).shader(dial)).child(t(x.time.clone(), STRONG, ink())))
}

#[derive(Default)]
pub struct Gauges {
    pub cpu: Gauge,
    pub memory: Gauge,
    pub net: Gauge,
    pub volume: Gauge,
    pub battery: Gauge,
}

impl Gauges {
    fn all(&mut self) -> [&mut Gauge; 5] {
        [&mut self.cpu, &mut self.memory, &mut self.net, &mut self.volume, &mut self.battery]
    }

    /// The numbers are others
    pub fn follow(&mut self, x: &Snap, clock: f64) {
        self.cpu.jump(x.cpu.last().copied().unwrap_or(0.0));
        self.memory.jump(x.memory);
        // Until its quality is known, the signal is all there is
        let signal = if x.net.by == By::Wifi { x.net.signal.unwrap_or(100) as f32 / 100.0 } else { 1.0 };
        self.net.go(if x.net.level == Level::Internet { x.quality.map_or(signal, |q| q.score()) } else { 0.0 }, clock);
        self.volume.go(x.volume.map_or(0.0, |(v, muted)| if muted { 0.0 } else { v as f32 / 100.0 }), clock);
        self.battery.go(x.battery.map_or(0.0, |b| b.0 as f32 / 100.0), clock);
    }

    /// Moves them. When it wants to be called again
    pub fn step(&mut self, clock: f64) -> Option<f64> {
        let moving = self.all().into_iter().fold(false, |any, g| g.step(clock) || any);
        moving.then_some(clock + FRAME)
    }

    /// All of them where they go, at once
    pub fn land(&mut self) {
        for g in self.all() {
            g.jump(g.to);
        }
    }

    #[cfg(test)]
    pub fn shown(&mut self) -> [f32; 5] {
        self.all().map(|g| g.drawn.get())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_glides_and_then_rests() {
        let mut g = Gauges::default();
        let mut x = Snap { volume: Some((80, false)), ..Default::default() };
        g.follow(&x, 0.0);
        let (mut clock, mut seen) = (0.0, vec![]);
        while let Some(next) = g.step(clock) {
            seen.push(g.shown()[3]);
            clock = next;
        }
        assert!(seen.len() > 20 && seen.is_sorted() && seen.iter().all(|v| *v <= 0.8), "{seen:?}");
        assert_eq!(g.shown(), [0.0, 0.0, 0.0, 0.8, 0.0]);
        // The same number wakes nobody up
        g.follow(&x, clock);
        assert_eq!(g.step(clock + 1.0), None);
        // Another one before it gets there: it turns around from where it is
        x.volume = Some((20, false));
        g.follow(&x, 10.0);
        g.step(10.1);
        let half = g.shown()[3];
        x.volume = Some((90, false));
        g.follow(&x, 10.1);
        g.step(10.1);
        assert!(half < 0.8 && half > 0.2 && g.shown()[3] == half);
        // Muted is empty, whatever the volume is
        x.volume = Some((90, true));
        g.follow(&x, 20.0);
        g.step(30.0);
        assert_eq!(g.shown()[3], 0.0);
    }

    #[test]
    fn the_rings_tell_the_time() {
        assert_eq!([turns("00:00"), turns("15:00"), turns("06:30"), turns("")], [(0.0, 0.0), (0.25, 0.0), (6.5 / 12.0, 0.5), (0.0, 0.0)]);
    }

    /// They are others every second, so gliding would mean drawing half of the time
    #[test]
    fn what_changes_every_second_wakes_nobody_up() {
        let mut g = Gauges::default();
        for n in 1..5 {
            let v = n as f32 * 0.2;
            g.follow(&Snap { cpu: vec![v], memory: v, ..Default::default() }, n as f64);
            assert_eq!((g.step(n as f64), g.shown()), (None, [v, v, 0.0, 0.0, 0.0]));
        }
    }
}
