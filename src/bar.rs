//! The bar at the top of each monitor.
use crate::lang::tr;
use crate::bunny::{self, Bunny};
use crate::gauge::{self, Bad, Gauges};
use crate::hub::{Hub, Snap, Workspace};
use crate::logo::{self, Logo};
use crate::look::*;
use crate::metal::{Flow, metal};
use crate::net::{By, Level};
use crate::panel::{self, Kind, Panel};
use crate::{care, pet, privacy, quick, sys, tasks, wm};
use rune::{AppHandle, Cx, El, PointerEvent, PointerPress, Tx, Waker, WheelEvent, el, icon, row};
use std::sync::Arc;
use std::sync::atomic::Ordering;

pub struct Bar {
    pub hub: Arc<Hub>,
    pub monitor: (i32, i32),
    pub flow: Flow,
    pub spot: Option<AppHandle<crate::spot::Spot>>,
    pub panel: Option<AppHandle<Panel>>,
    /// Lives in only one of the bars
    pub bunny: Option<Bunny>,
    pub gauges: Gauges,
    pub logo: Logo,
    pub snap: Arc<Snap>,
    pub seen: u64,
}

pub fn setup(s: &mut Bar, waker: Waker) {
    s.hub.listen(waker);
}

/// The workspaces of a monitor that have a number in its bar
fn spaces(x: &Snap, monitor: (i32, i32)) -> Vec<&Workspace> {
    x.wm.iter().flat_map(|wm| &wm.workspaces).filter(|w| w.monitor == monitor && (w.shown || w.used)).collect()
}

/// What the window manager is doing that is out of the ordinary
fn tags(x: &Snap) -> Vec<String> {
    let Some(wm) = &x.wm else { return vec![] };
    let mode = Some(wm.mode.to_uppercase()).filter(|m| !m.is_empty());
    mode.into_iter().chain(wm.paused.then(|| tr("PAUSADO", "PAUSED").into())).collect()
}

/// Whether the left side of this monitor's bar looks different, or the island needs other room
fn moved(old: &Snap, new: &Snap, monitor: (i32, i32)) -> bool {
    let left = |x| spaces(x, monitor).into_iter().map(|w| (w.name.clone(), w.focused, w.shown)).collect::<Vec<_>>();
    left(old) != left(new) || tags(old) != tags(new) || old.update != new.update || old.island != new.island || old.net.level != new.net.level || old.privacy != new.privacy
}

pub fn poll(s: &mut Bar, clock: f64, tx: &mut Tx) -> bool {
    crate::fonts::follow(tx);
    if s.snap.settings.bunny && let Some(b) = &mut s.bunny {
        let recent = s.snap.cpu.iter().rev().take(5);
        b.busy = recent.clone().count() == 5 && recent.sum::<f32>() > 0.85 * 5.0;
        b.follow(s.snap.pet, clock);
        // At home nobody sees it here
        if !s.snap.pet.home && let Some(due) = b.poll(clock) {
            tx.wake_at(due);
        }
    }
    if let Some(due) = s.logo.step(clock) {
        tx.wake_at(due);
    }
    let version = s.hub.version();
    let same = version == s.seen;
    if !same {
        s.gauges.follow(&s.hub.snap(), clock);
    }
    if let Some(due) = s.gauges.step(clock) {
        tx.wake_at(due);
    }
    if same {
        return false;
    }
    let old = std::mem::replace(&mut s.snap, s.hub.snap());
    s.seen = version;
    if let Some(b) = &mut s.bunny && old.pet != s.snap.pet {
        if old.pet.home && !s.snap.pet.home {
            // Glad to be back
            b.pet(clock);
        }
        tx.request_poll();
    }
    if moved(&old, &s.snap, s.monitor) {
        s.flow.stir();
        animate(tx);
    } else {
        // The numbers change every second, and each animation would keep the graphics card awake
        tx.instant();
    }
    // An icon that arrived changes the version too, but nothing here
    old != s.snap
}

pub fn rate(bytes: u64) -> String {
    match bytes {
        0..1_000 => "0K".into(),
        1_000..1_000_000 => format!("{}K", bytes / 1_000),
        _ => format!("{:.1}M", bytes as f64 / 1e6),
    }
}

fn item(label: &str, value: String, width: f32) -> El {
    row().gap(6.0).center_y().child(t(label, BODY, faint())).child(t(value, BODY, ink()).min_w(width * zoom()))
}

/// A number and its ring. The room of the number is always the same, so nothing moves beside it
fn ring(value: impl Into<String>, width: f32, quiet: bool, gauge: El) -> El {
    row().h_full().gap(7.0).center_y().child(row().min_w(width * zoom()).justify_end().child(t(value, BODY, if quiet { muted() } else { ink() }))).child(gauge)
}

const CELL: (f32, f32) = (26.0, 20.0);

fn space(w: &Workspace) -> El {
    let name = w.name.clone();
    let cell = el().key(format!("space-{}", w.name)).role("button").label(format!("Workspace {}", w.name))
        .size(CELL.0, CELL.1).radius(radius() * 0.4).center().hover_fill(raised())
        .on_press(move |_: &mut Bar| wm::command(format!("focus --workspace {name}")))
        .child(t(w.name.clone(), STRONG, if w.focused { ink() } else { muted() }));
    pops(if w.shown && !w.focused { cell.fill(raised()) } else { cell })
}

pub fn view(s: &Bar, cx: &mut Cx<Bar>) -> El {
    let (x, g, still) = (&s.snap, &s.gauges, cx.is_reduced_motion());
    let logo = el().key("logo").role("button").label(tr("Pesquisar", "Search")).w(logo::SIZE.0 + 22.0).h_full().center()
        .on_hover_change(|s: &mut Bar, on, tx: &mut Tx| {
            s.flow.hold(on);
            if on {
                s.logo.swing(tx.clock());
                tx.request_poll();
            }
        })
        .on_press(|s: &mut Bar| if let Some(spot) = &s.spot { spot.update(crate::spot::toggle) })
        .child(s.logo.view(still));

    let shown = spaces(x, s.monitor);
    let mut numbers = row().key("spaces").children(shown.iter().map(|w| space(w)));
    if let Some(n) = shown.iter().position(|w| w.focused) {
        // One for all the numbers, so it glides between them. Only the edge: a number over the
        // whole metal can't be read
        numbers = numbers.child(pops(metal(2.0).key("space-focus").absolute(n as f32 * CELL.0, 0.0).size(CELL.0, CELL.1).radius(radius() * 0.4)));
    }
    let mut left = row().h_full().center_y().child(logo).child(numbers);
    for tag in tags(x) {
        left = left.child(pops(row().key(format!("tag-{tag}")).ml(8.0).px(6.0).h(18.0).radius(radius() * 0.3).center_y().fill(accent()).child(t(tag, SMALL, bg()))));
    }
    if let Some(version) = &x.update {
        left = left.child(pops(row().key("update").role("button").label(tr!("Atualizar o metal para a versão {version}", "Update metal to version {version}")).ml(8.0).px(6.0).h(18.0).radius(radius() * 0.3).center_y().fill(raised()).hover_fill(hover())
            .on_press(|s: &mut Bar| match crate::update::now() {
                crate::update::State::Ready(_) => crate::update::press(),
                // Why it did not work is there
                _ => if let Some(p) = &s.panel { p.update(panel::show_update) },
            })
            .child(t(format!("↑ {version}"), SMALL, accent()))));
    }
    let title = row().grow(1.0).min_w(0.0).ml(12.0).gap(8.0).center_y()
        .child(t("❯", BODY, accent())).child(t(x.title(), BODY, muted()).truncate());

    // Its numbers may change together with the workspaces, and those never move
    let mut right = row().key("numbers").h_full().instant_changes().center_y().gap(18.0).pr(14.0);
    if x.settings.numbers {
        right = right.child(ring(format!("{:.0}%", x.cpu.last().unwrap_or(&0.0) * 100.0), 28.0, false, g.cpu.view(&CHIP, Bad::Full, false, still)).key("cpu").role("button").label(tr("Processador", "Processor")).hit().on_press(|s: &mut Bar| open(s, Kind::Programs(tasks::By::Cpu))))
            .child(ring(format!("{:.0}%", x.memory * 100.0), 28.0, false, g.memory.view(&MEMORY, Bad::Full, false, still)).key("memory").role("button").label(tr("Memória", "Memory")).hit().on_press(|s: &mut Bar| open(s, Kind::Programs(tasks::By::Memory))));
    }
    // The internet and the volume share an island. Each bar grows from its own icon
    let half = |key: &str, label: &str| row().key(key.to_string()).role("button").label(label.to_string()).h_full().gap(7.0).center_y().hit();
    // Small screens have no room for the words, nor for long bars
    let roomy = cx.window_size().0 >= 1500.0;
    let long = if roomy { 32.0 } else { 20.0 };
    // Always there: it is how one knows that there is internet
    let online = half("net", tr("Rede", "Network")).on_press(|s: &mut Bar| open(s, Kind::Quick));
    let mut pair = row().key("pair").h(22.0).px(9.0).gap(12.0).radius(radius() * 0.5).center_y().fill(raised()).child(match quick::trouble(&x.net) {
        Some(what) => online.child(row().key("trouble").px(6.0).h(16.0).radius(radius() * 0.3).center_y().fill(accent()).child(t(what, SMALL, bg()))),
        None => {
            let known = x.net.level == Level::Internet;
            let color = if !known { muted() } else if x.quality.is_some_and(|q| q.bad()) { accent() } else { ink() };
            let says = match x.quality {
                Some(q) if known && q.lost == 100 => tr("caiu", "down").into(),
                Some(q) if known => format!("{}ms", q.wait.min(999)),
                _ => if known { "ok" } else { "..." }.into(),
            };
            let mut online = online.child(icon(if x.net.by == By::Wifi { &WIFI } else { &GLOBE }, 13.0).color(color)).child(g.net.meter(long, color, still));
            // In the same order as the volume: its icon, its bar and its numbers
            if roomy {
                online = online.child(t(says, BODY, color).min_w(38.0 * zoom()));
            }
            if roomy || x.settings.numbers {
                online = online.child(item("↓", rate(x.down), 38.0)).child(item("↑", rate(x.up), 38.0));
            }
            online
        }
    });
    if let Some((volume, muted_now)) = x.volume {
        let value = if muted_now { tr("mudo", "muted").into() } else { format!("{volume}%") };
        let color = if muted_now { muted() } else { ink() };
        pair = pair.child(half("volume", "Volume")
            .on_press(|s: &mut Bar| open(s, Kind::Mixer))
            .on_wheel(|s: &mut Bar, e: WheelEvent, _: &mut Tx| turn(s, e.dy))
            .on_secondary_press(|_: &mut Bar, _: PointerPress, _| sys::toggle_mute())
            .child(icon(if muted_now { &MUTE } else { &SPEAKER }, 13.0).color(color)).child(g.volume.meter(long, color, still))
            .child(t(value, BODY, color).min_w(34.0 * zoom())));
    }
    right = right.child(pair);
    if let Some((percent, charging)) = x.battery {
        let power = charging.then(|| icon(&BOLT, 12.0).color(ink()));
        right = right.child(row().key("battery").h_full().gap(4.0).center_y().children(power)
            .child(ring(format!("{percent}%"), 28.0, false, g.battery.view(&BATTERY, if charging { Bad::Never } else { Bad::Empty }, false, still))));
    }
    let tray = el().key("taskbar").role("button").label(tr("Barra do Windows", "Windows taskbar")).size(22.0, 20.0).radius(radius() * 0.4).center().hover_fill(raised())
        .on_press(|s: &mut Bar| toggle_taskbar(&s.hub))
        .child(t(if x.taskbar { "▾" } else { "▴" }, BODY, if x.taskbar { accent() } else { faint() }));
    let power = el().key("power").role("button").label(tr("Energia", "Power")).size(22.0, 20.0).radius(radius() * 0.4).center().hover_fill(raised())
        .on_press(|s: &mut Bar| open(s, Kind::Power))
        .child(icon(&POWER, 14.0).color(accent()));
    // At this end: on a small screen the island can cover the other one
    right = right.children(privacy::sign(x, roomy)).child(row().gap(6.0).child(tray).child(power));
    // The island is another window, right over it, with the same clock
    let clock = gauge::clock(x).min_w(x.island).justify_center();

    // Both sides take the same room, whatever is in them, so the clock stays in the middle
    let mut home = row().h_full();
    if x.settings.bunny && let Some(b) = &s.bunny {
        let mut field = el().key("bunny").role("button").label(tr("Coelhinho", "Bunny")).w(bunny::FIELD).h_full()
            .on_secondary_press(|s: &mut Bar, _: PointerPress, _| open(s, Kind::Pet));
        // While it is at home its place is empty, and a click calls it back
        field = if x.pet.home {
            field.on_press(|s: &mut Bar| open(s, Kind::Pet))
        } else {
            field.on_pointer_move_local(|s: &mut Bar, e: PointerEvent, tx: &mut Tx| if let Some(b) = &mut s.bunny { b.call(e.x, tx.clock()) })
                .on_press(|s: &mut Bar, tx: &mut Tx| if let Some(b) = &mut s.bunny {
                    pet::change(pet::Pet::stroke);
                    b.pet(tx.clock());
                })
                .child(b.view(still))
        };
        for at in x.pet.mess.into_iter().filter(|at| *at > 0) {
            field = field.child(pops(el().key(format!("mess-{at}")).role("button").label(tr("Limpar", "Clean up")).absolute(care::place(at, bunny::FIELD) - 9.0, 11.0).size(18.0, 20.0).center().press_scale(0.8)
                .on_press(move |s: &mut Bar, tx: &mut Tx| {
                    pet::change(|p| p.sweep(at));
                    s.hub.restyle();
                    animate(tx);
                })
                .child(care::dropping(12.0))));
        }
        home = home.child(field);
    }
    let side = || row().w(0.0).grow(1.0).min_w(0.0).h_full().center_y();
    row().w_full().h_full().fill(bg()).center_y().children(crate::frost::light(cx.window_size())).child(side().child(left).child(title)).child(clock).child(side().justify_end().child(home).child(right))
}

/// The wheel over the volume. Shows at once: the worker only asks Windows every second
fn turn(s: &mut Bar, up: f32) -> bool {
    let mut snap = (*s.hub.snap()).clone();
    let Some((volume, _)) = &mut snap.volume else { return false };
    if up != 0.0 {
        *volume = volume.saturating_add_signed(if up > 0.0 { 2 } else { -2 }).min(100);
        sys::set_volume(*volume as f32 / 100.0);
        s.hub.publish(snap);
    }
    true
}

fn open(s: &mut Bar, kind: Kind) {
    if let Some(p) = &s.panel {
        p.update(move |s, tx| panel::toggle(s, tx, kind));
    }
}

/// Windows' own taskbar has the icons beside its clock, that are nowhere else yet
pub fn toggle_taskbar(hub: &Hub) {
    let show = !hub.want_taskbar.fetch_xor(true, Ordering::Relaxed);
    if show {
        crate::taskbar::show(crate::ORIGINAL.load(Ordering::Relaxed));
    } else {
        crate::taskbar::hide();
    }
}

/// For the pictures: a laptop that is busy
#[cfg(debug_assertions)]
pub fn pretend(s: &mut Bar) {
    let mut x = (*s.snap).clone();
    x.cpu.push(0.93);
    (x.battery, x.volume) = (Some((53, true)), Some((40, true)));
    (x.net.by, x.net.signal) = (By::Wifi, Some(72));
    x.quality = Some(crate::quality::Quality { wait: 86, shake: 9, lost: 0 });
    s.gauges.follow(&x, 0.0);
    s.gauges.land();
    s.hub.publish(x);
    (s.snap, s.seen) = (s.hub.snap(), s.hub.version());
}

/// For the pictures: a call with the camera on
#[cfg(debug_assertions)]
pub fn watched(s: &mut Bar, muted: bool) {
    privacy::pretend(&s.hub, muted, true);
    (s.snap, s.seen) = (s.hub.snap(), s.hub.version());
}

/// For the pictures: a newer version has come out
#[cfg(debug_assertions)]
pub fn outdate(s: &mut Bar) {
    let mut x = (*s.snap).clone();
    x.update = Some(crate::update::pretend().version);
    s.hub.publish(x);
    (s.snap, s.seen) = (s.hub.snap(), s.hub.version());
}

/// For the pictures: a bunny that nobody took care of
#[cfg(debug_assertions)]
pub fn neglect(s: &mut Bar) {
    pet::change(|p| (p.food, p.clean, p.mess, p.care) = (0.1, 0.3, vec![40, 220], 60));
    s.hub.restyle();
    (s.snap, s.seen) = (s.hub.snap(), s.hub.version());
    let mut b = Bunny::new(7);
    b.follow(s.snap.pet, 0.0);
    b.poll(0.0);
    s.bunny = Some(b);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::film::{at, glides, roll};
    use rune::{App, AppSpec, Env, Runtime};

    fn bar(monitor: (i32, i32)) -> (Arc<Hub>, Runtime<Bar>) {
        let hub = Arc::new(Hub::default());
        hub.publish(crate::demo());
        let state = Bar { hub: hub.clone(), monitor, flow: Flow::default(), spot: None, panel: None, bunny: None, gauges: Default::default(), logo: Default::default(), snap: hub.snap(), seen: hub.version() };
        let spec = AppSpec::<Bar> { poll: Some(poll), ..AppSpec::without_init("bar", (1200.0, BAR), view) };
        let mut rt = App::new(spec).with_state(state).headless_runtime((1200.0, BAR), Env::default());
        roll(&mut rt, "");
        (hub, rt)
    }

    fn change(hub: &Hub, f: impl FnOnce(&mut Snap)) {
        let mut snap = (*hub.snap()).clone();
        f(&mut snap);
        hub.publish(snap);
    }

    fn focus(x: &mut Snap, name: &str) {
        for w in &mut x.wm.as_mut().unwrap().workspaces {
            (w.focused, w.shown) = (w.name == name, w.name == name);
        }
    }

    #[test]
    fn the_focus_glides() {
        let (hub, mut rt) = bar((0, 0));
        let from = at(&rt, "space-focus").unwrap()[0];
        change(&hub, |x| focus(x, "3"));
        let x: Vec<f32> = roll(&mut rt, "space-focus").iter().map(|r| r.unwrap()[0]).collect();
        glides(&x, from, from + CELL.0);
        assert_eq!(at(&rt, "space-focus").unwrap(), at(&rt, "space-3").unwrap());
        println!("focus: {} frames {x:?}", x.len());
    }

    #[test]
    fn the_mouse_reaches_the_number_under_the_focus() {
        let (_, mut rt) = bar((0, 0));
        let [x, y, w, h] = at(&rt, "space-2").unwrap();
        for at in [(x + w / 2.0, y + h / 2.0), (x + 1.0, y + h / 2.0)] {
            rt.pointer_leave();
            rt.pointer_move(at.0, at.1);
            roll(&mut rt, "");
            let cell = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("space-2")).unwrap();
            assert_eq!(cell.effective_fill.map(|c| c.hex()), Some(raised().hex()));
        }
    }

    #[test]
    fn numbers_come_and_go() {
        let (hub, mut rt) = bar((0, 0));
        let from = at(&rt, "space-3").unwrap()[0];
        change(&hub, |x| x.wm.as_mut().unwrap().workspaces.retain(|w| w.name != "1"));
        let x: Vec<f32> = roll(&mut rt, "space-3").iter().map(|r| r.unwrap()[0]).collect();
        glides(&x, from, from - CELL.0);
        assert_eq!(at(&rt, "space-1"), None);
        assert_eq!(at(&rt, "space-focus").unwrap(), at(&rt, "space-2").unwrap());
        println!("gone: {} frames {x:?}", x.len());
    }

    /// Each of them would keep the graphics card awake for a while, every second
    #[test]
    fn numbers_of_the_computer_do_not_animate() {
        let (hub, mut rt) = bar((0, 0));
        for n in 0..3 {
            change(&hub, |x| {
                x.cpu.remove(0);
                x.cpu.push(if n % 2 == 0 { 0.95 } else { 0.05 });
                (x.memory, x.down, x.volume, x.time) = (0.05 + n as f32 * 0.4, 7 * 10u64.pow(2 + n * 2), Some((100 * n % 101, n == 1)), format!("15:4{n}"));
                x.windows[0].title = "a".repeat(5 + 20 * n as usize);
            });
            assert_eq!(roll(&mut rt, "").len(), 1);
        }
    }

    #[test]
    fn windows_can_turn_it_off() {
        let (hub, mut rt) = bar((0, 0));
        rt.set_system_reduced_motion(true);
        roll(&mut rt, "");
        change(&hub, |x| focus(x, "3"));
        rt.frame(film::STEP);
        assert_eq!(at(&rt, "space-focus"), at(&rt, "space-3"));
    }

    #[test]
    fn numbers_let_a_glide_finish() {
        let (hub, mut rt) = bar((0, 0));
        let from = at(&rt, "space-focus").unwrap()[0];
        change(&hub, |x| focus(x, "3"));
        rt.frame(film::STEP);
        rt.frame(film::STEP);
        change(&hub, |x| x.memory = 0.1);
        let x: Vec<f32> = roll(&mut rt, "space-focus").iter().map(|r| r.unwrap()[0]).collect();
        glides(&x, from, from + CELL.0);
    }

    #[test]
    fn it_tells_about_a_new_version() {
        let (hub, mut rt) = bar((0, 0));
        assert_eq!(at(&rt, "update"), None);
        let clock = at(&rt, "clock");
        change(&hub, |x| x.update = Some("0.10.0".into()));
        roll(&mut rt, "");
        assert!(at(&rt, "update").is_some());
        // Nothing beside the title makes room for it
        assert_eq!(at(&rt, "clock"), clock);
    }

    #[test]
    fn it_tells_who_uses_the_microphone_and_the_camera() {
        // Also with the island turned off
        let (hub, mut rt) = bar((0, 0));
        crate::settings::change(|s| (s.island, s.text) = (false, crate::settings::TEXT.1));
        roll(&mut rt, "");
        assert_eq!(at(&rt, "privacy"), None);
        privacy::pretend(&hub, false, true);
        roll(&mut rt, "");
        let r = at(&rt, "privacy").unwrap();
        assert!(at(&rt, "clock").map(|c| c[0] + c[2]).unwrap() <= r[0] && r[0] + r[2] < at(&rt, "taskbar").unwrap()[0], "{r:?}");
        assert!(at(&rt, "privacy-camera").is_some());
        // A click on the microphone mutes it, and another one opens it
        let r = at(&rt, "privacy-mic").unwrap();
        for muted in [2, 0] {
            rt.pointer_move(r[0] + 5.0, r[1] + 5.0);
            rt.pointer_down(r[0] + 5.0, r[1] + 5.0);
            rt.frame(film::STEP);
            rt.pointer_up(r[0] + 5.0, r[1] + 5.0);
            roll(&mut rt, "");
            assert_eq!(privacy::now().mics, (2, muted));
        }
        crate::settings::change(|s| s.privacy = false);
        hub.restyle();
        roll(&mut rt, "");
        assert_eq!(at(&rt, "privacy"), None);
        // Mute, the sign stays, or nobody would know why
        privacy::toggle();
        hub.restyle();
        roll(&mut rt, "");
        assert!(at(&rt, "privacy-mic").is_some() && at(&rt, "privacy-camera").is_none());
        privacy::toggle();
        hub.restyle();
        roll(&mut rt, "");
        assert_eq!(at(&rt, "privacy"), None);
    }

    #[test]
    fn it_tells_when_there_is_no_internet() {
        let (hub, mut rt) = bar((0, 0));
        change(&hub, |x| x.net.level = Level::Local);
        roll(&mut rt, "");
        assert!(at(&rt, "trouble").is_some() && at(&rt, "net").is_some());
        change(&hub, |x| x.net.level = Level::Internet);
        roll(&mut rt, "");
        assert_eq!(at(&rt, "trouble"), None);
    }

    #[test]
    fn the_internet_and_the_volume_share_an_island() {
        let (hub, mut rt) = bar((0, 0));
        let sides = |rt: &Runtime<Bar>| ["pair", "net", "volume"].map(|k| at(rt, k).map(|r| (r[0], r[0] + r[2])));
        let [Some(pair), Some(net), Some(volume)] = sides(&rt) else { panic!() };
        assert!(pair.0 < net.0 && net.1 < volume.0 && volume.1 < pair.1, "{pair:?} {net:?} {volume:?}");
        // Whatever the number is, nothing moves
        for volume in [Some((0, false)), Some((100, false)), Some((40, true))] {
            change(&hub, |x| x.volume = volume);
            roll(&mut rt, "");
            assert_eq!(sides(&rt)[0], Some(pair));
        }
        // Nor when the internet gets worse, or stops
        for (wait, lost) in [(8, 0), (999, 20), (1500, 100)] {
            change(&hub, |x| x.quality = Some(crate::quality::Quality { wait, shake: 0, lost }));
            roll(&mut rt, "");
            assert_eq!(sides(&rt)[0], Some(pair));
        }
        // A computer without sound still has its internet
        change(&hub, |x| x.volume = None);
        roll(&mut rt, "");
        assert!(sides(&rt)[1].is_some() && sides(&rt)[2].is_none());
    }

    #[test]
    fn other_monitors_stay_still() {
        let (hub, mut rt) = bar((1920, 0));
        change(&hub, |x| focus(x, "3"));
        assert_eq!(roll(&mut rt, "").len(), 1);
    }

    #[test]
    fn the_clock_is_in_the_middle() {
        let (hub, mut rt) = bar((0, 0));
        let middle = |rt: &Runtime<Bar>| at(rt, "clock").map(|r| r[0] + r[2] / 2.0).unwrap();
        assert!((middle(&rt) - 600.0).abs() < 1.0, "{}", middle(&rt));
        let (clock, numbers) = (at(&rt, "clock").unwrap(), at(&rt, "numbers").unwrap());
        // The font of the computer, when it has it, is a hair wider than ours. The sides of the clock are empty
        assert!(clock[0] + clock[2] <= numbers[0] + 1.0, "{clock:?} {numbers:?}");
        change(&hub, |x| {
            x.wm = None;
            x.windows[0].title = "A very long title ".repeat(20);
        });
        roll(&mut rt, "");
        assert!((middle(&rt) - 600.0).abs() < 1.0, "{}", middle(&rt));
    }

    /// The music only takes the left side of the island
    #[test]
    fn the_island_does_not_push_what_is_at_the_right() {
        let hub = Arc::new(Hub::default());
        hub.publish(crate::demo());
        let state = Bar { hub: hub.clone(), monitor: (0, 0), flow: Flow::default(), spot: None, panel: None, bunny: Some(Bunny::new(7)), gauges: Default::default(), logo: Default::default(), snap: hub.snap(), seen: hub.version() };
        let spec = AppSpec::<Bar> { poll: Some(poll), ..AppSpec::without_init("bar", (1920.0, BAR), view) };
        let mut rt = App::new(spec).with_state(state).headless_runtime((1920.0, BAR), Env::default());
        roll(&mut rt, "");
        let all = |rt: &Runtime<Bar>| ["bunny", "numbers", "pair"].map(|k| at(rt, k).unwrap());
        let old = all(&rt);
        hub.widen(680.0);
        roll(&mut rt, "");
        assert_eq!(all(&rt), old);
        assert!((at(&rt, "clock").map(|r| r[0] + r[2] / 2.0).unwrap() - 960.0).abs() < 1.0);
    }

    #[test]
    fn the_settings_hide_what_is_not_wanted() {
        let (hub, mut rt) = bar((0, 0));
        rt.state.bunny = Some(Bunny::new(7));
        let shown = |rt: &Runtime<Bar>| (at(rt, "bunny").is_some(), at(rt, "numbers").unwrap()[2] > 300.0);
        rt.update(|_, _| {});
        roll(&mut rt, "");
        assert_eq!(shown(&rt), (true, true));
        crate::settings::change(|s| (s.bunny, s.numbers) = (false, false));
        hub.restyle();
        roll(&mut rt, "");
        assert_eq!(shown(&rt), (false, false));
    }

    #[test]
    fn the_mouse_calls_the_bunny_and_pets_it() {
        let (hub, _) = bar((0, 0));
        let state = Bar { hub: hub.clone(), monitor: (0, 0), flow: Flow::default(), spot: None, panel: None, bunny: Some(Bunny::new(7)), gauges: Default::default(), logo: Default::default(), snap: hub.snap(), seen: hub.version() };
        let spec = AppSpec::<Bar> { poll: Some(poll), ..AppSpec::without_init("bar", (1920.0, BAR), view) };
        let mut rt = App::new(spec).with_state(state).headless_runtime((1920.0, BAR), Env::default());
        rt.frame(film::STEP);
        let home = at(&rt, "bunny").unwrap();
        assert!(home[0] > at(&rt, "clock").map(|c| c[0] + c[2]).unwrap() && home[0] + home[2] <= at(&rt, "numbers").unwrap()[0], "{home:?}");
        let run = |rt: &mut Runtime<Bar>, seconds: f64| {
            let mut top: f32 = 0.0;
            for _ in 0..(seconds / film::STEP) as usize {
                rt.frame(film::STEP);
                top = top.max(rt.state.bunny.as_ref().unwrap().pose().height);
            }
            (rt.state.bunny.as_ref().unwrap().pose().x, top)
        };
        rt.pointer_move(home[0] + 40.0, 16.0);
        let (x, _) = run(&mut rt, 4.5);
        assert!((x - 40.0).abs() < 40.0, "it is at {x}");
        rt.pointer_down(home[0] + 40.0, 16.0);
        rt.frame(film::STEP);
        rt.pointer_up(home[0] + 40.0, 16.0);
        assert!(run(&mut rt, 0.9).1 > 0.3, "it did not jump");
    }

    #[test]
    fn the_bunny_leaves_things_behind_and_goes_home() {
        let (hub, mut rt) = bar((0, 0));
        rt.state.bunny = Some(Bunny::new(7));
        pet::change(|p| p.mess = vec![200]);
        hub.restyle();
        roll(&mut rt, "");
        let r = at(&rt, "mess-200").unwrap();
        let (x, y) = (r[0] + 9.0, r[1] + 9.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.frame(film::STEP);
        rt.pointer_up(x, y);
        (0..20).for_each(|_| { rt.frame(film::STEP); });
        assert!(at(&rt, "mess-200").is_none() && pet::now().mess.is_empty());
        // At home it is not in the bar, but its place stays
        let wide = at(&rt, "bunny").unwrap()[2];
        for home in [true, false] {
            pet::change(|p| p.home = home);
            hub.restyle();
            (0..20).for_each(|_| { rt.frame(film::STEP); });
            assert_eq!(rt.state.snap.pet.home, home);
            assert_eq!(at(&rt, "bunny").unwrap()[2], wide);
        }
        assert!(rt.state.bunny.as_ref().unwrap().pose().love >= 1.0, "it is glad to be back");
    }

    #[test]
    fn rates_are_short() {
        assert_eq!([0, 999, 12_345, 1_250_000].map(super::rate), ["0K", "0K", "12K", "1.2M"]);
    }
}
