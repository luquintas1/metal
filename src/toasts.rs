//! The notifications of every program, drawn by Metal at the top right instead of by Windows.
//!
//! Windows still receives them and keeps them in its own list (Win+A). To stop it from showing
//! them, Metal turns on its Focus Assist, in the mode where only alarms pass: what each program
//! has in the registry is only read again when Windows wants to. That mode belongs to the user, so
//! it is only touched when it was off, and a file tells the guard (`metal --guard`) to turn it off
//! again however Metal ends.
//!
//! What Windows tells about a notification is its program and its text. Its buttons and what
//! exactly a click would open stay in the list of Windows.
#[cfg(debug_assertions)]
use crate::lang::tr;
use crate::hub::{Hub, Snap};
use crate::look::*;
use crate::metal::{Flow, rippled};
use crate::settings::{self, Settings};
use crate::{dock, frost, place, shot, sys};
use rune::{Cx, El, SurfaceFit, Transition, Tx, Waker, WindowHandle, col, el, icon, row};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime};
use windows::UI::Notifications::Management::{UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, PCWSTR, PWSTR, Result};

/// Of each one
const CARD: (f32, f32) = (360.0, 92.0);
/// Of the picture in one about a screenshot
const PHOTO: (f32, f32) = (96.0, 68.0);
/// Between them, and around all of them
const GAP: f32 = 8.0;
/// On the screen at the same time. The older ones are still in the list of Windows
const MOST: usize = 4;
/// Its window has always the same size, with room for the biggest dock at its right. What is not
/// a notification is cut out of it, as in the island
pub const SIZE: (f32, f32) = (CARD.0 + 2.0 * GAP + settings::SIZE.1 as f32 + 2.0 * place::PAD, GAP + MOST as f32 * (CARD.1 + GAP));

const LASTS: Duration = Duration::from_secs(6);
/// After the mouse leaves
const MORE: Duration = Duration::from_secs(2);
/// Until everything has stopped moving
const SETTLE: f64 = 0.35;
/// Windows only tells programs that were installed as a package, so it has to be asked. The whole
/// list takes a tenth of a second, so this only asks whether the file it is kept in has changed
const ASK: Duration = Duration::from_millis(200);
/// The list itself, whatever its file says
const ANYWAY: Duration = Duration::from_secs(15);
/// Whether the user wants silence
const MODE: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub id: u32,
    pub app: String, // The id of the program for Windows
    pub name: String,
    pub title: String,
    pub body: String,
}

/// What is on the screen, and until when
#[derive(Default)]
pub struct Feed {
    all: Mutex<Vec<(Toast, Instant)>>,
    version: AtomicU64,
    wakers: Mutex<Vec<Waker>>,
    /// The ones the user is done with
    gone: Mutex<Option<Sender<u32>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Feed {
    pub fn listen(&self, waker: Waker) {
        lock(&self.wakers).push(waker);
    }

    fn change(&self, f: impl FnOnce(&mut Vec<(Toast, Instant)>)) {
        let changed = {
            let mut all = lock(&self.all);
            let ids = |all: &Vec<(Toast, Instant)>| all.iter().map(|t| t.0.id).collect::<Vec<_>>();
            let old = ids(&all);
            f(&mut all);
            ids(&all) != old
        };
        if changed {
            self.version.fetch_add(1, Ordering::Release);
            lock(&self.wakers).iter().for_each(|wake| wake());
        }
    }

    /// The newest is the first
    pub fn show(&self, toast: Toast, now: Instant) {
        self.change(|all| {
            // Only the last screenshot can be saved
            all.retain(|t| !(shot::mine(t.0.id) && shot::mine(toast.id)));
            all.insert(0, (toast, now + LASTS));
            all.truncate(MOST);
        });
    }

    /// Only these are still in the list of Windows: the others were read in another place
    fn keep(&self, ids: &HashSet<u32>) {
        self.change(|all| all.retain(|t| ids.contains(&t.0.id) || shot::mine(t.0.id)));
    }

    fn clear(&self) {
        self.change(|all| all.retain(|t| shot::mine(t.0.id)));
    }

    pub fn has(&self, id: u32) -> bool {
        lock(&self.all).iter().any(|t| t.0.id == id)
    }

    /// The user has seen it, so it leaves the list of Windows too
    fn done(&self, id: u32) {
        self.change(|all| all.retain(|t| t.0.id != id));
        if let Some(gone) = lock(&self.gone).as_ref().filter(|_| !shot::mine(id)) {
            let _ = gone.send(id);
        }
    }

    fn expire(&self, now: Instant) {
        self.change(|all| all.retain(|t| t.1 > now));
    }

    fn due(&self) -> Option<Instant> {
        lock(&self.all).iter().map(|t| t.1).min()
    }

    /// None of them goes before this
    fn hold(&self, until: Instant) {
        lock(&self.all).iter_mut().for_each(|t| t.1 = t.1.max(until));
    }
}

// Windows' Focus Assist

const QUIET: GUID = GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf);
const OFF: &str = "Microsoft.QuietHoursProfile.Unrestricted";
const ALARMS: &str = "Microsoft.QuietHoursProfile.AlarmsOnly";

/// Not documented. It has more functions, that are not used here
#[windows_core::interface("6bff4732-81ec-4ffb-ae67-b6c1bc29631f")]
unsafe trait IQuiet: IUnknown {
    unsafe fn mode(&self, out: *mut PWSTR) -> HRESULT;
    unsafe fn set_mode(&self, mode: PCWSTR) -> HRESULT;
}

fn quiet() -> Result<IQuiet> {
    unsafe { CoCreateInstance(&QUIET, None, CLSCTX_ALL) }
}

fn mode(q: &IQuiet) -> Result<String> {
    let mut out = PWSTR::null();
    unsafe {
        q.mode(&mut out).ok()?;
        if out.is_null() {
            return Ok(String::new());
        }
        let text = out.to_string().unwrap_or_default();
        CoTaskMemFree(Some(out.0 as _));
        Ok(text)
    }
}

fn set_mode(q: &IQuiet, mode: &str) -> Result<()> {
    unsafe { q.set_mode(PCWSTR(HSTRING::from(mode).as_ptr())).ok() }
}

/// It exists while it was Metal that turned the mode on
fn mark() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Metal\toasts-quiet"))
}

/// What has to be done so that only Metal shows them
#[derive(Clone, Copy, Debug, PartialEq)]
enum Next {
    /// Everything is as it should be
    Show,
    /// First Windows has to be silent
    Take,
    /// The user asked for silence, and that is also for Metal
    Quiet,
}

fn next(mode: &str, mine: bool) -> Next {
    match mode {
        OFF => Next::Take,
        ALARMS if mine => Next::Show,
        _ => Next::Quiet,
    }
}

/// Makes Windows silent if it can. False when Metal should not show anything
fn take(q: &IQuiet, mine: &mut bool, mark: &std::path::Path) -> bool {
    let Ok(now) = mode(q) else { return false };
    match next(&now, *mine) {
        Next::Show => {
            // The guard of the Metal from before may have just taken it away
            if !mark.exists() {
                let _ = std::fs::write(mark, "");
            }
        }
        Next::Take => {
            // First the file: without it nobody would turn the mode off again
            if mark.parent().is_none_or(|d| std::fs::create_dir_all(d).is_err()) || std::fs::write(mark, "").is_err() {
                return false;
            }
            *mine = set_mode(q, ALARMS).is_ok();
        }
        Next::Quiet => {
            if std::mem::take(mine) {
                let _ = std::fs::remove_file(mark);
            }
        }
    }
    *mine
}

/// Gives Windows its notifications back, if it was Metal that took them
pub fn restore() {
    let Some(mark) = mark().filter(|m| m.exists()) else { return };
    sys::init_com();
    let done = quiet().and_then(|q| if mode(&q)? == ALARMS { set_mode(&q, OFF) } else { Ok(()) });
    if done.is_ok() {
        let _ = std::fs::remove_file(mark);
    }
}

// What Windows has

/// The banners of this program were turned off in the settings of Windows
fn banned(app: &str) -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let key = HSTRING::from(format!(r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\{app}"));
    let (mut value, mut size) = (1u32, 4u32);
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, windows::core::w!("ShowBanner"), RRF_RT_REG_DWORD, None, Some(&mut value as *mut _ as _), Some(&mut size)) };
    found.is_ok() && value == 0
}

/// In one line, without the spaces around it
fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn read(n: &UserNotification) -> Result<Toast> {
    let about = n.AppInfo()?;
    let app = about.AppUserModelId()?.to_string_lossy();
    let name = about.DisplayInfo().and_then(|d| d.DisplayName()).map(|n| tidy(&n.to_string_lossy())).unwrap_or_default();
    let mut texts = vec![];
    for t in n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?.GetTextElements()? {
        texts.push(tidy(&t.Text()?.to_string_lossy()));
    }
    texts.retain(|t| !t.is_empty());
    let title = if texts.is_empty() { name.clone() } else { texts.remove(0) };
    Ok(Toast { id: n.Id()?, app, name, title, body: texts.join("  ·  ") })
}

fn list(l: &Listener) -> Result<Vec<UserNotification>> {
    Ok(l.GetNotificationsAsync(NotificationKinds::Toast)?.get()?.into_iter().collect())
}

/// When the files of the list were written, and their sizes. The folder tells it late, so each
/// one has to be opened
type Stamp = [Option<(SystemTime, u64)>; 2];

fn stamp() -> Stamp {
    let dir = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default().join(r"Microsoft\Windows\Notifications");
    ["wpndatabase.db", "wpndatabase.db-wal"].map(|name| {
        let about = std::fs::File::open(dir.join(name)).and_then(|f| f.metadata()).ok()?;
        Some((about.modified().ok()?, about.len()))
    })
}

/// Looks at the list of Windows, and shows what was not in it the last time
struct Watch {
    listener: Listener,
    /// None before the first time: what was already there is not news
    seen: Option<HashSet<u32>>,
    stamp: Stamp,
    /// The file may be written a little before the list has it, so it looks twice
    again: bool,
    looked: Option<Instant>,
}

impl Watch {
    fn new(listener: Listener) -> Self {
        Watch { listener, seen: None, stamp: Default::default(), again: false, looked: None }
    }

    /// Whether there may be something new
    fn due(&mut self) -> bool {
        let now = stamp();
        let changed = std::mem::replace(&mut self.stamp, now) != now;
        let again = std::mem::replace(&mut self.again, changed);
        // Without the files there is nothing to go by
        let rest = if now.iter().all(Option::is_none) { Duration::from_secs(1) } else { ANYWAY };
        changed || again || self.looked.is_none_or(|l| l.elapsed() >= rest)
    }

    fn look(&mut self, feed: &Feed, show: bool) -> Result<()> {
        self.looked = Some(Instant::now());
        let all = list(&self.listener)?;
        let ids: HashSet<u32> = all.iter().filter_map(|n| n.Id().ok()).collect();
        feed.keep(&ids);
        let old = self.seen.replace(ids);
        let Some(old) = old.filter(|_| show) else { return Ok(()) };
        for n in all.iter().filter(|n| n.Id().is_ok_and(|id| !old.contains(&id))) {
            // An alarm passes in that mode, and Windows shows it with its buttons
            if let Ok(toast) = read(n) && !toast.app.starts_with("Microsoft.WindowsAlarms_") && !banned(&toast.app) {
                feed.show(toast, Instant::now());
            }
        }
        Ok(())
    }
}

/// In a thread of its own: the questions wait for another program
pub fn run(feed: Arc<Feed>) {
    let (send, gone): (Sender<u32>, Receiver<u32>) = channel();
    *lock(&feed.gone) = Some(send);
    std::thread::spawn(move || {
        sys::init_com();
        // Without the permission, or that mode, the notifications are still the ones of Windows
        if let (Ok(listener), Ok(q), Some(mark)) = (Listener::Current(), quiet(), mark()) {
            watch(&feed, Watch::new(listener), &q, &mark, gone);
        }
    });
}

fn watch(feed: &Feed, mut watch: Watch, q: &IQuiet, mark: &std::path::Path, gone: Receiver<u32>) {
    // Left by a Metal that ended without its guard, or whose guard is still at it
    let mut mine = mark.exists();
    let mut show = false;
    let mut asked: Option<Instant> = None;
    loop {
        let allowed = watch.listener.GetAccessStatus().is_ok_and(|a| a == Access::Allowed);
        if !allowed || !settings::now().toasts {
            // Only the first time does something
            restore();
            (mine, show, asked, watch.seen) = (false, false, None, None);
            feed.clear();
        } else {
            if asked.is_none_or(|a| a.elapsed() >= MODE) {
                (show, asked) = (take(q, &mut mine, mark), Some(Instant::now()));
            }
            if watch.due() || watch.seen.is_none() {
                let _ = watch.look(feed, show);
            }
        }
        let first = gone.recv_timeout(ASK).ok();
        for id in first.into_iter().chain(gone.try_iter()) {
            let _ = watch.listener.RemoveNotification(id);
        }
    }
}

// What is seen

pub struct Toasts {
    pub hub: Arc<Hub>,
    pub feed: Arc<Feed>,
    pub flow: Flow,
    pub window: Arc<OnceLock<WindowHandle>>,
    pub scale: f64,
    shown: Vec<Toast>,
    seen: u64,
    icons: u64,
    /// The settings it was drawn with
    settings: Settings,
    inside: bool,
    /// When the window can be cut to its new size. The first time is as soon as there is a window
    settled: Option<f64>,
}

impl Toasts {
    pub fn new(hub: Arc<Hub>, feed: Arc<Feed>, flow: Flow, scale: f64) -> Self {
        let settings = settings::now();
        Toasts { hub, feed, flow, window: Default::default(), scale, shown: vec![], seen: 0, icons: 0, settings, inside: false, settled: Some(0.0) }
    }
}

pub fn setup(s: &mut Toasts, waker: Waker) {
    s.feed.listen(waker.clone());
    s.hub.listen(waker);
}

/// From the left of its window to the cards
fn left() -> f32 {
    SIZE.0 - place::right() - GAP - CARD.0
}

fn top(i: usize) -> f32 {
    GAP + i as f32 * (CARD.1 + GAP)
}

/// Cuts the window to this many cards. False if there is no window yet
fn fit(s: &Toasts, cards: usize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
    let px = |points: f32| (points as f64 * s.scale).round() as i32;
    let bottom = if cards == 0 { 0 } else { px(top(cards - 1) + CARD.1) };
    let Some(window) = s.window.get() else { return false };
    let _ = window.with_raw_handle(|h| {
        if let rune::raw_window_handle::RawWindowHandle::Win32(raw) = h.as_raw() {
            // Windows owns the region from here
            unsafe { SetWindowRgn(HWND(raw.hwnd.get() as _), CreateRectRgn(px(left()), px(GAP).min(bottom), px(left() + CARD.0), bottom), true) };
        }
    });
    true
}

pub fn poll(s: &mut Toasts, clock: f64, tx: &mut Tx) -> bool {
    let now = Instant::now();
    if !s.inside {
        s.feed.expire(now);
    }
    let mut draw = false;
    let (version, icons, settings) = (s.feed.version.load(Ordering::Acquire), s.hub.icons_ready(), settings::now());
    if (icons, settings) != (s.icons, s.settings) {
        (s.icons, s.settings) = (icons, settings);
        draw = !s.shown.is_empty();
        s.settled = Some(clock); // The dock may have moved
    }
    if version != s.seen {
        s.seen = version;
        let new: Vec<Toast> = lock(&s.feed.all).iter().map(|t| t.0.clone()).collect();
        let before = std::mem::replace(&mut s.shown, new).len();
        s.flow.stir();
        animate(tx);
        fit(s, before.max(s.shown.len()));
        s.settled = Some(clock + SETTLE);
        // The one under the mouse may be gone, and then nobody tells that the mouse left
        s.inside &= !s.shown.is_empty();
        draw = true;
    }
    if s.settled.is_some_and(|d| clock >= d) {
        s.settled = (!fit(s, s.shown.len()) && !rune::is_headless()).then_some(clock + 0.05);
    }
    if let Some(due) = s.settled {
        tx.wake_at(due);
    }
    if let Some(due) = s.feed.due().filter(|_| !s.inside) {
        tx.wake_after(due.saturating_duration_since(now) + Duration::from_millis(5));
    }
    draw
}

fn hover(s: &mut Toasts, on: bool, tx: &mut Tx) {
    s.flow.hold(on);
    s.inside = on;
    if !on {
        s.feed.hold(Instant::now() + MORE);
        tx.request_poll();
    }
}

/// The window of that program that was used last
fn window_of(snap: &Snap, app: &str) -> Option<isize> {
    let all: Vec<isize> = snap.windows.iter().filter(|w| !app.is_empty() && w.app_id.eq_ignore_ascii_case(app)).map(|w| w.handle).collect();
    snap.by_use(&all).first().copied()
}

fn picture_key(app: &str) -> String {
    format!("tile:app:{app}")
}

fn open(s: &mut Toasts, toast: &Toast) {
    if shot::mine(toast.id) {
        shot::save(&s.feed, toast.id);
        return s.feed.done(toast.id);
    }
    let snap = s.hub.snap();
    match window_of(&snap, &toast.app) {
        Some(window) => dock::go(&snap, window),
        // One with an icon is a program that can be opened. Parts of Windows are not
        None if s.hub.icon(&picture_key(&toast.app)).is_some() => sys::open(format!(r"shell:AppsFolder\{}", toast.app), ""),
        None => {}
    }
    s.feed.done(toast.id);
}

fn card(s: &Toasts, i: usize, toast: &Toast) -> El {
    let (id, whole) = (toast.id, toast.clone());
    let mut words = col().w(0.0).grow(1.0).gap(2.0)
        .child(t(toast.name.clone(), SMALL, faint()).w_full().truncate())
        .child(t(toast.title.clone(), STRONG, ink()).w_full().truncate());
    if !toast.body.is_empty() {
        words = words.child(t(toast.body.clone(), BODY, muted()).w_full().max_lines(2));
    }
    let close = el().key(format!("close-{id}")).role("button").label(tr!("Fechar: {}", "Close: {}", toast.title)).size(24.0, 24.0).radius(radius() * 0.4).center().hover_fill(raised())
        .on_press(move |s: &mut Toasts| s.feed.done(id))
        .child(icon(&CLOSE, 10.0).color(faint()));
    let round = radius().min(CARD.1 / 2.0);
    let picture = match shot::thumb(id) {
        Some(small) => el().size(PHOTO.0, PHOTO.1).pixels_fit(&small, SurfaceFit::Fit),
        None => dock::picture(&s.hub, &picture_key(&toast.app), &toast.name, 32.0),
    };
    let inside = row().w_full().h_full().pl(14.0).pr(8.0).py(10.0).gap(12.0)
        .child(col().h_full().justify_center().child(picture))
        .child(words.h_full().justify_center()).child(close);
    el().key(format!("toast-{id}")).role("button").label(format!("{}: {}", toast.name, toast.title))
        .absolute(left(), top(i)).size(CARD.0, CARD.1).clip_rounded(round).fill(bg())
        .on_press(move |s: &mut Toasts| open(s, &whole))
        .children(frost::light(CARD).map(|l| el().absolute(0.0, 0.0).size(CARD.0, CARD.1).child(l)))
        .child(inside)
        .child(rippled(1.5, 420.0).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(round))
        .transition(Transition::offset(28.0, 0.0).combined(Transition::opacity()))
        .transition_motion(rune::tok::motion::CSS_ENTER, rune::tok::motion::CSS_EXIT)
}

pub fn view(s: &Toasts, _: &mut Cx<Toasts>) -> El {
    let cards = s.shown.iter().enumerate().map(|(i, t)| card(s, i, t)).collect::<Vec<_>>();
    el().w_full().h_full().child(el().key("toasts").w_full().h_full().on_hover_change(hover).children(cards))
}

#[cfg(debug_assertions)]
pub fn pretend(feed: &Feed) {
    let toast = |id, app: &str, name: &str, title: &str, body: &str| Toast { id, app: app.into(), name: name.into(), title: title.into(), body: body.into() };
    let now = Instant::now();
    feed.show(toast(u32::MAX, "Microsoft.WindowsStore_8wekyb3d8bbwe!App", "Microsoft Store", tr("Atualização instalada", "Update installed"), ""), now);
    feed.show(toast(u32::MAX - 1, "com.squirrel.Discord.Discord", "Discord", tr("Maria (#geral, Um servidor com um nome bem comprido)", "Maria (#general, A server with a really long name)"), tr("bora jogar?", "up for a game?")), now);
    let long = tr("Oi! Você consegue me mandar aquele arquivo da reunião de ontem? É para fechar a apresentação ainda hoje, e depois eu te devolvo com as mudanças.", "Hi! Could you send me that file from yesterday's meeting? I want to finish the presentation today, and then I'll send it back to you with the changes.");
    feed.show(toast(u32::MAX - 2, "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App", "WhatsApp", "João", long), now);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::film::{STEP, at, roll};
    use rune::{App, AppSpec, Env, Runtime};

    fn toast(id: u32) -> Toast {
        Toast { id, app: format!("App.{id}"), name: "Um programa".into(), title: "Oi".into(), body: "Tudo bem? ".repeat(30) }
    }

    fn toasts() -> Runtime<Toasts> {
        let hub = Arc::new(Hub::default());
        hub.publish(crate::demo());
        let spec = AppSpec::<Toasts> { poll: Some(poll), ..AppSpec::without_init("toasts", SIZE, view) };
        let mut rt = App::new(spec).with_state(Toasts::new(hub, Arc::default(), Flow::default(), 1.0)).headless_runtime(SIZE, Env::default());
        roll(&mut rt, "");
        rt
    }

    fn show(rt: &mut Runtime<Toasts>, id: u32) {
        rt.update(move |s, _| s.feed.show(toast(id), Instant::now()));
        roll(rt, "");
    }

    fn click(rt: &mut Runtime<Toasts>, key: &str) {
        let r = at(rt, key).unwrap_or_else(|| panic!("no {key}"));
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.frame(STEP);
        rt.pointer_up(x, y);
        rt.frame(STEP);
        roll(rt, "");
    }

    #[test]
    fn the_newest_is_the_first_and_all_fit() {
        let mut rt = toasts();
        for id in 1..=6 {
            show(&mut rt, id);
        }
        assert!(at(&rt, "toast-2").is_none());
        for (i, id) in [6, 5, 4, 3].into_iter().enumerate() {
            let r = at(&rt, &format!("toast-{id}")).unwrap();
            assert_eq!(r, [SIZE.0 - GAP - CARD.0, top(i), CARD.0, CARD.1], "{id}");
        }
        assert!(top(MOST - 1) + CARD.1 <= SIZE.1);
        // Beside the biggest dock they are still inside of the window
        settings::change(|s| (s.dock.side, s.dock.size) = (1, settings::SIZE.1));
        assert!(left() >= 0.0, "{}", left());
    }

    #[test]
    fn its_button_closes_only_that_one() {
        let mut rt = toasts();
        let (send, gone) = channel();
        *lock(&rt.state.feed.gone) = Some(send);
        show(&mut rt, 1);
        show(&mut rt, 2);
        click(&mut rt, "close-1");
        assert_eq!(gone.try_iter().collect::<Vec<_>>(), [1]);
        assert!(at(&rt, "toast-1").is_none() && at(&rt, "toast-2").is_some());
        click(&mut rt, "toast-2");
        assert_eq!(gone.try_iter().collect::<Vec<_>>(), [2]);
        assert!(!rt.state.inside && rt.state.shown.is_empty());
    }

    #[test]
    fn they_wait_for_the_mouse() {
        let mut rt = toasts();
        let old = Instant::now() - LASTS;
        rt.update(move |s, _| s.feed.show(toast(1), Instant::now()));
        roll(&mut rt, "");
        rt.pointer_move(SIZE.0 - GAP - 100.0, top(0) + 20.0);
        rt.frame(STEP);
        assert!(rt.state.inside);
        lock(&rt.state.feed.all)[0].1 = old;
        rt.update(|_, tx| tx.request_poll());
        roll(&mut rt, "");
        assert!(at(&rt, "toast-1").is_some());
        rt.pointer_leave();
        roll(&mut rt, "");
        // And a little more
        assert!(rt.state.feed.due().unwrap() > Instant::now() + Duration::from_secs(1));
        lock(&rt.state.feed.all)[0].1 = old;
        rt.update(|_, tx| tx.request_poll());
        roll(&mut rt, "");
        assert!(at(&rt, "toast-1").is_none());
    }

    #[test]
    fn the_silence_of_the_user_is_respected() {
        assert_eq!((next(OFF, false), next(OFF, true)), (Next::Take, Next::Take));
        assert_eq!((next(ALARMS, true), next(ALARMS, false)), (Next::Show, Next::Quiet));
        assert_eq!(next("Microsoft.QuietHoursProfile.PriorityOnly", true), Next::Quiet);
    }

    #[test]
    fn what_was_read_elsewhere_goes_away() {
        let feed = Feed::default();
        (1..=3).for_each(|id| feed.show(toast(id), Instant::now()));
        feed.keys_are(&[1, 3], &[3, 1]);
    }

    #[test]
    fn a_screenshot_is_not_from_windows() {
        let (feed, one, two) = (Feed::default(), 0xf0f0_0000, 0xf0f0_0001);
        let (send, gone) = channel();
        *lock(&feed.gone) = Some(send);
        [1, one, two].into_iter().for_each(|id| feed.show(toast(id), Instant::now()));
        // Only the last one, and Windows not having it in its list changes nothing
        assert!(!feed.has(one));
        feed.keys_are(&[1], &[two, 1]);
        feed.clear();
        feed.keys_are(&[], &[two]);
        feed.done(two);
        assert!(!feed.has(two) && gone.try_recv().is_err());
    }

    impl Feed {
        fn keys_are(&self, keep: &[u32], want: &[u32]) {
            self.keep(&keep.iter().copied().collect());
            assert_eq!(lock(&self.all).iter().map(|t| t.0.id).collect::<Vec<_>>(), want);
        }
    }

    /// With the real Windows: cargo test -- --ignored. Sends one notification that only Metal
    /// should show, and leaves everything as it was
    #[test]
    #[ignore]
    fn takes_the_place_of_windows() {
        use std::process::Command;
        const APP: &str = "Metal.ToastTest";
        sys::init_com();
        let q = quiet().unwrap();
        assert_eq!(mode(&q).unwrap(), OFF, "Focus Assist is in use");
        let mark = std::env::temp_dir().join(format!("metal-toasts-{}", std::process::id()));
        let (mut mine, feed) = (false, Feed::default());
        let mut watch = Watch::new(Listener::Current().unwrap());
        let start = Instant::now();
        watch.look(&feed, true).unwrap();
        println!("looking takes {:?}, with {} there", start.elapsed(), watch.seen.as_ref().unwrap().len());
        assert!(lock(&feed.all).is_empty(), "the old ones are not news");
        assert!(take(&q, &mut mine, &mark) && mark.exists());
        assert!(take(&q, &mut mine, &mark));
        let quiet_now = mode(&q).unwrap();

        let script = format!(
            "$c='HKCU:\\Software\\Classes\\AppUserModelId\\{APP}'; $null=New-Item $c -Force; $null=New-ItemProperty $c -Name DisplayName -Value 'Teste do metal' -Force
            $m=[Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]; $null=[Windows.Data.Xml.Dom.XmlDocument,Windows.Data.Xml.Dom,ContentType=WindowsRuntime]
            $x=New-Object Windows.Data.Xml.Dom.XmlDocument; $x.LoadXml(\"<toast><visual><binding template='ToastGeneric'><text>Um  titulo</text><text>Um texto</text></binding></visual></toast>\")
            $m::CreateToastNotifier('{APP}').Show([Windows.UI.Notifications.ToastNotification]::new($x)); Start-Sleep -Milliseconds 300"
        );
        let shell = |script: &str| Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", script]).status().unwrap();
        let sent = shell(&script).success();
        let mut got = None;
        let (mut banner, mut looks, mut took) = (false, 0, Duration::ZERO);
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(2500) {
            if watch.due() {
                let _ = watch.look(&feed, true);
                looks += 1;
            }
            if got.is_none() {
                got = lock(&feed.all).iter().map(|t| t.0.clone()).find(|t| t.app == APP);
                took = start.elapsed();
            }
            banner |= native();
            std::thread::sleep(Duration::from_millis(50));
        }
        if let Some(t) = &got {
            watch.listener.RemoveNotification(t.id).unwrap();
        }
        set_mode(&q, OFF).unwrap();
        let _ = std::fs::remove_file(&mark);
        shell(&format!("Remove-Item 'HKCU:\\Software\\Classes\\AppUserModelId\\{APP}','HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings\\{APP}' -Recurse -Force -ErrorAction SilentlyContinue"));
        std::thread::sleep(Duration::from_millis(300));
        let left = list(&watch.listener).unwrap().iter().any(|n| got.as_ref().is_some_and(|t| n.Id().is_ok_and(|id| id == t.id)));

        println!("{looks} looks, it came {took:?} after it was sent");
        assert!(sent && looks < 12, "{looks}");
        assert_eq!(quiet_now, ALARMS);
        let got = got.expect("Metal did not get it");
        assert_eq!((got.name.as_str(), got.title.as_str(), got.body.as_str()), ("Teste do metal", "Um titulo", "Um texto"));
        assert!(!banner, "Windows showed it too");
        assert!(!left, "it is still in the list of Windows");
        assert_eq!(mode(&q).unwrap(), OFF);
    }

    /// It happens five times a second: cargo test -- --ignored --nocapture. Changes nothing
    #[test]
    #[ignore]
    fn asking_is_cheap() {
        let start = Instant::now();
        let first = stamp();
        (0..99).for_each(|_| { stamp(); });
        println!("{:?} each: {first:?}", start.elapsed() / 100);
        assert!(first.iter().any(Option::is_some) && start.elapsed() < Duration::from_millis(100));
    }

    /// Whether Windows is showing a notification now
    fn native() -> bool {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
        use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, IsWindowVisible};
        let mut last = HWND::default();
        unsafe {
            while let Ok(h) = FindWindowExW(None, last, windows::core::w!("Windows.UI.Core.CoreWindow"), None) {
                last = h;
                let mut cloaked = 0u32;
                let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
                if IsWindowVisible(h).as_bool() && cloaked == 0 && matches!(sys::title(h).as_str(), "New notification" | "Nova notificação") {
                    return true;
                }
            }
        }
        false
    }
}
