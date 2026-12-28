//! What a program in the dock opens with the right button: its windows, wherever they are, and
//! what can be done with it.
use crate::lang::tr;
use crate::frost::{self, Place};
use crate::hub::{DockApp, Hub, Snap};
use crate::look::*;
use crate::metal::{Flow, metal, rippled};
use crate::place::{PAD, Screen};
use crate::settings::{self, BOTTOM};
use crate::{dock, pins, sys};
use rune::{Align, AppHandle, Cx, DisplayTarget, El, Key, KeyEvent, OverlayPlacement, ScreenEdge, Tx, Waker, col, el, row};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const SIZE: (f32, f32) = (320.0, 470.0);
/// Windows that fit in it
const MOST: usize = 8;
const ROW: f32 = 34.0;
const HEAD: f32 = 30.0;
const RULE: f32 = 9.0;
/// Between it and the dock, and the edges of the screen
const EDGE: f32 = 8.0;
/// Around the rows, and the metal around that
const INSIDE: f32 = 6.0;
const RIM: f32 = 2.0;

pub struct Menu {
    pub hub: Arc<Hub>,
    pub flow: Flow,
    pub me: Option<AppHandle<Menu>>,
    /// The program, as the dock calls it
    pub key: String,
    /// The middle of its icon, along the dock
    pub middle: f32,
    pub screen: Option<Screen>,
    pub place: Place,
    pub picked: usize,
    pub sure: bool,
    pub closed: Instant,
    pub seen: u64,
    pub entrance: Option<Entrance>,
}

#[derive(Clone, Debug, PartialEq)]
enum What {
    Window(isize),
    New,
    Pin,
    Close,
}

struct Line {
    what: What,
    text: String,
    /// The workspace of a window
    mark: String,
}

pub fn new(hub: Arc<Hub>, flow: Flow, me: Option<AppHandle<Menu>>) -> Menu {
    Menu {
        hub, flow, me, key: String::new(), middle: 0.0, screen: None, place: Place::At(0, 0), picked: 0, sure: false,
        closed: Instant::now() - Duration::from_secs(1), seen: 0, entrance: None,
    }
}

pub fn setup(s: &mut Menu, waker: Waker) {
    s.hub.listen(waker);
}

pub fn poll(s: &mut Menu, _: f64, tx: &mut Tx) -> bool {
    let version = s.hub.version();
    if std::mem::replace(&mut s.seen, version) == version || !s.me.as_ref().is_some_and(|m| m.is_visible()) {
        return false;
    }
    let snap = s.hub.snap();
    let Some(app) = app(s, &snap) else {
        tx.close_window(); // It was closed, and nothing is left of it in the dock
        return false;
    };
    let n = lines(&snap, app).len();
    s.picked = s.picked.min(n - 1);
    true
}

fn app<'a>(s: &Menu, snap: &'a Snap) -> Option<&'a DockApp> {
    snap.dock.iter().find(|a| a.key == s.key)
}

fn lines(snap: &Snap, app: &DockApp) -> Vec<Line> {
    let line = |what, text: &str| Line { what, text: text.into(), mark: String::new() };
    let mut out: Vec<Line> = snap
        .by_use(&app.windows)
        .into_iter()
        .take(MOST)
        .map(|h| {
            let title = snap.windows.iter().find(|w| w.handle == h).map_or("", |w| &w.title);
            let mark = snap.wm.iter().flat_map(|wm| &wm.windows).find(|w| w.0 == h).map_or(String::new(), |w| w.2.clone());
            Line { what: What::Window(h), text: if title.is_empty() { app.name.clone() } else { title.into() }, mark }
        })
        .collect();
    out.push(line(What::New, if app.windows.is_empty() { tr("Abrir", "Open") } else { tr("Nova janela", "New window") }));
    out.push(line(What::Pin, if app.pinned { tr("Tirar do dock", "Remove from dock") } else { tr("Fixar no dock", "Keep in dock") }));
    match app.windows.len() {
        0 => {}
        1 => out.push(line(What::Close, tr("Fechar a janela", "Close window"))),
        n => out.push(line(What::Close, &tr!("Fechar as {n} janelas", "Close all {n} windows"))),
    }
    out
}

/// How tall what is seen of it is
fn tall(app: &DockApp) -> f32 {
    let windows = app.windows.len().min(MOST) as f32;
    let more = if app.windows.len() > MOST { ROW } else { 0.0 };
    let actions = if app.windows.is_empty() { 2.0 } else { 3.0 };
    let rule = if app.windows.is_empty() { 0.0 } else { RULE };
    2.0 * (RIM + INSIDE) + HEAD + windows * ROW + more + rule + actions * ROW
}

/// Where its window goes, from the corner of a monitor of this size, and where it starts in it
fn spot((w, h): (f32, f32), middle: f32, tall: f32) -> ((f32, f32), f32) {
    let d = settings::now().dock;
    let deep = 2.0 * PAD + d.size as f32 + EDGE;
    if d.side == BOTTOM {
        let x = (middle - SIZE.0 / 2.0).min(w - SIZE.0 - EDGE).max(EDGE);
        return ((x, h - deep - SIZE.1), SIZE.1 - tall);
    }
    // Beside the icon, all of it on the screen
    let top = (BAR + middle - tall / 2.0).min(h - EDGE - tall).max(BAR + EDGE);
    let y = top.min(h - SIZE.1).max(0.0);
    ((w - deep - SIZE.0, y), top - y)
}

/// `middle`: of the icon, along the dock
pub fn toggle(s: &mut Menu, tx: &mut Tx, key: String, middle: f32, screen: Screen) {
    let Some(me) = s.me.clone() else { return };
    // A click on the dock takes the focus, which has just closed it
    let open = me.is_visible() || s.closed.elapsed() < Duration::from_millis(200);
    if open && s.key == key && s.screen == Some(screen) {
        return tx.close_window();
    }
    let snap = s.hub.snap();
    (s.key, s.middle, s.screen, s.picked, s.sure) = (key, middle, Some(screen), 0, false);
    let Some(app) = app(s, &snap) else { return };
    let size = (screen.size.0 as f32 / screen.scale as f32, screen.size.1 as f32 / screen.scale as f32);
    let ((x, y), _) = spot(size, middle, tall(app));
    s.place = Place::At(x.round() as i32, y.round() as i32);
    frost::shoot(s.place);
    s.flow.stir();
    s.entrance = Some(Entrance::new());
    // Rune measures from the whole screen, bar and dock included
    let place = if settings::now().dock.side == BOTTOM {
        OverlayPlacement::Edge { edge: ScreenEdge::Bottom, margin: size.1 - y - SIZE.1, align: Align::Start, inset: x }
    } else {
        OverlayPlacement::Edge { edge: ScreenEdge::Right, margin: size.0 - x - SIZE.0, align: Align::Start, inset: y }
    };
    me.place(DisplayTarget::UnderPointer, place);
    me.open();
}

pub fn on_focus(s: &mut Menu, focused: bool, tx: &mut Tx) {
    if !focused {
        s.closed = Instant::now();
        tx.close_window();
    }
}

/// Whether it can be done now: closing many asks again
fn confirm(s: &mut Menu, i: usize, asks: bool) -> bool {
    let sure = s.sure && s.picked == i;
    (s.picked, s.sure) = (i, asks && !sure);
    !asks || sure
}

fn act(s: &mut Menu, i: usize, tx: &mut Tx) {
    let snap = s.hub.snap();
    let Some(app) = app(s, &snap) else { return };
    let all = lines(&snap, app);
    let Some(line) = all.get(i) else { return };
    let many = line.what == What::Close && app.windows.len() > 1;
    if !confirm(s, i, many) {
        return;
    }
    tx.close_window();
    match line.what {
        What::Window(h) => dock::go(&snap, h),
        What::New => sys::open(&app.launch, ""),
        What::Pin => pins::toggle(app),
        What::Close => app.windows.iter().for_each(|h| sys::close(*h)),
    }
}

pub fn on_key(s: &mut Menu, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let snap = s.hub.snap();
    let Some(app) = app(s, &snap) else { return false };
    let all = lines(&snap, app);
    let n = all.len();
    match ev.key {
        Key::Escape => tx.close_window(),
        Key::Down | Key::Tab => (s.picked, s.sure) = ((s.picked + 1) % n, false),
        Key::Up => (s.picked, s.sure) = ((s.picked + n - 1) % n, false),
        Key::Enter => act(s, s.picked, tx),
        Key::Delete => match all.get(s.picked).map(|l| &l.what) {
            Some(What::Window(h)) => sys::close(*h),
            _ => return false,
        },
        _ => return false,
    }
    true
}

fn line_of(s: &Menu, i: usize, l: &Line, focused: isize) -> El {
    let on = i == s.picked;
    let color = if on { ink() } else { muted() };
    let mut out = at_once(row().key(format!("line-{i}"))).role("button").label(l.text.clone()).w_full().h(ROW).pl(10.0).pr(5.0).gap(8.0).center_y().radius(radius() * 0.5)
        .on_press(move |s: &mut Menu, tx: &mut Tx| act(s, i, tx));
    if let What::Window(h) = l.what {
        if !l.mark.is_empty() {
            out = out.child(el().size(18.0, 18.0).radius(5.0).center().border(1.0, line()).child(t(l.mark.clone(), SMALL, if h == focused { accent() } else { faint() })));
        }
        out = out.child(t(l.text.clone(), BODY, color).min_w(0.0).grow(1.0).truncate())
            .child(el().key(format!("close-{i}")).role("button").label(tr!("Fechar: {}", "Close: {}", l.text)).size(24.0, 24.0).radius(radius() * 0.4).center().hover_fill(raised())
                .on_press(move |_: &mut Menu| sys::close(h))
                .child(t("×", STRONG, faint())));
    } else {
        out = out.child(t(l.text.clone(), BODY, color).grow(1.0));
        if on && s.sure {
            out = out.child(t(tr("de novo confirma", "again to confirm"), SMALL, accent()).mr(5.0));
        }
    }
    if on { out.fill(raised()).child(metal(0.0).absolute(0.0, 9.0).size(3.0, 16.0).radius(1.5)) } else { out.hover_fill(hover()) }
}

pub fn view(s: &Menu, cx: &mut Cx<Menu>) -> El {
    let snap = s.hub.snap();
    let empty = || col().w_full().h_full().on_press(|_: &mut Menu, tx: &mut Tx| tx.close_window());
    let Some(app) = app(s, &snap) else { return empty() };
    let all = lines(&snap, app);
    let mut list = at_once(col().key("menu")).w_full().padding(INSIDE)
        .child(at_once(row().key("head")).w_full().h(HEAD).px(10.0).center_y().child(t(app.name.clone(), SMALL, faint()).min_w(0.0).truncate()));
    let windows = app.windows.len().min(MOST);
    for (i, l) in all.iter().enumerate() {
        if i == windows && windows > 0 {
            if app.windows.len() > MOST {
                list = list.child(at_once(row().key("more")).w_full().h(ROW).px(10.0).center_y().child(t(tr!("e mais {}", "and {} more", app.windows.len() - MOST), SMALL, faint())));
            }
            list = list.child(at_once(col().key("rule")).w_full().h(RULE).justify_center().child(rule()));
        }
        list = list.child(line_of(s, i, l, snap.focused));
    }
    let (size, scale) = s.screen.map_or(((1920.0, 1080.0), 1.0), |x| ((x.size.0 as f32, x.size.1 as f32), x.scale as f32));
    let height = tall(app);
    let (_, top) = spot((size.0 / scale, size.1 / scale), s.middle, height);
    let glass = frost::sheet(s.place, SIZE).map(|g| el().absolute(0.0, -top - RIM).size(SIZE.0, SIZE.1).child(g));
    let panel = col().key("panel").w_full().fill(bg()).clip_rounded(radius()).on_press(|_: &mut Menu| {}).children(glass).child(list);
    let mut body = el().key("body").absolute(0.0, top).size(SIZE.0, height).padding(RIM);
    if let Some(e) = s.entrance.as_ref().filter(|_| !cx.is_reduced_motion()) {
        body = body.live_opacity(&e.fade).live_offset(&e.slide);
    }
    // The rest of the window is empty, but it is still this one
    empty().child(body.child(panel).child(rippled(2.0, 420.0).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(radius() + 2.0)))
}

#[cfg(debug_assertions)]
pub fn pretend(s: &mut Menu) {
    let mut snap = crate::demo();
    let window = |handle, title: &str| crate::hub::Window { handle, title: title.into(), app_id: String::new(), exe: String::new() };
    snap.windows = vec![window(1, "Rune: a UI framework for Rust that draws with the graphics card - Comet"), window(2, "YouTube - Comet"), window(3, "nvim")];
    snap.wm.as_mut().unwrap().windows = vec![(1, "a".into(), "2".into()), (2, "b".into(), "4".into())];
    (snap.focused, snap.recent) = (2, vec![2, 3, 1]);
    s.hub.publish(snap);
    s.key = "Comet".into();
    s.middle = 960.0;
    s.sure = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::film::{at, roll};
    use rune::{App, AppSpec, Env, Runtime};

    fn menu() -> Runtime<Menu> {
        let mut state = new(Default::default(), Flow::default(), None);
        pretend(&mut state);
        let mut rt = App::new(AppSpec::<Menu>::without_init("menu", SIZE, view)).with_state(state).headless_runtime(SIZE, Env::default());
        roll(&mut rt, "");
        rt
    }

    #[test]
    fn it_lists_the_windows_and_what_to_do() {
        let rt = menu();
        let snap = rt.state.hub.snap();
        let of = |key: &str| lines(&snap, snap.dock.iter().find(|a| a.key == key).unwrap()).into_iter().map(|l| (l.what, l.mark)).collect::<Vec<_>>();
        // The one that was used last goes first
        assert_eq!(of("Comet"), [
            (What::Window(2), "4".into()), (What::Window(1), "2".into()), (What::New, String::new()), (What::Pin, String::new()), (What::Close, String::new()),
        ]);
        assert_eq!(of("Explorer").len(), 2, "nothing to close");
        // It is as tall as it says, and ends at the bottom of its window
        let (body, panel) = (at(&rt, "body").unwrap(), at(&rt, "panel").unwrap());
        assert_eq!((body[1] + body[3], panel[3]), (SIZE.1, body[3] - 2.0 * RIM));
    }

    #[test]
    fn closing_many_asks_again() {
        let mut rt = menu();
        let mut key = |key| on_key(&mut rt.state, &KeyEvent { key, mods: Default::default() }, &mut Tx::default());
        key(Key::Up);
        key(Key::Enter);
        assert_eq!((rt.state.picked, rt.state.sure), (4, true));
        on_key(&mut rt.state, &KeyEvent { key: Key::Up, mods: Default::default() }, &mut Tx::default());
        assert!(!rt.state.sure);
    }

    #[test]
    fn it_stays_on_the_screen() {
        for side in [0, 1] {
            settings::change(|s| s.dock.side = side);
            for middle in [0.0, 20.0, 500.0, 900.0, 1040.0, 1900.0] {
                for tall in [120.0, 300.0, SIZE.1] {
                    let ((x, y), top) = spot((1920.0, 1080.0), middle, tall);
                    assert!(x >= 0.0 && x + SIZE.0 <= 1920.0 && y >= 0.0 && y + SIZE.1 <= 1080.0, "{x} {y}");
                    assert!(top >= 0.0 && top + tall <= SIZE.1 && y + top >= BAR, "{y} {top} {tall}");
                }
            }
        }
        // Beside its icon
        let ((_, y), top) = spot((1920.0, 1080.0), 500.0, 200.0);
        assert_eq!(y + top + 100.0, BAR + 500.0);
    }
}
