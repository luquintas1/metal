//! What is going on now: the music, the timer, and what has just happened. The islands of all the
//! monitors read it from here.
use crate::hub::Hub;
use crate::lyrics::Lyrics;
use crate::media::{Event, Order, Track};
use crate::sys;
use crate::timer::Timer;
use rune::Waker;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::core::implement;

/// Shows for a moment
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Notice {
    Volume(u32, bool), // Percent, muted
    Track,
    /// A timer of this long has ended
    Timer(Duration),
}

impl Notice {
    fn lasts(self) -> Duration {
        Duration::from_millis(match self {
            Notice::Volume(..) => 1500,
            Notice::Track => 3500,
            Notice::Timer(_) => 15_000,
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub track: Option<Track>,
    pub timer: Option<Timer>,
    pub notice: Option<(Notice, Instant)>, // Until when
}

impl State {
    /// The end of a timer waits for nobody, and nothing takes its place
    fn tell(&mut self, notice: Notice, now: Instant) {
        if !matches!(self.notice, Some((Notice::Timer(_), until)) if until > now) || matches!(notice, Notice::Timer(_)) {
            self.notice = Some((notice, now + notice.lasts()));
        }
    }

    /// What time alone changes. True when the timer has just ended
    fn pass(&mut self, now: Instant) -> bool {
        self.notice.take_if(|n| n.1 <= now);
        let ended = self.timer.take_if(|t| t.ends().is_some_and(|e| e <= now));
        if let Some(t) = ended {
            self.tell(Notice::Timer(t.total), now);
        }
        ended.is_some()
    }

    /// When `pass` has something to do
    fn due(&self) -> Option<Instant> {
        self.notice.map(|n| n.1).into_iter().chain(self.timer.and_then(|t| t.ends())).min()
    }
}

pub struct Live {
    hub: Arc<Hub>,
    state: Mutex<State>,
    version: AtomicU64,
    wakers: Mutex<Vec<Waker>>,
    clock: Mutex<Option<Sender<()>>>,
    player: Mutex<Option<Sender<Event>>>,
    pub lyrics: Arc<Lyrics>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Live {
    pub fn new(hub: Arc<Hub>) -> Self {
        Live { hub, state: Default::default(), version: Default::default(), wakers: Default::default(), clock: Default::default(), player: Default::default(), lyrics: Default::default() }
    }

    pub fn state(&self) -> State {
        lock(&self.state).clone()
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    pub fn listen(&self, waker: Waker) {
        lock(&self.wakers).push(waker);
    }

    pub fn change(&self, f: impl FnOnce(&mut State)) {
        let wide = {
            let mut s = lock(&self.state);
            f(&mut s);
            crate::island::width(&s)
        };
        self.version.fetch_add(1, Ordering::Release);
        // The bar makes room for it
        self.hub.widen(wide);
        for wake in lock(&self.wakers).iter() {
            wake();
        }
        if let Some(clock) = lock(&self.clock).as_ref() {
            let _ = clock.send(());
        }
    }

    pub fn tell(&self, notice: Notice) {
        self.change(|s| s.tell(notice, Instant::now()));
    }

    /// Whoever looks at the island has seen it
    pub fn dismiss(&self) {
        if lock(&self.state).notice.is_some() {
            self.change(|s| s.notice = None);
        }
    }

    /// Zero stops it
    pub fn start_timer(&self, total: Duration) {
        self.change(|s| {
            s.timer = (!total.is_zero()).then(|| Timer::new(total, Instant::now()));
            s.notice.take_if(|n| matches!(n.0, Notice::Timer(_)));
        });
    }

    pub fn take_orders(&self, player: Sender<Event>) {
        *lock(&self.player) = Some(player);
    }

    pub fn order(&self, order: Order) {
        if let Order::Seek(to) = order {
            // The program takes a moment to answer, and the slider would go back until then
            self.change(|s| if let Some(t) = &mut s.track { (t.position, t.at) = (to, Instant::now()) });
        }
        if let Some(player) = lock(&self.player).as_ref() {
            let _ = player.send(Event::Order(order));
        }
    }

    /// What is playing now. The first time is what was already there when Metal started
    pub fn play(&self, track: Option<Track>) {
        let first = self.version() == 0;
        self.change(|s| {
            let title = |t: &Option<Track>| t.as_ref().filter(|t| t.playing).map(|t| t.title.clone());
            let new = title(&track).filter(|t| s.track.as_ref().is_none_or(|old| old.title != *t));
            s.track = track.map(|t| t.after(s.track.as_ref()));
            if new.is_some() && !first {
                s.tell(Notice::Track, Instant::now());
            }
        });
    }
}

/// Hears the volume, and ends the timer and the notices when it is time
pub fn run(live: Arc<Live>) {
    let (send, asked): (Sender<()>, Receiver<()>) = channel();
    *lock(&live.clock) = Some(send);
    crate::media::run(live.clone());
    std::thread::spawn(move || {
        sys::init_com();
        let mut ear = None;
        loop {
            hear(&live, &mut ear);
            let now = Instant::now();
            // Headphones may take the place of the speakers at any time
            let rest = Duration::from_secs(2);
            let wait = lock(&live.state).due().map_or(rest, |d| d.saturating_duration_since(now).min(rest));
            let _ = asked.recv_timeout(wait);
            while asked.try_recv().is_ok() {}
            let now = Instant::now();
            if lock(&live.state).due().is_some_and(|d| d <= now) {
                let mut rings = false;
                live.change(|s| rings = s.pass(now));
                if rings {
                    ring();
                }
            }
        }
    });
}

fn ring() {
    let file = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or(r"C:\Windows".into())).join(r"Media\Alarm01.wav");
    let _ = unsafe { PlaySoundW(&windows::core::HSTRING::from(file.as_os_str()), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT) };
}

/// Windows calls it when the volume changes, whoever changes it
#[implement(IAudioEndpointVolumeCallback)]
struct Ear {
    live: Arc<Live>,
    last: Mutex<(u32, bool)>,
}

impl IAudioEndpointVolumeCallback_Impl for Ear_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        if let Some(d) = unsafe { data.as_ref() } {
            let new = ((d.fMasterVolume * 100.0).round() as u32, d.bMuted.as_bool());
            // It also tells what did not change
            if std::mem::replace(&mut *lock(&self.last), new) != new {
                self.live.tell(Notice::Volume(new.0, new.1));
            }
        }
        Ok(())
    }
}

struct Heard {
    device: String,
    volume: IAudioEndpointVolume,
    ear: IAudioEndpointVolumeCallback,
}

impl Drop for Heard {
    fn drop(&mut self) {
        let _ = unsafe { self.volume.UnregisterControlChangeNotify(&self.ear) };
    }
}

/// Listens to the device in use, when it is not the one from before
fn hear(live: &Arc<Live>, heard: &mut Option<Heard>) {
    let mut listen = || unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let found = all.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let id = found.GetId()?;
        let device = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.0 as _));
        if heard.as_ref().is_some_and(|h| h.device == device) {
            return Ok(());
        }
        let volume: IAudioEndpointVolume = found.Activate(CLSCTX_ALL, None)?;
        let last = ((volume.GetMasterVolumeLevelScalar()? * 100.0).round() as u32, volume.GetMute()?.as_bool());
        let ear: IAudioEndpointVolumeCallback = Ear { live: live.clone(), last: Mutex::new(last) }.into();
        volume.RegisterControlChangeNotify(&ear)?;
        *heard = Some(Heard { device, volume, ear });
        windows::core::Result::Ok(())
    };
    if listen().is_err() {
        // No device at all
        *heard = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_the_timer_is_not_missed() {
        let start = Instant::now();
        let after = |s: u64| start + Duration::from_secs(s);
        let mut s = State { timer: Some(Timer::new(Duration::from_secs(60), start)), ..Default::default() };
        assert!(!s.pass(after(59)) && s.timer.is_some());
        assert_eq!(s.due(), Some(after(60)));
        assert!(s.pass(after(60)) && s.timer.is_none());
        // Someone turns the volume down because of it
        s.tell(Notice::Volume(10, false), after(61));
        assert!(matches!(s.notice, Some((Notice::Timer(_), _))));
        s.pass(after(75));
        assert!(s.notice.is_none() && s.due().is_none());
        s.tell(Notice::Volume(10, false), after(76));
        assert!(matches!(s.notice, Some((Notice::Volume(10, false), _))));
    }

    #[test]
    fn only_new_music_is_news() {
        let track = |title: &str, playing| Some(Track {
            title: title.into(), artist: String::new(), album: String::new(), app: String::new(), playing, position: Duration::ZERO, at: Instant::now(),
            rate: 1.0, length: Duration::ZERO, can_seek: false, can_next: false, can_back: false, art: None, told: (0, 0),
        });
        let live = Live::new(Arc::default());
        let told = |t| {
            live.change(|s| s.notice = None);
            live.play(t);
            live.state().notice.is_some()
        };
        live.play(track("a", true));
        assert!(live.state().notice.is_none(), "it was already playing");
        assert!(!told(track("a", false)));
        assert!(!told(track("a", true)));
        assert!(told(track("b", true)));
        assert!(!told(track("c", false)));
        assert!(!told(None));
        assert!(told(track("c", true)));
    }

    /// Needs a computer with sound: cargo test -- --ignored. Leaves the volume as it was
    #[test]
    #[ignore]
    fn hears_the_volume() {
        sys::init_com();
        let live = Arc::new(Live::new(Arc::default()));
        let mut ear = None;
        hear(&live, &mut ear);
        let volume = &ear.as_ref().expect("no sound device").volume;
        let old = unsafe { volume.GetMasterVolumeLevelScalar().unwrap() };
        let other = if old > 0.5 { old - 0.02 } else { old + 0.02 };
        for v in [other, old] {
            unsafe { volume.SetMasterVolumeLevelScalar(v, std::ptr::null()).unwrap() };
            std::thread::sleep(Duration::from_millis(200));
            let want = (v * 100.0).round() as u32;
            assert!(matches!(live.state().notice, Some((Notice::Volume(n, _), _)) if n == want), "{:?}", live.state().notice);
        }
    }
}
