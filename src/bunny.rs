//! A bunny of liquid metal that lives in the bar. It hops around, looks at things, gets sleepy and sleeps. The
//! mouse calls it, and a click makes it jump for joy.
//!
//! `bunny.wgsl` draws it in 3D, here is only what it does. Between movements it stays still and
//! asks for no frames, so that the graphics card can sleep as well.
use crate::look::accent;
use crate::pet::{Food, Look, Need};
use rune::{Color, El, ElementShader, Live, ShaderSpec, el};
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

/// The room it has in the bar, in points
pub const FIELD: f32 = 280.0;
/// These are for the bar. Where it is larger, so are they. From the middle of the bunny to its nose
const HALF: f32 = 16.0;
/// Seconds between its frames. More would be smoother and use more of the computer
const FRAME: f32 = 1.0 / 24.0;
const HOP: f32 = 0.42;
const REACH: f32 = 24.0;
/// Seconds
const MEAL: f32 = 2.6;
const BATH: f32 = 1.7;
/// It never shows exactly its side: a little towards who looks, its face is seen
const SIDE: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Doing {
    /// Nothing, until this time
    Sit(f32),
    /// A small movement, and when it began
    Blink(f32),
    Ears(f32),
    Look(f32, f32),
    /// Hops to a place. Each hop: when it began, from where and how far
    Go { to: f32, began: f32, from: f32, by: f32 },
    Joy(f32),
    LieDown(f32),
    Sleep(f32, f32),
    WakeUp(f32),
    Eat(f32),
    Wash(f32),
}

/// What the shader draws. The names are explained there
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub turn: f32,
    pub height: f32,
    pub pitch: f32,
    pub stretch: f32,
    pub ears: f32,
    pub eyes: f32,
    pub lie: f32,
    pub breath: f32,
    pub look: f32,
    pub dream: f32,
    pub flow: f32,
    pub size: f32,
    pub dirt: f32,
    pub thought: f32,
    pub love: f32,
}

/// The young ones are small
const SIZES: [f32; 3] = [0.72, 0.86, 1.0];
pub fn size(age: usize) -> f32 {
    SIZES[age.min(2)]
}

impl Pose {
    /// `wide` is the room it is in
    fn lanes(&self, wide: f32) -> [[f32; 4]; 4] {
        [[self.x / wide, self.turn, self.height, self.pitch], [self.stretch, self.ears, self.eyes, self.lie], [self.breath, self.look, self.dream, self.flow], [self.size, self.dirt, self.thought, self.love]]
    }

    /// Only this, in a room that is `wide`
    pub fn draw(&self, wide: f32) -> El {
        let [a, b, c, d] = self.lanes(wide);
        field(shader().uniform_vec4(a).uniform_vec4(b).uniform_vec4(c).uniform_color(accent()).uniform_vec4(d))
    }
}

pub struct Bunny {
    doing: Doing,
    x: f32,
    left: bool,
    /// Follows `left`
    turn: f32,
    /// Of the metal. Like the other pieces, it flows only while something moves
    flow: f32,
    /// Seconds. Small numbers, or after some days they would not tell two frames apart
    now: f32,
    clock: f64,
    /// When it wants to live again
    due: f64,
    /// When something last happened to it
    awake: f32,
    /// The computer has a lot to do, so it leaves it alone and sleeps
    pub busy: bool,
    seed: u32,
    /// Its room, and how much larger than in the bar everything is
    wide: f32,
    zoom: f32,
    /// How it is (`pet.rs`)
    look: Look,
    /// What it is eating or going to eat, and where that is
    meal: Option<(Food, f32)>,
    drawn: [Live<[f32; 4]>; 4],
}

/// 0 to 1, slow at both ends
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 0, 1 and 0 again
fn bump(t: f32) -> f32 {
    (t.clamp(0.0, 1.0) * PI).sin().max(0.0)
}

impl Bunny {
    pub fn new(seed: u32) -> Self {
        Self::room(seed, FIELD, crate::look::BAR)
    }

    /// In a room of this size
    pub fn room(seed: u32, wide: f32, tall: f32) -> Self {
        let b = Bunny { wide, zoom: tall / crate::look::BAR, look: Look::default(), meal: None, doing: Doing::Sit(1.0), x: wide * 0.6, left: true, turn: PI - SIDE, flow: 0.0, now: 0.0, clock: 0.0, due: 0.0, awake: 0.0, busy: false, seed: seed | 1, drawn: std::array::from_fn(|_| Live::new([0.0; 4])) };
        b.draw();
        b
    }

    /// Between 0 and 1
    fn chance(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }

    fn half(&self) -> f32 {
        HALF * self.zoom
    }

    fn go(&mut self, to: f32) {
        let to = to.clamp(self.half(), self.wide - self.half());
        if (to - self.x).abs() < 6.0 * self.zoom {
            self.doing = if self.meal.is_some() { Doing::Eat(self.now) } else { Doing::Sit(self.now + 1.0) };
            return;
        }
        self.left = to < self.x;
        let reach = REACH * self.zoom;
        let by = (to - self.x).clamp(-reach, reach);
        self.doing = Doing::Go { to, began: self.now, from: self.x, by };
    }

    /// The mouse is here
    pub fn call(&mut self, x: f32, clock: f64) {
        // Nothing is better than food, and whoever was put to bed stays there
        if self.meal.is_some() || self.look.asleep {
            return;
        }
        let before = self.doing;
        // It may have been still for seconds, and what begins now has to begin now
        self.step(clock);
        self.awake = self.now;
        self.come(x);
        if self.doing != before {
            self.due = 0.0;
        }
    }

    fn come(&mut self, x: f32) {
        match self.doing {
            Doing::Sleep(..) | Doing::LieDown(_) => self.doing = Doing::WakeUp(self.now),
            // A hop in the air ends first
            Doing::Go { began, from, by, .. } => {
                let to = x.clamp(self.half(), self.wide - self.half());
                self.doing = Doing::Go { to: if (to - from) * by > 0.0 { to } else { from + by }, began, from, by };
            }
            Doing::WakeUp(_) | Doing::Joy(_) | Doing::Eat(_) | Doing::Wash(_) => {}
            // Beside the mouse, not below it
            _ if (x - self.x).abs() > self.half() * 2.0 => self.go(x - self.half() * (x - self.x).signum()),
            _ => {}
        }
    }

    pub fn pet(&mut self, clock: f64) {
        self.step(clock);
        self.awake = self.now;
        if !matches!(self.doing, Doing::Joy(_)) && self.meal.is_none() && !self.look.asleep {
            self.stop();
            self.doing = Doing::Joy(self.now);
        }
    }

    /// Where it is, also in the middle of a hop. Something else begins now
    fn stop(&mut self) {
        if let Doing::Go { from, by, began, .. } = self.doing {
            self.x = from + by * ease((self.now - began) / HOP);
        }
        self.due = 0.0;
    }

    /// Puts it on the floor, where there is room, and it goes there
    pub fn feed(&mut self, what: Food, clock: f64) {
        self.step(clock);
        self.stop();
        self.awake = self.now;
        let (edge, way) = (self.half() * 1.7, if self.x > self.wide / 2.0 { -1.0 } else { 1.0 });
        let to = (self.x + way * REACH * self.zoom * 1.3).clamp(edge, self.wide - edge);
        self.meal = Some((what, to + way * self.half() * (0.35 + 0.65 * size(self.look.age))));
        self.left = way < 0.0;
        self.go(to);
    }

    /// What is on the floor to eat, where, and how much is left of it, 1 to 4
    pub fn meal(&self) -> Option<(Food, f32, u8)> {
        let (what, x) = self.meal?;
        let gone = if let Doing::Eat(t) = self.doing { (self.now - t) / MEAL } else { 0.0 };
        Some((what, x, 4 - (gone * 4.0).clamp(0.0, 3.0) as u8))
    }

    pub fn wash(&mut self, clock: f64) {
        self.step(clock);
        self.stop();
        self.awake = self.now;
        self.doing = Doing::Wash(self.now);
    }

    /// It is other than it was
    pub fn follow(&mut self, look: Look, clock: f64) {
        let old = std::mem::replace(&mut self.look, look);
        if old.asleep != look.asleep {
            self.step(clock);
            self.stop();
            self.meal = None;
            let down = matches!(self.doing, Doing::Sleep(..) | Doing::LieDown(_));
            if look.asleep && !down {
                self.doing = Doing::LieDown(self.now);
            } else if !look.asleep && down {
                self.awake = self.now;
                self.doing = Doing::WakeUp(self.now);
            }
        }
        if old != look {
            self.due = 0.0;
        }
    }

    /// What it does after sitting for a while
    fn decide(&mut self) {
        let now = self.now;
        let tired = now - self.awake > 75.0;
        let c = self.chance();
        self.doing = match c {
            _ if self.busy || self.look.asleep || tired && c < 0.5 => Doing::LieDown(now),
            c if c < 0.24 => Doing::Blink(now),
            c if c < 0.38 => Doing::Ears(now),
            c if c < 0.52 => Doing::Look(now, if self.chance() < 0.5 { -0.7 } else { 0.7 }),
            c if c < 0.56 && self.look.need == Need::None => Doing::Joy(now),
            _ => {
                let to = self.half() + self.chance() * (self.wide - 2.0 * self.half());
                return self.go(to);
            }
        };
    }

    fn rest(&mut self) {
        // Nothing else remembers a time now, only this
        self.awake -= self.now;
        self.now = 0.0;
        self.doing = Doing::Sit(1.5 + 4.5 * self.chance());
    }

    /// For every poll of the bar. Answers when to wake it, but only if that is not asked for yet:
    /// Rune keeps all the times it is given, and one more for each poll would soon be hundreds
    pub fn poll(&mut self, clock: f64) -> Option<f64> {
        // A frame may come a little before its time
        if clock < self.due - 0.017 {
            return None;
        }
        self.due = clock + self.step(clock) as f64;
        Some(self.due)
    }

    /// Lives until `clock`, in seconds. Says in how long it wants to be called again
    fn step(&mut self, clock: f64) -> f32 {
        let passed = (clock - std::mem::replace(&mut self.clock, clock)).max(0.0) as f32;
        self.now += passed;
        let now = self.now;
        // The next thing to do, when this one is over
        match self.doing {
            Doing::Sit(until) if now >= until => self.decide(),
            Doing::Blink(t) if now - t > 0.2 => self.rest(),
            Doing::Ears(t) if now - t > 0.5 => self.rest(),
            Doing::Look(t, _) if now - t > 1.8 => self.rest(),
            Doing::Joy(t) if now - t > 0.95 => self.rest(),
            Doing::WakeUp(t) if now - t > 0.8 => self.rest(),
            Doing::LieDown(t) if now - t > 0.9 => {
                let long = 40.0 + 80.0 * self.chance();
                self.doing = Doing::Sleep(now, now + long);
            }
            Doing::Eat(t) if now - t > MEAL => {
                // Hay is only food
                let good = self.meal.take().is_some_and(|m| m.0 == Food::Carrot);
                if good { self.doing = Doing::Joy(now) } else { self.rest() }
            }
            Doing::Wash(t) if now - t > BATH => self.doing = Doing::Joy(now),
            Doing::Sleep(_, until) if now > until && !self.look.asleep => {
                self.awake = now;
                self.doing = Doing::WakeUp(now);
            }
            Doing::Go { to, began, from, by } if now - began >= HOP => {
                self.x = from + by;
                if (to - self.x).abs() < 6.0 * self.zoom && self.meal.is_none() { self.rest() } else { self.go(to) }
            }
            _ => {}
        }
        let goal = if self.left { PI - SIDE } else { SIDE };
        self.flow = (self.flow + passed.min(0.1) * if matches!(self.doing, Doing::Sleep(..)) { 0.5 } else { 1.4 }) % 1000.0;
        let now = self.now;
        let most = passed.min(0.1) * 11.0;
        self.turn += (goal - self.turn).clamp(-most, most);
        self.draw();
        match self.doing {
            Doing::Sit(until) if self.turn == goal => (until - now).max(FRAME),
            // It turns the head, and then holds it there
            Doing::Look(t, _) if self.turn == goal && (0.3..1.45).contains(&(now - t)) => 1.5 - (now - t),
            // It breathes slowly
            Doing::Sleep(..) => 0.2,
            _ => FRAME,
        }
    }

    pub fn pose(&self) -> Pose {
        let now = self.now;
        let sad = self.look.need != Need::None;
        let (ears, eyes) = if sad { (0.42, 0.35) } else { (0.05, 0.0) };
        let mut p = Pose { x: self.x, turn: self.turn, ears, eyes, flow: self.flow, size: size(self.look.age), dirt: self.look.dirt as f32 / 4.0, ..Default::default() };
        // What it thinks of, while it does nothing better
        if matches!(self.doing, Doing::Sit(_) | Doing::Blink(_) | Doing::Ears(_) | Doing::Look(..) | Doing::Go { .. }) && self.meal.is_none() {
            p.thought = self.look.need as u32 as f32;
        }
        match self.doing {
            Doing::Sit(_) => {}
            Doing::Blink(t) => p.eyes = p.eyes.max(bump((now - t) / 0.2)),
            Doing::Ears(t) => p.ears += 0.3 * ((now - t) / 0.5 * TAU * 1.5).sin().abs() * (1.0 - (now - t) / 0.5).max(0.0),
            Doing::Look(t, to) => {
                let k = now - t;
                p.look = to * ease(k / 0.3) * (1.0 - ease((k - 1.5) / 0.3));
            }
            Doing::Go { began, from, by, .. } => {
                let k = ((now - began) / HOP).clamp(0.0, 1.0);
                // It pushes, flies and lands
                let air = ((k - 0.14) / 0.72).clamp(0.0, 1.0);
                p.x = from + by * ease(air);
                p.height = 0.24 * bump(air);
                p.pitch = 0.3 * (air * PI).cos() * bump(k);
                p.stretch = bump(air) * 0.95 - 0.35 * (bump(k / 0.2) + bump((k - 0.82) / 0.18));
                p.ears = ears + 0.03 + 0.42 * bump(air) * (1.0 - ears);
            }
            Doing::Joy(t) => {
                // Two jumps, with a whole turn in the first
                let k = (now - t) / 0.95;
                let (a, b) = ((k / 0.6).clamp(0.0, 1.0), ((k - 0.64) / 0.36).clamp(0.0, 1.0));
                p.height = 0.34 * bump(a) + 0.14 * bump(b);
                p.turn += TAU * ease(a);
                p.stretch = 0.3 * bump(a);
                p.ears = 0.05 + 0.35 * bump(a);
                p.eyes = ease(k / 0.1) * (1.0 - ease((k - 0.9) / 0.1));
                p.love = 1.0 + k.clamp(0.0, 0.99);
            }
            Doing::Eat(t) => {
                // The head goes down to it, and chews
                let k = now - t;
                let down = ease(k / 0.3) * (1.0 - ease((k - MEAL + 0.3) / 0.3));
                p.lie = down * (0.62 + 0.13 * (k * TAU * 2.2).sin());
                p.eyes = 0.0;
                p.ears = 0.05 + 0.2 * down;
            }
            Doing::Wash(t) => {
                // It shakes the water off, more and then less
                let k = (now - t) / BATH;
                let much = bump(k);
                p.look = 0.55 * much * (k * TAU * 6.0).sin();
                p.pitch = 0.05 * much * (k * TAU * 6.0 + 1.0).sin();
                p.stretch = 0.12 * much * (k * TAU * 12.0).sin();
                p.eyes = ease(k / 0.12) * (1.0 - ease((k - 0.88) / 0.12));
                p.ears = 0.05 + 0.5 * much;
            }
            Doing::LieDown(t) => (p.lie, p.eyes, p.ears) = Self::sleepy(ease((now - t) / 0.9)),
            Doing::Sleep(t, _) => {
                (p.lie, p.eyes, p.ears) = Self::sleepy(1.0);
                p.breath = ((now - t) * TAU / 3.6).sin();
                p.dream = 1.0 + ((now - t) / 4.5).fract();
            }
            Doing::WakeUp(t) => {
                let k = (now - t) / 0.8;
                (p.lie, p.eyes, p.ears) = Self::sleepy(1.0 - ease(k));
                p.stretch = 0.5 * bump(k);
            }
        }
        p
    }

    fn sleepy(k: f32) -> (f32, f32, f32) {
        (k, k, 0.05 + 0.9 * k)
    }

    fn draw(&self) {
        for (live, lane) in self.drawn.iter().zip(self.pose().lanes(self.wide)) {
            live.set(lane);
        }
    }

    /// `still` when Windows is told to show no animations
    pub fn view(&self, still: bool) -> El {
        if still {
            let lie = if self.look.asleep { Self::sleepy(1.0) } else { (0.0, 0.0, 0.05) };
            let now = self.pose();
            return Pose { x: self.wide / 2.0, turn: SIDE, lie: lie.0, eyes: lie.1, ears: lie.2, size: now.size, dirt: now.dirt, thought: now.thought, ..Default::default() }.draw(self.wide);
        }
        let [a, b, c, d] = &self.drawn;
        // Sick, it is pale and a bit green
        let color = if self.look.need == Need::Cure { accent().mix(Color::srgb(0x9fc98a), 0.65) } else { accent() };
        field(shader().live_vec4(a).live_vec4(b).live_vec4(c).uniform_color(color).live_vec4(d))
    }
}

fn shader() -> ElementShader {
    static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
    ElementShader::new(SPEC.get_or_init(|| ShaderSpec::new(include_str!("bunny.wgsl")))).hide_while_compiling()
}

fn field(shader: ElementShader) -> El {
    el().w_full().h_full().shader(shader)
}

/// Every pose at once, large, to look at the model: `metal --window bunny --snap bunny.png`
#[cfg(debug_assertions)]
pub fn sheet(_: &(), _: &mut rune::Cx<()>) -> El {
    let at = |doing, now: f32, left: bool| {
        let mut b = Bunny::new(1);
        (b.doing, b.now, b.x, b.left, b.turn) = (doing, now, FIELD / 2.0, left, if left { PI - SIDE } else { SIDE });
        b.pose()
    };
    let needs = |need, age, dirt| {
        let mut b = Bunny::new(1);
        (b.x, b.left, b.turn, b.look) = (FIELD / 2.0, false, SIDE, Look { need, age, dirt, ..Default::default() });
        b.pose()
    };
    let go = Doing::Go { to: 999.0, began: 0.0, from: FIELD / 2.0, by: 0.0 };
    let mut half = at(Doing::Sit(9.0), 0.0, false);
    half.turn = -PI / 4.0;
    let mut front = half;
    front.turn = -PI / 2.0;
    let mut back = half;
    back.turn = PI * 0.75;
    let poses = [
        at(Doing::Sit(9.0), 0.0, false), half, front, back,
        at(go, 0.05, false), at(go, 0.14, false), at(go, 0.21, false), at(go, 0.33, false),
        at(Doing::Look(0.0, 0.7), 0.8, false), at(Doing::Joy(0.0), 0.2, false), at(Doing::LieDown(0.0), 0.45, true), at(Doing::Sleep(0.0, 9.0), 2.0, true),
        needs(Need::Food, 0, 0), needs(Need::Bath, 1, 4), needs(Need::Cure, 2, 2), needs(Need::Play, 0, 0),
        needs(Need::Sleep, 2, 0), at(Doing::Joy(0.0), 0.6, false), at(Doing::Eat(0.0), 1.0, false), at(Doing::Wash(0.0), 0.7, false),
    ];
    let one = |p: &Pose| el().size(240.0, 200.0).child(p.draw(FIELD));
    // And the first ones as large as they are in the bar
    let small = poses.iter().map(|p| el().size(48.0, crate::look::BAR).child(one(p).w_full().h_full()));
    let rows = poses.chunks(4).map(|r| rune::row().children(r.iter().map(one).collect::<Vec<_>>()));
    rune::col().fill(crate::look::bg()).children(rows.collect::<Vec<_>>()).child(rune::row().children(small.collect::<Vec<_>>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs it like the bar does, and says how many frames it asked for
    fn live(b: &mut Bunny, from: f64, seconds: f64, mut see: impl FnMut(&Bunny)) -> usize {
        let (mut now, mut frames) = (from, 0);
        while now < from + seconds {
            now += b.step(now) as f64;
            frames += 1;
            see(b);
        }
        frames
    }

    #[test]
    fn stays_in_the_field_and_rests() {
        for seed in 1..30 {
            let mut b = Bunny::new(seed * 7919);
            let (mut slept, mut hopped) = (false, false);
            let frames = live(&mut b, 0.0, 600.0, |b| {
                let p = b.pose();
                assert!((HALF - 0.01..=FIELD - HALF + 0.01).contains(&p.x), "{p:?}");
                assert!(p.lanes(FIELD).iter().flatten().all(|v| v.is_finite()) && p.height >= 0.0, "{p:?}");
                slept |= matches!(b.doing, Doing::Sleep(..));
                hopped |= matches!(b.doing, Doing::Go { .. });
            });
            println!("{:.1} frames a second", frames as f32 / 600.0);
            assert!(slept && hopped, "seed {seed}: slept {slept} hopped {hopped}");
            assert!(frames < 600 * 10, "seed {seed}: {frames} frames in 10 minutes");
        }
    }

    #[test]
    fn comes_when_called() {
        for x in [20.0, 150.0, FIELD] {
            let mut b = Bunny::new(5);
            b.step(0.0);
            b.call(x, 0.0);
            let mut near = false;
            live(&mut b, 0.0, 8.0, |b| near |= (b.x - x).abs() < HALF * 2.0);
            assert!(near, "{x}");
        }
    }

    #[test]
    fn wakes_up_and_jumps() {
        let mut b = Bunny::new(3);
        b.step(10.0);
        b.doing = Doing::Sleep(b.now, b.now + 100.0);
        b.call(10.0, 10.0);
        assert!(matches!(b.doing, Doing::WakeUp(_)));
        b.pet(10.0);
        let mut top: f32 = 0.0;
        live(&mut b, 10.0, 0.9, |b| top = top.max(b.pose().height));
        assert!(top > 0.3, "{top}");
    }

    /// The bar is also polled for its own reasons, many times a second
    #[test]
    fn asks_for_each_frame_only_once() {
        let mut b = Bunny::new(21);
        let (mut asked, mut drawn, mut polls) = (std::collections::BTreeSet::new(), 0, 0);
        for ms in 0..60_000u64 {
            let own = ms % 37 == 0;
            let woken = asked.first().is_some_and(|due| *due <= ms);
            while asked.first().is_some_and(|due| *due <= ms) {
                asked.pop_first();
            }
            if own || woken {
                polls += 1;
                if let Some(due) = b.poll(ms as f64 / 1000.0) {
                    asked.insert((due * 1000.0).ceil() as u64);
                    drawn += 1;
                }
                assert!(!asked.is_empty() && asked.len() <= 2, "{asked:?}");
            }
        }
        println!("{drawn} frames, {polls} polls in a minute");
        assert!(drawn < 60 * 14 && polls < 60 * 45, "{drawn} {polls}");
    }

    #[test]
    fn leaves_a_busy_computer_alone() {
        let mut b = Bunny::new(9);
        b.busy = true;
        live(&mut b, 0.0, 10.0, |_| {});
        assert!(matches!(b.doing, Doing::Sleep(..)), "{:?}", b.doing);
    }

    #[test]
    fn it_goes_to_its_food_and_eats_it() {
        for (wide, tall) in [(FIELD, 32.0), (312.0, 112.0)] {
            for seed in 1..40 {
                let mut b = Bunny::room(seed * 31, wide, tall);
                live(&mut b, 0.0, seed as f64, |_| {});
                let clock = b.clock;
                b.feed(if seed % 2 == 0 { Food::Hay } else { Food::Carrot }, clock);
                let x = b.meal().unwrap().1;
                assert!(x > 4.0 && x < wide - 4.0, "{x} of {wide}");
                // The mouse does not take it away from there
                b.call(wide - x, clock);
                let (mut left, mut near) = (vec![], f32::MAX);
                live(&mut b, clock, 6.0, |b| {
                    left.extend(b.meal().map(|m| m.2));
                    if matches!(b.doing, Doing::Eat(_)) {
                        near = near.min((b.x - x).abs());
                        assert_eq!(b.left, x < b.x);
                    }
                });
                assert!(near < 1.7 * HALF * tall / 32.0, "{near}");
                assert!(b.meal().is_none() && left.is_sorted_by(|a, b| a >= b) && left.last() == Some(&1), "{left:?}");
            }
        }
    }

    #[test]
    fn it_stays_in_bed_until_it_is_time() {
        let mut b = Bunny::new(4);
        b.step(5.0);
        b.follow(Look { asleep: true, ..Default::default() }, 5.0);
        b.call(20.0, 5.1);
        b.pet(5.2);
        live(&mut b, 5.2, 600.0, |b| assert!(matches!(b.doing, Doing::LieDown(_) | Doing::Sleep(..)), "{:?}", b.doing));
        let clock = b.clock;
        b.follow(Look::default(), clock);
        assert!(matches!(b.doing, Doing::WakeUp(_)));
    }

    #[test]
    fn it_shows_what_it_needs() {
        let mut b = Bunny::new(4);
        b.step(0.0);
        assert_eq!(b.pose().thought, 0.0);
        b.follow(Look { need: Need::Cure, ..Default::default() }, 0.0);
        let p = b.pose();
        assert!(p.thought == 3.0 && p.ears > 0.3 && p.eyes > 0.2, "{p:?}");
        // It costs no more than before
        let frames = live(&mut b, 0.0, 600.0, |_| {});
        assert!(frames < 600 * 10, "{frames}");
        b.pet(600.0);
        assert!(b.pose().love >= 1.0 && b.pose().thought == 0.0);
    }

    /// Nothing jumps from one frame to the next, except when it is called in the middle of a thing
    #[test]
    fn moves_smoothly() {
        let mut b = Bunny::new(11);
        let mut last = b.pose().x;
        live(&mut b, 0.0, 300.0, |b| {
            let x = b.pose().x;
            assert!((x - last).abs() < 8.0, "{last} {x} {:?}", b.doing);
            last = x;
        });
    }
}
