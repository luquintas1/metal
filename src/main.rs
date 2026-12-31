//! Metal: a desktop shell for Windows. A bar at the top, the programs at the right and a
//! spotlight on Alt+Space, in one program drawn with Rune.
//!
//!     metal             starts it
//!     metal --restore   gives Windows' taskbar, its pointers and the hidden windows back, if they ever stay so
//!     metal --quit      closes the one that is running, and waits for it. The installer uses it
//!
//! Debug builds also draw it without opening windows: `metal --window bar-0 --snap bar.png`, and
//! `metal --tiles out.txt` moves windows of its own around for some seconds, `metal --dock` shows only the dock for some seconds, beside a Metal that is in use, `metal --charts` does the same with the processes, `metal --intro` with the opening (`metal --intro out.txt` also tells whether the bars waited for it), and
//! `metal --game out.txt` opens a window like the one of a game, and tells whether everything went out of its way.
//! `metal --switch <folder> [strip]` opens Alt+Tab once, without its keys, and keeps what was seen (`switch.rs`),
//! `metal --cube <folder>` turns the main monitor once and keeps what was seen (`cube.rs`),
//! `metal --slide <folder>` makes three windows of its own glide (`slide.rs`),
//! `metal --buttons <folder>` puts the metal buttons over a window of its own (`buttons.rs`),
//! `metal --cast out.txt` presses some keys and tells what the keycaster showed (`cast.rs`),
//! `metal --accents out.txt` holds some keys in a window of its own and tells what was written (`accents.rs`),
//! `metal --caret out.txt` tells where the program in front says that its text is (`accents.rs`),
//! `metal --captions sound.f32 out.txt` shows the captions of a file and tells what they were (`captions.rs`),
//! `metal --panel` opens the settings and then the small mixer, to see both windows (`panel.rs`),
//! `metal --mixer out.txt [pool]` opens the mixer for some seconds and tells what it heard and how many frames it drew (`lava.rs`),
//! `metal --shot out.png` draws the frozen screen of a screenshot over a made-up picture (`shot.rs`), and
//! `metal --pointer out.png` all the mouse pointers, without changing the one in use
#![windows_subsystem = "windows"]

// Before the others, for its `tr!`
#[macro_use]
mod lang;
mod accents;
mod answer;
mod bar;
mod buttons;
mod calc;
mod captions;
mod cast;
mod charts;
mod clip;
mod colors;
mod convert;
mod corners;
mod cube;
mod dock;
mod ears;
mod files;
mod flight;
mod fonts;
mod frames;
#[cfg(debug_assertions)]
mod game;
mod frost;
mod gauge;
mod grab;
mod hub;
mod intro;
mod island;
mod keys;
mod lava;
mod live;
mod logo;
mod look;
mod lyrics;
mod media;
mod melt;
mod menu;
mod metal;
mod mixer;
mod net;
mod notices;
mod nvim;
mod open;
mod panel;
mod pulse;
mod pins;
mod place;
mod pointer;
mod privacy;
mod procs;
mod quality;
mod quick;
mod radios;
mod rates;
mod record;
mod tile;
mod tiler;
#[allow(unsafe_op_in_unsafe_fn, clippy::all)]
mod search;
mod settings;
mod shortcuts;
mod shot;
mod slide;
mod sound;
mod sp;
mod spot;
mod still;
mod stremio;
mod switch;
mod sys;
mod system;
mod taskbar;
mod tasks;
mod themes;
mod timer;
mod toasts;
mod tree;
mod update;
mod verses;
mod wm;
mod words;
mod worker;
mod yt;
mod zones;

/// What the search hands over to be drawn
mod render {
    /// Pixels, top to bottom, BGRA with the colors already multiplied by alpha
    #[derive(Clone)]
    pub struct Image {
        pub w: u32,
        pub h: u32,
        pub px: Vec<u8>,
    }
    #[derive(Clone, Default)]
    pub struct Row {
        pub title: String,
        pub sub: String,
        pub icon: String,
        #[allow(dead_code)]
        pub bold: Vec<(u32, u32)>,
    }
}

use rune::{App, AppSpec, Display, Pixels, TextEdit, WindowOptions, WindowSpec};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// How the user had Windows' taskbar
pub static ORIGINAL: AtomicU32 = AtomicU32::new(0);

pub fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default()
}

/// What stays on this computer, whatever the settings are kept in
pub fn local() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Metal")
}

/// Where the settings are. Who has a `metal.json` in the dotfiles keeps them there, with the others
pub fn folder() -> PathBuf {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    let find = || {
        let dotfiles = [std::env::var_os("DOTFILES").map(PathBuf::from), Some(home().join("dotfiles"))];
        dotfiles.into_iter().flatten().find(|d| d.join("metal.json").exists()).unwrap_or_else(|| {
            let _ = std::fs::create_dir_all(local());
            local()
        })
    };
    FOLDER.get_or_init(find).clone()
}

pub fn quit() {
    melt::let_go();
    stremio::stop();
    record::finish();
    // The guard gives the taskbar back
    std::process::exit(0);
}

fn load_icon(key: &str) -> Option<Pixels> {
    if let Some(key) = key.strip_prefix("tile:") {
        // The number before the bar only makes it another key
        return tile::load(key.split_once('|').map_or(key, |k| k.1));
    }
    if let Some(key) = key.strip_prefix("ring:") {
        return tile::ring(key);
    }
    let mut i = search::load_icon(key, 64)?;
    // Rune wants RGBA, not multiplied by alpha
    for p in i.px.chunks_exact_mut(4) {
        let a = p[3].max(1) as u32;
        let up = |c: u8| (c as u32 * 255 / a).min(255) as u8;
        (p[0], p[1], p[2]) = (up(p[2]), up(p[1]), up(p[0]));
    }
    Some(Pixels::from_rgba(i.w, i.h, i.px))
}

/// Only one at a time
fn is_first() -> bool {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::CreateMutexW;
    unsafe { CreateMutexW(None, false, windows::core::w!("Local\\metal-shell")).is_ok() && GetLastError() != ERROR_ALREADY_EXISTS }
}

const LEAVE: windows::core::PCWSTR = windows::core::w!("Local\\metal-shell-quit");
const GUARD: windows::core::PCWSTR = windows::core::w!("Local\\metal-shell-guard");

/// Closes this one when another `metal --quit` asks for it
fn listen() {
    use windows::Win32::System::Threading::*;
    std::thread::spawn(|| unsafe {
        let Ok(asked) = CreateEventW(None, true, false, LEAVE) else { return };
        if WaitForSingleObject(asked, INFINITE) == windows::Win32::Foundation::WAIT_OBJECT_0 {
            quit();
        }
    });
}

/// Asks the one that is running to close, and waits until its guard has put everything back
fn leave() {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::*;
    unsafe {
        let Ok(ask) = OpenEventW(EVENT_MODIFY_STATE, false, LEAVE) else { return };
        let _ = SetEvent(ask);
        let _ = CloseHandle(ask);
        let there = || {
            let main = OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, LEAVE);
            let guard = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, GUARD);
            let found = main.is_ok() || guard.is_ok();
            for h in [main, guard].into_iter().flatten() {
                let _ = CloseHandle(h);
            }
            found
        };
        let start = Instant::now();
        while there() && start.elapsed() < Duration::from_secs(15) {
            std::thread::sleep(Duration::from_millis(50));
        }
        // The names go a moment before the program lets go of its file
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// "metal." being poured, in the middle of the main monitor (`intro.rs`)
fn opening(displays: &[Display]) -> Option<rune::AnyWindowSpec> {
    let d = displays.iter().find(|d| d.position == (0, 0)).or(displays.first())?;
    // Small screens get a small one
    let k = (d.size.0 as f64 / intro::SIZE.0 as f64).min(d.size.1 as f64 / intro::SIZE.1 as f64).min(d.scale);
    let size = ((intro::SIZE.0 as f64 * k) as u32, (intro::SIZE.1 as f64 * k) as u32);
    let at = (d.position.0 + (d.size.0 as i32 - size.0 as i32) / 2, d.position.1 + (d.size.1 as i32 - size.1 as i32) / 2);
    let spec = AppSpec::<intro::Intro> { poll: Some(intro::poll), ..AppSpec::without_init("Metal opening", intro::SIZE, intro::view) };
    let app = App::new(spec).with_state(intro::Intro::default());
    Some(WindowSpec::from_app("intro", app).options(strip(at, size).visible(true).transparent(true).click_through(true)).into())
}

/// Only in the thread of the windows
fn raw(w: &rune::WindowHandle) -> Option<isize> {
    w.with_raw_handle(|h| match h.as_raw() {
        rune::raw_window_handle::RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }).ok().flatten()
}

fn strip(position: (i32, i32), size: (u32, u32)) -> WindowOptions {
    WindowOptions::default()
        .borderless(true)
        .resizable(false)
        .always_on_top(true)
        .min_size((0.0, 0.0))
        .position(position)
        .physical_size(size)
        // They come when the opening is over
        .visible(!intro::planned())
        .windows(|w| w.no_activate(true).tool_window(true))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--guard") => {
            let n = |i: usize| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(0);
            let _here = unsafe { windows::Win32::System::Threading::CreateMutexW(None, false, GUARD) };
            taskbar::run_guard(n(2), n(3));
            pointer::give_back();
            toasts::restore();
            return tiler::rescue();
        }
        Some("--quit") => return leave(),
        // The Start menu opens Neovim by here
        Some("--nvim") => return nvim::open(None),
        #[cfg(debug_assertions)]
        Some("--game") => game::wait(),
        #[cfg(debug_assertions)]
        Some("--a-game") => return game::pretend(&args[2..]),
        #[cfg(debug_assertions)]
        Some("--a-page") => return melt::trial::page(&args[2..]),
        #[cfg(debug_assertions)]
        Some("--caret") => return accents::probe(args.get(2).map_or("caret.txt", |a| a), args.get(3).and_then(|s| s.parse().ok()).unwrap_or(5)),
        #[cfg(debug_assertions)]
        Some("--shot") => return shot::draw_to(&args[2..]),
        #[cfg(debug_assertions)]
        Some("--pointer") => return pointer::draw_to(&args[2..]),
        #[cfg(debug_assertions)]
        Some("--slide") => return slide::trial::run(&args[2..]),
        #[cfg(debug_assertions)]
        Some("--buttons") => return buttons::trial::run(&args[2..]),
        // Who hears for the captions
        Some("--ears") => return ears::run(&args[2..]),
        // The installer uses it when metal is removed
        Some("--unmute") => return privacy::give_back(),
        Some("--restore") => {
            taskbar::show(0);
            pointer::give_back();
            privacy::give_back();
            toasts::restore();
            return tiler::rescue();
        }
        #[cfg(debug_assertions)]
        Some("--tiles") => return tiler::trial::run(args.get(2).map_or("", |a| a), args.get(3).is_some_and(|a| a == "now")),
        _ => {}
    }
    let live = args.len() == 1;
    if live && !is_first() {
        return;
    }
    // Before the taskbar goes away: a new version opens in place of this one
    if live && update::opening() {
        return;
    }
    if live {
        let original = taskbar::original();
        ORIGINAL.store(original, Ordering::Relaxed);
        taskbar::guard(original);
        listen();
        intro::plan();
    }
    #[cfg(debug_assertions)]
    if args.len() == 3 && args[1] == "--intro" {
        intro::plan();
    }
    rune::run_windows(move |displays| {
        place::set(displays.iter().map(|d| place::Screen { at: d.position, size: d.size, scale: d.scale }).collect());
        let hub = Arc::new(hub::Hub::default());
        let focus = Arc::new(frames::Focus::default());
        let going = Arc::new(live::Live::new(hub.clone()));
        let index = if live { worker::index() } else { Default::default() };
        if live {
            start(&hub, &index, &focus, displays);
            live::run(going.clone());
        } else {
            sys::init_com();
            #[cfg_attr(not(debug_assertions), allow(unused_mut))]
            let mut snap = demo();
            #[cfg(debug_assertions)]
            if switch::trial::asked() {
                snap = worker::look_windows();
            }
            #[cfg(debug_assertions)]
            if trial() || melt::trial::asked() {
                snap.dock = worker::look();
                snap.focused = snap.dock.iter().rev().find_map(|a| a.windows.first().copied()).unwrap_or(0);
                snap.trash = sys::trash();
                hub.load_icons(load_icon);
            }
            hub.publish(snap);
        }
        windows(hub, going, index, focus, displays)
    });
}

/// `metal --dock right 48 60`: side, size and zoom
#[cfg(debug_assertions)]
fn trial() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let on = args.first().is_some_and(|a| a == "--dock");
    if on {
        let n = |i: usize, old: u32| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(old);
        settings::change(|s| {
            s.dock.side = args.get(1).is_some_and(|a| a == "right") as usize;
            (s.dock.size, s.dock.zoom) = (n(2, 48), n(3, 60));
            s.dock.hide = args.get(4).is_some_and(|a| a == "hide");
        });
    }
    on
}

fn start(hub: &Arc<hub::Hub>, index: &worker::SharedIndex, focus: &Arc<frames::Focus>, displays: &[Display]) {
    privacy::run(hub.clone());
    keys::renew();
    let (dirty, events) = std::sync::mpsc::channel();
    intro::wake(dirty.clone());
    taskbar::hide();
    taskbar::run(dirty.clone());
    frost::screens(displays.iter().map(|d| (d.position, d.scale)).collect());
    corners::run();
    pointer::run();
    let scale = displays.first().map_or(1.0, |d| d.scale);
    frames::run(scale, focus.clone());
    melt::watch();
    buttons::run();
    let f = focus.clone();
    place::keep(move || {
        taskbar::restyle();
        corners::restyle();
        f.restyle();
        tiler::restyle();
    });
    let (h, f) = (hub.clone(), focus.clone());
    settings::keep(move || {
        h.restyle();
        f.restyle();
        corners::restyle();
        place::changed();
        tiler::restyle();
        clip::follow();
        pointer::follow();
        cast::follow();
        accents::follow();
        captions::follow();
        melt::follow();
        cube::follow();
        buttons::follow();
        switch::follow();
        flight::restyle();
    });
    hub.load_icons(load_icon);
    worker::run(hub.clone(), index.clone(), dirty, events);
}

fn windows(hub: Arc<hub::Hub>, live: Arc<live::Live>, index: worker::SharedIndex, focus: Arc<frames::Focus>, displays: &[Display]) -> Vec<rune::AnyWindowSpec> {
    let (fonts, families) = (rune_theme_opencode::FONTS, fonts::families(settings::now().font));
    let mut out: Vec<rune::AnyWindowSpec> = vec![];
    let feed = Arc::new(toasts::Feed::default());
    let notices = notices(&hub, &feed, displays);
    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--toasts") {
        return notices.into_iter().collect();
    }

    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--cast") {
        return caster(&hub, displays).into_iter().collect();
    }

    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--accents") {
        return accents(displays);
    }

    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--captions") {
        return captions(&hub, displays).into_iter().collect();
    }

    #[cfg(debug_assertions)]
    if cube::trial::asked() {
        let main = displays.iter().find(|d| d.position == (0, 0)).or(displays.first()).cloned();
        cube::trial::run(main.as_ref().map_or((0, 0), |d| d.position));
        return cubes(main.as_slice());
    }

    #[cfg(debug_assertions)]
    if switch::trial::asked() {
        frost::screens(displays.iter().map(|d| (d.position, d.scale)).collect());
        hub.load_icons(load_icon);
        switch::trial::run(hub.clone());
        return flights(&hub, displays);
    }

    // `metal --intro`: only the opening, beside a Metal that is in use. With a file, also the bars after it
    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--intro") {
        if let Some(out) = std::env::args().nth(2) {
            intro::trial(hub.clone(), out);
        } else {
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_secs(8));
                quit();
            });
            return opening(displays).into_iter().collect();
        }
    }

    let options = WindowOptions::default()
        .visible(false).borderless(true).transparent(true).always_on_top(true).resizable(false).min_size((0.0, 0.0))
        .windows(|w| w.tool_window(true));

    let spec = || AppSpec::<panel::Panel> {
        fonts, families,
        setup: Some(panel::setup),
        poll: Some(panel::poll),
        on_key: Some(panel::on_key),
        scenes: &[
            #[cfg(debug_assertions)]
            ("mixer", |s| s.mixer.pretend()),
            #[cfg(debug_assertions)]
            ("rapido", |s| { s.kind = panel::Kind::Quick; s.mixer.pretend() }),
            #[cfg(debug_assertions)]
            ("rapido-sem", |s| quick::pretend(s, net::Level::Local)),
            #[cfg(debug_assertions)]
            ("rapido-notebook", |s| quick::pretend(s, net::Level::Internet)),
            #[cfg(debug_assertions)]
            ("privacidade", |s| { s.kind = panel::Kind::Privacy; privacy::pretend(&s.hub, false, true) }),
            #[cfg(debug_assertions)]
            ("privacidade-mudo", |s| { s.kind = panel::Kind::Privacy; privacy::pretend(&s.hub, true, false) }),
            #[cfg(debug_assertions)]
            ("privacidade-claro", |s| { settings::change(|s| s.theme = themes::find("Claro").unwrap()); s.kind = panel::Kind::Privacy; privacy::pretend(&s.hub, true, true) }),
            #[cfg(debug_assertions)]
            ("notificacoes", notices::pretend),
            #[cfg(debug_assertions)]
            ("notificacoes-respondendo", |s| { notices::pretend(s); notices::pretend_writing(s) }),
            #[cfg(debug_assertions)]
            ("notificacoes-vazia", |s| { s.kind = panel::Kind::Notices; s.notices.feed.allowed.store(true, Ordering::Relaxed) }),
            ("energia", |s| s.kind = panel::Kind::Power),
            ("config", |s| s.kind = panel::Kind::Settings),
            ("teclas", |s| { s.kind = panel::Kind::Settings; s.picked = panel::CAST }),
            ("movimento", |s| { s.kind = panel::Kind::Settings; s.picked = panel::MOTION }),
            ("barra", |s| { s.kind = panel::Kind::Settings; s.picked = panel::TOP }),
            ("config-mixer", |s| { s.kind = panel::Kind::Settings; s.picked = panel::MIXER }),
            ("config-busca", |s| { s.kind = panel::Kind::Settings; s.query = TextEdit::new("metal"); s.query.focused = true }),
            ("legenda", |s| { s.kind = panel::Kind::Settings; s.picked = panel::CAPTIONS }),
            ("dock", |s| { s.kind = panel::Kind::Settings; s.picked = panel::DOCK }),
            ("fonte", |s| { s.kind = panel::Kind::Settings; s.picked = panel::FONT }),
            ("atalhos", |s| { s.kind = panel::Kind::Settings; s.picked = panel::KEYS }),
            ("spotify", |s| { s.kind = panel::Kind::Settings; s.picked = panel::SPOTIFY }),
            ("janelas", |s| { s.kind = panel::Kind::Settings; s.picked = panel::WINDOWS }),
            ("geral", |s| { s.kind = panel::Kind::Settings; s.picked = panel::GENERAL }),
            #[cfg(debug_assertions)]
            ("atualizar", |s| { s.kind = panel::Kind::Settings; s.picked = panel::UPDATE; update::set(update::State::Ready(update::pretend())) }),
            #[cfg(debug_assertions)]
            ("algodao", |s| { s.kind = panel::Kind::Settings; settings::change(|s| (s.theme, s.bar) = (10, 0xff8fc7)) }),
            ("frosted", |s| { s.kind = panel::Kind::Settings; settings::change(|s| s.theme = 1) }),
        ],
        ..AppSpec::without_init("Metal panel", panel::SIZE, panel::view)
    };
    let spotify = Arc::new(sp::Spotify::default());
    // The settings have a window of their own: it is as big as the screen, and stays like that
    let make = |kind: panel::Kind| {
        let app = App::new(spec()).windowless();
        let (panel, flow) = (app.handle(), metal::Flow::default());
        let (h, f, me, sp, notices) = (hub.clone(), flow.clone(), panel.clone(), spotify.clone(), notices::Page::new(feed.clone()));
        let app = app.init(move || panel::Panel {
                hub: h, mixer: Default::default(), sp, key: rune::SecretInput::empty(), keys: Default::default(), query: TextEdit::new(""), notices, copied: false, flow: f, me: Some(me), kind, picked: 0, first: 0, sure: false,
                can_hibernate: false, closed: Instant::now() - Duration::from_secs(1), seen: 0, entrance: None,
            })
            .compositor(metal::Metal::new(flow))
            .on_focus(panel::on_focus);
        (panel, WindowSpec::from_app(if kind == panel::Kind::Settings { "config" } else { "panel" }, app).options(options.clone()))
    };
    let (panel, small) = make(Default::default());
    let (config, big) = make(panel::Kind::Settings);
    notices::install(panel.clone());
    panel::install(config);
    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--panel") {
        std::thread::spawn(move || {
            for kind in [panel::Kind::Settings, panel::Kind::Mixer, panel::Kind::Settings] {
                std::thread::sleep(Duration::from_millis(1500));
                panel.update(move |s, tx| panel::toggle(s, tx, kind));
            }
            std::thread::sleep(Duration::from_millis(1500));
            quit();
        });
        return vec![small.into(), big.into()];
    }

    let flow = metal::Flow::default();
    let spec = AppSpec::<menu::Menu> {
        fonts, families, setup: Some(menu::setup), poll: Some(menu::poll), on_key: Some(menu::on_key),
        scenes: &[
            #[cfg(debug_assertions)]
            ("janelas", menu::pretend),
        ],
        ..AppSpec::without_init("Metal menu", menu::SIZE, menu::view)
    };
    let app = App::new(spec).windowless();
    let menu = app.handle();
    let (h, f, me) = (hub.clone(), flow.clone(), menu.clone());
    let app = app.init(move || menu::new(h, f, Some(me))).compositor(metal::Metal::new(flow)).on_focus(menu::on_focus);
    let list = WindowSpec::from_app("menu", app).options(options.clone());

    let flow = metal::Flow::default();
    let spec = AppSpec::<charts::Charts> {
        fonts, families, setup: Some(charts::setup), poll: Some(charts::poll), on_key: Some(charts::on_key),
        scenes: &[
            #[cfg(debug_assertions)]
            ("processos", |s| charts::pretend(s, tasks::By::Cpu)),
            #[cfg(debug_assertions)]
            ("processos-memoria", |s| charts::pretend_picked(s, tasks::By::Memory)),
            #[cfg(debug_assertions)]
            ("processos-claro", |s| { settings::change(|s| s.theme = themes::find("Claro").unwrap()); charts::pretend_picked(s, tasks::By::Memory) }),
        ],
        ..AppSpec::without_init("Metal processes", charts::SIZE, charts::view)
    };
    let app = App::new(spec).windowless();
    let charts = app.handle();
    let (h, f, me) = (hub.clone(), flow.clone(), charts.clone());
    let app = app.init(move || charts::new(h, f, Some(me))).compositor(metal::Metal::new(flow)).on_focus(charts::on_focus);
    let measures = WindowSpec::from_app("charts", app).options(options.clone());
    // `metal --charts`: the processes of this computer for some seconds, beside a Metal that is in use
    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--charts") {
        hub.load_icons(load_icon);
        let hub = hub.clone();
        std::thread::spawn(move || {
            let (mut meter, mut snap) = (sys::Meter::default(), hub::Snap::default());
            meter.cpu();
            for n in 0..10 {
                std::thread::sleep(Duration::from_secs(1));
                if n == 1 {
                    charts.update(|s, tx| charts::toggle(s, tx, Some(tasks::By::Memory)));
                }
                snap.cpu.push(meter.cpu());
                snap.memory = sys::memory();
                snap.memories.push(snap.memory);
                hub.publish(snap.clone());
            }
            quit();
        });
        return vec![measures.into()];
    }

    let flow = metal::Flow::default();
    let spec = AppSpec::<lava::Lava> {
        fonts, families, setup: Some(lava::setup), poll: Some(lava::poll), on_key: Some(lava::on_key),
        scenes: &[
            #[cfg(debug_assertions)]
            ("lava", |s| lava::pretend(s, lava::SIZE, 0)),
            #[cfg(debug_assertions)]
            ("icosaedro", |s| lava::pretend(s, lava::SIZE, 1)),
            #[cfg(debug_assertions)]
            ("octaedro", |s| lava::pretend(s, lava::SIZE, 2)),
            #[cfg(debug_assertions)]
            ("tetraedro", |s| lava::pretend(s, lava::SIZE, 3)),
            #[cfg(debug_assertions)]
            ("dodecaedro", |s| lava::pretend(s, lava::SIZE, 4)),
            #[cfg(debug_assertions)]
            ("poca", |s| { settings::change(|s| s.mixer = 1); lava::pretend(s, lava::SIZE, 0) }),
        ],
        ..AppSpec::without_init("Metal mixer", lava::SIZE, lava::view)
    };
    let app = App::new(spec).windowless();
    let lamp = app.handle();
    let (h, f, me) = (hub.clone(), flow.clone(), lamp.clone());
    let app = app.init(move || lava::new(h, f, Some(me))).compositor(metal::Metal::new(flow)).on_focus(lava::on_focus);
    let party = WindowSpec::from_app("lava", app).options(options.clone());
    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--mixer") {
        hub.load_icons(load_icon);
        lava::trial(lamp, std::env::args().nth(2).unwrap_or("mixer.txt".into()), std::env::args().nth(3).as_deref() == Some("pool"));
        return vec![party.into()];
    }

    let flow = metal::Flow::default();
    let spec = AppSpec::<spot::Spot> {
        fonts, families,
        setup: Some(spot::setup),
        poll: Some(spot::poll),
        scenes: &[
            ("vazio", |_| {}),
            ("comandos", |s| { s.query = TextEdit::new("/"); s.query.focused = true; spot::refresh(s) }),
            ("conta", |s| { s.query = TextEdit::new("200+10%"); s.query.focused = true; spot::refresh(s) }),
            #[cfg(debug_assertions)]
            ("conversao", |s| { s.rates.pretend(false); s.query = TextEdit::new("50 usd em brl"); s.query.focused = true; spot::refresh(s) }),
            #[cfg(debug_assertions)]
            ("conversao-dados", |s| { s.query = TextEdit::new("1,5 gb em mb"); s.query.focused = true; spot::refresh(s) }),
            #[cfg(debug_assertions)]
            ("youtube", |s| { s.query = TextEdit::new("/yt lofi"); s.query.focused = true; s.yt.search_now("lofi"); spot::refresh(s) }),
            #[cfg(debug_assertions)]
            ("spotify", |s| {
                s.query = TextEdit::new("/sp tim maia");
                s.query.focused = true;
                let song = |title: &str, about: &str, length: &str| sp::Song { uri: title.into(), title: title.into(), about: about.into(), length: length.into(), ..Default::default() };
                s.sp.pretend("tim maia", sp::Login::In, vec![song("Azul da Cor do Mar", "Tim Maia  ·  Tim Maia", "3:21"), song("Não Quero Dinheiro", "Tim Maia  ·  Tim Maia 1971", "2:31")]);
            }),
            #[cfg(debug_assertions)]
            ("conectar", |s| { s.query = TextEdit::new("/sp tim maia"); s.query.focused = true; s.sp.pretend("tim maia", sp::Login::Out, vec![]) }),
            #[cfg(debug_assertions)]
            ("stremio", |s| { s.query = TextEdit::new("/stremio game of thrones"); s.query.focused = true; s.stremio.search_now("game of thrones", 0) }),
            #[cfg(debug_assertions)]
            ("stremio-inicio", |s| { s.query = TextEdit::new("/stremio "); s.query.focused = true; s.stremio.search_now("", 0) }),
            #[cfg(debug_assertions)]
            ("stremio-episodios", |s| { s.query = TextEdit::new("/stremio game of thrones"); s.query.focused = true; s.stremio.search_now("game of thrones", 2) }),
            #[cfg(debug_assertions)]
            ("stremio-fontes", |s| { s.query = TextEdit::new("/stremio the matrix"); s.query.focused = true; s.stremio.search_now("the matrix", 1) }),
            #[cfg(debug_assertions)]
            ("stremio-addons", |s| { s.query = TextEdit::new("/stremio addons"); s.query.focused = true; s.stremio.search_now("addons", 0) }),
            #[cfg(debug_assertions)]
            ("processos", |s| { s.query = TextEdit::new("/processos o"); s.query.focused = true; s.tasks.pretend(tasks::By::Cpu, "o") }),
            ("sistema", |s| {
                *s.index.write().unwrap() = Arc::new(search::Index { settings: system::load(), ..Default::default() });
                s.query = TextEdit::new("gerenciador");
                s.query.focused = true;
                spot::refresh(s)
            }),
            #[cfg(debug_assertions)]
            ("copiar", |s| { s.clip.all.pretend(); s.query.focused = true; spot::history(s, true) }),
            ("nvim", |s| {
                let project = |name: &str| search::Item { name: name.into(), folded: search::fold(name), action: search::Action::Nvim(Some(home().join(name))), folder: true, exe: String::new() };
                *s.index.write().unwrap() = Arc::new(search::Index { projects: vec![project("metal"), project("dotfiles"), project("loja")], ..Default::default() });
                s.query = TextEdit::new("/nvim ");
                s.query.focused = true;
                spot::refresh(s)
            }),
            ("busca", |s| { s.query = TextEdit::new("e"); s.query.focused = true; spot::refresh(s) }),
        ],
        ..AppSpec::without_init("Metal spotlight", spot::SIZE, spot::view)
    };
    let app = App::new(spec).windowless();
    let me = app.handle();
    let copies = Arc::new(clip::Copies::default());
    if std::env::args().len() == 1 {
        clip::run(copies.clone(), index.clone());
    }
    let (h, i, f, l) = (hub.clone(), index, flow.clone(), live.clone());
    let app = app
        .init({
            let (me, panel) = (me.clone(), panel.clone());
            move || spot::Spot {
                hub: h, index: i, yt: Default::default(), sp: spotify, stremio: Default::default(), tasks: Default::default(), rates: Arc::new(rates::Rates::kept_in(local().join("rates.json"))), live: l, flow: f, me: Some(me), panel: Some(panel), query: TextEdit::new(""), found: vec![], commands: vec![], clip: clip::Clip::new(copies), picked: 0,
                sure: false, usage: spot::load_usage(), closed: Instant::now() - Duration::from_secs(1), seen: 0, entrance: None,
            }
        })
        .compositor(metal::Metal::new(flow))
        .on_focus(spot::on_focus);
    match std::env::args().nth(1).as_deref() {
        None => spot::shortcut(&hub, me.clone(), "alt+space"),
        #[cfg(debug_assertions)]
        Some("--game") => {
            spot::shortcut(&hub, me.clone(), "ctrl+alt+shift+f22");
            game::run(hub.clone());
        }
        _ => {}
    }
    let spotlight = WindowSpec::from_app("spot", app).options(options);

    for (n, d) in displays.iter().enumerate() {
        let px = |points: f32| (points as f64 * d.scale).round() as u32;
        let points = |pixels: u32| (pixels as f64 / d.scale) as f32;
        let (width, _) = d.size;

        let flow = metal::Flow::default();
        // What is already known does not have to glide
        let mut gauges = gauge::Gauges::default();
        gauges.follow(&hub.snap(), 0.0);
        gauges.land();
        let state = bar::Bar { hub: hub.clone(), monitor: d.position, flow: flow.clone(), spot: Some(me.clone()), panel: Some(panel.clone()), charts: Some(charts.clone()), gauges, logo: Default::default(), snap: hub.snap(), seen: 0 };
        let spec = AppSpec::<bar::Bar> {
            fonts, families, setup: Some(bar::setup), poll: Some(bar::poll),
            scenes: &[
                #[cfg(debug_assertions)]
                ("atualizar", bar::outdate),
                #[cfg(debug_assertions)]
                ("gravando", bar::filmed),
                #[cfg(debug_assertions)]
                ("privacidade", |s| bar::watched(s, false)),
                #[cfg(debug_assertions)]
                ("privacidade-mudo", |s| bar::watched(s, true)),
                #[cfg(debug_assertions)]
                ("privacidade-claro", |s| { settings::change(|s| (s.theme, s.bar) = (themes::find("Claro").unwrap(), settings::OF_THEME)); bar::watched(s, true) }),
                #[cfg(debug_assertions)]
                ("notebook", bar::pretend), ("balanco", |s| s.logo.swing(-0.2)), ("balanco-volta", |s| s.logo.swing(-0.6)),
            ],
            ..AppSpec::without_init("Metal bar", (points(width), look::BAR), |s, cx| themes::on_bar(|| bar::view(s, cx)))
        };
        let app = App::new(spec).with_state(state).compositor(metal::Metal::new(flow)).ambient_fps(metal::GLIDE);
        let (all, at) = (hub.clone(), d.position);
        out.push(
            WindowSpec::from_app(format!("bar-{n}"), app)
                .options(strip(d.position, (width, px(look::BAR))))
                .on_created(move |w| {
                    all.bars.lock().unwrap().entry(at).or_default()[0] = raw(&w);
                    all.handles.lock().unwrap().push((at, w));
                })
                .into(),
        );

        let flow = metal::Flow::default();
        let screen = place::Screen { at: d.position, size: d.size, scale: d.scale };
        let state = dock::Dock::new(hub.clone(), flow.clone(), screen, Some(menu.clone()));
        let (me, r) = (state.me.clone(), screen.window());
        let size = ((r.right - r.left) as u32, (r.bottom - r.top) as u32);
        let spec = AppSpec::<dock::Dock> {
            fonts, families, setup: Some(dock::setup), poll: Some(dock::poll),
            ..AppSpec::without_init("Metal dock", (points(size.0), points(size.1)), |s, cx| themes::on_bar(|| dock::view(s, cx)))
        };
        let app = App::new(spec).with_state(state).compositor(metal::Metal::new(flow)).ambient_fps(metal::GLIDE);
        #[cfg(debug_assertions)]
        if trial() {
            // Later as if the mouse was there, and then the other side
            let (h, long) = (app.handle(), points(if settings::now().dock.side == 0 { size.0 } else { size.1 }));
            let (again, menu) = (hub.clone(), menu.clone());
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(3));
                h.update(move |s, tx| dock::pretend(s, long / 2.0 - 60.0, tx));
                std::thread::sleep(Duration::from_secs(2));
                h.update(|s, tx| dock::left(s, tx));
                if n == 0 {
                    // The menu of the program in use, for a while
                    let snap = again.snap();
                    if let Some(app) = snap.dock.iter().find(|a| a.windows.contains(&snap.focused)) {
                        let key = app.key.clone();
                        menu.update(move |m, tx| menu::toggle(m, tx, key, long / 2.0, screen));
                    }
                }
                std::thread::sleep(Duration::from_secs(2));
                menu.update(|_, tx| tx.close_window());
                let other = (std::env::args().nth(2).as_deref() != Some("right")) as usize;
                settings::change(|s| s.dock.side = other);
                again.restyle();
                std::thread::sleep(Duration::from_secs(3));
                quit();
            });
        }
        #[cfg(debug_assertions)]
        if melt::trial::asked() && d.position == (0, 0) {
            melt::trial::run(hub.clone(), app.handle(), screen);
        }
        let all = hub.clone();
        out.push(
            WindowSpec::from_app(format!("dock-{n}"), app)
                .options(strip((r.left, r.top), size).transparent(true))
                .on_created(move |w| {
                    let _ = me.set(w.clone());
                    all.handles.lock().unwrap().push((at, w));
                })
                .into(),
        );
    }
    #[cfg(debug_assertions)]
    if trial() {
        frost::screens(displays.iter().map(|d| (d.position, d.scale)).collect());
        return out.into_iter().skip(1).step_by(2).chain([list.into()]).collect();
    }
    #[cfg(debug_assertions)]
    if melt::trial::asked() {
        frost::screens(displays.iter().map(|d| (d.position, d.scale)).collect());
        // The dock of the main monitor, and over it what melts
        let main = displays.iter().position(|d| d.position == (0, 0)).unwrap_or(0);
        return out.into_iter().skip(2 * main + 1).take(1).chain(melters(displays)).collect();
    }
    // After the bars, to be over them
    for (n, d) in displays.iter().enumerate() {
        let px = |points: f32| (points as f64 * d.scale).round() as u32;
        let flow = metal::Flow::default();
        let state = island::Island::new(hub.clone(), live.clone(), flow.clone(), d.scale, d.size.0);
        let window = state.window.clone();
        let spec = AppSpec::<island::Island> {
            fonts, families, setup: Some(island::setup), poll: Some(island::poll),
            scenes: &[
                #[cfg(debug_assertions)]
                ("aberta", |s| { island::pretend(s, true, false, None); s.open = true }),
                #[cfg(debug_assertions)]
                ("timer", |s| { island::pretend(s, false, true, None); s.open = true }),
                #[cfg(debug_assertions)]
                ("letra", |s| verses::pretend(s, verses::sample(true), 55)),
                #[cfg(debug_assertions)]
                ("letra-sem-tempo", |s| verses::pretend(s, verses::sample(false), 55)),
                #[cfg(debug_assertions)]
                ("letra-nenhuma", |s| verses::pretend(s, lyrics::Words::Missing, 55)),
                #[cfg(debug_assertions)]
                ("tocando", |s| island::pretend(s, true, true, None)),
                #[cfg(debug_assertions)]
                ("so-musica", |s| island::pretend(s, true, false, None)),
                #[cfg(debug_assertions)]
                ("nome-longo", |s| {
                    island::pretend(s, true, false, None);
                    s.now.track.as_mut().unwrap().title = "(Prova de francês) conheci a casa da vizinha".into();
                }),
                #[cfg(debug_assertions)]
                ("musica", |s| island::pretend(s, true, false, Some(live::Notice::Track))),
                #[cfg(debug_assertions)]
                ("volume", |s| island::pretend(s, false, false, Some(live::Notice::Volume(42, false)))),
                #[cfg(debug_assertions)]
                ("acabou", |s| island::pretend(s, false, false, Some(live::Notice::Timer(Duration::from_secs(600))))),
            ],
            ..AppSpec::without_init("Metal island", island::WINDOW, |s, cx| themes::on_bar(|| island::view(s, cx)))
        };
        let app = App::new(spec).with_state(state).compositor(metal::Metal::new(flow)).ambient_fps(metal::GLIDE);
        let (width, height) = (px(island::WINDOW.0), px(island::WINDOW.1));
        let (all, at) = (hub.clone(), d.position);
        let position = (at.0 + (d.size.0 as i32 - width as i32) / 2, at.1);
        out.push(
            WindowSpec::from_app(format!("island-{n}"), app)
                .options(strip(position, (width, height)).transparent(true))
                .on_created(move |w| {
                    let _ = window.set(w.clone());
                    all.bars.lock().unwrap().entry(at).or_default()[1] = raw(&w);
                    all.handles.lock().unwrap().push((at, w));
                })
                .into(),
        );
    }
    out.extend(notices);
    out.extend(caster(&hub, displays));
    out.extend(captions(&hub, displays));
    out.extend(accents(displays));
    out.push(spotlight.into());
    out.push(small.into());
    out.push(big.into());
    out.push(list.into());
    out.push(measures.into());
    out.push(party.into());

    let flow = metal::Flow::default();
    let spec = AppSpec::<frames::Ring> {
        fonts, families, setup: Some(frames::setup), poll: Some(frames::poll),
        ..AppSpec::without_init(frames::TITLE, (640.0, 400.0), frames::view)
    };
    let app = App::new(spec).with_state(frames::Ring { focus, flow: flow.clone(), seen: 0 }).compositor(metal::Metal::new(flow)).ambient_fps(metal::SHINE);
    // `frames.rs` puts it around the window in use
    let options = strip((-32000, -32000), (640, 400)).always_on_top(false).transparent(true).click_through(true).resizable(true).visible(true);
    out.push(WindowSpec::from_app("focus", app).options(options).into());
    out.extend(melters(displays));
    out.extend(cubes(displays));
    out.extend(flights(&hub, displays));
    if std::env::args().len() == 1 {
        switch::run(hub.clone());
    }
    // Also there for the pictures: `--window intro`
    if intro::planned() || std::env::args().len() > 1 {
        out.extend(opening(displays));
    }
    out
}

/// The block that turns between workspaces (`cube.rs`), over all of each monitor and only while it turns
fn cubes(displays: &[Display]) -> Vec<rune::AnyWindowSpec> {
    let one = |(n, d): (usize, &Display)| {
        let state = cube::Cube::new();
        let (window, handle) = (state.window.clone(), state.handle());
        let spec = AppSpec::<cube::Cube> {
            poll: Some(cube::poll),
            scenes: &[
                #[cfg(debug_assertions)]
                ("cubo-recua", |s| cube::pretend(s, 0.0, 1.0)),
                #[cfg(debug_assertions)]
                ("cubo-comeca", |s| cube::pretend(s, 0.2, 1.0)),
                #[cfg(debug_assertions)]
                ("cubo-meio", |s| cube::pretend(s, 0.28, 1.0)),
                #[cfg(debug_assertions)]
                ("cubo-esquerda", |s| cube::pretend(s, 0.33, -1.0)),
                #[cfg(debug_assertions)]
                ("cubo-quase", |s| cube::pretend(s, cube::LONG - 0.004, 1.0)),
                #[cfg(debug_assertions)]
                ("cubo-fim", |s| cube::pretend(s, 5.0, 1.0)),
            ],
            ..AppSpec::without_init("Metal cube", ((d.size.0 as f64 / d.scale) as f32, (d.size.1 as f64 / d.scale) as f32), cube::view)
        };
        let screen = place::Screen { at: d.position, size: d.size, scale: d.scale };
        let first = cube::install(screen, &state);
        let app = App::new(spec).with_state(state);
        first(app.handle());
        let options = strip(d.position, d.size).visible(settings::now().cube).transparent(true).click_through(true);
        WindowSpec::from_app(format!("cube-{n}"), app).options(options).on_created(move |w| {
            cube::made(&handle, raw(&w).unwrap_or(0));
            let _ = window.set(w);
        }).into()
    };
    displays.iter().enumerate().map(one).collect()
}

/// Alt+Tab (`flight.rs`), over all of each monitor and only while it is open
fn flights(hub: &Arc<hub::Hub>, displays: &[Display]) -> Vec<rune::AnyWindowSpec> {
    let one = |(n, d): (usize, &Display)| {
        let screen = place::Screen { at: d.position, size: d.size, scale: d.scale };
        let state = flight::Flight::new(hub.clone(), screen);
        let window = state.window.clone();
        let spec = AppSpec::<flight::Flight> {
            fonts: rune_theme_opencode::FONTS, families: fonts::families(settings::now().font), setup: Some(flight::setup), poll: Some(flight::poll),
            scenes: &[
                #[cfg(debug_assertions)]
                ("voo", |s| flight::pretend(s, false, "", 0.0)),
                #[cfg(debug_assertions)]
                ("voo-corre", |s| flight::pretend(s, false, "", 0.8)),
                #[cfg(debug_assertions)]
                ("voo-busca", |s| flight::pretend(s, false, "no", 0.0)),
                #[cfg(debug_assertions)]
                ("voo-nada", |s| flight::pretend(s, false, "xyz", 0.0)),
                #[cfg(debug_assertions)]
                ("voo-claro", |s| { settings::change(|s| s.theme = themes::find("Claro").unwrap()); flight::pretend(s, false, "", 0.0) }),
                #[cfg(debug_assertions)]
                ("fita", |s| flight::pretend(s, true, "", 0.0)),
                #[cfg(debug_assertions)]
                ("fita-busca", |s| flight::pretend(s, true, "e", 0.0)),
            ],
            ..AppSpec::without_init("Metal switcher", ((d.size.0 as f64 / d.scale) as f32, (d.size.1 as f64 / d.scale) as f32), flight::view)
        };
        let app = App::new(spec).with_state(state);
        flight::install(screen, app.handle());
        let options = strip(d.position, d.size).visible(settings::now().switch < 2).transparent(true).click_through(true);
        WindowSpec::from_app(format!("switch-{n}"), app).options(options).on_created(move |w| {
            let id = raw(&w).unwrap_or(0);
            let _ = window.set((w, id));
        }).into()
    };
    displays.iter().enumerate().map(one).collect()
}

/// What melts on the way to the dock (`melt.rs`), over all of each monitor and only while something does
fn melters(displays: &[Display]) -> Vec<rune::AnyWindowSpec> {
    let one = |(n, d): (usize, &Display)| {
        let screen = place::Screen { at: d.position, size: d.size, scale: d.scale };
        let state = melt::Melt::new(screen);
        let window = state.window.clone();
        let spec = AppSpec::<melt::Melt> {
            poll: Some(melt::poll),
            scenes: &[
                #[cfg(debug_assertions)]
                ("derrete-0", |s| melt::pretend(s, 0.0)),
                #[cfg(debug_assertions)]
                ("derrete-20", |s| melt::pretend(s, 0.2)),
                #[cfg(debug_assertions)]
                ("derrete-45", |s| melt::pretend(s, 0.45)),
                #[cfg(debug_assertions)]
                ("derrete-75", |s| melt::pretend(s, 0.75)),
            ],
            ..AppSpec::without_init("Metal melting", ((d.size.0 as f64 / d.scale) as f32, (d.size.1 as f64 / d.scale) as f32), melt::view)
        };
        let app = App::new(spec).with_state(state);
        melt::install(screen, app.handle());
        let options = strip(d.position, d.size).visible(settings::now().melt).transparent(true).click_through(true);
        WindowSpec::from_app(format!("melt-{n}"), app).options(options).on_created(move |w| {
            let _ = window.set(w);
        }).into()
    };
    displays.iter().enumerate().map(one).collect()
}

/// The keys that are pressed, on the main monitor only. It is not in `Hub::handles`: who turned it on also wants it
/// over what is in full screen, and it is hidden while there are no keys
fn caster(hub: &Arc<hub::Hub>, displays: &[Display]) -> Option<rune::AnyWindowSpec> {
    let d = displays.iter().find(|d| d.position == (0, 0)).or(displays.first())?;
    let px = |points: f32| (points as f64 * d.scale).round() as u32;
    let feed = Arc::new(cast::Feed::default());
    if std::env::args().len() == 1 {
        cast::run(feed.clone());
    }
    #[cfg(debug_assertions)]
    let trial = feed.clone();
    let size = (px(cast::SIZE.0), px(cast::SIZE.1));
    let state = cast::Caster::new(hub.clone(), feed, place::Screen { at: d.position, size: d.size, scale: d.scale }, size);
    let window = state.window.clone();
    let spec = AppSpec::<cast::Caster> {
        fonts: rune_theme_opencode::FONTS, families: fonts::families(settings::now().font), setup: Some(cast::setup), poll: Some(cast::poll),
        scenes: &[
            #[cfg(debug_assertions)]
            ("teclas", cast::pretend),
            #[cfg(debug_assertions)]
            ("teclas-direita", |s| { settings::change(|s| s.cast.corner = 1); cast::pretend(s) }),
        ],
        ..AppSpec::without_init("Metal keys", cast::SIZE, cast::view)
    };
    let app = App::new(spec).with_state(state).ambient_fps(metal::GLIDE);
    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--cast") {
        cast::trial(trial, app.handle(), std::env::args().nth(2).unwrap_or("cast.txt".into()));
    }
    let spec = WindowSpec::from_app("cast", app).options(strip(d.position, size).visible(false).transparent(true).click_through(true)).on_created(move |w| {
        let _ = window.set(w);
    });
    Some(spec.into())
}

/// The accents of a letter that is held, beside the text, so there is one window for each monitor
fn accents(displays: &[Display]) -> Vec<rune::AnyWindowSpec> {
    let feed = Arc::new(accents::Feed::default());
    if std::env::args().len() == 1 {
        accents::run(feed.clone());
    }
    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--accents") {
        accents::trial(feed.clone(), std::env::args().nth(2).unwrap_or("accents.txt".into()));
    }
    let one = |(n, d): (usize, &Display)| {
        let px = |points: f32| (points as f64 * d.scale).round() as u32;
        let state = accents::Accents::new(feed.clone(), place::Screen { at: d.position, size: d.size, scale: d.scale });
        let window = state.window.clone();
        let spec = AppSpec::<accents::Accents> {
            fonts: rune_theme_opencode::FONTS, families: fonts::families(settings::now().font), setup: Some(accents::setup), poll: Some(accents::poll),
            scenes: &[
                #[cfg(debug_assertions)]
                ("acentos", accents::pretend),
            ],
            ..AppSpec::without_init("Metal accents", accents::SIZE, accents::view)
        };
        let app = App::new(spec).with_state(state);
        let options = strip(d.position, (px(accents::SIZE.0), px(accents::SIZE.1))).visible(false).transparent(true).click_through(true);
        WindowSpec::from_app(format!("accents-{n}"), app).options(options).on_created(move |w| {
            let _ = window.set(w);
        }).into()
    };
    displays.iter().enumerate().map(one).collect()
}

/// What is being said, on the main monitor only. As the keys, it is also over what is in full screen
fn captions(hub: &Arc<hub::Hub>, displays: &[Display]) -> Option<rune::AnyWindowSpec> {
    let d = displays.iter().find(|d| d.position == (0, 0)).or(displays.first())?;
    let px = |points: f32| (points as f64 * d.scale).round() as u32;
    let feed = Arc::new(captions::Feed::default());
    if std::env::args().len() == 1 {
        captions::run(feed.clone());
    }
    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--captions") {
        let arg = |n: usize, old: &str| std::env::args().nth(n).unwrap_or(old.into());
        captions::trial(feed.clone(), arg(2, ""), arg(3, "captions.txt"));
    }
    let size = (px(captions::SIZE.0), px(captions::SIZE.1));
    let state = captions::Captions::new(hub.clone(), feed, place::Screen { at: d.position, size: d.size, scale: d.scale }, size);
    let window = state.window.clone();
    let spec = AppSpec::<captions::Captions> {
        fonts: rune_theme_opencode::FONTS, families: fonts::families(settings::now().font), setup: Some(captions::setup), poll: Some(captions::poll),
        scenes: &[
            #[cfg(debug_assertions)]
            ("legenda", captions::pretend),
            #[cfg(debug_assertions)]
            ("legenda-derretida", captions::pretend_molten),
        ],
        ..AppSpec::without_init("Metal captions", captions::SIZE, captions::view)
    };
    // They are only there while somebody speaks, and the metal flows slowly
    let app = App::new(spec).with_state(state).ambient_fps(metal::SHINE);
    let spec = WindowSpec::from_app("captions", app).options(strip(d.position, size).visible(false).transparent(true).click_through(true)).on_created(move |w| {
        let _ = window.set(w);
    });
    Some(spec.into())
}

/// The notifications, on the main monitor only
fn notices(hub: &Arc<hub::Hub>, feed: &Arc<toasts::Feed>, displays: &[Display]) -> Option<rune::AnyWindowSpec> {
    let d = displays.iter().find(|d| d.position == (0, 0)).or(displays.first())?;
    let px = |points: f32| (points as f64 * d.scale).round() as u32;
    let (feed, flow) = (feed.clone(), metal::Flow::default());
    if std::env::args().len() == 1 {
        toasts::run(feed.clone(), hub.clone());
        record::follow(hub.clone());
        shot::run(feed.clone());
    }
    // `metal --toasts`: some of them for a moment, beside a Metal that is in use
    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--toasts") {
        hub.load_icons(load_icon);
        let feed = feed.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(1));
            toasts::pretend(&feed);
            std::thread::sleep(Duration::from_secs(8));
            quit();
        });
    }
    let state = toasts::Toasts::new(hub.clone(), feed, flow.clone(), d.scale);
    let window = state.window.clone();
    let spec = AppSpec::<toasts::Toasts> {
        fonts: rune_theme_opencode::FONTS, families: fonts::families(settings::now().font), setup: Some(toasts::setup), poll: Some(toasts::poll),
        scenes: &[
            #[cfg(debug_assertions)]
            ("cheia", |s| toasts::pretend(&s.feed)),
            #[cfg(debug_assertions)]
            ("foto", |s| shot::pretend(&s.feed)),
        ],
        ..AppSpec::without_init("Metal toasts", toasts::SIZE, toasts::view)
    };
    let app = App::new(spec).with_state(state).compositor(metal::Metal::new(flow)).ambient_fps(metal::GLIDE).on_focus(toasts::on_focus);
    let size = (px(toasts::SIZE.0), px(toasts::SIZE.1));
    let (all, at) = (hub.clone(), d.position);
    let position = (at.0 + d.size.0 as i32 - size.0 as i32, at.1 + px(look::BAR) as i32);
    let spec = WindowSpec::from_app("toasts", app).options(strip(position, size).transparent(true)).on_created(move |w| {
        let _ = window.set(w.clone());
        all.handles.lock().unwrap().push((at, w));
    });
    Some(spec.into())
}

/// Something to draw when there is no computer to look at
fn demo() -> hub::Snap {
    use hub::*;
    let space = |name: &str, focused, shown| Workspace { name: name.into(), focused, shown, used: true, monitor: (0, 0) };
    let app = |name: &str, pinned, windows: &[isize]| DockApp {
        key: name.into(), name: name.into(), icon: String::new(), launch: String::new(), pinned, windows: windows.to_vec(),
    };
    Snap {
        cpu: vec![0.1, 0.2, 0.15, 0.3, 0.5, 0.9, 0.7, 0.4, 0.3, 0.35, 0.2, 0.25, 0.6, 0.42],
        memory: 0.61, memories: vec![0.61; 14], down: 1_240_000, up: 38_000,
        net: crate::net::Net { level: crate::net::Level::Internet, name: "Ethernet".into(), speed: 1_000_000_000, ip: "192.168.0.10".into(), router: "192.168.0.1".into(), ..Default::default() },
        quality: Some(quality::Quality { wait: 23, shake: 1, lost: 0 }),
        volume: Some((40, false)), battery: None,
        date: lang::date((4, 24, 12)), time: "15:42".into(), focused: 3,
        wm: Some(Wm { workspaces: vec![space("1", false, false), space("2", true, true), space("3", false, false)], ..Default::default() }),
        windows: vec![Window { handle: 3, title: "nvim ~/metal/src/main.rs".into(), app_id: String::new(), exe: r"C:\t\Terminal.exe".into() }],
        settings: Default::default(), update: None, privacy: Default::default(), recording: None, notices: 2,
        dock: vec![app("Comet", true, &[1, 2]), app("Explorer", true, &[]), app("Terminal", false, &[3]), app("Claude", false, &[4])],
        island: 0.0, taskbar: false, trash: true, recent: vec![3, 1, 2, 4],
    }
}
