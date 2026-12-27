//! The lyrics in the open island: the line that is sung is bright and in the middle, and glides to the
//! next one with the music. The wheel reads ahead, and after a moment it goes back to the music. A click
//! on a line goes to it. What they are comes from `lyrics.rs`.
#[cfg(any(test, debug_assertions))]
use crate::island;
use crate::island::Island;
use crate::lang::tr;
use crate::look::*;
use crate::lyrics::{self, Line, Words};
use crate::media::{Order, Track};
use rune::{Align, El, Icon, ScrollPos, ScrollSource, ScrollSpec, Spring, Tx, col, el, icon, row};
use std::time::{Duration, Instant};

/// How much the island grows with lyrics, and with only a word about why there are none
pub const TALL: f32 = 216.0;
const LOW: f32 = 34.0;

/// The next line starts to come this much before it is sung, and is there in time
const LEAD: Duration = Duration::from_millis(200);
/// Without the wheel for this long, it goes back to the music
const BACK: f64 = 3.5;
/// Of the others, beside the one that is sung
const SMALLER: f32 = 0.8;

static LYRICS: Icon = Icon { name: "lyrics", view: 16.0, body: r#"<path d="M3.200 2.600h9.600a1.200 1.200 0 0 1 1.200 1.200v6a1.200 1.200 0 0 1-1.200 1.200H8.400L5.400 13.700V11H3.200A1.200 1.200 0 0 1 2 9.800v-6a1.200 1.200 0 0 1 1.200-1.200z" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" fill="none"/><path d="M6.700 5.400v1.500l-.8 1.300M10.100 5.400v1.500l-.8 1.300" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"# };

#[derive(Default)]
pub struct Verses {
    /// Asked for with the button. It stays while Metal is open
    pub on: bool,
    /// Room for them in the island
    pub tall: f32,
    words: Option<Words>,
    /// Another list for each song, that starts where the music is
    turn: u64,
    /// The line that is sung
    at: Option<usize>,
    /// The wheel is reading, until then
    reading: Option<f64>,
}

/// Follows the music. True when what is shown moves
pub fn poll(s: &mut Island, clock: f64, tx: &mut Tx) -> bool {
    let track = s.now.track.as_ref().filter(|t| s.verses.on && s.snap.settings.lyrics && !t.title.is_empty());
    let Some(track) = track.filter(|_| s.open) else {
        // Closed it keeps its size, to open with it. What is there now is not known
        s.verses = Verses { on: s.verses.on, tall: if track.is_some() { s.verses.tall } else { 0.0 }, turn: s.verses.turn, ..Default::default() };
        return false;
    };
    let words = s.live.lyrics.of(track);
    let v = &mut s.verses;
    let new = v.words.as_ref() != Some(&words);
    if new {
        (v.at, v.reading) = (None, None);
        v.tall = match words {
            // From one song to the next it does not go up and down
            Words::Looking => v.tall.max(LOW),
            Words::Synced(_) | Words::Plain(_) => TALL,
            _ => LOW,
        };
        v.words = Some(words.clone());
        v.turn += 1;
    }
    let back = v.reading.take_if(|r| *r <= clock).is_some();
    if let Some(due) = v.reading {
        tx.wake_at(due);
    }
    let Words::Synced(lines) = &words else { return new };
    let now = track.now(Instant::now()) + LEAD;
    let at = lyrics::current(lines, now, v.at);
    let moved = at != v.at;
    v.at = at;
    if !new && (moved || back) && v.reading.is_none() {
        tx.scroll_center_in("lyrics-room", v.key());
    }
    if let Some(wait) = until_next(track, lines, at, now) {
        tx.wake_after(wait);
    }
    new || moved || back
}

/// Nothing changes before that. Paused, nothing changes at all
fn until_next(track: &Track, lines: &[Line], at: Option<usize>, now: Duration) -> Option<Duration> {
    let next = lines.get(at.map_or(0, |a| a + 1)).filter(|_| track.playing)?;
    Some(next.at.saturating_sub(now).div_f64(track.rate.clamp(0.25, 16.0)) + Duration::from_millis(5))
}

/// How the words change from one line to the other, together with the glide
pub fn glide(tx: &mut Tx) {
    animate(tx);
    tx.color_motion(Spring::new(0.3, 0.0));
}

/// Of the player
pub fn button(s: &Island) -> Option<El> {
    let on = s.verses.on;
    s.snap.settings.lyrics.then(|| {
        el().key("lyrics").role("button").label(if on { tr("Esconder a letra", "Hide the lyrics") } else { tr("Mostrar a letra", "Show the lyrics") }).size(30.0, 28.0).radius(radius() * 0.5).center()
            .fill(if on { raised() } else { flat() }).hover_fill(raised()).press_scale(0.92)
            .on_press(|s: &mut Island, tx: &mut Tx| {
                s.verses.on = !s.verses.on;
                tx.request_poll();
            })
            .child(icon(&LYRICS, 16.0).color(if on { accent() } else { muted() }))
    })
}

pub fn view(s: &Island) -> Option<El> {
    let v = &s.verses;
    let (words, track) = v.words.as_ref().zip(s.now.track.as_ref())?;
    let inside = match words {
        Words::Synced(lines) => {
            // The first and the last ones also come to the middle
            let room = || el().h(TALL / 2.0);
            list(v).child(room()).children(lines.iter().enumerate().map(|(i, l)| line(v, track, i, l))).child(room())
        }
        Words::Plain(lines) => {
            let about = t(tr("esta letra não acompanha a música", "these lyrics don't follow the song"), SMALL, faint()).py(10.0);
            list(v).child(about).children(lines.iter().map(|l| t(l.clone(), BODY, muted()).w_full().px(24.0).min_h(20.0).py(2.0).wrap().align(Align::Center))).child(el().h(16.0))
        }
        other => {
            let (sign, says) = match other {
                Words::Looking => ("", tr("procurando a letra...", "looking for the lyrics...")),
                Words::Instrumental => ("♪", "instrumental"),
                Words::Missing => ("", tr("sem letra para esta música", "no lyrics for this song")),
                _ => ("", tr("o LRCLIB não respondeu", "LRCLIB didn't answer")),
            };
            row().w_full().h(v.tall - 1.0).gap(8.0).center().children((!sign.is_empty()).then(|| t(sign, BODY, accent()))).child(t(says, SMALL, faint()))
        }
    };
    Some(fades(col().key("lyrics-room")).w_full().h(v.tall).child(rule()).child(inside))
}

fn list(v: &Verses) -> El {
    at_once(col().key(format!("verses-{}", v.turn))).w_full().h(TALL - 1.0).items_center().scroll(ScrollSpec::default()).scroll_edge_fade(56.0)
        .on_mount(|s: &mut Island, tx: &mut Tx| if let Some(Words::Synced(_)) = s.verses.words { tx.scroll_center_in_instant("lyrics-room", s.verses.key()) })
        .on_scroll_offset_state(|s: &mut Island, at: ScrollPos, tx: &mut Tx| {
            // It also hears when it moves by itself
            if matches!(at.source, ScrollSource::Direct | ScrollSource::Momentum) {
                let due = tx.clock() + BACK;
                let first = s.verses.reading.replace(due).is_none();
                tx.wake_at(due);
                if first { return }
            }
            tx.live_only();
        })
}

fn line(v: &Verses, track: &Track, i: usize, l: &Line) -> El {
    let far = v.at.map_or(i + 1, |at| at.abs_diff(i));
    let sung = v.at == Some(i);
    let pause = l.text.is_empty();
    let color = match far {
        0 if pause => accent(),
        0 => ink(),
        1 => muted(),
        // Who is reading looks at all of them
        _ if v.reading.is_some() => muted(),
        _ => faint(),
    };
    let words = t(if pause { "♪" } else { &l.text }, LARGE, color).w_full().wrap().align(Align::Center).scale(if sung { 1.0 } else { SMALLER }).scale_motion(Spring::new(0.3, 0.0));
    let out = row().key(format!("verse-{i}")).w_full().px(18.0).py(5.0).radius(radius() * 0.5).child(words);
    if !track.can_seek {
        return out;
    }
    let to = l.at;
    out.role("button").label(if pause { tr("Ir para a pausa", "Go to the break").to_string() } else { l.text.clone() }).hover_fill(hover()).on_press(move |s: &mut Island, tx: &mut Tx| {
        s.verses.reading = None;
        s.live.order(Order::Seek(to));
        tx.request_poll();
    })
}

impl Verses {
    /// Of the line in the middle
    fn key(&self) -> String {
        format!("verse-{}", self.at.unwrap_or(0))
    }
}

/// The island open with these words, at `seconds` of the song
#[cfg(debug_assertions)]
pub fn pretend(s: &mut Island, words: Words, seconds: u64) {
    island::pretend(s, true, false, None);
    let track = s.now.track.as_mut().unwrap();
    (track.title, track.artist) = ("Orelha de Estanho".into(), "Coelhinho".into());
    // Paused, so the picture is always the same
    (track.position, track.length, track.playing) = (Duration::from_secs(seconds), Duration::from_secs(95), false);
    s.live.lyrics.pretend(track, words);
    (s.open, s.verses.on) = (true, true);
}

#[cfg(debug_assertions)]
pub fn sample(timed: bool) -> Words {
    let lines = lyrics::parse(lyrics::SAMPLE);
    if timed { Words::Synced(lines.into()) } else { Words::Plain(std::sync::Arc::new(lines.into_iter().skip(1).map(|l| l.text).collect())) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::island::{OPEN, WINDOW, tests::{click, island, track, wait}};
    use crate::look::film::{STEP, at};
    use rune::Runtime;

    /// The island open with the sample, this many milliseconds in
    fn singing(ms: u64) -> Runtime<Island> {
        let mut rt = island();
        let song = track(true).map(|t| Track { position: Duration::from_millis(ms), at: Instant::now(), ..t });
        rt.state.live.lyrics.pretend(song.as_ref().unwrap(), Words::Synced(lyrics::parse(lyrics::SAMPLE).into()));
        rt.update(|s, _| s.live.play(song));
        rt.pointer_move(WINDOW.0 / 2.0, 10.0);
        wait(&mut rt, 0.8);
        rt
    }

    /// As if the music had gone on until there
    fn go(rt: &mut Runtime<Island>, ms: u64) {
        rt.update(|s, _| s.live.change(|s| if let Some(t) = &mut s.track { (t.position, t.at) = (Duration::from_millis(ms), Instant::now()) }));
    }

    fn middle(rt: &Runtime<Island>, key: &str) -> f32 {
        let r = at(rt, key).unwrap_or_else(|| panic!("no {key}"));
        r[1] + r[3] / 2.0
    }

    const CENTER: f32 = OPEN.1 + TALL / 2.0;

    #[test]
    fn the_line_that_is_sung_is_in_the_middle() {
        let mut rt = singing(41_000);
        assert!(at(&rt, "lyrics").is_some() && at(&rt, "lyrics-room").is_none());
        click(&mut rt, "lyrics", 0.5);
        wait(&mut rt, 0.8);
        assert_eq!(at(&rt, "island").unwrap()[3], OPEN.1 + TALL);
        assert!((middle(&rt, "verse-4") - CENTER).abs() < 1.5, "{}", middle(&rt, "verse-4"));
        // It glides to the next one, and neither jumps nor passes it
        go(&mut rt, 44_300);
        let way: Vec<f32> = (0..45).map(|_| { rt.frame(STEP); middle(&rt, "verse-5") }).collect();
        assert!(way[0] > CENTER + 20.0 && way.is_sorted_by(|a, b| *a >= *b - 0.1) && (way[44] - CENTER).abs() < 1.5, "{way:?}");
        assert!(way.iter().filter(|y| **y > CENTER + 2.0).count() > 4, "{way:?}");
        // The first and the last ones too
        for (ms, key) in [(0, "verse-0"), (94_000, "verse-13")] {
            go(&mut rt, ms);
            wait(&mut rt, 1.2);
            assert!((middle(&rt, key) - CENTER).abs() < 1.5, "{key} {}", middle(&rt, key));
        }
        click(&mut rt, "lyrics", 0.5);
        wait(&mut rt, 0.8);
        assert_eq!((at(&rt, "island").unwrap()[3], at(&rt, "lyrics-room")), (OPEN.1, None));
    }

    #[test]
    fn the_wheel_reads_ahead_and_a_click_goes_there() {
        let mut rt = singing(41_000);
        click(&mut rt, "lyrics", 0.5);
        wait(&mut rt, 0.8);
        rt.wheel(WINDOW.0 / 2.0, CENTER, -120.0);
        wait(&mut rt, 0.5);
        let read = middle(&rt, "verse-4");
        assert!((read - CENTER).abs() > 40.0, "{read}");
        // The music goes on, and does not take it away
        go(&mut rt, 44_300);
        wait(&mut rt, 1.0);
        assert!((middle(&rt, "verse-4") - read).abs() < 1.0 && rt.state.verses.at == Some(5));
        wait(&mut rt, 3.6);
        assert!((middle(&rt, "verse-5") - CENTER).abs() < 1.5, "{}", middle(&rt, "verse-5"));
        click(&mut rt, "verse-7", 0.5);
        wait(&mut rt, 0.8);
        assert_eq!((rt.state.live.state().track.unwrap().position.as_secs(), rt.state.verses.at), (54, Some(7)));
        assert!((middle(&rt, "verse-7") - CENTER).abs() < 1.5);
        // Not in who does not let it
        rt.update(|s, _| s.live.change(|s| s.track.as_mut().unwrap().can_seek = false));
        wait(&mut rt, 0.1);
        click(&mut rt, "verse-8", 0.5);
        assert_eq!(rt.state.live.state().track.unwrap().position.as_secs(), 54);
    }

    #[test]
    fn it_sleeps_until_the_next_line() {
        let (lines, song) = (lyrics::parse(lyrics::SAMPLE), track(true).unwrap());
        let wait = |t: &Track, ms, at| until_next(t, &lines, at, Duration::from_millis(ms)).map(|w| w.as_millis());
        assert_eq!((wait(&song, 40_000, Some(4)), wait(&song, 0, Some(0)), wait(&song, 90_000, Some(13))), (Some(4205), Some(8005), None));
        assert_eq!(wait(&Track { rate: 2.0, ..song.clone() }, 40_000, Some(4)), Some(2105));
        assert_eq!(wait(&Track { playing: false, ..song }, 40_000, Some(4)), None);
        // Nothing moves until then
        let mut rt = singing(41_000);
        click(&mut rt, "lyrics", 0.5);
        wait_still(&mut rt);
        for _ in 0..5 {
            rt.frame(STEP);
            assert!(!rt.animating());
        }
    }

    fn wait_still(rt: &mut Runtime<Island>) {
        wait(rt, 1.0);
        assert!(!rt.animating());
    }

    #[test]
    fn without_animations_it_jumps() {
        let mut rt = singing(41_000);
        rt.set_system_reduced_motion(true);
        click(&mut rt, "lyrics", 0.5);
        wait(&mut rt, 0.3);
        go(&mut rt, 44_300);
        rt.frame(STEP);
        rt.frame(STEP);
        assert!((middle(&rt, "verse-5") - CENTER).abs() < 1.5, "{}", middle(&rt, "verse-5"));
    }

    #[test]
    fn a_song_without_lyrics_takes_little_room() {
        let mut rt = singing(1000);
        let song = rt.state.now.track.clone().unwrap();
        let tall = |rt: &mut Runtime<Island>, words| {
            rt.state.live.lyrics.pretend(&song, words);
            rt.update(|_, tx| tx.request_poll());
            wait(rt, 0.6);
            at(rt, "island").unwrap()[3] - OPEN.1
        };
        assert_eq!(tall(&mut rt, Words::Missing), 0.0);
        click(&mut rt, "lyrics", 0.5);
        for words in [Words::Missing, Words::Instrumental, Words::Silent, Words::Looking] {
            assert_eq!(tall(&mut rt, words), LOW);
        }
        assert_eq!(tall(&mut rt, Words::Plain(vec!["pula".to_string(); 40].into())), TALL);
        // The next song does not make it go up and down
        assert_eq!((tall(&mut rt, Words::Looking), tall(&mut rt, Words::Missing)), (TALL, LOW));
        // Nor is there any of it without music, or turned off
        crate::settings::change(|s| s.lyrics = false);
        rt.state.hub.restyle();
        wait(&mut rt, 0.6);
        assert_eq!((at(&rt, "lyrics"), at(&rt, "island").unwrap()[3]), (None, OPEN.1));
    }

    /// What is sent out is only for who looks at it
    #[test]
    fn nothing_is_asked_with_it_closed() {
        let mut rt = singing(1000);
        let other = track(true).map(|t| Track { title: "Outra".into(), ..t });
        let asked = |rt: &Runtime<Island>| rt.state.live.lyrics.asked();
        rt.update(|s, _| s.live.play(other.clone()));
        wait(&mut rt, 0.3);
        assert_eq!(asked(&rt).as_deref(), Some("A song"), "the button was not pressed");
        click(&mut rt, "lyrics", 0.5);
        wait(&mut rt, 0.3);
        assert_eq!(asked(&rt).as_deref(), Some("Outra"));
        rt.pointer_leave();
        wait(&mut rt, 0.8);
        rt.update(|s, _| s.live.play(track(true)));
        wait(&mut rt, 0.3);
        assert_eq!(asked(&rt).as_deref(), Some("Outra"), "it is closed");
    }
}
