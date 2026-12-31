//! The captions: what is being said, written at the bottom of the screen while it is said, and the same in another
//! language below it, in letters of liquid metal (`captions.wgsl`). They are off until `/legenda`, their keys or `/config` turn them on, and off again when Metal
//! opens: nobody hears the microphone without being asked to.
//!
//! Who hears and translates is `ears.rs`, in a program that only lives while the captions are on. What is said is
//! in memory for the seconds that it is on the screen, and nowhere else.
use crate::ears::{self, Order, Told};
use crate::hub::Hub;
use crate::lang::Tr;
use crate::look::animate;
use crate::place::Screen;
use crate::settings::{self, Settings};
use rune::tok::motion::{CSS_ENTER, CSS_EXIT};
use rune::{Align, Color, Cx, El, ElementShader, Live, ShaderSpec, TextStyle, Transition, Tx, Waker, WindowHandle, col, el, row, text};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// How long a sentence stays after nobody speaks, and what Metal itself says
const STAYS: Duration = Duration::from_secs(7);
const SAYS: Duration = Duration::from_secs(5);
/// After the last one went away, when the window can go too. Seconds
const GONE: f64 = 0.3;
/// Room for the biggest letters, in points
pub const SIZE: (f32, f32) = (920.0, 330.0);
/// From the edge of what the bar and the dock leave free
const EDGE: f32 = 18.0;
/// Around the letters, for their edge and their shadow
const PADDING: f32 = 14.0;
/// For a sentence to be solid, in seconds
const SETS: f64 = 0.7;
const FRAME: f64 = 1.0 / 60.0;
/// Of the original, beside the translation
const SMALLER: f32 = 0.68;
const LINE: f32 = 1.28;

#[derive(Clone, Debug, PartialEq)]
struct Phrase {
    id: u64,
    text: String,
    to: String,
    done: bool,
    at: Instant,
}

/// What Metal has to say about the captions themselves
const OPENING: Tr = Tr("Abrindo a legenda...", "Opening the captions...");
const READY: Tr = Tr("Pode falar", "Go ahead, speak");
const LISTENING: Tr = Tr("Ouvindo o computador", "Listening to the computer");
const NO_MODEL: Tr = Tr("Os modelos da legenda não estão neste computador", "The models of the captions are not on this computer");
const NO_SOUND: Tr = Tr("Nenhum microfone ou som para ouvir", "No microphone or sound to listen to");
const NO_TRANSLATOR: Tr = Tr("O tradutor não abriu: só vai o original", "The translator did not open: only the original is shown");
const FELL: Tr = Tr("A legenda parou de funcionar", "The captions stopped working");

#[derive(Default)]
struct State {
    /// The one before and the one being said
    phrases: Vec<Phrase>,
    /// Whether it stays until something else is said
    says: Option<(Tr, Instant, bool)>,
}

impl State {
    fn hear(&mut self, told: Told, playing: bool, now: Instant) {
        let say = |what| Some((what, now, false));
        match told {
            Told::Ready => self.says = say(if playing { LISTENING } else { READY }),
            Told::NoSound => self.says = say(NO_SOUND),
            Told::NoModel => self.says = say(NO_MODEL),
            Told::NoTranslator => self.says = say(NO_TRANSLATOR),
            Told::Heard { id, text, done } => {
                if self.says.is_some_and(|s| s.0 != NO_TRANSLATOR) {
                    self.says = None;
                }
                match self.phrases.iter_mut().find(|p| p.id == id) {
                    Some(p) => (p.text, p.done, p.at) = (text, done, now),
                    None => self.phrases.push(Phrase { id, text, to: String::new(), done, at: now }),
                }
                let extra = self.phrases.len().saturating_sub(2);
                self.phrases.drain(..extra);
            }
            Told::Translated { id, text } => if let Some(p) = self.phrases.iter_mut().find(|p| p.id == id) {
                (p.to, p.at) = (text, now);
            },
        }
    }

    /// Lets go of what has been there for long enough, and tells when to look again
    fn tidy(&mut self, now: Instant) -> Option<Duration> {
        // They leave together, when nobody has spoken for a while
        let last = self.phrases.iter().map(|p| p.at).max();
        if last.is_some_and(|at| now.duration_since(at) >= STAYS) {
            self.phrases.clear();
        }
        self.says = self.says.filter(|s| s.2 || now.duration_since(s.1) < SAYS);
        let ends = last.filter(|_| !self.phrases.is_empty()).map(|at| at + STAYS).into_iter().chain(self.says.filter(|s| !s.2).map(|s| s.1 + SAYS));
        ends.min().map(|at| at.saturating_duration_since(now))
    }
}

/// Who hears, and which one it is: the end of an old one says nothing about the new
struct Ears {
    child: Child,
    input: ChildStdin,
    order: Order,
}

#[derive(Default)]
pub struct Feed {
    state: Mutex<State>,
    waker: Mutex<Option<Waker>>,
    ears: Mutex<(Option<Ears>, u64)>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

static FEED: OnceLock<Arc<Feed>> = OnceLock::new();

/// From now on the settings turn it on and off
pub fn run(feed: Arc<Feed>) {
    let _ = FEED.set(feed);
}

pub fn toggle() {
    settings::change(|s| s.captions.on = !s.captions.on);
}

/// What the settings ask for
fn order(s: &Settings) -> Order {
    let c = &s.captions;
    Order { playing: c.source == 1, spoken: settings::SPOKEN_CODES[c.spoken].into(), to: settings::TARGET_NAMES[c.target].into() }
}

/// Does what the settings want now
pub fn follow() {
    if let Some(feed) = FEED.get() {
        feed.follow(&[]);
    }
}

impl Feed {
    fn wake(&self) {
        if let Some(wake) = lock(&self.waker).as_ref() {
            wake();
        }
    }

    fn say(&self, what: Tr, stays: bool) {
        lock(&self.state).says = Some((what, Instant::now(), stays));
        self.wake();
    }

    /// `more`: only for the tests, a sound instead of the microphone
    fn follow(self: &Arc<Self>, more: &[String]) {
        let all = settings::now();
        let mut ears = lock(&self.ears);
        if !all.captions.on {
            if let Some(mut old) = ears.0.take() {
                ears.1 += 1;
                let _ = old.child.kill();
                let _ = old.child.wait();
                *lock(&self.state) = State::default();
                self.wake();
            }
            return;
        }
        let order = order(&all);
        if let Some(e) = &mut ears.0 {
            if e.order != order && writeln!(e.input, "{}", order.write()).is_ok() {
                e.order = order;
            }
            return;
        }
        if !ears::can_hear() {
            drop(ears);
            self.say(NO_MODEL, false);
            return turn_off();
        }
        let start = || {
            let mut child = crate::yt::quiet(std::env::current_exe().ok()?).arg("--ears").args(more).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
            let (mut input, output) = (child.stdin.take()?, child.stdout.take()?);
            writeln!(input, "{}", order.write()).ok()?;
            Some((Ears { child, input, order: order.clone() }, output))
        };
        let Some((new, output)) = start() else {
            drop(ears);
            self.say(FELL, false);
            return turn_off();
        };
        ears.0 = Some(new);
        ears.1 += 1;
        let (me, turn) = (self.clone(), ears.1);
        drop(ears);
        self.say(OPENING, true);
        std::thread::spawn(move || me.read(output, turn));
    }

    fn read(&self, output: impl std::io::Read, turn: u64) {
        let mut last = None;
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            let Some(told) = Told::read(&line) else { continue };
            let ears = lock(&self.ears);
            let Some(e) = ears.0.as_ref().filter(|_| ears.1 == turn) else { return };
            let playing = e.order.playing;
            last = Some(told.clone());
            lock(&self.state).hear(told, playing, Instant::now());
            drop(ears);
            self.wake();
        }
        let mut ears = lock(&self.ears);
        if ears.1 != turn {
            return; // It was turned off
        }
        if let Some(mut e) = ears.0.take() {
            let _ = e.child.wait();
        }
        drop(ears);
        // It has already said why, or it fell
        if !matches!(last, Some(Told::NoModel | Told::NoSound)) {
            self.say(FELL, false);
        }
        turn_off();
    }
}

/// In another thread: who asks may be in the middle of a change
fn turn_off() {
    std::thread::spawn(|| settings::change(|s| s.captions.on = false));
}

// ---- What is seen ----

/// How solid a sentence is: it comes molten
struct Melt {
    id: u64,
    solid: Live<f32>,
    began: Option<f64>,
}

/// What Metal itself says melts too
const OURS: u64 = 0;

pub struct Captions {
    hub: Arc<Hub>,
    feed: Arc<Feed>,
    screen: Screen,
    size: (u32, u32),
    pub window: Arc<OnceLock<WindowHandle>>,
    phrases: Vec<Phrase>,
    says: Option<Tr>,
    melts: Vec<Melt>,
    seen: Settings,
    shown: bool,
    leaves: Option<f64>,
}

impl Captions {
    pub fn new(hub: Arc<Hub>, feed: Arc<Feed>, screen: Screen, size: (u32, u32)) -> Self {
        Captions { hub, feed, screen, size, window: Default::default(), phrases: vec![], says: None, melts: vec![], seen: settings::now(), shown: false, leaves: None }
    }

    fn show(&mut self, on: bool) {
        if let Some(w) = self.window.get().filter(|_| self.shown != on) {
            if on {
                w.set_position(place(&self.screen, self.size, settings::now().captions.top));
            }
            w.set_visible(on);
            self.shown = on;
        }
    }
}

/// Where the window goes, in pixels
fn place(screen: &Screen, (w, h): (u32, u32), top: bool) -> (i32, i32) {
    let (r, edge) = (screen.free(), (EDGE as f64 * screen.scale).round() as i32);
    (r.left + (r.right - r.left - w as i32) / 2, if top { r.top + edge } else { r.bottom - edge - h as i32 })
}

pub fn setup(s: &mut Captions, waker: Waker) {
    s.hub.listen(waker.clone());
    *lock(&s.feed.waker) = Some(waker);
}

pub fn poll(s: &mut Captions, clock: f64, tx: &mut Tx) -> bool {
    let (phrases, says, next) = {
        let mut state = lock(&s.feed.state);
        let next = state.tidy(Instant::now());
        (state.phrases.clone(), state.says.map(|s| s.0), next)
    };
    let all = settings::now();
    let mut draw = s.says != says || s.phrases.len() != phrases.len() || s.phrases.iter().zip(&phrases).any(|(a, b)| (a.id, &a.text, &a.to, a.done) != (b.id, &b.text, &b.to, b.done));
    if s.seen != all {
        s.seen = all;
        draw = true;
        if s.shown && let Some(w) = s.window.get() {
            w.set_position(place(&s.screen, s.size, all.captions.top));
        }
    }
    (s.phrases, s.says) = (phrases, says);
    if draw {
        animate(tx);
    }
    let there: Vec<u64> = s.phrases.iter().map(|p| p.id).chain(s.says.map(|_| OURS)).collect();
    s.melts.retain(|m| there.contains(&m.id));
    for id in there {
        if !s.melts.iter().any(|m| m.id == id) {
            let still = rune::is_headless();
            s.melts.push(Melt { id, solid: Live::new(still as u32 as f32), began: (!still).then_some(clock) });
        }
    }
    for m in &mut s.melts {
        if let Some(began) = m.began {
            let k = ((clock - began) / SETS).clamp(0.0, 1.0) as f32;
            m.solid.set(k);
            if k >= 1.0 { m.began = None } else { tx.wake_at(clock + FRAME) }
        }
    }
    if s.phrases.is_empty() && s.says.is_none() {
        if s.shown {
            let at = *s.leaves.get_or_insert(clock + GONE);
            if clock >= at { s.show(false) } else { tx.wake_at(at) }
        }
    } else {
        s.leaves = None;
        s.show(true);
        if !s.shown && !rune::is_headless() {
            tx.wake_at(clock + 0.05); // There is no window yet
        }
    }
    if let Some(next) = next {
        tx.wake_after(next + Duration::from_millis(5));
    }
    draw
}

/// The end of a text, in whole words: the newest ones are what matters. `room` is in letters, and the ones of
/// Japanese, Chinese and Korean take almost two
fn tail(text: &str, room: f32) -> String {
    let wide = |c: char| if c as u32 >= 0x1100 && !(0x2000..0x2e80).contains(&(c as u32)) { 1.7 } else { 1.0 };
    let mut left = room;
    let from = text.char_indices().rev().find_map(|(i, c)| {
        left -= wide(c);
        (left < 0.0).then_some(i + c.len_utf8())
    });
    let Some(from) = from else { return text.into() };
    let rest = &text[from..];
    // Who writes without spaces is cut anywhere
    let rest = rest.split_once(' ').map_or(rest, |r| r.1);
    format!("… {}", rest.trim_start())
}

/// `lines` of it at the most. White: the shader gives them their color
fn words(what: &str, size: f32, lines: usize, weight: f32) -> El {
    // As wide as the letters of a font where all are the same, with some room for the words that go to the next line
    let room = (SIZE.0 - 2.0 * PADDING) / (size * 0.6);
    let room = room * lines as f32 - if lines > 1 { 9.0 * (lines - 1) as f32 } else { 3.0 };
    let font = TextStyle { family: crate::fonts::family(), line_height: size * LINE, ..TextStyle::new(size, weight) };
    text(tail(what, room)).font(font).color(Color::WHITE).w_full().wrap().max_lines(lines).align(Align::Center)
}

/// Whatever is in it becomes metal
fn liquid(s: &Captions, id: u64, size: f32, tint: Color, still: bool, inside: El) -> El {
    static SPEC: OnceLock<ShaderSpec> = OnceLock::new();
    let shader = ElementShader::new(SPEC.get_or_init(|| ShaderSpec::new(concat!(include_str!("studio.wgsl"), include_str!("captions.wgsl")))));
    let flows = settings::now().flow && !still;
    let shader = match s.melts.iter().find(|m| m.id == id).filter(|_| !still) {
        Some(m) => shader.live_f32(&m.solid),
        None => shader.uniform_f32(1.0),
    };
    let shader = shader.clock(flows).uniform_f32(size).uniform_f32(flows as u32 as f32).uniform_f32((id % 13) as f32).uniform_color(tint);
    el().w_full().px(PADDING).py(size * 0.16).child(inside).shader(shader)
}

pub fn view(s: &Captions, cx: &mut Cx<Captions>) -> El {
    let still = cx.is_reduced_motion();
    let c = settings::now().captions;
    let size = c.size as f32;
    let translates = c.target != 0;
    // The translation has the color of Metal, and the original is of silver
    let (color, silver) = (Color::srgb(crate::colors::legible(settings::now().accent, 0x14100e, 7.0)), Color::srgb(0xd9dce2));
    let one = |(n, p): (usize, &Phrase)| {
        let last = n + 1 == s.phrases.len();
        let main = if translates { &p.to } else { &p.text };
        let mut out = col().key(format!("phrase-{}", p.id)).w_full();
        if last && translates && (c.original || p.to.is_empty()) {
            let small = size * SMALLER;
            out = out.child(liquid(s, p.id, small, silver, still, words(&p.text, small, 2 - !p.to.is_empty() as usize, 600.0)).key("original"));
        }
        if !main.is_empty() {
            out = out.child(liquid(s, p.id, size, color, still, words(main, size, 2, 700.0)).key("main"));
        }
        out.opacity(if last { 1.0 } else { 0.6 }).transition(Transition::opacity()).transition_motion(CSS_ENTER, CSS_EXIT)
    };
    let mut inside: Vec<El> = s.phrases.iter().enumerate().map(one).collect();
    if let Some(says) = s.says {
        let small = size * 0.8;
        let font = TextStyle { family: crate::fonts::family(), ..TextStyle::new(small, 700.0) };
        // With a drop before it
        let line = row().w_full().center().gap(small * 0.5).child(el().size(small * 0.55, small * 0.55).radius(small * 0.28).fill(Color::WHITE)).child(text(says.now()).font(font).color(Color::WHITE));
        inside.push(liquid(s, OURS, small, color, still, line).key("says").transition(Transition::opacity()).transition_motion(CSS_ENTER, CSS_EXIT));
    }
    let space = || el().w_full().h(0.0).grow(1.0);
    let all = col().w_full().h_full();
    if inside.is_empty() {
        return all;
    }
    let said = col().key("captions").w_full().children(inside);
    if c.top { all.child(said).child(space()) } else { all.child(space()).child(said) }
}

/// Something said, for the pictures
#[cfg(debug_assertions)]
pub fn pretend(s: &mut Captions) {
    settings::change(|s| s.captions.target = 2);
    let mut state = lock(&s.feed.state);
    let now = Instant::now() + Duration::from_secs(60);
    let all = [
        Told::Heard { id: 1, text: "Oi, tudo bem? Deixa eu compartilhar a minha tela".into(), done: true },
        Told::Translated { id: 1, text: "Hi, how are you? Let me share my screen".into() },
        Told::Heard { id: 2, text: "a gente vai subir essa versão para produção amanhã de manhã, se ninguém achar nenhum problema".into(), done: false },
        Told::Translated { id: 2, text: "We’re going to move this version to production tomorrow morning, if no one finds any problems with it".into() },
    ];
    all.into_iter().for_each(|t| state.hear(t, false, now));
}

/// The same while the last one is still molten
#[cfg(debug_assertions)]
pub fn pretend_molten(s: &mut Captions) {
    pretend(s);
    s.melts.push(Melt { id: 2, solid: Live::new(0.35), began: None });
}

/// `metal --captions sound.f32 out.txt`: the captions of a file (samples of 32 bits, 16 thousand in a second), beside a
/// Metal that is in use and without the microphone. Tells what was on the screen, and when
#[cfg(debug_assertions)]
pub fn trial(feed: Arc<Feed>, sound: String, out: String) {
    let seconds = std::fs::metadata(&sound).map_or(0, |m| m.len() / 4 / ears::RATE as u64);
    settings::change(|s| (s.captions.on, s.captions.target) = (true, 2));
    let start = Instant::now();
    feed.follow(&[sound]);
    std::thread::spawn(move || {
        let (mut log, mut last, mut heard) = (String::new(), vec![], None);
        // Until some seconds after the end of the file, or for two minutes if it never opens
        while start.elapsed().as_secs() < 120 && heard.is_none_or(|h: Instant| h.elapsed().as_secs() < seconds + 5) {
            std::thread::sleep(Duration::from_millis(50));
            let state = lock(&feed.state);
            let now: Vec<String> = state.phrases.iter().map(|p| format!("{}{} | {}", p.id, if p.done { "." } else { "" }, p.to.clone() + " < " + &p.text)).chain(state.says.map(|s| s.0.0.to_string())).collect();
            if heard.is_none() && state.says.is_none_or(|s| s.0 != OPENING) {
                heard = Some(Instant::now());
            }
            drop(state);
            if now != last {
                log += &format!("{:.1}s\n  {}\n", start.elapsed().as_secs_f32(), now.join("\n  "));
                last = now;
            }
        }
        let _ = std::fs::write(out, log);
        std::process::exit(0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::film::at;
    use rune::{App, AppSpec, Env, Runtime};

    fn heard(id: u64, text: &str, done: bool) -> Told {
        Told::Heard { id, text: text.into(), done }
    }

    #[test]
    fn it_keeps_the_last_two_and_each_has_its_translation() {
        let (mut s, now) = (State::default(), Instant::now());
        s.hear(Told::Ready, false, now);
        assert_eq!(s.says.unwrap().0, READY);
        for told in [heard(1, "um", false), heard(1, "um dois", true), heard(2, "três", false), Told::Translated { id: 1, text: "one two".into() }] {
            s.hear(told, false, now);
        }
        assert!(s.says.is_none());
        let all: Vec<_> = s.phrases.iter().map(|p| (p.id, p.text.as_str(), p.to.as_str(), p.done)).collect();
        assert_eq!(all, [(1, "um dois", "one two", true), (2, "três", "", false)]);
        s.hear(heard(3, "quatro", false), false, now);
        // It came too late
        s.hear(Told::Translated { id: 1, text: "late".into() }, false, now);
        assert_eq!(s.phrases.iter().map(|p| p.id).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(s.tidy(now + Duration::from_secs(2)), Some(STAYS - Duration::from_secs(2)));
        assert_eq!((s.tidy(now + STAYS), s.phrases.len()), (None, 0));
    }

    #[test]
    fn what_metal_says_goes_away_but_for_the_opening() {
        let (mut s, now) = (State { says: Some((OPENING, Instant::now(), true)), ..Default::default() }, Instant::now());
        assert_eq!((s.tidy(now + Duration::from_secs(60)), s.says.is_some()), (None, true));
        s.hear(Told::NoTranslator, false, now);
        s.hear(heard(1, "um", false), false, now);
        assert!(s.says.is_some(), "it has to be read, also by who is speaking");
        s.tidy(now + SAYS);
        assert!(s.says.is_none());
    }

    #[test]
    fn only_the_end_of_a_long_text_is_shown() {
        assert_eq!(tail("um dois três", 20.0), "um dois três");
        assert_eq!(tail("um dois três quatro", 13.0), "… três quatro");
        assert_eq!(tail("ação ação ação", 7.0), "… ação");
        assert_eq!(tail("これは日本語です", 7.0), "… 本語です");
        assert_eq!(tail("", 5.0), "");
    }

    fn captions(size: u32) -> Runtime<Captions> {
        settings::change(|s| (s.captions.on, s.captions.target, s.captions.size) = (true, 2, size));
        let screen = Screen { at: (0, 0), size: (1920, 1080), scale: 1.0 };
        let state = Captions::new(Default::default(), Default::default(), screen, (SIZE.0 as u32, SIZE.1 as u32));
        App::new(AppSpec::<Captions> { poll: Some(poll), ..AppSpec::without_init("captions", SIZE, view) }).with_state(state).headless_runtime(SIZE, Env::default())
    }

    fn tell(rt: &mut Runtime<Captions>, all: Vec<Told>) {
        rt.update(|s, tx| {
            all.into_iter().for_each(|t| lock(&s.feed.state).hear(t, false, Instant::now()));
            tx.request_poll();
        });
        (0..40).for_each(|_| { rt.frame(1.0 / 60.0); });
    }

    #[test]
    fn the_longest_ones_fit_at_every_size() {
        let long = "uma frase comprida que ninguém consegue terminar ".repeat(12);
        for size in [settings::LETTERS.0, 26, settings::LETTERS.1] {
            for top in [false, true] {
                let mut rt = captions(size);
                settings::change(|s| s.captions.top = top);
                tell(&mut rt, vec![heard(1, &long, true), Told::Translated { id: 1, text: long.clone() }, heard(2, &long, false), Told::Translated { id: 2, text: long.clone() }, Told::NoTranslator]);
                let r = at(&rt, "captions").unwrap();
                assert!(r[1] >= 0.0 && r[1] + r[3] <= SIZE.1 + 0.5, "{size} {r:?}");
                assert_eq!(if top { r[1] } else { SIZE.1 - r[1] - r[3] }.round(), 0.0, "it holds on to its edge");
            }
        }
    }

    #[test]
    fn the_original_is_there_until_the_translation_is() {
        let mut rt = captions(26);
        settings::change(|s| s.captions.original = false);
        tell(&mut rt, vec![heard(1, "bom dia", false)]);
        assert!(at(&rt, "original").is_some() && at(&rt, "main").is_none());
        tell(&mut rt, vec![Told::Translated { id: 1, text: "good morning".into() }]);
        assert!(at(&rt, "original").is_none() && at(&rt, "main").is_some());
    }

    #[test]
    fn it_is_in_the_middle_of_what_is_free() {
        let screen = Screen { at: (0, 0), size: (1920, 1080), scale: 1.0 };
        let free = screen.free();
        let [low, high] = [false, true].map(|top| place(&screen, (900, 300), top));
        assert_eq!((low.0 - free.left, free.bottom - low.1 - 300), (free.right - low.0 - 900, EDGE as i32));
        assert_eq!((high.0, high.1), (low.0, free.top + EDGE as i32));
    }
}
