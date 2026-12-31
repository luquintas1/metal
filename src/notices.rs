//! The notifications that came before: the list that Windows keeps, which it only shows with Win+A.
//! They are here for as long as they are there, and what leaves one leaves the other. It also has
//! the field and the buttons of a notification, for here and for the ones on the screen (`toasts.rs`).
use crate::answer::{Button, Ways};
use crate::bar::{self, Bar};
use crate::hub::Snap;
use crate::lang::tr;
use crate::look::*;
use crate::panel::{self, Kind, Panel, button};
use crate::toasts::{self, Feed, Sent, Toast};
use crate::{dock, sys};
use rune::{AppHandle, El, Icon, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, el, icon, row, text_input};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::SystemTime;

static BELL: Icon = Icon { name: "bell", view: 16.0, body: r#"<path d="M3.2 11.600h9.600c-1-1-1.300-2-1.300-4.400a3.500 3.500 0 0 0-7 0c0 2.400-.3 3.400-1.300 4.400zM6.700 13.800a1.500 1.500 0 0 0 2.600 0M8 2v1.500" stroke="currentColor" stroke-width="1.400" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"# };

/// The list. What does not fit scrolls
const HIGH: f32 = 580.0;

// ---- Answering ----

/// What is being typed in each one
#[derive(Default)]
pub struct Drafts {
    texts: HashMap<u32, TextEdit>,
    pub writing: Option<u32>,
}

impl Drafts {
    pub fn keep(&mut self, there: impl Fn(u32) -> bool) {
        self.texts.retain(|id, _| there(*id));
    }

    fn typed(&self, id: u32) -> &str {
        self.texts.get(&id).map_or("", |t| t.text.trim())
    }
}

/// A window with notifications that can be answered
pub trait Answers: Sized + 'static {
    fn feed(&self) -> &Arc<Feed>;
    fn drafts(&mut self) -> &mut Drafts;
    /// It needs the keyboard, and then not any more
    fn begin(&mut self) {}
    fn end(&mut self) {}
}

fn field_key(id: u32) -> String {
    format!("reply-{id}")
}

pub fn write<S: Answers>(s: &mut S, id: u32, tx: &mut Tx) {
    if s.drafts().writing == Some(id) {
        return;
    }
    stop(s, tx);
    let d = s.drafts();
    d.writing = Some(id);
    d.texts.entry(id).or_insert_with(|| TextEdit::new("")).focused = true;
    s.feed().hold_one(Some(id));
    s.begin();
    animate(tx);
    tx.focus(field_key(id), false);
}

/// What was typed stays there, for as long as the notification does
pub fn stop<S: Answers>(s: &mut S, tx: &mut Tx) {
    let d = s.drafts();
    let Some(id) = d.writing.take() else { return };
    if let Some(t) = d.texts.get_mut(&id) {
        t.focused = false;
    }
    s.feed().hold_one(None);
    tx.blur();
    animate(tx);
    s.end();
    tx.request_poll();
}

fn send<S: Answers>(s: &mut S, toast: &Toast, tx: &mut Tx) {
    let text = s.drafts().typed(toast.id).to_string();
    if let Some(f) = toast.ways.field.as_ref().filter(|_| !text.is_empty()) {
        s.feed().press(toast, &f.send, Some(text));
        stop(s, tx);
    }
}

fn press<S: Answers>(s: &mut S, toast: &Toast, b: &Button, tx: &mut Tx) {
    let text = Some(s.drafts().typed(toast.id).to_string()).filter(|t| !t.is_empty());
    s.feed().press(toast, b, text);
    stop(s, tx);
}

fn field<S: Answers>(toast: &Toast, w: &Ways, d: &Drafts, sent: Option<Sent>) -> Option<El> {
    let f = w.field.as_ref()?;
    let id = toast.id;
    let hint = if f.hint.is_empty() { tr("Responder", "Reply") } else { &f.hint };
    let around = at_once(row()).w_full().h(28.0).pl(10.0).pr(3.0).gap(6.0).center_y().radius(radius().min(14.0) * 0.6).fill(raised());
    if sent == Some(Sent::Going) {
        return Some(around.child(at_once(t(tr("Enviando...", "Sending..."), BODY, faint()))));
    }
    let typed = d.typed(id);
    let (whole, name) = (toast.clone(), if f.send.name.is_empty() { tr("Enviar", "Send").to_string() } else { f.send.name.clone() });
    let go = |ready: bool| {
        let out = at_once(el()).key(format!("send-{id}")).role("button").label(name).size(24.0, 22.0).radius(radius().min(14.0) * 0.45).center()
            .on_press(move |s: &mut S, tx: &mut Tx| send(s, &whole, tx)).child(at_once(t("↵", BODY, if ready { bg() } else { faint() })));
        if ready { out.fill(accent()) } else { out }
    };
    if let Some(edit) = d.texts.get(&id).filter(|_| d.writing == Some(id)) {
        let whole = toast.clone();
        let input = at_once(text_input(edit, sized(BODY))).key(field_key(id)).label(hint).single_line().grow(1.0).color(ink()).caret_color(accent()).placeholder(hint, faint())
            .on_edit_opt(move |s: &mut S| s.drafts().texts.get_mut(&id))
            .on_input_key(|s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let out = ev.key == Key::Escape;
                if out { stop(s, tx) }
                out
            })
            .on_submit(move |s: &mut S, tx: &mut Tx| send(s, &whole, tx));
        return Some(around.border(1.0, accent()).child(input).child(go(!typed.is_empty())));
    }
    // Not a field yet: a window that is not in use would not hear what is typed
    let (says, color) = if sent == Some(Sent::Failed) { (tr("Não foi. Tentar de novo", "It didn't go. Try again"), accent()) } else if typed.is_empty() { (hint, faint()) } else { (typed, ink()) };
    Some(around.key(format!("answer-{id}")).role("button").label(hint).hover_fill(hover()).on_press(move |s: &mut S, tx: &mut Tx| write(s, id, tx))
        .child(at_once(t(says, BODY, color)).min_w(0.0).grow(1.0).truncate()))
}

/// The lines under a notification: where it is answered, and its buttons
pub fn ways<S: Answers>(toast: &Toast, d: &Drafts, sent: Option<Sent>, _: std::marker::PhantomData<S>) -> Vec<El> {
    let w = &toast.ways;
    let one = |(i, b): (usize, &Button)| {
        let (whole, b) = (toast.clone(), b.clone());
        row().key(format!("do-{}-{i}", toast.id)).role("button").label(b.name.clone()).w(0.0).grow(1.0).min_w(0.0).h(28.0).px(8.0).center().radius(radius().min(14.0) * 0.6).fill(raised()).hover_fill(hover())
            .child(t(b.name.clone(), SMALL, ink()).truncate())
            .on_press(move |s: &mut S, tx: &mut Tx| press(s, &whole, &b, tx))
    };
    let buttons = (!w.buttons.is_empty()).then(|| {
        let alone = w.field.is_none();
        match sent.filter(|_| alone) {
            Some(Sent::Going) => row().w_full().h(28.0).center_y().child(t(tr("Enviando...", "Sending..."), SMALL, faint())),
            _ => row().w_full().gap(6.0).children(w.buttons.iter().enumerate().map(one).collect::<Vec<_>>()),
        }
    });
    field::<S>(toast, w, d, sent).into_iter().chain(buttons).collect()
}

// ---- The list ----

#[derive(Default)]
pub struct Page {
    pub feed: Arc<Feed>,
    drafts: Drafts,
}

impl Page {
    pub fn new(feed: Arc<Feed>) -> Self {
        Page { feed, drafts: Drafts::default() }
    }
}

impl Answers for Panel {
    fn feed(&self) -> &Arc<Feed> {
        &self.notices.feed
    }
    fn drafts(&mut self) -> &mut Drafts {
        &mut self.notices.drafts
    }
}

static OPEN: OnceLock<AppHandle<Panel>> = OnceLock::new();

pub fn install(me: AppHandle<Panel>) {
    let _ = OPEN.set(me);
}

/// From the keyboard (`notices` in `keys.txt`)
pub fn summon() {
    if let Some(me) = OPEN.get() {
        me.update(|s, tx| panel::toggle(s, tx, Kind::Notices));
    }
}

pub fn open(s: &mut Panel) {
    let feed = s.notices.feed.clone();
    let there: Vec<u32> = feed.past().iter().map(|t| t.id).collect();
    s.notices.drafts.keep(|id| there.contains(&id));
    feed.seen();
}

/// The program of the newest one first, and all of each program together
fn groups(all: Vec<Toast>) -> Vec<Vec<Toast>> {
    let mut out: Vec<Vec<Toast>> = vec![];
    for t in all {
        match out.iter_mut().find(|g| g[0].app == t.app) {
            Some(g) => g.push(t),
            None => out.push(vec![t]),
        }
    }
    out
}

/// In the order they are seen
fn shown(s: &Panel) -> Vec<Toast> {
    groups(s.notices.feed.past()).into_iter().flatten().collect()
}

/// For how long it has been there
fn ago(at: Option<SystemTime>, now: SystemTime) -> String {
    let Some(at) = at else { return String::new() };
    match now.duration_since(at).map_or(0, |d| d.as_secs() / 60) {
        0 => tr("agora", "now").into(),
        m @ 1..60 => format!("{m} min"),
        m @ 60..1440 => format!("{} h", m / 60),
        m => format!("{} d", m / 1440),
    }
}

fn go(s: &mut Panel, toast: &Toast, tx: &mut Tx) {
    tx.close_window();
    toasts::go(&s.hub, &s.notices.feed, toast);
}

fn remove(s: &mut Panel, ids: &[u32], tx: &mut Tx) {
    s.sure = false;
    if s.notices.drafts.writing.is_some_and(|w| ids.contains(&w)) {
        stop(s, tx);
    }
    ids.iter().for_each(|id| s.notices.feed.done(*id));
    s.picked = s.picked.min(shown(s).len().saturating_sub(1));
    animate(tx);
}

/// There is no way to have them back, so it asks
fn clear(s: &mut Panel, tx: &mut Tx) {
    animate(tx);
    if !std::mem::replace(&mut s.sure, true) {
        return;
    }
    let all: Vec<u32> = shown(s).iter().map(|t| t.id).collect();
    remove(s, &all, tx);
}

pub fn on_key(s: &mut Panel, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let all = shown(s);
    let n = all.len();
    let Some(toast) = all.get(s.picked.min(n.saturating_sub(1))) else { return false };
    match ev.key {
        Key::Down | Key::Tab | Key::Up => {
            stop(s, tx);
            (s.picked, s.sure) = ((s.picked + if ev.key == Key::Up { n - 1 } else { 1 }) % n, false);
            tx.scroll_into_view(format!("notice-{}", all[s.picked].id));
        }
        Key::Enter => go(s, toast, tx),
        Key::Right if toast.ways.field.is_some() => write(s, toast.id, tx),
        Key::Delete if ev.mods.ctrl && ev.mods.shift => clear(s, tx),
        Key::Delete => remove(s, &[toast.id], tx),
        _ => return false,
    }
    true
}

fn cross(key: String, label: String, ids: Vec<u32>) -> El {
    el().key(key).role("button").label(label).size(22.0, 22.0).radius(radius() * 0.4).center().hover_fill(raised())
        .on_press(move |s: &mut Panel, tx: &mut Tx| remove(s, &ids, tx)).child(icon(&CLOSE, 9.0).color(faint()))
}

fn one(s: &Panel, i: usize, toast: &Toast, now: SystemTime) -> El {
    let (id, whole, on) = (toast.id, toast.clone(), i == s.picked);
    let head = row().w_full().h(22.0).gap(8.0).center_y().child(t(toast.title.clone(), STRONG, ink()).w(0.0).min_w(0.0).grow(1.0).truncate())
        .child(t(ago(toast.at, now), SMALL, faint())).child(cross(format!("gone-{id}"), tr!("Dispensar: {}", "Dismiss: {}", toast.title), vec![id]));
    let mut out = at_once(col().key(format!("notice-{id}"))).role("button").label(format!("{}: {}", toast.name, toast.title)).w_full().pl(12.0).pr(6.0).pt(4.0).pb(8.0).gap(4.0).radius(radius() * 0.6)
        .on_press(move |s: &mut Panel, tx: &mut Tx| go(s, &whole, tx)).child(head);
    if !toast.body.is_empty() {
        out = out.child(row().w_full().pr(8.0).child(t(toast.body.clone(), BODY, muted()).w_full().max_lines(4)));
    }
    let ways = ways(toast, &s.notices.drafts, s.notices.feed.sent(id), std::marker::PhantomData::<Panel>);
    let out = out.children(ways.into_iter().map(|line| row().w_full().pt(4.0).pr(6.0).child(line)).collect::<Vec<_>>());
    if on { out.fill(hover()) } else { out.hover_fill(hover()) }
}

pub fn view(s: &Panel) -> El {
    let all = groups(s.notices.feed.past());
    let none = all.is_empty();
    let mut head = row().w_full().h(30.0).pl(12.0).pr(4.0).center_y().child(t(tr("Notificações", "Notifications"), STRONG, ink()).grow(1.0));
    if !none {
        let name = if s.sure { tr("Limpar mesmo?", "Really clear?") } else { tr("Limpar tudo", "Clear all") };
        head = head.child(button("notices-clear", name, s.sure, clear));
    }
    let mut out = at_once(col().key("notices")).w_full().padding(8.0).gap(6.0).child(head);
    if none {
        let allowed = s.notices.feed.allowed.load(Ordering::Relaxed);
        let says = if allowed { tr("Nada por aqui", "Nothing here") } else { tr("O Windows não deixa o metal ler as notificações", "Windows doesn't let metal read the notifications") };
        out = out.child(at_once(row()).w_full().px(12.0).py(14.0).child(at_once(t(says, BODY, faint())).w_full().max_lines(2)));
        if !allowed {
            out = out.child(row().px(12.0).pb(8.0).child(button("notices-allow", tr("Permitir ↗", "Allow ↗"), true, |_, tx| {
                sys::open("ms-settings:privacy-notifications", "");
                tx.close_window();
            })));
        }
        return out;
    }
    let (mut i, now) = (0, SystemTime::now());
    let mut list = at_once(col().key("notices-list")).w_full().max_h(HIGH).gap(2.0).scroll(ScrollSpec::default()).scroll_edge_fade(24.0);
    for g in all {
        let ids = g.iter().map(|t| t.id).collect();
        list = list.child(at_once(row().key(format!("app-{}", g[0].app))).w_full().h(28.0).pl(12.0).pr(6.0).gap(8.0).center_y()
            .child(dock::picture(&s.hub, &toasts::picture_key(&g[0].app), &g[0].name, 16.0))
            .child(t(g[0].name.clone(), SMALL, faint()).w(0.0).min_w(0.0).grow(1.0).truncate())
            .children((g.len() > 1).then(|| cross(format!("app-gone-{}", g[0].app), tr!("Dispensar todas: {}", "Dismiss all: {}", g[0].name), ids))));
        for toast in &g {
            list = list.child(one(s, i, toast, now));
            i += 1;
        }
    }
    let hint = |key: &'static str, what: &'static str| row().gap(6.0).child(t(key, SMALL, muted())).child(t(what, SMALL, faint()));
    out.child(list).child(rule()).child(row().w_full().h(20.0).px(12.0).gap(16.0).center_y()
        .child(hint("enter", tr("abrir", "open"))).child(hint("→", tr("responder", "reply"))).child(hint("del", tr("dispensar", "dismiss"))))
}

/// The bell of the bar. It only changes color: a number would push what is beside it
pub fn sign(x: &Snap) -> El {
    let new = x.notices > 0;
    el().key("notices").role("button").label(tr!("Notificações: {} novas", "Notifications: {} new", x.notices)).size(22.0, 20.0).radius(radius() * 0.4).center().hover_fill(raised())
        .on_press(|s: &mut Bar| bar::open(s, Kind::Notices)).child(icon(&BELL, 14.0).color(if new { accent() } else { faint() }))
}

/// For the pictures, and the tests
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut Panel) {
    use std::time::Duration;
    let toast = |id, name: &str, title: &str, body: &str, minutes: u64| Toast {
        id, app: format!("App.{name}"), name: name.into(), title: title.into(), body: body.into(), at: Some(SystemTime::now() - Duration::from_secs(minutes * 60)), ..Default::default()
    };
    let calendar = Toast { ways: Arc::new(Ways { buttons: vec![Button { name: tr("Entrar", "Join").into(), ..Default::default() }, Button { name: tr("Ver", "See").into(), ..Default::default() }], ..Default::default() }), ..toast(3, "Outlook", tr("Reunião da equipe", "Team meeting"), tr("Começa em 15 minutos", "Starts in 15 minutes"), 12) };
    s.kind = Kind::Notices;
    s.notices.feed.allowed.store(true, Ordering::Relaxed);
    s.notices.feed.list(vec![
        toast(1, "Teams", "Maria", tr("Você consegue revisar a proposta hoje? Preciso mandar para o cliente até as seis.", "Can you review the proposal today? I have to send it to the client by six."), 0).answered(),
        calendar,
        toast(2, "Teams", "João", tr("Fechou!", "Done!"), 47).answered(),
        toast(4, "Discord", "Ana (#geral)", tr("bora jogar?", "up for a game?"), 60 * 5),
    ]);
}

/// In the middle of an answer
#[cfg(debug_assertions)]
pub fn pretend_writing(s: &mut Panel) {
    let mut edit = TextEdit::new(tr("Consigo sim, já olho", "Sure, looking now"));
    edit.focused = true;
    s.notices.drafts.texts.insert(1, edit);
    s.notices.drafts.writing = Some(1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::film::{at, roll};
    use crate::panel::tests::panel;
    use crate::panel::SIZE;
    use rune::Runtime;
    use std::time::Duration;

    fn click(rt: &mut Runtime<Panel>, key: &str) {
        let r = at(rt, key).unwrap_or_else(|| panic!("no {key}"));
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        roll(rt, "");
    }

    fn list() -> Runtime<Panel> {
        let mut rt = panel(Kind::Notices);
        rt.update(|s, _| pretend(s));
        roll(&mut rt, "");
        rt
    }

    #[test]
    fn each_program_has_its_own_together() {
        let rt = list();
        assert_eq!(shown(&rt.state).iter().map(|t| t.id).collect::<Vec<_>>(), [1, 2, 3, 4]);
        let y = |id: u32| at(&rt, &format!("notice-{id}")).unwrap()[1];
        assert!(y(1) < y(2) && y(2) < y(3) && y(3) < y(4));
        let r = at(&rt, "notices").unwrap();
        assert!(r[1] + r[3] < SIZE.1, "{r:?}");
    }

    #[test]
    fn many_of_them_scroll() {
        let mut rt = list();
        rt.update(|s, _| {
            let some = s.notices.feed.past()[0].clone();
            s.notices.feed.list((1..60).map(|id| Toast { id, ..some.clone() }).collect());
        });
        roll(&mut rt, "");
        let r = at(&rt, "notices").unwrap();
        assert!(r[1] + r[3] <= SIZE.1 - 4.0, "{r:?}");
    }

    #[test]
    fn they_go_one_by_one_or_all_and_that_asks() {
        let mut rt = list();
        click(&mut rt, "gone-4");
        assert_eq!(shown(&rt.state).len(), 3);
        click(&mut rt, "app-gone-App.Teams");
        assert_eq!(shown(&rt.state).iter().map(|t| t.id).collect::<Vec<_>>(), [3]);
        click(&mut rt, "notices-clear");
        assert_eq!(shown(&rt.state).len(), 1);
        click(&mut rt, "notices-clear");
        assert!(shown(&rt.state).is_empty() && at(&rt, "notices-clear").is_none());
    }

    #[test]
    fn what_is_being_answered_stays() {
        let mut rt = list();
        click(&mut rt, "answer-2");
        assert_eq!(rt.state.notices.drafts.writing, Some(2));
        assert!(at(&rt, "reply-2").is_some());
        // Windows does not have it any more: the chat has said something else
        rt.update(|s, _| {
            let past = s.notices.feed.past().into_iter().filter(|t| t.id != 2).collect();
            s.notices.feed.list(past);
        });
        roll(&mut rt, "");
        assert!(at(&rt, "reply-2").is_some());
        rt.update(|s, tx| stop(s, tx));
        roll(&mut rt, "");
        assert!(at(&rt, "reply-2").is_none());
    }

    #[test]
    fn the_time_is_short() {
        let now = SystemTime::now();
        let says = |minutes: u64| ago(Some(now - Duration::from_secs(minutes * 60 + 1)), now);
        assert_eq!([says(0), says(59), says(61), says(1441)], ["agora", "59 min", "1 h", "1 d"]);
        assert_eq!(ago(Some(now + Duration::from_secs(5)), now), "agora");
    }
}
