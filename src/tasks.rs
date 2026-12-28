//! The list of the open programs with what each one uses, in the panel and in the spotlight. How they
//! are measured and ended is in `procs.rs`.
use crate::lang::{Tr, tr};
use crate::hub::Hub;
use crate::look::*;
use crate::metal::metal;
use crate::panel::{Kind, Panel};
use crate::procs::{self, Guard, Program, Watch};
use crate::{dock, search};
use rune::{El, Icon, Key, KeyEvent, Tx, WheelEvent, col, el, icon, row};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Programs on the list at a time
const MOST: usize = 12;
const ROW: f32 = 44.0;
/// After this, who was asked to close and did not is asked nicely again
const PATIENCE: Duration = Duration::from_secs(60);

/// What the list is sorted by
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum By {
    #[default]
    Cpu,
    Memory,
}

pub struct Line {
    pub program: Program,
    /// It is over, but its place stays until nobody is choosing
    gone: bool,
}

/// What pressing does to a program now
#[derive(Clone, Copy, Debug, PartialEq)]
enum Next {
    Nothing,
    Close,
    Force,
}

#[derive(Default)]
pub struct Page {
    pub watch: Arc<Watch>,
    pub lines: Vec<Line>,
    by: By,
    /// Folded words
    filter: Vec<String>,
    /// The mouse is over the list, or one was picked: nobody changes places
    pub over: bool,
    pub touched: bool,
    first: usize,
    asked: Vec<(String, Instant)>,
    seen: u64,
}

/// What comes after `/processos`, if that is what was typed
pub fn wanted(typed: &str) -> Option<&str> {
    let (word, rest) = typed.trim_start().split_once(char::is_whitespace)?;
    ["/processos", "/processes"].iter().any(|w| word.eq_ignore_ascii_case(w)).then_some(rest.trim())
}

/// As the Task Manager writes it
fn bytes(n: u64) -> String {
    let mb = n as f64 / (1u64 << 20) as f64;
    if mb < 1000.0 { format!("{mb:.0} MB") } else { format!("{:.1} GB", mb / 1024.0) }
}

fn percent(share: f32) -> String {
    let n = share * 100.0;
    if n < 0.05 { "0%".into() } else { format!("{n:.1}%") }
}

impl Page {
    pub fn open(&mut self, hub: &Arc<Hub>, by: By) {
        self.close();
        self.by = by;
        self.watch.open(hub);
    }

    pub fn close(&mut self) {
        self.watch.close();
        self.lines.clear();
        self.filter.clear();
        (self.over, self.touched, self.first) = (false, false, 0);
    }

    /// Only the ones that have these words
    pub fn look(&mut self, hub: &Arc<Hub>, words: &str) {
        self.watch.open(hub);
        self.filter = search::fold(words).split_whitespace().map(String::from).collect();
        self.touched = false;
        self.arrange(false);
    }

    /// Whether there is something new to show
    pub fn follow(&mut self) -> bool {
        let version = self.watch.version();
        if std::mem::replace(&mut self.seen, version) == version {
            return false;
        }
        self.asked.retain(|a| a.1.elapsed() < PATIENCE);
        self.arrange(self.over || self.touched);
        true
    }

    fn arrange(&mut self, held: bool) {
        let mut new = self.watch.programs();
        new.retain(|p| {
            let name = search::fold(&p.name);
            self.filter.iter().all(|w| name.contains(w) || procs::file(&p.key).contains(w))
        });
        // In steps, or the ones that do nothing would change places all the time
        let order = |p: &Program| {
            let (cpu, memory) = ((p.cpu * 1000.0) as u64, p.memory >> 20);
            std::cmp::Reverse(if self.by == By::Cpu { (cpu, memory) } else { (memory, cpu) })
        };
        new.sort_by(|a, b| order(a).cmp(&order(b)).then_with(|| a.key.cmp(&b.key)));
        if held {
            for l in &mut self.lines {
                l.gone = match new.iter().position(|p| p.key == l.program.key) {
                    Some(i) => { l.program = new.remove(i); false }
                    None => { (l.program.cpu, l.program.memory) = (0.0, 0); true }
                };
            }
        } else {
            self.lines.clear();
        }
        self.lines.extend(new.into_iter().map(|program| Line { program, gone: false }));
        self.first = self.first.min(self.lines.len().saturating_sub(MOST));
    }

    fn was_asked(&self, key: &str) -> bool {
        self.asked.iter().any(|a| a.0 == key)
    }

    fn next(&self, l: &Line) -> Next {
        let p = &l.program;
        match p.guard {
            _ if l.gone || self.watch.refused(&p.key).is_some() => Next::Nothing,
            Guard::Free | Guard::Windowed if !p.windows.is_empty() && !self.was_asked(&p.key) => Next::Close,
            Guard::Free => Next::Force,
            _ => Next::Nothing,
        }
    }

    /// Closes it, or ends it when it did not want to. `careful`: asks again whatever it does. Otherwise
    /// only what closes many windows or loses something does
    pub fn press(&mut self, i: usize, sure: &mut bool, careful: bool) {
        self.touched = true;
        let Some(l) = self.lines.get(i) else { return };
        let (next, key) = (self.next(l), l.program.key.clone());
        let asks = careful || next == Next::Force || l.program.windows.len() > 1;
        *sure = next != Next::Nothing && asks && !*sure;
        if *sure {
            return;
        }
        match next {
            Next::Nothing => {}
            Next::Close => {
                self.watch.ask_to_close(&key);
                self.asked.push((key, Instant::now()));
            }
            Next::Force => self.watch.force(&key),
        }
    }

    /// Under its name, and whether it wants to be seen. `again`: what confirms
    pub fn about(&self, l: &Line, sure: bool, again: &str) -> (String, bool) {
        let p = &l.program;
        if l.gone {
            return (tr("fechou", "closed").into(), false);
        }
        if let Some(why) = self.watch.refused(&p.key) {
            return (why.into(), true);
        }
        match self.next(l) {
            Next::Close if sure && p.windows.len() > 1 => return (tr!("{again} fecha as {} janelas", "{again} closes its {} windows", p.windows.len()), true),
            Next::Close if sure => return (tr!("{again} fecha", "{again} closes it"), true),
            Next::Force if sure => return (tr!("{again} força, sem salvar nada", "{again} forces it, saving nothing"), true),
            Next::Force if self.was_asked(&p.key) => return (tr("ainda aberto. Dá para forçar", "still open. You can force it").into(), true),
            _ => {}
        }
        let count: String = if p.all.len() == 1 { tr("1 processo", "1 process").into() } else { tr!("{} processos", "{} processes", p.all.len()) };
        let kind = match p.guard {
            Guard::Metal => tr("este aqui", "this one"),
            Guard::Windows => tr("do Windows", "Windows"),
            Guard::Service => tr("serviço", "service"),
            _ if p.windows.is_empty() => tr("sem janela", "no window"),
            _ => return (count, false),
        };
        // The end is what is cut when there is no room
        (format!("{kind} · {count}"), false)
    }

    /// Why there are none
    pub fn why(&self) -> &'static str {
        if self.watch.programs().is_empty() { tr("medindo...", "measuring...") } else { tr("nenhum programa aberto com esse nome", "no open program with that name") }
    }

    #[cfg(any(test, debug_assertions))]
    pub fn pretend(&mut self, by: By, words: &str) {
        self.by = by;
        self.filter = search::fold(words).split_whitespace().map(String::from).collect();
        self.watch.publish(procs::pretend());
        self.follow();
    }
}

/// One of its numbers, always with the same room
pub fn number(l: &Line, what: By, on: bool) -> El {
    let text = if what == By::Cpu { percent(l.program.cpu) } else { bytes(l.program.memory) };
    row().min_w(54.0 * zoom()).justify_end().child(t(text, SMALL, if l.gone { faint() } else if on { ink() } else { muted() }))
}

/// The ones with windows are easier to see than the ones behind
pub fn name(l: &Line, on: bool) -> El {
    let color = if l.gone || !on && l.program.windows.is_empty() { faint() } else if on { ink() } else { muted() };
    t(l.program.name.clone(), if l.program.windows.is_empty() { BODY } else { STRONG }, color)
}

fn sort(s: &mut Panel, by: By) {
    s.kind = Kind::Programs(by);
    s.tasks.by = by;
    (s.tasks.touched, s.tasks.first, s.picked, s.sure) = (false, 0, 0, false);
    s.tasks.arrange(false);
}

fn pick(s: &mut Panel, i: usize) {
    if s.picked != i || !s.tasks.touched {
        (s.picked, s.sure, s.tasks.touched) = (i, false, true);
    }
    s.tasks.first = s.tasks.first.min(i).max((i + 1).saturating_sub(MOST));
}

pub fn on_key(s: &mut Panel, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let n = s.tasks.lines.len();
    tx.instant();
    match ev.key {
        Key::Left | Key::Right => sort(s, if s.tasks.by == By::Cpu { By::Memory } else { By::Cpu }),
        _ if n == 0 => return false,
        // The first key only shows which one is picked: until then they change places
        Key::Down | Key::Tab => pick(s, if s.tasks.touched { (s.picked + 1) % n } else { 0 }),
        Key::Up => pick(s, if s.tasks.touched { (s.picked + n - 1) % n } else { n - 1 }),
        Key::Enter | Key::Delete if !s.tasks.touched => pick(s, 0),
        Key::Enter if !s.sure && s.tasks.lines.get(s.picked).is_some_and(|l| !l.program.windows.is_empty()) => {
            let snap = s.hub.snap();
            if let Some(h) = s.tasks.lines.get(s.picked).and_then(|l| snap.by_use(&l.program.windows).first().copied()) {
                dock::go(&snap, h);
                tx.close_window();
            }
        }
        Key::Enter | Key::Delete => s.tasks.press(s.picked, &mut s.sure, false),
        _ => return false,
    }
    true
}

fn line_of(s: &Panel, i: usize, l: &Line) -> El {
    let (page, p) = (&s.tasks, &l.program);
    let on = page.touched && i == s.picked;
    let (about, loud) = page.about(l, on && s.sure, tr("de novo", "again"));
    let line = |words: El, number: Option<El>| row().w_full().center_y().child(words.min_w(0.0).grow(1.0).truncate()).children(number);
    let other = if page.by == By::Cpu { By::Memory } else { By::Cpu };
    // What has to be read takes the place of the number that matters less
    let words = col().min_w(0.0).grow(1.0).gap(3.0).child(line(name(l, on), Some(number(l, page.by, true))))
        .child(line(t(about, SMALL, if loud { accent() } else { faint() }), (!loud).then(|| number(l, other, false))));
    // The place of the button stays, so the numbers are one under the other
    let end = el().key(format!("end-{i}")).size(24.0, 24.0).radius(radius() * 0.4).center();
    let end = match page.next(l) {
        Next::Nothing => end,
        next => end.role("button").label(format!("{}: {}", if next == Next::Close { tr("Fechar", "Close") } else { tr("Forçar o fim", "Force to end") }, p.name)).hover_fill(raised())
            .on_press(move |s: &mut Panel| {
                pick(s, i);
                s.tasks.press(i, &mut s.sure, false);
            })
            .child(icon(&CLOSE, 10.0).color(if next == Next::Force && page.was_asked(&p.key) { accent() } else { faint() })),
    };
    let out = at_once(row().key(format!("program-{i}"))).role("option").label(p.name.clone()).w_full().h(ROW).pl(10.0).pr(5.0).gap(10.0).center_y().radius(radius() * 0.5)
        .on_press(move |s: &mut Panel| pick(s, i))
        .child(dock::picture(&s.hub, &p.icon, &p.name, 20.0).opacity(if l.gone { 0.35 } else { 1.0 })).child(words).child(end);
    if on { out.fill(raised()).child(metal(0.0).absolute(0.0, 12.0).size(3.0, 20.0).radius(1.5)) } else { out.hover_fill(hover()) }
}

pub fn view(s: &Panel) -> El {
    let (x, page) = (s.hub.snap(), &s.tasks);
    // The same numbers as in the rings
    let tab = |by: By, sign: &'static Icon, name: Tr, share: f32| {
        let on = page.by == by;
        let color = if on { ink() } else { muted() };
        let out = at_once(row().key(format!("by-{}", name.0))).role("tab").label(tr!("Ordenar por {}", "Sort by {}", name.now().to_lowercase())).w(0.0).grow(1.0).h(32.0).px(8.0).gap(6.0).center_y().radius(radius() * 0.5)
            .on_press(move |s: &mut Panel| sort(s, by))
            .child(icon(sign, 13.0).color(color)).child(t(name.now(), BODY, color).min_w(0.0).grow(1.0).truncate()).child(t(format!("{:.0}%", share * 100.0), STRONG, color));
        if on { out.fill(raised()) } else { out.hover_fill(hover()) }
    };
    let tabs = row().w_full().gap(4.0).mb(6.0)
        .child(tab(By::Cpu, &CHIP, Tr::same("CPU"), x.cpu.last().copied().unwrap_or(0.0))).child(tab(By::Memory, &MEMORY, Tr("Memória", "Memory"), x.memory));
    let high = MOST as f32 * ROW;
    let mut list = el().key("programs").role("listbox").w_full().h(high).hit()
        .on_hover_change(|s: &mut Panel, on, _: &mut Tx| {
            s.tasks.over = on;
            if !on && !s.sure {
                (s.tasks.touched, s.picked) = (false, 0);
            }
        })
        .on_wheel(|s: &mut Panel, e: WheelEvent, _: &mut Tx| {
            let last = s.tasks.lines.len().saturating_sub(MOST);
            s.tasks.first = if e.dy < 0.0 { s.tasks.first + 3 } else { s.tasks.first.saturating_sub(3) }.min(last);
            true
        });
    if page.lines.is_empty() {
        list = list.child(at_once(row().key("why")).h(ROW).px(10.0).center_y().child(t(page.why(), BODY, faint())));
    } else {
        let n = page.lines.len();
        let rows = page.lines.iter().enumerate().skip(page.first).take(MOST).map(|(i, l)| line_of(s, i, l));
        list = list.child(col().key("rows").w_full().pr(6.0).children(rows.collect::<Vec<_>>()));
        if n > MOST {
            // Where the list is among all of them
            list = list.child(el().key("place").pin(None, Some(high * page.first as f32 / n as f32), Some(0.0), None).size(3.0, high * MOST as f32 / n as f32).radius(1.5).fill(line()));
        }
    }
    let hint = |key: &'static str, what: &'static str| row().gap(6.0).child(t(key, SMALL, muted())).child(t(what, SMALL, faint()));
    let hints = row().w_full().h(26.0).px(10.0).mt(4.0).gap(14.0).center_y().child(hint("enter", tr("ir até ele", "go to it"))).child(hint("del", tr("fechar", "close"))).child(hint("←→", tr("ordem", "order")));
    // They change every second, and each animation would keep the graphics card awake
    at_once(col().key("tasks")).w_full().padding(8.0).instant_changes().child(tabs).child(list).child(hints)
}

/// For the pictures: one that did not want to close, and another that asks before it does
#[cfg(debug_assertions)]
pub fn pretend(s: &mut Panel, by: By) {
    s.kind = Kind::Programs(by);
    s.tasks.pretend(by, "");
    s.tasks.asked.push((r"c:\p\mpv.exe".into(), Instant::now()));
    let i = s.tasks.lines.iter().position(|l| l.program.name == "Firefox").unwrap_or(0);
    pick(s, i);
    s.tasks.press(i, &mut s.sure, false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::film::{at, roll};
    use crate::panel::{SIZE, tests::panel};
    use rune::Runtime;

    fn page(by: By) -> Page {
        let mut p = Page::default();
        p.pretend(by, "");
        p
    }

    fn names(p: &Page) -> Vec<&str> {
        p.lines.iter().map(|l| l.program.name.as_str()).collect()
    }

    /// Another look, where these changed
    fn look(p: &mut Page, change: impl FnOnce(&mut Vec<Program>)) {
        let mut all = p.watch.programs();
        change(&mut all);
        p.watch.publish(all);
        assert!(p.follow());
    }

    #[test]
    fn it_is_sorted_by_what_was_asked() {
        assert_eq!(names(&page(By::Cpu))[..3], ["Visual Studio Code", "mpv", "Firefox"]);
        assert_eq!(names(&page(By::Memory))[..2], ["Firefox", "Visual Studio Code"]);
        assert!(!page(By::Cpu).follow(), "nothing new");
    }

    #[test]
    fn nobody_changes_places_while_one_is_chosen() {
        let mut p = page(By::Cpu);
        let old: Vec<String> = names(&p).into_iter().map(String::from).collect();
        p.over = true;
        look(&mut p, |all| {
            all.iter_mut().find(|p| p.name == "OneDrive").unwrap().cpu = 0.9;
            all.retain(|p| p.name != "mpv");
            all.push(Program { key: "new".into(), name: "New".into(), cpu: 1.0, ..Default::default() });
        });
        assert_eq!(names(&p)[..old.len()], old);
        assert_eq!(names(&p).last(), Some(&"New"));
        assert!(p.lines[1].gone && p.about(&p.lines[1], false, "").0 == "fechou" && p.next(&p.lines[1]) == Next::Nothing);
        assert_eq!(p.lines.iter().find(|l| l.program.name == "OneDrive").unwrap().program.cpu, 0.9);
        p.over = false;
        look(&mut p, |_| {});
        assert_eq!(names(&p)[..3], ["New", "OneDrive", "Visual Studio Code"]);
        assert!(!names(&p).contains(&"mpv"));
    }

    #[test]
    fn forcing_comes_after_asking_and_asks_again() {
        let mut p = page(By::Cpu);
        let find = |p: &Page, name: &str| p.lines.iter().position(|l| l.program.name == name).unwrap();
        let mut sure = false;
        // One window: asked at once
        let code = find(&p, "Visual Studio Code");
        assert_eq!(p.next(&p.lines[code]), Next::Close);
        p.press(code, &mut sure, false);
        assert!(!sure && p.next(&p.lines[code]) == Next::Force);
        p.press(code, &mut sure, false);
        assert!(sure, "it asks first");
        p.press(code, &mut sure, false);
        assert!(!sure);
        // Many windows ask before closing, and that does not count as the answer to the next one
        let firefox = find(&p, "Firefox");
        p.press(firefox, &mut sure, false);
        assert!(sure && p.about(&p.lines[firefox], true, "de novo").0 == "de novo fecha as 3 janelas");
        p.press(firefox, &mut sure, false);
        assert!(!sure && p.next(&p.lines[firefox]) == Next::Force);
        // Nothing to ask nicely. From the spotlight everything asks again
        assert_eq!(p.next(&p.lines[find(&p, "Steam")]), Next::Force);
        p.press(find(&p, "Discord"), &mut sure, true);
        assert!(sure && !p.was_asked(&p.lines[find(&p, "Discord")].program.key));
    }

    #[test]
    fn what_windows_needs_has_nothing_to_press() {
        let mut p = page(By::Cpu);
        for i in 0..p.lines.len() {
            if matches!(p.lines[i].program.guard, Guard::Metal | Guard::Windows | Guard::Service) {
                let mut sure = false;
                p.press(i, &mut sure, true);
                assert!(!sure && p.next(&p.lines[i]) == Next::Nothing, "{}", p.lines[i].program.name);
            }
        }
        // The windows of the Explorer close, but the desktop stays
        let i = p.lines.iter().position(|l| l.program.guard == Guard::Windowed).unwrap();
        p.press(i, &mut false, false);
        assert_eq!(p.next(&p.lines[i]), Next::Nothing);
    }

    #[test]
    fn words_filter_it() {
        assert_eq!(wanted("/processos chrome "), Some("chrome"));
        assert_eq!((wanted("/processos "), wanted("/processos"), wanted("/proc x")), (Some(""), None, None));
        let mut p = Page::default();
        p.pretend(By::Cpu, "servicos WINDOWS");
        assert_eq!(names(&p), ["Processo de Host para Serviços do Windows"]);
        p.pretend(By::Cpu, "mpv.exe");
        assert_eq!(names(&p), ["mpv"]);
    }

    #[test]
    fn numbers_are_short() {
        assert_eq!([0, 812 << 20, 1023 << 20, 2140 << 20].map(bytes), ["0 MB", "812 MB", "1.0 GB", "2.1 GB"]);
        assert_eq!([0.0, 0.0004, 0.083, 1.0].map(percent), ["0%", "0%", "8.3%", "100.0%"]);
    }

    fn tasks() -> Runtime<Panel> {
        let mut rt = panel(Kind::Programs(By::Cpu));
        rt.update(|s, _| s.tasks.pretend(By::Cpu, ""));
        roll(&mut rt, "");
        rt
    }

    #[test]
    fn the_keys_choose_and_the_order_waits() {
        let mut rt = tasks();
        let key = |rt: &mut Runtime<Panel>, key| {
            rt.key(KeyEvent { key, mods: Default::default() });
            roll(rt, "");
        };
        // Nothing is closed by a key that comes before choosing
        key(&mut rt, Key::Delete);
        assert!(rt.state.tasks.touched && rt.state.tasks.asked.is_empty());
        key(&mut rt, Key::Up);
        assert_eq!(rt.state.picked, 13);
        assert!(at(&rt, "program-13").is_some() && at(&rt, "program-0").is_none(), "the list follows");
        key(&mut rt, Key::Down);
        key(&mut rt, Key::Delete);
        assert_eq!(rt.state.tasks.asked.len(), 1);
        key(&mut rt, Key::Right);
        assert!(rt.state.kind == Kind::Programs(By::Memory) && !rt.state.tasks.touched);
        assert_eq!(names(&rt.state.tasks)[0], "Firefox");
    }

    #[test]
    fn the_mouse_holds_the_list_and_ends_one() {
        let mut rt = tasks();
        let wait = |rt: &mut Runtime<Panel>| (0..30).for_each(|_| { rt.frame(1.0 / 60.0); });
        // Also with the biggest letters
        crate::settings::change(|s| s.text = crate::settings::TEXT.1);
        rt.update(|_, _| {});
        wait(&mut rt);
        let r = at(&rt, "tasks").unwrap();
        assert!(r[1] + r[3] <= SIZE.1 - 2.0, "{r:?}");
        let r = at(&rt, "end-0").unwrap();
        let (x, y) = (r[0] + 12.0, r[1] + 12.0);
        rt.pointer_move(x, y);
        wait(&mut rt);
        assert!(rt.state.tasks.over);
        rt.pointer_down(x, y);
        rt.frame(1.0 / 60.0);
        rt.pointer_up(x, y);
        wait(&mut rt);
        assert!(rt.state.tasks.was_asked(r"c:\p\visual studio code.exe") && !rt.state.sure);
        rt.pointer_move(x, 2.0);
        wait(&mut rt);
        assert!(!rt.state.tasks.over && !rt.state.tasks.touched);
        // Those have no button
        let i = rt.state.tasks.lines.iter().position(|l| l.program.guard == Guard::Windows).unwrap();
        assert!(!rt.elements().iter().any(|e| e.key.as_deref() == Some(&format!("end-{i}")) && e.role == "button"));
    }

    #[test]
    fn it_counts_in_both_languages() {
        let all = || {
            let p = page(By::Cpu);
            p.lines.iter().map(|l| p.about(l, false, "").0).collect::<Vec<_>>().join("|")
        };
        assert!(all().contains("1 processo") && all().contains(" processos"));
        crate::settings::change(|s| s.language = 2);
        assert!(all().contains("1 process|") && all().contains(" processes") && !all().contains("processo"), "{}", all());
    }
}
