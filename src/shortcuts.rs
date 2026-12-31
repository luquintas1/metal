//! The page of `/config` with the shortcuts of the windows: what each one does, and its keys. A
//! click on the keys waits for others. It changes `keys.txt` (`keys.rs`), as an editor would.
use crate::lang::tr;
use crate::keys::{self, Catch, Do, File, Line};
use crate::look::*;
use crate::panel::{Panel, button};
use crate::tree::{Dir, Layout, State};
use crate::{settings, sys};
use rune::{El, Tx, WheelEvent, col, el, row};
use std::sync::Arc;
use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_SHIFT, MOD_WIN, VK_ESCAPE, VK_F13, VK_F24};

/// Lines on the list at a time
const LINES: usize = 13;
const HIGH: f32 = 30.0;

/// What is being changed: the keys of a line, or one more for it
struct Asked {
    file: Arc<File>,
    /// In `File::lines`
    line: usize,
    /// In `Line::names`. `None` is a new one
    name: Option<usize>,
    /// It belongs to another line: its place there, and its name
    taken: Option<(usize, String)>,
    /// Hears the keyboard for as long as it is here
    _catch: Option<Catch>,
}

#[derive(Default)]
pub struct Page {
    first: usize,
    asked: Option<Asked>,
    why: Option<String>,
}

impl Page {
    /// Whatever was being asked, not any more
    pub fn close(&mut self) {
        (self.asked, self.why) = (None, None);
    }
}

fn arrow(d: Dir) -> &'static str {
    match d { Dir::Left => "←", Dir::Right => "→", Dir::Up => "↑", Dir::Down => "↓" }
}

/// What it does, in a few words
fn says(what: &Do) -> String {
    match what {
        Do::Focus(d) => tr!("Foco {}", "Focus {}", arrow(*d)),
        Do::Move(d) => tr!("Mover {}", "Move {}", arrow(*d)),
        Do::Monitor(d) => format!("Monitor {}", arrow(*d)),
        Do::Width(by) => tr!("Largura {by:+}%", "Width {by:+}%"),
        Do::Height(by) => tr!("Altura {by:+}%", "Height {by:+}%"),
        Do::Space(n) => format!("Workspace {}", n + 1),
        Do::Send(n) => tr!("Levar ao {}", "Send to {}", n + 1),
        Do::Layout(l) => match l {
            Layout::Fibonacci => tr("Formato fibonacci", "Fibonacci layout"),
            Layout::Main => tr("Formato principal", "Main layout"),
            Layout::Columns => tr("Formato colunas", "Columns layout"),
            Layout::Rows => tr("Formato linhas", "Rows layout"),
            Layout::Grid => tr("Formato grade", "Grid layout"),
        }.into(),
        Do::Next(1) => tr("Próximo workspace", "Next workspace").into(),
        Do::Next(_) => tr("Workspace anterior", "Previous workspace").into(),
        Do::Last => tr("Último usado", "Last used").into(),
        Do::Toggle(State::Max) => tr("Maximizar", "Maximize").into(),
        Do::Toggle(State::Full) => tr("Tela cheia", "Full screen").into(),
        Do::Toggle(State::Float) => tr("Flutuar", "Float").into(),
        Do::Toggle(State::Min) => tr("Minimizar", "Minimize").into(),
        Do::Toggle(State::Tiled) => tr("Encaixar", "Tile").into(),
        Do::Cycle => tr("Ir às flutuantes", "Go to floating ones").into(),
        Do::Promote => tr("Ir ao maior espaço", "Go to the largest space").into(),
        Do::Close => tr("Fechar janela", "Close window").into(),
        Do::Pause => tr("Pausar atalhos", "Pause shortcuts").into(),
        Do::Redraw => tr("Arrumar de novo", "Arrange again").into(),
        Do::Reload => tr("Reler o arquivo", "Read the file again").into(),
        Do::Mode(name) if name.is_empty() => tr("Sair do modo", "Leave the mode").into(),
        Do::Mode(name) => tr!("Modo {name}", "Mode {name}"),
        Do::Off => tr("Desligar janelas", "Turn off windows").into(),
        Do::Mic => tr("Silenciar o microfone", "Mute the microphone").into(),
        Do::Programs => tr("Gráficos dos processos", "Process charts").into(),
        Do::Notices => tr("Notificações", "Notifications").into(),
        Do::Captions => tr("Legenda do que é dito", "Captions of what is said").into(),
        Do::Mixer => tr("Mixer de metal líquido", "Liquid metal mixer").into(),
        Do::Shot => tr("Foto da tela", "Screenshot").into(),
        Do::Record(false) => tr("Gravar a tela", "Record the screen").into(),
        Do::Record(true) => tr("Gravar com microfone", "Record with microphone").into(),
        Do::Reach(_) => String::new(),
        Do::Run(line) => {
            let (program, args) = line.split_once(' ').unwrap_or((line, ""));
            let program = program.rsplit(['\\', '/']).next().unwrap_or(program);
            let program = program.strip_suffix(".exe").unwrap_or(program);
            // The profile says more than the terminal it opens in
            let args = args.strip_prefix("-p ").unwrap_or("").replace('"', "");
            tr!("Abrir {}", "Open {}", if args.is_empty() { program } else { &args })
        }
    }
}

/// "alt+shift+left" as people write it
fn pretty(name: &str) -> String {
    let one = |part: &str| match part {
        "left" => "←".into(),
        "right" => "→".into(),
        "up" => "↑".into(),
        "down" => "↓".into(),
        "enter" => "Enter".into(),
        "escape" => "Esc".into(),
        "space" => tr("Espaço", "Space").into(),
        "comma" => ",".into(),
        "period" => ".".into(),
        "minus" => "-".into(),
        "equal" => "=".into(),
        other => {
            let mut c = other.chars();
            c.next().map_or(String::new(), |first| first.to_uppercase().chain(c).collect())
        }
    };
    name.split('+').map(one).collect::<Vec<String>>().join("+")
}

/// Why this one can't be a shortcut, out of a mode. Who really wants it can still write it in the file
fn refused(mods: u32, code: u32) -> Option<&'static str> {
    let name = keys::name(mods, code);
    match name.as_deref() {
        None => return Some(tr("Essa tecla não serve", "That key won't do")),
        Some("alt+space") => return Some(tr("Alt+Espaço é da busca", "Alt+Space is the search")),
        Some("alt+tab" | "alt+shift+tab") => return Some(tr("Esse troca de janela", "That one switches windows")),
        Some("alt+escape" | "alt+shift+escape" | "alt+f4") => return Some(tr("Esse é do Windows", "That one is Windows'")),
        _ => {}
    }
    // Every program would lose the key
    let free = mods & (MOD_ALT.0 | MOD_WIN.0) != 0 || (VK_F13.0 as u32..=VK_F24.0 as u32).contains(&code);
    (!free).then_some(tr("Junte Alt ou Win, para não tirar a tecla dos programas", "Add Alt or Win, so programs don't lose the key"))
}

/// The only way out of a mode has to stay
fn is_exit(l: &Line) -> bool {
    !l.mode.is_empty() && l.what == Do::Mode(String::new()) && l.names.len() == 1
}

fn ask(s: &mut Panel, line: usize, name: Option<usize>, tx: &mut Tx) {
    animate(tx);
    let file = keys::now();
    if line >= file.lines.len() {
        return;
    }
    s.keys.close();
    let me = s.me.clone().filter(|m| m.is_visible());
    let catch = me.and_then(|me| {
        Catch::new(move |mods, code| me.update(move |s: &mut Panel, tx| heard(s, mods, code, tx)))
    });
    s.keys.asked = Some(Asked { file, line, name, taken: None, _catch: catch });
}

/// The keys that came for what was asked
fn heard(s: &mut Panel, mods: u32, code: u32, tx: &mut Tx) {
    animate(tx);
    let Some(mut a) = s.keys.asked.take() else { return };
    if (mods & !MOD_SHIFT.0, code) == (0, VK_ESCAPE.0 as u32) {
        return;
    }
    let l = &a.file.lines[a.line];
    let no = if l.mode.is_empty() { refused(mods, code) } else { keys::name(mods, code).is_none().then_some(tr("Essa tecla não serve", "That key won't do")) };
    let (None, Some(new)) = (no, keys::name(mods, code)) else {
        let (line, name) = (a.line, a.name);
        // Asks for another one, and tells why
        drop(a);
        ask(s, line, name, tx);
        s.keys.why = no.map(Into::into);
        return;
    };
    let same = |k: &String| keys::key(k) == Some((mods, code));
    if l.names.iter().any(same) {
        return; // It already does this
    }
    let other = a.file.lines.iter().position(|o| o.mode == l.mode && o.names.iter().any(same));
    match other {
        Some(o) if is_exit(&a.file.lines[o]) => s.keys.why = Some(tr!("{} é a saída do modo", "{} is the way out of the mode", pretty(&new))),
        Some(o) => {
            (a.taken, a._catch) = (Some((o, new)), None);
            s.keys.asked = Some(a);
        }
        None => give(s, a, new),
    }
}

fn give(s: &mut Panel, a: Asked, new: String) {
    let l = &a.file.lines[a.line];
    let mut names = l.names.clone();
    match a.name {
        Some(n) if n < names.len() => names[n] = new.clone(),
        _ => names.push(new.clone()),
    }
    let mut changes = vec![(l.at, names)];
    if let Some((other, _)) = &a.taken {
        let o = &a.file.lines[*other];
        changes.push((o.at, o.names.iter().filter(|n| keys::key(n) != keys::key(&new)).cloned().collect()));
    }
    s.keys.why = keys::save(&a.file, &changes).err();
}

/// Without the one that was going to be another
fn remove(s: &mut Panel, tx: &mut Tx) {
    animate(tx);
    let Some(a) = s.keys.asked.take() else { return };
    let l = &a.file.lines[a.line];
    if is_exit(l) {
        s.keys.why = Some(tr("Sem ela não dá para sair do modo", "Without it there is no way out of the mode").into());
        return;
    }
    let names = l.names.iter().enumerate().filter(|n| Some(n.0) != a.name).map(|n| n.1.clone()).collect();
    s.keys.why = keys::save(&a.file, &[(l.at, names)]).err();
}

/// The names of the modes take a place on the list too
enum Item<'a> {
    Mode(&'a str),
    Line(usize, &'a Line),
}

fn items(f: &File) -> Vec<Item<'_>> {
    let (mut out, mut mode) = (vec![], "");
    for (i, l) in f.lines.iter().enumerate() {
        if l.mode != mode {
            mode = &l.mode;
            out.push(Item::Mode(mode));
        }
        out.push(Item::Line(i, l));
    }
    out
}

fn line_view(s: &Panel, i: usize, l: &Line) -> El {
    let asked = s.keys.asked.as_ref().filter(|a| a.line == i && a.taken.is_none());
    let chip = |n: Option<usize>, text: String| {
        let on = asked.is_some_and(|a| a.name == n);
        let out = row().key(format!("keys-{i}-{}", n.map_or("new".into(), |n| n.to_string()))).role("button").label(format!("{}: {text}", says(&l.what)))
            .h(22.0).px(6.0).center_y().radius(radius() * 0.35).border(1.0, if on { accent() } else { line() })
            .on_press(move |s: &mut Panel, tx: &mut Tx| ask(s, i, n, tx))
            .child(t(if on { "...".into() } else { text }, SMALL, if on { accent() } else { ink() }));
        at_once(if on { out } else { out.hover_fill(raised()) })
    };
    let chips = l.names.iter().enumerate().map(|(n, name)| chip(Some(n), pretty(name))).chain([chip(None, "+".into())]);
    at_once(row().key(format!("line-{i}"))).w_full().h(HIGH).px(12.0).gap(4.0).center_y()
        .child(t(says(&l.what), BODY, if asked.is_some() { ink() } else { muted() }).min_w(0.0).grow(1.0).truncate())
        .children(chips.collect::<Vec<_>>())
}

/// What to do now, always of the same height: the list does not move under the mouse
fn foot(s: &Panel, f: &File) -> El {
    let cancel = || button("keys-cancel", tr("Cancelar", "Cancel"), false, |s, tx| { animate(tx); s.keys.close() });
    let (text, color, buttons) = match &s.keys.asked {
        Some(a) => {
            let l = &a.file.lines[a.line];
            match &a.taken {
                Some((o, new)) => {
                    let text = tr!("{} já é de \"{}\"", "{} is already \"{}\"", pretty(new), says(&a.file.lines[*o].what));
                    let take = button("keys-take", tr("Trazer para cá", "Bring it here"), true, |s, tx| {
                        animate(tx);
                        if let Some(a) = s.keys.asked.take() && let Some((_, new)) = a.taken.clone() {
                            give(s, a, new);
                        }
                    });
                    (text, accent(), vec![take, cancel()])
                }
                None => {
                    let why = s.keys.why.clone();
                    let color = if why.is_some() { accent() } else { ink() };
                    let text = why.unwrap_or_else(|| tr!("{}: aperte as teclas", "{}: press the keys", says(&l.what)));
                    let drop = a.name.map(|_| button("keys-remove", tr("Tirar", "Remove"), false, remove));
                    (text, color, drop.into_iter().chain([cancel()]).collect())
                }
            }
        }
        None => {
            let wrong = f.wrong.map(|n| tr!("A linha {n} do keys.txt não faz sentido", "Line {n} of keys.txt makes no sense"));
            let off = (!settings::now().tiles).then(|| tr("Sem organizar as janelas (aba Janelas), só valem os de foto e gravação da tela", "While windows are not arranged (Windows tab), only the screenshot and recording ones work").to_string());
            let bad = s.keys.why.clone().or(wrong);
            let color = if bad.is_some() { accent() } else { faint() };
            let text = bad.or(off).unwrap_or_else(|| tr("Clique nas teclas para trocar, no + para somar", "Click the keys to change them, or the + to add more").into());
            (text, color, vec![button("keys-file", tr("Abrir keys.txt", "Open keys.txt"), false, |_, _| sys::open(keys::path().to_string_lossy(), ""))])
        }
    };
    at_once(col().key("keys-foot")).w_full().h(84.0).px(12.0).pt(8.0).gap(8.0)
        .child(col().w_full().h(36.0).justify_center().child(t(text, SMALL, color).w_full().max_lines(2)))
        .child(row().gap(8.0).children(buttons))
}

pub fn view(s: &Panel) -> El {
    let file = keys::now();
    // What was asked is about the file as it was
    let file = s.keys.asked.as_ref().map_or(file, |a| a.file.clone());
    let all = items(&file);
    let last = all.len().saturating_sub(LINES);
    let first = s.keys.first.min(last);
    let one = |item: &Item| match item {
        Item::Mode(name) => at_once(row().key(format!("mode-{name}"))).w_full().h(HIGH).px(12.0).center_y().child(t(tr!("no modo {name}", "in the {name} mode"), SMALL, faint())),
        Item::Line(i, l) => line_view(s, *i, l),
    };
    let list = all.iter().skip(first).take(LINES).map(one).collect::<Vec<_>>();
    // Where the list is among all of them
    let (n, high) = (all.len().max(1) as f32, LINES as f32 * HIGH);
    let mark = el().pin(None, Some(high * first as f32 / n), Some(0.0), None).size(3.0, high * (LINES as f32 / n).min(1.0)).radius(1.5).fill(line());
    let list = el().key("keys").w_full().h(high).hit()
        .on_wheel(move |s: &mut Panel, e: WheelEvent, _: &mut Tx| {
            s.keys.first = if e.dy < 0.0 { first + 3 } else { first.saturating_sub(3) }.min(last);
            true
        })
        .child(col().w_full().pr(2.0).children(list)).child(mark);
    col().w_full().child(list).child(foot(s, &file))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;

    const ALT: u32 = MOD_ALT.0;

    fn names(what: &str) -> Vec<String> {
        keys::now().lines.iter().find(|l| l.mode.is_empty() && says(&l.what) == what).unwrap().names.clone()
    }

    fn press(s: &mut Panel, what: &str, name: Option<usize>, mods: u32, code: char) {
        let line = keys::now().lines.iter().position(|l| l.mode.is_empty() && says(&l.what) == what).unwrap();
        ask(s, line, name, &mut Tx::default());
        heard(s, mods, code as u32, &mut Tx::default());
    }

    /// From `panel.rs`, that knows how to make one
    pub fn the_keys_change(s: &mut Panel) {
        // Another one, one more, and none
        press(s, "Maximizar", Some(0), ALT, 'Y');
        assert_eq!(names("Maximizar"), ["alt+y"]);
        press(s, "Maximizar", None, ALT | MOD_SHIFT.0, 'Y');
        assert_eq!(names("Maximizar"), ["alt+y", "alt+shift+y"]);
        ask(s, keys::now().lines.iter().position(|l| says(&l.what) == "Maximizar").unwrap(), Some(0), &mut Tx::default());
        remove(s, &mut Tx::default());
        assert_eq!(names("Maximizar"), ["alt+shift+y"]);
        // What belongs to another asks first, and leaves the other without it
        press(s, "Maximizar", Some(0), ALT, 'F');
        assert_eq!((names("Maximizar"), names("Tela cheia")), (vec!["alt+shift+y".into()], vec!["alt+f".into()]));
        let a = s.keys.asked.take().unwrap();
        let new = a.taken.clone().unwrap().1;
        give(s, a, new);
        assert_eq!((names("Maximizar"), names("Tela cheia")), (vec!["alt+f".into()], vec![]));
        press(s, "Tela cheia", None, ALT, 'T');
        assert_eq!(names("Tela cheia"), ["alt+t"]);
        // These would take a key from every program: it goes on asking
        for (mods, code) in [(0, 'A'), (MOD_CONTROL.0, 'C'), (ALT, ' '), (ALT, '\t'), (MOD_SHIFT.0, 'A')] {
            press(s, "Maximizar", Some(0), mods, code);
            assert!(s.keys.why.is_some() && s.keys.asked.is_some(), "{mods} {code}");
        }
        heard(s, 0, VK_ESCAPE.0 as u32, &mut Tx::default());
        assert!(s.keys.asked.is_none());
        assert_eq!(names("Maximizar"), ["alt+f"]);
        // In a mode any key will do, but the last way out stays
        let f = keys::now();
        let out = f.lines.iter().position(|l| l.mode == "resize" && l.what == Do::Mode(String::new())).unwrap();
        for _ in 0..3 {
            ask(s, out, Some(0), &mut Tx::default());
            remove(s, &mut Tx::default());
        }
        assert_eq!(keys::now().lines[out].names.len(), 1);
        assert!(keys::now().wrong.is_none());
    }

    #[test]
    fn everything_has_a_name() {
        let run = || says(&Do::Run(r"%X%\a\rust-explorer.exe --new-window".into()));
        named();
        assert_eq!(run(), "Abrir rust-explorer");
        settings::change(|s| s.language = 2);
        named();
        assert_eq!(run(), "Open rust-explorer");
    }

    fn named() {
        let f = keys::now();
        let mut all: Vec<_> = f.lines.iter().map(|l| (&l.mode, says(&l.what))).collect();
        assert!(all.iter().all(|a| !a.1.is_empty() && a.1.chars().count() <= 24), "{all:?}");
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
        assert_eq!(pretty("alt+shift+left"), "Alt+Shift+←");
        assert_eq!(items(&f).len(), n + 1);
    }
}
