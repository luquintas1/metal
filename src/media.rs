//! What is playing, in any program that tells Windows about it: browsers, Spotify, mpv. Windows
//! says when something changes, and the questions to it run in a thread of their own: a program
//! that hangs would hold them.
use crate::live::Live;
use crate::sys;
use rune::{Image, ImageCache};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;
use windows::core::Result;

#[derive(Clone, Debug)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String, // Often nobody knows
    pub app: String, // The id of the program for Windows, or the name of its file
    pub playing: bool,
    /// Where it was at `at`. Programs only tell it now and then
    pub position: Duration,
    pub at: Instant,
    pub rate: f64,
    pub length: Duration, // Zero when nobody knows, as in a live stream
    pub can_seek: bool,
    pub can_next: bool,
    pub can_back: bool,
    pub art: Option<Image>,
    /// The position and its time, exactly as the program told them
    pub told: (i64, i64),
}

impl Track {
    /// Some programs say that they stopped or went on without telling where they are, and what they
    /// told before is old: then it goes on from where it was
    pub fn after(mut self, old: Option<&Track>) -> Track {
        if let Some(old) = old.filter(|o| (&o.title, &o.artist, &o.app, o.told) == (&self.title, &self.artist, &self.app, self.told)) {
            self.position = old.now(self.at);
        }
        self
    }

    pub fn now(&self, now: Instant) -> Duration {
        let gone = if self.playing { now.saturating_duration_since(self.at).mul_f64(self.rate.clamp(0.0, 16.0)) } else { Duration::ZERO };
        let at = self.position + gone;
        if self.length.is_zero() { at } else { at.min(self.length) }
    }

    /// 0 to 1
    pub fn share(&self, now: Instant) -> f32 {
        if self.length.is_zero() { 0.0 } else { self.now(now).as_secs_f32() / self.length.as_secs_f32() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Toggle,
    Next,
    Back,
    Seek(Duration),
}

pub enum Event {
    /// Another program is the one in use
    Program,
    Track,
    /// Paused, or in another place
    State,
    Order(Order),
}

pub fn run(live: Arc<Live>) {
    let (send, events) = channel();
    live.take_orders(send.clone());
    std::thread::spawn(move || {
        sys::init_com();
        // Without it there is no player in the island, and all the rest works
        let _ = watch(&live, send, events);
    });
}

/// The program in use, while it is
struct Player {
    session: Session,
    tokens: [Option<EventRegistrationToken>; 3],
}

impl Player {
    fn new(session: Session, tell: &Sender<Event>) -> Self {
        let (a, b, c) = (tell.clone(), tell.clone(), tell.clone());
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| { let _ = a.send(Event::Track); Ok(()) })).ok(),
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| { let _ = b.send(Event::State); Ok(()) })).ok(),
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| { let _ = c.send(Event::State); Ok(()) })).ok(),
        ];
        Player { session, tokens }
    }

    fn obey(&self, order: Order) -> Result<()> {
        let s = &self.session;
        // The answer comes as a change, if it comes
        match order {
            Order::Toggle => s.TryTogglePlayPauseAsync()?,
            Order::Next => s.TrySkipNextAsync()?,
            Order::Back => s.TrySkipPreviousAsync()?,
            Order::Seek(to) => s.TryChangePlaybackPositionAsync(s.GetTimelineProperties()?.StartTime()?.Duration + (to.as_nanos() / 100) as i64)?,
        };
        Ok(())
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let [a, b, c] = self.tokens;
        let _ = a.map(|t| self.session.RemoveMediaPropertiesChanged(t));
        let _ = b.map(|t| self.session.RemovePlaybackInfoChanged(t));
        let _ = c.map(|t| self.session.RemoveTimelinePropertiesChanged(t));
    }
}

/// Title, artist, album and picture
type About = (String, String, String, Option<Image>);

fn watch(live: &Live, send: Sender<Event>, events: Receiver<Event>) -> Result<()> {
    let manager = Manager::RequestAsync()?.get()?;
    let tell = send.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| { let _ = tell.send(Event::Program); Ok(()) }))?;
    let follow = || manager.GetCurrentSession().ok().map(|s| Player::new(s, &send));
    let mut player = follow();
    let mut about: Option<About> = player.as_ref().and_then(|p| about_of(&p.session).ok());
    loop {
        live.play(player.as_ref().zip(about.as_ref()).and_then(|(p, a)| read(&p.session, a).ok()).filter(|t| !t.title.is_empty()));
        let Ok(first) = events.recv() else { return Ok(()) };
        let (mut program, mut track) = (false, false);
        let mut take = |event| match event {
            Event::Program => program = true,
            Event::Track => track = true,
            Event::State => {}
            Event::Order(order) => drop(player.as_ref().map(|p| p.obey(order))),
        };
        take(first);
        // Changes come in bursts
        std::thread::sleep(Duration::from_millis(40));
        events.try_iter().for_each(&mut take);
        if program {
            player = follow();
        }
        if program || track {
            about = player.as_ref().and_then(|p| about_of(&p.session).ok());
        }
    }
}

fn about_of(session: &Session) -> Result<About> {
    let p = session.TryGetMediaPropertiesAsync()?.get()?;
    let picture = || {
        let stream = p.Thumbnail()?.OpenReadAsync()?.get()?;
        let size = stream.Size()?.min(16 << 20) as u32;
        let reader = DataReader::CreateDataReader(&stream)?;
        let mut bytes = vec![0; reader.LoadAsync(size)?.get()? as usize];
        reader.ReadBytes(&mut bytes)?;
        Result::Ok(bytes)
    };
    let art = picture().ok().and_then(|bytes| {
        let image = ImageCache::new(Arc::new(|| {})).load(bytes);
        image.wait().is_ok().then_some(image)
    });
    Ok((p.Title()?.to_string_lossy(), p.Artist()?.to_string_lossy(), p.AlbumTitle().map(|a| a.to_string_lossy()).unwrap_or_default(), art))
}

fn read(session: &Session, (title, artist, album, art): &About) -> Result<Track> {
    let (info, time) = (session.GetPlaybackInfo()?, session.GetTimelineProperties()?);
    let (can, playing) = (info.Controls()?, info.PlaybackStatus()? == Status::Playing);
    let span = |ticks: i64| Duration::from_nanos(ticks.max(0) as u64 * 100);
    let start = time.StartTime()?.Duration;
    let rate = info.PlaybackRate().and_then(|r| r.Value()).ok().filter(|r| r.is_finite()).unwrap_or(1.0);
    let mut track = Track {
        title: title.clone(), artist: artist.clone(), album: album.clone(), art: art.clone(),
        app: session.SourceAppUserModelId()?.to_string_lossy(),
        playing,
        position: span(time.Position()?.Duration - start),
        at: Instant::now(),
        rate,
        length: span(time.EndTime()?.Duration - start),
        can_seek: can.IsPlaybackPositionEnabled().unwrap_or(false),
        can_next: can.IsNextEnabled().unwrap_or(false),
        can_back: can.IsPreviousEnabled().unwrap_or(false),
        told: (time.Position()?.Duration, time.LastUpdatedTime()?.UniversalTime),
    };
    if playing {
        track.position += age(time.LastUpdatedTime()?.UniversalTime).mul_f64(rate.clamp(0.0, 16.0));
    }
    Ok(track)
}

/// How long ago a time of Windows was: it counts from 1601. Some programs never set it
fn age(ticks: i64) -> Duration {
    const TO_1970: Duration = Duration::from_secs(11_644_473_600);
    let then = Duration::from_nanos(ticks.max(0) as u64 * 100);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default() + TO_1970;
    Some(now.saturating_sub(then)).filter(|a| *a < Duration::from_secs(24 * 3600)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn track(position: u64, length: u64, playing: bool) -> Track {
        Track {
            title: "A".into(), artist: "B".into(), album: String::new(), app: String::new(), playing, position: Duration::from_secs(position), at: Instant::now(),
            rate: 1.0, length: Duration::from_secs(length), can_seek: true, can_next: true, can_back: true, art: None, told: (0, 0),
        }
    }

    #[test]
    fn time_goes_on_only_while_it_plays() {
        let after = |t: &Track, s: u64| t.now(t.at + Duration::from_secs(s)).as_secs();
        assert_eq!((after(&track(10, 60, true), 5), after(&track(10, 60, false), 5)), (15, 10));
        // Never past the end, unless there is none
        assert_eq!((after(&track(10, 60, true), 500), after(&track(10, 0, true), 500)), (60, 510));
        assert_eq!(track(10, 0, true).share(Instant::now()), 0.0);
    }

    #[test]
    fn it_does_not_go_back_to_what_was_told_before() {
        let old = track(10, 60, true);
        let later = |t: Track| Track { at: old.at + Duration::from_secs(5), ..t };
        assert_eq!(later(track(10, 60, false)).after(Some(&old)).position.as_secs(), 15);
        // It told another place, or it is another song
        assert_eq!(later(Track { told: (1, 1), ..track(40, 60, true) }).after(Some(&old)).position.as_secs(), 40);
        assert_eq!(later(Track { title: "C".into(), ..track(0, 60, true) }).after(Some(&old)).position.as_secs(), 0);
        assert_eq!(later(track(3, 60, true)).after(None).position.as_secs(), 3);
    }

    #[test]
    fn times_nobody_set_are_now() {
        assert_eq!(age(0), Duration::ZERO);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap() + Duration::from_secs(11_644_473_600);
        let ten_ago = ((now - Duration::from_secs(10)).as_nanos() / 100) as i64;
        assert!((age(ten_ago).as_secs_f64() - 10.0).abs() < 0.5);
    }

    /// Shows what is playing now: cargo test -- --ignored --nocapture. Changes nothing
    #[test]
    #[ignore]
    fn reads_the_player() {
        sys::init_com();
        let manager = Manager::RequestAsync().unwrap().get().unwrap();
        let session = manager.GetCurrentSession().expect("nothing is playing");
        let track = read(&session, &about_of(&session).unwrap()).unwrap();
        println!("{track:#?}\nnow at {:?}", track.now(Instant::now()));
        assert!(!track.title.is_empty());
    }
}
