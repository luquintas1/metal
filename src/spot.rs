//! The spotlight: programs, windows, the settings of Windows, files, calculations and commands that start with "/".
use crate::lang::{Tr, tr};
use crate::clip::{self, Clip, Press};
use crate::frost::{self, Place};
use crate::hub::{Hub, Snap};
use crate::live::Live;
use crate::look::*;
use crate::metal::{Flow, metal, rippled};
use crate::panel::{self, Kind, Panel};
use crate::rates::Rates;
use crate::search::{self, Action, Found};
use crate::sp::{self, Spotify};
use crate::stremio::{self, After, Go, Stremio};
use crate::worker::SharedIndex;
use crate::yt::{self, Youtube};
use crate::{convert, dock, nvim, open, sys, system, tasks, timer};
use rune::{Align, AppHandle, Cx, DisplayTarget, El, Key, KeyEvent, OverlayPlacement, ScreenEdge, TextEdit, Tx, Waker, col, el, icon, row, text_input};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Tall enough for the rows with pictures, and for the commands that are seen at once
pub const SIZE: (f32, f32) = (700.0, {
    let (pictures, commands) = (yt::SHOWN as f32 * yt::ROW, SEEN as f32 * ROW);
    58.0 + 12.0 + 32.0 + 4.0 + if pictures > commands { pictures } else { commands }
});
const ROWS: usize = 8;
/// Commands. More would not fit in the screen, and the panel would take long to open
const SEEN: usize = 16;

/// Name, what it does, whether it asks again before doing it. The first name is the one `run` knows
const COMMANDS: [(Tr, Tr, bool); 22] = [
    (Tr::same("/yt"), Tr("Busca vídeos no YouTube. Ex.: /yt lofi", "Finds videos on YouTube. E.g. /yt lofi"), false),
    (Tr::same("/timer"), Tr("Conta o tempo na ilha. Ex.: /timer 10, /timer 1h30. Com 0, para", "Counts down on the island. E.g. /timer 10, /timer 1h30. 0 stops it"), false),
    (Tr::same("/sp"), Tr("Toca músicas do Spotify sem abrir o Spotify. Ex.: /sp tim maia", "Plays Spotify songs without opening Spotify. E.g. /sp tim maia"), false),
    (Tr::same("/stremio"), Tr("Filmes e séries dos seus addons. Ex.: /stremio matrix, /stremio addons", "Movies and series from your addons. E.g. /stremio matrix, /stremio addons"), false),
    (Tr::same("/nvim"), Tr("Abre um projeto no Neovim. Ex.: /nvim metal", "Opens a project in Neovim. E.g. /nvim metal"), false),
    (Tr::same("/twitter"), Tr("Abre o X em uma janela própria", "Opens X in a window of its own"), false),
    (Tr::same("/config"), Tr("Tema, cor, cantos, espaço entre janelas e o que o metal mostra", "Theme, color, corners, space between windows and what metal shows"), false),
    (Tr::same("/spotify"), Tr("Configura o Spotify: a chave do Soloist e a sua conta", "Sets up Spotify: the Soloist key and your account"), false),
    (Tr("/rede", "/network"), Tr("Mostra se há internet, o Bluetooth, o volume e os interruptores", "Shows the internet, Bluetooth, the volume and the switches"), false),
    (Tr("/notificacoes", "/notifications"), Tr("As notificações que já passaram, para abrir, responder ou limpar", "The notifications that came before, to open, answer or clear"), false),
    (Tr("/processos", "/processes"), Tr("Quanto cada programa usa, e fecha um. Ex.: /processos chrome", "What each program uses, and closes one. E.g. /processes chrome"), false),
    (Tr::same("/mixer"), Tr("O som de cada programa, em metal líquido que dança com ele", "The sound of each program, in liquid metal that dances with it"), false),
    (Tr("/janelas", "/windows"), Tr("Liga ou desliga a organização automática das janelas", "Turns the automatic arranging of windows on or off"), false),
    (Tr("/teclas", "/keycast"), Tr("Mostra na tela as teclas que você aperta, ou para de mostrar", "Shows the keys you press on the screen, or stops showing them"), false),
    (Tr("/acentos", "/accents"), Tr("Segurar uma letra mostra os acentos dela, ou volta a repetir", "Holding a letter shows its accents, or repeats it again"), false),
    (Tr("/legenda", "/captions"), Tr("Escreve na tela o que você fala, e traduz, ou para de escrever", "Writes what you say on the screen, and translates it, or stops"), false),
    (Tr("/barra", "/taskbar"), Tr("Mostra ou esconde a barra do Windows", "Shows or hides the Windows taskbar"), false),
    (Tr("/bloquear", "/lock"), Tr("Bloqueia a sessão", "Locks the session"), false),
    (Tr("/suspender", "/sleep"), Tr("Suspende o computador", "Puts the computer to sleep"), false),
    (Tr("/reiniciar", "/restart"), Tr("Reinicia o computador", "Restarts the computer"), true),
    (Tr("/desligar", "/shutdown"), Tr("Desliga o computador", "Shuts the computer down"), true),
    (Tr("/sair", "/quit"), Tr("Fecha o metal e devolve a barra do Windows", "Closes metal and brings the Windows taskbar back"), false),
];

/// The ones that start like this, in the language of Metal. The names in the other one work too, but
/// only when they are what was meant
fn commands(query: &str) -> Vec<usize> {
    let named = |name: fn(Tr) -> &'static str| (0..COMMANDS.len()).filter(|&i| name(COMMANDS[i].0).starts_with(query)).collect::<Vec<_>>();
    let ours = named(Tr::now);
    if ours.is_empty() { named(Tr::other) } else { ours }
}

pub struct Spot {
    pub hub: Arc<Hub>,
    pub index: SharedIndex,
    pub yt: Arc<Youtube>,
    pub sp: Arc<Spotify>,
    pub stremio: Arc<Stremio>,
    pub tasks: tasks::Page,
    pub rates: Arc<Rates>,
    pub live: Arc<Live>,
    pub flow: Flow,
    pub me: Option<AppHandle<Spot>>,
    pub panel: Option<AppHandle<Panel>>,
    pub query: TextEdit,
    pub found: Vec<Found>,
    pub commands: Vec<usize>,
    pub clip: Clip,
    pub picked: usize,
    pub sure: bool,
    pub usage: HashMap<String, u32>,
    pub closed: Instant,
    pub seen: u64,
    /// None until it opens for the first time
    pub entrance: Option<Entrance>,
}

fn usage_file() -> PathBuf {
    // Vidro came before Metal: what was learned there is worth here
    let old = crate::local().with_file_name("Vidro").join("usage.txt");
    if old.exists() { old } else { crate::local().join("usage.txt") }
}

pub fn load_usage() -> HashMap<String, u32> {
    let text = std::fs::read_to_string(usage_file()).unwrap_or_default();
    text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(n, k)| Some((k.to_string(), n.parse().ok()?))).collect()
}

fn learn(s: &mut Spot, key: String) {
    *s.usage.entry(key).or_default() += 1;
    let text: String = s.usage.iter().map(|(k, n)| format!("{n}\t{k}\n")).collect();
    let file = usage_file();
    let _ = file.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(file, text);
}

pub fn setup(s: &mut Spot, waker: Waker) {
    s.yt.listen(waker.clone());
    s.sp.listen(waker.clone());
    s.stremio.listen(waker.clone());
    s.tasks.watch.listen(waker.clone());
    s.rates.listen(waker.clone());
    s.clip.all.listen(waker.clone());
    s.hub.listen(waker);
}

/// Whether what is typed looks for videos, songs or films, that come with pictures
fn pictured(typed: &str) -> bool {
    yt::wanted(typed).is_some() || sp::wanted(typed).is_some() || stremio::wanted(typed).is_some()
}

/// The same search again, for rates that have just come
fn renew(s: &mut Spot) {
    let picked = s.picked;
    refresh(s);
    s.picked = picked.min(count(s).saturating_sub(1));
}

/// Only to draw the icons, videos and songs that arrive while it is open
pub fn poll(s: &mut Spot, _: f64, tx: &mut Tx) -> bool {
    if let Some(song) = s.sp.hurried() {
        s.sp.play(&song);
        tx.close_window();
    }
    let version = s.hub.icons_ready() + s.yt.version() + s.sp.version() + s.stremio.version() + s.rates.version() + s.clip.all.version();
    let shown = s.me.as_ref().is_some_and(|m| m.is_visible());
    let pictured = s.clip.open || pictured(&s.query.text);
    if s.rates.news() && shown && !s.found.is_empty() {
        renew(s);
    }
    let news = std::mem::replace(&mut s.seen, version) != version && shown && (!s.found.is_empty() || pictured);
    if news && s.clip.open {
        s.picked = s.clip.again(&s.query.text, s.picked);
    }
    if news && pictured {
        // The panel grows when they come
        animate(tx);
    }
    if tasks::wanted(&s.query.text).is_some() {
        // Below the first one, or with a question on it, it has been chosen
        s.tasks.touched = s.picked > 0 || s.sure;
        return s.tasks.follow() && shown || news;
    }
    news
}

pub fn toggle(s: &mut Spot, tx: &mut Tx) {
    let Some(me) = &s.me else { return };
    // A click on the logo takes the focus, which has just closed it
    if me.is_visible() || s.closed.elapsed() < Duration::from_millis(200) {
        return tx.close_window();
    }
    s.query.clear();
    s.clip.turn(false);
    refresh(s);
    open(s, tx);
}

/// What was copied, in place of the search, or the other way around. Nothing is typed yet in either
pub fn history(s: &mut Spot, on: bool) {
    s.query.clear();
    s.clip.turn(false);
    // Whatever was being looked for is over
    refresh(s);
    s.clip.turn(on);
    refresh(s);
}

/// Something done to one of the copies, or to all, is on the screen at once
fn change(s: &mut Spot, i: usize, f: fn(&mut Clip, usize)) {
    f(&mut s.clip, i);
    s.picked = s.clip.again(&s.query.text, s.picked);
}

/// With the mouse, which takes the focus out of the field
fn clicked(s: &mut Spot, i: usize, f: fn(&mut Clip, usize), tx: &mut Tx) {
    change(s, i, f);
    s.query.focused = true;
    tx.focus("query", false);
    animate(tx);
}

/// The keys that come with Alt
fn pressed(s: &mut Spot, press: Press, tx: &mut Tx) {
    if s.me.as_ref().is_some_and(|m| !m.is_visible()) {
        return;
    }
    let n = count(s);
    match press {
        Press::Switch => history(s, !s.clip.open),
        Press::Enter => run(s, tx),
        Press::Down if n > 0 => s.picked = (s.picked + 1) % n,
        Press::Up if n > 0 => s.picked = (s.picked + n - 1) % n,
        _ => {}
    }
    animate(tx);
}

/// As it was before a film that did not open. `restore` puts its page back
pub fn come_back(s: &mut Spot, tx: &mut Tx, typed: &str, picked: usize, restore: impl FnOnce(&mut Spot)) {
    // The user is already looking for something else
    if s.me.as_ref().is_none_or(|m| m.is_visible()) {
        return;
    }
    s.query = TextEdit::new(typed);
    s.found.clear();
    s.commands.clear();
    restore(s);
    (s.picked, s.sure) = (picked, false);
    open(s, tx);
}

fn open(s: &mut Spot, tx: &mut Tx) {
    frost::shoot(Place::Middle);
    frost::shoot(Place::Settings);
    s.query.focused = true;
    s.flow.stir();
    s.entrance = Some(Entrance::new());
    let place = OverlayPlacement::Edge { edge: ScreenEdge::Top, margin: MIDDLE, align: Align::Center, inset: 0.0 };
    let me = s.me.as_ref().unwrap();
    let to = me.clone();
    s.clip.start(move |press| to.update(move |s, tx| pressed(s, press, tx)));
    me.place(DisplayTarget::UnderPointer, place);
    me.open();
    tx.focus("query", false);
}

/// Alt+Space opens it, but not while a game has the screen: there the keys are the game's
pub fn shortcut(hub: &Hub, me: AppHandle<Spot>, chord: &'static str) {
    let (tell, games) = std::sync::mpsc::channel();
    *hub.game.lock().unwrap() = Some(tell);
    std::thread::spawn(move || {
        let mut mine = None;
        let mut game = false;
        loop {
            if game {
                if let Some(id) = mine.take() {
                    let _ = me.unregister_shortcut(id);
                }
            } else if mine.is_none() && let Ok(chord) = chord.parse() {
                mine = me.register_shortcut(chord, toggle).ok();
            }
            // Not yet: metal is still starting, or another program has it
            let wait = if mine.is_none() && !game { Duration::from_millis(500) } else { Duration::MAX };
            game = match games.recv_timeout(wait) {
                Ok(new) => new,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => game,
                Err(_) => return,
            };
        }
    });
}

pub fn on_focus(s: &mut Spot, focused: bool, tx: &mut Tx) {
    if !focused {
        s.closed = Instant::now();
        s.yt.clear();
        s.sp.clear();
        s.stremio.clear();
        s.tasks.close();
        s.rates.rest();
        s.clip.leave();
        tx.close_window();
    }
}

/// What comes after `/timer`, if that is what was typed
fn timing(typed: &str) -> Option<&str> {
    let (word, rest) = typed.trim_start().split_once(char::is_whitespace)?;
    word.eq_ignore_ascii_case("/timer").then_some(rest.trim())
}

/// The open windows, as the search knows them
fn opened(snap: &Snap, index: &search::Index) -> Vec<open::Open> {
    let each = |w: &crate::hub::Window| {
        let space = snap.wm.as_ref().and_then(|wm| wm.windows.iter().find(|x| x.0 == w.handle)).map_or("", |x| &x.2);
        let stem = std::path::Path::new(&w.exe).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        open::open(w.handle.to_string(), w.title.clone(), space.into(), open::find(&index.apps, &w.app_id, &w.exe), &stem, &w.exe)
    };
    snap.windows.iter().map(each).collect()
}

pub fn refresh(s: &mut Spot) {
    (s.picked, s.sure) = (0, false);
    s.found.clear();
    s.commands.clear();
    s.rates.rest();
    if s.clip.open {
        // Nobody measures the programs behind it
        s.tasks.close();
        return s.clip.search(&s.query.text);
    }
    if let Some(wanted) = yt::wanted(&s.query.text) {
        return s.yt.search(wanted);
    }
    s.yt.clear();
    if let Some(wanted) = sp::wanted(&s.query.text) {
        return s.sp.search(wanted);
    }
    s.sp.clear();
    if let Some(wanted) = stremio::wanted(&s.query.text) {
        return s.stremio.search(wanted);
    }
    s.stremio.clear();
    if let Some(wanted) = tasks::wanted(&s.query.text) {
        return s.tasks.look(&s.hub, wanted);
    }
    s.tasks.close();
    if let Some(wanted) = nvim::wanted(&s.query.text).filter(|_| nvim::there()) {
        let index = s.index.read().unwrap().clone();
        s.found = nvim::search(&index.projects, &index.files, &s.usage, wanted, &crate::home(), ROWS);
        return;
    }
    let query = s.query.text.trim().to_lowercase();
    if query.starts_with('/') {
        let query = if timing(&query).is_some() { "/timer" } else { &query };
        s.commands = commands(query);
        s.commands.retain(|&i| sp::there() || !COMMANDS[i].0.0.starts_with("/sp"));
        s.commands.retain(|&i| nvim::there() || COMMANDS[i].0.0 != "/nvim");
        return;
    }
    let index = s.index.read().unwrap().clone();
    let open = opened(&s.hub.snap(), &index);
    s.found = search::search(&index, &open, &s.usage, &query, &crate::home(), ROWS);
    convert::answer(&query, &mut s.found, &s.rates, ROWS);
}

fn count(s: &Spot) -> usize {
    if s.clip.open { s.clip.shown.len() } else if yt::wanted(&s.query.text).is_some() { s.yt.ready().len() } else if sp::wanted(&s.query.text).is_some() { s.sp.ready().len() } else if stremio::wanted(&s.query.text).is_some() { s.stremio.ready().len() } else if tasks::wanted(&s.query.text).is_some() { s.tasks.lines.len() } else { s.found.len().max(s.commands.len()) }
}

fn set_up_spotify() {
    panel::settle(panel::SPOTIFY);
}

fn run(s: &mut Spot, tx: &mut Tx) {
    if s.clip.open {
        if s.clip.paste(s.picked) {
            tx.close_window();
        }
        return;
    }
    if yt::wanted(&s.query.text).is_some() {
        if let Some(video) = s.yt.ready().get(s.picked) {
            yt::play(video);
            tx.close_window();
        }
        return;
    }
    if sp::wanted(&s.query.text).is_some() {
        if s.sp.needs_login() && s.sp.needs_setup() {
            tx.close_window();
            set_up_spotify();
        } else if s.sp.needs_login() {
            // The browser comes to the front, and this closes
            s.sp.login();
        } else if let Some(song) = s.sp.ready().get(s.picked) {
            s.sp.play(song);
            tx.close_window();
        } else {
            s.sp.hurry();
        }
        return;
    }
    if stremio::wanted(&s.query.text).is_some() {
        let removes = s.stremio.ready().get(s.picked).is_some_and(|r| matches!(r.go, Go::Remove(_)));
        if removes && !s.sure {
            s.sure = true;
            return;
        }
        match s.stremio.go(s.picked, s.me.clone()) {
            After::Stay => {}
            After::Fresh => (s.picked, s.sure) = (0, false),
            After::Close => tx.close_window(),
            After::Type(text) => {
                s.query = TextEdit::new(text);
                s.query.focused = true;
                refresh(s);
            }
        }
        return animate(tx);
    }
    if tasks::wanted(&s.query.text).is_some() {
        return s.tasks.press(s.picked, &mut s.sure, true);
    }
    if let Some(&i) = s.commands.get(s.picked) {
        let (name, _, ask) = COMMANDS[i];
        if ask && !s.sure {
            s.sure = true;
            return;
        }
        let time = timing(&s.query.text).and_then(timer::parse);
        let (name, shown) = (name.0, name.now());
        if name == "/yt" || name == "/sp" || name == "/stremio" || name == "/nvim" || name == "/processos" || name == "/timer" && time.is_none() {
            // Ready for what to look for, or for how long
            s.query = TextEdit::new(format!("{shown} "));
            s.query.focused = true;
            return refresh(s);
        }
        tx.close_window();
        match name {
            "/timer" => s.live.start_timer(time.unwrap_or_default()),
            "/twitter" => twitter(&s.hub.snap()),
            "/config" => if let Some(p) = &s.panel { p.update(|s, tx| panel::toggle(s, tx, Kind::Settings)) },
            "/rede" => if let Some(p) = &s.panel { p.update(|s, tx| panel::toggle(s, tx, Kind::Quick)) },
            "/notificacoes" => if let Some(p) = &s.panel { p.update(|s, tx| panel::toggle(s, tx, Kind::Notices)) },
            "/spotify" => set_up_spotify(),
            "/janelas" => crate::settings::change(|s| s.tiles = !s.tiles),
            "/teclas" => crate::settings::change(|s| s.cast.on = !s.cast.on),
            "/acentos" => crate::settings::change(|s| s.accents = !s.accents),
            "/legenda" => crate::captions::toggle(),
            "/mixer" => crate::lava::summon(),
            "/barra" => crate::bar::toggle_taskbar(&s.hub),
            "/bloquear" => sys::lock(),
            "/suspender" => sys::suspend(false),
            "/reiniciar" => sys::shutdown(&["/r", "/t", "0"]),
            "/desligar" => sys::shutdown(&["/s", "/t", "0"]),
            _ => crate::quit(),
        }
        return;
    }
    let Some(action) = s.found.get(s.picked).map(|f| f.action.clone()) else { return };
    if action == Action::Wait {
        s.rates.retry();
        return refresh(s);
    }
    tx.close_window();
    match action {
        Action::Window(id) => {
            if let Ok(handle) = id.parse() {
                dock::go(&s.hub.snap(), handle);
            }
        }
        Action::App(id) => {
            sys::open(format!(r"shell:AppsFolder\{id}"), "");
            learn(s, id);
        }
        Action::File(path) => {
            let path = path.to_string_lossy().into_owned();
            sys::open(path.clone(), "");
            learn(s, path);
        }
        Action::Setting(target) => {
            system::open(target);
            learn(s, target.into());
        }
        Action::Nvim(project) => {
            nvim::open(project.as_deref());
            if project.is_some() {
                learn(s, search::key(&Action::Nvim(project)));
            }
        }
        Action::Copy(text) => sys::copy(&text),
        Action::Wait => {}
        Action::Web(query) => {
            sys::open(format!("https://www.google.com/search?q={}", stremio::encode(&query)), "");
        }
    }
}

/// The site as an app of the default browser, in a window without tabs. Goes to it if it is already open
fn twitter(snap: &Snap) {
    if let Some(w) = snap.windows.iter().find(|w| is_twitter(w)) {
        return dock::go(snap, w.handle);
    }
    let browser = sys::browser().unwrap_or_default();
    match as_app(&browser) {
        Some(args) => sys::open(browser, args),
        None => sys::open("https://x.com", ""),
    }
}

/// Firefox: "Mozilla.Firefox_...!App:taskbartab-<id>", where only the title tells the site.
/// The ones made from Chromium: "MSEdge.x.com_/"
fn is_twitter(w: &crate::hub::Window) -> bool {
    w.app_id.contains(".x.com") || w.app_id.contains("taskbartab-") && w.title.contains(" / X")
}

/// What opens the site without tabs, in the browsers that can
fn as_app(browser: &str) -> Option<&'static str> {
    match std::path::Path::new(browser).file_stem()?.to_str()?.to_lowercase().as_str() {
        // It looks for the app by the site when it does not know the id, and creates it the first time
        "firefox" => Some("-taskbar-tab x -new-window https://x.com -container 0"),
        "msedge" | "chrome" | "brave" | "vivaldi" | "chromium" => Some("--app=https://x.com"),
        _ => None,
    }
}

fn on_key(s: &mut Spot, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let n = count(s);
    // When another program does not let it be caught before
    if matches!(&ev.key, Key::Text(c) if c == "4") && ev.mods.alt && !ev.mods.ctrl && !ev.mods.shift {
        pressed(s, Press::Switch, tx);
        return true;
    }
    if s.clip.open {
        // In the middle of what is typed it is still a letter that goes
        let end = s.query.focus == s.query.text.len() && s.query.anchor == s.query.focus;
        match ev.key {
            Key::Escape => history(s, false),
            Key::Command('p') => change(s, s.picked, Clip::pin),
            Key::Delete if ev.mods.ctrl && ev.mods.shift => change(s, s.picked, |c, _| c.clear()),
            Key::Delete if end && !ev.mods.ctrl => change(s, s.picked, Clip::remove),
            Key::Down | Key::Tab | Key::Up if n > 0 => {
                (s.clip.sure, s.clip.full) = (false, false);
                s.picked = (s.picked + if ev.key == Key::Up { n - 1 } else { 1 }) % n;
            }
            _ => return false,
        }
        animate(tx);
        return true;
    }
    match ev.key {
        Key::Down | Key::Tab if n > 0 => (s.picked, s.sure) = ((s.picked + 1) % n, false),
        Key::Up if n > 0 => (s.picked, s.sure) = ((s.picked + n - 1) % n, false),
        Key::Escape => match s.stremio.back() {
            Some(picked) => (s.picked, s.sure) = (picked, false),
            None => tx.close_window(),
        },
        _ => return false,
    }
    animate(tx);
    true
}

/// What was typed is on the screen at once, with its results. Only the edges of the panel and the
/// mark of the picked row take a moment to follow
fn on_change(s: &mut Spot, tx: &mut Tx) {
    refresh(s);
    animate(tx);
}

/// Of a row without a picture
const ROW: f32 = 42.0;
/// Around the list of rows
const PAD: f32 = 6.0;

/// The rows show at once, over the mark of the picked one. `place` counts from the first on the screen
fn list(place: usize, height: f32) -> El {
    at_once(col().key("list").w_full().padding(PAD)).instant_changes().child(mark(place, height))
}

/// One for all the rows, so it glides between them
fn mark(place: usize, height: f32) -> El {
    at_once(el().key("picked").pin(Some(PAD), Some(PAD + place as f32 * height), Some(PAD), None).h(height).radius(radius() * 0.6).fill(raised())
        .animated_changes().child(at_once(metal(0.0)).absolute(0.0, height / 2.0 - 10.0).size(3.0, 20.0).radius(1.5)))
}

/// What every row is, whatever it shows: it can be picked, and a click runs it
fn choice(s: &Spot, i: usize, height: f32, title: &str) -> El {
    let out = at_once(row().key(format!("row-{i}"))).role("option").label(title.to_string())
        .w_full().h(height).pl(14.0).pr(14.0).radius(radius() * 0.6).gap(12.0).center_y()
        .on_press(move |s: &mut Spot, tx: &mut Tx| {
            if s.picked != i {
                (s.picked, s.sure) = (i, false);
            }
            run(s, tx);
        });
    if i == s.picked { out } else { out.hover_fill(hover()) }
}

fn line_of(s: &Spot, i: usize, icon: El, title: &str, sub: String) -> El {
    let on = i == s.picked;
    let out = choice(s, i, ROW, title)
        .child(icon)
        .child(t(title, STRONG, if on { ink() } else { muted() }).truncate())
        .child(t(sub, SMALL, faint()).grow(1.0).truncate());
    if on { out.child(t("↵", BODY, accent())) } else { out }
}

/// In place of the rows, why there are none
fn why(text: String) -> El {
    at_once(col().key("list").w_full().padding(PAD))
        .child(at_once(row().key("why")).w_full().h(ROW).px(14.0).center_y().child(t(text, BODY, faint())))
}

/// The videos, or why there are none yet
fn videos(s: &Spot) -> El {
    let (all, waiting) = s.yt.videos();
    if all.is_empty() {
        return why(if waiting { tr("buscando...", "searching...") } else { tr("nenhum vídeo encontrado, ou o YouTube não respondeu", "no videos found, or YouTube didn't answer") }.into());
    }
    let first = (s.picked + 1).saturating_sub(yt::SHOWN);
    let rows = all.iter().enumerate().skip(first).take(yt::SHOWN)
        .map(|(i, v)| choice(s, i, yt::ROW, &v.title).child(s.yt.picture(v)).child(words(s, i, &v.title, &v.about)));
    // These answer what was typed before
    list(s.picked - first, yt::ROW).opacity(if waiting { 0.4 } else { 1.0 }).children(rows.collect::<Vec<_>>())
}

/// Beside a picture
fn words(s: &Spot, i: usize, title: &str, about: &str) -> El {
    col().min_w(0.0).grow(1.0).gap(5.0)
        .child(t(title.to_string(), STRONG, if i == s.picked { ink() } else { muted() }).w_full().truncate())
        .child(t(about.to_string(), SMALL, faint()).w_full().truncate())
}

/// The songs, or the way to them
fn songs(s: &Spot) -> El {
    let (all, waiting) = s.sp.songs();
    if s.sp.needs_login() {
        let text = s.sp.why();
        return list(0, ROW).child(choice(s, 0, ROW, &text).child(glyph("♪")).child(t(text, BODY, ink()).grow(1.0).truncate()).child(t("↵", BODY, accent())));
    }
    if all.is_empty() {
        return why(s.sp.why());
    }
    let first = (s.picked + 1).saturating_sub(yt::SHOWN);
    let rows = all.iter().enumerate().skip(first).take(yt::SHOWN)
        .map(|(i, v)| choice(s, i, yt::ROW, &v.title).child(s.sp.picture(v)).child(words(s, i, &v.title, &v.about)).child(t(v.length.clone(), SMALL, faint())));
    list(s.picked - first, yt::ROW).opacity(if waiting { 0.4 } else { 1.0 }).children(rows.collect::<Vec<_>>())
}

/// Films, series, episodes, where to watch them, or the addons
fn films(s: &Spot) -> El {
    let (all, stale, why_not) = s.stremio.page();
    if all.is_empty() {
        return why(why_not.into());
    }
    let first = (s.picked + 1).saturating_sub(yt::SHOWN);
    let rows = all.iter().enumerate().skip(first).take(yt::SHOWN).map(|(i, r)| {
        let side = if s.sure && i == s.picked { tr("enter de novo remove", "enter again removes it") } else { &r.side };
        choice(s, i, yt::ROW, &r.title).child(s.stremio.picture(r)).child(words(s, i, &r.title, &r.about)).child(t(side, SMALL, faint()))
    });
    list(s.picked - first, yt::ROW).opacity(if stale { 0.4 } else { 1.0 }).children(rows.collect::<Vec<_>>())
}

/// The open programs, and what each one uses
fn programs(s: &Spot) -> El {
    if s.tasks.lines.is_empty() {
        return why(s.tasks.why().into());
    }
    let first = (s.picked + 1).saturating_sub(ROWS);
    let rows = s.tasks.lines.iter().enumerate().skip(first).take(ROWS).map(|(i, l)| {
        let (on, p) = (i == s.picked, &l.program);
        let (about, loud) = s.tasks.about(l, on && s.sure, tr("enter de novo", "enter again"));
        choice(s, i, ROW, &p.name).child(dock::picture(&s.hub, &p.icon, &p.name, 20.0)).child(tasks::name(l, on).truncate())
            .child(t(about, SMALL, if loud { accent() } else { faint() }).grow(1.0).truncate()).child(tasks::number(l, tasks::By::Cpu, true)).child(tasks::number(l, tasks::By::Memory, false))
    });
    // Under the mouse nobody changes places
    list(s.picked - first, ROW).on_hover_change(|s: &mut Spot, on, _: &mut Tx| s.tasks.over = on).children(rows.collect::<Vec<_>>())
}

/// What was copied. The picked one can be pinned, or forgotten
fn copied(s: &Spot) -> El {
    let all = &s.clip.shown;
    if all.is_empty() {
        return why(s.clip.why(&s.query.text).into());
    }
    let first = (s.picked + 1).saturating_sub(yt::SHOWN);
    let rows = all.iter().enumerate().skip(first).take(yt::SHOWN).map(|(i, e)| {
        let button = |key: &'static str, label: &'static str, go: fn(&mut Clip, usize), sign: El| at_once(el().key(key)).role("button").label(label).size(26.0, 26.0).radius(radius() * 0.4).center().hover_fill(hover())
            .on_press(move |s: &mut Spot, tx: &mut Tx| {
                clicked(s, i, go, tx);
            }).child(sign);
        let line = choice(s, i, yt::ROW, &e.title()).child(e.picture()).child(words(s, i, &e.title(), &e.about()));
        if i == s.picked {
            line.child(button("pin", if e.pinned { tr("Desafixar", "Unpin") } else { tr("Fixar", "Pin") }, Clip::pin, clip::pin_icon(e.pinned)))
                .child(button("forget", tr("Apagar do histórico", "Remove from the history"), Clip::remove, icon(&CLOSE, 11.0).color(faint())))
        } else if e.pinned {
            line.child(at_once(el()).size(26.0, 26.0).center().child(clip::pin_icon(true)))
        } else {
            line
        }
    });
    list(s.picked - first, yt::ROW).children(rows.collect::<Vec<_>>())
}

fn glyph(s: &'static str) -> El {
    el().size(20.0, 20.0).center().child(t(s, STRONG, accent()))
}

fn hint(key: &'static str, what: &'static str) -> El {
    at_once(row()).gap(6.0).child(at_once(t(key, SMALL, muted()))).child(at_once(t(what, SMALL, faint())))
}

/// Of the history, with the way to empty it at the end
fn kept_hints(s: &Spot) -> Vec<El> {
    let pinned = s.clip.shown.get(s.picked).is_some_and(|e| e.pinned);
    let mut out = vec![hint("enter", if s.clip.pastes() { tr("colar", "paste") } else { tr("copiar", "copy") })];
    if s.clip.full {
        out.push(at_once(t(tr("não cabe mais nenhum fixado", "no room for more pinned ones"), SMALL, accent())));
    } else {
        out.extend([hint("ctrl+p", if pinned { tr("desafixar", "unpin") } else { tr("fixar", "pin") }), hint("del", tr("apagar", "remove")), hint("esc", tr("voltar", "back"))]);
    }
    out.push(at_once(el()).grow(1.0));
    if s.clip.shown.iter().any(|e| !e.pinned) {
        let (text, color) = if s.clip.sure { (tr("limpar mesmo?", "really clear?"), accent()) } else { (tr("limpar tudo", "clear all"), faint()) };
        out.push(at_once(row().key("clear")).role("button").label(tr("Limpar o histórico", "Clear the history")).h(22.0).px(8.0).center_y().radius(radius() * 0.3).hover_fill(hover())
            .on_press(|s: &mut Spot, tx: &mut Tx| {
                clicked(s, 0, |c, _| c.clear(), tx);
            }).child(at_once(t(text, SMALL, color))));
    }
    out
}

pub fn view(s: &Spot, cx: &mut Cx<Spot>) -> El {
    let field = text_input(&s.query, sized(LARGE.lh(24.0))).key("query").label(tr("Pesquisar", "Search")).single_line().grow(1.0)
        .color(ink()).caret_color(accent())
        .placeholder(if s.clip.open { tr("o que você copiou", "what you copied") } else { tr("apps, janelas, configurações, arquivos, contas ou /comandos", "apps, windows, settings, files, math or /commands") }, faint())
        .on_edit(|s: &mut Spot| &mut s.query)
        .on_input_key(on_key)
        .on_input_change(on_change)
        .on_submit(run);
    let mut panel = col().key("panel").role("listbox").w_full().fill(crate::look::bg()).clip_rounded(radius())
        .children(frost::sheet(Place::Middle, SIZE))
        .on_press(|_: &mut Spot| {})
        .child(row().w_full().h(58.0).px(20.0).gap(14.0).center_y().child(t("❯", LARGE, accent())).child(field));
    let copies = s.clip.open;
    let (youtube, spotify) = (!copies && yt::wanted(&s.query.text).is_some(), !copies && sp::wanted(&s.query.text).is_some());
    let stremio = !copies && stremio::wanted(&s.query.text).is_some();
    let processes = !copies && tasks::wanted(&s.query.text).is_some();
    if copies {
        panel = panel.child(at_once(rule().key("list-rule"))).child(copied(s));
    } else if youtube {
        panel = panel.child(at_once(rule().key("list-rule"))).child(videos(s));
    } else if spotify {
        panel = panel.child(at_once(rule().key("list-rule"))).child(songs(s));
    } else if stremio {
        panel = panel.child(at_once(rule().key("list-rule"))).child(films(s));
    } else if processes {
        panel = panel.child(at_once(rule().key("list-rule"))).child(programs(s));
    } else if count(s) > 0 {
        let first = if s.commands.is_empty() { 0 } else { (s.picked + 1).saturating_sub(SEEN) };
        let mut list = list(s.picked - first, ROW);
        for (i, f) in s.found.iter().enumerate() {
            let icon = match &f.action {
                Action::Copy(_) | Action::Wait => glyph("="),
                Action::Web(_) => glyph("?"),
                Action::Nvim(None) => glyph("❯"),
                _ => dock::picture(&s.hub, &f.row.icon, &f.row.title, 20.0),
            };
            list = list.child(line_of(s, i, icon, &f.row.title, f.row.sub.clone()));
        }
        for (i, &c) in s.commands.iter().enumerate().skip(first).take(SEEN) {
            let (name, what, _) = COMMANDS[c];
            let sub = match timing(&s.query.text).and_then(timer::parse) {
                Some(time) if time.is_zero() => tr("Para o timer", "Stops the timer").into(),
                Some(time) => tr!("Começa a contar {}", "Starts a timer of {}", timer::show(time)),
                None if s.sure && i == s.picked => tr("Enter de novo confirma", "Enter again confirms").into(),
                None => what.into(),
            };
            list = list.child(line_of(s, i, glyph("/"), &name.now()[1..], sub));
        }
        panel = panel.child(at_once(rule().key("list-rule"))).child(list);
    }
    panel = panel.child(rule().key("hints-rule")).child(
        row().key("hints").w_full().h(30.0).px(20.0).gap(18.0).center_y().fill(crate::look::panel())
            .child(hint("↑↓", tr("escolher", "choose"))).children(if copies { kept_hints(s) } else { vec![
                hint("enter", if youtube { tr("assistir", "watch") } else if spotify { tr("tocar", "play") } else if processes { tr("fechar o programa", "close the program") } else { tr("abrir", "open") }), hint("esc", if stremio && s.stremio.is_inside() { tr("voltar", "back") } else { tr("fechar", "close") }), hint("/", tr("comandos", "commands")), hint("alt+4", tr("copiados", "copied")),
            ] }),
    );
    // The part below the panel is empty, but it is still this window
    let mut all = el().w_full().padding(2.0);
    if let Some(e) = s.entrance.as_ref().filter(|_| !cx.is_reduced_motion()) {
        all = all.live_opacity(&e.fade).live_offset(&e.slide);
    }
    col().w_full().h_full().on_press(|_: &mut Spot, tx: &mut Tx| tx.close_window())
        .child(all.child(panel).child(rippled(2.0, 420.0).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(radius() + 2.0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::film::{STEP, at, glides, roll};
    use rune::{App, AppSpec, Env, Runtime};

    fn spot() -> Runtime<Spot> {
        let state = Spot {
            hub: Default::default(), index: Default::default(), yt: Default::default(), sp: Default::default(), stremio: Default::default(), tasks: Default::default(), rates: Default::default(), live: Arc::new(Live::new(Default::default())), flow: Flow::default(), me: None, panel: None, query: TextEdit::new(""), found: vec![], commands: vec![], clip: Clip::default(),
            picked: 0, sure: false, usage: HashMap::new(), closed: Instant::now(), seen: 0, entrance: None,
        };
        let spec = AppSpec::<Spot> { poll: Some(poll), ..AppSpec::without_init("spot", SIZE, view) };
        let mut rt = App::new(spec).with_state(state).headless_runtime(SIZE, Env::default());
        rt.update(|s, tx| {
            s.query.focused = true;
            tx.focus("query", false);
        });
        roll(&mut rt, "");
        rt
    }

    fn press(rt: &mut Runtime<Spot>, key: Key) {
        rt.key(KeyEvent { key, mods: Default::default() });
    }

    #[test]
    fn twitter_opens_in_the_default_browser() {
        assert!(as_app(r"C:\Program Files\Firefox\firefox.exe").unwrap().starts_with("-taskbar-tab"));
        assert!(as_app(r"C:\e\msedge.exe").unwrap().starts_with("--app="));
        assert_eq!(as_app(r"C:\o\other.exe"), None);
        assert_eq!(as_app(""), None);
    }

    #[test]
    fn twitter_finds_only_its_own_window() {
        let is = |app_id: &str, title: &str| is_twitter(&crate::hub::Window { handle: 1, title: title.into(), app_id: app_id.into(), exe: String::new() });
        assert!(is("Mozilla.Firefox_n80bbvh6b1yt2!App:taskbartab-ab35", "(1) Página inicial / X — X in Mozilla Firefox"));
        assert!(is("MSEdge.x.com_/", "X"));
        assert!(!is("Mozilla.Firefox_n80bbvh6b1yt2!App", "Página inicial / X — Mozilla Firefox"));
        assert!(!is("Mozilla.Firefox_n80bbvh6b1yt2!App:taskbartab-b3e7", "GitHub — GitHub in Mozilla Firefox"));
    }

    #[test]
    fn the_timer_starts_from_here() {
        let mut rt = spot();
        let mut go = |text: &str| {
            rt.update(|s, tx| {
                s.query = TextEdit::new(text);
                s.query.focused = true;
                refresh(s);
                assert_eq!(s.commands.len(), 1, "{text}");
                run(s, tx);
            });
            (rt.state.query.text.clone(), rt.state.live.state().timer.map(|t| t.total.as_secs()))
        };
        // Without a time it waits for one
        assert_eq!(go("/timer"), ("/timer ".into(), None));
        assert_eq!(go("/timer abc"), ("/timer ".into(), None));
        assert_eq!(go("/timer 1h30").1, Some(5400));
        assert_eq!(go("/timer 0").1, None);
    }

    #[test]
    fn the_rates_take_the_place_of_the_wait() {
        let mut rt = spot();
        rt.update(|s, _| {
            s.rates.pretend_none();
            s.query = TextEdit::new("50 usd em brl");
            refresh(s);
            assert_eq!((s.found.len(), &s.found[0].action), (2, &Action::Wait));
            s.picked = 1;
            s.rates.pretend(false);
            renew(s);
            assert_eq!((s.found.len(), s.picked, &s.found[0].action), (2, 1, &Action::Copy("280,00".into())));
        });
    }

    #[test]
    fn the_last_commands_come_with_the_keys() {
        let mut rt = spot();
        press(&mut rt, Key::Text("/".into()));
        roll(&mut rt, "");
        let last = format!("row-{}", rt.state.commands.len() - 1);
        assert!(at(&rt, "row-0").is_some() && at(&rt, &last).is_none());
        press(&mut rt, Key::Up);
        roll(&mut rt, "");
        assert_eq!((at(&rt, "picked"), at(&rt, "row-0")), (at(&rt, &last), None));
        let (r, hints) = (at(&rt, &last).unwrap(), at(&rt, "hints").unwrap());
        assert!(r[1] + r[3] <= hints[1] && hints[1] + hints[3] <= SIZE.1);
    }

    #[test]
    fn projects_are_listed_here() {
        let mut rt = spot();
        let project = search::Item { name: "metal".into(), folded: "metal".into(), action: Action::Nvim(Some(r"C:\u\metal".into())), folder: true, exe: String::new() };
        *rt.state.index.write().unwrap() = Arc::new(search::Index { projects: vec![project], ..Default::default() });
        rt.update(|s, tx| {
            s.query = TextEdit::new("/nvim");
            refresh(s);
            run(s, tx);
            assert_eq!((s.query.text.as_str(), count(s)), ("/nvim ", 2));
            s.query = TextEdit::new("/nvim met");
            refresh(s);
        });
        roll(&mut rt, "");
        assert!(at(&rt, "row-1").is_some() && rt.state.found[0].row.title == "metal");
    }

    #[test]
    fn typing_never_waits() {
        let mut rt = spot();
        let before = at(&rt, "panel").unwrap()[3];
        press(&mut rt, Key::Text("/".into()));
        rt.frame(STEP);
        let rows = |rt: &Runtime<Spot>| (0..SEEN).map(|i| at(rt, &format!("row-{i}")).unwrap()).collect::<Vec<_>>();
        let first = rows(&rt);
        assert_eq!(rt.state.query.text, "/");
        assert!(rt.elements().iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("row-"))).all(|e| e.opacity == 1.0));
        let h: Vec<f32> = roll(&mut rt, "panel").iter().map(|r| r.unwrap()[3]).collect();
        glides(&h, before, before + 1.0 + 2.0 * PAD + SEEN as f32 * ROW);
        // The rows were in their place since the first frame
        assert_eq!(rows(&rt), first);
        println!("panel: {} frames {h:?}", h.len());
    }

    #[test]
    fn the_mark_glides() {
        let mut rt = spot();
        press(&mut rt, Key::Text("/".into()));
        roll(&mut rt, "");
        assert_eq!(at(&rt, "picked"), at(&rt, "row-0"));
        press(&mut rt, Key::Down);
        let from = at(&rt, "row-0").unwrap()[1];
        let y: Vec<f32> = roll(&mut rt, "picked").iter().map(|r| r.unwrap()[1]).collect();
        glides(&y, from, from + ROW);
        assert_eq!(at(&rt, "picked"), at(&rt, "row-1"));
        println!("mark: {} frames {y:?}", y.len());
    }

    /// The rows with pictures are taller, and past the last one on the screen the list moves up
    #[test]
    fn the_mark_follows_the_videos() {
        let mut rt = spot();
        rt.update(|s, _| {
            s.query = TextEdit::new("/yt lofi");
            s.query.focused = true;
            s.yt.pretend("lofi", 12);
        });
        roll(&mut rt, "");
        for i in 1..=9 {
            press(&mut rt, Key::Down);
            roll(&mut rt, "");
            assert_eq!(at(&rt, "picked"), at(&rt, &format!("row-{i}")));
        }
        assert!(at(&rt, "row-1").is_none() && at(&rt, "row-2").is_some());
        assert_eq!(at(&rt, "picked").unwrap()[3], yt::ROW);
    }

    #[test]
    fn songs_have_rows_and_the_login_is_one_too() {
        use crate::sp::{Login, Song};
        let mut rt = spot();
        let mut show = |login, songs: usize| {
            rt.update(|s, _| {
                s.query = TextEdit::new("/sp tim maia");
                s.query.focused = true;
                let song = |i: usize| Song { uri: i.to_string(), title: format!("Song {i}"), ..Default::default() };
                s.sp.pretend("tim maia", login, (0..songs).map(song).collect());
            });
            roll(&mut rt, "");
            (at(&rt, "row-0").map(|r| r[3]), at(&rt, "row-1").is_some(), at(&rt, "why").is_some())
        };
        assert_eq!(show(Login::Out, 0), (Some(ROW), false, false));
        assert_eq!(show(Login::In, 3), (Some(yt::ROW), true, false));
        assert_eq!(show(Login::In, 0), (None, false, true));
    }

    #[test]
    fn escape_goes_back_before_it_closes() {
        use crate::stremio::{Picture, Row};
        let mut rt = spot();
        let row = |name: &str, go| Row { title: name.into(), about: String::new(), side: String::new(), picture: Picture::Mark("+"), go };
        rt.update(|s, _| {
            s.query = TextEdit::new("/stremio x");
            s.query.focused = true;
            s.stremio.pretend("x", vec![vec![row("a", Go::Nothing)], vec![row("b", Go::Nothing), row("c", Go::Remove("https://a.b".into()))]]);
        });
        roll(&mut rt, "");
        press(&mut rt, Key::Down);
        roll(&mut rt, "");
        assert_eq!(at(&rt, "picked"), at(&rt, "row-1"));
        // The first Enter only asks
        rt.update(run);
        assert!(rt.state.sure && rt.state.query.text == "/stremio x");
        press(&mut rt, Key::Escape);
        roll(&mut rt, "");
        assert!(!rt.state.sure && rt.state.picked == 0 && at(&rt, "row-1").is_none());
        assert_eq!(rt.state.query.text, "/stremio x");
    }

    #[test]
    fn a_program_is_only_closed_the_second_time() {
        let mut rt = spot();
        rt.update(|s, _| {
            s.query = TextEdit::new("/processos o");
            s.query.focused = true;
            s.tasks.pretend(tasks::By::Cpu, "o");
        });
        roll(&mut rt, "");
        press(&mut rt, Key::Down);
        roll(&mut rt, "");
        assert_eq!(at(&rt, "picked"), at(&rt, "row-1"));
        rt.update(run);
        assert!(rt.state.sure);
        // Another one does not count as the second time
        press(&mut rt, Key::Up);
        roll(&mut rt, "");
        assert!(!rt.state.sure && rt.state.picked == 0);
        rt.update(run);
        rt.update(run);
        assert!(!rt.state.sure && rt.state.query.text == "/processos o");
        assert_eq!(rt.state.tasks.about(&rt.state.tasks.lines[0], false, "").0, "ainda aberto. Dá para forçar");
    }

    #[test]
    fn alt_4_shows_what_was_copied() {
        let mut rt = spot();
        rt.update(|s, _| s.clip.all.pretend());
        let four = |rt: &mut Runtime<Spot>| {
            let key = KeyEvent { key: Key::Text("4".into()), mods: rune::Mods { alt: true, ..Default::default() } };
            rt.key(key);
            rt.frame(STEP);
        };
        press(&mut rt, Key::Text("/".into()));
        roll(&mut rt, "");
        four(&mut rt);
        roll(&mut rt, "");
        assert!(rt.state.clip.open && rt.state.query.text.is_empty() && rt.state.commands.is_empty());
        assert_eq!((rt.state.clip.shown.len(), at(&rt, "row-0").unwrap()[3]), (7, yt::ROW));
        // A command is only something to look for
        "/yt x".chars().for_each(|c| press(&mut rt, Key::Text(c.into())));
        // Why there is nothing fades in, which is slower
        (0..60).for_each(|_| { rt.frame(STEP); });
        assert!(at(&rt, "why").is_some());
        four(&mut rt);
        assert!(!rt.state.clip.open && rt.state.query.text.is_empty());
        four(&mut rt);
        "sao".chars().for_each(|c| press(&mut rt, Key::Text(c.into())));
        press(&mut rt, Key::Escape);
        roll(&mut rt, "");
        assert!(!rt.state.clip.open && at(&rt, "row-0").is_none());
        // Without Alt it is a number like the others
        press(&mut rt, Key::Text("4".into()));
        rt.frame(STEP);
        assert_eq!((rt.state.query.text.as_str(), rt.state.clip.open), ("4", false));
    }

    #[test]
    fn what_was_copied_can_be_pinned_and_forgotten() {
        let mut rt = spot();
        rt.update(|s, _| {
            s.clip.all.pretend();
            history(s, true);
        });
        roll(&mut rt, "");
        press(&mut rt, Key::Down);
        let title = rt.state.clip.shown[1].title();
        let command = |c, shift| KeyEvent { key: c, mods: rune::Mods { ctrl: true, cmd: true, shift, ..Default::default() } };
        rt.key(command(Key::Command('p'), false));
        roll(&mut rt, "");
        assert!(rt.state.clip.shown[1].pinned && rt.state.picked == 1);
        press(&mut rt, Key::Up);
        press(&mut rt, Key::Delete);
        roll(&mut rt, "");
        // The next one takes its place
        assert_eq!((rt.state.picked, rt.state.clip.shown.len(), rt.state.clip.shown[0].title()), (0, 6, title));
        // With the mouse: the button is not the row
        let r = at(&rt, "forget").unwrap();
        rt.pointer_down(r[0] + 5.0, r[1] + 5.0);
        rt.pointer_up(r[0] + 5.0, r[1] + 5.0);
        roll(&mut rt, "");
        assert_eq!(rt.state.clip.shown.len(), 5);
        rt.key(command(Key::Delete, true));
        roll(&mut rt, "");
        assert_eq!(rt.state.clip.shown.len(), 5);
        rt.key(command(Key::Delete, true));
        roll(&mut rt, "");
        assert!(rt.state.clip.shown.iter().all(|e| e.pinned) && rt.state.clip.shown.len() == 1);
    }

    #[test]
    fn it_comes_in_from_the_first_frame() {
        let mut rt = spot();
        rt.update(|s, tx| {
            s.entrance = Some(Entrance::new());
            // As Rune does to a window that comes back
            tx.settle();
        });
        let seen = |rt: &Runtime<Spot>| rt.elements().iter().find(|e| e.key.as_deref() == Some("panel")).map(|e| (e.opacity, e.rect[1])).unwrap();
        rt.frame(STEP);
        let mut all = vec![seen(&rt)];
        while rt.animating() {
            rt.frame(STEP);
            all.push(seen(&rt));
        }
        println!("entrance: {} frames {all:?}", all.len());
        assert!(all[0].0 < 0.3 && all.len() < 12);
        assert!(all.is_sorted_by(|a, b| a.0 <= b.0 && a.1 >= b.1));
        assert_eq!(*all.last().unwrap(), (1.0, 2.0));
    }

    #[test]
    fn the_commands_have_two_names() {
        let names = |typed: &str| commands(typed).into_iter().map(|i| COMMANDS[i].0.now()).collect::<Vec<_>>();
        assert_eq!((names("/sair"), names("/quit")), (vec!["/sair"], vec!["/sair"]));
        assert_eq!((names("/s"), names("/re")), (vec!["/sp", "/stremio", "/spotify", "/suspender", "/sair"], vec!["/rede", "/reiniciar"]));
        crate::settings::change(|s| s.language = 2);
        assert_eq!((names("/sair"), names("/quit")), (vec!["/quit"], vec!["/quit"]));
        assert_eq!((names("/s"), names("/re")), (vec!["/sp", "/stremio", "/spotify", "/sleep", "/shutdown"], vec!["/restart"]));
        assert_eq!(names("/").len(), COMMANDS.len());
        // Any of them, whole, is that one and only that one
        for (i, c) in COMMANDS.iter().enumerate() {
            for name in [c.0.0, c.0.1] {
                assert_eq!(commands(name).iter().filter(|&&n| [COMMANDS[n].0.0, COMMANDS[n].0.1].contains(&name)).collect::<Vec<_>>(), [&i], "{name}");
                assert_eq!(commands(name)[0], i, "{name}");
            }
        }
        assert_eq!((tasks::wanted("/processos chrome"), tasks::wanted("/processes chrome")), (Some("chrome"), Some("chrome")));
    }
}
