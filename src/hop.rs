//! The game of the bunny: it runs, and jumps over pieces of metal. The carrots it catches are for
//! eating later (`pet.rs`). Here are the rules and the drawing, `care.rs` starts it and pays.
use crate::bunny::{Pose, size};
use crate::look::*;
use crate::metal::metal;
use rune::{El, el, icon};

/// In points
pub const FIELD: (f32, f32) = (312.0, 176.0);
const GROUND: f32 = 22.0;
/// Where the bunny is, how large it is drawn, and what of it touches things: less than what is seen
const X: f32 = 54.0;
const TALL: f32 = 58.0;
const BODY_SIZE: (f32, f32) = (22.0, 24.0);
pub const CARROT_SIZE: f32 = 18.0;
/// Points per second, and how much faster in each second
const SPEED: (f32, f32) = (170.0, 340.0);
const FASTER: f32 = 3.2;
const GRAVITY: f32 = 1500.0;
const JUMP: f32 = 520.0;
/// A jump asked for this many seconds before it lands still counts
const EARLY: f32 = 0.12;
const FRAME: f64 = 1.0 / 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    /// Width and height
    Stone(f32, f32),
    /// How high it is
    Carrot(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    Ready,
    Running,
    Over,
}

pub struct Game {
    pub stage: Stage,
    pub carrots: u32,
    /// Set by who pays
    pub record: bool,
    /// How high it is, and how fast it goes up
    y: f32,
    up: f32,
    wants: f32,
    speed: f32,
    run: f32,
    /// Until the next stone comes
    next: f32,
    things: Vec<(f32, What)>,
    seed: u32,
    clock: f64,
    due: f64,
    ended: f64,
}

impl Game {
    pub fn new(seed: u32, clock: f64) -> Self {
        Game { stage: Stage::Ready, carrots: 0, record: false, y: 0.0, up: 0.0, wants: 0.0, speed: SPEED.0, run: 0.0, next: 260.0, things: vec![], seed: seed | 1, clock, due: 0.0, ended: 0.0 }
    }

    pub fn score(&self) -> u32 {
        (self.run / 20.0) as u32
    }

    fn chance(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }

    /// Also starts it. Whoever hits something is still pressing: that does not start another one
    pub fn can_restart(&self, clock: f64) -> bool {
        self.stage == Stage::Over && clock - self.ended > 0.45
    }

    pub fn jump(&mut self, clock: f64) {
        match self.stage {
            Stage::Over => return,
            Stage::Ready => (self.stage, self.clock) = (Stage::Running, clock),
            Stage::Running => {}
        }
        self.wants = EARLY;
        self.due = 0.0;
    }

    /// For every poll. When to wake it, if that is not asked for yet, and whether it has just ended
    pub fn poll(&mut self, clock: f64) -> (Option<f64>, bool) {
        if self.stage != Stage::Running || clock < self.due - 0.004 {
            return (None, false);
        }
        // After a pause of the computer it goes on from where it was
        let mut left = (clock - std::mem::replace(&mut self.clock, clock)).clamp(0.0, 0.05) as f32;
        while left > 0.0 && self.stage == Stage::Running {
            let step = left.min(1.0 / 120.0);
            self.step(step);
            left -= step;
        }
        if self.stage == Stage::Over {
            self.ended = clock;
            return (None, true);
        }
        self.due = clock + FRAME;
        (Some(self.due), false)
    }

    fn step(&mut self, dt: f32) {
        self.speed = (self.speed + FASTER * dt).min(SPEED.1);
        let by = self.speed * dt;
        self.run += by;
        if self.wants > 0.0 && self.y == 0.0 {
            (self.up, self.wants) = (JUMP, 0.0);
        }
        self.wants -= dt;
        if self.up != 0.0 || self.y > 0.0 {
            self.up -= GRAVITY * dt;
            self.y += self.up * dt;
            if self.y <= 0.0 {
                (self.y, self.up) = (0.0, 0.0);
            }
        }
        self.things.iter_mut().for_each(|t| t.0 -= by);
        self.things.retain(|t| t.0 > -40.0);
        self.next -= by;
        if self.next <= 0.0 {
            self.more();
        }

        let (half, y) = (BODY_SIZE.0 / 2.0, self.y);
        let beside = |x: f32, w: f32| (x - X).abs() < half + w / 2.0;
        self.stage = if self.things.iter().any(|&(x, t)| matches!(t, What::Stone(w, h) if beside(x, w) && y < h - 3.0)) { Stage::Over } else { Stage::Running };
        let before = self.things.len();
        // Easier to catch than what it looks
        self.things.retain(|&(x, t)| !matches!(t, What::Carrot(h) if beside(x, CARROT_SIZE + 6.0) && h < y + BODY_SIZE.1 + 14.0 && h + CARROT_SIZE > y));
        self.carrots += (before - self.things.len()) as u32;
    }

    /// Another stone, always with room to land before it, and maybe a carrot
    fn more(&mut self) {
        let from = FIELD.0 + 30.0;
        let (w, h) = (13.0 + 15.0 * self.chance(), 18.0 + 24.0 * self.chance());
        self.things.push((from, What::Stone(w, h)));
        self.next = self.speed * (1.0 + 0.9 * self.chance());
        let c = self.chance();
        if c < 0.22 {
            // Over the stone, for who jumps well
            self.things.push((from, What::Carrot(h + 28.0)));
        } else if c < 0.5 {
            self.things.push((from + self.next / 2.0, What::Carrot(5.0)));
        }
    }

    pub fn view(&self, age: usize) -> El {
        let floor = FIELD.1 - GROUND;
        let mut out = el().key("game").w_full().h_full().instant_changes();
        // The ground goes by
        let marks = (0..8).map(|i| {
            let x = (i as f32 * 48.0 - self.run % 48.0) + (i as f32 + (self.run / 48.0).floor()) % 3.0 * 9.0;
            at_once(el().key(format!("mark-{i}"))).absolute(x, floor + 8.0 + (i as f32 + (self.run / 48.0).floor()) % 2.0 * 5.0).size(9.0, 2.0).radius(1.0).fill(line())
        });
        out = out.child(el().absolute(0.0, floor).size(FIELD.0, 1.0).fill(line())).children(marks.collect::<Vec<_>>());
        for &(x, what) in &self.things {
            out = out.child(match what {
                What::Stone(w, h) => metal(0.0).absolute(x - w / 2.0, floor - h).size(w, h).radius(w * 0.42),
                What::Carrot(h) => el().absolute(x - CARROT_SIZE / 2.0, floor - h - CARROT_SIZE).size(CARROT_SIZE, CARROT_SIZE).child(icon(&CARROT, CARROT_SIZE).color(carrot())),
            });
        }
        let wide = TALL * 1.6;
        let k = self.run / 26.0;
        let air = self.y > 0.0;
        let running = self.stage == Stage::Running;
        let pose = Pose {
            x: wide / 2.0,
            turn: 0.3,
            // On the ground it goes in small hops
            height: if air || !running { 0.0 } else { 0.07 * k.sin().abs() },
            pitch: if air { (self.up / JUMP).clamp(-1.0, 1.0) * 0.3 } else { 0.0 },
            stretch: if air { 0.9 } else if running { 0.45 * (2.0 * k).sin() } else { 0.0 },
            ears: if running { 0.42 } else { 0.05 },
            eyes: if self.stage == Stage::Over { 1.0 } else { 0.0 },
            flow: self.run / 160.0,
            size: size(age),
            ..Default::default()
        };
        // Its feet are a bit over the end of its picture
        out.child(el().absolute(X - wide / 2.0, floor - self.y - TALL + 5.0).size(wide, TALL).child(pose.draw(wide)))
    }
}

/// For the pictures
#[cfg(debug_assertions)]
pub fn pretend() -> Game {
    let mut g = Game::new(11, 0.0);
    g.jump(0.0);
    let mut clock = 0.0;
    while g.things.len() < 3 && g.stage == Stage::Running {
        clock += FRAME;
        g.poll(clock);
    }
    (g.stage, g.y, g.up, g.run, g.carrots) = (Stage::Running, 58.0, 150.0, 2460.0, 4);
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays like somebody who looks ahead. How long it lasted, and its game
    fn play(seed: u32, most: f64, jumps: bool) -> (f64, Game) {
        let mut g = Game::new(seed, 0.0);
        g.jump(0.0);
        let mut clock = 0.0;
        while clock < most {
            clock += FRAME;
            let ahead = |x: f32, w: f32| x - w / 2.0 - X - BODY_SIZE.0 / 2.0;
            let near = g.things.iter().any(|&(x, t)| matches!(t, What::Stone(w, _) if (0.0..g.speed * 0.13).contains(&ahead(x, w))));
            if jumps && near && g.y == 0.0 {
                g.jump(clock);
            }
            if g.poll(clock).1 {
                break;
            }
        }
        (clock, g)
    }

    #[test]
    fn it_can_be_played_for_long() {
        for seed in 1..60 {
            // At the end it has long been as fast as it gets
            let (lasted, g) = play(seed * 7919, 90.0, true);
            assert!(lasted >= 90.0 && g.stage == Stage::Running, "seed {seed}: {lasted} {:?}", g.things);
            assert!(g.carrots > 5, "seed {seed}: {}", g.carrots);
            assert!(g.things.len() < 12);
        }
    }

    #[test]
    fn who_does_nothing_loses() {
        let (lasted, mut g) = play(5, 90.0, false);
        assert!(lasted > 1.0 && lasted < 8.0 && g.stage == Stage::Over, "{lasted}");
        // It says so only once, and rests
        assert_eq!(g.poll(lasted + 1.0), (None, false));
        assert!(!g.can_restart(lasted + 0.1) && g.can_restart(lasted + 0.6));
        let score = g.score();
        g.jump(lasted + 0.1);
        assert_eq!((g.stage, g.score()), (Stage::Over, score));
    }

    #[test]
    fn it_waits_for_the_first_jump() {
        let mut g = Game::new(5, 0.0);
        assert_eq!(g.poll(10.0), (None, false));
        g.jump(20.0);
        assert!(g.poll(20.01).0.is_some());
        assert!(g.y > 0.0 && g.run < 10.0, "{} {}", g.y, g.run);
        // Other things poll it too, and it asks for each frame only once
        assert_eq!(g.poll(20.012), (None, false));
        // One jump at a time
        let up = g.up;
        g.jump(20.02);
        g.poll(20.04);
        assert!(g.up < up);
    }
}
