//! The mixer over the whole screen, as a party of liquid metal. Each program is a ball of a lava lamp, or a column
//! that comes out of a pool that dances (chosen in the settings), and it moves with what that program is playing
//! (`pulse.rs`). The volume is how big or how high it is: the wheel or a drag changes it, a click mutes.
//! The metal is in `lava.wgsl` and `pool.wgsl`, over what both share (`rave.wgsl`).
//! A ball that plays is one of the five solids of Plato, by the part of the sound that stands out, from low to high as
//! he gave them to the elements: cube (earth), icosahedron (water), octahedron (air), tetrahedron (fire), dodecahedron.
use crate::hub::Hub;
use crate::lang::{Tr, tr};
use crate::look::*;
use crate::metal::Flow;
use crate::mixer::{ALL, Line, Mixer};
use crate::pulse::{Heard, Pulse};
use crate::{charts, dock, panel, settings};
use rune::{AppHandle, Color, Cx, DisplayTarget, Drag, El, ElementShader, Key, KeyEvent, Live, OverlayPlacement, Phase, ShaderSpec, Tx, Waker, WheelEvent, col, el, icon, row};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub const STYLES: [Tr; 2] = [Tr("Lâmpada de lava", "Lava lamp"), Tr("Poça que dança", "Dancing pool")];
/// As they are in `metal.json`
pub const STYLE_NAMES: [&str; 2] = ["lava", "pool"];
const LAVA: usize = 0;

pub const SIZE: (f32, f32) = (1280.0, 720.0);
/// Programs at a time. With more of them, the ones that played last
const BALLS: usize = 8;
const DROPS: usize = 4;
/// How fast the drops fall
const PULL: f32 = 900.0;
const FRAME: f64 = 1.0 / 60.0;
/// Seconds from one solid to another
const TURNS: f32 = 0.5;
/// The icon in the middle of each one, and the name under it
const ICON: f32 = 40.0;
const NAME: f32 = 170.0;
/// Of a program that is muted
const GRAY: u32 = 0x59616b;
/// The most of the screen, in points, that the pool under the lava takes
const DEEP: f32 = 150.0;

struct Ball {
    line: Line,
    /// Not in the mixer anymore: it melts
    leaves: bool,
    /// Where it is and how big, or half of how wide it is in the pool
    at: [f32; 2],
    size: f32,
    /// 0 to 1, since it came
    grown: f32,
    loud: f32,
    /// How loud it has been for the last second
    warm: f32,
    /// How far the bass has it out of round, and how fast that changes. It swings, as jelly does
    bend: [f32; 2],
    color: [f32; 3],
}

#[derive(Clone, Copy, Default)]
struct Drop {
    at: [f32; 2],
    speed: [f32; 2],
    size: f32,
}

/// What the mouse holds
#[derive(Clone)]
struct Held {
    ball: Option<usize>,
    volume: f32,
    moved: bool,
}

/// What the shader reads. It is told of each frame without drawing the rest again
struct Wires {
    balls: [Live<[f32; 4]>; BALLS],
    colors: [Live<[f32; 4]>; 2],
    all: [Live<[f32; 4]>; 6],
    names: [Live<[f32; 2]>; BALLS],
}

pub struct Lava {
    hub: Arc<Hub>,
    pub mixer: Arc<Mixer>,
    pub pulse: Arc<Pulse>,
    flow: Flow,
    me: Option<AppHandle<Lava>>,
    /// Each one keeps its place and its color while it is here
    balls: [Option<Ball>; BALLS],
    main: Option<Line>,
    /// Programs without a ball
    others: usize,
    /// When each program was heard
    heard: HashMap<String, f64>,
    drops: [Drop; DROPS],
    picked: Option<usize>,
    held: Option<Held>,
    wires: Wires,
    /// How far the liquid has flowed, and how alive the music has been
    flowed: f32,
    energy: f32,
    beat: f32,
    beats: u32,
    /// The solid that they were, the one that they are, and how far between both
    solid: (usize, usize, f32),
    /// The volume of the computer, on its way
    deep: f32,
    clock: f64,
    /// Of the window. Only who draws knows it, and whether Windows is told to show no animations
    size: Cell<(f32, f32)>,
    still: Cell<bool>,
    /// For a picture: it stays as it is
    posed: bool,
    closed: Instant,
    seen: u64,
    /// Since it opened
    frames: u32,
    entrance: Option<Entrance>,
}

static OPEN: OnceLock<AppHandle<Lava>> = OnceLock::new();

/// From the keyboard (`mixer` in `keys.txt`) and from the spotlight
pub fn summon() {
    if let Some(me) = OPEN.get() {
        me.update(toggle);
    }
}

pub fn new(hub: Arc<Hub>, flow: Flow, me: Option<AppHandle<Lava>>) -> Lava {
    if let Some(me) = &me {
        let _ = OPEN.set(me.clone());
    }
    let four = || Live::new([0.0; 4]);
    let wires = Wires { balls: std::array::from_fn(|_| four()), colors: [four(), four()], all: std::array::from_fn(|_| four()), names: std::array::from_fn(|_| Live::new([0.0; 2])) };
    Lava {
        hub, mixer: Default::default(), pulse: Default::default(), flow, me, balls: Default::default(), main: None, others: 0, heard: HashMap::new(), drops: Default::default(), picked: None, held: None, wires,
        flowed: 0.0, energy: 0.0, beat: 0.0, beats: 0, solid: (0, 0, 1.0), deep: 0.0, clock: 0.0, size: Cell::new(SIZE), still: Cell::new(false), posed: false, closed: Instant::now() - Duration::from_secs(1), seen: 0, frames: 0, entrance: None,
    }
}

pub fn setup(s: &mut Lava, waker: Waker) {
    s.mixer.listen(waker.clone());
    s.hub.listen(waker);
}

pub fn toggle(s: &mut Lava, tx: &mut Tx) {
    let Some(me) = s.me.clone() else { return };
    if me.is_visible() || s.closed.elapsed() < Duration::from_millis(200) {
        return tx.close_window();
    }
    s.mixer.open();
    // What stays still does not need to hear
    if settings::now().flow {
        s.pulse.open();
    }
    // They come up from the bottom
    (s.balls, s.drops) = Default::default();
    (s.picked, s.held, s.energy, s.beat, s.deep) = (None, None, 0.0, 0.0, 0.0);
    s.flow.stir();
    s.entrance = Some(Entrance::new());
    me.place(DisplayTarget::UnderPointer, OverlayPlacement::FullScreen);
    me.open();
}

pub fn on_focus(s: &mut Lava, focused: bool, tx: &mut Tx) {
    if !focused {
        s.closed = Instant::now();
        s.mixer.close();
        s.pulse.close();
        s.held = None;
        tx.close_window();
    }
}

fn near(now: f32, to: f32, time: f32, takes: f32) -> f32 {
    now + (to - now) * (1.0 - (-time / takes).exp())
}

/// The bass pulls a ball and each beat hits it. `much`: how loud its program is, as only who plays moves
fn swing([at, speed]: [f32; 2], bass: f32, hit: bool, much: f32, time: f32) -> [f32; 2] {
    // Three times in a second, and still after some of them
    const FAST: f32 = 19.0;
    let to = 0.75 * bass * much;
    if time > 0.5 {
        return [to, 0.0];
    }
    let (mut at, mut speed) = (at, speed + if hit { 13.0 * much } else { 0.0 });
    let steps = (time * 120.0).ceil().max(1.0);
    let time = time / steps;
    for _ in 0..steps as usize {
        speed += ((to - at) * FAST * FAST - speed * 0.5 * FAST) * time;
        at = (at + speed * time).clamp(-1.2, 1.5);
    }
    [at, speed]
}

fn parts(color: u32) -> [f32; 3] {
    [16, 8, 0].map(|n| (color >> n & 255) as f32)
}

impl Lava {
    fn is_lava(&self) -> bool {
        settings::now().mixer == LAVA
    }

    fn flows(&self) -> bool {
        settings::now().flow && !self.still.get()
    }

    fn staying(&self) -> impl Iterator<Item = (usize, &Ball)> {
        self.balls.iter().enumerate().filter_map(|(i, b)| Some((i, b.as_ref().filter(|b| !b.leaves)?)))
    }

    /// Who has a ball. Whether any of them, or what they say, is another one
    fn follow(&mut self, lines: Vec<Line>) -> bool {
        let (main, mut lines): (Vec<Line>, Vec<Line>) = lines.into_iter().partition(|l| l.key == ALL);
        let main = main.into_iter().next();
        let mut news = std::mem::replace(&mut self.main, main.clone()) != main;
        // In steps of some seconds, or the ones that play together would take the place of each other all the time
        let when = |s: &Self, key: &str| s.heard.get(key).map_or(-1, |t| (t / 5.0) as i64) + s.staying().any(|b| b.1.line.key == key) as i64;
        if lines.len() > BALLS {
            lines.sort_by_key(|l| std::cmp::Reverse(when(self, &l.key)));
        }
        news |= std::mem::replace(&mut self.others, lines.len().saturating_sub(BALLS)) != lines.len().saturating_sub(BALLS);
        lines.truncate(BALLS);
        for b in self.balls.iter_mut().flatten() {
            let new = lines.iter().position(|l| l.key == b.line.key).map(|i| lines.remove(i));
            news |= b.leaves != new.is_none();
            b.leaves = new.is_none();
            if let Some(new) = new && b.line != new {
                (b.line, news) = (new, true);
            }
        }
        for line in lines {
            // Without a free place it waits for the one that is leaving
            let Some(i) = self.balls.iter().position(|b| b.is_none()) else { break };
            let color = parts(charts::DARK[i]);
            self.balls[i] = Some(Ball { line, leaves: false, at: [0.0, self.size.get().1 + 60.0], size: 0.0, grown: 0.0, loud: 0.0, warm: 0.0, bend: [0.0; 2], color });
            let x = self.home(i).0;
            self.balls[i].as_mut().unwrap().at[0] = x;
            news = true;
        }
        if self.picked.is_some_and(|p| self.balls[p].as_ref().is_none_or(|b| b.leaves)) {
            self.picked = None;
        }
        news
    }

    /// Where it is from left to right, how much room it has, and which one it is
    fn home(&self, i: usize) -> (f32, f32, usize) {
        let (n, at) = (self.staying().count().max(1), self.staying().filter(|b| b.0 < i).count());
        let wide = self.size.get().0;
        let room = (wide * 0.92 / n as f32).min(320.0);
        (wide / 2.0 + (at as f32 - (n as f32 - 1.0) / 2.0) * room, room, at)
    }

    /// The part of the screen that a column can go up
    fn climb(&self) -> f32 {
        self.size.get().1 * 0.5
    }

    fn pool(&self) -> f32 {
        if self.is_lava() { 34.0 + (DEEP - 34.0) * self.deep } else { self.size.get().1 * 0.12 + 60.0 + 40.0 * self.deep }
    }

    fn step(&mut self, heard: &Heard, time: f32, clock: f64) {
        let (lava, (wide, tall)) = (self.is_lava(), self.size.get());
        let main = self.main.as_ref().map_or(0.0, |m| if m.muted { 0.0 } else { m.volume });
        self.deep = near(self.deep, main, time, 0.12);
        let alive = heard.bands.iter().sum::<f32>() / 3.0;
        // Slow: the light behind never flashes
        self.energy = near(self.energy, alive.min(1.0), time, 1.4);
        self.flowed += time * (0.45 + 1.5 * self.energy + 0.8 * heard.bands[0]);
        self.beat *= (-time / 0.2).exp();
        self.solid.2 = (self.solid.2 + time / TURNS).min(1.0);
        if self.solid.2 == 1.0 && heard.tone != self.solid.1 {
            self.solid = (self.solid.1, heard.tone, 0.0);
        }
        let hit = heard.beats != self.beats;
        self.beats = heard.beats;
        if hit {
            self.beat = 1.0;
        }
        let homes: Vec<_> = (0..BALLS).map(|i| self.home(i)).collect();
        let n = self.staying().count();
        let (climb, pool, beat, flowed) = (self.climb(), self.pool(), self.beat, self.flowed);
        for (i, place) in self.balls.iter_mut().enumerate() {
            let Some(b) = place else { continue };
            let quiet = b.line.muted || main == 0.0;
            let level = if quiet { 0.0 } else { heard.levels.get(&b.line.key).copied().unwrap_or(0.0) * (0.4 + 0.6 * b.line.volume) };
            if level > 0.02 {
                self.heard.insert(b.line.key.clone(), clock);
            }
            b.loud = near(b.loud, level, time, if level > b.loud { 0.03 } else { 0.18 });
            b.warm = near(b.warm, level, time, 0.9);
            b.bend = swing(b.bend, heard.bands[0], hit, (b.loud * 2.0).min(1.0), time);
            b.grown = near(b.grown, if b.leaves { 0.0 } else { 1.0 }, time, if b.leaves { 0.12 } else { 0.3 });
            let color = parts(if b.line.muted { GRAY } else { charts::DARK[i] });
            b.color = std::array::from_fn(|c| near(b.color[c], color[c], time, 0.15));
            let volume = if b.line.muted { 0.0 } else { b.line.volume };
            let (x, room, at) = homes[i];
            let phase = i as f32 * 2.4;
            let (x, y, size) = if lava {
                let most = (room * 0.42).min(tall * 0.17).min(132.0);
                let size = most * (0.45 + 0.55 * volume.sqrt()) * (1.0 + 0.24 * b.loud + 0.08 * beat * b.loud);
                let (low, high) = (tall - DEEP - 40.0 - 1.2 * most, 40.0 + 1.35 * most);
                // Many of them have more room in two rows
                let row = if n > 4 { (at % 2) as f32 * 0.22 } else { 0.0 };
                let y = low + (high - low) * (0.08 + row + 0.7 * b.warm).min(1.0);
                (x + 14.0 * (flowed * 0.5 + phase).sin(), y + 12.0 * (flowed * 0.7 + phase * 1.7).sin(), size)
            } else {
                let size = (room * 0.27).clamp(24.0, 62.0);
                (x, tall - pool - 1.5 * size - climb * volume - 34.0 * b.loud - 10.0 * beat * b.loud, size)
            };
            // Under the mouse it follows the hand
            let takes = if self.held.as_ref().is_some_and(|h| h.moved && h.ball == Some(i)) || !lava && b.grown > 0.95 { 0.05 } else { 0.4 };
            b.at = [near(b.at[0], if b.leaves { b.at[0] } else { x }, time, 0.35), near(b.at[1], if b.leaves { tall + 60.0 } else { y }, time, takes)];
            b.size = near(b.size, size * b.grown, time, 0.05);
        }
        for b in &mut self.balls {
            if b.as_ref().is_some_and(|b| b.leaves && b.grown < 0.03) {
                *b = None;
            }
        }
        // The beat throws a drop out of the loudest columns
        if hit && !lava {
            let mut loud: Vec<_> = self.staying().filter(|b| b.1.loud > 0.15).map(|(i, b)| (b.loud, i, b.at, b.size)).collect();
            loud.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (much, i, at, size) in loud.into_iter().take(2) {
                let Some(d) = self.drops.iter_mut().find(|d| d.size == 0.0) else { break };
                let side = ((heard.beats as f32 + i as f32) * 2.4).sin();
                // Never over the edge of the screen
                let high = (50.0 + 110.0 * much).min(at[1] - 30.0).max(10.0);
                *d = Drop { at: [at[0], at[1] + size * 0.5], speed: [side * 110.0, -(2.0 * PULL * (high + size * 0.5)).sqrt()], size: 9.0 + 9.0 * much };
            }
        }
        for d in self.drops.iter_mut().filter(|d| d.size > 0.0) {
            d.speed[1] += PULL * time;
            d.at = std::array::from_fn(|n| d.at[n] + d.speed[n] * time);
            if d.at[1] > tall - pool + 30.0 || !(0.0..wide).contains(&d.at[0]) {
                *d = Drop::default();
            }
        }
        self.tell(heard, true);
    }

    /// Where all of it ends, without moving
    fn land(&mut self) {
        let heard = Heard::default();
        for b in self.balls.iter_mut().flatten() {
            b.grown = if b.leaves { 0.0 } else { 1.0 };
        }
        // As if it took a long time
        (self.flowed, self.energy) = (0.0, 0.0);
        self.step(&heard, 1e3, self.clock);
        self.flowed = 4.0;
        self.drops = Default::default();
        self.tell(&heard, false);
    }

    fn tell(&self, heard: &Heard, moves: bool) {
        for (i, b) in self.balls.iter().enumerate() {
            let Some(b) = b else {
                self.wires.balls[i].set([0.0; 4]);
                continue;
            };
            let hot = if self.is_lava() { if b.line.muted { 0.0 } else { (0.14 + 0.5 * b.warm + 0.5 * b.loud).min(1.0) } } else { b.loud };
            self.wires.balls[i].set([b.at[0], b.at[1], b.size, hot]);
            let middle = if self.is_lava() { b.at[1] } else { b.at[1] + b.size };
            self.wires.names[i].set([b.at[0] - NAME / 2.0, middle - ICON / 2.0]);
        }
        let pack = |c: [f32; 3]| (((c[0].round() as u32) << 16) + ((c[1].round() as u32) << 8) + c[2].round() as u32) as f32;
        let colors: [f32; BALLS] = std::array::from_fn(|i| self.balls[i].as_ref().map_or(0.0, |b| pack(b.color)));
        for (n, wire) in self.wires.colors.iter().enumerate() {
            wire.set(std::array::from_fn(|i| colors[n * 4 + i]));
        }
        let (now, d) = (settings::now(), &self.drops);
        // The lava has no drops: there it is how each ball bends
        let bends: [f32; BALLS] = std::array::from_fn(|i| self.balls[i].as_ref().map_or(0.0, |b| b.bend[0]));
        let [low, high] = if self.is_lava() { [0, 4].map(|n| std::array::from_fn(|i| bends[n + i])) } else { [[d[0].at[0], d[0].at[1], d[1].at[0], d[1].at[1]], [d[2].at[0], d[2].at[1], d[3].at[0], d[3].at[1]]] };
        let main = if self.main.as_ref().is_some_and(|m| m.muted) { GRAY } else { now.accent };
        let [bass, voice, treble] = heard.bands;
        for (wire, v) in self.wires.all.iter().zip([
            [self.flowed, bass, voice, treble],
            [self.beat, self.energy, self.picked.map_or(-1.0, |p| p as f32), now.rave as f32 / 100.0],
            [self.pool(), moves as u32 as f32, main as f32, self.balls.iter().flatten().count() as f32],
            low,
            high,
            if self.is_lava() { [self.solid.0 as f32, self.solid.1 as f32, self.solid.2, 0.0] } else { d.map(|d| d.size) },
        ]) {
            wire.set(v);
        }
    }

    /// What is under the mouse
    fn under(&self, x: f32, y: f32) -> Option<usize> {
        let lava = self.is_lava();
        let far = |b: &Ball| if lava { (x - b.at[0]).hypot(y - b.at[1]) / b.size.max(1.0) } else if y > b.at[1] - 12.0 { (x - b.at[0]).abs() / b.size.max(1.0) } else { f32::MAX };
        self.staying().map(|(i, b)| (far(b), i)).filter(|f| f.0 < 1.25).min_by(|a, b| a.0.total_cmp(&b.0)).map(|f| f.1)
    }

    fn line(&self, i: Option<usize>) -> Option<&Line> {
        match i {
            Some(i) => self.balls[i].as_ref().map(|b| &b.line),
            None => self.main.as_ref(),
        }
    }

    /// Of a ball, or of the computer
    fn set_volume(&mut self, i: Option<usize>, volume: f32) {
        let Some(l) = self.line(i).cloned() else { return };
        // Who raises it wants to hear it
        if l.muted && volume > l.volume {
            self.mixer.toggle_mute(&l.key);
        }
        self.mixer.set_volume(&l.key, volume);
        self.refresh();
    }

    fn mute(&mut self, i: Option<usize>) {
        if let Some(key) = self.line(i).map(|l| l.key.clone()) {
            self.mixer.toggle_mute(&key);
            self.refresh();
        }
    }

    /// Right after a change, before Windows tells it
    fn refresh(&mut self) -> bool {
        self.follow(self.mixer.lines())
    }
}

pub fn on_key(s: &mut Lava, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let up = match &ev.key {
        Key::Escape => {
            tx.close_window();
            return true;
        }
        Key::Left | Key::Right | Key::Tab => {
            // The computer is one of them, before the first
            let all: Vec<Option<usize>> = std::iter::once(None).chain(s.staying().map(|b| Some(b.0))).collect();
            let at = all.iter().position(|p| *p == s.picked).unwrap_or(0);
            s.picked = all[(at + if ev.key == Key::Left { all.len() - 1 } else { 1 }) % all.len()];
            return true;
        }
        Key::Enter => {
            s.mute(s.picked);
            return true;
        }
        Key::Text(t) if t == " " => {
            s.mute(s.picked);
            return true;
        }
        Key::Up => 0.05,
        Key::Down => -0.05,
        _ => return false,
    };
    if let Some(l) = s.line(s.picked) {
        s.set_volume(s.picked, l.volume + up);
    }
    true
}

pub fn poll(s: &mut Lava, clock: f64, tx: &mut Tx) -> bool {
    // Without a screen it is as if it was always open
    if !s.me.as_ref().map_or(cfg!(test), |m| m.is_visible()) {
        return false;
    }
    let time = (clock - s.clock).clamp(0.0, 0.05) as f32;
    s.clock = clock;
    let version = s.hub.icons_ready() + settings::version();
    let mut news = std::mem::replace(&mut s.seen, version) != version;
    if s.posed {
        return news;
    }
    news |= s.refresh();
    if s.flows() {
        let heard = s.pulse.now();
        s.step(&heard, time, clock);
        s.frames += 1;
        tx.wake_at(clock + FRAME);
    } else {
        s.land();
    }
    news
}

fn on_drag(s: &mut Lava, d: &mut Drag, tx: &mut Tx) {
    match d.phase {
        Phase::Down => {
            let ball = s.under(d.x, d.y);
            s.picked = ball.or(s.picked);
            s.held = Some(Held { ball, volume: s.line(ball).map_or(0.0, |l| l.volume), moved: false });
        }
        Phase::Move => {
            let Some(mut h) = s.held.clone() else { return };
            h.moved |= d.dx.hypot(d.dy) > 5.0;
            s.held = Some(h.clone());
            if h.moved && h.ball.is_some() {
                // The top of a column stays under the mouse
                let far = if s.is_lava() { 240.0 } else { s.climb() };
                s.set_volume(h.ball, h.volume - d.dy / far);
            }
        }
        Phase::Up => {
            let Some(h) = s.held.take().filter(|h| !h.moved && !d.cancelled()) else { return };
            match h.ball {
                Some(_) => s.mute(h.ball),
                None => tx.close_window(),
            }
        }
    }
}

fn on_wheel(s: &mut Lava, e: WheelEvent, _: &mut Tx) -> bool {
    let ball = s.under(e.x, e.y);
    s.picked = ball;
    if let Some(l) = s.line(ball).filter(|_| e.dy != 0.0) {
        s.set_volume(ball, l.volume + if e.dy > 0.0 { 0.04 } else { -0.04 });
    }
    true
}

fn shader(s: &Lava) -> ElementShader {
    static SPECS: OnceLock<[ShaderSpec; 2]> = OnceLock::new();
    let specs = SPECS.get_or_init(|| [
        ShaderSpec::new(concat!(include_str!("studio.wgsl"), include_str!("rave.wgsl"), include_str!("lava.wgsl"))),
        ShaderSpec::new(concat!(include_str!("studio.wgsl"), include_str!("rave.wgsl"), include_str!("pool.wgsl"))),
    ]);
    let w = &s.wires;
    let out = ElementShader::new(&specs[settings::now().mixer]).hide_while_compiling();
    w.balls.iter().chain(&w.colors).chain(&w.all).fold(out, |out, wire| out.live_vec4(wire))
}

fn percent(l: &Line) -> String {
    if l.muted { tr("mudo", "muted").into() } else { format!("{:.0}%", l.volume * 100.0) }
}

/// The icon goes in the middle of the ball, and moves with it
fn label(s: &Lava, i: usize, b: &Ball) -> El {
    let l = &b.line;
    let sign = if l.icon.is_empty() { t("♪", LARGE, accent()) } else { dock::picture(&s.hub, &l.icon, &l.name, 24.0) };
    let round = el().size(ICON, ICON).radius(ICON / 2.0).center().fill(bg().alpha(0.72)).child(sign.opacity(if l.muted { 0.4 } else { 1.0 }));
    let on = s.picked == Some(i);
    let name = row().max_w(NAME).h(22.0).px(10.0).gap(7.0).center_y().radius(11.0).fill(bg().alpha(if on { 0.92 } else { 0.72 }))
        .child(t(l.name.clone(), SMALL, if on { ink() } else { muted() }).min_w(0.0).truncate()).child(t(percent(l), SMALL, if l.muted { accent() } else { ink() }));
    let out = at_once(col().key(format!("ball-{i}"))).label(format!("{}: {}", l.name, percent(l))).w(NAME).items_center().gap(6.0).child(round).child(name);
    // A picture is only the first frame, and the live values come after it
    if s.posed && rune::is_headless() {
        let [x, y] = s.wires.names[i].get();
        return out.absolute(x, y);
    }
    out.absolute(0.0, 0.0).live_offset(&s.wires.names[i])
}

/// The computer, and how to use all this
fn main_card(s: &Lava, wide: f32) -> El {
    let out = at_once(col().key("main")).w(460.0_f32.min(wide - 24.0)).px(16.0).py(10.0).gap(4.0).fill(bg().alpha(0.9)).radius(radius()).border(1.0, if s.picked.is_none() { ink().alpha(0.35) } else { line() }).on_press(|_: &mut Lava| {});
    let Some(l) = &s.main else { return out.child(t(tr("procurando o som...", "looking for the sound..."), BODY, faint())) };
    let quiet = l.muted || l.volume == 0.0;
    let mute = el().key("mute-all").role("button").label(tr("Mudo", "Mute")).size(28.0, 28.0).center().radius(radius() * 0.5).hover_fill(raised()).press_scale(0.94)
        .on_press(|s: &mut Lava| s.mute(None)).child(icon(if l.muted { &MUTE } else { &SPEAKER }, 16.0).color(if l.muted { accent() } else { ink() }));
    let head = row().w_full().gap(8.0).center_y().child(mute).child(t(l.name.clone(), BODY, ink()).min_w(0.0).grow(1.0).truncate()).child(t(percent(l), SMALL, if l.muted { accent() } else { muted() }));
    let fill = el().fill(if quiet { faint() } else { accent() });
    let slide = panel::slider("all", &l.name, l.volume, quiet, fill, |s: &mut Lava, share, _| {
        s.picked = None;
        s.set_volume(None, share);
    });
    let hint = match (s.staying().count(), s.others) {
        (0, _) => tr("nenhum programa está usando o som", "no program is using the sound").to_string(),
        (_, 0) => tr("roda ou arrastar: volume  ·  clique: mudo", "wheel or drag: volume  ·  click: mute").to_string(),
        (_, n) => tr!("roda ou arrastar: volume  ·  clique: mudo  ·  mais {n} em silêncio", "wheel or drag: volume  ·  click: mute  ·  {n} more in silence"),
    };
    out.child(head).child(slide).child(row().w_full().justify_center().child(t(hint, SMALL, faint()).truncate()))
}

pub fn view(s: &Lava, cx: &mut Cx<Lava>) -> El {
    let (wide, tall) = cx.window_size();
    s.size.set((wide, tall));
    s.still.set(cx.is_reduced_motion() || rune::is_headless());
    let room = el().key("room").absolute(0.0, 0.0).size(wide, tall).hit().on_drag(on_drag).on_wheel(on_wheel)
        .children(s.staying().map(|(i, b)| label(s, i, b)).collect::<Vec<_>>());
    let foot = row().pin(Some(0.0), None, Some(0.0), Some(22.0)).justify_center().child(main_card(s, wide));
    let mut out = el().w_full().h_full();
    if let Some(e) = s.entrance.as_ref().filter(|_| !cx.is_reduced_motion()) {
        out = out.live_opacity(&e.fade);
    }
    out.fill(Color::BLACK.alpha(0.6)).child(el().absolute(0.0, 0.0).size(wide, tall).shader(shader(s))).child(room).child(foot)
}

/// In the middle of a song, for the pictures and the tests
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut Lava, size: (f32, f32), tone: usize) {
    s.mixer.pretend();
    s.size.set(size);
    s.posed = true;
    let levels = [("a", 0.85), ("b", 0.4), ("c", 0.5)].map(|(key, level)| (key.to_string(), level)).into();
    let mut heard = Heard { bands: [0.7, 0.6, 0.5], tone, beats: 1, levels };
    for n in 0..400 {
        s.refresh();
        heard.beats += (n == 372) as u32;
        s.step(&heard, FRAME as f32, n as f64 * FRAME);
    }
}

/// For `metal --mixer`: beside a Metal that is in use, without changing any volume
#[cfg(debug_assertions)]
pub fn trial(me: AppHandle<Lava>, out: String, pool: bool) {
    std::thread::spawn(move || {
        settings::change(|s| (s.mixer, s.flow) = (pool as usize, true));
        std::thread::sleep(Duration::from_millis(1500));
        me.update(toggle);
        let said = Arc::new(std::sync::Mutex::new(String::new()));
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(500));
            let said = said.clone();
            me.update(move |s, _| {
                let balls: Vec<_> = s.staying().map(|(_, b)| format!("{} {:.2} at {:.0},{:.0} size {:.0}", b.line.name, b.loud, b.at[0], b.at[1], b.size)).collect();
                *said.lock().unwrap() += &format!("{} frames, {:?}, {balls:?}\n", s.frames, s.pulse.now().bands);
            });
        }
        std::thread::sleep(Duration::from_millis(300));
        let _ = std::fs::write(out, &*said.lock().unwrap());
        crate::quit();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::film::at;
    use rune::{App, AppSpec, Env, Runtime};

    fn lava(size: (f32, f32)) -> Runtime<Lava> {
        let state = new(Default::default(), Flow::default(), None);
        let mut rt = App::new(AppSpec::<Lava> { poll: Some(poll), on_key: Some(on_key), ..AppSpec::without_init("lava", size, view) }).with_state(state).headless_runtime(size, Env::default());
        rt.update(move |s, _| pretend(s, size, 0));
        rt.frame(FRAME);
        rt
    }

    fn ball<'a>(s: &'a Lava, key: &str) -> (usize, &'a Ball) {
        s.staying().find(|b| b.1.line.key == key).unwrap()
    }

    fn many(n: usize) -> Vec<Line> {
        let main = Line { name: "all".into(), volume: 0.5, ..Default::default() };
        std::iter::once(main).chain((0..n).map(|i| Line { key: format!("p{i:02}"), name: format!("Program {i}"), volume: 1.0, ..Default::default() })).collect()
    }

    fn loud(keys: &[&str]) -> Heard {
        Heard { bands: [0.5; 3], tone: 0, beats: 0, levels: keys.iter().map(|k| (k.to_string(), 1.0)).collect() }
    }

    #[test]
    fn the_bass_bends_who_plays() {
        let play = |much: f32, seconds: f32| {
            let mut b = [0.0; 2];
            (0..(seconds * 60.0) as u32).map(|n| { b = swing(b, if n < 12 { 0.9 } else { 0.0 }, n == 0, much, 1.0 / 60.0); b[0] }).collect::<Vec<f32>>()
        };
        let all = play(1.0, 3.0);
        // Far, back past round, and still in the end
        assert!(all.iter().any(|b| *b > 0.8) && all.iter().any(|b| *b < -0.1), "{all:?}");
        assert!(all.last().unwrap().abs() < 0.01);
        assert!(play(0.0, 1.0).iter().all(|b| *b == 0.0));
        // A slow frame does not throw it away
        assert!(swing([0.5, 5.0], 1.0, true, 1.0, 0.3)[0].abs() <= 1.5);
    }

    #[test]
    fn who_plays_goes_up_and_grows() {
        let mut rt = lava(SIZE);
        let s = &mut rt.state;
        let before = (ball(s, "c").1.at[1], ball(s, "c").1.size);
        assert!(ball(s, "a").1.at[1] < before.0, "the loudest is above");
        for _ in 0..240 {
            s.step(&loud(&["c"]), FRAME as f32, 0.0);
        }
        let c = ball(s, "c").1;
        assert!(c.at[1] < before.0 && c.size > before.1 && c.loud > 0.9);
        // Without a sound all of them come down
        for _ in 0..600 {
            s.step(&Heard::default(), FRAME as f32, 0.0);
        }
        assert!(s.staying().all(|b| b.1.loud < 0.01 && b.1.at[1] > SIZE.1 * 0.4));
    }

    #[test]
    fn the_names_go_with_the_balls() {
        for style in 0..STYLES.len() {
            settings::change(|s| s.mixer = style);
            let rt = lava(SIZE);
            for (i, b) in rt.state.staying() {
                let r = at(&rt, &format!("ball-{i}")).unwrap();
                assert!((r[0] + r[2] / 2.0 - b.at[0]).abs() < 1.0 && r[1] > b.at[1] - b.size && r[1] < b.at[1] + b.size, "{r:?} {:?}", b.at);
            }
        }
    }

    #[test]
    fn what_is_muted_does_not_move() {
        let mut rt = lava(SIZE);
        let s = &mut rt.state;
        for _ in 0..240 {
            s.step(&loud(&["b"]), FRAME as f32, 0.0);
        }
        let b = ball(s, "b").1;
        assert!(b.line.muted && b.loud < 0.01 && b.color.iter().zip(parts(GRAY)).all(|(a, b)| (a - b).abs() < 1.0));
    }

    #[test]
    fn they_keep_their_places_and_the_loud_ones_come_first() {
        let mut s = new(Default::default(), Flow::default(), None);
        assert!(s.follow(many(11)));
        assert_eq!((s.staying().count(), s.others), (BALLS, 3));
        assert!(!s.follow(many(11)), "nothing is new");
        assert!(s.staying().all(|b| b.1.line.key != "p10"));
        let places = |s: &Lava| s.staying().map(|b| b.1.line.key.clone()).collect::<Vec<_>>();
        let old = places(&s);
        // One that was not there plays: it takes the place of one, when that one is gone
        s.heard.insert("p10".into(), 20.0);
        s.follow(many(11));
        for n in 0..120 {
            s.step(&Heard::default(), FRAME as f32, 20.0 + n as f64 * FRAME);
            s.follow(many(11));
        }
        let new = places(&s);
        assert!(new.contains(&"p10".into()));
        assert_eq!((new.len(), old.iter().zip(&new).filter(|(a, b)| a == b).count()), (BALLS, BALLS - 1));
    }

    #[test]
    fn they_never_leave_the_screen() {
        for style in 0..STYLES.len() {
            settings::change(|s| s.mixer = style);
            for size in [SIZE, (1920.0, 1080.0), (3440.0, 1440.0), (1024.0, 600.0)] {
                for n in [1, 3, BALLS] {
                    let mut s = new(Default::default(), Flow::default(), None);
                    s.size.set(size);
                    s.follow(many(n));
                    let keys: Vec<String> = (0..n).map(|i| format!("p{i:02}")).collect();
                    let mut heard = loud(&keys.iter().map(String::as_str).collect::<Vec<_>>());
                    for i in 0..900 {
                        heard.beats = i / 30;
                        s.step(&heard, FRAME as f32, 0.0);
                    }
                    for (_, b) in s.staying() {
                        let top = if style == LAVA { b.at[1] - b.size } else { b.at[1] };
                        assert!(top > 0.0 && b.at[0] - b.size > 0.0 && b.at[0] + b.size < size.0, "{size:?} {n}: {:?} {}", b.at, b.size);
                    }
                    assert!(s.drops.iter().all(|d| d.size == 0.0 || d.at[1] > 0.0));
                }
            }
        }
    }

    fn press(rt: &mut Runtime<Lava>, (x, y): (f32, f32), up: f32) {
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.frame(FRAME);
        if up != 0.0 {
            for n in 1..=4 {
                rt.pointer_move(x, y - up * n as f32 / 4.0);
                rt.frame(FRAME);
            }
        }
        rt.pointer_up(x, y - up);
        rt.frame(FRAME);
    }

    #[test]
    fn the_mouse_changes_the_volume_and_mutes() {
        for style in 0..STYLES.len() {
            settings::change(|s| s.mixer = style);
            let mut rt = lava(SIZE);
            let place = |rt: &Runtime<Lava>, key: &str| {
                let b = ball(&rt.state, key).1;
                (b.at[0], if style == LAVA { b.at[1] } else { b.at[1] + b.size })
            };
            let of = |rt: &Runtime<Lava>, key: &str| rt.state.mixer.lines().into_iter().find(|l| l.key == key).unwrap();
            let p = place(&rt, "a");
            press(&mut rt, p, 0.0);
            assert!(of(&rt, "a").muted && rt.state.picked == Some(ball(&rt.state, "a").0));
            press(&mut rt, p, 0.0);
            assert!(!of(&rt, "a").muted);
            press(&mut rt, p, -60.0);
            let a = of(&rt, "a");
            assert!(a.volume < 0.65 && a.volume > 0.5 && !a.muted, "{}", a.volume);
            // Who raises a muted one hears it
            let p = place(&rt, "b");
            press(&mut rt, p, 40.0);
            let b = of(&rt, "b");
            assert!(!b.muted && b.volume > 0.6, "{}", b.volume);
        }
    }

    #[test]
    fn the_keys_change_it_too() {
        let mut rt = lava(SIZE);
        let mut key = |key| on_key(&mut rt.state, &KeyEvent { key, mods: Default::default() }, &mut Tx::default());
        // The computer first
        assert!(key(Key::Up));
        assert!(key(Key::Right) && key(Key::Down) && key(Key::Enter));
        assert!(!key(Key::Home));
        let lines = rt.state.mixer.lines();
        assert!((lines[0].volume - 0.45).abs() < 1e-4 && (lines[1].volume - 0.75).abs() < 1e-4 && lines[1].muted);
        on_key(&mut rt.state, &KeyEvent { key: Key::Left, mods: Default::default() }, &mut Tx::default());
        assert_eq!(rt.state.picked, None);
    }

    #[test]
    fn without_movement_it_is_still_a_mixer() {
        settings::change(|s| s.flow = false);
        let mut rt = lava(SIZE);
        rt.state.posed = false;
        rt.frame(FRAME);
        rt.update(|_, tx| tx.request_poll());
        rt.frame(FRAME);
        let first = ball(&rt.state, "a").1.at;
        assert!(first[1] > 0.0 && first[1] < SIZE.1 && ball(&rt.state, "a").1.size > 30.0);
        rt.state.land();
        assert_eq!(ball(&rt.state, "a").1.at, first);
        let main = at(&rt, "main").unwrap();
        assert!(main[1] + main[3] <= SIZE.1 && at(&rt, "slider-all").is_some());
    }
}
