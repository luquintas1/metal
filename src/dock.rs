//! The programs, on a strip that takes all of the right or of the bottom of each monitor. It has the
//! color of the bar and goes into it, with a round corner between them. The icons grow under the
//! mouse, like in the macOS dock.
//! Its window is bigger than the strip, so that they have where to grow. Windows only gives it the
//! part that `reach` tells: clicks beside the strip go to what is behind.
use crate::lang::tr;
use crate::hub::{DockApp, Hub, Snap};
use crate::look::*;
use crate::metal::{Flow, bright, rippled};
use crate::place::{PAD, Screen};
use crate::settings::{self, BOTTOM};
use crate::menu::{self, Menu};
use crate::{corners, frost, melt, sys, themes, wm};
use rune::{Anim, AnimExt, AppHandle, Cx, El, PointerEvent, PointerPress, Spring, SurfaceFit, Tx, Waker, WindowHandle, col, el, row};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, RGN_OR, SetWindowRgn};

pub struct Dock {
    pub hub: Arc<Hub>,
    pub flow: Flow,
    pub screen: Screen,
    /// Its window, once there is one
    pub me: Arc<OnceLock<WindowHandle>>,
    /// What the right button opens
    pub menu: Option<AppHandle<Menu>>,
    pub snap: Arc<Snap>,
    pub seen: u64,
    pub icons: u64,
    /// Where the mouse is along the shelf, while it is over it
    pub mouse: Option<f32>,
    /// One that hides is out
    pub near: bool,
    /// When what was moving has stopped, and the window can be as small as the strip again
    pub settle: Option<f64>,
    pub jump: Option<Jump>,
    /// What Windows was last told
    pub told: Option<(RECT, Vec<RECT>)>,
}

/// The icon of a program that is opening
#[derive(Clone)]
pub struct Jump {
    key: String,
    step: u8, // Up in the odd ones
    due: f64,
}

const JUMPS: u8 = 8;
const JUMP: f64 = 0.24;
/// Between the icons
const GAP: f32 = 8.0;
/// How wide the metal between it and the windows is
const RIM: f32 = 2.0;
/// How long the strip takes to go back to its place
const REST: f64 = 0.35;
/// The corners of an icon, as a part of its size
const TILE: f32 = 0.24;
const TRASH: &str = "trash";

impl Dock {
    pub fn new(hub: Arc<Hub>, flow: Flow, screen: Screen, menu: Option<AppHandle<Menu>>) -> Self {
        let snap = hub.snap();
        Dock { hub, flow, screen, me: Arc::default(), menu, snap, seen: 0, icons: 0, mouse: None, near: false, settle: None, jump: None, told: None }
    }

    /// Whether it is out of the screen. Windows' own taskbar takes the same place at the bottom
    fn away(&self) -> bool {
        let d = settings::now().dock;
        (d.hide && !self.near) || (d.side == BOTTOM && self.snap.taskbar)
    }
}

pub fn setup(s: &mut Dock, waker: Waker) {
    s.hub.listen(waker);
}

pub fn poll(s: &mut Dock, clock: f64, tx: &mut Tx) -> bool {
    let mut draw = false;
    if s.settle.is_some_and(|due| clock >= due) {
        s.settle = None;
    }
    if let Some(j) = s.jump.as_mut().filter(|j| clock >= j.due) {
        (j.step, j.due) = (j.step + 1, clock + JUMP);
        let (up, last) = (j.step % 2 == 1, j.step >= JUMPS);
        let opened = s.snap.dock.iter().any(|a| a.key == j.key && !a.windows.is_empty());
        if last || (!up && opened) {
            s.jump = None;
            s.settle = Some(clock + REST);
        }
        animate(tx);
        draw = true;
    }
    let version = s.hub.version();
    if version != s.seen {
        s.seen = version;
        let (old, away) = (s.snap.clone(), s.away());
        s.snap = s.hub.snap();
        // The picture changes every second, with the numbers of the bar
        let icons = std::mem::replace(&mut s.icons, s.hub.icons_ready());
        let moved = old.focused != s.snap.focused || old.dock != s.snap.dock || old.settings.dock != s.snap.settings.dock || away != s.away();
        if moved {
            s.settle = Some(clock + REST);
            s.flow.stir();
            animate(tx);
        }
        melt::spots(s.screen.at, spots(s));
        draw |= moved || icons != s.icons || old.settings != s.snap.settings || old.trash != s.snap.trash;
    }
    for due in [s.settle, s.jump.as_ref().map(|j| j.due)].into_iter().flatten() {
        tx.wake_at(due);
    }
    tell(s);
    draw
}

/// Goes to a window, also when it is in another workspace
pub fn go(snap: &Snap, handle: isize) {
    let id = snap.wm.as_ref().and_then(|wm| wm.windows.iter().find(|w| w.0 == handle)).map(|w| w.1.clone());
    let reach = move || match &id {
        Some(id) => wm::command(format!("focus --container-id {id}")),
        None => sys::focus(handle),
    };
    if !melt::back(handle, reach.clone()) {
        reach();
    }
}

/// Where the icons are on the screen, in pixels, for the windows that melt into them
fn spots(s: &Dock) -> Vec<(Vec<isize>, RECT)> {
    let (r, k) = (s.screen.window(), s.screen.scale as f32);
    let size = ((r.right - r.left) as f32 / k, (r.bottom - r.top) as f32 / k);
    let items = items(s);
    let row = row_of(&items, if settings::now().dock.side == BOTTOM { size.0 } else { size.1 }, None);
    let px = |n: f32| (n * k).round() as i32;
    items.iter().zip(&row.spots).filter_map(|(item, &spot)| {
        let Item::App(a) = item else { return None };
        let [x, y, w, h] = put(size, spot, (PAD, spot.1));
        Some((a.windows.clone(), RECT { left: r.left + px(x), top: r.top + px(y), right: r.left + px(x + w), bottom: r.top + px(y + h) }))
    }).collect()
}

pub fn press(s: &mut Dock, key: &str, tx: &mut Tx) {
    if key == TRASH {
        return sys::open("shell:RecycleBinFolder", "");
    }
    let snap = s.hub.snap();
    let Some(app) = snap.dock.iter().find(|a| a.key == key) else { return };
    match app.windows.iter().position(|w| *w == snap.focused) {
        _ if app.windows.is_empty() => {
            sys::open(&app.launch, "");
            s.jump = Some(Jump { key: key.into(), step: 1, due: tx.clock() + JUMP });
            tx.wake_at(tx.clock() + JUMP);
            animate(tx);
        }
        // The one that was used last
        None => go(&snap, snap.by_use(&app.windows)[0]),
        Some(_) if app.windows.len() == 1 => if !melt::away(snap.focused) { sys::minimize(snap.focused) },
        Some(i) => go(&snap, app.windows[(i + 1) % app.windows.len()]),
    }
}

pub fn picture(hub: &Hub, key: &str, name: &str, size: f32) -> El {
    match hub.icon(key) {
        Some(pixels) => el().size(size, size).pixels_fit(&pixels, SurfaceFit::Fit),
        None => {
            let letter = name.chars().next().unwrap_or('?').to_uppercase().to_string();
            el().size(size, size).radius(size * 0.25).center().border(1.0, line()).child(t(letter, STRONG, muted()))
        }
    }
}

/// What is on the shelf, in order
enum Item<'a> {
    App(&'a DockApp),
    /// Between the pinned ones, the others and the trash
    Line(&'static str),
    Trash,
}

fn items(s: &Dock) -> Vec<Item<'_>> {
    let (pinned, others): (Vec<_>, Vec<_>) = s.snap.dock.iter().partition(|a| a.pinned);
    let mut out: Vec<Item> = pinned.into_iter().map(Item::App).collect();
    if !out.is_empty() && !others.is_empty() {
        out.push(Item::Line("line"));
    }
    out.extend(others.into_iter().map(Item::App));
    if settings::now().dock.trash {
        if !out.is_empty() {
            out.push(Item::Line("line-trash"));
        }
        out.push(Item::Trash);
    }
    out
}

/// Where everything is along the shelf, as (start, length), and the size of an icon at rest
struct Row {
    spots: Vec<(f32, f32)>,
    size: f32,
}

impl Row {
    /// `long`: the side of the screen. `icons`: whether each item is one, or a line
    fn new(icons: &[bool], long: f32, mouse: Option<f32>) -> Row {
        let d = settings::now().dock;
        let count = icons.iter().filter(|i| **i).count().max(1) as f32;
        let lines = icons.len() as f32 - icons.iter().filter(|i| **i).count() as f32;
        let gaps = GAP * icons.len().saturating_sub(1) as f32;
        // With too many they get smaller, so that the last one can still be reached
        let size = (d.size as f32).min((long - 2.0 * PAD - gaps - lines) / count).max(8.0);
        let zoom = d.zoom as f32 / 100.0;
        let total = size * count + lines + gaps;
        let first = (long - total) / 2.0;
        // The mouse stays over the same part of the same icon while they grow around it
        let (mut at, mut grown, mut under) = (first, 0.0, None);
        let mut spots = vec![];
        for icon in icons {
            let base = if *icon { size } else { 1.0 };
            let far = mouse.map_or(f32::MAX, |m| (m - at - base / 2.0).abs() / (size * 2.6));
            let big = if *icon && far < 1.0 { base * (1.0 + zoom * (1.0 + (far * std::f32::consts::PI).cos()) / 2.0) } else { base };
            if let Some(m) = mouse && under.is_none() && m < at + base + GAP {
                let share = ((m - at) / base).min(1.0);
                under = Some(grown + share * big + (m - at - base).max(0.0));
            }
            spots.push((grown, big));
            at += base + GAP;
            grown += big + GAP;
        }
        let wide = grown - GAP;
        let start = match (mouse, under) {
            (Some(m), Some(under)) => m - under,
            (Some(m), None) => m - wide - (m - first - total),
            _ => first,
        };
        // Never out of the screen
        let start = start.min(long - PAD - wide).max(PAD);
        spots.iter_mut().for_each(|p| p.0 += start);
        Row { spots, size }
    }

    fn ends(&self) -> (f32, f32) {
        let (first, last) = (self.spots.first().copied().unwrap_or_default(), self.spots.last().copied().unwrap_or_default());
        (first.0 - PAD, last.0 + last.1 + PAD)
    }

    /// Which one is at a place, with the space around it
    fn at(&self, along: f32) -> Option<usize> {
        self.spots.iter().position(|p| (p.0 - GAP / 2.0..p.0 + p.1 + GAP / 2.0).contains(&along))
    }
}

fn row_of(items: &[Item], long: f32, mouse: Option<f32>) -> Row {
    let icons: Vec<bool> = items.iter().map(|i| !matches!(i, Item::Line(_))).collect();
    Row::new(&icons, long, mouse)
}

/// Turns what is measured along the shelf and from the edge of the screen into x, y, w, h
fn put((w, h): (f32, f32), (along, long): (f32, f32), (from, deep): (f32, f32)) -> [f32; 4] {
    if settings::now().dock.side == BOTTOM { [along, h - from - deep, long, deep] } else { [w - from - deep, along, deep, long] }
}

fn at(e: El, [x, y, w, h]: [f32; 4]) -> El {
    e.absolute(x, y).size(w, h)
}

/// The mouse moved: what is under it grows at once, but without jumping
fn follow(tx: &mut Tx) {
    tx.animated();
    tx.motion_curve(Anim::from(Spring::new(0.12, 0.0)).rest_within(0.3));
    tx.color_motion(Spring::new(0.1, 0.0));
}

/// The mouse there, for `--dock`
#[cfg(debug_assertions)]
pub fn pretend(s: &mut Dock, along: f32, tx: &mut Tx) {
    (s.mouse, s.near, s.settle) = (Some(along), true, None);
    follow(tx);
    tell(s);
}

fn moved(s: &mut Dock, e: PointerEvent, tx: &mut Tx) {
    if s.menu.as_ref().is_some_and(|m| m.is_visible()) {
        return; // Nothing moves under it
    }
    let d = settings::now().dock;
    let (along, long, from) = if d.side == BOTTOM { (e.x, e.w, e.h - e.y) } else { (e.y, e.h, e.w - e.x) };
    let items = items(s);
    let rest = row_of(&items, long, None);
    let (first, last) = rest.ends();
    // Once they grow, the tall ones count too
    let strip = 2.0 * PAD + rest.size;
    let deep = if s.mouse.is_some() { strip.max(PAD + rest.size * (1.0 + d.zoom as f32 / 100.0)) } else { strip };
    drop(items);
    if (first..last).contains(&along) && from <= deep {
        if s.away() && d.hide {
            s.near = true;
        }
        if s.mouse != Some(along) && !s.away() {
            s.mouse = Some(along);
            s.settle = None;
            follow(tx);
            tell(s);
        }
    } else if s.near && from <= strip {
        // Beside the icons, but still over it: one that hides stays
        if s.mouse.take().is_some() {
            settle(s, tx);
        }
    } else {
        left(s, tx);
    }
}

pub fn left(s: &mut Dock, tx: &mut Tx) {
    if s.mouse.take().is_none() && !s.near {
        return;
    }
    s.near = false;
    settle(s, tx);
}

fn settle(s: &mut Dock, tx: &mut Tx) {
    s.settle = Some(tx.clock() + REST);
    tx.wake_at(tx.clock() + REST);
    animate(tx);
    tell(s);
}

/// The parts of its window that Windows gives to it, in points. Nothing outside is drawn either
fn reach(s: &Dock, (w, h): (f32, f32)) -> Vec<[f32; 4]> {
    let d = settings::now().dock;
    let long = if d.side == BOTTOM { w } else { h };
    let items = items(s);
    let rest = row_of(&items, long, None);
    let (first, last) = rest.ends();
    let span = (first, last - first);
    let moving = s.mouse.is_some() || s.settle.is_some() || s.jump.is_some();
    if s.away() && !moving {
        // The edge of the screen calls it
        return if d.hide && !(d.side == BOTTOM && s.snap.taskbar) { vec![put((w, h), span, (0.0, 2.0))] } else { vec![] };
    }
    let deep = 2.0 * PAD + rest.size;
    let mut out = vec![put((w, h), (0.0, long), (0.0, deep + RIM + 1.0))];
    if moving {
        // All that can be in use while it moves. It grows to both sides
        let more = rest.size * d.zoom as f32 / 100.0 * 3.0 + 120.0;
        let from = (first - more).max(0.0);
        out.push(put((w, h), (from, (last + more).min(long) - from), (0.0, if d.side == BOTTOM { h } else { w })));
    }
    // The round corners at its ends, line by line: a window begins right after the curve
    let (r, inside) = (radius(), radius() - RIM - 1.0);
    for i in 0..r.ceil() as usize {
        let up = r - i as f32;
        let wide = if up < inside { r - (inside * inside - up * up).sqrt() } else { r };
        for along in [i as f32, long - i as f32 - 1.0] {
            out.push(put((w, h), (along, 1.0), (deep, wide)));
        }
    }
    out
}

/// Tells Windows where the window is and which part of it is in use, when that changed
fn tell(s: &mut Dock) {
    let place = s.screen.window();
    let k = s.screen.scale as f32;
    let size = ((place.right - place.left) as f32 / k, (place.bottom - place.top) as f32 / k);
    let parts: Vec<RECT> = reach(s, size)
        .into_iter()
        .map(|[x, y, w, h]| RECT { left: (x * k).floor() as i32, top: (y * k).floor() as i32, right: ((x + w) * k).ceil() as i32, bottom: ((y + h) * k).ceil() as i32 })
        .collect();
    if s.told.as_ref().is_some_and(|t| t.0 == place && t.1 == parts) {
        return;
    }
    let Some(me) = s.me.get() else { return };
    let Ok(Some(hwnd)) = me.with_raw_handle(|h| match h.as_raw() {
        rune::raw_window_handle::RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }) else {
        return;
    };
    if s.told.as_ref().is_some_and(|t| t.0 != place) {
        me.set_outer_frame((place.left as f64 / s.screen.scale, place.top as f64 / s.screen.scale), size);
    }
    cut(hwnd, parts.clone());
    s.told = Some((place, parts));
}

/// Gives a window only these parts of it. In another thread: Windows asks the window about it, and
/// that one is busy telling us
fn cut(hwnd: isize, parts: Vec<RECT>) {
    static ASK: OnceLock<Mutex<Sender<(isize, Vec<RECT>)>>> = OnceLock::new();
    let start = || {
        let (send, asked) = channel::<(isize, Vec<RECT>)>();
        std::thread::spawn(move || {
            for (hwnd, parts) in asked {
                unsafe {
                    let all = CreateRectRgn(0, 0, 0, 0);
                    for r in parts {
                        let one = CreateRectRgn(r.left, r.top, r.right, r.bottom);
                        CombineRgn(all, all, one, RGN_OR);
                        let _ = DeleteObject(one);
                    }
                    // From here on it belongs to Windows
                    if SetWindowRgn(HWND(hwnd as _), all, true) == 0 {
                        let _ = DeleteObject(all);
                    }
                }
            }
        });
        Mutex::new(send)
    };
    let _ = ASK.get_or_init(start).lock().unwrap().send((hwnd, parts));
}

/// An icon on its tile, all of them with the same shape
fn tile(s: &Dock, name: &str, icon: &str, size: f32) -> El {
    let round = size * TILE * (radius() / 16.0).min(1.0);
    let fill = if themes::now().glass { frost::veil(0.13) } else { raised() };
    let out = el().w_full().h_full().clip_rounded(round);
    match s.hub.icon(&format!("tile:{icon}")) {
        Some(pixels) => out.child(el().w_full().h_full().pixels_fit(&pixels, SurfaceFit::Stretch)),
        None => out.fill(fill).center().child(t(name.chars().next().unwrap_or('?').to_uppercase().to_string(), LARGE, ink())),
    }
}

pub fn view(s: &Dock, cx: &mut Cx<Dock>) -> El {
    let window = cx.window_size();
    let d = settings::now().dock;
    let bottom = d.side == BOTTOM;
    let long = if bottom { window.0 } else { window.1 };
    let items = items(s);
    let row = row_of(&items, long, s.mouse);
    let rest = row_of(&items, long, None);
    let deep = row.size + 2.0 * PAD;
    // Out of the screen by all of its size
    let r = radius();
    let out = if s.away() { -(deep + r.max(RIM) + 4.0) } else { 0.0 };

    let strip = put(window, (0.0, long), (out, deep));
    let body = at(el().key("shelf"), strip).fill(bg()).children(frost::light_from((strip[2], strip[3]), bottom));
    // The metal goes along it and around the corners, until the bar and the edge of the screen: it
    // is a part of the edge of all that is free for the windows
    let ends = put(window, (0.0, long), (out + deep, r.max(RIM)));
    let free = if bottom { [0.0, ends[3] - 4000.0, long, 4000.0] } else { [ends[2] - 4000.0, 0.0, 4000.0, long] };
    let mut rim = at(el().key("ends").clip_rounded(0.0), ends);
    if r >= 1.0 {
        let size = corners::pixels(s.screen.scale) as usize;
        for far in [false, true] {
            let along = if far { long - r } else { 0.0 };
            let (place, flip) = if bottom { ([along, 0.0, r, r], (far, true)) } else { ([0.0, along, r, r], (true, far)) };
            rim = rim.child(at(el(), place).pixels_fit(&corners::picture(size, flip), SurfaceFit::Stretch));
        }
    }
    let rim = rim.child(at(rippled(RIM, 300.0).key("rim").radius(r), free));
    let around = |[x, y, w, h]: [f32; 4], n: f32| [x - n, y - n, w + 2.0 * n, h + 2.0 * n];

    let mut all = el().w_full().h_full()
        .on_pointer_move_local(moved)
        .on_hover_change(|s: &mut Dock, on, tx| {
            s.flow.hold(on);
            if !on {
                left(s, tx);
            }
        })
        .child(body).child(rim);

    let mut focus = None;
    for ((item, &(start, size)), still) in items.iter().zip(&row.spots).zip(&rest.spots) {
        let (key, name, icon, launch) = match item {
            Item::Line(key) => {
                let r = put(window, (start, size), (out + PAD + row.size * 0.1, row.size * 0.8));
                all = all.child(fades(at(el().key(*key).fill(line()), r)));
                continue;
            }
            Item::App(a) => (a.key.clone(), a.name.clone(), a.icon.clone(), Some(a.launch.clone())),
            // The picture depends on what is in it, and is asked again when that changes
            Item::Trash => (TRASH.into(), tr("Lixeira", "Recycle Bin").into(), format!("{}|file:::{{645FF040-5081-101B-9F08-00AA002F954E}}", s.snap.trash as u8), None),
        };
        let up = if s.jump.as_ref().is_some_and(|j| j.key == key && j.step % 2 == 1) && !cx.is_reduced_motion() { row.size * 0.4 } else { 0.0 };
        // It can be clicked from the edge of the screen to its top, also between two of them
        let r = put(window, (start - GAP / 2.0, size + GAP), (out, PAD + size + up));
        let inner = if bottom { [GAP / 2.0, 0.0, size, size] } else { [0.0, GAP / 2.0, size, size] };
        let pressed = key.clone();
        let mut cell = at(el().key(format!("app-{key}")).role("button").label(name.clone()), r)
            .on_press(move |s: &mut Dock, tx: &mut Tx| press(s, &pressed, tx))
            .child(at(el().key(format!("tile-{key}")), inner).press_scale(0.92).child(tile(s, &name, &icon, size)));
        if let Some(launch) = launch {
            let (key, middle) = (key.clone(), still.0 + still.1 / 2.0);
            cell = cell.on_middle_press(move |_: &mut Dock| sys::open(&launch, "")).on_secondary_press(move |s: &mut Dock, _: PointerPress, tx: &mut Tx| {
                let Some(menu) = s.menu.clone() else { return };
                let (key, screen) = (key.clone(), s.screen);
                left(s, tx);
                menu.update(move |m, tx| menu::toggle(m, tx, key, middle, screen));
            });
        }
        all = all.child(pops(cell));

        let Item::App(a) = item else { continue };
        let middle = start + size / 2.0;
        if a.windows.contains(&s.snap.focused) {
            focus = Some((put(window, (start, size), (out + PAD + up, size)), a.icon.clone()));
        }
        if !a.windows.is_empty() {
            // One dot for each window
            let n = a.windows.len().min(3) as f32;
            let r = put(window, (middle - 12.0, 24.0), (out + 2.0, 4.0));
            let dots = (0..n as usize).map(|_| el().size(4.0, 4.0).radius(2.0).fill(muted()));
            let list = if bottom { across() } else { col().justify_center() };
            all = all.child(fades(at(list.key(format!("marks-{key}")).gap(3.0), r).children(dots)));
        }
    }
    if let Some((r, icon)) = focus {
        // One for all the icons, so it glides between them
        let round = r[2] * TILE * (radius() / 16.0).min(1.0);
        let corner = TILE * (radius() / 16.0).min(1.0) * 160.0;
        let ring = match s.hub.icon(&format!("ring:{:06x}|{corner}|{icon}", settings::now().accent)) {
            Some(pixels) => at(el().key("focus").pixels_fit(&pixels, SurfaceFit::Stretch), around(r, r[2] * crate::tile::EDGE)),
            None => at(bright(3.0, 120.0).key("focus").radius(round + 3.0), around(r, 3.0)),
        };
        all = all.child(fades(ring));
    }
    if let Some(i) = s.mouse.and_then(|m| rest.at(m)) {
        let name = match &items[i] {
            Item::App(a) => a.name.as_str(),
            Item::Trash => tr("Lixeira", "Recycle Bin"),
            Item::Line(_) => "",
        };
        if !name.is_empty() {
            let (start, size) = row.spots[i];
            let (middle, from) = (start + size / 2.0, out + 2.0 * PAD + size + 6.0);
            let label = at_once(el()).h(26.0).px(10.0).center().radius(radius() * 0.5).fill(bg()).border(1.0, line()).child(at_once(t(name, BODY, ink())));
            // Longer than any name, with the name in its middle or at its end
            let holder = if bottom { at(across(), put(window, (middle - 150.0, 300.0), (from, 26.0))) } else { at(row_end(), put(window, (middle - 13.0, 26.0), (from, 230.0))) };
            // Another icon, another name: this one doesn't glide
            all = all.child(at_once(holder.key(format!("name-{i}")).child(label.key("name"))));
        }
    }
    all
}

fn across() -> El {
    row().justify_center()
}

fn row_end() -> El {
    row().justify_end()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::film::{at, glides, roll};
    use rune::{App, AppSpec, Env, Runtime};

    const SIZE: (f32, f32) = (1200.0, 200.0);

    fn dock_of((w, h): (f32, f32)) -> (Arc<Hub>, Runtime<Dock>) {
        let hub = Arc::new(Hub::default());
        hub.publish(crate::demo());
        let screen = Screen { at: (0, 0), size: (1200, 832), scale: 1.0 };
        let state = Dock { seen: hub.version(), ..Dock::new(hub.clone(), Flow::default(), screen, None) };
        let spec = AppSpec::<Dock> { poll: Some(poll), ..AppSpec::without_init("dock", (w, h), view) };
        let mut rt = App::new(spec).with_state(state).headless_runtime((w, h), Env::default());
        roll(&mut rt, "");
        (hub, rt)
    }

    fn dock() -> (Arc<Hub>, Runtime<Dock>) {
        dock_of(SIZE)
    }

    fn change(hub: &Hub, f: impl FnOnce(&mut Snap)) {
        let mut snap = (*hub.snap()).clone();
        f(&mut snap);
        hub.publish(snap);
    }

    fn middle(rt: &Runtime<Dock>, key: &str) -> f32 {
        let r = at(rt, key).unwrap_or_else(|| panic!("no {key}"));
        r[0] + r[2] / 2.0
    }

    #[test]
    fn the_marker_glides() {
        let (hub, mut rt) = dock();
        assert_eq!(middle(&rt, "focus"), middle(&rt, "tile-Terminal"));
        let from = at(&rt, "focus").unwrap()[0];
        let to = from + middle(&rt, "tile-Comet") - middle(&rt, "tile-Terminal");
        change(&hub, |x| x.focused = 1);
        let x: Vec<f32> = roll(&mut rt, "focus").iter().map(|r| r.unwrap()[0]).collect();
        glides(&x, from, to);
    }

    #[test]
    fn icons_come_and_go() {
        let (hub, mut rt) = dock();
        let from = at(&rt, "tile-Comet").unwrap()[0];
        let new = DockApp { key: "New".into(), name: "New".into(), icon: String::new(), launch: String::new(), pinned: false, windows: vec![9] };
        change(&hub, |x| x.dock.push(new));
        let x: Vec<f32> = roll(&mut rt, "tile-Comet").iter().map(|r| r.unwrap()[0]).collect();
        glides(&x, from, from - (48.0 + GAP) / 2.0);
        change(&hub, |x| x.dock.retain(|a| a.pinned));
        roll(&mut rt, "");
        // The last one that isn't pinned takes the line with it
        assert_eq!((at(&rt, "app-New"), at(&rt, "line"), at(&rt, "focus")), (None, None, None));
        assert!(at(&rt, "line-trash").is_some() && at(&rt, "app-trash").is_some());
        settings::change(|s| s.dock.trash = false);
        hub.restyle();
        roll(&mut rt, "");
        assert_eq!((at(&rt, "line-trash"), at(&rt, "app-trash")), (None, None));
    }

    #[test]
    fn what_the_dock_does_not_show_moves_nothing() {
        let (hub, mut rt) = dock();
        change(&hub, |x| (x.memory, x.time) = (0.2, "15:43".into()));
        assert_eq!(roll(&mut rt, "").len(), 1);
    }

    #[test]
    fn icons_grow_under_the_mouse() {
        for (side, window) in [(0, SIZE), (1, (400.0, 800.0))] {
            settings::change(|s| s.dock.side = side);
            let (_, mut rt) = dock_of(window);
            let small = at(&rt, "tile-Terminal").unwrap();
            let (x, y) = (small[0] + small[2] / 2.0, small[1] + small[3] / 2.0);
            assert_eq!(small[2], 48.0);
            let sizes: Vec<f32> = {
                rt.pointer_move(x, y);
                roll(&mut rt, "tile-Terminal").iter().map(|r| r.unwrap()[2]).collect()
            };
            println!("{sizes:?}");
            let big = at(&rt, "tile-Terminal").unwrap();
            assert!((big[2] - 48.0 * 1.6).abs() < 0.5 && sizes[0] < 70.0, "{big:?} {sizes:?}");
            // Still under the mouse, on the same line, and with its name
            assert!((big[0]..big[0] + big[2]).contains(&x) && (big[1]..big[1] + big[3]).contains(&y));
            let edge = |r: [f32; 4]| if side == 0 { r[1] + r[3] } else { r[0] + r[2] };
            assert_eq!(edge(big), edge(small));
            assert!(at(&rt, "name").is_some());
            // In the middle of the icon, at its side
            let (name, half) = (at(&rt, "name").unwrap(), |r: [f32; 4], i: usize| r[i] + r[i + 2] / 2.0);
            assert!((half(name, side) - half(big, side)).abs() < 1.0, "{name:?} {big:?}");
            assert!(name[1 - side] + name[3 - side] < big[1 - side], "{name:?} {big:?}");
            let near = at(&rt, "tile-Explorer").unwrap()[2];
            assert!(near > 48.0 && near < big[2], "{near}");
            // Over the windows, beside the icons
            let far = if side == 0 { (x, 4.0) } else { (4.0, y) };
            rt.pointer_move(far.0, far.1);
            roll(&mut rt, "");
            assert_eq!((at(&rt, "tile-Terminal").unwrap(), at(&rt, "name")), (small, None));
        }
    }

    #[test]
    fn the_mouse_never_loses_its_icon() {
        settings::change(|s| s.dock.zoom = 100);
        let icons = [true, true, false, true, true, true, false, true];
        let rest = Row::new(&icons, 1200.0, None);
        let (first, last) = rest.ends();
        let mut old = Row::new(&icons, 1200.0, Some(first));
        for x in first as i32..last as i32 {
            let row = Row::new(&icons, 1200.0, Some(x as f32));
            if let (Some(a), Some(b)) = (rest.at(x as f32), row.at(x as f32)) {
                assert_eq!(a, b, "at {x}");
            }
            let jump = row.spots.iter().zip(&old.spots).map(|(a, b)| (a.0 - b.0).abs()).fold(0.0, f32::max);
            assert!(jump < 6.0, "{jump} at {x}");
            old = row;
        }
        // Too many of them get smaller
        let many = Row::new(&[true; 60], 1200.0, None);
        assert!(many.size < 48.0 && many.ends().0 >= 0.0 && many.ends().1 <= 1200.0, "{:?}", many.ends());
    }

    #[test]
    fn clicks_beside_the_strip_are_not_for_it() {
        let (_, mut rt) = dock();
        let inside = |s: &Dock, x: f32, y: f32| reach(s, SIZE).iter().any(|r| (r[0]..r[0] + r[2]).contains(&x) && (r[1]..r[1] + r[3]).contains(&y));
        let tile = at(&rt, "tile-Terminal").unwrap();
        assert!(inside(&rt.state, tile[0], tile[1]) && inside(&rt.state, tile[0], 199.0));
        assert!(inside(&rt.state, 1.0, 190.0) && inside(&rt.state, 1199.0, 190.0), "all of the side");
        assert!(!inside(&rt.state, tile[0], 100.0));
        // The curve is its, and what is inside of it is of the windows
        let (r, top) = (radius(), 200.0 - 48.0 - 2.0 * PAD);
        assert!(inside(&rt.state, 1.0, top - 2.0) && !inside(&rt.state, r, top - r) && !inside(&rt.state, 1.0, top - r - 2.0));
        rt.pointer_move(tile[0] + 5.0, tile[1] + 5.0);
        roll(&mut rt, "");
        assert!(inside(&rt.state, tile[0], 100.0), "it grew over there");
        rt.pointer_leave();
        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
        assert!(!inside(&rt.state, tile[0], 100.0), "and it is back");
    }

    #[test]
    fn it_hides_and_comes_back() {
        settings::change(|s| s.dock.hide = true);
        let (hub, mut rt) = dock();
        let shelf = |rt: &Runtime<Dock>| at(rt, "shelf").unwrap()[1];
        assert!(shelf(&rt) >= SIZE.1);
        assert_eq!(reach(&rt.state, SIZE)[0][3], 2.0);
        rt.pointer_move(600.0, 199.0);
        roll(&mut rt, "");
        assert_eq!(shelf(&rt), SIZE.1 - 48.0 - 2.0 * PAD);
        rt.pointer_leave();
        for _ in 0..40 {
            rt.frame(1.0 / 60.0);
        }
        assert!(shelf(&rt) >= SIZE.1);
        // Windows' own taskbar takes its place
        change(&hub, |x| x.taskbar = true);
        roll(&mut rt, "");
        assert!(reach(&rt.state, SIZE).is_empty());
    }
}
