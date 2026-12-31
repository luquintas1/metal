//! The small panel that opens under the bar: the mixer, or the ways to leave the computer. The
//! settings are another one of the same kind, bigger and in the middle of the screen: the sections and a search at
//! the left, and what the picked one has at the right.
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
use crate::{colors, dock, fonts, keys, lava, notices, privacy, quick, search, shortcuts, switch, sys};
use rune::{Align, AppHandle, Color, Cx, DisplayTarget, Drag, El, Key, KeyEvent, OverlayPlacement, Phase, ScreenEdge, ScrollSpec, SecretInput, TextEdit, Tx, Waker, WheelEvent, col, el, icon, row, secret_input, text_input};
use std::cell::Cell;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub const SIZE: (f32, f32) = (340.0, 720.0);
/// The most that the settings take
pub const ROOM: (f32, f32) = (940.0, 660.0);
/// Of the list of sections, and in a small screen
const ASIDE: (f32, f32) = (232.0, 184.0);

/// Where the settings are in a screen of this size: x, y, width and height
pub fn modal((wide, tall): (f32, f32)) -> [f32; 4] {
    let (w, h) = (ROOM.0.min(wide - 32.0).round(), ROOM.1.min(tall - 2.0 * (BAR + 12.0)).round());
    [((wide - w) / 2.0).round(), ((tall - h) / 2.0).round(), w, h]
}
/// Programs that fit in it
const MOST: usize = 9;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Mixer,
    Power,
    Settings,
    Quick,
    /// Who uses the microphone and the camera
    Privacy,
    /// The notifications that came before
    Notices,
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
    /// Name, what it does, and the one it changes
    Switch(Tr, Tr, fn(&mut Settings) -> &mut bool),
    /// Name, what there is to choose from, and the one it changes
    Choice(Tr, &'static [Tr], fn(&mut Settings) -> &mut usize),
    /// The way to the big mixer, to see how it is
    Party,
    /// Which version this is, and the way to the next one
    Update,
    /// The shortcuts, which are in a file of their own
    Keys,
    /// What it needs to play: this one is not in the files of the settings
    Spotify,
}

/// These change every program, through `appearance.ps1`. The others are only of Metal
const SHARED: [usize; 4] = [0, WINDOWS + 1, WINDOWS + 2, WINDOWS + 3];
/// The first row of each section. The arrows go from one to the other by themselves
pub const FONT: usize = 3;
pub const MOTION: usize = 5;
pub const WINDOWS: usize = 13;
pub const DOCK: usize = 17;
pub const TOP: usize = 22;
pub const MIXER: usize = 28;
pub const CAPTIONS: usize = 31;
pub const SPOTIFY: usize = 38;
pub const KEYS: usize = 39;
pub const CAST: usize = 40;
pub const GENERAL: usize = 47;
pub const UPDATE: usize = 50;

struct Section {
    name: Tr,
    about: Tr,
    icon: &'static rune::Icon,
    first: usize,
    /// Where a group of them starts
    group: bool,
}

const fn section(name: Tr, about: Tr, icon: &'static rune::Icon, first: usize, group: bool) -> Section {
    Section { name, about, icon, first, group }
}

static PAGES: [Section; 13] = [
    section(Tr("Cores", "Colors"), Tr("A cor de destaque, o tema e a cor da barra", "The accent, the theme and the color of the bar"), &PALETTE, 0, false),
    section(Tr("Letra", "Text"), Tr("A fonte de tudo o que o metal escreve, e o tamanho", "The font of all that metal writes, and its size"), &LETTER, FONT, false),
    section(Tr("Movimento", "Motion"), Tr("O metal que flui e as animações das janelas", "The metal that flows and how windows move"), &WAVE, MOTION, false),
    section(Tr("Janelas", "Windows"), Tr("Como elas dividem a tela", "How they share the screen"), &WINDOWS_ICON, WINDOWS, true),
    section(Tr::same("Dock"), Tr("Os programas na beira da tela", "The programs at the edge of the screen"), &DOCK_ICON, DOCK, false),
    section(Tr("Barra e ilha", "Bar and island"), Tr("O que aparece no alto da tela", "What is shown at the top of the screen"), &TOPBAR, TOP, false),
    section(Tr::same("Mixer"), Tr("O som de cada programa, em metal líquido na tela toda", "The sound of each program, in liquid metal over the whole screen"), &SPEAKER, MIXER, true),
    section(Tr("Legenda", "Captions"), Tr("O que é dito, escrito e traduzido na tela", "What is said, written and translated on the screen"), &CAPTION, CAPTIONS, false),
    section(Tr::same("Spotify"), Tr("Três passos para tocar sem abrir o Spotify", "Three steps to play without opening Spotify"), &NOTE, SPOTIFY, false),
    section(Tr("Atalhos", "Shortcuts"), Tr("As teclas de cada coisa", "The keys of each thing"), &KEYBOARD, KEYS, true),
    section(Tr("Teclas", "Keycast"), Tr("As teclas que você aperta, na tela, e os acentos", "The keys you press, on the screen, and accents"), &KEYCAP, CAST, false),
    section(Tr("Geral", "General"), Tr("O idioma e o que é copiado", "The language and what is copied"), &SLIDERS, GENERAL, true),
    section(Tr("Atualização", "Update"), Tr("A versão do metal e como ele se atualiza", "The version of metal and how it updates"), &ARROW, UPDATE - 1, false),
];

/// One of them is only for who has the player
fn there(i: usize) -> bool {
    i != SPOTIFY || sp::there()
}

fn page_of(i: usize) -> usize {
    PAGES.iter().rposition(|p| i >= p.first).unwrap_or(0)
}

/// The rows of a section
fn rows(page: usize) -> std::ops::Range<usize> {
    PAGES[page].first..PAGES.get(page + 1).map_or(SETS.len(), |p| p.first)
}

static SETS: [Set; 51] = [
    Set::Accent,
    Set::Theme,
    Set::Bar,
    Set::Font,
    Set::Number(Tr("Tamanho da letra", "Text size"), "%", settings::TEXT, 5, |s| &mut s.text),
    Set::Switch(Tr("Metal em movimento", "Moving metal"), Tr("Ele flui nas bordas, na barra e no mixer", "It flows on the edges, the bar and the mixer"), |s| &mut s.flow),
    Set::Switch(Tr("Ponteiro de metal", "Metal pointer"), Tr("O ponteiro do mouse em todos os programas", "The mouse pointer in every program"), |s| &mut s.pointer),
    Set::Switch(Tr("Animação ao abrir", "Opening animation"), Tr("Quando o metal começa", "When metal starts"), |s| &mut s.intro),
    Set::Switch(Tr("Janelas de metal líquido", "Liquid metal windows"), Tr("Derretem ao minimizar e esticam ao maximizar", "They melt when minimized and stretch when maximized"), |s| &mut s.melt),
    Set::Switch(Tr("Cubo ao trocar de workspace", "Cube between workspaces"), Tr("A tela gira de um para o outro", "The screen turns from one to the other"), |s| &mut s.cube),
    Set::Choice(Tr("Alt-Tab", "Alt+Tab"), &switch::STYLES, |s| &mut s.switch),
    Set::Switch(Tr("Janelas deslizando", "Sliding windows"), Tr("Vão até o lugar novo em vez de pular", "They glide to a new place instead of jumping"), |s| &mut s.slide),
    Set::Switch(Tr("Botões de metal", "Metal buttons"), Tr("Fechar, maximizar e minimizar das janelas", "Close, maximize and minimize of the windows"), |s| &mut s.buttons),
    Set::Switch(Tr("Organizar as janelas", "Arrange the windows"), Tr("O metal põe cada uma no seu lugar", "Metal puts each one in its place"), |s| &mut s.tiles),
    Set::Number(Tr("Cantos", "Corners"), "px", settings::RADIUS, 1, |s| &mut s.radius),
    Set::Number(Tr("Espaço entre janelas", "Space between windows"), "px", settings::GAP, 1, |s| &mut s.gap),
    Set::Number(Tr("Opacidade sem foco", "Opacity without focus"), "%", settings::DIM, 5, |s| &mut s.dim),
    Set::Choice(Tr("Posição", "Position"), &settings::SIDES, |s| &mut s.dock.side),
    Set::Number(Tr("Tamanho dos ícones", "Icon size"), "px", settings::SIZE, 2, |s| &mut s.dock.size),
    Set::Number(Tr("Ampliação sob o mouse", "Zoom under the mouse"), "%", settings::ZOOM, 10, |s| &mut s.dock.zoom),
    Set::Switch(Tr("Esconder sozinha", "Hide by itself"), Tr("Só vem quando o mouse toca a beira da tela", "Only comes when the mouse touches its edge"), |s| &mut s.dock.hide),
    Set::Switch(Tr("Lixeira", "Recycle Bin"), Tr("No fim da dock", "At the end of the dock"), |s| &mut s.dock.trash),
    Set::Switch(Tr("Números do computador", "Computer stats"), Tr("Processador, memória e internet na barra", "Processor, memory and internet on the bar"), |s| &mut s.numbers),
    Set::Switch(Tr("Medir a internet (ping)", "Measure the internet (ping)"), Tr("Manda um sinal para fora para saber a demora", "Sends a signal out to know the delay"), |s| &mut s.ping),
    Set::Switch(Tr("Ilha", "Island"), Tr("A música, o timer e o que acontece agora", "The music, the timer and what is happening"), |s| &mut s.island),
    Set::Switch(Tr("Letras das músicas", "Song lyrics"), Tr("Vêm do LRCLIB, que fica sabendo da música", "From LRCLIB, that gets to know the song"), |s| &mut s.lyrics),
    Set::Switch(Tr("Notificações", "Notifications"), Tr("Embaixo da barra, no lugar das do Windows", "Under the bar, instead of the ones of Windows"), |s| &mut s.toasts),
    Set::Switch(Tr("Microfone e câmera em uso", "Microphone and camera in use"), Tr("Um aviso na barra de quem está usando", "A sign on the bar of who is using them"), |s| &mut s.privacy),
    Set::Choice(Tr("Estilo do mixer", "Style of the mixer"), &lava::STYLES, |s| &mut s.mixer),
    Set::Number(Tr("Psicodelia", "Psychedelia"), "%", settings::RAVE, 10, |s| &mut s.rave),
    Set::Party,
    Set::Switch(Tr("Legendar o que é dito", "Write what is said"), Tr("Desliga sozinho quando o metal fecha", "Turns itself off when metal closes"), |s| &mut s.captions.on),
    Set::Choice(Tr("Ouvir", "Listen to"), &settings::SOURCES, |s| &mut s.captions.source),
    Set::Choice(Tr("Idioma da fala", "Spoken language"), &settings::SPOKEN, |s| &mut s.captions.spoken),
    Set::Choice(Tr("Traduzir para", "Translate to"), &settings::TARGETS, |s| &mut s.captions.target),
    Set::Switch(Tr("Mostrar também o original", "Show the original too"), Tr("Acima da tradução", "Above the translation"), |s| &mut s.captions.original),
    Set::Number(Tr("Tamanho da legenda", "Caption size"), "px", settings::LETTERS, 2, |s| &mut s.captions.size),
    Set::Switch(Tr("No alto da tela", "At the top of the screen"), Tr("Em vez de embaixo", "Instead of at the bottom"), |s| &mut s.captions.top),
    Set::Spotify,
    Set::Keys,
    Set::Switch(Tr("Mostrar as teclas apertadas", "Show the keys pressed"), Tr("Para gravar a tela ou apresentar", "To record the screen or present"), |s| &mut s.cast.on),
    Set::Choice(Tr("Canto da tela", "Corner of the screen"), &settings::CORNERS, |s| &mut s.cast.corner),
    Set::Number(Tr("Tamanho das teclas", "Key size"), "px", settings::CAP, 4, |s| &mut s.cast.size),
    Set::Number(Tr("Tempo na tela", "Time on the screen"), "s", settings::SECONDS, 1, |s| &mut s.cast.seconds),
    Set::Number(Tr("Linhas do histórico", "Lines of history"), "", settings::LINES, 1, |s| &mut s.cast.lines),
    Set::Switch(Tr("Só atalhos, sem o texto", "Only shortcuts, no text"), Tr("O que você digita não aparece", "What you type is not shown"), |s| &mut s.cast.quiet),
    Set::Switch(Tr("Acentos ao segurar a letra", "Accents of a held letter"), Tr("Em vez de repetir a letra", "Instead of repeating it"), |s| &mut s.accents),
    Set::Choice(Tr::same("Idioma / Language"), &lang::LANGUAGES, |s| &mut s.language),
    Set::Switch(Tr("Histórico do que é copiado", "History of what is copied"), Tr("Some quando o metal fecha", "Gone when metal closes"), |s| &mut s.copies),
    Set::Switch(Tr("Atualizar sozinho", "Update by itself"), Tr("Procura no GitHub e instala quando o metal abre", "Looks on GitHub and installs when metal opens"), |s| &mut s.updates),
    Set::Update,
];

pub struct Panel {
    pub hub: Arc<Hub>,
    pub mixer: Arc<Mixer>,
    pub sp: Arc<Spotify>,
    /// The key of Soloist while it is typed. Never shown, copied or written by Metal
    pub key: SecretInput,
    pub keys: shortcuts::Page,
    /// What is looked for in the settings
    pub query: TextEdit,
    pub notices: notices::Page,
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
    update::listen(waker.clone());
    s.notices.feed.listen(waker.clone());
    s.hub.listen(waker);
}

pub fn poll(s: &mut Panel, _: f64, _: &mut Tx) -> bool {
    let version = s.mixer.version() + s.hub.icons_ready() + settings::version() + s.sp.version() + keys::version() + update::version() + if matches!(s.kind, Kind::Quick | Kind::Privacy) { s.hub.version() } else { 0 } + s.notices.feed.past_version();
    // Without a screen it is as if it was always open
    let shown = s.me.as_ref().map_or(cfg!(test), |m| m.is_visible());
    std::mem::replace(&mut s.seen, version) != version && shown && s.kind != Kind::Power
}

/// The window of the settings
static CONFIG: OnceLock<AppHandle<Panel>> = OnceLock::new();

pub fn install(config: AppHandle<Panel>) {
    let _ = CONFIG.set(config);
}

/// `first` is the row to go to
pub fn settle(first: usize) {
    if let Some(config) = CONFIG.get() {
        config.update(move |s, tx| {
            toggle(s, tx, Kind::Settings);
            s.picked = first;
        });
    }
}

pub fn toggle(s: &mut Panel, tx: &mut Tx, kind: Kind) {
    if kind == Kind::Settings && s.kind != kind {
        if let Some(config) = CONFIG.get() {
            config.update(|s, tx| toggle(s, tx, Kind::Settings));
        }
        return;
    }
    let Some(me) = s.me.clone() else { return };
    // A click on the bar takes the focus, which has just closed it
    let open = me.is_visible() || s.closed.elapsed() < Duration::from_millis(200);
    if open && s.kind == kind {
        return tx.close_window();
    }
    s.query = TextEdit::new("");
    // Whoever went to the browser for the key comes back to where it is pasted
    let back = kind == Kind::Settings && s.kind == kind && s.picked == SPOTIFY;
    (s.kind, s.picked, s.sure) = (kind, if back { SPOTIFY } else { 0 }, false);
    s.copied = false;
    if kind == Kind::Quick {
        crate::net::tell(crate::net::Order::Look);
    }
    s.keys.close();
    show_font(s);
    match kind {
        Kind::Mixer | Kind::Quick => s.mixer.open(),
        Kind::Power => s.can_hibernate = sys::can_hibernate(),
        Kind::Notices => notices::open(s),
        Kind::Settings | Kind::Privacy => {}
    }
    if kind != Kind::Settings {
        frost::shoot(Place::Corner); // The settings come after the spotlight, which already did
    }
    s.flow.stir();
    s.entrance = Some(Entrance::new());
    // Rune measures from the whole screen, bar and dock included
    let place = match kind {
        Kind::Settings => OverlayPlacement::FullScreen,
        _ => OverlayPlacement::Edge { edge: ScreenEdge::Top, margin: BAR + 8.0, align: Align::End, inset: crate::place::right() + 8.0 },
    };
    me.place(DisplayTarget::UnderPointer, place);
    me.open();
}

/// From the bar, to where it tells why the new version is not here
pub fn show_update() {
    // The spotlight, that takes the picture for the glass, was not there
    frost::shoot(Place::Settings);
    settle(UPDATE);
}

pub fn on_focus(s: &mut Panel, focused: bool, tx: &mut Tx) {
    if !focused {
        s.closed = Instant::now();
        s.key.clear_and_hide();
        s.keys.close();
        s.mixer.close();
        notices::stop(s, tx);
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
    if ev.key == Key::Escape {
        // The first one only forgets what was looked for
        if s.kind == Kind::Settings && !s.query.text.is_empty() {
            s.query = TextEdit::new("");
            return true;
        }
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
        Kind::Privacy => return false,
        Kind::Notices => return notices::on_key(s, ev, tx),
        Kind::Settings => {
            s.keys.close();
            match ev.key {
                // Any letter starts a search
                Key::Text(ref c) if !ev.mods.ctrl && !ev.mods.alt && c != " " => {
                    s.query = TextEdit::new(format!("{}{c}", s.query.text));
                    s.query.focused = true;
                }
                Key::Down | Key::Tab | Key::Up => {
                    let all: Vec<usize> = found(&s.query.text).into_iter().flat_map(|f| f.1).collect();
                    if all.is_empty() {
                        return true;
                    }
                    let up = ev.key == Key::Up;
                    s.picked = match all.iter().position(|i| *i == s.picked) {
                        Some(at) => all[(at + if up { all.len() - 1 } else { 1 }) % all.len()],
                        None => all[if up { all.len() - 1 } else { 0 }],
                    };
                    tx.scroll_into_view(format!("set-{}", s.picked));
                }
                Key::Left | Key::Right => {
                    step(SETS[s.picked], if ev.key == Key::Left { -1 } else { 1 });
                    show_font(s);
                }
                Key::Enter if matches!(SETS[s.picked], Set::Switch(..)) => step(SETS[s.picked], 0),
                Key::Enter if matches!(SETS[s.picked], Set::Update) => update::press(),
                Key::Enter if matches!(SETS[s.picked], Set::Party) => lava::summon(),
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
        Set::Switch(_, _, of) => {
            let v = of(s);
            *v = if by == 0 { !*v } else { by > 0 };
        }
        Set::Party | Set::Update | Set::Keys | Set::Spotify => {}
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

/// Colors to choose from, in one row, or in two where there is no room. `of` is what they change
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
    col().w_full().children(all.chunks(if ONE_ROW.get() { 16 } else { 8 }).map(line).collect::<Vec<_>>())
}

/// The hue and the rest of a color. From the color alone the hue of a very light one would get lost
/// while it is dragged
fn hsl_of(color: u32) -> [f32; 3] {
    MIXED.get().filter(|m| m.0 == color).map_or_else(|| colors::to_hsl(color), |m| m.1)
}

// Whether the screen is as wide as the settings want. Only who draws knows it
thread_local!(static ONE_ROW: Cell<bool> = const { Cell::new(true) });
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
        let line = |w: f32, color: Color| el().size(w, 3.0).radius(1.5).fill(color);
        let edge = if theme.glass { Color::WHITE.alpha(0.45) } else { Color::srgb(theme.line) };
        let on = n == now;
        let mut piece = col().w_full().h(38.0).radius(radius() * 0.4).border(1.0, edge).fill(Color::srgb(theme.bg)).px(10.0).justify_center().gap(5.0);
        if theme.glass {
            // Light through it, from the top
            piece = piece.child(el().pin(Some(1.0), Some(1.0), Some(1.0), None).h(16.0).radius(radius() * 0.35).fill(Color::WHITE.alpha(0.16)));
        }
        let piece = piece.child(line(34.0, Color::srgb(theme.ink))).child(line(20.0, Color::srgb(colors::legible(settings::now().accent, theme.bg, 4.4))));
        at_once(col().key(format!("theme-{}", theme.name.0))).role("button").label(theme.name.now()).w(0.0).grow(1.0).items_center().gap(3.0).press_scale(0.96)
            .on_press(move |s: &mut Panel| {
                s.picked = i;
                settings::change(|s| s.theme = n);
            })
            .child(el().w_full().padding(2.0).radius(radius() * 0.5).border(1.5, if on { ink() } else { flat() }).child(piece))
            .child(t(theme.name.now(), SMALL, if on { ink() } else { faint() }).truncate())
    };
    let line = |first: usize| row().w_full().gap(6.0).children(THEMES.iter().enumerate().skip(first).take(6).map(one).collect::<Vec<_>>());
    col().w_full().gap(6.0).child(line(0)).child(line(6))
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

const ACCENT_NAME: Tr = Tr("Cor de destaque", "Accent color");
const THEME_NAME: Tr = Tr("Tema", "Theme");
const BAR_NAME: Tr = Tr("Barra, dock e ilha", "Bar, dock and island");
const FONT_NAME: Tr = Tr("Fonte", "Font");

fn set(s: &Panel, i: usize, now: &mut Settings) -> El {
    let name_of = |name: Tr| t(name.now(), BODY, if i == s.picked { ink() } else { muted() }).grow(1.0);
    let tall = |name: Tr, value: String, control: El| {
        col().w_full().min_h(52.0).px(12.0).py(3.0).justify_center().gap(4.0)
            .child(row().w_full().child(name_of(name)).child(t(value, SMALL, faint()))).child(control)
    };
    let out = match SETS[i] {
        Set::Accent => {
            let name = settings::COLORS.iter().find(|c| c.1 == now.accent).map_or_else(|| format!("#{:06x}", now.accent), |c| c.0.into());
            tall(ACCENT_NAME, name, col().w_full().child(swatches(i, "color", &settings::COLORS, now.accent, |s| &mut s.accent)).child(hue(i, now.accent)))
        }
        Set::Bar => {
            let name = settings::BARS.iter().find(|c| c.1 == now.bar).map_or_else(|| format!("#{:06x}", now.bar), |c| c.0.into());
            tall(BAR_NAME, name, col().w_full().child(swatches(i, "bar", &settings::BARS, now.bar, |s| &mut s.bar)).child(bar_mixer(i, now.bar)))
        }
        Set::Font => tall(FONT_NAME, now.font.to_string(), font_list(s, i, now.font)),
        Set::Theme => tall(THEME_NAME, THEMES[now.theme].name.into(), themes(i, now.theme)),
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
            // The languages are there twice, in the same page
            let long = all.len() > 4;
            let one = |(n, what): (usize, &Tr)| {
                let out = el().key(if long { format!("choice-{i}-{}", what.0) } else { format!("choice-{}", what.0) }).role("button").label(what.now()).w(0.0).grow(1.0).h_full().center().radius(radius() * 0.4)
                    .on_press(move |s: &mut Panel| {
                        s.picked = i;
                        settings::change(|s| *of(s) = n);
                    })
                    .child(t(what.now(), SMALL, if n == on { ink() } else { muted() }));
                if n == on { out.fill(raised()) } else { out.hover_fill(hover()) }
            };
            let mut all = all.iter().enumerate().map(one).collect::<Vec<_>>().into_iter();
            // Four are the corners of the screen, and each one is in its place
            let some = if long { 4 } else if all.len() > 3 { 2 } else { all.len() };
            let lines = std::iter::from_fn(|| Some(all.by_ref().take(some).collect::<Vec<_>>()).filter(|l| !l.is_empty()));
            let lines = lines.map(|l| row().w_full().h(26.0).gap(2.0).children(l)).collect::<Vec<_>>();
            let control = col().w_full().padding(2.0).gap(2.0).radius(radius() * 0.5).border(1.0, line()).children(lines);
            tall(name, String::new(), control)
        }
        Set::Party => row().w_full().h(48.0).px(12.0).gap(12.0).center_y()
            .child(t(tr("Alt-V abre e fecha, ou /mixer na busca", "Alt+V opens and closes it, or /mixer in the search"), SMALL, faint()).min_w(0.0).grow(1.0).truncate())
            .child(button("mixer-open", tr("Abrir o mixer", "Open the mixer"), true, |_, _| lava::summon())),
        Set::Update => version(i == s.picked),
        Set::Keys => shortcuts::view(s),
        Set::Spotify => spotify(s),
        Set::Switch(name, about, of) => row().role("switch").label(name.now()).w_full().h(48.0).px(12.0).gap(12.0).center_y().radius(radius() * 0.6).hover_fill(hover())
            .on_press(move |s: &mut Panel| {
                s.picked = i;
                step(SETS[i], 0);
            })
            .child(col().min_w(0.0).grow(1.0).gap(1.0).child(t(name.now(), BODY, if i == s.picked { ink() } else { muted() }).truncate()).child(t(about.now(), SMALL, faint()).truncate())).child(switch(*of(now))),
    };
    at_once(out.key(format!("set-{i}")))
}

fn is_shared(i: usize) -> bool {
    SHARED.contains(&i) && settings::shared()
}

/// What each row is called, for who looks for it
fn names(i: usize) -> [Tr; 2] {
    let none = Tr::same("");
    match SETS[i] {
        Set::Accent => [ACCENT_NAME, none],
        Set::Theme => [THEME_NAME, Tr("claro escuro vidro", "light dark glass")],
        Set::Bar => [BAR_NAME, none],
        Set::Font => [FONT_NAME, none],
        Set::Number(name, ..) | Set::Choice(name, ..) => [name, none],
        Set::Switch(name, about, _) => [name, about],
        Set::Party => [Tr("Abrir o mixer", "Open the mixer"), Tr("som volume", "sound volume")],
        Set::Update => [Tr("Versão do metal", "Version of metal"), none],
        Set::Keys => [Tr("Trocar os atalhos do teclado", "Change the keyboard shortcuts"), none],
        Set::Spotify => [Tr("Conectar o Spotify", "Connect Spotify"), Tr("soloist música", "soloist music")],
    }
}

/// The sections that have what is looked for, each with its rows. In both languages, and without a
/// search all of them
fn found(query: &str) -> Vec<(usize, Vec<usize>)> {
    let folded = search::fold(query);
    let words: Vec<&str> = folded.split_whitespace().collect();
    let has = |all: &[Tr]| {
        let text = all.iter().map(|n| format!("{} {} ", search::fold(n.0), search::fold(n.1))).collect::<String>();
        words.iter().all(|w| text.contains(w))
    };
    let one = |page: usize| {
        let all = has(&[PAGES[page].name]);
        let some: Vec<usize> = rows(page).filter(|&i| there(i) && (all || has(&names(i)))).collect();
        (!some.is_empty()).then_some((page, some))
    };
    (0..PAGES.len()).filter_map(one).collect()
}

/// Goes to a row, and to its section
fn go(s: &mut Panel, i: usize, tx: &mut Tx) {
    s.picked = i;
    s.query = TextEdit::new("");
    s.keys.close();
    show_font(s);
    // What the panel does not cover yet would still close it
    animate(tx);
}

/// These are too big to be among what was found
fn is_big(i: usize) -> bool {
    matches!(SETS[i], Set::Font | Set::Keys | Set::Spotify)
}

fn search_field(s: &Panel) -> El {
    let field = text_input(&s.query, sized(BODY)).key("config-query").label(tr("Procurar nas configurações", "Search the settings")).single_line().grow(1.0).min_w(0.0)
        .color(ink()).caret_color(accent()).placeholder(tr("Procurar", "Search"), faint())
        .on_edit(|s: &mut Panel| &mut s.query)
        .on_input_key(|s: &mut Panel, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape => on_key(s, ev, tx),
            Key::Down | Key::Up | Key::Tab => {
                s.query.focused = false;
                on_key(s, ev, tx)
            }
            _ => false,
        })
        .on_submit(|s: &mut Panel, tx: &mut Tx| if let Some(i) = found(&s.query.text).first().map(|f| f.1[0]) { go(s, i, tx) });
    row().w_full().h(34.0).px(10.0).gap(8.0).center_y().radius(radius() * 0.6).border(1.0, if s.query.focused { accent() } else { line() }).fill(raised())
        .child(icon(&SEARCH, 14.0).color(muted())).child(field)
}

fn aside(s: &Panel, wide: f32, found: &[(usize, Vec<usize>)]) -> El {
    let looks = !s.query.text.trim().is_empty();
    let now = page_of(s.picked);
    let mut list = at_once(col().key("sections")).w_full().h(0.0).grow(1.0).gap(2.0).scroll(ScrollSpec::default()).scroll_edge_fade(16.0);
    for (n, (page, some)) in found.iter().enumerate() {
        let (p, first, on) = (&PAGES[*page], if looks { some[0] } else { PAGES[*page].first }, !looks && *page == now);
        if n > 0 && !looks && p.group {
            list = list.child(at_once(rule().key(format!("group-{page}"))).mt(5.0).mb(5.0));
        }
        let new = p.first == UPDATE - 1 && matches!(update::now(), State::Ready(_));
        let out = at_once(row().key(format!("tab-{}", p.name.0))).role("tab").label(p.name.now()).w_full().h(34.0).px(12.0).gap(11.0).center_y().radius(radius() * 0.6)
            .on_press(move |s: &mut Panel, tx: &mut Tx| go(s, first, tx))
            .child(icon(p.icon, 15.0).color(if on { accent() } else { muted() }))
            .child(t(p.name.now(), if on { STRONG } else { BODY }, if on { ink() } else { muted() }).min_w(0.0).grow(1.0).truncate())
            .children(new.then(|| el().size(6.0, 6.0).radius(3.0).fill(accent())));
        list = list.child(if on { out.fill(raised()).child(metal(0.0).absolute(0.0, 8.0).size(3.0, 18.0).radius(1.5)) } else { out.hover_fill(hover()) });
    }
    if found.is_empty() {
        list = list.child(t(tr("nada com esse nome", "nothing with this name"), SMALL, faint()).px(12.0));
    }
    col().w(wide).h_full().padding(12.0).gap(12.0).child(search_field(s)).child(list)
        .child(t(format!("metal {}", update::MINE), SMALL, faint()).px(12.0))
}

/// The rows of one section
fn page_view(s: &Panel, page: usize, now: &mut Settings) -> Vec<El> {
    let title = |key: &'static str, name: &'static str| at_once(row().key(key)).w_full().h(26.0).px(12.0).center_y().child(t(name, SMALL, faint()));
    let all = rows(page);
    // Only who has some of each has to be told which is which
    let mixed = all.clone().any(is_shared) && !all.clone().all(is_shared);
    let mut out = vec![];
    for i in all.clone() {
        let shared = is_shared(i);
        if mixed && (i == all.start || shared != is_shared(i - 1)) {
            if i > all.start {
                out.push(at_once(rule().key(format!("rule-{i}"))).mt(8.0).mb(4.0));
            }
            out.push(if shared { title("shared", tr("em todos os programas", "in every program")) } else { title("own", tr("só no metal", "only in metal")) });
        }
        out.push(set(s, i, now));
    }
    out
}

/// What was looked for, under the names of the sections
fn found_view(s: &Panel, found: &[(usize, Vec<usize>)], now: &mut Settings) -> Vec<El> {
    let mut out = vec![];
    for (page, some) in found {
        out.push(at_once(row().key(format!("found-{page}"))).w_full().h(28.0).mt(6.0).px(12.0).gap(8.0).center_y().child(icon(PAGES[*page].icon, 13.0).color(accent())).child(t(PAGES[*page].name.now(), SMALL, faint())));
        for &i in some {
            out.push(if is_big(i) {
                let name = names(i)[0].now();
                at_once(row().key(format!("set-{i}"))).role("button").label(name).w_full().h(40.0).px(12.0).center_y().radius(radius() * 0.6).hover_fill(hover())
                    .on_press(move |s: &mut Panel, tx: &mut Tx| go(s, i, tx)).child(t(name, BODY, if i == s.picked { ink() } else { muted() }).grow(1.0)).child(t("❯", BODY, faint()))
            } else {
                set(s, i, now)
            });
        }
    }
    out
}

fn settings_view(s: &Panel, (wide, tall): (f32, f32)) -> El {
    let mut now = settings::now();
    let side = if wide < 800.0 { ASIDE.1 } else { ASIDE.0 };
    ONE_ROW.set(wide - side > 580.0);
    let looks = !s.query.text.trim().is_empty();
    let found = found(&s.query.text);
    let page = page_of(s.picked);
    let (name, about) = if looks { (tr("Resultados", "Results"), tr("Do que você procurou, em todas as seções", "Of what you looked for, in all the sections")) } else { (PAGES[page].name.now(), PAGES[page].about.now()) };
    let close = at_once(el().key("config-close")).role("button").label(tr("Fechar", "Close")).size(30.0, 30.0).center().radius(radius() * 0.5).hover_fill(raised()).press_scale(0.94)
        .on_press(|_: &mut Panel, tx: &mut Tx| tx.close_window()).child(icon(&CLOSE, 13.0).color(muted()));
    let head = row().w_full().pl(28.0).pr(16.0).py(12.0).gap(12.0).center_y()
        .child(col().min_w(0.0).grow(1.0).gap(2.0).child(t(name, LARGE, ink()).truncate()).child(t(about, SMALL, muted()).truncate())).child(close);
    // Another section starts at its top
    let key = if looks { "content-found".to_string() } else { format!("content-{page}") };
    let content = at_once(col().key(key)).w_full().h(0.0).grow(1.0).px(16.0).py(10.0).gap(6.0).scroll(ScrollSpec::default()).scroll_edge_fade(18.0)
        .children(if looks { found_view(s, &found, &mut now) } else { page_view(s, page, &mut now) });
    let problem = settings::problem().map(|why| at_once(col().key("problem")).w_full().px(28.0).py(10.0).gap(2.0)
        .child(t(tr("não deu para salvar", "couldn't save"), SMALL, accent())).child(t(why, SMALL, muted()).w_full().max_lines(2)));
    let right = col().w(0.0).grow(1.0).h_full().child(head).child(rule()).child(content).children(problem);
    row().key("settings").w(wide).h(tall).child(aside(s, side, &found)).child(el().w(1.0).h_full().fill(line())).child(right)
}

/// The settings over the whole screen, that is still seen behind them: it is what they change
fn settings_window(s: &Panel, cx: &mut Cx<Panel>) -> El {
    let [x, y, wide, tall] = modal(cx.window_size());
    let panel = el().key("panel").size(wide, tall).fill(bg()).clip_rounded(radius()).on_press(|_: &mut Panel| {})
        .children(frost::sheet(Place::Settings, (wide, tall))).child(settings_view(s, (wide, tall)));
    let mut all = el().absolute(x - 2.0, y - 2.0).padding(2.0);
    let mut out = el().w_full().h_full().on_press(|_: &mut Panel, tx: &mut Tx| tx.close_window());
    if let Some(e) = s.entrance.as_ref().filter(|_| !cx.is_reduced_motion()) {
        all = all.live_offset(&e.slide);
        out = out.live_opacity(&e.fade);
    }
    out.fill(Color::BLACK.alpha(0.18)).child(all.child(panel).child(rippled(2.0, 420.0).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(radius() + 2.0)))
}

pub fn view(s: &Panel, cx: &mut Cx<Panel>) -> El {
    let inside = match s.kind {
        Kind::Mixer => mixer(s),
        Kind::Power => power(s),
        Kind::Settings => return settings_window(s, cx),
        Kind::Quick => quick::view(s),
        Kind::Privacy => privacy::view(s),
        Kind::Notices => notices::view(s),
    };
    let panel = col().key("panel").w_full().fill(bg()).clip_rounded(radius()).on_press(|_: &mut Panel| {})
        .children(frost::sheet(Place::Corner, SIZE)).child(inside);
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

    /// The settings are over all of it
    const SCREEN: (f32, f32) = (1280.0, 800.0);

    pub fn panel(kind: Kind) -> Runtime<Panel> {
        let state = Panel {
            hub: Default::default(), mixer: Default::default(), sp: Default::default(), key: SecretInput::empty(), keys: Default::default(), query: TextEdit::new(""), notices: Default::default(), copied: false, flow: Flow::default(), me: None, kind, picked: 0, first: 0, sure: false,
            can_hibernate: false, closed: Instant::now(), seen: 0, entrance: None,
        };
        let size = if kind == Kind::Settings { SCREEN } else { SIZE };
        let mut rt = App::new(AppSpec::<Panel> { poll: Some(poll), on_key: Some(on_key), ..AppSpec::without_init("panel", size, view) }).with_state(state).headless_runtime(size, Env::default());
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

        press(&mut rt, "tab-Movimento", 0.5);
        wait(&mut rt);
        let flow = format!("set-{MOTION}");
        assert!(!press(&mut rt, &flow, 0.3).flow);
        assert!(press(&mut rt, &flow, 0.9).flow);
        fits(&rt);
    }

    fn fits(rt: &Runtime<Panel>) {
        let r = at(rt, "settings").unwrap();
        let [x, y, w, h] = modal(SCREEN);
        assert_eq!(r, [x, y, w, h]);
        // And nothing goes out of its side
        for e in rt.elements() {
            if e.key.as_deref().is_some_and(|k| ["set-", "choice-", "slider-", "keys-", "font-", "color-", "bar-", "theme-", "tab-"].iter().any(|p| k.starts_with(p))) {
                assert!(e.rect[0] >= x && e.rect[0] + e.rect[2] <= x + w, "{:?} {:?}", e.key, e.rect);
            }
        }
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
        for _ in 0..FONT + 1 {
            key(Key::Up);
        }
        // From the first one up to the last, that is not changed by the arrows
        key(Key::Up);
        assert_eq!((key(Key::Left).updates, key(Key::Right).updates), (false, true));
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
            assert!(r[1] + r[3] <= SCREEN.1, "{r:?}");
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

    /// The mark of the scroll goes on fading after the rest has stopped
    fn wait(rt: &mut Runtime<Panel>) {
        (0..20).for_each(|_| { rt.frame(1.0 / 60.0); });
    }

    #[test]
    fn every_section_has_its_rows() {
        assert_eq!(SETS.len(), UPDATE + 1);
        let first = |page: usize| SETS[PAGES[page].first];
        assert!(PAGES.windows(2).all(|p| p[0].first < p[1].first));
        assert!(matches!((first(page_of(KEYS)), first(page_of(SPOTIFY)), first(1)), (Set::Keys, Set::Spotify, Set::Font)));
        assert!(matches!(first(page_of(MIXER)), Set::Choice(n, ..) if n.0 == "Estilo do mixer"));
        assert!(matches!(first(page_of(CAPTIONS)), Set::Switch(n, ..) if n.0 == "Legendar o que é dito"));
        assert!(matches!(first(page_of(CAST)), Set::Switch(n, ..) if n.0 == "Mostrar as teclas apertadas"));
        assert!(matches!(first(page_of(DOCK)), Set::Choice(n, ..) if n.0 == "Posição"));
        assert!(matches!(first(page_of(TOP)), Set::Switch(n, ..) if n.0 == "Números do computador"));
        assert!(matches!(first(page_of(GENERAL)), Set::Choice(n, ..) if n.0 == "Idioma / Language"));
        // All of them open, in small screens and with big letters too
        settings::change(|s| s.text = settings::TEXT.1);
        let mut rt = panel(Kind::Settings);
        for p in &PAGES {
            rt.update(|s, tx| go(s, p.first, tx));
            wait(&mut rt);
            assert!(at(&rt, &format!("set-{}", p.first)).is_some());
            fits(&rt);
        }
        for screen in [(1024.0, 600.0), (853.0, 480.0), (1280.0, 720.0), (3440.0, 1440.0)] {
            let [x, y, w, h] = modal(screen);
            assert!(x >= 16.0 && y >= BAR && x + w <= screen.0 && y + h <= screen.1 && w <= ROOM.0 && h <= ROOM.1);
        }
    }

    #[test]
    fn the_search_finds_in_both_languages() {
        let rows = |q: &str| found(q).into_iter().flat_map(|f| f.1).collect::<Vec<_>>();
        assert_eq!(rows("").len(), SETS.len() - !sp::there() as usize);
        assert_eq!(rows("lixeira"), [DOCK + 4]);
        assert_eq!(rows("recycle"), [DOCK + 4]);
        // Without accents, and any of the words of what it does
        assert_eq!(rows("camera"), [TOP + 5]);
        assert_eq!(rows("derretem"), [MOTION + 3]);
        // The name of a section brings all of it
        assert_eq!(rows("legenda"), (CAPTIONS..CAPTIONS + 7).collect::<Vec<_>>());
        assert!(rows("xyzzy").is_empty());

        let mut rt = panel(Kind::Settings);
        // Typing looks for it, wherever the settings are
        for c in "cubo".chars() {
            rt.update(move |s, tx| { on_key(s, &KeyEvent { key: Key::Text(c.into()), mods: Default::default() }, tx); });
        }
        wait(&mut rt);
        let cube = format!("set-{}", MOTION + 4);
        let r = at(&rt, &cube).unwrap();
        assert!(at(&rt, "color-Azul").is_none() && at(&rt, "tab-Movimento").is_some() && at(&rt, "tab-Dock").is_none());
        rt.pointer_move(r[0] + 60.0, r[1] + 20.0);
        rt.pointer_down(r[0] + 60.0, r[1] + 20.0);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(r[0] + 60.0, r[1] + 20.0);
        rt.frame(1.0 / 60.0);
        assert!(!settings::now().cube);
        // Escape forgets it, and the section of what was changed is there
        rt.update(|s, tx| { on_key(s, &KeyEvent { key: Key::Escape, mods: Default::default() }, tx); });
        wait(&mut rt);
        assert!(rt.state.query.text.is_empty() && at(&rt, "tab-Dock").is_some() && at(&rt, &format!("set-{MOTION}")).is_some());
    }

    #[test]
    fn the_mixer_has_its_page() {
        let mut rt = panel(Kind::Settings);
        rt.update(|s, tx| go(s, MIXER, tx));
        wait(&mut rt);
        for (n, style) in lava::STYLES.iter().enumerate().rev() {
            let r = at(&rt, &format!("choice-{}", style.0)).unwrap();
            rt.pointer_move(r[0] + 20.0, r[1] + 10.0);
            rt.pointer_down(r[0] + 20.0, r[1] + 10.0);
            rt.frame(1.0 / 60.0);
            rt.pointer_up(r[0] + 20.0, r[1] + 10.0);
            rt.frame(1.0 / 60.0);
            assert_eq!(settings::now().mixer, n);
        }
        assert!(at(&rt, "slider-Psicodelia").is_some() && at(&rt, "mixer-open").is_some());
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
        assert!(at(&rt, "choice-À direita").is_none() && page_of(DOCK) == 4);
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
    fn the_keycaster_has_its_page() {
        let mut rt = panel(Kind::Settings);
        let press = |rt: &mut Runtime<Panel>, key: &str, share: f32| {
            let r = at(rt, key).unwrap_or_else(|| panic!("no {key}"));
            let (x, y) = (r[0] + r[2] * share, r[1] + r[3] / 2.0);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.frame(1.0 / 60.0);
            rt.pointer_up(x, y);
            (0..15).for_each(|_| { rt.frame(1.0 / 60.0); });
            settings::now().cast
        };
        assert!(!press(&mut rt, "tab-Teclas", 0.5).on, "nobody hears the keyboard before being asked to");
        assert!(press(&mut rt, &format!("set-{CAST}"), 0.5).on);
        for (n, corner) in settings::CORNERS.iter().enumerate() {
            assert_eq!(press(&mut rt, &format!("choice-{}", corner.0), 0.5).corner, n);
        }
        let place = |i: usize| at(&rt, &format!("choice-{}", settings::CORNERS[i].0)).unwrap();
        assert!(place(0)[0] < place(1)[0] && place(0)[1] < place(2)[1] && place(1)[0] == place(3)[0]);
        assert_eq!(press(&mut rt, "slider-Tamanho das teclas", 0.999).size, settings::CAP.1);
        assert_eq!(press(&mut rt, "slider-Tempo na tela", 0.001).seconds, settings::SECONDS.0);
        assert_eq!(press(&mut rt, "slider-Linhas do histórico", 0.999).lines, settings::LINES.1);
        assert!(press(&mut rt, &format!("set-{}", CAST + 5), 0.5).quiet);
        press(&mut rt, &format!("set-{}", CAST + 6), 0.5);
        assert!(settings::now().accents);
        fits(&rt);
    }

    #[test]
    fn the_captions_have_their_page() {
        let mut rt = panel(Kind::Settings);
        let press = |rt: &mut Runtime<Panel>, key: &str, share: f32| {
            let r = at(rt, key).unwrap_or_else(|| panic!("no {key}"));
            let (x, y) = (r[0] + r[2] * share, r[1] + r[3] / 2.0);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.frame(1.0 / 60.0);
            rt.pointer_up(x, y);
            (0..15).for_each(|_| { rt.frame(1.0 / 60.0); });
            settings::now().captions
        };
        assert!(!press(&mut rt, "tab-Legenda", 0.5).on, "nobody hears the microphone before being asked to");
        assert!(press(&mut rt, &format!("set-{CAPTIONS}"), 0.5).on);
        assert_eq!(press(&mut rt, "choice-Computador", 0.5).source, 1);
        for (n, name) in settings::SPOKEN.iter().enumerate() {
            assert_eq!(press(&mut rt, &format!("choice-{}-{}", CAPTIONS + 2, name.0), 0.5).spoken, n);
        }
        for (n, name) in settings::TARGETS.iter().enumerate() {
            let c = press(&mut rt, &format!("choice-{}-{}", CAPTIONS + 3, name.0), 0.5);
            assert_eq!((c.target, c.spoken), (n, settings::SPOKEN.len() - 1));
        }
        assert!(!press(&mut rt, &format!("set-{}", CAPTIONS + 4), 0.5).original);
        assert_eq!(press(&mut rt, "slider-Tamanho da legenda", 0.999).size, settings::LETTERS.1);
        assert!(press(&mut rt, &format!("set-{}", CAPTIONS + 6), 0.5).top);
        settings::change(|s| s.text = settings::TEXT.1);
        rt.update(|_, tx| tx.request_poll());
        (0..15).for_each(|_| { rt.frame(1.0 / 60.0); });
        fits(&rt);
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
            (settings::now().language, PAGES[page_of(GENERAL)].name.now())
        };
        assert_eq!(press("choice-English"), (2, "General"));
        assert_eq!(press("choice-Português"), (1, "Geral"));
        assert_eq!(press("choice-Automático"), (0, "Geral"));
    }
}
