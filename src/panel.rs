//! The small panel that opens under the bar: the mixer, or the ways to leave the computer. The
//! settings open in it too, in the middle of the screen.
use crate::lang::{self, Tr, tr};
use crate::frost::{self, Place};
use crate::hub::Hub;
use crate::look::*;
use crate::metal::{Flow, metal, rippled};
use crate::mixer::{ALL, Line, Mixer};
use crate::settings::{self, Settings};
use crate::sp::{self, Login, Setup, Spotify};
use crate::themes::THEMES;
use crate::update::{self, State};
use crate::{care, colors, dock, fonts, keys, privacy, quick, shortcuts, sys, tasks};
use rune::{Align, AppHandle, Color, Cx, DisplayTarget, Drag, El, Key, KeyEvent, OverlayPlacement, Phase, ScreenEdge, SecretInput, Tx, Waker, WheelEvent, col, el, icon, row, secret_input};
use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const SIZE: (f32, f32) = (340.0, 684.0);
/// Programs that fit in it
const MOST: usize = 9;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Mixer,
    Power,
    Settings,
    Quick,
    /// The home of the bunny
    Pet,
    /// Who uses the microphone and the camera
    Privacy,
    /// What each open program uses
    Programs(tasks::By),
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Lock,
    Sleep,
    Hibernate,
    LogOff,
    Restart,
    TurnOff,
}

/// What each one is, and whether it closes programs: those ask again
static WAYS: [(Way, &rune::Icon, Tr, bool); 6] = [
    (Way::Lock, &LOCK, Tr("Bloquear", "Lock"), false),
    (Way::Sleep, &MOON, Tr("Suspender", "Sleep"), false),
    (Way::Hibernate, &SNOW, Tr("Hibernar", "Hibernate"), false),
    (Way::LogOff, &LEAVE, Tr("Sair da conta", "Sign out"), true),
    (Way::Restart, &AGAIN, Tr("Reiniciar", "Restart"), true),
    (Way::TurnOff, &POWER, Tr("Desligar", "Shut down"), true),
];

/// The rows of the settings
#[derive(Clone, Copy)]
enum Set {
    Accent,
    Theme,
    Bar,
    Font,
    /// Name, unit, limits, step of the keys, and the number it changes
    Number(Tr, &'static str, (u32, u32), u32, fn(&mut Settings) -> &mut u32),
    Switch(Tr, fn(&mut Settings) -> &mut bool),
    /// Name, what there is to choose from, and the one it changes
    Choice(Tr, &'static [Tr], fn(&mut Settings) -> &mut usize),
    /// Which version this is, and the way to the next one
    Update,
    /// The shortcuts, which are in a file of their own
    Keys,
    /// What it needs to play: this one is not in the files of the settings
    Spotify,
}

/// These change every program, through `appearance.ps1`. The others are only of Metal
const SHARED: [usize; 4] = [0, WINDOWS + 1, WINDOWS + 2, WINDOWS + 3];
/// The first row of each page. The arrows go from one page to the other by themselves
pub const FONT: usize = 3;
pub const WINDOWS: usize = 5;
pub const GENERAL: usize = 9;
pub const UPDATE: usize = 20;
pub const DOCK: usize = 21;
pub const KEYS: usize = 26;
pub const SPOTIFY: usize = 27;
const PAGES: [(Tr, usize); 7] = [
    (Tr("Cores", "Colors"), 0), (Tr("Letra", "Text"), FONT), (Tr("Janelas", "Windows"), WINDOWS), (Tr("Geral", "General"), GENERAL),
    (Tr::same("Dock"), DOCK), (Tr("Atalhos", "Keys"), KEYS), (Tr::same("Spotify"), SPOTIFY),
];
/// The last page is only for who has the player
fn pages() -> &'static [(Tr, usize)] {
    &PAGES[..PAGES.len() - !sp::there() as usize]
}
fn sets() -> usize {
    if sp::there() { SETS.len() } else { SPOTIFY }
}
static SETS: [Set; 28] = [
    Set::Accent,
    Set::Theme,
    Set::Bar,
    Set::Font,
    Set::Number(Tr("Tamanho da letra", "Text size"), "%", settings::TEXT, 5, |s| &mut s.text),
    Set::Switch(Tr("Organizar as janelas", "Arrange the windows"), |s| &mut s.tiles),
    Set::Number(Tr("Cantos", "Corners"), "px", settings::RADIUS, 1, |s| &mut s.radius),
    Set::Number(Tr("Espaço entre janelas", "Space between windows"), "px", settings::GAP, 1, |s| &mut s.gap),
    Set::Number(Tr("Opacidade sem foco", "Opacity without focus"), "%", settings::DIM, 5, |s| &mut s.dim),
    Set::Choice(Tr::same("Idioma / Language"), &lang::LANGUAGES, |s| &mut s.language),
    Set::Switch(Tr("Coelhinho", "Bunny"), |s| &mut s.bunny),
    Set::Switch(Tr("Metal em movimento", "Moving metal"), |s| &mut s.flow),
    Set::Switch(Tr("Números do computador", "Computer stats"), |s| &mut s.numbers),
    Set::Switch(Tr("Ilha", "Island"), |s| &mut s.island),
    Set::Switch(Tr("Letras das músicas", "Song lyrics"), |s| &mut s.lyrics),
    Set::Switch(Tr("Notificações", "Notifications"), |s| &mut s.toasts),
    Set::Switch(Tr("Microfone e câmera em uso", "Microphone and camera in use"), |s| &mut s.privacy),
    Set::Switch(Tr("Medir a internet (ping)", "Measure the internet (ping)"), |s| &mut s.ping),
    Set::Switch(Tr("Histórico do que é copiado", "History of what is copied"), |s| &mut s.copies),
    Set::Switch(Tr("Atualizar sozinho", "Update by itself"), |s| &mut s.updates),
    Set::Update,
    Set::Choice(Tr("Posição", "Position"), &settings::SIDES, |s| &mut s.dock.side),
    Set::Number(Tr("Tamanho dos ícones", "Icon size"), "px", settings::SIZE, 2, |s| &mut s.dock.size),
    Set::Number(Tr("Ampliação sob o mouse", "Zoom under the mouse"), "%", settings::ZOOM, 10, |s| &mut s.dock.zoom),
    Set::Switch(Tr("Esconder sozinha", "Hide by itself"), |s| &mut s.dock.hide),
    Set::Switch(Tr("Lixeira", "Recycle Bin"), |s| &mut s.dock.trash),
    Set::Keys,
    Set::Spotify,
];

pub struct Panel {
    pub hub: Arc<Hub>,
    pub mixer: Arc<Mixer>,
    pub sp: Arc<Spotify>,
    /// The key of Soloist while it is typed. Never shown, copied or written by Metal
    pub key: SecretInput,
    pub keys: shortcuts::Page,
    pub care: care::Care,
    pub tasks: tasks::Page,
    /// The address of this computer, in the quick panel
    pub copied: bool,
    pub flow: Flow,
    pub me: Option<AppHandle<Panel>>,
    pub kind: Kind,
    pub picked: usize,
    /// Of the fonts that are on the list
    pub first: usize,
    pub sure: bool,
    pub can_hibernate: bool,
    pub closed: Instant,
    pub seen: u64,
    pub entrance: Option<Entrance>,
}

pub fn setup(s: &mut Panel, waker: Waker) {
    s.mixer.listen(waker.clone());
    s.sp.listen(waker.clone());
    s.tasks.watch.listen(waker.clone());
    update::listen(waker.clone());
    s.hub.listen(waker);
}

pub fn poll(s: &mut Panel, clock: f64, tx: &mut Tx) -> bool {
    let version = s.mixer.version() + s.hub.icons_ready() + settings::version() + s.sp.version() + keys::version() + update::version() + if matches!(s.kind, Kind::Quick | Kind::Pet | Kind::Privacy | Kind::Programs(_)) { s.hub.version() } else { 0 };
    // Without a screen it is as if it was always open
    let shown = s.me.as_ref().map_or(cfg!(test), |m| m.is_visible());
    let moved = care::poll(s, shown, clock, tx);
    let news = std::mem::replace(&mut s.seen, version) != version && shown && s.kind != Kind::Power;
    let counted = matches!(s.kind, Kind::Programs(_)) && s.tasks.follow() && shown;
    moved || news || counted
}

pub fn toggle(s: &mut Panel, tx: &mut Tx, kind: Kind) {
    let Some(me) = s.me.clone() else { return };
    // A click on the bar takes the focus, which has just closed it
    let open = me.is_visible() || s.closed.elapsed() < Duration::from_millis(200);
    if open && s.kind == kind {
        return tx.close_window();
    }
    // Whoever went to the browser for the key comes back to where it is pasted
    let back = kind == Kind::Settings && s.kind == kind && s.picked == SPOTIFY;
    (s.kind, s.picked, s.sure) = (kind, if back { SPOTIFY } else { 0 }, false);
    s.copied = false;
    if kind == Kind::Quick {
        crate::net::tell(crate::net::Order::Look);
    }
    s.keys.close();
    s.tasks.close();
    show_font(s);
    if kind == Kind::Pet { care::open(s, tx.clock()) } else { care::close(s) }
    match kind {
        Kind::Mixer | Kind::Quick => s.mixer.open(),
        Kind::Power => s.can_hibernate = sys::can_hibernate(),
        Kind::Settings | Kind::Pet | Kind::Privacy => {}
        Kind::Programs(by) => s.tasks.open(&s.hub, by),
    }
    if kind != Kind::Settings {
        frost::shoot(Place::Corner); // The settings come after the spotlight, which already did
    }
    s.flow.stir();
    s.entrance = Some(Entrance::new());
    // Rune measures from the whole screen, bar and dock included
    let place = match kind {
        // Where the spotlight was
        Kind::Settings => OverlayPlacement::Edge { edge: ScreenEdge::Top, margin: MIDDLE, align: Align::Center, inset: 0.0 },
        _ => OverlayPlacement::Edge { edge: ScreenEdge::Top, margin: BAR + 8.0, align: Align::End, inset: crate::place::right() + 8.0 },
    };
    me.place(DisplayTarget::UnderPointer, place);
    me.open();
}

/// From the bar, to where it tells why the new version is not here
pub fn show_update(s: &mut Panel, tx: &mut Tx) {
    toggle(s, tx, Kind::Settings);
    s.picked = UPDATE;
}

pub fn on_focus(s: &mut Panel, focused: bool, tx: &mut Tx) {
    if !focused {
        s.closed = Instant::now();
        s.key.clear_and_hide();
        s.keys.close();
        s.mixer.close();
        s.tasks.close();
        care::close(s);
        tx.close_window();
    }
}

fn ways(s: &Panel) -> impl Iterator<Item = &'static (Way, &'static rune::Icon, Tr, bool)> {
    let hibernate = s.can_hibernate;
    WAYS.iter().filter(move |w| w.0 != Way::Hibernate || hibernate)
}

/// Whether it is time to do it. What closes programs only counts the second time
fn confirm(s: &mut Panel, i: usize, asks: bool) -> bool {
    if asks && !(s.sure && s.picked == i) {
        (s.picked, s.sure) = (i, true);
        return false;
    }
    true
}

fn leave(s: &mut Panel, i: usize, tx: &mut Tx) {
    let Some(&(way, _, _, asks)) = ways(s).nth(i) else { return };
    if !confirm(s, i, asks) {
        return;
    }
    tx.close_window();
    match way {
        Way::Lock => sys::lock(),
        Way::Sleep => sys::suspend(false),
        Way::Hibernate => sys::suspend(true),
        Way::LogOff => sys::shutdown(&["/l"]),
        Way::Restart => sys::shutdown(&["/r", "/t", "0"]),
        Way::TurnOff => sys::shutdown(&["/s", "/t", "0"]),
    }
}

pub fn on_key(s: &mut Panel, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.kind == Kind::Pet && care::on_key(s, ev, tx) {
        return true;
    }
    if ev.key == Key::Escape {
        tx.close_window();
        return true;
    }
    match s.kind {
        Kind::Power => {
            let n = ways(s).count();
            match ev.key {
                Key::Down | Key::Tab => (s.picked, s.sure) = ((s.picked + 1) % n, false),
                Key::Up => (s.picked, s.sure) = ((s.picked + n - 1) % n, false),
                Key::Enter => leave(s, s.picked, tx),
                _ => return false,
            }
        }
        Kind::Mixer => {
            let lines = s.mixer.lines();
            let n = lines.len().clamp(1, MOST + 1);
            let Some(line) = lines.get(s.picked.min(n - 1)) else { return false };
            match ev.key {
                Key::Down | Key::Tab => s.picked = (s.picked + 1) % n,
                Key::Up => s.picked = (s.picked + n - 1) % n,
                Key::Left => s.mixer.set_volume(&line.key, line.volume - 0.05),
                Key::Right => s.mixer.set_volume(&line.key, line.volume + 0.05),
                Key::Enter => s.mixer.toggle_mute(&line.key),
                _ => return false,
            }
        }
        Kind::Quick => match ev.key {
            Key::Left | Key::Right => {
                let Some(l) = s.mixer.lines().into_iter().find(|l| l.key == ALL) else { return false };
                s.mixer.set_volume(ALL, l.volume + if ev.key == Key::Left { -0.05 } else { 0.05 });
            }
            _ => return false,
        },
        Kind::Pet | Kind::Privacy => return false,
        Kind::Programs(_) => return tasks::on_key(s, ev, tx),
        Kind::Settings => {
            let n = sets();
            s.keys.close();
            match ev.key {
                Key::Down | Key::Tab => s.picked = (s.picked + 1) % n,
                Key::Up => s.picked = (s.picked + n - 1) % n,
                Key::Left | Key::Right => {
                    step(SETS[s.picked], if ev.key == Key::Left { -1 } else { 1 });
                    show_font(s);
                }
                Key::Enter if matches!(SETS[s.picked], Set::Switch(..)) => step(SETS[s.picked], 0),
                Key::Enter if matches!(SETS[s.picked], Set::Update) => update::press(),
                _ => return false,
            }
        }
    }
    true
}

/// A color that is not one of these goes to the first
fn next(all: &[(Tr, u32)], now: u32, by: i32) -> u32 {
    let at = all.iter().position(|c| c.1 == now).map_or(0, |i| (i as i32 + by).rem_euclid(all.len() as i32));
    all[at as usize].1
}

/// Fonts on the list at a time
const FONTS: usize = 12;

/// The list goes to the font in use
fn show_font(s: &mut Panel) {
    let at = fonts::all().iter().position(|f| f.name == settings::now().font).unwrap_or(0);
    if at < s.first || at >= s.first + FONTS {
        s.first = at.saturating_sub(FONTS / 2);
    }
    s.first = s.first.min(fonts::all().len().saturating_sub(FONTS));
}

/// What the arrows do: `by` is -1 or 1. For a switch 0 is the other way
fn step(set: Set, by: i32) {
    settings::change(|s| match set {
        Set::Accent => s.accent = next(&settings::COLORS, s.accent, by),
        Set::Bar => s.bar = next(&settings::BARS, s.bar, by),
        Set::Font => {
            let all = fonts::all();
            let at = all.iter().position(|f| f.name == s.font).map_or(0, |i| (i as i32 + by).rem_euclid(all.len() as i32));
            s.font = all[at as usize].name;
        }
        Set::Theme => s.theme = (s.theme as i32 + by).rem_euclid(THEMES.len() as i32) as usize,
        Set::Number(_, _, (low, high), size, of) => {
            let v = of(s);
            *v = v.saturating_add_signed(by * size as i32).clamp(low, high);
        }
        Set::Choice(_, all, of) => {
            let v = of(s);
            *v = (*v as i32 + by).rem_euclid(all.len() as i32) as usize;
        }
        Set::Switch(_, of) => {
            let v = of(s);
            *v = if by == 0 { !*v } else { by > 0 };
        }
        Set::Update | Set::Keys | Set::Spotify => {}
    });
}

const KNOB: f32 = 12.0;

/// Drags and clicks anywhere on it. `share` and what it sets go from 0 to 1. `set` also gets
/// whether the drag has ended
pub fn slider<S: 'static>(key: &str, name: &str, share: f32, quiet: bool, fill: El, set: impl Fn(&mut S, f32, bool) + 'static) -> El {
    // Shares of what the knob leaves free, so it never goes out of the line
    let space = |share: f32| el().h_full().w(0.0).grow(share.max(0.0001));
    el().key(format!("slider-{key}")).role("slider").label(name.to_string()).w_full().h(20.0).hit()
        .on_drag(move |s: &mut S, d: &mut Drag, _: &mut Tx| set(s, ((d.x - KNOB / 2.0) / (d.w - KNOB).max(1.0)).clamp(0.0, 1.0), d.phase == Phase::Up))
        .child(el().pin(Some(0.0), Some(8.0), Some(0.0), None).h(4.0).radius(2.0).fill(line()))
        .child(row().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center_y()
            .child(space(share).center_y().child(fill.pin(Some(0.0), Some(8.0), Some(-KNOB / 2.0), None).h(4.0).radius(2.0)))
            .child(el().size(KNOB, KNOB).radius(KNOB / 2.0).fill(if quiet { muted() } else { ink() }))
            .child(space(1.0 - share)))
}

pub fn volume(s: &Panel, i: usize, l: &Line) -> El {
    let key = l.key.clone();
    let on = i == s.picked;
    let (slid, quiet) = (l.key.clone(), l.muted || l.volume == 0.0);
    let fill = if l.key == ALL && !quiet { metal(0.0) } else { el().fill(if quiet { faint() } else { accent() }) };
    let icon = match (l.key.as_str(), l.icon.is_empty()) {
        (ALL, _) => el().size(20.0, 20.0).child(metal(5.5).absolute(0.0, 0.0).size(20.0, 20.0).radius(10.0)),
        (_, true) => el().size(20.0, 20.0).center().child(t("♪", STRONG, accent())),
        _ => dock::picture(&s.hub, &l.icon, &l.name, 20.0),
    };
    let value = if l.muted { tr("mudo", "muted").into() } else { format!("{:.0}%", l.volume * 100.0) };
    let mute = el().key(format!("mute-{}", l.key)).role("button").label(tr!("Mudo: {}", "Mute: {}", l.name)).size(32.0, 32.0).radius(radius() * 0.5).center()
        .hover_fill(raised()).press_scale(0.94)
        .on_press(move |s: &mut Panel| s.mixer.toggle_mute(&key))
        .child(icon.opacity(if l.muted { 0.35 } else { 1.0 }));
    let words = row().w_full().gap(8.0)
        .child(t(l.name.clone(), BODY, if on { ink() } else { muted() }).min_w(0.0).grow(1.0).truncate())
        .child(t(value, SMALL, if l.muted { accent() } else { faint() }));
    at_once(row().key(format!("line-{}", l.key))).w_full().h(50.0).px(8.0).gap(10.0).center_y().child(mute)
        .child(col().grow(1.0).min_w(0.0).child(words).child(slider(&l.key, &l.name, l.volume, quiet, fill, move |s: &mut Panel, share, _| s.mixer.set_volume(&slid, share))))
}

fn mixer(s: &Panel) -> El {
    let lines = s.mixer.lines();
    let mut out = at_once(col().key("mixer")).w_full().padding(8.0);
    if lines.is_empty() {
        return out.child(row().h(50.0).px(8.0).center_y().child(t(tr("procurando o som...", "looking for the sound..."), BODY, faint())));
    }
    for (i, l) in lines.iter().take(MOST + 1).enumerate() {
        out = out.child(volume(s, i, l));
        if i == 0 && lines.len() > 1 {
            out = out.child(at_once(rule().key("rule")).mt(4.0).mb(4.0));
        }
    }
    out
}

fn power(s: &Panel) -> El {
    let rows = ways(s).enumerate().map(|(i, &(_, sign, name, asks))| {
        let name = name.now();
        let on = i == s.picked;
        let sure = on && s.sure;
        let mut out = at_once(row().key(format!("way-{i}"))).role("button").label(name).w_full().h(42.0).px(14.0).gap(12.0).center_y().radius(radius() * 0.6)
            .on_press(move |s: &mut Panel, tx: &mut Tx| leave(s, i, tx))
            .child(el().w(20.0).center().child(icon(sign, 16.0).color(if asks { accent() } else { muted() })))
            .child(t(name, STRONG, if on { ink() } else { muted() }).grow(1.0));
        if sure {
            out = out.child(t(tr("de novo confirma", "again to confirm"), SMALL, accent()));
        }
        if on { out.fill(raised()).child(metal(0.0).absolute(0.0, 11.0).size(3.0, 20.0).radius(1.5)) } else { out.hover_fill(hover()) }
    });
    at_once(col().key("power")).w_full().padding(6.0).children(rows.collect::<Vec<_>>())
}

/// Colors to choose from, in rows of 8. `of` is what they change
fn swatches(i: usize, what: &'static str, all: &'static [(Tr, u32)], now: u32, of: fn(&mut Settings) -> &mut u32) -> El {
    let one = move |&(name, color): &(Tr, u32)| {
        let on = color == now;
        let dot = el().size(16.0, 16.0).radius(8.0).border(1.0, line());
        let dot = if color == settings::OF_THEME {
            // Without a color of its own
            dot.fill(bg()).center().child(el().size(8.0, 1.5).radius(0.7).fill(muted()))
        } else {
            dot.fill(Color::srgb(color))
        };
        el().key(format!("{what}-{}", name.0)).role("button").label(name.now()).size(30.0, 26.0).center()
            .on_press(move |s: &mut Panel| {
                s.picked = i;
                settings::change(|s| *of(s) = color);
            })
            .child(el().size(24.0, 24.0).radius(12.0).center().border(1.5, if on { ink() } else { flat() }).press_scale(0.9).child(dot))
    };
    let line = |some: &'static [(Tr, u32)]| row().w_full().h(26.0).justify_between().children(some.iter().map(one).collect::<Vec<_>>());
    col().w_full().children(all.chunks(8).map(line).collect::<Vec<_>>())
}

/// The hue and the rest of a color. From the color alone the hue of a very light one would get lost
/// while it is dragged
fn hsl_of(color: u32) -> [f32; 3] {
    MIXED.get().filter(|m| m.0 == color).map_or_else(|| colors::to_hsl(color), |m| m.1)
}

thread_local!(static MIXED: Cell<Option<(u32, [f32; 3])>> = const { Cell::new(None) });

fn mixed(hsl: [f32; 3]) -> u32 {
    let color = colors::hsl(hsl);
    MIXED.set(Some((color, hsl)));
    color
}

/// A slider over the colors it gives. `None` when what is chosen is not one of them
fn rainbow(key: &'static str, name: &'static str, share: Option<f32>, at: impl Fn(f32) -> u32, set: impl Fn(&mut Panel, f32) + 'static) -> El {
    const STEPS: usize = 36;
    let bits = (0..STEPS).map(|n| el().h_full().w(0.0).grow(1.0).fill(Color::srgb(at((n as f32 + 0.5) / STEPS as f32))));
    let space = |share: f32| el().h_full().w(0.0).grow(share.max(0.0001));
    let track = el().pin(Some(0.0), Some(6.0), Some(0.0), None).h(8.0).clip_rounded(4.0).child(row().w_full().h_full().children(bits.collect::<Vec<_>>()));
    let out = el().key(format!("slider-{key}")).role("slider").label(name).w_full().h(20.0).hit()
        .on_drag(move |s: &mut Panel, d: &mut Drag, _: &mut Tx| set(s, ((d.x - KNOB / 2.0) / (d.w - KNOB).max(1.0)).clamp(0.0, 1.0)))
        .child(track);
    let Some(share) = share else { return out };
    out.child(row().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center_y()
        .child(space(share)).child(el().size(KNOB, KNOB).radius(KNOB / 2.0).border(2.0, ink()).fill(Color::srgb(at(share)))).child(space(1.0 - share)))
}

/// Accents are light, to be read over dark windows
const ACCENT: [f32; 2] = [1.0, 0.76];
/// How dark and how light the bar can be
const TONE: (f32, f32) = (0.06, 0.94);

fn hue(i: usize, now: u32) -> El {
    let share = settings::COLORS.iter().all(|c| c.1 != now).then(|| hsl_of(now)[0]);
    rainbow("matiz", tr("Matiz", "Hue"), share, |h| colors::hsl([h, ACCENT[0], ACCENT[1]]), move |s, h| {
        s.picked = i;
        settings::change(|s| s.accent = mixed([h.min(0.999), ACCENT[0], ACCENT[1]]));
    })
}

/// Any color for the bar: which one, and how light
fn bar_mixer(i: usize, now: u32) -> El {
    let own = now != settings::OF_THEME;
    let [h, s, l] = if own { hsl_of(now) } else { [0.92, 0.7, 0.75] };
    // From gray there would be no way out
    let s = if s < 0.15 { 0.7 } else { s };
    let change = move |s: &mut Panel, hsl: [f32; 3]| {
        s.picked = i;
        settings::change(|s| s.bar = mixed(hsl));
    };
    let light = l.clamp(TONE.0, TONE.1);
    let tone = |t: f32| TONE.0 + t * (TONE.1 - TONE.0);
    col().w_full()
        .child(rainbow("barra-matiz", tr("Matiz da barra", "Hue of the bar"), own.then_some(h), move |h| colors::hsl([h, 0.75, 0.6]), move |p, h| change(p, [h.min(0.999), s, light])))
        .child(rainbow("barra-tom", tr("Tom da barra", "Shade of the bar"), own.then(|| (light - TONE.0) / (TONE.1 - TONE.0)), move |t| colors::hsl([h, s, tone(t)]), move |p, t| change(p, [h, s, tone(t)])))
}

/// Each one written with itself. Only the ones on the list are asked from Windows
fn font_list(s: &Panel, i: usize, now: &str) -> El {
    let all = fonts::all();
    let one = |f: &'static fonts::Face| {
        let on = f.name == now;
        let family = if f.name == fonts::OWN { rune::Family::Mono } else { rune::Family::Named(f.name) };
        let family = if f.name == fonts::OWN && now != fonts::OWN { rune::Family::Named(fonts::OWN) } else { family };
        let name = rune::text(f.name).font(rune::TextStyle { family, ..BODY }).color(if on { ink() } else { muted() });
        let out = at_once(row().key(format!("font-{}", f.name))).role("button").label(f.name).w_full().h(30.0).px(12.0).gap(8.0).center_y().radius(radius() * 0.5)
            .on_press(move |s: &mut Panel| {
                s.picked = i;
                settings::change(|s| s.font = f.name);
            })
            .child(name.min_w(0.0).grow(1.0).truncate());
        let out = if f.mono { out.child(t(tr("fixa", "mono"), SMALL, faint())) } else { out };
        if on { out.fill(raised()) } else { out.hover_fill(hover()) }
    };
    let list = all.iter().skip(s.first).take(FONTS).map(one).collect::<Vec<_>>();
    // Where the list is among all of them
    let (n, high) = (all.len().max(1) as f32, FONTS as f32 * 30.0);
    let mark = el().pin(None, Some(high * s.first as f32 / n), Some(0.0), None).size(3.0, high * (FONTS as f32 / n).min(1.0)).radius(1.5).fill(line());
    el().key("fonts").w_full().h(high).hit()
        .on_wheel(|s: &mut Panel, e: WheelEvent, _: &mut Tx| {
            let last = fonts::all().len().saturating_sub(FONTS);
            s.first = if e.dy < 0.0 { s.first + 3 } else { s.first.saturating_sub(3) }.min(last);
            true
        })
        .child(col().w_full().pr(6.0).children(list)).child(mark)
}

/// Each one is a piece of the theme, with its letters and the accent
fn themes(i: usize, now: usize) -> El {
    let one = |(n, theme): (usize, &'static crate::themes::Theme)| {
        let line = |w: f32, color: Color| el().size(w, 2.0).radius(1.0).fill(color);
        let edge = if theme.glass { Color::WHITE.alpha(0.45) } else { Color::srgb(theme.line) };
        let mut piece = col().size(26.0, 18.0).radius(5.0).border(1.0, edge).fill(Color::srgb(theme.bg)).px(5.0).justify_center().gap(3.0);
        if theme.glass {
            // Light through it, from the top
            piece = piece.child(el().pin(Some(1.0), Some(1.0), Some(1.0), None).h(8.0).radius(4.0).fill(Color::WHITE.alpha(0.16)));
        }
        el().key(format!("theme-{}", theme.name.0)).role("button").label(theme.name.now()).size(34.0, 26.0).center()
            .on_press(move |s: &mut Panel| {
                s.picked = i;
                settings::change(|s| s.theme = n);
            })
            .child(el().size(32.0, 24.0).radius(8.0).center().border(1.5, if n == now { ink() } else { flat() }).press_scale(0.9)
                .child(piece.child(line(14.0, Color::srgb(theme.ink))).child(line(8.0, Color::srgb(colors::legible(settings::now().accent, theme.bg, 4.4))))))
    };
    let line = |first: usize| row().w_full().h(26.0).justify_between().children(THEMES.iter().enumerate().skip(first).take(6).map(one).collect::<Vec<_>>());
    col().w_full().child(line(0)).child(line(6))
}

pub fn switch(on: bool) -> El {
    let knob = el().size(14.0, 14.0).radius(7.0).fill(if on { bg() } else { muted() });
    let track = row().size(34.0, 18.0).radius(9.0).px(2.0).center_y().fill(if on { accent() } else { line() });
    if on { track.justify_end().child(knob) } else { track.child(knob) }
}

fn save_key(s: &mut Panel, _: &mut Tx) {
    s.sp.save_key(s.key.take_secret());
}

/// `main`: the one to press now
pub fn button(key: &'static str, name: &'static str, main: bool, press: impl Fn(&mut Panel, &mut Tx) + 'static) -> El {
    let out = row().key(key).role("button").label(name).h(28.0).px(12.0).center_y().radius(radius() * 0.5).press_scale(0.96).on_press(press)
        .child(t(name, SMALL, if main { bg() } else { ink() }));
    at_once(if main { out.fill(accent()) } else { out.fill(raised()).hover_fill(hover()) })
}

/// The three things it needs, in the order they are done
fn spotify(s: &Panel) -> El {
    let (player, key, expired) = (sp::has_soloist(), sp::has_key(), s.sp.expired());
    let web = |page: &'static str| move |_: &mut Panel, _: &mut Tx| sys::open(page, "");
    let step = |name: &'static str, state: &'static str, good: bool| {
        row().w_full().h(24.0).center_y().child(t(name, BODY, ink()).grow(1.0)).child(t(state, SMALL, if good { faint() } else { accent() }))
    };
    let part = |key: &'static str| at_once(col().key(key)).w_full().px(12.0).py(6.0).gap(8.0);
    let say = |text: String, color: Color| t(text, SMALL, color).w_full().max_lines(3);

    let mut first = part("sp-player").child(step(tr("1. Soloist, o tocador", "1. Soloist, the player"), if expired { tr("venceu", "expired") } else if player { tr("instalado", "installed") } else { tr("falta", "missing") }, player && !expired));
    if !player || expired {
        first = first.child(say(tr("Baixe, e ponha o soloist.exe na pasta dele", "Download it, and put soloist.exe in its folder").into(), muted()))
            .child(row().gap(8.0).child(button("sp-download", tr("Baixar ↗", "Download ↗"), true, web(sp::DOWNLOAD))).child(button("sp-folder", tr("Abrir a pasta", "Open the folder"), false, |_, _| {
                let _ = std::fs::create_dir_all(sp::folder());
                sys::open(sp::folder().to_string_lossy(), "");
            })));
    }

    let how = s.sp.setup();
    let field = secret_input(&s.key, sized(BODY)).key("sp-key").label(tr("Chave da API do Soloist", "Soloist API key")).w_full().color(ink()).caret_color(accent())
        .placeholder(if key { tr("cole outra para trocar", "paste another to replace it") } else { tr("cole a chave aqui", "paste the key here") }, faint())
        .on_secret_edit(|s: &mut Panel| &mut s.key).on_submit(save_key);
    let typed = !s.key.is_empty();
    let second = part("sp-api").child(step(tr("2. Chave da API", "2. API key"), if key { tr("salva", "saved") } else { tr("falta", "missing") }, key))
        .child(row().w_full().h(32.0).px(10.0).center_y().radius(radius() * 0.5).border(1.0, line()).fill(raised()).child(field))
        .child(row().gap(8.0).child(button("sp-page", tr("Gerar chave ↗", "Get a key ↗"), !key && !typed, web(sp::KEY_PAGE))).child(button("sp-save", tr("Salvar", "Save"), typed, save_key)))
        .children(match how {
            Setup::Still => None,
            Setup::Saving => Some(say(tr("salvando...", "saving...").into(), faint())),
            Setup::Saved => Some(say(tr("Chave salva", "Key saved").into(), muted())),
            Setup::Failed(why) => Some(say(why.now(), accent())),
        });

    let login = s.sp.login_state();
    let account = sp::has_account() && login != Login::Out;
    let state = match login {
        Login::Waiting => tr("esperando o navegador", "waiting for the browser"),
        Login::Setup if player && key => tr("falta um passo", "one step left"),
        _ if account => tr("conectada", "connected"),
        _ => tr("falta", "missing"),
    };
    let mut third = part("sp-account").child(step(tr("3. Sua conta Premium", "3. Your Premium account"), state, account && login != Login::Setup));
    if player && key && login == Login::Setup {
        third = third.child(say(s.sp.why(), muted()));
    }
    if !account || login == Login::Waiting {
        third = third.child(row().child(button("sp-login", tr("Entrar ↗", "Sign in ↗"), player && key && !typed, |s, _| s.sp.login())));
    }
    col().w_full().child(first).child(second).child(third)
}

/// This version, and the next one when there is one
fn version(on: bool) -> El {
    let state = update::now();
    let (says, press) = match &state {
        State::Unknown => (String::new(), Some(tr("Procurar", "Check"))),
        State::Looking => (tr("procurando...", "checking...").into(), None),
        State::Current => (tr("é a mais nova", "up to date").into(), Some(tr("Procurar", "Check"))),
        State::Ready(r) => (tr!("saiu a {}", "{} is out", r.version), Some(tr("Atualizar agora", "Update now"))),
        State::Bringing(r) => (tr!("baixando a {}...", "downloading {}...", r.version), None),
        State::Installing(r) => (tr!("instalando a {}...", "installing {}...", r.version), None),
        State::Failed(..) => (String::new(), Some(tr("Tentar de novo", "Try again"))),
    };
    let new = matches!(state, State::Ready(_) | State::Failed(_, Some(_)));
    let page = new.then(|| button("update-page", tr("O que mudou ↗", "What's new ↗"), false, |_, _| sys::open(update::PAGE, "")));
    let go = press.map(|name| button("update-go", name, new, |s, _| {
        s.picked = UPDATE;
        update::press();
    }));
    let first = row().w_full().h(28.0).center_y().gap(8.0)
        .child(t(tr!("Versão {}", "Version {}", update::MINE), BODY, if on { ink() } else { muted() }).grow(1.0))
        .child(t(says, SMALL, if new { accent() } else { faint() }));
    let out = col().w_full().px(12.0).py(4.0).gap(4.0);
    // One button fits beside the version. With what is new, or what went wrong, they go below
    if !new {
        let out = out.child(first.children(go));
        return match state {
            State::Failed(why, _) => out.child(t(why.now(), SMALL, muted()).w_full().max_lines(2)),
            _ => out,
        };
    }
    let why = match state {
        State::Failed(why, _) => why.now(),
        _ if settings::now().updates => tr("Entra sozinha na próxima vez que o metal abrir", "Installs by itself the next time metal opens"),
        _ => tr("O metal fecha e volta sozinho em alguns segundos", "Metal closes and comes back by itself in a few seconds"),
    };
    out.child(first).child(t(why, SMALL, muted()).w_full().max_lines(2)).child(row().gap(8.0).children(go).children(page))
}

fn set(s: &Panel, i: usize, now: &mut Settings) -> El {
    let name_of = |name: Tr| t(name.now(), BODY, if i == s.picked { ink() } else { muted() }).grow(1.0);
    let tall = |name: Tr, value: String, control: El| {
        col().w_full().min_h(52.0).px(12.0).py(3.0).justify_center().gap(4.0)
            .child(row().w_full().child(name_of(name)).child(t(value, SMALL, faint()))).child(control)
    };
    let out = match SETS[i] {
        Set::Accent => {
            let name = settings::COLORS.iter().find(|c| c.1 == now.accent).map_or_else(|| format!("#{:06x}", now.accent), |c| c.0.into());
            tall(Tr("Cor", "Color"), name, col().w_full().child(swatches(i, "color", &settings::COLORS, now.accent, |s| &mut s.accent)).child(hue(i, now.accent)))
        }
        Set::Bar => {
            let name = settings::BARS.iter().find(|c| c.1 == now.bar).map_or_else(|| format!("#{:06x}", now.bar), |c| c.0.into());
            tall(Tr("Barra, dock e ilha", "Bar, dock and island"), name, col().w_full().child(swatches(i, "bar", &settings::BARS, now.bar, |s| &mut s.bar)).child(bar_mixer(i, now.bar)))
        }
        Set::Font => tall(Tr("Fonte", "Font"), now.font.to_string(), font_list(s, i, now.font)),
        Set::Theme => tall(Tr("Tema", "Theme"), THEMES[now.theme].name.into(), themes(i, now.theme)),
        Set::Number(name, unit, (low, high), _, of) => {
            let value = *of(now);
            let share = (value - low) as f32 / (high - low) as f32;
            let control = slider(name.0, name.now(), share, value == low, el().fill(if value == low { faint() } else { accent() }), move |s: &mut Panel, share, _| {
                s.picked = i;
                settings::change(|s| *of(s) = low + (share * (high - low) as f32).round() as u32);
            });
            tall(name, format!("{value}{unit}"), control)
        }
        Set::Choice(name, all, of) => {
            let on = *of(now);
            let one = |(n, what): (usize, &Tr)| {
                let out = el().key(format!("choice-{}", what.0)).role("button").label(what.now()).w(0.0).grow(1.0).h_full().center().radius(radius() * 0.4)
                    .on_press(move |s: &mut Panel| {
                        s.picked = i;
                        settings::change(|s| *of(s) = n);
                    })
                    .child(t(what.now(), SMALL, if n == on { ink() } else { muted() }));
                if n == on { out.fill(raised()) } else { out.hover_fill(hover()) }
            };
            let control = row().w_full().h(26.0).padding(2.0).gap(2.0).radius(radius() * 0.5).border(1.0, line()).children(all.iter().enumerate().map(one).collect::<Vec<_>>());
            tall(name, String::new(), control)
        }
        Set::Update => version(i == s.picked),
        Set::Keys => shortcuts::view(s),
        Set::Spotify => spotify(s),
        Set::Switch(name, of) => row().role("switch").label(name.now()).w_full().h(36.0).px(12.0).center_y().radius(radius() * 0.6).hover_fill(hover())
            .on_press(move |s: &mut Panel| {
                s.picked = i;
                step(SETS[i], 0);
            })
            .child(name_of(name)).child(switch(*of(now))),
    };
    at_once(out.key(format!("set-{i}")))
}

fn is_shared(i: usize) -> bool {
    SHARED.contains(&i) && settings::shared()
}

fn settings_view(s: &Panel) -> El {
    let mut now = settings::now();
    let title = |key: &'static str, name: &'static str| at_once(row().key(key)).w_full().h(26.0).px(12.0).center_y().child(t(name, SMALL, faint()));
    let page = pages().iter().rposition(|p| s.picked >= p.1).unwrap_or(0);
    let tab = |(n, &(name, first)): (usize, &(Tr, usize))| {
        let on = n == page;
        let out = row().key(format!("tab-{}", name.0)).role("tab").label(name.now()).w(0.0).grow(1.0).h(26.0).center().radius(radius() * 0.5).on_press(move |s: &mut Panel, tx: &mut Tx| {
                s.picked = first;
                s.keys.close();
                // What the panel does not cover yet would still close it
                animate(tx);
            })
            .child(t(name.now(), STRONG, if on { ink() } else { faint() }));
        at_once(if on { out.fill(raised()) } else { out.hover_fill(hover()) })
    };
    let half = pages().len().div_ceil(2);
    let line = |first: usize| row().w_full().gap(2.0).children(pages().iter().enumerate().skip(first).take(half).map(tab).collect::<Vec<_>>());
    let tabs = at_once(col().key("tabs")).w_full().gap(2.0).mb(4.0).child(line(0)).child(line(half));
    let mut out = at_once(col().key("settings")).w_full().padding(8.0).child(tabs);
    let first = pages()[page].1;
    for i in first..pages().get(page + 1).map_or(sets(), |p| p.1) {
        let shared = is_shared(i);
        if i == first || shared != is_shared(i - 1) {
            if i > first {
                out = out.child(at_once(rule().key("rule")).mt(6.0).mb(4.0));
            }
            out = out.child(if shared { title("shared", tr("em todos os programas", "in every program")) } else { title("own", tr("só no metal", "only in metal")) });
        }
        out = out.child(set(s, i, &mut now));
    }
    match settings::problem() {
        Some(why) => out.child(at_once(col().key("problem")).w_full().px(12.0).py(8.0).gap(2.0)
            .child(t(tr("não deu para salvar", "couldn't save"), SMALL, accent())).child(t(why, SMALL, muted()).w_full())),
        None => out,
    }
}

pub fn view(s: &Panel, cx: &mut Cx<Panel>) -> El {
    let inside = match s.kind {
        Kind::Mixer => mixer(s),
        Kind::Power => power(s),
        Kind::Settings => settings_view(s),
        Kind::Quick => quick::view(s),
        Kind::Privacy => privacy::view(s),
        Kind::Programs(_) => tasks::view(s),
        Kind::Pet => care::view(s, cx.is_reduced_motion()),
    };
    let panel = col().key("panel").w_full().fill(bg()).clip_rounded(radius()).on_press(|_: &mut Panel| {})
        .children(frost::sheet(if s.kind == Kind::Settings { Place::Middle } else { Place::Corner }, SIZE)).child(inside);
    let mut all = el().w_full().padding(2.0);
    if let Some(e) = s.entrance.as_ref().filter(|_| !cx.is_reduced_motion()) {
        all = all.live_opacity(&e.fade).live_offset(&e.slide);
    }
    // The part below the panel is empty, but it is still this window
    col().w_full().h_full().on_press(|_: &mut Panel, tx: &mut Tx| tx.close_window())
        .child(all.child(panel).child(rippled(2.0, 420.0).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(radius() + 2.0)))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::look::film::{at, roll};
    use rune::{App, AppSpec, Env, Runtime};

    pub fn panel(kind: Kind) -> Runtime<Panel> {
        let state = Panel {
            hub: Default::default(), mixer: Default::default(), sp: Default::default(), key: SecretInput::empty(), keys: Default::default(), care: Default::default(), tasks: Default::default(), copied: false, flow: Flow::default(), me: None, kind, picked: 0, first: 0, sure: false,
            can_hibernate: false, closed: Instant::now(), seen: 0, entrance: None,
        };
        let mut rt = App::new(AppSpec::<Panel> { poll: Some(poll), on_key: Some(on_key), ..AppSpec::without_init("panel", SIZE, view) }).with_state(state).headless_runtime(SIZE, Env::default());
        roll(&mut rt, "");
        rt
    }

    #[test]
    fn what_closes_programs_asks_again() {
        let s = &mut panel(Kind::Power).state;
        assert_eq!(ways(s).count(), WAYS.len() - 1, "this one can't hibernate");
        assert!(WAYS.iter().all(|w| w.3 == matches!(w.0, Way::LogOff | Way::Restart | Way::TurnOff)));
        assert!(confirm(s, 0, false));
        assert!(!confirm(s, 4, true));
        // Another one does not count as the second time
        assert!(!confirm(s, 3, true));
        assert!(confirm(s, 3, true));
    }

    #[test]
    fn the_settings_change_with_the_mouse() {
        let mut rt = panel(Kind::Settings);
        let press = |rt: &mut Runtime<Panel>, key: &str, share: f32| {
            let r = at(rt, key).unwrap_or_else(|| panic!("no {key}"));
            let (x, y) = (r[0] + r[2] * share, r[1] + r[3] / 2.0);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.frame(1.0 / 60.0);
            rt.pointer_up(x, y);
            rt.frame(1.0 / 60.0);
            settings::now()
        };
        assert_eq!(press(&mut rt, "color-Azul", 0.5).accent, 0x7ab0ff);
        assert_eq!(press(&mut rt, "color-Pink", 0.5).accent, 0xff66ad);
        assert_eq!(THEMES[press(&mut rt, "theme-Frosted", 0.5).theme].name.0, "Frosted");
        // The panel has its new height in 0.25 s, and what is at the bottom hears the mouse
        let wait = |rt: &mut Runtime<Panel>| (0..15).for_each(|_| { rt.frame(1.0 / 60.0); });
        // Any hue, and the same one from dark to light
        let color = press(&mut rt, "slider-matiz", 0.5).accent;
        assert!((colors::to_hsl(color)[0] - 0.5).abs() < 0.01, "{color:06x}");
        assert_eq!(press(&mut rt, "bar-Rosa", 0.5).bar, 0xff8fc7);
        let hue = colors::to_hsl(0xff8fc7)[0];
        for share in [0.02, 0.98, 0.5] {
            let [h, _, l] = hsl_of(press(&mut rt, "slider-barra-tom", share).bar);
            assert!((h - hue).abs() < 0.001 && (l - (0.06 + 0.88 * share)).abs() < 0.05, "{h} {l}");
        }
        assert_eq!(press(&mut rt, "bar-Do tema", 0.5).bar, settings::OF_THEME);
        assert!(colors::to_hsl(press(&mut rt, "slider-barra-matiz", 0.001).bar)[0] < 0.01);
        fits(&rt);

        press(&mut rt, "tab-Letra", 0.5);
        wait(&mut rt);
        assert_eq!(press(&mut rt, "slider-Tamanho da letra", 0.999).text, 120);
        let second = fonts::all()[1].name;
        assert_eq!(press(&mut rt, &format!("font-{second}"), 0.5).font, second);
        fits(&rt);

        press(&mut rt, "tab-Janelas", 0.5);
        wait(&mut rt);
        let tiles = format!("set-{WINDOWS}");
        assert!(!press(&mut rt, &tiles, 0.3).tiles);
        assert!(press(&mut rt, &tiles, 0.9).tiles);
        assert_eq!(press(&mut rt, "slider-Cantos", 0.5).radius, 12);
        assert_eq!(press(&mut rt, "slider-Cantos", 0.999).radius, 24);
        assert_eq!(press(&mut rt, "slider-Espaço entre janelas", 0.001).gap, 0);
        fits(&rt);

        press(&mut rt, "tab-Geral", 0.5);
        wait(&mut rt);
        let bunny = format!("set-{}", GENERAL + 1);
        assert!(!press(&mut rt, &bunny, 0.3).bunny);
        assert!(press(&mut rt, &bunny, 0.9).bunny);
        fits(&rt);
    }

    /// With room to say why it could not be saved
    fn fits(rt: &Runtime<Panel>) {
        let r = at(rt, "settings").unwrap();
        assert!(r[1] + r[3] < SIZE.1 - 60.0, "{r:?}");
    }

    #[test]
    fn the_settings_change_with_the_keys() {
        let mut rt = panel(Kind::Settings);
        let mut key = |key| {
            on_key(&mut rt.state, &KeyEvent { key, mods: Default::default() }, &mut Tx::default());
            settings::now()
        };
        assert_eq!((key(Key::Right).accent, key(Key::Left).accent), (settings::COLORS[1].1, settings::COLORS[0].1));
        key(Key::Down); // The theme
        assert_eq!((key(Key::Left).theme, key(Key::Right).theme), (THEMES.len() - 1, 0));
        key(Key::Down); // The bar
        assert_eq!((key(Key::Right).bar, key(Key::Left).bar), (settings::BARS[1].1, settings::OF_THEME));
        key(Key::Down); // The font: the last one is far, and comes to the list
        let last = fonts::all().last().unwrap().name;
        assert_eq!((key(Key::Left).font, key(Key::Right).font, key(Key::Left).font), (last, fonts::OWN, last));
        for _ in 0..FONT + 3 {
            key(Key::Up);
        }
        // From the first one up to the last, and over the two pages that the arrows do not change
        assert_eq!((key(Key::Right).dock.trash, key(Key::Left).dock.trash), (true, false));
        assert_eq!(rt.state.first, fonts::all().len() - FONTS);
    }

    #[test]
    fn the_new_version_has_its_place() {
        let mut rt = panel(Kind::Settings);
        assert!(matches!(SETS[UPDATE], Set::Update));
        rt.update(|s, _| s.picked = UPDATE);
        roll(&mut rt, "");
        assert!(at(&rt, "update-go").is_some() && at(&rt, "update-page").is_none());
        // Whatever it has to say, and with bigger letters
        settings::change(|s| s.text = settings::TEXT.1);
        let r = update::pretend;
        for (state, press, page) in [
            (State::Looking, false, false), (State::Current, true, false), (State::Ready(r()), true, true), (State::Bringing(r()), false, false),
            (State::Installing(r()), false, false), (State::Failed(update::EARLY, None), true, false),
            (State::Failed(update::BROKEN, Some(r())), true, true),
        ] {
            update::set(state.clone());
            rt.update(|_, _| {});
            roll(&mut rt, "");
            assert_eq!((at(&rt, "update-go").is_some(), at(&rt, "update-page").is_some()), (press, page), "{state:?}");
            fits(&rt);
        }
    }

    #[test]
    fn the_shortcuts_have_their_page() {
        let mut rt = panel(Kind::Settings);
        let press = |rt: &mut Runtime<Panel>, key: &str| {
            let r = at(rt, key).unwrap_or_else(|| panic!("no {key}"));
            let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.frame(1.0 / 60.0);
            rt.pointer_up(x, y);
            (0..15).for_each(|_| { rt.frame(1.0 / 60.0); });
        };
        press(&mut rt, "tab-Atalhos");
        fits(&rt);
        // The longest of them are inside of it
        for i in 0..8 {
            let r = at(&rt, &format!("keys-{i}-new")).unwrap();
            assert!(r[0] + r[2] <= SIZE.0 - 12.0, "{r:?}");
        }
        press(&mut rt, "keys-0-0");
        press(&mut rt, "keys-remove");
        assert_eq!(keys::now().lines[0].names, ["alt+left"]);
        press(&mut rt, "keys-0-new");
        assert!(at(&rt, "keys-remove").is_none());
        press(&mut rt, "keys-cancel");
        assert!(at(&rt, "keys-file").is_some());
        shortcuts::tests::the_keys_change(&mut rt.state);
    }

    #[test]
    fn a_wrong_key_is_not_saved() {
        let mut rt = panel(Kind::Settings);
        rt.state.key.insert("two words");
        for key in ["tab-Spotify", "sp-save"] {
            let r = at(&rt, key).unwrap_or_else(|| panic!("no {key}"));
            rt.pointer_move(r[0] + 9.0, r[1] + 9.0);
            rt.pointer_down(r[0] + 9.0, r[1] + 9.0);
            rt.frame(1.0 / 60.0);
            rt.pointer_up(r[0] + 9.0, r[1] + 9.0);
            (0..15).for_each(|_| { rt.frame(1.0 / 60.0); });
        }
        assert!(matches!(rt.state.sp.setup(), Setup::Failed(_)));
        assert!(rt.state.key.is_empty());
        fits(&rt);
    }

    #[test]
    fn the_dock_has_its_page() {
        let mut rt = panel(Kind::Settings);
        let press = |rt: &mut Runtime<Panel>, key: &str, share: f32| {
            let r = at(rt, key).unwrap_or_else(|| panic!("no {key}"));
            let (x, y) = (r[0] + r[2] * share, r[1] + r[3] / 2.0);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.frame(1.0 / 60.0);
            rt.pointer_up(x, y);
            rt.frame(1.0 / 60.0);
            settings::now().dock
        };
        assert!(at(&rt, "choice-À direita").is_none());
        press(&mut rt, "tab-Dock", 0.5);
        assert!(at(&rt, "color-Azul").is_none());
        assert_eq!(press(&mut rt, "choice-À direita", 0.5).side, 1);
        assert_eq!(press(&mut rt, "choice-Embaixo", 0.5).side, 0);
        assert_eq!(press(&mut rt, "slider-Tamanho dos ícones", 0.5).size, 52);
        assert_eq!(press(&mut rt, "slider-Ampliação sob o mouse", 0.001).zoom, 0);
        assert!(press(&mut rt, &format!("set-{}", DOCK + 3), 0.5).hide);
        assert!(!press(&mut rt, &format!("set-{}", DOCK + 4), 0.5).trash);
        press(&mut rt, "tab-Cores", 0.5);
        assert!(at(&rt, "color-Azul").is_some());
    }

    #[test]
    fn the_quick_panel_fits_and_changes_things() {
        let mut rt = panel(Kind::Quick);
        rt.update(|s, _| quick::pretend(s, crate::net::Level::Local));
        roll(&mut rt, "");
        // Also with bigger letters, and with something to complain about
        settings::change(|s| s.text = settings::TEXT.1);
        rt.update(|s, _| {
            let mut snap = (*s.hub.snap()).clone();
            snap.net.why = Some(crate::net::DENIED.into());
            s.hub.publish(snap);
        });
        roll(&mut rt, "");
        // With internet there is its quality too
        for level in [crate::net::Level::Internet, crate::net::Level::Local] {
            rt.update(|s, _| {
                let mut snap = (*s.hub.snap()).clone();
                snap.net.level = level;
                s.hub.publish(snap);
            });
            roll(&mut rt, "");
            let r = at(&rt, "quick").unwrap();
            assert!(r[1] + r[3] <= SIZE.1 - 2.0, "{level:?} {r:?}");
        }
        assert!(at(&rt, "bluetooth").is_some() && at(&rt, "wifi-2").is_some() && at(&rt, "wifi-3").is_none());
        let old = settings::now();
        let r = at(&rt, "tile-Notificações").unwrap();
        rt.pointer_move(r[0] + 20.0, r[1] + 20.0);
        rt.pointer_down(r[0] + 20.0, r[1] + 20.0);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(r[0] + 20.0, r[1] + 20.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(settings::now().toasts, !old.toasts);
        // Who has no Bluetooth does not hear about it
        rt.update(|s, _| {
            let mut snap = (*s.hub.snap()).clone();
            (snap.net.bluetooth, snap.net.wifi) = (None, None);
            s.hub.publish(snap);
        });
        roll(&mut rt, "");
        assert!(at(&rt, "bluetooth").is_none() && at(&rt, "wifi").is_none() && at(&rt, "net").is_some());
    }

    #[test]
    fn the_panel_tells_who_uses_the_microphone() {
        let mut rt = panel(Kind::Privacy);
        assert!(at(&rt, "privacy-turn").is_none(), "there is no microphone to mute");
        rt.update(|s, _| privacy::pretend(&s.hub, false, true));
        roll(&mut rt, "");
        assert!(at(&rt, r"mic-C:\o\obs64.exe").is_some() && at(&rt, r"camera-C:\d\Discord.exe").is_some() && at(&rt, r"camera-C:\o\obs64.exe").is_none());
        let r = at(&rt, "privacy-turn").unwrap();
        rt.pointer_move(r[0] + 20.0, r[1] + 18.0);
        rt.pointer_down(r[0] + 20.0, r[1] + 18.0);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(r[0] + 20.0, r[1] + 18.0);
        rt.frame(1.0 / 60.0);
        assert_eq!(privacy::now().mics, (2, 2));
    }

    #[test]
    fn the_slider_follows_the_volume() {
        let mut rt = panel(Kind::Mixer);
        rt.state.mixer.pretend();
        rt.update(|_, _| {});
        roll(&mut rt, "");
        let r = at(&rt, "slider-a").unwrap();
        let mut drag = |x: f32| {
            rt.pointer_move(r[0] + x, r[1] + 10.0);
            rt.pointer_down(r[0] + x, r[1] + 10.0);
            rt.frame(1.0 / 60.0);
            rt.pointer_up(r[0] + x, r[1] + 10.0);
            rt.state.mixer.lines()[1].volume
        };
        // The volume of the first program
        assert_eq!(drag(1.0), 0.0);
        assert!((drag(r[2] / 2.0) - 0.5).abs() < 0.01);
        assert_eq!(drag(r[2] - 1.0), 1.0);
    }

    #[test]
    fn the_language_changes_with_the_panel_open() {
        let mut rt = panel(Kind::Settings);
        rt.update(|s, _| s.picked = GENERAL);
        roll(&mut rt, "");
        let mut press = |key: &str| {
            let r = at(&rt, key).unwrap_or_else(|| panic!("no {key}"));
            let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.frame(1.0 / 60.0);
            rt.pointer_up(x, y);
            rt.frame(1.0 / 60.0);
            fits(&rt);
            (settings::now().language, PAGES[3].0.now())
        };
        assert_eq!(press("choice-English"), (2, "General"));
        assert_eq!(press("choice-Português"), (1, "Geral"));
        assert_eq!(press("choice-Automático"), (0, "Geral"));
    }
}
