//! The words of what is playing, from LRCLIB (lrclib.net): free, open, and without a key. It is only
//! asked while the lyrics are on the screen (`verses.rs`), one question at a time. The answers stay in
//! memory, the ones that found nothing too, and never on the disk.
//!
//! The wrong words are worse than none: an answer has to have the same title and artist, and only
//! moves with the music when it is as long as what plays.
use crate::media::Track;
use crate::stremio::encode;
use crate::yt;
use rune::Waker;
use serde_json::Value;
use std::collections::VecDeque;
use std::io::Read;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const SERVICE: &str = "https://lrclib.net/api/";
/// Who goes through many songs only asks for the one where it stops. Players also tell the title
/// and the length of a new one in pieces
const PAUSE: Duration = Duration::from_millis(500);
/// Between two questions about the same song
const BETWEEN: Duration = Duration::from_millis(250);
/// After no answer. The service may ask for more
const REST: Duration = Duration::from_secs(30);
/// Songs
const KEPT: usize = 60;
/// Of an answer, in bytes
const MOST: u64 = 4 << 20;
/// Of a song, and letters of one of them
const LINES: usize = 1000;
const LETTERS: usize = 300;
/// How many seconds longer or shorter the same recording can be, and the same words
const SAME: f64 = 3.0;
const ALIKE: f64 = 30.0;
/// A silence shorter than this is only a breath
const BREATH: Duration = Duration::from_secs(3);

/// Without words it is a pause in the singing
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub at: Duration,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Words {
    Looking,
    Synced(Arc<Vec<Line>>),
    /// Nobody knows when each one is sung
    Plain(Arc<Vec<String>>),
    Instrumental,
    Missing,
    /// LRCLIB did not answer, which says nothing about the song
    Silent,
}

/// What a question is about
#[derive(Clone, Debug, Default, PartialEq)]
struct Song {
    title: String,
    artist: String,
    album: String,
    seconds: u64, // Zero when nobody knows
}

impl Song {
    fn of(t: &Track) -> Song {
        let cut = |s: &str| s.trim().chars().take(200).collect();
        Song { title: cut(&t.title), artist: cut(&t.artist), album: cut(&t.album), seconds: t.length.as_secs_f64().round() as u64 }
    }
}

struct Inner {
    song: Option<Song>,
    /// How many times only its length has changed
    longer: u8,
    words: Words,
    kept: VecDeque<(Song, Words)>,
    /// The question that is out
    child: Option<Child>,
    /// Until when nothing is asked
    rest: Option<Instant>,
}

pub struct Lyrics {
    inner: Mutex<Inner>,
    /// Changes with each song, so the old questions know nobody waits for them
    turn: AtomicU64,
    wakers: Mutex<Vec<Waker>>,
    /// One question at a time
    work: Mutex<()>,
}

/// After this many lengths, it is a live one
const LONGER: u8 = 3;

impl Default for Lyrics {
    fn default() -> Self {
        let inner = Inner { song: None, longer: 0, words: Words::Looking, kept: Default::default(), child: None, rest: None };
        Lyrics { inner: Mutex::new(inner), turn: Default::default(), wakers: Default::default(), work: Default::default() }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Lyrics {
    pub fn listen(&self, waker: Waker) {
        lock(&self.wakers).push(waker);
    }

    fn changed(&self) {
        for wake in lock(&self.wakers).iter() {
            wake();
        }
    }

    /// The words of this song, which are looked for if they are not known. Only for who shows them:
    /// this is what sends its name out
    pub fn of(self: &Arc<Self>, track: &Track) -> Words {
        let song = Song::of(track);
        let mut s = lock(&self.inner);
        let now = Instant::now();
        let rests = s.rest.is_some_and(|r| r > now);
        if s.song.as_ref() == Some(&song) && (s.words != Words::Silent || rests) {
            return s.words.clone();
        }
        // The right length can come a moment after the name. In a live one it never stops growing
        let same = s.song.as_ref().is_some_and(|o| (&o.title, &o.artist, &o.album) == (&song.title, &song.artist, &song.album) && o.seconds != song.seconds);
        if same && s.longer >= LONGER {
            return s.words.clone();
        }
        s.longer = if same { s.longer + 1 } else { 0 };
        let turn = self.turn.fetch_add(1, Ordering::AcqRel) + 1;
        if let Some(old) = &mut s.child {
            let _ = old.kill();
        }
        s.words = match s.kept.iter().find(|k| k.0 == song) {
            Some((_, words)) => words.clone(),
            None if questions(&song).is_empty() => Words::Missing,
            None if rests => Words::Silent,
            None => Words::Looking,
        };
        s.song = Some(song.clone());
        // Tests ask nobody
        if s.words == Words::Looking && !cfg!(test) {
            let me = self.clone();
            std::thread::spawn(move || {
                std::thread::sleep(PAUSE);
                me.look(turn, song);
            });
        }
        s.words.clone()
    }

    fn is_current(&self, turn: u64) -> bool {
        self.turn.load(Ordering::Acquire) == turn
    }

    fn look(&self, turn: u64, song: Song) {
        let _one = lock(&self.work);
        if !self.is_current(turn) {
            return;
        }
        let answer = find(&song, |what, about| self.ask(turn, what, about));
        let mut s = lock(&self.inner);
        // What stopped because the song changed says nothing
        if !self.is_current(turn) {
            return;
        }
        s.words = match answer {
            Ok(words) => {
                s.kept.truncate(KEPT - 1);
                s.kept.push_front((song, words.clone()));
                words
            }
            Err(rest) => {
                s.rest = Some(Instant::now() + rest);
                Words::Silent
            }
        };
        drop(s);
        self.changed();
    }

    /// `None` when it has none. Without an answer, for how long to leave it alone
    fn ask(&self, turn: u64, what: &str, about: &[(&str, &str)]) -> Result<Option<Value>, Duration> {
        let mut child = {
            let mut s = lock(&self.inner);
            if !self.is_current(turn) {
                return Err(REST);
            }
            let mut child = yt::curl()
                .args(["-g", "--compressed", "--proto", "=https", "--connect-timeout", "6", "--max-time", "15", "--max-filesize", "4000000"])
                .args(["-A", "Metal", "-w", "\n%{http_code} %header{retry-after}", "--", &address(what, about)])
                .stdout(Stdio::piped()).spawn().map_err(|_| REST)?;
            let out = child.stdout.take();
            s.child = Some(child);
            out.ok_or(REST)?
        };
        // The lock is free meanwhile, and who changes the song ends this
        let mut bytes = vec![];
        let _ = child.by_ref().take(MOST).read_to_end(&mut bytes);
        drop(child);
        if let Some(mut done) = lock(&self.inner).child.take() {
            let _ = done.wait();
        }
        read(&String::from_utf8_lossy(&bytes))
    }

    #[cfg(test)]
    pub fn asked(&self) -> Option<String> {
        lock(&self.inner).song.as_ref().map(|s| s.title.clone())
    }

    #[cfg(any(test, debug_assertions))]
    pub fn pretend(&self, track: &Track, words: Words) {
        let mut s = lock(&self.inner);
        (s.song, s.words) = (Some(Song::of(track)), words);
        drop(s);
        self.changed();
    }
}

fn address(what: &str, about: &[(&str, &str)]) -> String {
    let about: Vec<String> = about.iter().map(|(name, value)| format!("{name}={}", encode(value))).collect();
    format!("{SERVICE}{what}?{}", about.join("&"))
}

/// The answer, with its number and for how long to wait in a last line
fn read(out: &str) -> Result<Option<Value>, Duration> {
    let (body, end) = out.rsplit_once('\n').ok_or(REST)?;
    let mut end = end.split_whitespace();
    match end.next().and_then(|n| n.parse::<u32>().ok()) {
        Some(200) => serde_json::from_str(body).map(Some).map_err(|_| REST),
        // What it does not understand now, it never will
        Some(400 | 404) => Ok(None),
        _ => {
            let asked = end.next().and_then(|n| n.parse().ok()).unwrap_or(0);
            Err(Duration::from_secs(asked + asked / 5).clamp(REST, Duration::from_secs(3600)))
        }
    }
}

type Ask<'a> = dyn FnMut(&str, &[(&str, &str)]) -> Result<Option<Value>, Duration> + 'a;

/// First the exact one, and then the closest of a search
fn find(song: &Song, mut ask: impl FnMut(&str, &[(&str, &str)]) -> Result<Option<Value>, Duration>) -> Result<Words, Duration> {
    let ask: &mut Ask = &mut ask;
    let mut first = true;
    let mut ask = |what: &str, about: &[(&str, &str)]| {
        if !std::mem::take(&mut first) && !cfg!(test) {
            std::thread::sleep(BETWEEN);
        }
        ask(what, about)
    };
    for (title, artist) in questions(song) {
        let seconds = song.seconds.to_string();
        let mut about = vec![("track_name", title.as_str()), ("artist_name", artist.as_str())];
        if !song.album.is_empty() {
            about.push(("album_name", &song.album));
        }
        if (1..=3600).contains(&song.seconds) {
            about.push(("duration", &seconds));
        }
        let exact = ask("get", &about)?.and_then(|v| judge(&v, &title, &artist, song.seconds));
        if let Some(Found { words: words @ Words::Synced(_), .. }) = exact {
            return Ok(words);
        }
        let (core, one) = (tidy(&title, false).0, first_name(&artist));
        let more = ask("search", &[("track_name", &core), ("artist_name", &one)])?;
        let more = more.iter().filter_map(Value::as_array).flatten().filter_map(|v| judge(v, &title, &artist, song.seconds));
        let best = exact.into_iter().chain(more).min_by(|a, b| (a.rank, a.off).partial_cmp(&(b.rank, b.off)).unwrap_or(std::cmp::Ordering::Equal));
        if let Some(best) = best {
            return Ok(best.words);
        }
    }
    Ok(Words::Missing)
}

struct Found {
    rank: u8, // The lowest is the best
    off: f64, // Seconds
    words: Words,
}

/// What an answer is worth for this song, if it is about it
fn judge(v: &Value, title: &str, artist: &str, seconds: u64) -> Option<Found> {
    let text = |name: &str| v[name].as_str().unwrap_or("");
    let ((mine, how), (its, its_how)) = (tidy(title, false), tidy(text("trackName"), false));
    if flat(&mine) != flat(&its) || !same_artist(artist, text("artistName")) {
        return None;
    }
    // Without a length nobody knows whether it is the same recording. Live it has another time
    let off = v["duration"].as_f64().filter(|d| *d > 0.0 && seconds > 0).map(|d| (d - seconds as f64).abs());
    let same = off.is_some_and(|o| o <= SAME) && how == its_how;
    if off.is_some_and(|o| o > ALIKE) {
        return None;
    }
    let off = off.unwrap_or(ALIKE);
    let synced = parse(text("syncedLyrics"));
    let timed = synced.iter().filter(|l| !l.text.is_empty()).count() > 1;
    if same && timed {
        return Some(Found { rank: 0, off, words: Words::Synced(Arc::new(synced)) });
    }
    let mut lines = plain(text("plainLyrics"));
    if lines.is_empty() && timed {
        lines = plain(&synced.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n"));
    }
    if !lines.is_empty() {
        return Some(Found { rank: 1, off, words: Words::Plain(Arc::new(lines)) });
    }
    (same && v["instrumental"] == true).then_some(Found { rank: 2, off, words: Words::Instrumental })
}

// ---- Names ----

/// Letters and numbers, without accents, to compare
fn flat(s: &str) -> String {
    let out: String = s.to_lowercase().chars().filter_map(plainer).flat_map(|c| if c == '&' { vec!['a', 'n', 'd'] } else { vec![c] }).filter(|c| c.is_alphanumeric()).collect();
    if out.is_empty() { s.trim().to_lowercase() } else { out }
}

fn plainer(c: char) -> Option<char> {
    Some(match c {
        '\u{300}'..='\u{36f}' => return None,
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    })
}

/// What is in brackets or after a dash
#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece {
    /// Of the name itself
    Own,
    /// About the file or the video: it is the same recording
    Noise,
    Guest,
    /// Another recording of the same words
    Live,
    Acoustic,
}

fn piece(s: &str, brackets: bool) -> Piece {
    const NOISE: [&str; 36] = [
        "official", "oficial", "music", "video", "videoclipe", "videoclip", "clip", "clipe", "audio", "lyric", "lyrics", "letra", "letras", "legendado", "legendada", "hd",
        "hq", "4k", "uhd", "visualizer", "visualiser", "mv", "version", "versao", "single", "radio", "album", "original", "explicit", "clean", "mono", "stereo", "full", "edit",
        "traducao", "bonus",
    ];
    const FILL: [&str; 8] = ["with", "com", "and", "e", "the", "in", "em", "track"];
    let s: String = s.to_lowercase().chars().filter_map(plainer).collect();
    let words: Vec<&str> = s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let Some((&first, rest)) = words.split_first() else { return Piece::Noise };
    let number = |w: &str| w.chars().all(|c| c.is_ascii_digit());
    if words.iter().any(|w| w.starts_with("remaster")) || words.iter().any(|w| NOISE.contains(w)) && words.iter().all(|w| NOISE.contains(w) || FILL.contains(w) || number(w)) {
        return Piece::Noise;
    }
    // "Live at the Burrow", but not "Live Forever"
    let of = |all: &[&str]| all.contains(&first) && rest.first().is_none_or(|w| number(w) || ["at", "in", "from", "on", "em", "no", "na", "version", "versao", "session", "sessions", "live"].contains(w));
    if words.windows(2).any(|w| w == ["ao", "vivo"]) || of(&["live"]) {
        return Piece::Live;
    }
    if of(&["acoustic", "acustico", "acustica", "unplugged"]) || words == ["versao", "acustica"] {
        return Piece::Acoustic;
    }
    let part = first == "part" && rest.first().is_some_and(|w| !number(w) && !["i", "ii", "iii", "iv", "v", "one", "two", "three"].contains(w));
    if part || ["feat", "ft", "featuring", "participacao"].contains(&first) || brackets && !rest.is_empty() && ["with", "com"].contains(&first) {
        return Piece::Guest;
    }
    Piece::Own
}

const DASHES: [&str; 4] = [" - ", " – ", " — ", " | "];

/// The place of the first or the last dash, and what comes after it
fn dash(s: &str, last: bool) -> Option<(&str, &str)> {
    let places = DASHES.iter().filter_map(|d| if last { s.rfind(d) } else { s.find(d) }.map(|i| (i, i + d.len())));
    let (start, end) = if last { places.max() } else { places.min() }?;
    Some((&s[..start], &s[end..]))
}

/// The name without what players and videos add to it, and which recording that says it is. With
/// `whole` that one stays in the name
fn tidy(title: &str, whole: bool) -> (String, Option<Piece>) {
    let mut how = None;
    let mut goes = |p: Piece| {
        let other = matches!(p, Piece::Live | Piece::Acoustic);
        if other {
            how = how.or(Some(p));
        }
        p != Piece::Own && !(other && whole)
    };
    let (mut out, mut rest) = (String::new(), title);
    while let Some(open) = rest.find(['(', '[', '{']) {
        let mut deep = 0;
        let close = rest[open..].char_indices().find(|(_, c)| {
            deep += match c { '(' | '[' | '{' => 1, ')' | ']' | '}' => -1, _ => 0 };
            deep == 0
        });
        // Cut by who wrote it
        let Some((close, _)) = close else { break };
        let (inside, end) = (&rest[open + 1..open + close], open + close + 1);
        out += if goes(piece(inside, true)) { &rest[..open] } else { &rest[..end] };
        rest = &rest[end..];
    }
    out += rest;
    while let Some((before, after)) = dash(&out, true) {
        if before.trim().is_empty() || !goes(piece(after, false)) {
            break;
        }
        out.truncate(before.len());
    }
    // A guest without brackets goes up to the next dash
    let low = out.to_ascii_lowercase();
    if let Some(at) = [" feat. ", " feat ", " ft. ", " ft ", " featuring "].iter().filter_map(|f| low.find(f)).min() {
        let after = dash(&out[at..], false).map(|(guest, _)| out[at + guest.len()..].to_string()).unwrap_or_default();
        out.truncate(at);
        out += &after;
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() { (title.trim().to_string(), how) } else { (out, how) }
}

/// The name of who sings, from the one of a channel
fn singer(artist: &str) -> &str {
    let mut out = artist.trim();
    for end in [" - Topic", "VEVO", " Oficial", " Official"] {
        let at = out.len().saturating_sub(end.len());
        if at > 0 && out.is_char_boundary(at) && out[at..].eq_ignore_ascii_case(end) {
            out = out[..at].trim_end();
        }
    }
    out
}

fn names(artist: &str) -> Vec<String> {
    let low = singer(artist).to_lowercase();
    let mut all = vec![low.clone()];
    for cut in [",", ";", "/", "&", " + ", " feat", " ft", " x ", " e ", " and ", " with "] {
        all = all.iter().flat_map(|n| n.split(cut)).map(str::to_string).collect();
    }
    all.push(low);
    all.iter().map(|n| n.trim_matches(|c: char| c == '.' || c.is_whitespace())).filter(|n| !n.is_empty()).map(flat).collect()
}

/// Any of them in common, as each place lists the guests in its own way
fn same_artist(a: &str, b: &str) -> bool {
    let b = names(b);
    names(a).iter().any(|n| b.contains(n))
}

fn first_name(artist: &str) -> String {
    let end = [",", ";", " feat", " ft.", " & "].iter().filter_map(|c| artist.find(c)).filter(|i| *i > 0).min().unwrap_or(artist.len());
    artist[..end].trim().to_string()
}

/// The titles and artists this could be, the most likely first
fn questions(song: &Song) -> Vec<(String, String)> {
    let artist = singer(&song.artist).to_string();
    // What comes after who sings is the name, even if it looks like something else. In a video it is
    // written better than in its channel
    if let Some((who, name)) = dash(&song.title, false).filter(|(who, name)| !name.trim().is_empty() && !artist.is_empty() && same_artist(who, &artist)) {
        return vec![(tidy(name, true).0, tidy(who, true).0)];
    }
    let title = tidy(&song.title, true).0;
    if title.is_empty() {
        return vec![];
    }
    let both = dash(&title, false).filter(|(_, after)| piece(after, false) == Piece::Own).map(|(a, b)| (a.trim().to_string(), b.trim().to_string()));
    match both.filter(|(a, b)| !a.is_empty() && !b.is_empty()) {
        Some((who, name)) if artist.is_empty() => vec![(name, who)],
        Some((name, who)) if same_artist(&who, &artist) => vec![(name, artist)],
        // Only players of music know the album
        Some((who, name)) => {
            let mut all = vec![(title.clone(), artist), (name, who)];
            if song.album.is_empty() {
                all.reverse();
            }
            all
        }
        None if artist.is_empty() => vec![],
        None => vec![(title, artist)],
    }
}

// ---- Lines ----

/// Only what can be shown
fn clean(s: &str) -> String {
    let odd = |c: char| c.is_control() || matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}');
    let words: Vec<&str> = s.split_whitespace().collect();
    words.join(" ").chars().filter(|c| !odd(*c)).take(LETTERS).collect()
}

fn plain(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for line in text.lines().map(clean) {
        // One empty line is enough between two verses
        if out.len() < LINES && !(line.is_empty() && out.last().is_none_or(|l| l.is_empty())) {
            out.push(line);
        }
    }
    out.pop_if(|l| l.is_empty());
    out
}

/// `01:23`, `01:23.45`, `01:23.456` or `01:23:45`
fn stamp(s: &str) -> Option<Duration> {
    let number = |s: &str, most: usize| (!s.is_empty() && s.len() <= most && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<u64>().ok()).flatten();
    let (minutes, rest) = s.trim().split_once(':')?;
    let (seconds, part) = rest.split_once(['.', ':', ',']).unwrap_or((rest, "0"));
    let seconds = number(seconds, 2).filter(|s| *s < 60)?;
    let thousandths = number(part, 3)? * [100, 10, 1][part.len() - 1];
    Some(Duration::from_millis((number(minutes, 3)? * 60 + seconds) * 1000 + thousandths))
}

/// Some files also have the time of each word, as in `<00:12.30>`
fn without_stamps(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(open) = rest.find('<') {
        let end = rest[open..].find('>').map(|i| open + i).filter(|end| stamp(&rest[open + 1..*end]).is_some());
        out += &rest[..open];
        match end {
            Some(end) => rest = &rest[end + 1..],
            None => {
                out.push('<');
                rest = &rest[open + 1..];
            }
        }
    }
    out + rest
}

/// The lines of an LRC file in the order they are sung. What is not one is skipped
pub fn parse(text: &str) -> Vec<Line> {
    let (mut lines, mut offset) = (vec![], 0i64);
    for line in text.lines().take(LINES) {
        let mut rest = line.trim_start_matches('\u{feff}').trim();
        let mut times = vec![];
        while let Some((inside, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(at) = stamp(inside) else {
                if let Some((_, by)) = inside.split_once(':').filter(|(name, _)| name.trim().eq_ignore_ascii_case("offset")) {
                    offset = by.trim().parse().unwrap_or(0i64).clamp(-60_000, 60_000);
                }
                break;
            };
            times.push(at);
            rest = after.trim_start();
        }
        let text = if times.is_empty() { String::new() } else { clean(&without_stamps(rest)) };
        lines.extend(times.into_iter().map(|at| Line { at, text: text.clone() }));
        lines.truncate(LINES);
    }
    // With more of it the words come sooner
    for l in &mut lines {
        l.at = Duration::from_millis((l.at.as_millis() as i64 - offset).max(0) as u64);
    }
    lines.sort_by_key(|l| l.at);
    pauses(lines)
}

/// One line for each time, and only the pauses that last
fn pauses(lines: Vec<Line>) -> Vec<Line> {
    let mut out: Vec<Line> = vec![];
    for line in lines {
        match out.last_mut() {
            Some(last) if last.at == line.at => {
                // A translation comes with the same time
                if last.text.is_empty() {
                    last.text = line.text;
                } else if !line.text.is_empty() && last.text != line.text && last.text.len() < LETTERS * 4 {
                    last.text += "\n";
                    last.text += &line.text;
                }
            }
            Some(last) if last.text.is_empty() && line.text.is_empty() => {}
            _ => out.push(line),
        }
    }
    if out.first().is_some_and(|l| !l.text.is_empty() && l.at > BREATH) {
        out.insert(0, Line { at: Duration::ZERO, text: String::new() });
    }
    let next: Vec<Option<Duration>> = out.iter().skip(1).map(|l| Some(l.at)).chain([None]).collect();
    let mut next = next.into_iter();
    out.retain(|l| {
        let end = next.next().flatten();
        !l.text.is_empty() || end.is_none_or(|e| e - l.at >= BREATH)
    });
    out
}

/// Of the line that is sung at `now`. `before` is the one of a moment ago: players correct
/// themselves by a bit all the time, and it does not go back for that
pub fn current(lines: &[Line], now: Duration, before: Option<usize>) -> Option<usize> {
    const BIT: Duration = Duration::from_millis(400);
    let at = lines.partition_point(|l| l.at <= now).checked_sub(1);
    let next = at.map_or(0, |a| a + 1);
    match before {
        Some(b) if b == next && lines.get(b).is_some_and(|l| l.at.saturating_sub(now) < BIT) => before,
        _ => at,
    }
}

/// A song that nobody sings, for the pictures and the tests
#[cfg(any(test, debug_assertions))]
pub const SAMPLE: &str = "[ar:Coelhinho]\n[00:08.00]Acordou na barra um coelho de metal\n[00:12.50]Deu dois pulos e parou no meu sinal\n[00:16.80]\n\
    [00:40.00]Polido de luz, de orelha em pé\n[00:44.20]Pergunta pro relógio que horas é\n[00:48.60]E o relógio, que é redondo e não tem pressa nenhuma, só responde girando\n\
    [00:54.00]Pula, pula, coelhinho de estanho\n[00:58.30]Que a janela não tem mais tamanho\n[01:02.70]Uma cenoura no canto da tela\n[01:07.00]E ele volta correndo por ela\n\
    [01:11.40]Dorme, dorme, que o dock já dormiu\n[01:16.00]Quem apagou a luz ninguém viu\n[01:21.00]";

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn times(text: &str) -> Vec<(u64, String)> {
        parse(text).into_iter().map(|l| (l.at.as_millis() as u64, l.text)).collect()
    }

    fn is(got: Vec<(u64, String)>, want: &[(u64, &str)]) {
        assert_eq!(got.iter().map(|(t, s)| (*t, s.as_str())).collect::<Vec<_>>(), want);
    }

    #[test]
    fn reads_the_times() {
        is(times("[00:01.50]um\n[00:02.345]dois\n[00:03]três\n[00:04:20]quatro\n[00:05.1]cinco"), &[(1500, "um"), (2345, "dois"), (3000, "três"), (4200, "quatro"), (5100, "cinco")]);
        // A line that is sung many times, out of order
        is(times("[00:09.00][00:01.00] pula\r\n[00:05.00]corre\r\n"), &[(1000, "pula"), (5000, "corre"), (9000, "pula")]);
        // The time of each word
        is(times("[00:01.00] <00:01.00> o <00:01.40> coelho <00:02.00>\n[00:03.00]<3 cenoura > feno"), &[(1000, "o coelho"), (3000, "<3 cenoura > feno")]);
        is(times("[00:01.00]pula\n[00:01.00]hop\n[00:02.00]fim"), &[(1000, "pula\nhop"), (2000, "fim")]);
    }

    #[test]
    fn the_whole_song_can_come_sooner_or_later() {
        is(times("[offset:+500]\n[00:02.00]a\n[00:00.10]b"), &[(0, "b"), (1500, "a")]);
        is(times("[00:02.00]a\n[offset: -500]"), &[(2500, "a")]);
        is(times("[offset:x]\n[00:02.00]a"), &[(2000, "a")]);
    }

    #[test]
    fn only_long_silences_are_pauses() {
        is(times("[00:10.00]a\n[00:12.00]\n[00:13.00]b\n[00:15.00]\n[00:16.00]\n[00:30.00]c\n[00:33.00]"), &[(0, ""), (10_000, "a"), (13_000, "b"), (15_000, ""), (30_000, "c"), (33_000, "")]);
    }

    #[test]
    fn what_is_broken_is_skipped() {
        is(times(""), &[]);
        is(times("sem tempo\n[ti:Nome]\n[00:61.00]a\n[xx:10]b\n[00:01.00c\n[:]\n[]\n[1:2:3:4]\n[-1:00]\n[00:02.00]ok [refrão]\n[99999999999:00]x\n[00:01.2345]y\n[é:ã]"), &[(2000, "ok [refrão]")]);
        assert_eq!(times(&"[00:01.00]".repeat(5000)).len(), 1);
        assert!(times(&(0..5000).map(|i| format!("[{:02}:{:02}.00]a\n", i / 60, i % 60)).collect::<String>()).len() <= LINES);
        is(times(&format!("[00:01.00]a\u{202e}\u{7}{}", "b".repeat(9999))), &[(1000, &format!("a{}", "b".repeat(LETTERS - 1)))]);
    }

    #[test]
    fn knows_which_line_is_sung() {
        let lines = parse(SAMPLE);
        let at = |ms: u64, before| current(&lines, Duration::from_millis(ms), before);
        assert_eq!((at(0, None), at(7999, None), at(8000, None), at(999_999, None)), (Some(0), Some(0), Some(1), Some(lines.len() - 1)));
        assert_eq!(current(&lines[1..], Duration::ZERO, None), None);
        // The player corrects itself, and someone goes back
        assert_eq!((at(12_300, Some(2)), at(9000, Some(2)), at(12_300, Some(5))), (Some(2), Some(1), Some(1)));
        assert_eq!(current(&[], Duration::ZERO, Some(3)), None);
    }

    #[test]
    fn titles_lose_what_is_not_the_name() {
        for (title, whole, core) in [
            ("Orelha (Remastered 2011)", "Orelha", "Orelha"),
            ("Orelha - 2011 Remaster", "Orelha", "Orelha"),
            ("Orelha - Ao Vivo", "Orelha - Ao Vivo", "Orelha"),
            ("Orelha (Live at the Burrow)", "Orelha (Live at the Burrow)", "Orelha"),
            ("Orelha [Official Music Video] [4K]", "Orelha", "Orelha"),
            ("Metal - Orelha (Clipe Oficial) | Letra", "Metal - Orelha", "Metal - Orelha"),
            ("Orelha (feat. Lebre) [Lyric Video]", "Orelha", "Orelha"),
            ("Orelha (part. Lebre)", "Orelha", "Orelha"),
            ("Metal ft. Lebre - Orelha", "Metal - Orelha", "Metal - Orelha"),
            // These are the name
            ("Coelho - Live Forever", "Coelho - Live Forever", "Coelho - Live Forever"),
            ("Coelho - I Want to Live", "Coelho - I Want to Live", "Coelho - I Want to Live"),
            ("Orelha (Part 2)", "Orelha (Part 2)", "Orelha (Part 2)"),
            ("Orelha, Pt. 1 (1999)", "Orelha, Pt. 1 (1999)", "Orelha, Pt. 1 (1999)"),
            ("(Pula) Orelha", "(Pula) Orelha", "(Pula) Orelha"),
            ("Orelha (Remix do Dock)", "Orelha (Remix do Dock)", "Orelha (Remix do Dock)"),
            ("Video", "Video", "Video"),
            ("(Official Video)", "(Official Video)", "(Official Video)"),
            ("Orelha (Official", "Orelha (Official", "Orelha (Official"),
            ("", "", ""),
        ] {
            assert_eq!((tidy(title, true).0.as_str(), tidy(title, false).0.as_str()), (whole, core), "{title}");
        }
        assert_eq!((tidy("Orelha - Ao Vivo", true).1, tidy("Orelha (Acústico)", false).1, tidy("Orelha", true).1), (Some(Piece::Live), Some(Piece::Acoustic), None));
    }

    #[test]
    fn knows_who_sings_in_a_video() {
        let asks = |title: &str, artist: &str, album: &str| questions(&Song { title: title.into(), artist: artist.into(), album: album.into(), seconds: 90 });
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(asks("Metal Bunny - Orelha (Official Video)", "MetalBunnyVEVO", ""), [pair("Orelha", "Metal Bunny")]);
        assert_eq!(asks("Metal Bunny - Radio", "Metal Bunny", ""), [pair("Radio", "Metal Bunny")]);
        assert_eq!(asks("Orelha - Metal Bunny", "Metal Bunny", ""), [pair("Orelha", "Metal Bunny")]);
        assert_eq!(asks("Orelha", "Metal Bunny - Topic", ""), [pair("Orelha", "Metal Bunny")]);
        assert_eq!(asks("Orelha - Ao Vivo", "Metal Bunny", "Toca"), [pair("Orelha - Ao Vivo", "Metal Bunny")]);
        assert_eq!(asks("Metal Bunny - Orelha", "Um canal", ""), [pair("Orelha", "Metal Bunny"), pair("Metal Bunny - Orelha", "Um canal")]);
        assert_eq!(asks("Suíte - Orelha", "Metal Bunny", "Toca")[0], pair("Suíte - Orelha", "Metal Bunny"));
        assert_eq!(asks("Metal Bunny - Orelha", "", ""), [pair("Orelha", "Metal Bunny")]);
        // Nobody to ask about
        assert!(asks("video.mp4", "", "").is_empty() && asks("", "Metal Bunny", "").is_empty());
        assert!(same_artist("Metal Bunny, Lebre", "Lebre & Coelho") && same_artist("Coêlho", "coelho") && !same_artist("Metal Bunny", "Metal") && !same_artist("", ""));
    }

    fn record(title: &str, artist: &str, seconds: f64, synced: bool) -> Value {
        json!({ "trackName": title, "artistName": artist, "duration": seconds, "instrumental": false, "plainLyrics": "um\ndois\n\n\n\ntrês\n", "syncedLyrics": synced.then_some(SAMPLE) })
    }

    #[test]
    fn a_doubtful_answer_is_refused() {
        let worth = |v: &Value, seconds| judge(v, "Orelha", "Metal Bunny", seconds).map(|f| f.rank);
        let r = |title: &str, artist: &str, seconds| record(title, artist, seconds, true);
        assert_eq!(worth(&r("Orelha (Remastered)", "Metal Bunny feat. Lebre", 91.4), 90), Some(0));
        assert_eq!((worth(&r("Orelha Dois", "Metal Bunny", 90.0), 90), worth(&r("Orelha", "Outra Banda", 90.0), 90), worth(&r("Orelha", "Metal Bunny", 300.0), 90)), (None, None, None));
        // Its words, but at another time
        assert_eq!((worth(&r("Orelha", "Metal Bunny", 100.0), 90), worth(&r("Orelha - Ao Vivo", "Metal Bunny", 90.0), 90), worth(&r("Orelha", "Metal Bunny", 90.0), 0)), (Some(1), Some(1), Some(1)));
        assert_eq!(worth(&json!({ "trackName": "Orelha", "artistName": "Metal Bunny", "duration": 90, "instrumental": true, "plainLyrics": null }), 90), Some(2));
        for odd in [json!(null), json!([1]), json!("x"), json!({ "trackName": 3 }), json!({ "trackName": "Orelha", "artistName": "Metal Bunny", "duration": "x", "syncedLyrics": [] })] {
            assert_eq!(worth(&odd, 90), None);
        }
        assert_eq!(plain("\n\num\ndois\n\n\n\ntrês\n\n"), ["um", "dois", "", "três"]);
    }

    #[test]
    fn asks_for_the_exact_one_and_then_for_the_closest() {
        let song = Song { title: "Orelha (Ao Vivo)".into(), artist: "Metal Bunny".into(), album: "Toca & Cia".into(), seconds: 90 };
        let mut asked = vec![];
        let live = |s, synced| record("Orelha - Ao Vivo", "Metal Bunny", s, synced);
        let words = find(&song, |what, about| {
            asked.push(address(what, about));
            Ok(Some(if what == "get" { live(90.0, false) } else { json!([live(92.0, true), live(89.5, true), record("Orelha", "Metal Bunny", 90.0, true)]) }))
        });
        assert!(matches!(words, Ok(Words::Synced(_))));
        assert_eq!(asked, [
            "https://lrclib.net/api/get?track_name=Orelha%20%28Ao%20Vivo%29&artist_name=Metal%20Bunny&album_name=Toca%20%26%20Cia&duration=90",
            "https://lrclib.net/api/search?track_name=Orelha&artist_name=Metal%20Bunny",
        ]);
        let mut count = 0;
        let mut only = |answer: Result<Option<Value>, Duration>| {
            count = 0;
            (find(&song, |_, _| { count += 1; answer.clone() }), count)
        };
        assert_eq!(only(Ok(Some(live(90.0, true)))), (Ok(Words::Synced(Arc::new(parse(SAMPLE)))), 1));
        assert_eq!(only(Ok(None)), (Ok(Words::Missing), 2));
        assert_eq!(only(Err(REST)), (Err(REST), 1));
    }

    #[test]
    fn a_live_song_that_keeps_growing_is_not_asked_all_the_time() {
        let all = Arc::new(Lyrics::default());
        let mut t = crate::island::tests::track(true).unwrap();
        for seconds in 100..200 {
            t.length = Duration::from_secs(seconds);
            all.of(&t);
        }
        assert_eq!(all.turn.load(Ordering::Acquire), 1 + LONGER as u64);
        // Another one is
        t.title = "Another".into();
        all.of(&t);
        assert_eq!(all.turn.load(Ordering::Acquire), 2 + LONGER as u64);
    }

    #[test]
    fn it_waits_as_long_as_it_is_told() {
        assert_eq!(read("{\"a\":\n1}\n200 "), Ok(Some(json!({ "a": 1 }))));
        assert_eq!((read("{}\n404 "), read("no\n400")), (Ok(None), Ok(None)));
        assert_eq!((read("{}\n429 100"), read("\n503 1"), read("\n429 999999999"), read("\n000 "), read(""), read("<html>\n200 ")),
            (Err(Duration::from_secs(120)), Err(REST), Err(Duration::from_secs(3600)), Err(REST), Err(REST), Err(REST)));
    }

    /// Asks LRCLIB about the song of its own manual: cargo test -- --ignored. Tells only the shape
    #[test]
    #[ignore]
    fn asks_the_service() {
        let lyrics = Lyrics::default();
        let look = |title: &str, artist: &str, seconds| {
            let song = Song { title: title.into(), artist: artist.into(), album: String::new(), seconds };
            find(&song, |what, about| lyrics.ask(0, what, about))
        };
        for (title, artist) in [("I Want to Live", "Borislav Slavov"), ("Borislav Slavov - I Want to Live (Official Video)", "Some Channel")] {
            let Ok(Words::Synced(lines)) = look(title, artist, 233) else { panic!("no times") };
            println!("{} lines, from {:?} to {:?}", lines.len(), lines[0].at, lines.last().unwrap().at);
            assert!(lines.len() > 5 && lines.is_sorted_by_key(|l| l.at) && lines.last().unwrap().at < Duration::from_secs(240));
        }
        assert!(matches!(look("I Want to Live", "Borislav Slavov", 250), Ok(Words::Plain(_))));
        assert_eq!(look("Orelha de Estanho Polido", "Coelhinho do Metal", 90), Ok(Words::Missing));
    }
}
