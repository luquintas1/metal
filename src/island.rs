//! The island: the clock of the bar, that grows when there is something to tell. Closed it is a
//! part of the bar, with the music and the timer beside the clock. With the mouse over it, it
//! comes down with the player, the calendar and the timer.
//!
//! Its window has always the size of the open one, as changing it in each frame would shake. What
//! is not the island is cut out of the window (`fit`), so the clicks there go to what is below.
use crate::lang::{self, tr};
use crate::hub::{Hub, Snap};
use crate::live::{Live, Notice, State};
use crate::look::*;
use crate::media::{Order, Track};
use crate::metal::{Flow, rippled};
use crate::timer::{self, Timer};
use crate::verses::{self, Verses};
use crate::{dock, frost, panel, sys};
use rune::{Cx, El, Icon, SurfaceFit, Tx, Waker, WheelEvent, WindowHandle, col, el, icon, row};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// Open, with the part that is over the bar
pub const OPEN: (f32, f32) = (572.0, BAR + 226.0);
/// Of the window: the music needs more to the sides than the open one, and its lyrics more below
pub const WINDOW: (f32, f32) = (SONG, OPEN.1 + verses::TALL);
/// Closed: only the clock, with the music or the timer, and with news
const CLOCK: f32 = 208.0;
/// With a timer
const BUSY: f32 = 348.0;
const NEWS: f32 = 452.0;
const SONG: f32 = 680.0;

/// Seconds with the mouse over it before it opens, so going through the bar does not open it, and
/// after the mouse leaves
const DWELL: f64 = 0.14;
const LEAVE: f64 = 0.30;
/// Until everything has stopped moving
const SETTLE: f64 = 0.35;

/// Minutes
const PRESETS: [u64; 5] = [5, 10, 15, 25, 50];

pub struct Island {
    pub hub: Arc<Hub>,
    pub live: Arc<Live>,
    pub flow: Flow,
    pub window: Arc<OnceLock<WindowHandle>>,
    pub scale: f64,
    /// Of the monitor, in points
    pub screen: f32,
    pub snap: Arc<Snap>,
    pub now: State,
    pub seen: (u64, u64),
    pub inside: bool,
    pub open: bool,
    /// When it opens or closes, if the mouse stays where it is
    pub due: Option<f64>,
    /// When the window can be cut to its new size. The first time is as soon as there is a window
    pub settled: Option<f64>,
    /// Months from this one
    pub month: i32,
    /// Where the slider of the music is while it is dragged
    pub seek: Option<f32>,
    pub verses: Verses,
    /// The seconds that were drawn, of the music and of the timer
    pub seconds: (u64, u64),
}

impl Island {
    pub fn new(hub: Arc<Hub>, live: Arc<Live>, flow: Flow, scale: f64, screen: u32) -> Self {
        let snap = hub.snap();
        Island {
            now: live.state(), hub, live, flow, window: Default::default(), scale, screen: (screen as f64 / scale) as f32, snap, seen: (0, 0), inside: false, open: false,
            due: None, settled: Some(0.0), month: 0, seek: None, verses: Verses::default(), seconds: (0, 0),
        }
    }

    fn size(&self) -> (f32, f32) {
        match (self.snap.settings.island, self.open) {
            (false, _) => (0.0, 0.0),
            (_, true) => (OPEN.0, OPEN.1 + self.verses.tall),
            _ => (width(&self.now), BAR),
        }
    }

    fn playing(&self) -> Option<&Track> {
        self.now.track.as_ref().filter(|t| t.playing)
    }
}

/// Of the closed one. The bar leaves this much free
pub fn width(s: &State) -> f32 {
    match s.notice {
        Some((Notice::Track, _)) if s.track.is_some() => SONG,
        Some((Notice::Volume(..) | Notice::Timer(_), _)) => NEWS,
        _ if s.track.as_ref().is_some_and(|t| t.playing) => SONG,
        _ if s.timer.is_some() => BUSY,
        _ => CLOCK,
    }
}

pub fn setup(s: &mut Island, waker: Waker) {
    s.live.listen(waker.clone());
    s.live.lyrics.listen(waker.clone());
    s.hub.listen(waker);
}

/// How wide its right side needs it to be. The music is only at the left, and what is in the bar at
/// the other side, like the bunny, does not have to hide for it
fn right(s: &Island) -> f32 {
    let w = s.size().0;
    match s.playing() {
        Some(_) if !s.open && s.now.notice.is_none() => w.min(if s.now.timer.is_some() { BUSY } else { CLOCK }),
        _ => w,
    }
}

/// Cuts the window to this size, in the middle of its top, with `r` as the width that counts for its
/// right side. False if there is no window yet
fn fit(s: &Island, (w, h): (f32, f32), r: f32) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
    let px = |points: f32| (points as f64 * s.scale).round() as i32;
    let (left, right) = (px((WINDOW.0 - w) / 2.0), px((WINDOW.0 + r) / 2.0));
    let Some(window) = s.window.get() else { return false };
    let _ = window.with_raw_handle(|h_| {
        if let rune::raw_window_handle::RawWindowHandle::Win32(raw) = h_.as_raw() {
            // Windows owns the region from here
            unsafe { SetWindowRgn(HWND(raw.hwnd.get() as _), CreateRectRgn(left, 0, right, px(h)), false) };
        }
    });
    true
}

/// Until the next second of what is counting
fn next_second(s: &Island, now: Instant) -> Option<Duration> {
    let part = |d: Duration| d.subsec_nanos() as f64 / 1e9;
    let music = s.playing().map(|t| (1.0 - part(t.now(now))) / t.rate.clamp(0.25, 16.0));
    // This one goes down
    let timer = s.now.timer.filter(|t| t.ends().is_some()).map(|t| part(t.left(now)));
    music.into_iter().chain(timer).reduce(f64::min).map(|s| Duration::from_secs_f64(s.max(0.0) + 0.01))
}

pub fn poll(s: &mut Island, clock: f64, tx: &mut Tx) -> bool {
    let (before, side) = (s.size(), right(s));
    if s.due.is_some_and(|d| clock >= d) {
        s.due = None;
        turn(s, s.inside);
    }
    let seen = (s.live.version(), s.hub.version());
    let mut draw = false;
    if seen.0 != s.seen.0 {
        s.now = s.live.state();
        draw = true;
    }
    if seen.1 != s.seen.1 {
        let old = std::mem::replace(&mut s.snap, s.hub.snap());
        // The other numbers change every second, and are not here
        draw |= (&old.date, &old.time, old.settings) != (&s.snap.date, &s.snap.time, s.snap.settings);
    }
    s.seen = seen;
    let verse = verses::poll(s, clock, tx);

    let size = s.size();
    if size != before {
        s.flow.stir();
        animate(tx);
        // It moves between these two
        let wide = size.0.max(before.0);
        fit(s, (wide, size.1.max(before.1)), wide);
        s.settled = Some(clock + SETTLE);
    } else {
        // Only numbers, that would keep the graphics card awake
        if verse { verses::glide(tx) } else { tx.instant() }
        if right(s) != side {
            s.settled = Some(clock);
        }
    }
    if s.settled.is_some_and(|d| clock >= d) {
        // Without a screen there is never a window
        s.settled = (!fit(s, size, right(s)) && !rune::is_headless()).then_some(clock + 0.05);
    }
    for due in s.due.into_iter().chain(s.settled) {
        tx.wake_at(due);
    }
    let now = Instant::now();
    if let Some(wait) = next_second(s, now).filter(|_| s.snap.settings.island) {
        tx.wake_after(wait);
        // It also comes here in each frame of what moves
        let seconds = (s.playing().map_or(0, |t| t.now(now).as_secs()), s.now.timer.map_or(0, |t| t.left(now).as_secs()));
        draw |= std::mem::replace(&mut s.seconds, seconds) != seconds;
    }
    draw || verse || size != before
}

fn turn(s: &mut Island, open: bool) {
    if open && !s.open {
        s.month = 0;
        s.live.dismiss();
    }
    s.open = open;
    s.seek = None;
}

fn hover(s: &mut Island, on: bool, tx: &mut Tx) {
    s.flow.hold(on);
    s.inside = on;
    s.due = (on != s.open).then(|| tx.clock() + if on { DWELL } else { LEAVE });
    if let Some(due) = s.due {
        tx.wake_at(due);
    }
}

fn picture(t: &Track, size: f32, round: f32) -> El {
    let out = el().size(size, size).clip_rounded(round).fill(raised()).center();
    match &t.art {
        Some(image) => out.child(at_once(el().key("art")).size(size, size).pixels_fit(image.pixels(), SurfaceFit::Fill)),
        None => out.child(at_once(t_("♪", if size > 40.0 { LARGE } else { SMALL }, accent()))),
    }
}

/// `t` is the track in most of this file
fn t_(s: impl Into<String>, font: rune::TextStyle, color: rune::Color) -> El {
    t(s, font, color)
}

/// A line that is filled up to `share`
fn level(width: f32, share: f32, fill: El) -> El {
    el().w(width).h(4.0).radius(2.0).fill(line()).child(fill.absolute(0.0, 0.0).w((width * share.clamp(0.0, 1.0)).max(0.0)).h(4.0).radius(2.0))
}

/// Its picture, how far it is and its name. The name is the last, so nothing moves with it
fn song(t: &Track, now: Instant) -> El {
    // Only what has a width of its own cuts what is in it
    row().w_full().min_w(0.0).justify_end().gap(8.0).center_y().child(picture(t, 20.0, 5.0).key("song-art")).child(t_(timer::show_down(t.now(now)), BODY, faint()).key("song-time"))
        .child(t_(t.title.clone(), BODY, ink()).key("song-name").min_w(0.0).truncate())
}

/// What is at each side of the clock
fn wings(s: &Island, now: Instant) -> (Option<El>, Option<El>) {
    // With it open all of this is below, and larger
    if s.open {
        return (None, None);
    }
    let notice = s.now.notice.map(|n| n.0);
    let words = |text: String, color| t_(text, BODY, color).min_w(0.0).truncate();
    match (notice, &s.now.track) {
        (Some(Notice::Volume(volume, muted)), _) => {
            let value = if muted { tr("mudo", "muted").into() } else { format!("{volume}%") };
            let fill = el().fill(if muted { faint() } else { accent() });
            let left = row().gap(8.0).child(t_("vol", BODY, faint())).child(t_(value, BODY, ink()));
            return (Some(left), Some(level(96.0, volume as f32 / 100.0, fill)));
        }
        (Some(Notice::Timer(total)), _) => {
            let left = row().gap(8.0).center_y().child(icon(&TIMER, 14.0).color(accent())).child(t_(tr("acabou", "time's up"), STRONG, accent()));
            return (Some(left), Some(t_(timer::show(total), STRONG, ink())));
        }
        (Some(Notice::Track), Some(track)) => {
            return (Some(song(track, now)), Some(row().w_full().min_w(0.0).child(words(track.artist.clone(), muted()).key("song-artist"))));
        }
        _ => {}
    }
    let track = s.playing();
    let timer = s.now.timer.map(|t| t_(timer::show(t.left(now)), BODY, if t.ends().is_some() { accent() } else { faint() }));
    let left = match (track, &timer) {
        (Some(track), _) => Some(song(track, now)),
        (None, Some(_)) => Some(icon(&TIMER, 14.0).color(accent())),
        _ => None,
    };
    (left, timer)
}

/// It fades with the island, and its numbers change without moving
fn wing(e: El) -> El {
    fades(row().min_w(0.0).center_y().child(e.instant_changes()))
}

/// Over the bar. Its clock is right over the one of the bar, and does not move when it opens
fn head(s: &Island, now: Instant) -> El {
    let clock = crate::gauge::clock(&s.snap);
    let side = |key: &'static str| row().key(key).w(0.0).grow(1.0).min_w(0.0).h_full().center_y();
    let (left, right) = wings(s, now);
    // The music is beside the clock, however short its name is
    let near = s.playing().is_some() && !matches!(s.now.notice, Some((Notice::Volume(..) | Notice::Timer(_), _)));
    let last = if near { side("right") } else { side("right").justify_end() };
    row().key("head").w_full().h(BAR).center_y()
        .on_press(|s: &mut Island, tx: &mut Tx| {
            // Who clicks doesn't want to wait
            s.due = Some(tx.clock());
            s.inside = true;
            tx.request_poll();
        })
        .child(side("left").children(left.map(|e| if near { wing(e.pl(10.0)).w_full() } else { wing(e.ml(10.0)) }))).child(clock).child(last.children(right.map(|e| if near { wing(e.pr(10.0)).w_full() } else { wing(e.mr(10.0)) })))
}

fn button(key: &'static str, name: &'static str, sign: &'static Icon, size: f32, on: bool, press: impl Fn(&mut Island) + 'static) -> El {
    let out = el().key(key).role("button").label(name).size(30.0, 28.0).radius(radius() * 0.5).center();
    if !on {
        return out.child(icon(sign, size).color(line()));
    }
    out.hover_fill(raised()).press_scale(0.92).on_press(move |s: &mut Island| press(s)).child(icon(sign, size).color(ink()))
}

/// Goes to the window of the program that is playing
fn go(s: &mut Island) {
    let Some(track) = &s.now.track else { return };
    let file = |exe: &str| std::path::Path::new(exe).file_name().is_some_and(|f| f.eq_ignore_ascii_case(&track.app));
    let snap = s.hub.snap();
    if let Some(w) = snap.windows.iter().find(|w| w.app_id.eq_ignore_ascii_case(&track.app) || file(&w.exe)) {
        dock::go(&snap, w.handle);
    }
}

fn player(s: &Island, now: Instant) -> El {
    let out = col().key("player").w(0.0).grow(1.0).min_w(0.0).h_full();
    let Some(track) = &s.now.track else {
        return out.center().gap(6.0).child(t_(tr("nada tocando", "nothing playing"), BODY, muted())).child(t_(tr("/yt no spotlight toca um vídeo", "/yt in the spotlight plays a video"), SMALL, faint()));
    };
    let share = s.seek.unwrap_or_else(|| track.share(now));
    let known = !track.length.is_zero();
    let at = if s.seek.is_some() { track.length.mul_f32(share) } else { track.now(now) };
    let art = el().key("art-button").role("button").label(tr("Ir para o programa", "Go to the program")).press_scale(0.96).on_press(go).child(picture(track, 78.0, radius() * 0.6));
    let words = col().w(0.0).grow(1.0).min_w(0.0).gap(4.0)
        .child(t_(track.title.clone(), STRONG, ink()).w_full().truncate())
        .child(t_(track.artist.clone(), SMALL, accent()).w_full().truncate());
    let line = if known && track.can_seek {
        let length = track.length;
        panel::slider("music", tr("Posição da música", "Position in the song"), share, !track.playing, el().fill(if track.playing { accent() } else { faint() }), move |s: &mut Island, share, done| {
            s.seek = (!done).then_some(share);
            if done {
                s.live.order(Order::Seek(length.mul_f32(share)));
            }
        })
    } else {
        row().h(20.0).w_full().center_y().child(level(300.0, if known { share } else { 0.0 }, el().fill(accent())).w_full())
    };
    let end = if known { timer::show_down(track.length) } else { tr("ao vivo", "live").into() };
    let play = if track.playing { (tr("Pausar", "Pause"), &PAUSE) } else { (tr("Tocar", "Play"), &PLAY) };
    let keys = row().gap(6.0)
        .child(button("back", tr("Anterior", "Previous"), &BACK, 15.0, track.can_back, |s| s.live.order(Order::Back)))
        .child(button("play", play.0, play.1, 17.0, true, |s| s.live.order(Order::Toggle)))
        .child(button("next", tr("Próxima", "Next"), &NEXT, 15.0, track.can_next, |s| s.live.order(Order::Next)));
    out.justify_between()
        .child(row().w_full().gap(14.0).center_y().child(art).child(words).children(verses::button(s)))
        .child(line)
        .child(row().w_full().center_y().child(t_(timer::show_down(at), SMALL, faint()).w(60.0))
            .child(row().w(0.0).grow(1.0).justify_center().child(keys))
            .child(row().w(60.0).justify_end().child(t_(end, SMALL, faint()))))
}

/// The days of a month in weeks that start on Sunday, as in Brazil and in the United States, with zeros where it has none. `month` counts
/// from January of the year 0
fn weeks(month: i32) -> Vec<[u32; 7]> {
    let first = days(month);
    let count = (days(month + 1) - first) as usize;
    let before = (first + 4).rem_euclid(7) as usize; // 1970 started on a Thursday
    let mut out = vec![[0; 7]; (before + count).div_ceil(7)];
    for day in 0..count {
        out[(before + day) / 7][(before + day) % 7] = day as u32 + 1;
    }
    out
}

/// From 1970 to the first day of a month
fn days(month: i32) -> i32 {
    // Years that start in March have the odd day at their end
    let (year, month) = ((month - 2).div_euclid(12), (month - 2).rem_euclid(12));
    365 * year + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + (153 * month + 2) / 5 - 719_468
}

const DAY: (f32, f32) = (28.0, 19.0);

fn calendar(s: &Island) -> El {
    let (year, month, today) = sys::today();
    let shown = year * 12 + month - 1 + s.month;
    let turn = |key: &'static str, name: &'static str, sign: &'static str, by: i32| {
        el().key(key).role("button").label(name).size(22.0, 20.0).radius(radius() * 0.4).center().hover_fill(raised())
            .on_press(move |s: &mut Island| s.month = (s.month + by).clamp(-1200, 1200)).child(t_(sign, BODY, muted()))
    };
    let name = format!("{} {}", lang::month(shown.rem_euclid(12) as usize), shown.div_euclid(12));
    let title = row().w_full().h(22.0).pl(8.0).center_y()
        .child(t_(name, STRONG, ink()).grow(1.0)).child(turn("month-back", tr("Mês anterior", "Previous month"), "‹", -1)).child(turn("month-next", tr("Próximo mês", "Next month"), "›", 1));
    let cell = |text: String, color| el().size(DAY.0, DAY.1).center().child(t_(text, SMALL, color));
    let mut out = col().key("calendar").w(DAY.0 * 7.0).h_full()
        .on_wheel(|s: &mut Island, e: WheelEvent, _: &mut Tx| {
            if e.dy != 0.0 {
                s.month = (s.month + if e.dy > 0.0 { -1 } else { 1 }).clamp(-1200, 1200);
            }
            true
        })
        .child(title)
        .child(row().children(if lang::english() { ["S", "M", "T", "W", "T", "F", "S"] } else { ["d", "s", "t", "q", "q", "s", "s"] }.map(|d| cell(d.into(), faint()))));
    for week in weeks(shown) {
        out = out.child(row().children(week.iter().enumerate().map(|(i, &d)| match d {
            0 => cell(String::new(), faint()),
            d if s.month == 0 && d as i32 == today => el().key("today").size(DAY.0, DAY.1).center().child(el().size(24.0, 18.0).radius(radius() * 0.4).center().fill(accent()).child(t_(d.to_string(), SMALL, bg()))),
            d => cell(d.to_string(), if i == 0 || i == 6 { faint() } else { muted() }),
        })));
    }
    out
}

fn chip(key: String, name: String, text: String, press: impl Fn(&mut Island) + 'static) -> El {
    el().key(key).role("button").label(name).h(24.0).px(10.0).radius(radius() * 0.5).center().fill(raised()).press_scale(0.94)
        .on_press(move |s: &mut Island| press(s)).child(t_(text, SMALL, ink()))
}

fn counting(timer: &Timer, now: Instant) -> Vec<El> {
    let (left, runs) = (timer.left(now), timer.ends().is_some());
    let share = 1.0 - left.as_secs_f32() / timer.total.as_secs_f32().max(1.0);
    let (name, sign) = if runs { (tr("Pausar o timer", "Pause the timer"), &PAUSE) } else { (tr("Continuar o timer", "Resume the timer"), &PLAY) };
    vec![
        t_(timer::show(left), LARGE, if runs { ink() } else { faint() }).min_w(76.0),
        level(200.0, share, el().fill(if runs { accent() } else { faint() })),
        el().grow(1.0),
        button("timer-toggle", name, sign, 15.0, true, |s| s.live.change(|s| if let Some(t) = &mut s.timer { t.toggle(Instant::now()) })),
        chip("timer-more".into(), tr("Mais um minuto", "One more minute").into(), "+1 min".into(), |s| s.live.change(|s| if let Some(t) = &mut s.timer { t.add(Duration::from_secs(60)) })),
        button("timer-stop", tr("Parar o timer", "Stop the timer"), &CLOSE, 13.0, true, |s| s.live.start_timer(Duration::ZERO)),
    ]
}

fn timers(s: &Island, now: Instant) -> El {
    let out = row().key("timers").w_full().h(46.0).gap(10.0).center_y().child(icon(&TIMER, 16.0).color(accent()));
    match &s.now.timer {
        Some(timer) => out.children(counting(timer, now)),
        None => out.child(t_("timer", BODY, muted()).grow(1.0)).children(PRESETS.map(|m| {
            chip(format!("timer-{m}"), tr!("Timer de {m} minutos", "{m} minute timer"), format!("{m} min"), move |s| s.live.start_timer(Duration::from_secs(m * 60)))
        })),
    }
}

/// What comes down from the bar
fn body(s: &Island, now: Instant) -> El {
    let top = row().w_full().h(162.0).gap(18.0)
        .child(player(s, now)).child(el().w(1.0).h_full().fill(line())).child(calendar(s));
    col().key("body").absolute(0.0, BAR).size(OPEN.0, s.size().1 - BAR).pt(12.0).px(18.0)
        .child(top).child(el().h(5.0)).child(rule()).child(timers(s, now)).children(verses::view(s))
}

pub fn view(s: &Island, _: &mut Cx<Island>) -> El {
    let now = Instant::now();
    let (w, h) = s.size();
    let root = el().w_full().h_full();
    if w == 0.0 {
        return root;
    }
    let round = if s.open { radius() } else { 0.0 };
    let mut island = at_once(el().key("island")).absolute((WINDOW.0 - w) / 2.0, 0.0).size(w, h).clip_corners([0.0, 0.0, round, round]).fill(bg())
        .on_hover_change(hover);
    // The body has always its whole width, and stays in the middle while the island grows. This is
    // there also when it is closed: only what was already there glides together with the island
    let middle = el().key("middle").absolute((w - OPEN.0) / 2.0, 0.0).size(OPEN.0, OPEN.1);
    island = island.child(middle.children(s.open.then(|| fades(body(s, now)))));
    if s.open {
        // Only what is below the bar has an edge. It starts far above, so its top is never seen
        let edge = el().key("edge").pin(Some(0.0), Some(BAR), Some(0.0), Some(0.0)).clip_corners([0.0, 0.0, round, round])
            .child(rippled(2.0, 420.0).pin(Some(0.0), Some(-60.0), Some(0.0), Some(0.0)).radius(round));
        island = island.child(fades(edge));
    }
    // In the glass theme the bar has a light, and this is the piece of it that is behind the island
    let light = frost::light((s.screen, BAR)).map(|l| el().absolute((w - s.screen) / 2.0, 0.0).size(s.screen, BAR).child(l));
    root.child(island.children(light).child(head(s, now)))
}

#[cfg(debug_assertions)]
pub fn pretend(s: &mut Island, playing: bool, timer: bool, notice: Option<Notice>) {
    let now = Instant::now();
    s.now.track = playing.then(|| Track {
        title: "One More Hour".into(), artist: "Tame Impala".into(), album: String::new(), app: String::new(), playing: true, position: Duration::from_secs(60), at: now, rate: 1.0,
        length: Duration::from_secs(433), can_seek: true, can_next: true, can_back: true, art: None, told: (0, 0),
    });
    s.now.timer = timer.then(|| Timer::new(Duration::from_secs(595), now));
    s.now.notice = notice.map(|n| (n, now + Duration::from_secs(60)));
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::look::film::{STEP, at, glides, roll};
    use rune::{App, AppSpec, Env, Runtime};

    const MIDDLE: f32 = WINDOW.0 / 2.0;

    pub fn island() -> Runtime<Island> {
        let hub = Arc::new(Hub::default());
        hub.publish(crate::demo());
        let live = Arc::new(Live::new(hub.clone()));
        let spec = AppSpec::<Island> { poll: Some(poll), ..AppSpec::without_init("island", WINDOW, view) };
        let state = Island::new(hub, live, Flow::default(), 1.0, 1920);
        let mut rt = App::new(spec).with_state(state).headless_runtime(WINDOW, Env::default());
        roll(&mut rt, "");
        rt
    }

    pub fn wait(rt: &mut Runtime<Island>, seconds: f64) {
        (0..(seconds / STEP) as usize).for_each(|_| { rt.frame(STEP); });
    }

    pub fn track(playing: bool) -> Option<Track> {
        Some(Track {
            title: "A song".into(), artist: "Someone".into(), album: String::new(), app: String::new(), playing, position: Duration::from_secs(30), at: Instant::now(), rate: 1.0,
            length: Duration::from_secs(100), can_seek: true, can_next: true, can_back: false, art: None, told: (0, 0),
        })
    }

    pub fn click(rt: &mut Runtime<Island>, key: &str, share: f32) {
        let r = at(rt, key).unwrap_or_else(|| panic!("no {key}"));
        let (x, y) = (r[0] + r[2] * share, r[1] + r[3] / 2.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.frame(STEP);
        rt.pointer_up(x, y);
        rt.frame(STEP);
    }

    #[test]
    fn the_mouse_has_to_stay_to_open_it() {
        let mut rt = island();
        rt.pointer_move(MIDDLE, 10.0);
        wait(&mut rt, 0.08);
        rt.pointer_leave();
        wait(&mut rt, 0.5);
        assert!(!rt.state.open);
        rt.pointer_move(MIDDLE, 10.0);
        wait(&mut rt, 0.6);
        assert_eq!(at(&rt, "island").unwrap(), [(WINDOW.0 - OPEN.0) / 2.0, 0.0, OPEN.0, OPEN.1]);
        // Out and back at once
        rt.pointer_leave();
        wait(&mut rt, 0.1);
        rt.pointer_move(MIDDLE, 200.0);
        wait(&mut rt, 0.6);
        assert!(rt.state.open);
        rt.pointer_leave();
        wait(&mut rt, 0.9);
        assert_eq!(at(&rt, "island").unwrap(), [(WINDOW.0 - CLOCK) / 2.0, 0.0, CLOCK, BAR]);
    }

    #[test]
    fn it_grows_around_a_still_clock() {
        let mut rt = island();
        let clock = at(&rt, "clock").unwrap();
        assert!((clock[0] + clock[2] / 2.0 - MIDDLE).abs() < 0.6, "{clock:?}");
        rt.update(|s, _| s.live.play(track(true)));
        let wide: Vec<f32> = roll(&mut rt, "island").iter().map(|r| r.unwrap()[2]).collect();
        glides(&wide, CLOCK, SONG);
        rt.update(|s, tx| (s.inside, s.due) = (true, Some(tx.clock())));
        let mut tall = vec![];
        for _ in 0..20 {
            rt.frame(STEP);
            tall.push(at(&rt, "island").unwrap()[3]);
            let now = at(&rt, "clock").unwrap();
            assert!((now[0] - clock[0]).abs() < 0.6 && now[1] == clock[1], "{now:?} {clock:?}");
            // Nor does what comes down
            let days = at(&rt, "calendar").unwrap()[0];
            assert!((days - (MIDDLE + OPEN.0 / 2.0 - 18.0 - 7.0 * DAY.0)).abs() < 0.6, "{days}");
        }
        glides(&tall, BAR, OPEN.1);
        // All of it is inside
        for key in ["player", "calendar", "timers"] {
            let r = at(&rt, key).unwrap();
            assert!(r[0] >= MIDDLE - OPEN.0 / 2.0 && r[1] >= BAR && r[0] + r[2] <= MIDDLE + OPEN.0 / 2.0 && r[1] + r[3] <= OPEN.1, "{key} {r:?}");
        }
    }

    #[test]
    fn the_bar_makes_room() {
        let mut rt = island();
        let mut room = |f: fn(&mut State)| {
            rt.update(|s, _| s.live.change(f));
            roll(&mut rt, "");
            (rt.state.hub.snap().island, at(&rt, "island").unwrap()[2])
        };
        assert_eq!(room(|_| {}), (CLOCK, CLOCK));
        assert_eq!(room(|s| s.track = track(false)), (CLOCK, CLOCK));
        assert_eq!(room(|s| s.track = track(true)), (SONG, SONG));
        assert_eq!(room(|s| (s.track, s.timer) = (None, Some(Timer::new(Duration::from_secs(60), Instant::now())))), (BUSY, BUSY));
        assert_eq!(room(|s| (s.track, s.timer, s.notice) = (track(true), None, Some((Notice::Track, Instant::now())))), (SONG, SONG));
        assert_eq!(room(|s| s.notice = Some((Notice::Volume(3, false), Instant::now()))), (NEWS, NEWS));
        crate::settings::change(|s| s.island = false);
        rt.state.hub.restyle();
        roll(&mut rt, "");
        assert_eq!((rt.state.hub.snap().island, at(&rt, "island")), (0.0, None));
    }

    /// It is cut, and pushes nothing out
    #[test]
    fn a_long_name_leaves_the_rest_in_its_place() {
        for title in ["Oi", &"conheci a casa da vizinha ".repeat(6)] {
            let mut rt = island();
            rt.update(|s, _| s.live.play(track(true).map(|t| Track { title: title.to_string(), ..t })));
            wait(&mut rt, 0.6);
            let [art, time, name, clock] = ["song-art", "song-time", "song-name", "clock"].map(|k| at(&rt, k).unwrap());
            assert!(art[0] >= 8.0 && art[2] == 20.0 && art[0] + art[2] < time[0] && time[0] + time[2] < name[0] && name[0] + name[2] <= clock[0] + 0.6, "{art:?} {time:?} {name:?} {clock:?}");
            // Nor does who sings it, when it starts
            rt.update(|s, _| s.live.change(|s| {
                s.track.as_mut().unwrap().artist = title.to_string();
                s.notice = Some((Notice::Track, Instant::now() + Duration::from_secs(9)));
            }));
            wait(&mut rt, 0.6);
            let artist = at(&rt, "song-artist").unwrap();
            assert!(artist[0] >= clock[0] + clock[2] - 0.6 && artist[0] + artist[2] <= WINDOW.0 - 8.0, "{artist:?}");
        }
    }

    #[test]
    fn seconds_do_not_animate() {
        let mut rt = island();
        rt.update(|s, _| {
            s.live.play(track(true));
            s.live.start_timer(Duration::from_secs(600));
        });
        wait(&mut rt, 0.6);
        for _ in 0..3 {
            rt.update(|_, tx| tx.instant());
            rt.frame(STEP);
            assert!(!rt.animating());
        }
        let now = Instant::now();
        assert!(next_second(&rt.state, now).unwrap() <= Duration::from_millis(1010));
        rt.state.now = State::default();
        assert_eq!(next_second(&rt.state, now), None);
    }

    #[test]
    fn its_buttons_work() {
        let mut rt = island();
        rt.update(|s, _| s.live.play(track(true)));
        rt.pointer_move(MIDDLE, 10.0);
        wait(&mut rt, 0.8);
        let left = |rt: &Runtime<Island>| rt.state.live.state().timer.map(|t| t.left(Instant::now()).as_secs_f32().round());
        click(&mut rt, "timer-25", 0.5);
        wait(&mut rt, 0.3);
        assert_eq!(left(&rt), Some(1500.0));
        click(&mut rt, "timer-more", 0.5);
        click(&mut rt, "timer-toggle", 0.5);
        assert_eq!(left(&rt), Some(1560.0));
        assert_eq!(rt.state.live.state().timer.unwrap().ends(), None);
        wait(&mut rt, 0.3);
        click(&mut rt, "timer-stop", 0.5);
        assert_eq!(left(&rt), None);
        click(&mut rt, "slider-music", 0.5);
        assert!((rt.state.live.state().track.unwrap().position.as_secs_f32() - 50.0).abs() < 1.0);
        assert_eq!(rt.state.seek, None);
        click(&mut rt, "month-next", 0.5);
        assert_eq!(rt.state.month, 1);
    }

    #[test]
    fn it_answers_a_click_at_once() {
        let mut rt = island();
        click(&mut rt, "clock", 0.5);
        wait(&mut rt, 0.03);
        assert!(rt.state.open);
    }

    #[test]
    fn months_start_on_the_right_day() {
        let month = |y: i32, m: i32| weeks(y * 12 + m - 1);
        assert_eq!((month(2026, 12)[0], month(2026, 12)[4]), ([0, 0, 1, 2, 3, 4, 5], [27, 28, 29, 30, 31, 0, 0]));
        assert_eq!((month(2026, 2).len(), month(2026, 2)[0][0]), (4, 1));
        assert_eq!((month(2024, 2)[4], month(1970, 1)[0]), ([25, 26, 27, 28, 29, 0, 0], [0, 0, 0, 0, 1, 2, 3]));
        assert_eq!(month(2027, 1)[0], [0, 0, 0, 0, 0, 1, 2]);
        // The longest ones fit
        assert!((0..4800).all(|m| weeks(19200 + m).len() <= 6));
        const { assert!(22.0 + 7.0 * DAY.1 <= 162.0) };
    }
}
