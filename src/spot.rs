//! The spotlight: programs, windows, the settings of Windows, files, calculations and commands that start with "/".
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
use crate::{convert, dock, open, sys, system, tasks, timer};
use rune::{Align, AppHandle, Cx, DisplayTarget, El, Key, KeyEvent, OverlayPlacement, ScreenEdge, TextEdit, Tx, Waker, col, el, row, text_input};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Tall enough for the rows with pictures, and for all the commands
pub const SIZE: (f32, f32) = (700.0, {
    let (pictures, commands) = (yt::SHOWN as f32 * yt::ROW, COMMANDS.len() as f32 * ROW);
    58.0 + 12.0 + 32.0 + 4.0 + if pictures > commands { pictures } else { commands }
});
const ROWS: usize = 8;

/// Name, what it does, whether it asks again before doing it
const COMMANDS: [(&str, &str, bool); 17] = [
    ("/yt", "Busca vídeos no YouTube. Ex.: /yt lofi", false),
    ("/timer", "Conta o tempo na ilha. Ex.: /timer 10, /timer 1h30. Com 0, para", false),
    ("/sp", "Toca músicas do Spotify sem abrir o Spotify. Ex.: /sp tim maia", false),
    ("/stremio", "Filmes e séries dos seus addons. Ex.: /stremio matrix, /stremio addons", false),
    ("/twitter", "Abre o X em uma janela própria", false),
    ("/coelho", "Abre a casinha do coelhinho: comida, banho, sono e o jogo", false),
    ("/config", "Tema, cor, cantos, espaço entre janelas e o que o metal mostra", false),
    ("/spotify", "Configura o Spotify: a chave do Soloist e a sua conta", false),
    ("/rede", "Mostra se há internet, o Bluetooth, o volume e os interruptores", false),
    ("/processos", "Quanto cada programa usa, e fecha um. Ex.: /processos chrome", false),
    ("/janelas", "Liga ou desliga a organização automática das janelas", false),
    ("/barra", "Mostra ou esconde a barra do Windows", false),
    ("/bloquear", "Bloqueia a sessão", false),
    ("/suspender", "Suspende o computador", false),
    ("/reiniciar", "Reinicia o computador", true),
    ("/desligar", "Desliga o computador", true),
    ("/sair", "Fecha o metal e devolve a barra do Windows", false),
];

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
    let version = s.hub.icons_ready() + s.yt.version() + s.sp.version() + s.stremio.version() + s.rates.version();
    let shown = s.me.as_ref().is_some_and(|m| m.is_visible());
    let pictured = pictured(&s.query.text);
    if s.rates.news() && shown && !s.found.is_empty() {
        renew(s);
    }
    let news = std::mem::replace(&mut s.seen, version) != version && shown && (!s.found.is_empty() || pictured);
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
    refresh(s);
    open(s, tx);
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
    s.query.focused = true;
    s.flow.stir();
    s.entrance = Some(Entrance::new());
    let place = OverlayPlacement::Edge { edge: ScreenEdge::Top, margin: MIDDLE, align: Align::Center, inset: 0.0 };
    let me = s.me.as_ref().unwrap();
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
    let query = s.query.text.trim().to_lowercase();
    if query.starts_with('/') {
        let query = if timing(&query).is_some() { "/timer" } else { &query };
        s.commands = (0..COMMANDS.len()).filter(|&i| COMMANDS[i].0.starts_with(query) && (sp::there() || !COMMANDS[i].0.starts_with("/sp"))).collect();
        return;
    }
    let index = s.index.read().unwrap().clone();
    let open = opened(&s.hub.snap(), &index);
    s.found = search::search(&index, &open, &s.usage, &query, &crate::home(), ROWS);
    convert::answer(&query, &mut s.found, &s.rates, ROWS);
}

fn count(s: &Spot) -> usize {
    if yt::wanted(&s.query.text).is_some() { s.yt.ready().len() } else if sp::wanted(&s.query.text).is_some() { s.sp.ready().len() } else if stremio::wanted(&s.query.text).is_some() { s.stremio.ready().len() } else if tasks::wanted(&s.query.text).is_some() { s.tasks.lines.len() } else { s.found.len().max(s.commands.len()) }
}

fn set_up_spotify(s: &Spot) {
    if let Some(p) = &s.panel {
        p.update(|s, tx| {
            panel::toggle(s, tx, Kind::Settings);
            s.picked = panel::SPOTIFY;
        });
    }
}

fn run(s: &mut Spot, tx: &mut Tx) {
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
            set_up_spotify(s);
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
        if name == "/yt" || name == "/sp" || name == "/stremio" || name == "/processos" || name == "/timer" && time.is_none() {
            // Ready for what to look for, or for how long
            s.query = TextEdit::new(format!("{name} "));
            s.query.focused = true;
            return refresh(s);
        }
        tx.close_window();
        match name {
            "/timer" => s.live.start_timer(time.unwrap_or_default()),
            "/twitter" => twitter(&s.hub.snap()),
            "/config" => if let Some(p) = &s.panel { p.update(|s, tx| panel::toggle(s, tx, Kind::Settings)) },
            "/coelho" => if let Some(p) = &s.panel { p.update(|s, tx| panel::toggle(s, tx, Kind::Pet)) },
            "/rede" => if let Some(p) = &s.panel { p.update(|s, tx| panel::toggle(s, tx, Kind::Quick)) },
            "/spotify" => set_up_spotify(s),
            "/janelas" => crate::settings::change(|s| s.tiles = !s.tiles),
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
        return why(if waiting { "buscando..." } else { "nenhum vídeo encontrado, ou o YouTube não respondeu" }.into());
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
        let side = if s.sure && i == s.picked { "enter de novo remove" } else { &r.side };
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
        let (about, loud) = s.tasks.about(l, on && s.sure, "enter de novo");
        choice(s, i, ROW, &p.name).child(dock::picture(&s.hub, &p.icon, &p.name, 20.0)).child(tasks::name(l, on).truncate())
            .child(t(about, SMALL, if loud { accent() } else { faint() }).grow(1.0).truncate()).child(tasks::number(l, tasks::By::Cpu, true)).child(tasks::number(l, tasks::By::Memory, false))
    });
    // Under the mouse nobody changes places
    list(s.picked - first, ROW).on_hover_change(|s: &mut Spot, on, _: &mut Tx| s.tasks.over = on).children(rows.collect::<Vec<_>>())
}

fn glyph(s: &'static str) -> El {
    el().size(20.0, 20.0).center().child(t(s, STRONG, accent()))
}

pub fn view(s: &Spot, cx: &mut Cx<Spot>) -> El {
    let field = text_input(&s.query, sized(LARGE.lh(24.0))).key("query").label("Pesquisar").single_line().grow(1.0)
        .color(ink()).caret_color(accent())
        .placeholder("apps, janelas, configurações, arquivos, contas ou /comandos", faint())
        .on_edit(|s: &mut Spot| &mut s.query)
        .on_input_key(on_key)
        .on_input_change(on_change)
        .on_submit(run);
    let mut panel = col().key("panel").role("listbox").w_full().fill(crate::look::bg()).clip_rounded(radius())
        .children(frost::sheet(Place::Middle, SIZE))
        .on_press(|_: &mut Spot| {})
        .child(row().w_full().h(58.0).px(20.0).gap(14.0).center_y().child(t("❯", LARGE, accent())).child(field));
    let (youtube, spotify) = (yt::wanted(&s.query.text).is_some(), sp::wanted(&s.query.text).is_some());
    let stremio = stremio::wanted(&s.query.text).is_some();
    let processes = tasks::wanted(&s.query.text).is_some();
    if youtube {
        panel = panel.child(at_once(rule().key("list-rule"))).child(videos(s));
    } else if spotify {
        panel = panel.child(at_once(rule().key("list-rule"))).child(songs(s));
    } else if stremio {
        panel = panel.child(at_once(rule().key("list-rule"))).child(films(s));
    } else if processes {
        panel = panel.child(at_once(rule().key("list-rule"))).child(programs(s));
    } else if count(s) > 0 {
        let mut list = list(s.picked, ROW);
        for (i, f) in s.found.iter().enumerate() {
            let icon = match &f.action {
                Action::Copy(_) | Action::Wait => glyph("="),
                Action::Web(_) => glyph("?"),
                _ => dock::picture(&s.hub, &f.row.icon, &f.row.title, 20.0),
            };
            // With `/janelas` off there is no workspace to tell
            list = list.child(line_of(s, i, icon, &f.row.title, f.row.sub.replace(" no workspace  ·", " ·")));
        }
        for (i, &c) in s.commands.iter().enumerate() {
            let (name, what, _) = COMMANDS[c];
            let sub = match timing(&s.query.text).and_then(timer::parse) {
                Some(time) if time.is_zero() => "Para o timer".into(),
                Some(time) => format!("Começa a contar {}", timer::show(time)),
                None if s.sure && i == s.picked => "Enter de novo confirma".into(),
                None => what.to_string(),
            };
            list = list.child(line_of(s, i, glyph("/"), &name[1..], sub));
        }
        panel = panel.child(at_once(rule().key("list-rule"))).child(list);
    }
    let hint = |key: &'static str, what: &'static str| row().gap(6.0).child(t(key, SMALL, muted())).child(t(what, SMALL, faint()));
    panel = panel.child(rule().key("hints-rule")).child(
        row().key("hints").w_full().h(30.0).px(20.0).gap(18.0).center_y().fill(crate::look::panel())
            .child(hint("↑↓", "escolher")).child(hint("enter", if youtube { "assistir" } else if spotify { "tocar" } else if processes { "fechar o programa" } else { "abrir" })).child(hint("esc", if stremio && s.stremio.is_inside() { "voltar" } else { "fechar" })).child(hint("/", "comandos")),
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
            hub: Default::default(), index: Default::default(), yt: Default::default(), sp: Default::default(), stremio: Default::default(), tasks: Default::default(), rates: Default::default(), live: Arc::new(Live::new(Default::default())), flow: Flow::default(), me: None, panel: None, query: TextEdit::new(""), found: vec![], commands: vec![],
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
    fn typing_never_waits() {
        let mut rt = spot();
        let before = at(&rt, "panel").unwrap()[3];
        press(&mut rt, Key::Text("/".into()));
        rt.frame(STEP);
        let rows = |rt: &Runtime<Spot>| (0..COMMANDS.len()).map(|i| at(rt, &format!("row-{i}")).unwrap()).collect::<Vec<_>>();
        let first = rows(&rt);
        assert_eq!(rt.state.query.text, "/");
        assert!(rt.elements().iter().filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("row-"))).all(|e| e.opacity == 1.0));
        let h: Vec<f32> = roll(&mut rt, "panel").iter().map(|r| r.unwrap()[3]).collect();
        glides(&h, before, before + 1.0 + 2.0 * PAD + COMMANDS.len() as f32 * ROW);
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
}
