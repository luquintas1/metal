//! YouTube in the spotlight: `/yt lofi` lists the videos, the pictures come in one by one and Enter
//! plays in mpv. Everything slow runs in other threads.
use crate::lang::tr;
use crate::look::*;
use crate::{folder, home, local, sys};
use rune::{El, Image, ImageCache, SurfaceFit, Waker, el};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// Of a row, with its picture
pub const ROW: f32 = 66.0;
/// Rows on the screen. The others come up with the arrows
pub const SHOWN: usize = 8;
const PICTURE: (f32, f32) = (96.0, 54.0);
/// Without a new letter for this long, the search goes out
const PAUSE: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub about: String,
    pub length: String, // "3:21", or tr("ao vivo", "live")
}

#[derive(Default)]
struct State {
    asked: String,
    answered: String,
    videos: Arc<Vec<Video>>,
    pictures: HashMap<String, Image>,
}

#[derive(Default)]
pub struct Youtube {
    state: Mutex<State>,
    /// Changes with each search, so the old ones know nobody waits for them
    turn: AtomicU64,
    version: AtomicU64,
    waker: OnceLock<Waker>,
}

/// What comes after `/yt`, if that is what was typed
pub fn wanted(typed: &str) -> Option<&str> {
    let (word, rest) = typed.trim().split_once(char::is_whitespace)?;
    word.eq_ignore_ascii_case("/yt").then_some(rest.trim())
}

impl Youtube {
    pub fn listen(&self, waker: Waker) {
        let _ = self.waker.set(waker);
    }

    /// Grows when there is something new to show
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn changed(&self) {
        self.version.fetch_add(1, Ordering::Release);
        if let Some(wake) = self.waker.get() {
            wake();
        }
    }

    /// The videos of the last search, and whether a newer one is on its way
    pub fn videos(&self) -> (Arc<Vec<Video>>, bool) {
        let s = self.state();
        (s.videos.clone(), s.asked != s.answered)
    }

    /// The videos that can be played: the ones that answer what is typed now
    pub fn ready(&self) -> Arc<Vec<Video>> {
        let (videos, waiting) = self.videos();
        if waiting { Arc::default() } else { videos }
    }

    pub fn clear(&self) {
        self.turn.fetch_add(1, Ordering::AcqRel);
        *self.state() = State::default();
    }

    pub fn search(self: &Arc<Self>, query: &str) {
        {
            let mut s = self.state();
            if s.asked == query {
                return;
            }
            s.asked = query.into();
        }
        let turn = self.turn.fetch_add(1, Ordering::AcqRel) + 1;
        let (me, query) = (self.clone(), query.to_string());
        std::thread::spawn(move || {
            std::thread::sleep(PAUSE);
            if me.is_current(turn) {
                me.answer(turn, query);
            }
        });
    }

    fn is_current(&self, turn: u64) -> bool {
        self.turn.load(Ordering::Acquire) == turn
    }

    fn answer(&self, turn: u64, query: String) {
        // yt-dlp takes five times longer, but it is kept up to date when YouTube changes
        let videos = ask(&query).filter(|v| !v.is_empty()).or_else(|| self.is_current(turn).then(|| ask_yt_dlp(&query)));
        let missing: Vec<String> = {
            let mut s = self.state();
            if !self.is_current(turn) {
                return;
            }
            s.answered = query;
            s.videos = Arc::new(videos.unwrap_or_default());
            let videos = s.videos.clone();
            s.pictures.retain(|id, _| videos.iter().any(|v| v.id == *id));
            videos.iter().map(|v| v.id.clone()).filter(|id| !s.pictures.contains_key(id)).collect()
        };
        self.changed();
        self.fetch_pictures(turn, &missing);
    }

    fn fetch_pictures(&self, turn: u64, ids: &[String]) {
        let files: Vec<_> = ids.iter().map(|id| (id.clone(), format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"))).collect();
        pictures(&format!("metal-yt-{}-{turn}", std::process::id()), &files, || self.is_current(turn), |id, image| {
            self.state().pictures.insert(id, image);
            self.changed();
        });
    }

    pub fn picture(&self, v: &Video) -> El {
        let (w, h) = PICTURE;
        let mut out = el().size(w, h).clip_rounded(radius() * 0.4).fill(raised()).center();
        out = match self.state().pictures.get(&v.id) {
            Some(image) => out.child(fades(el().key("picture")).size(w, h).pixels_fit(image.pixels(), SurfaceFit::Fill)),
            None => out.child(at_once(t("▶", BODY, faint()))),
        };
        if v.length.is_empty() {
            return out;
        }
        let length = el().h(15.0).px(4.0).radius(4.0).center().fill(bg().alpha(0.85)).child(t(v.length.clone(), SMALL, ink()));
        out.child(length.pin(None, None, Some(3.0), Some(3.0)))
    }

    #[cfg(test)]
    pub fn pretend(&self, query: &str, count: usize) {
        let videos = (0..count).map(|i| Video { id: i.to_string(), title: format!("Video {i}"), ..Default::default() }).collect();
        *self.state() = State { asked: query.into(), answered: query.into(), videos: Arc::new(videos), ..Default::default() };
    }

    /// Without the pause and the threads, for the pictures of the README
    #[cfg(debug_assertions)]
    pub fn search_now(&self, query: &str) {
        self.state().asked = query.into();
        self.answer(self.turn.load(Ordering::Acquire), query.into());
    }
}

pub fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    c.creation_flags(0x0800_0000).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()); // No console window
    c
}

/// Brings each (name, address) in, and hands it over as soon as it is there. One curl for all of
/// them: it tells the name of each file when it ends. `folder` is only for the meantime
pub fn pictures(folder: &str, files: &[(String, String)], wanted: impl Fn() -> bool, mut got: impl FnMut(String, Image)) {
    if files.is_empty() {
        return;
    }
    let dir = std::env::temp_dir().join(folder);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let mut curl = curl();
    curl.args(["--fail", "-g", "-L", "--proto", "=http,https", "--parallel", "--parallel-max", "8", "--max-time", "15", "-w", "%{filename_effective}\\n"]);
    for (name, address) in files {
        curl.arg("-o").arg(dir.join(name)).arg(address);
    }
    let cache = ImageCache::new(Arc::new(|| {}));
    if let Ok(mut child) = curl.stdout(Stdio::piped()).spawn() {
        for line in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
            if !wanted() {
                let _ = child.kill();
                break;
            }
            let file = PathBuf::from(line.trim());
            let Ok(bytes) = std::fs::read(&file) else { continue };
            let image = cache.load(bytes);
            if image.wait().is_ok() && wanted() && let Some(name) = file.file_name() {
                got(name.to_string_lossy().into_owned(), image);
            }
        }
        let _ = child.wait();
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Windows' own
pub fn curl() -> Command {
    let mut c = quiet(PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32\\curl.exe"));
    c.arg("-s");
    c
}

/// The same question YouTube's page asks. None without an answer
fn ask(query: &str) -> Option<Vec<Video>> {
    let client = serde_json::json!({ "clientName": "WEB", "clientVersion": "2.20241201.00.00", "hl": tr("pt", "en"), "gl": tr("BR", "US") });
    // The last one is YouTube's filter for videos only: no channels or playlists
    let body = serde_json::json!({ "context": { "client": client }, "query": query, "params": "EgIQAQ==" });
    let mut child = curl()
        .args(["--fail", "--compressed", "--max-time", "8", "-H", "Content-Type: application/json", "--data-binary", "@-"])
        .arg("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
    child.stdin.take()?.write_all(body.to_string().as_bytes()).ok()?;
    let out = child.wait_with_output().ok()?;
    let mut videos = vec![];
    collect(&serde_json::from_slice(&out.stdout).ok()?, &mut videos);
    Some(videos)
}

/// YouTube nests them differently from time to time, so this looks everywhere
fn collect(v: &Value, out: &mut Vec<Video>) {
    match v {
        Value::Array(all) => all.iter().for_each(|v| collect(v, out)),
        Value::Object(all) => {
            for (name, v) in all {
                if name == "videoRenderer" {
                    add(read(v), out);
                } else {
                    collect(v, out);
                }
            }
        }
        _ => {}
    }
}

/// The id goes into addresses and file names, so it has to look like one
pub fn is_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn add(v: Video, out: &mut Vec<Video>) {
    if is_id(&v.id) && !out.iter().any(|o| o.id == v.id) {
        out.push(v);
    }
}

fn read(v: &Value) -> Video {
    let text = |name: &str| match (&v[name]["simpleText"], v[name]["runs"].as_array()) {
        (Value::String(s), _) => s.clone(),
        (_, Some(runs)) => runs.iter().filter_map(|r| r["text"].as_str()).collect(),
        _ => String::new(),
    };
    let length = text("lengthText");
    let about = [text("ownerText"), text("shortViewCountText"), text("publishedTimeText")];
    Video {
        id: v["videoId"].as_str().unwrap_or_default().into(),
        title: text("title"),
        about: about.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  "),
        length: if length.is_empty() { tr("ao vivo", "live").into() } else { length },
    }
}

fn ask_yt_dlp(query: &str) -> Vec<Video> {
    let mut c = quiet(tool("bin\\yt-dlp.exe"));
    c.args(["--ignore-config", "--flat-playlist", "-j", "--encoding", "utf-8"]).arg(format!("ytsearch20:{query}"));
    let mut videos = vec![];
    if let Ok(out) = c.stdout(Stdio::piped()).output() {
        for v in out.stdout.split(|b| *b == b'\n').filter_map(|l| serde_json::from_slice::<Value>(l).ok()) {
            let text = |name: &str| v[name].as_str().unwrap_or_default().to_string();
            let length = v["duration"].as_f64().map_or(tr("ao vivo", "live").into(), |s| clock(s as u64));
            add(Video { id: text("id"), title: text("title"), about: text("channel"), length }, &mut videos);
        }
    }
    videos
}

/// "1:02:03"
pub fn clock(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// When YouTube last said that it wants to know who is there
static REFUSED: Mutex<Option<Instant>> = Mutex::new(None);
/// How long to leave it alone after that
const REST: Duration = Duration::from_secs(30 * 60);

/// In mpv, light on the processor (`src/mpv.conf`). What can't play there opens in the browser
pub fn play(v: &Video) {
    let address = format!("https://www.youtube.com/watch?v={}", v.id);
    if REFUSED.lock().unwrap().is_some_and(|at| at.elapsed() < REST) {
        return sys::open(address, "");
    }
    let mut mpv = mpv(&v.title, &[], &address);
    std::thread::spawn(move || {
        // Until the video ends, or right away if it could not start
        if let Some(refused) = failure(mpv.output()) {
            if refused {
                *REFUSED.lock().unwrap() = Some(Instant::now());
            }
            sys::open(address, "");
        }
    });
}

/// From the tools of the user, or whatever Windows finds by that name
fn tool(path: &str) -> PathBuf {
    let own = home().join("tools").join(path);
    if own.exists() { own } else { own.file_name().unwrap_or_default().into() }
}

/// How mpv plays: `yt/mpv.conf` beside the settings if there is one, or else the one that comes here
fn conf() -> PathBuf {
    let (own, mine) = (folder().join("yt\\mpv.conf"), local().join("mpv.conf"));
    if own.exists() {
        return own;
    }
    // Written once, and then it is the user's
    if !mine.exists() {
        let _ = std::fs::create_dir_all(local());
        let _ = std::fs::write(&mine, include_str!("mpv.conf").replace("slang=pt-BR,pt,en", tr("slang=pt-BR,pt,en", "slang=en")));
    }
    mine
}

/// `more` are other options of mpv
pub fn mpv(title: &str, more: &[String], address: &str) -> Command {
    let tools = home().join("tools");
    // mpv asks yt-dlp for the video
    let mut path = tools.join("bin").into_os_string();
    path.push(";");
    path.push(std::env::var_os("PATH").unwrap_or_default());
    let mut c = quiet(tool("mpv\\mpv.exe"));
    c.env("PATH", path)
        .arg("--no-config")
        .arg(format!("--include={}", conf().display()))
        .arg(format!("--force-media-title={title}"))
        .args(more)
        .args(["--msg-level=all=error", "--", address])
        .stdout(Stdio::piped()).stderr(Stdio::piped());
    c
}

/// None if it played. Or else whether it was YouTube asking to sign in, that happens with any video
pub fn failure(end: std::io::Result<std::process::Output>) -> Option<bool> {
    let Ok(out) = end else { return Some(false) };
    let said = [out.stdout, out.stderr].map(|t| String::from_utf8_lossy(&t).into_owned()).concat();
    // 2 is "could not play". Another number is mpv being closed from outside, and that was on purpose
    (out.status.code() == Some(2)).then(|| said.contains("not a bot"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_is_asked() {
        assert_eq!(wanted("/yt lofi hip hop "), Some("lofi hip hop"));
        assert_eq!(wanted("/YT Ação"), Some("Ação"));
        assert_eq!(wanted("/yt "), None);
        assert_eq!(wanted("/ytx a"), None);
        assert_eq!(wanted("yt a"), None);
    }

    #[test]
    fn reads_the_answer() {
        let video = |id: &str, more: &str| {
            format!(r#"{{"videoRenderer":{{"videoId":"{id}","title":{{"runs":[{{"text":"A "}},{{"text":"B"}}]}},"ownerText":{{"runs":[{{"text":"Canal"}}]}}{more}}}}}"#)
        };
        let common = r#","lengthText":{"simpleText":"3:21"},"shortViewCountText":{"simpleText":"2 mil"},"publishedTimeText":{"simpleText":"há 1 dia"}"#;
        let live = r#","shortViewCountText":{"runs":[{"text":"912"},{"text":" assistindo"}]}"#;
        let first = video("aqz-KE-bpKQ", common);
        let answer = format!(r#"{{"x":[{{"shelf":{{"items":[{first},{first}]}}}},{},{}]}}"#, video("..\\\\bad.exe", common), video("rFZHOHl-L8A", live));
        let mut out = vec![];
        collect(&serde_json::from_str(&answer).unwrap(), &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0], Video { id: "aqz-KE-bpKQ".into(), title: "A B".into(), about: "Canal  ·  2 mil  ·  há 1 dia".into(), length: "3:21".into() });
        assert_eq!((out[1].about.as_str(), out[1].length.as_str()), ("Canal  ·  912 assistindo", "ao vivo"));
    }

    #[test]
    fn tells_the_length() {
        assert_eq!((clock(61), clock(3723)), ("1:01".into(), "1:02:03".into()));
    }

    /// Needs mpv: cargo test -- --ignored
    #[test]
    #[ignore]
    fn knows_when_mpv_could_not_play() {
        let mut c = mpv("a", &[], r"C:\not there.mp4");
        assert_eq!(failure(c.arg("--force-window=no").output()), Some(false));
        assert_eq!(failure(Command::new(r"C:\not there.exe").output()), Some(false));
        // What it said when YouTube refused
        let mut c = Command::new("cmd");
        assert_eq!(failure(c.args(["/c", "echo Sign in to confirm you're not a bot. 1>&2 & exit 2"]).output()), Some(true));
        assert_eq!(failure(Command::new("cmd").args(["/c", "exit 0"]).output()), None);
    }

    /// Needs the internet: cargo test -- --ignored
    #[test]
    #[ignore]
    fn asks_youtube() {
        assert!(ask("música brasileira").unwrap().len() > 5);
        assert!(ask_yt_dlp("música brasileira").len() > 5);
    }

    /// Typing on drops the search before, and each picture shows as it arrives
    #[test]
    #[ignore]
    fn follows_the_typing() {
        let yt = Arc::new(Youtube::default());
        yt.search("gato");
        yt.search("lofi");
        assert!(yt.ready().is_empty());
        let (mut steps, mut last) = (vec![], 0);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(12) && steps.last() != Some(&20) {
            if yt.version() != last {
                last = yt.version();
                steps.push(yt.state().pictures.len());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!((yt.state().answered.as_str(), steps[0]), ("lofi", 0));
        let pictures = yt.state().pictures.len();
        let videos = yt.ready().len();
        assert!(steps.len() > 5 && pictures == videos, "{steps:?}, {videos} videos");
        yt.clear();
        assert!(yt.ready().is_empty());
    }
}
