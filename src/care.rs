//! The home of the bunny, in the panel under the bar: its room, how it is, what can be done for it, and
//! the game (`hop.rs`). While this is open it is here, and not in the bar.
use crate::lang::{Tr, tr};
use crate::bunny::Bunny;
use crate::hop::{self, Game, Stage};
use crate::look::*;
use crate::panel::{Kind, Panel, button};
use crate::pet::{self, AGES, Answer, Food, LOW, Pet};
use rune::{El, Icon, Key, KeyEvent, PointerEvent, TextEdit, Tween, Tx, col, el, icon, row, text_input};
use std::time::Duration;

/// The part of its room where it walks. The rest is above it
const TALL: f32 = 112.0;
const FLOOR: f32 = 10.0;
const FOAM: usize = 14;
/// Seconds that an answer stays
const SAID: f64 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Do {
    Hay,
    Carrot,
    Bath,
    Bed,
    Cure,
    Play,
}

const DOES: [Do; 6] = [Do::Hay, Do::Carrot, Do::Bath, Do::Bed, Do::Cure, Do::Play];
/// In a line
const WIDE: usize = 3;

/// One of the bath: where it starts, how large it is, and its way up
struct Bubble {
    at: (f32, f32),
    size: f32,
    slide: Tween<[f32; 2]>,
    fade: Tween<f32>,
}

pub struct Care {
    pub bunny: Bunny,
    pub game: Option<Game>,
    /// While its name is written
    pub name: Option<TextEdit>,
    said: Option<(&'static str, f64)>,
    foam: Vec<Bubble>,
    /// When the foam is gone
    dry: f64,
}

impl Default for Care {
    fn default() -> Self {
        Care { bunny: Bunny::room(std::process::id(), hop::FIELD.0, TALL), game: None, name: None, said: None, foam: vec![], dry: 0.0 }
    }
}

/// Tells the hub that it is here, or that it went back to the bar
fn move_in(s: &Panel, home: bool) {
    if pet::now().home != home {
        pet::change(|p| p.home = home);
        s.hub.restyle();
    }
}

pub fn open(s: &mut Panel, clock: f64) {
    (s.care.game, s.care.name, s.care.said) = (None, None, None);
    s.care.foam.clear();
    s.care.bunny.follow(pet::now().look(), clock);
    // Glad to see somebody
    s.care.bunny.pet(clock);
    move_in(s, true);
}

/// Whoever leaves in the middle of a game keeps what was caught
pub fn close(s: &mut Panel) {
    if let Some(g) = s.care.game.take().filter(|g| g.stage == Stage::Running) {
        pet::change(|p| p.played(g.score(), g.carrots));
    }
    s.care.name = None;
    move_in(s, false);
}

/// `shown`: the panel is open. Whether there is something else to draw
pub fn poll(s: &mut Panel, shown: bool, clock: f64, tx: &mut Tx) -> bool {
    let here = s.kind == Kind::Pet && shown;
    if !here {
        // However it was closed
        move_in(s, false);
        return false;
    }
    let mut draw = false;
    let c = &mut s.care;
    if let Some(g) = &mut c.game {
        let running = g.stage == Stage::Running;
        let (due, ended) = g.poll(clock);
        if ended {
            g.record = pet::change(|p| p.played(g.score(), g.carrots));
        }
        due.into_iter().for_each(|due| tx.wake_at(due));
        if running {
            // Springs would leave the stones behind
            tx.instant();
        }
        if ended {
            s.hub.restyle();
        }
        return running;
    }
    c.bunny.follow(pet::now().look(), clock);
    let meal = c.bunny.meal();
    if let Some(due) = c.bunny.poll(clock) {
        tx.wake_at(due);
    }
    draw |= meal != c.bunny.meal();
    if c.said.take_if(|w| clock >= w.1).is_some() {
        draw = true;
    }
    if !c.foam.is_empty() && clock >= c.dry {
        c.foam.clear();
        draw = true;
    }
    draw
}

fn say(s: &mut Panel, what: &'static str, tx: &mut Tx) {
    let until = tx.clock() + SAID;
    s.care.said = Some((what, until));
    tx.wake_at(until);
}

fn lather(c: &mut Care, x: f32, tx: &mut Tx) {
    let ms = |n: usize| Duration::from_millis(900 + n as u64 * 137 % 700);
    c.foam = (0..FOAM).map(|i| {
        let part = |by: usize, of: usize| (i * by % of) as f32 / of as f32;
        let size = 7.0 + 13.0 * part(5, 7);
        Bubble {
            at: (x - 52.0 + 104.0 * part(5, FOAM - 1) - size / 2.0, 8.0 + 62.0 * part(3, 5)),
            size,
            slide: Tween::linear([0.0, 0.0], [10.0 * (part(7, 5) - 0.5), -34.0 - 40.0 * part(3, 8)], ms(i)),
            fade: Tween::linear(1.0, 0.0, ms(i)),
        }
    }).collect();
    c.dry = tx.clock() + 1.7;
    tx.wake_at(c.dry);
}

fn act(s: &mut Panel, what: Do, tx: &mut Tx) {
    let clock = tx.clock();
    save_name(s, tx);
    // What was going on first. One meal at a time
    if matches!(what, Do::Hay | Do::Carrot) && s.care.bunny.meal().is_some() {
        return;
    }
    let done: Answer = pet::change(|p| match what {
        Do::Hay => p.eat(Food::Hay),
        Do::Carrot => p.eat(Food::Carrot),
        Do::Bath => p.wash(),
        Do::Bed => p.bed(),
        Do::Cure => p.heal(),
        Do::Play => p.can_play(),
    });
    if let Err(why) = done {
        return say(s, why, tx);
    }
    s.care.said = None;
    let bunny = &mut s.care.bunny;
    match what {
        Do::Hay => bunny.feed(Food::Hay, clock),
        Do::Carrot => bunny.feed(Food::Carrot, clock),
        Do::Bath => {
            bunny.wash(clock);
            let x = bunny.pose().x;
            lather(&mut s.care, x, tx);
        }
        Do::Bed => {}
        Do::Cure => bunny.pet(clock),
        Do::Play => play(s, tx),
    }
    s.hub.restyle();
    tx.request_poll();
}

fn play(s: &mut Panel, tx: &mut Tx) {
    // Another one each time
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos());
    s.care.game = Some(Game::new(seed, tx.clock()));
    // The buttons go away, and the panel gets smaller
    animate(tx);
}

/// The one thing to do in the game
fn jump(s: &mut Panel, tx: &mut Tx) {
    let clock = tx.clock();
    let Some(g) = &mut s.care.game else { return };
    if g.can_restart(clock) {
        return again(s, tx);
    }
    g.jump(clock);
    tx.request_poll();
}

fn again(s: &mut Panel, tx: &mut Tx) {
    match pet::now().can_play() {
        Ok(()) => {
            play(s, tx);
            jump(s, tx);
        }
        // It says why at home
        Err(why) => {
            home(s, tx);
            say(s, why, tx);
        }
    }
}

fn home(s: &mut Panel, tx: &mut Tx) {
    if let Some(g) = s.care.game.take().filter(|g| g.stage == Stage::Running) {
        pet::change(|p| p.played(g.score(), g.carrots));
    }
    animate(tx);
    tx.request_poll();
}

fn save_name(s: &mut Panel, _: &mut Tx) {
    if let Some(name) = s.care.name.take() {
        pet::change(|p| p.call(&name.text));
    }
}

/// `Escape` only closes the panel when there is nothing else to leave
pub fn on_key(s: &mut Panel, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.care.name.is_some() {
        if ev.key == Key::Escape {
            s.care.name = None;
            return true;
        }
        return false;
    }
    if s.care.game.is_some() {
        match &ev.key {
            Key::Escape => home(s, tx),
            Key::Up | Key::Enter => jump(s, tx),
            Key::Text(t) if t == " " => jump(s, tx),
            _ => return false,
        }
        return true;
    }
    let n = DOES.len();
    match &ev.key {
        Key::Right | Key::Tab => s.picked = (s.picked + 1) % n,
        Key::Left => s.picked = (s.picked + n - 1) % n,
        Key::Up | Key::Down => s.picked = (s.picked + WIDE) % n,
        Key::Enter => act(s, DOES[s.picked.min(n - 1)], tx),
        Key::Text(t) if t == " " => act(s, DOES[s.picked.min(n - 1)], tx),
        _ => return false,
    }
    true
}

fn rename(s: &mut Panel, tx: &mut Tx) {
    let mut name = TextEdit::new(pet::now().called());
    name.focused = true;
    let end = name.text.len();
    name.set_selection(0, end);
    s.care.name = Some(name);
    tx.focus("pet-name", false);
}

fn top(s: &Panel, p: &Pet) -> El {
    let name = match &s.care.name {
        Some(edit) => row().w(0.0).grow(1.0).h(26.0).px(8.0).center_y().radius(radius() * 0.4).border(1.0, line()).fill(raised())
            .child(text_input(edit, sized(STRONG)).key("pet-name").label(tr("Nome", "Name")).single_line().w_full().color(ink()).caret_color(accent())
                .on_edit(|s: &mut Panel| s.care.name.get_or_insert_with(|| TextEdit::new("")))
                // By itself it would only lose the focus
                .on_input_key(|s: &mut Panel, ev: &KeyEvent, _: &mut Tx| ev.key == Key::Escape && s.care.name.take().is_some())
                .on_submit(save_name)),
        None => row().w(0.0).grow(1.0).h(26.0).child(row().key("pet-rename").role("button").label(tr("Mudar o nome", "Rename")).h(26.0).px(8.0).center_y().radius(radius() * 0.4).hover_fill(raised())
            .on_press(rename).child(t(p.called(), STRONG, ink()))),
    };
    // How much care it had, of what it takes to grow
    let next = AGES.get(p.age() + 1).map_or(String::new(), |a| format!(" {}/{}", p.care, a.1));
    row().w_full().h(26.0).gap(10.0).center_y().child(at_once(name)).child(t(tr!("{}{next} · dia {}", "{}{next} · day {}", AGES[p.age()].0.now(), p.day()), SMALL, faint()))
}

/// What is on the floor, with its middle at `x`. In the bar it is a button too
pub fn dropping(size: f32) -> El {
    icon(&MESS, size).color(rune::Color::srgb(crate::colors::legible(0x8a5a34, crate::themes::now().bg, 2.0)))
}

pub fn dish(what: Food, left: u8, size: f32) -> El {
    let size = size * (0.4 + 0.15 * left as f32);
    match what {
        Food::Hay => icon(&HAY, size).color(rune::Color::srgb(0xe0b84c)),
        Food::Carrot => icon(&CARROT, size).color(carrot()),
    }
}

/// Of a place in `Pet::mess`, in a room that is `wide`
pub fn place(at: u8, wide: f32) -> f32 {
    at as f32 / 255.0 * wide
}

fn room(s: &Panel, p: &Pet, still: bool) -> El {
    let (wide, high) = hop::FIELD;
    let mut out = at_once(el().key("room")).w_full().h(high).radius(radius() * 0.6).clip_rounded(radius() * 0.6).border(1.0, line()).fill(panel());
    if let Some(g) = &s.care.game {
        // Down, and not when it is let go: a game can't wait
        out = out.role("button").label(tr("Pular", "Jump")).on_pressing_change(|s: &mut Panel, on, tx| if on { jump(s, tx) }).on_press(|_: &mut Panel| {}).child(g.view(p.age()));
        let words = |text: String, about: String| col().w_full().absolute(0.0, 38.0).center().gap(6.0).child(t(text, STRONG, ink())).child(t(about, SMALL, muted()));
        return match g.stage {
            Stage::Ready => out.child(words(tr("Pule os metais, pegue as cenouras", "Jump over the metal, grab the carrots").into(), tr("espaço, ↑ ou clique", "space, ↑ or click").into())),
            Stage::Over if g.record => out.child(words(tr!("Novo recorde: {}!", "New record: {}!", g.score()), tr("espaço joga de novo", "space plays again").into())),
            Stage::Over => out.child(words(tr!("Fez {}", "Score: {}", g.score()), tr("espaço joga de novo", "space plays again").into())),
            Stage::Running => out,
        };
    }
    let ground = high - TALL - FLOOR;
    out = out.child(el().absolute(0.0, high - FLOOR - 16.0).size(wide, FLOOR + 16.0).fill(raised()));
    if p.asleep {
        out = out.child(el().absolute(wide - 52.0, 18.0).child(icon(&MOON, 26.0).color(muted())));
    }
    // Under it, as it may walk over them
    let step = high - FLOOR - 4.0;
    out = out.child(el().key("pet").role("button").label(tr!("Fazer carinho em {}", "Pet {}", p.called())).absolute(0.0, ground).size(wide, TALL)
        .on_pointer_move_local(|s: &mut Panel, e: PointerEvent, tx: &mut Tx| s.care.bunny.call(e.x, tx.clock()))
        .on_press(|s: &mut Panel, tx: &mut Tx| {
            pet::change(Pet::stroke);
            s.care.bunny.pet(tx.clock());
            s.hub.restyle();
            tx.request_poll();
        })
        .child(s.care.bunny.view(still)));
    for &at in &p.mess {
        out = out.child(pops(el().key(format!("mess-{at}")).role("button").label(tr("Limpar", "Clean up")).absolute(place(at, wide) - 14.0, step - 22.0).size(28.0, 28.0).center().press_scale(0.8)
            .on_press(move |s: &mut Panel, tx: &mut Tx| {
                pet::change(|p| p.sweep(at));
                s.hub.restyle();
                animate(tx);
            })
            .child(dropping(18.0))));
    }
    if let Some((what, x, left)) = s.care.bunny.meal() {
        out = out.child(at_once(row().key("meal")).absolute(x - 16.0, step - 30.0).size(32.0, 32.0).center().child(dish(what, left, 32.0)));
    }
    let foam = s.care.foam.iter().filter(|_| !still).map(|b| {
        at_once(el()).absolute(b.at.0, ground + TALL - b.at.1 - b.size).size(b.size, b.size).radius(b.size / 2.0).fill(rune::Color::WHITE.alpha(0.5)).border(1.0, rune::Color::WHITE.alpha(0.8)).live_opacity(&b.fade).live_offset(&b.slide)
    });
    out.children(foam.collect::<Vec<_>>())
}

/// Too little changes its color, like in the rings of the bar
fn state(name: Tr, share: f32) -> El {
    let low = share < LOW;
    let bar = row().w_full().h(4.0).radius(2.0).fill(line())
        .child(el().h(4.0).w(0.0).grow(share.max(0.0001)).radius(2.0).fill(if low { accent() } else { ink() })).child(el().h(4.0).w(0.0).grow((1.0 - share).max(0.0001)));
    col().key(format!("state-{}", name.0)).w(0.0).grow(1.0).gap(6.0)
        .child(row().w_full().child(t(name.now(), SMALL, if low { ink() } else { muted() }).grow(1.0)).child(t(format!("{:.0}%", share * 100.0), SMALL, if low { accent() } else { faint() })))
        .child(bar)
}

fn does(s: &Panel, p: &Pet, i: usize) -> El {
    let what = DOES[i];
    let (sign, name): (&'static Icon, String) = match what {
        Do::Hay => (&HAY, tr("Feno", "Hay").into()),
        Do::Carrot => (&CARROT, tr!("Cenoura {}", "Carrot {}", p.carrots)),
        Do::Bath => (&DROP, tr("Banho", "Bath").into()),
        Do::Bed => (&MOON, if p.asleep { tr("Acordar", "Wake up") } else { tr("Dormir", "Sleep") }.into()),
        Do::Cure => (&CURE, tr("Remédio", "Medicine").into()),
        Do::Play => (&BALL, tr("Jogar", "Play").into()),
    };
    let fits = match what {
        Do::Hay => p.can_eat(Food::Hay).is_ok(),
        Do::Carrot => p.can_eat(Food::Carrot).is_ok(),
        Do::Bath => !p.asleep && p.clean <= 0.95,
        Do::Bed => p.asleep || p.energy <= 0.9,
        Do::Cure => p.sick,
        Do::Play => p.can_play().is_ok(),
    };
    let out = at_once(col().key(format!("do-{what:?}"))).role("button").label(name.clone()).w(0.0).grow(1.0).h(58.0).center().gap(6.0).radius(radius() * 0.6).press_scale(0.96)
        .border(1.0, if s.picked == i { muted() } else { line() }).hover_fill(hover())
        .on_press(move |s: &mut Panel, tx: &mut Tx| {
            s.picked = i;
            act(s, what, tx);
        });
    // It can still be pressed, and then it says why not
    out.child(icon(sign, 18.0).color(if fits { accent() } else { faint() })).child(t(name, SMALL, if fits { ink() } else { faint() }))
}

pub fn view(s: &Panel, still: bool) -> El {
    let p = pet::now();
    let mut out = at_once(col().key("care")).w_full().padding(12.0).gap(12.0).child(top(s, &p)).child(room(s, &p, still));
    if let Some(g) = &s.care.game {
        let count = row().gap(6.0).center_y().child(icon(&CARROT, 14.0).color(carrot())).child(t(g.carrots.to_string(), STRONG, ink()));
        return out.child(row().key("game-bar").w_full().h(28.0).gap(14.0).center_y().instant_changes()
            .child(t(g.score().to_string(), STRONG, ink()).min_w(34.0)).child(count).child(t(tr!("recorde {}", "best {}", p.best), SMALL, faint()).grow(1.0))
            .child(button("game-home", tr("Voltar", "Back"), false, home)));
    }
    let says = s.care.said.map_or(p.says(), |w| w.0);
    out = out.child(row().w_full().h(18.0).center().child(t(says, BODY, if s.care.said.is_some() { accent() } else { muted() })));
    let two = |a: El, b: El| row().w_full().gap(18.0).child(a).child(b);
    out = out.child(col().w_full().px(4.0).gap(12.0).child(two(state(Tr("Barriga", "Tummy"), p.food), state(Tr("Alegria", "Joy"), p.joy))).child(two(state(Tr("Energia", "Energy"), p.energy), state(Tr("Limpeza", "Clean"), p.clean))));
    let line = |first: usize| row().w_full().gap(8.0).children((first..first + WIDE).map(|i| does(s, &p, i)).collect::<Vec<_>>());
    out.child(col().w_full().gap(8.0).child(line(0)).child(line(WIDE)))
}

/// For the pictures
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut Panel, f: impl FnOnce(&mut Pet)) {
    pet::change(f);
    s.kind = Kind::Pet;
    s.care.bunny.follow(pet::now().look(), 0.0);
    // Asleep it has had the time to lie down
    for clock in [0.0, 1.0, 2.0] {
        if clock == 0.0 || pet::now().asleep {
            s.care.bunny.poll(clock);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::film::at;
    use rune::Runtime;

    fn frames(rt: &mut Runtime<Panel>, seconds: f64) {
        for _ in 0..(seconds * 60.0) as usize {
            rt.frame(1.0 / 60.0);
        }
    }

    fn press(rt: &mut Runtime<Panel>, key: &str) {
        let r = at(rt, key).unwrap_or_else(|| panic!("no {key}"));
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(x, y);
        frames(rt, 0.3);
    }

    fn key(rt: &mut Runtime<Panel>, key: Key) {
        rt.key(KeyEvent { key, mods: Default::default() });
        rt.frame(1.0 / 60.0);
    }

    fn care(f: impl FnOnce(&mut Pet)) -> Runtime<Panel> {
        let mut rt = crate::panel::tests::panel(Kind::Pet);
        rt.update(|s, _| pretend(s, f));
        frames(&mut rt, 0.3);
        rt
    }

    #[test]
    fn it_is_taken_care_of_with_the_mouse() {
        let mut rt = care(|p| (p.food, p.clean, p.joy, p.energy, p.mess, p.sick) = (0.1, 0.1, 0.1, 0.5, vec![120], true));
        press(&mut rt, "do-Cure");
        assert!(!pet::now().sick);
        press(&mut rt, "do-Carrot");
        assert_eq!(pet::now().carrots, 2);
        assert!(at(&rt, "meal").is_some());
        // It is still eating this one
        press(&mut rt, "do-Carrot");
        assert_eq!(pet::now().carrots, 2);
        frames(&mut rt, 6.0);
        assert!(at(&rt, "meal").is_none());
        press(&mut rt, "do-Bath");
        assert!(pet::now().clean == 1.0 && !rt.state.care.foam.is_empty());
        frames(&mut rt, 2.0);
        assert!(rt.state.care.foam.is_empty());
        press(&mut rt, "mess-120");
        assert!(pet::now().mess.is_empty() && at(&rt, "mess-120").is_none());
        let joy = pet::now().joy;
        press(&mut rt, "pet");
        assert!(pet::now().joy > joy);
        // In bed there is nothing else to do, and it says why
        press(&mut rt, "do-Bed");
        press(&mut rt, "do-Hay");
        assert!(pet::now().asleep && rt.state.care.said.is_some_and(|w| w.0 == "Está dormindo"));
        frames(&mut rt, SAID + 0.2);
        assert!(rt.state.care.said.is_none());
        let r = at(&rt, "care").unwrap();
        assert!(r[1] + r[3] < crate::panel::SIZE.1, "{r:?}");
    }

    #[test]
    fn the_game_pays_with_carrots() {
        let mut rt = care(|p| p.joy = 0.2);
        // The last of them, with the arrows
        key(&mut rt, Key::Left);
        key(&mut rt, Key::Enter);
        assert!(rt.state.care.game.as_ref().is_some_and(|g| g.stage == Stage::Ready));
        key(&mut rt, Key::Text(" ".into()));
        assert!(rt.state.care.game.as_ref().is_some_and(|g| g.stage == Stage::Running));
        rt.state.care.game.as_mut().unwrap().carrots = 5;
        frames(&mut rt, 12.0);
        let g = rt.state.care.game.as_ref().unwrap();
        assert!(g.stage == Stage::Over && g.record, "nobody jumped");
        let p = pet::now();
        assert!(p.carrots >= 8 && p.joy > 0.25 && p.best == g.score() && p.best > 0, "{p:?}");
        // Paid once, and another one starts
        key(&mut rt, Key::Text(" ".into()));
        assert!(rt.state.care.game.as_ref().is_some_and(|g| g.stage == Stage::Running && g.score() == 0));
        assert_eq!(pet::now().carrots, p.carrots);
        // The mouse jumps when it goes down
        rt.update(play);
        let r = at(&rt, "room").unwrap();
        rt.pointer_move(r[0] + 50.0, r[1] + 50.0);
        rt.pointer_down(r[0] + 50.0, r[1] + 50.0);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.care.game.as_ref().is_some_and(|g| g.stage == Stage::Running));
        rt.pointer_up(r[0] + 50.0, r[1] + 50.0);
        // Who leaves keeps the carrots
        rt.state.care.game.as_mut().unwrap().carrots = 2;
        key(&mut rt, Key::Escape);
        assert!(rt.state.care.game.is_none() && pet::now().carrots == p.carrots + 2);
        // Too tired for another
        pet::change(|p| p.energy = 0.05);
        frames(&mut rt, 0.3);
        press(&mut rt, "do-Play");
        assert!(rt.state.care.game.is_none() && rt.state.care.said.is_some());
    }

    #[test]
    fn it_has_a_name() {
        let mut rt = care(|_| {});
        press(&mut rt, "pet-rename");
        // What is typed takes the place of the old one, also a space
        for c in ["T", "i", "m", " ", "M"] {
            key(&mut rt, Key::Text(c.into()));
        }
        key(&mut rt, Key::Enter);
        assert_eq!(pet::now().name, "Tim M");
        press(&mut rt, "pet-rename");
        key(&mut rt, Key::Text("x".into()));
        key(&mut rt, Key::Escape);
        assert!(rt.state.care.name.is_none() && pet::now().name == "Tim M");
    }
}
