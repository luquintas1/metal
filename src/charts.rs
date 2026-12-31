//! What each program uses, as pieces of liquid metal over the whole screen: the processor at the left, the
//! memory at the right, and between them the list that ends them (`tasks.rs`). The metal is in `charts.wgsl`
//! and `level.wgsl`. It flows for as long as it is open, and then nothing of it is left.
use crate::hub::{Hub, Snap};
use crate::lang::tr;
use crate::look::*;
use crate::metal::{Flow, rippled};
use crate::procs::{Guard, Program};
use crate::tasks::{self, By, bytes, percent};
use crate::{colors, dock, settings, sys, themes};
use rune::{AppHandle, Color, Cx, DisplayTarget, El, ElementShader, Key, KeyEvent, Live, OverlayPlacement, ShaderSpec, Tx, Waker, col, el, row};
use std::cell::Cell;
use std::f32::consts::TAU;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// The room that it all takes. The window is the whole screen
pub const SIZE: (f32, f32) = (1180.0, 610.0);
const SIDE: f32 = 292.0;
const MIDDLE: f32 = 540.0;
/// Of each program in the row under the list
const DROPS: usize = 7;
/// Programs with a piece of their own in each ring. The others are one, so that there is a color for all
const PIECES: usize = 4;
const INNER: f32 = 0.5;
const OUTER: f32 = 0.88;
/// Pieces smaller than this have no room for an icon
const ROOM: f32 = 0.07;
/// Seconds
const GLIDE: f64 = 0.5;
const FRAME: f64 = 1.0 / 60.0;
/// Seconds in the shader, one more than what is seen
const SECONDS: usize = 48;

/// In an order where the ones side by side are told apart, also by who does not see all the colors
pub const DARK: [u32; 2 * PIECES] = [0x338ced, 0xe76624, 0x00a888, 0xd28e05, 0xe24d8b, 0x0aac23, 0x9887ef, 0xeb6263];
const LIGHT: [u32; 2 * PIECES] = [0x257de0, 0xf47230, 0x00b894, 0xf2a600, 0xee7fac, 0x008a17, 0x6a4ce2, 0xec4647];

pub fn tint(i: Option<usize>) -> Color {
    let light = colors::to_hsl(themes::now().bg)[2] > 0.5;
    Color::srgb(i.map_or(0x7c8794, |i| if light { LIGHT } else { DARK }[i % (2 * PIECES)]))
}

struct Piece {
    /// Of the program. Empty: all the others
    key: String,
    name: String,
    icon: String,
    value: String,
    share: f32,
}

/// A ring, that glides to what it has to show
struct Ring {
    by: By,
    pieces: Vec<Piece>,
    from: [f32; 8],
    to: [f32; 8],
    now: [f32; 8],
    ends: [Live<[f32; 4]>; 2],
    full: (f32, f32),
    lit: Live<f32>,
    /// How far the icons still are from where they go
    places: [Live<[f32; 2]>; PIECES + 1],
    began: Option<f64>,
}

impl Ring {
    fn new(by: By) -> Self {
        Ring {
            by, pieces: vec![], from: [0.0; 8], to: [0.0; 8], now: [0.0; 8], ends: std::array::from_fn(|_| Live::new([0.0; 4])), full: (0.0, 0.0), lit: Live::new(0.0),
            places: std::array::from_fn(|_| Live::new([0.0; 2])), began: None,
        }
    }

    fn of(&self, p: &Program) -> f32 {
        if self.by == By::Cpu { p.cpu } else { p.memory as f32 }
    }

    /// Who is on it keeps its place for as long as it is one of the biggest: they only grow and shrink
    fn follow(&mut self, all: &[Program], full: f32, clock: f64) {
        let mut most: Vec<&Program> = all.iter().filter(|p| self.of(p) > 0.0).collect();
        most.sort_by(|a, b| self.of(b).total_cmp(&self.of(a)).then_with(|| a.key.cmp(&b.key)));
        let sum: f32 = most.iter().map(|p| self.of(p)).sum();
        most.truncate(PIECES);
        let mut new: Vec<Option<&Program>> = vec![None; most.len()];
        for (i, old) in self.pieces.iter().enumerate().take(new.len()) {
            new[i] = most.iter().position(|p| p.key == old.key).map(|at| most.remove(at));
        }
        let mut left = most.into_iter();
        for n in new.iter_mut().filter(|n| n.is_none()) {
            *n = left.next();
        }
        let write = |v: f32| if self.by == By::Cpu { percent(v) } else { bytes(v as u64) };
        let mut rest = sum;
        let mut pieces: Vec<Piece> = new.into_iter().flatten().map(|p| {
            let v = self.of(p);
            rest -= v;
            Piece { key: p.key.clone(), name: p.name.clone(), icon: p.icon.clone(), value: write(v), share: v / sum }
        }).collect();
        if sum > 0.0 && rest / sum > 0.002 {
            pieces.push(Piece { key: String::new(), name: tr("Outros", "Others").into(), icon: String::new(), value: write(rest), share: rest / sum });
        }
        self.pieces = pieces;
        let mut end = 0.0;
        self.to = std::array::from_fn(|i| {
            end += self.pieces.get(i).map_or(0.0, |p| p.share);
            // What is rounded away would leave a hole at the top
            if sum > 0.0 && i + 1 >= self.pieces.len() { 1.0 } else { end }
        });
        (self.from, self.full, self.began) = (self.now, (self.lit.get(), full.clamp(0.0, 1.0)), Some(clock));
    }

    fn put(&mut self, k: f32) {
        self.now = std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * k);
        for (n, ends) in self.ends.iter().enumerate() {
            ends.set(std::array::from_fn(|i| self.now[n * 4 + i]));
        }
        self.lit.set(self.full.0 + (self.full.1 - self.full.0) * k);
        for (i, place) in self.places.iter().enumerate() {
            let (now, to) = (Self::middle(&self.now, i), Self::middle(&self.to, i));
            place.set([now[0] - to[0], now[1] - to[1]]);
        }
    }

    /// Of a piece, from the middle of the ring
    fn middle(ends: &[f32; 8], i: usize) -> [f32; 2] {
        let far = SIDE * 0.5 * (INNER + OUTER) * 0.5;
        let turn = (if i == 0 { 0.0 } else { ends[i - 1] } + ends[i]) * 0.5 * TAU;
        [turn.sin() * far, -turn.cos() * far]
    }

    /// Whether it is still on its way
    fn step(&mut self, clock: f64) -> bool {
        let Some(began) = self.began else { return false };
        let k = ((clock - began) / GLIDE).clamp(0.0, 1.0) as f32;
        self.put(1.0 - (1.0 - k).powi(3));
        if k >= 1.0 {
            self.began = None;
        }
        self.began.is_some()
    }

    fn land(&mut self) {
        self.put(1.0);
        self.began = None;
    }
}

pub struct Charts {
    pub hub: Arc<Hub>,
    pub tasks: tasks::Page,
    pub flow: Flow,
    pub me: Option<AppHandle<Charts>>,
    pub picked: usize,
    pub sure: bool,
    rings: [Ring; 2],
    /// Who has each color. The same one in both rings, and it stays while the program is on one of them
    owners: [String; 2 * PIECES],
    pub snap: Arc<Snap>,
    /// How far the levels have gone to the next second, and when the last one came
    slide: Live<f32>,
    beat: f64,
    closed: Instant,
    seen: u64,
    /// Windows is told to show no animations. Only who draws knows it
    still: Cell<bool>,
    entrance: Option<Entrance>,
}

static OPEN: OnceLock<AppHandle<Charts>> = OnceLock::new();

/// From the keyboard (`programs` in `keys.txt`)
pub fn summon() {
    if let Some(me) = OPEN.get() {
        me.update(|s, tx| toggle(s, tx, None));
    }
}

pub fn new(hub: Arc<Hub>, flow: Flow, me: Option<AppHandle<Charts>>) -> Charts {
    if let Some(me) = &me {
        let _ = OPEN.set(me.clone());
    }
    Charts {
        snap: hub.snap(), hub, tasks: Default::default(), flow, me, picked: 0, sure: false, rings: [Ring::new(By::Cpu), Ring::new(By::Memory)], owners: Default::default(),
        slide: Live::new(1.0), beat: 0.0, closed: Instant::now() - Duration::from_secs(1), seen: 0, still: Cell::new(false), entrance: None,
    }
}

pub fn setup(s: &mut Charts, waker: Waker) {
    s.tasks.watch.listen(waker.clone());
    s.hub.listen(waker);
}

/// `by`: what the list is sorted by, or as it was
pub fn toggle(s: &mut Charts, tx: &mut Tx, by: Option<By>) {
    let Some(me) = s.me.clone() else { return };
    // A click on the bar takes the focus, which has just closed it
    if me.is_visible() || s.closed.elapsed() < Duration::from_millis(200) {
        return tx.close_window();
    }
    let by = by.unwrap_or(s.tasks.by);
    s.tasks.open(&s.hub, by);
    (s.picked, s.sure, s.owners) = (0, false, Default::default());
    // They grow from nothing
    s.rings = [Ring::new(By::Cpu), Ring::new(By::Memory)];
    s.flow.stir();
    s.entrance = Some(Entrance::new());
    me.place(DisplayTarget::UnderPointer, OverlayPlacement::FullScreen);
    me.open();
}

pub fn on_focus(s: &mut Charts, focused: bool, tx: &mut Tx) {
    if !focused {
        s.closed = Instant::now();
        s.tasks.close();
        tx.close_window();
    }
}

pub fn on_key(s: &mut Charts, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape {
        tx.close_window();
        return true;
    }
    tasks::on_key(s, ev, tx)
}

impl Charts {
    fn flows(&self) -> bool {
        settings::now().flow && !self.still.get()
    }

    fn measure(&mut self, clock: f64) {
        let all = self.tasks.watch.programs();
        let full = [self.snap.cpu.last().copied().unwrap_or(0.0), self.snap.memory];
        for (ring, full) in self.rings.iter_mut().zip(full) {
            ring.follow(&all, full, clock);
            if self.still.get() {
                ring.land();
            }
        }
        let shown: Vec<&String> = self.rings.iter().flat_map(|r| &r.pieces).map(|p| &p.key).filter(|k| !k.is_empty()).collect();
        for o in &mut self.owners {
            if !shown.contains(&&*o) {
                o.clear();
            }
        }
        for key in shown {
            if !self.owners.contains(key) && let Some(free) = self.owners.iter_mut().find(|o| o.is_empty()) {
                free.clone_from(key);
            }
        }
    }

    pub fn color(&self, key: &str) -> Option<usize> {
        self.owners.iter().position(|o| !o.is_empty() && o == key)
    }

    /// The program that is picked in the list
    fn chosen(&self) -> Option<&str> {
        self.tasks.lines.get(self.picked).filter(|_| self.tasks.touched).map(|l| l.program.key.as_str())
    }
}

pub fn poll(s: &mut Charts, clock: f64, tx: &mut Tx) -> bool {
    // Without a screen it is as if it was always open
    if !s.me.as_ref().map_or(cfg!(test), |m| m.is_visible()) {
        return false;
    }
    let version = s.hub.version() + s.hub.icons_ready() + settings::version();
    let news = std::mem::replace(&mut s.seen, version) != version;
    if news {
        let snap = s.hub.snap();
        if snap.cpu != s.snap.cpu {
            s.beat = clock;
        }
        s.snap = snap;
    }
    let counted = s.tasks.follow();
    if news || counted {
        s.measure(clock);
        s.flow.hold(true);
    }
    let gliding = s.rings.iter_mut().fold(false, |any, r| r.step(clock) || any);
    let flows = s.flows();
    s.slide.set(if flows { (clock - s.beat).clamp(0.0, 1.0) as f32 } else { 1.0 });
    if gliding || flows {
        tx.wake_at(clock + FRAME);
    }
    news || counted
}

fn pick(s: &mut Charts, key: &str) {
    if let Some(i) = s.tasks.lines.iter().position(|l| l.program.key == key) {
        tasks::pick(s, i);
    }
}

fn shader() -> ElementShader {
    static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
    ElementShader::new(SPEC.get_or_init(|| ShaderSpec::new(concat!(include_str!("studio.wgsl"), include_str!("charts.wgsl"))))).hide_while_compiling()
}

/// The metal of a ring. The picked piece comes out of it
fn pieces(s: &Charts, r: &Ring) -> ElementShader {
    let chosen = s.chosen().and_then(|key| r.pieces.iter().position(|p| p.key == key));
    let mut out = shader().clock(s.flows()).uniform_f32(r.pieces.len() as f32).uniform_f32(chosen.map_or(-1.0, |i| i as f32)).uniform_f32(INNER).uniform_f32(OUTER)
        .live_vec4(&r.ends[0]).live_vec4(&r.ends[1]).live_f32(&r.lit).uniform_f32(1.0).uniform_f32(0.0).uniform_f32(0.0)
        .uniform_color(accent()).uniform_color(ink().alpha(0.16));
    for p in &r.pieces {
        out = out.uniform_color(tint(s.color(&p.key)));
    }
    out
}

/// A drop: one piece that goes all around
fn hoop(s: &Charts, color: Color) -> ElementShader {
    shader().clock(s.flows()).uniform_f32(1.0).uniform_f32(-1.0).uniform_f32(0.8).uniform_f32(0.96).uniform_vec4([1.0; 4]).uniform_vec4([1.0; 4])
        .uniform_f32(-1.0).uniform_f32(1.0).uniform_f32(0.0).uniform_f32(0.0).uniform_color(color).uniform_color(color).uniform_color(color)
}

/// The last seconds. Before there were that many, there was nothing
fn level(s: &Charts, all: &[f32], high: f32) -> El {
    static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
    let mut out = ElementShader::new(SPEC.get_or_init(|| ShaderSpec::new(concat!(include_str!("studio.wgsl"), include_str!("level.wgsl"))))).hide_while_compiling()
        .clock(s.flows()).uniform_f32(SECONDS as f32).live_f32(&s.slide).uniform_f32(1.0).uniform_f32(0.0).uniform_color(accent());
    let all = &all[all.len().saturating_sub(SECONDS)..];
    for v in std::iter::repeat_n(&0.0, SECONDS - all.len()).chain(all) {
        out = out.uniform_f32(*v);
    }
    el().w_full().h(high).shader(out)
}

/// Dark enough to be read over anything, and the click on it does not close
fn card() -> El {
    col().fill(bg().alpha(0.96)).radius(radius()).border(1.0, line()).on_press(|_: &mut Charts| {})
}

fn side(s: &Charts, r: &Ring) -> El {
    let cpu = r.by == By::Cpu;
    let (id, name) = if cpu { ("cpu", "CPU") } else { ("ram", "RAM") };
    let full = if cpu { s.snap.cpu.last().copied().unwrap_or(0.0) } else { s.snap.memory };
    let about = if cpu {
        let n: usize = s.tasks.watch.programs().iter().map(|p| p.all.len()).sum();
        tr!("{n} processos", "{n} processes")
    } else {
        let ((used, all), gb) = (sys::ram(), (1u64 << 30) as f64);
        format!("{:.1} / {:.1} GB", used as f64 / gb, all as f64 / gb)
    };
    let middle = col().absolute(0.0, 0.0).size(SIDE, SIDE).center().gap(3.0).child(t(name, SMALL, faint()))
        .child(t(format!("{:.0}%", full * 100.0), rune::TextStyle::new(32.0, 500.0).mono(), ink())).child(t(about, SMALL, muted()));
    let mut ring = el().key(format!("ring-{id}")).size(SIDE, SIDE).radius(SIDE / 2.0).fill(bg().alpha(0.96)).on_press(|_: &mut Charts| {})
        .child(el().absolute(0.0, 0.0).size(SIDE, SIDE).shader(pieces(s, r))).child(middle);
    const ICON: f32 = 30.0;
    for (i, p) in r.pieces.iter().enumerate().filter(|(_, p)| p.share >= ROOM && !p.key.is_empty()) {
        let key = p.key.clone();
        let ([x, y], at) = (Ring::middle(&r.to, i), (SIDE - ICON) / 2.0);
        // The metal shines behind it
        ring = ring.child(at_once(el().key(format!("{id}-piece-{i}"))).role("button").label(format!("{}: {}", p.name, p.value)).absolute(at + x, at + y).size(ICON, ICON).radius(ICON / 2.0).center()
            .fill(bg().alpha(0.72)).live_offset(&r.places[i]).on_press(move |s: &mut Charts| pick(s, &key)).child(dock::picture(&s.hub, &p.icon, &p.name, 19.0)));
    }
    let chosen = s.chosen();
    let legend = r.pieces.iter().enumerate().map(|(i, p)| {
        let on = chosen == Some(p.key.as_str());
        let out = at_once(row().key(format!("{id}-line-{i}"))).w_full().h(24.0).px(8.0).gap(8.0).center_y().radius(radius() * 0.35)
            .child(el().size(8.0, 8.0).radius(4.0).fill(tint(s.color(&p.key))))
            .child(t(p.name.clone(), SMALL, if on { ink() } else { muted() }).min_w(0.0).grow(1.0).truncate()).child(t(p.value.clone(), SMALL, ink()));
        if p.key.is_empty() {
            return out;
        }
        let key = p.key.clone();
        let out = out.role("button").label(p.name.clone()).on_press(move |s: &mut Charts| pick(s, &key));
        if on { out.fill(raised()) } else { out.hover_fill(hover()) }
    });
    let past = if cpu { &s.snap.cpu } else { &s.snap.memories };
    let head = row().w_full().px(8.0).child(t(tr("últimos segundos", "last seconds"), SMALL, faint()).grow(1.0)).child(t("0–100%", SMALL, faint()));
    let below = card().w_full().padding(8.0).gap(4.0).child(head).child(level(s, past, 62.0)).child(col().w_full().h(24.0 * (PIECES + 1) as f32).children(legend.collect::<Vec<_>>()));
    at_once(col().key(id)).w(SIDE).gap(14.0).instant_changes().child(ring).child(below)
}

/// The biggest in the middle, and then one at each side
fn spread<T>(all: Vec<T>) -> Vec<T> {
    let mut out = std::collections::VecDeque::new();
    for (i, one) in all.into_iter().enumerate() {
        if i % 2 == 0 { out.push_back(one) } else { out.push_front(one) }
    }
    out.into()
}

/// The programs that can be ended, as drops: a click picks one in the list
fn drops(s: &Charts) -> El {
    const GAP: f32 = 9.0;
    let by = s.tasks.by;
    let value = |p: &Program| if by == By::Cpu { p.cpu } else { p.memory as f32 };
    let mut all: Vec<Program> = s.tasks.watch.programs().into_iter().filter(|p| p.guard <= Guard::Windowed).collect();
    all.sort_by(|a, b| value(b).total_cmp(&value(a)).then_with(|| b.memory.cmp(&a.memory)));
    all.truncate(DROPS);
    let most = all.first().map_or(1.0, value).max(f32::MIN_POSITIVE);
    let chosen = s.chosen();
    let size = |p: &Program| 44.0 + 58.0 * (value(p) / most).sqrt();
    // When all of them are big they still have to fit
    let less = ((MIDDLE - GAP * DROPS as f32) / all.iter().map(size).sum::<f32>().max(1.0)).min(1.0);
    let one = |(i, p): (usize, Program)| {
        let side = (size(&p) * less).round();
        let color = tint(s.color(&p.key));
        let (key, on) = (p.key.clone(), chosen == Some(p.key.as_str()));
        let text = if by == By::Cpu { percent(p.cpu) } else { bytes(p.memory) };
        at_once(col().key(format!("drop-{i}"))).role("button").label(format!("{}: {text}", p.name)).size(side, side).radius(side / 2.0).fill(if on { raised() } else { bg().alpha(0.96) }).center().gap(2.0)
            .press_scale(0.95).on_press(move |s: &mut Charts| pick(s, &key))
            .child(el().absolute(0.0, 0.0).size(side, side).shader(hoop(s, color)))
            .child(dock::picture(&s.hub, &p.icon, &p.name, (side * 0.34).round()))
            // Smaller ones only have room for the icon
            .children((side >= 78.0).then(|| t(text, SMALL, ink())))
    };
    row().key("drops").w_full().h(104.0).gap(GAP).center().children(spread(all.into_iter().enumerate().collect()).into_iter().map(one).collect::<Vec<_>>())
}

pub fn view(s: &Charts, cx: &mut Cx<Charts>) -> El {
    let (wide, tall) = cx.window_size();
    s.still.set(cx.is_reduced_motion() || rune::is_headless());
    let list = el().w_full().child(card().w_full().clip_rounded(radius()).child(tasks::view(s)))
        .child(rippled(2.0, 420.0).pin(Some(-1.0), Some(-1.0), Some(-1.0), Some(-1.0)).radius(radius() + 1.0));
    // In a small screen the list is what has to fit
    let middle = col().w(MIDDLE).gap(16.0).child(list).children((tall >= SIZE.1).then(|| drops(s)));
    let sides = wide >= SIZE.0;
    let mut all = row().key("charts").gap(28.0).center_y().children(sides.then(|| side(s, &s.rings[0]))).child(middle).children(sides.then(|| side(s, &s.rings[1])));
    let mut out = el().w_full().h_full().center().on_press(|_: &mut Charts, tx: &mut Tx| tx.close_window());
    if let Some(e) = s.entrance.as_ref().filter(|_| !cx.is_reduced_motion()) {
        all = all.live_offset(&e.slide);
        out = out.live_opacity(&e.fade);
    }
    out.fill(Color::BLACK.alpha(0.6)).child(all)
}

/// For the pictures, and the tests
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut Charts, by: By) {
    let mut snap = (*s.hub.snap()).clone();
    snap.cpu = (0..SECONDS).map(|n| 0.36 + 0.2 * (n as f32 * 0.37).sin() * (n as f32 * 0.11).cos()).collect();
    snap.memories = (0..SECONDS).map(|n| 0.55 + 0.06 * (n as f32 * 0.09).sin()).collect();
    s.snap = Arc::new(snap);
    s.still.set(true);
    s.tasks.pretend(by, "");
    s.measure(0.0);
}

/// One that did not want to close, and another that asks before it does
#[cfg(debug_assertions)]
pub fn pretend_picked(s: &mut Charts, by: By) {
    pretend(s, by);
    tasks::pretend(s);
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::look::film::at;
    use rune::{App, AppSpec, Env, Runtime};

    pub fn charts(by: By, size: (f32, f32)) -> Runtime<Charts> {
        let state = new(Default::default(), Flow::default(), None);
        let mut rt = App::new(AppSpec::<Charts> { poll: Some(poll), on_key: Some(on_key), ..AppSpec::without_init("charts", size, view) }).with_state(state).headless_runtime(size, Env::default());
        rt.update(move |s, _| pretend(s, by));
        rt.frame(1.0 / 60.0);
        rt
    }

    #[test]
    fn a_ring_is_full_and_the_rest_is_one() {
        let mut r = Ring::new(By::Memory);
        let all = crate::procs::pretend();
        r.follow(&all, 0.6, 0.0);
        assert_eq!(r.pieces.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Firefox", "Visual Studio Code", "Processo de Host para Serviços do Windows", "Discord", "Outros"]);
        assert!((r.pieces.iter().map(|p| p.share).sum::<f32>() - 1.0).abs() < 1e-4);
        let mut clock = 0.0;
        while r.step(clock) {
            assert!(r.now.is_sorted(), "{:?}", r.now);
            clock += FRAME;
        }
        assert_eq!((r.now[4], r.lit.get(), r.step(clock)), (1.0, 0.6, false));
        // Nothing to show is not an error
        r.follow(&[], 0.0, 1.0);
        r.land();
        assert!(r.pieces.is_empty() && r.now == [0.0; 8]);
    }

    #[test]
    fn the_biggest_keep_their_places_and_colors() {
        let mut rt = charts(By::Memory, SIZE);
        let s = &mut rt.state;
        let names = |s: &Charts| s.rings[1].pieces.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        let (old, key) = (names(s), r"c:\p\discord.exe");
        let color = s.color(key);
        assert!(color.is_some());
        let mut all = s.tasks.watch.programs();
        all.iter_mut().find(|p| p.name == "Discord").unwrap().memory = 9 << 30;
        s.tasks.watch.publish(all.clone());
        s.measure(1.0);
        assert_eq!((names(s), s.color(key)), (old.clone(), color));
        // Another one takes only the place that is free
        all.retain(|p| p.name != "Firefox");
        s.tasks.watch.publish(all);
        s.measure(2.0);
        assert_eq!((names(s)[1..].to_vec(), names(s)[0].as_str()), (old[1..].to_vec(), "Steam"));
        let mut used: Vec<_> = s.owners.iter().filter(|o| !o.is_empty()).collect();
        let n = used.len();
        used.sort();
        used.dedup();
        assert_eq!(used.len(), n);
        assert!(s.rings.iter().flat_map(|r| &r.pieces).all(|p| p.key.is_empty() || s.color(&p.key).is_some()));
    }

    #[test]
    fn it_fits_and_a_piece_picks_its_program() {
        settings::change(|s| s.text = settings::TEXT.1);
        let mut rt = charts(By::Memory, SIZE);
        let r = at(&rt, "charts").unwrap();
        assert!(r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= SIZE.0 && r[1] + r[3] <= SIZE.1, "{r:?}");
        let r = at(&rt, "ram-line-1").unwrap();
        rt.pointer_move(r[0] + 40.0, r[1] + 10.0);
        rt.pointer_down(r[0] + 40.0, r[1] + 10.0);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(r[0] + 40.0, r[1] + 10.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.chosen(), Some(r"c:\p\visual studio code.exe"));
        // Only the list in a small screen
        let small = charts(By::Cpu, (900.0, 500.0));
        assert!(at(&small, "tasks").is_some() && at(&small, "ring-cpu").is_none() && at(&small, "drops").is_none());
    }

    #[test]
    fn the_biggest_is_in_the_middle() {
        assert_eq!((spread(vec![1, 2, 3, 4, 5]), spread::<u8>(vec![])), (vec![4, 2, 1, 3, 5], vec![]));
    }
}
