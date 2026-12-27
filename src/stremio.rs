//! Stremio in the spotlight: `/stremio matrix` finds films and series, Enter goes into them down to
//! the videos of the addons, and mpv plays. `/stremio addons` installs and removes the addons.
//! An addon is only an address that answers in JSON, and what it says is never trusted. Torrents
//! need the streaming server of Stremio, from the Stremio that is installed: it opens without a
//! window, and closes with the film.
use crate::lang::{self, Tr, tr};
use crate::look::*;
use crate::spot::{self, Spot};
use crate::{local, sys, yt};
use rune::{AppHandle, El, Image, SurfaceFit, Waker, el};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, mpsc};
use std::time::{Duration, Instant};

/// Without a new letter for this long, the search goes out
const PAUSE: Duration = Duration::from_millis(250);
/// The catalogue of Stremio itself, that is always there
const CINEMETA: &str = "https://v3-cinemeta.strem.io";
const SERVER: &str = "http://127.0.0.1:11470";
const DOWNLOAD: &str = "https://www.stremio.com/downloads";
/// How many go on in the first page
const RECENT: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub enum Picture {
    Poster(String),
    Wide(String),
    Mark(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub title: String,
    pub about: String,
    /// At the right end
    pub side: String,
    pub picture: Picture,
    pub go: Go,
}

/// What Enter does
#[derive(Clone, Debug, PartialEq)]
pub enum Go {
    /// A series, or anything else with episodes
    Title(Item),
    /// A season
    Rows(Arc<Vec<Row>>),
    /// A film or an episode: where to watch it
    Watch(Item),
    Play(Item, Stream),
    Tube(yt::Video),
    Web(String),
    Addons,
    Install(Addon),
    Remove(String),
    Nothing,
}

/// A film, a series or an episode, as the addons know it
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub kind: String,
    pub id: String,
    pub name: String,
    pub poster: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Address(String),
    Torrent { hash: String, file: Option<u64>, peers: Vec<String> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub source: Source,
    pub headers: Vec<String>,
    pub subtitles: Vec<(String, String)>, // Language, address
}

#[derive(Clone, Debug, PartialEq)]
pub struct Addon {
    /// Without the "/manifest.json". It may have the keys of the user in it, so it is not shown
    pub base: String,
    pub manifest: Value,
}

/// What the spotlight does after Enter
#[derive(Debug, PartialEq)]
pub enum After {
    Stay,
    /// Another page: from its first row
    Fresh,
    Close,
    Type(&'static str),
}

#[derive(Clone, Default)]
struct Page {
    rows: Arc<Vec<Row>>,
    waiting: bool,
    /// The rows answer what was typed before
    stale: bool,
    why: Tr,
    /// Where the mark was, for when the user comes back
    picked: usize,
}

#[derive(Clone, Default)]
struct State {
    asked: Option<String>,
    trail: Vec<Page>,
    pictures: HashMap<String, Image>,
}

#[derive(Default)]
struct Kept {
    addons: Vec<Addon>,
    recent: Vec<Item>,
}

#[derive(Default)]
pub struct Stremio {
    state: Mutex<State>,
    kept: OnceLock<Mutex<Kept>>,
    catalogue: Mutex<Option<Arc<Vec<Addon>>>>,
    /// Changes with each page, so the old answers know nobody waits for them
    turn: AtomicU64,
    version: AtomicU64,
    waker: OnceLock<Waker>,
}

/// What comes after `/stremio`, if that is what was typed. Nothing is the first page
pub fn wanted(typed: &str) -> Option<&str> {
    let (word, rest) = typed.trim_start().split_once(char::is_whitespace)?;
    word.eq_ignore_ascii_case("/stremio").then_some(rest.trim())
}

/// The filter of `addons legendas`, if it is about the addons
fn about_addons(query: &str) -> Option<&str> {
    let (word, rest) = query.split_once(char::is_whitespace).unwrap_or((query, ""));
    word.eq_ignore_ascii_case("addons").then_some(rest.trim())
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// What the addons say

fn text(v: &Value) -> String {
    let clean = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    v.as_str().map(clean).unwrap_or_default()
}

/// In one line, as the rows are
fn lines(v: &Value) -> String {
    let all = v.as_str().unwrap_or_default().lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "));
    all.filter(|l| !l.is_empty()).collect::<Vec<_>>().join("  ·  ")
}

/// An address of the web and nothing else: it goes to curl, mpv and Windows
fn web(address: &str) -> Option<String> {
    let known = address.starts_with("https://") || address.starts_with("http://");
    let odd = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '\\' | '`');
    (known && address.len() < 8000 && !address.contains(odd)).then(|| address.to_string())
}

/// For a part of an address
pub fn encode(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Where the addon is, from what was pasted: its link, the one of its button, or its page
fn base(pasted: &str) -> Option<String> {
    let pasted = pasted.trim();
    let address = match pasted.split_once("://")? {
        ("stremio", rest) => format!("https://{rest}"),
        _ => pasted.to_string(),
    };
    let here = ["http://127.0.0.1:", "http://localhost:"].iter().any(|h| address.starts_with(h));
    let address = web(&address).filter(|a| here || a.starts_with("https://"))?;
    let address = address.trim_end_matches('/');
    let address = address.strip_suffix("/manifest.json").or_else(|| address.strip_suffix("/configure")).unwrap_or(address);
    (!address.contains(['?', '#']) && address.split_once("://")?.1.contains('.') || here).then(|| address.to_string())
}

fn fetch(address: &str) -> Option<Value> {
    let out = yt::curl()
        .args(["--fail", "-g", "-L", "--compressed", "--proto", "=http,https", "--max-redirs", "5", "--max-time", "15", "--max-filesize", "30000000", "-A", "metal", "--"])
        .arg(web(address)?).stdout(Stdio::piped()).output().ok()?;
    serde_json::from_slice(&out.stdout).ok()
}

fn words(v: &Value) -> impl Iterator<Item = &str> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str)
}

impl Addon {
    fn new(base: String, manifest: Value) -> Option<Self> {
        let good = manifest["id"].is_string() && manifest["name"].is_string() && manifest["resources"].is_array();
        good.then_some(Addon { base, manifest })
    }

    fn name(&self) -> String {
        text(&self.manifest["name"])
    }

    /// Whether it has this for that. Who does not say of what it has takes anything
    fn serves(&self, resource: &str, kind: &str, id: &str) -> bool {
        self.manifest["resources"].as_array().into_iter().flatten().any(|r| {
            let name = r.as_str().or(r["name"].as_str());
            let of = |field: &str| if r[field].is_array() { &r[field] } else { &self.manifest[field] };
            let (kinds, starts) = (of("types"), of("idPrefixes"));
            name == Some(resource)
                && (!kinds.is_array() || words(kinds).any(|k| k == kind))
                && (words(starts).next().is_none() || words(starts).any(|p| id.starts_with(p)))
        })
    }

    fn ask(&self, resource: &str, kind: &str, id: &str) -> Option<Value> {
        fetch(&format!("{}/{resource}/{}/{}.json", self.base, encode(kind), encode(id)))
    }

    /// The catalogues that can be searched with nothing else: kind and id
    fn searchable(&self) -> Vec<(String, String)> {
        let each = |c: &Value| {
            let extra = c["extra"].as_array().into_iter().flatten();
            let (mut can, mut only) = (words(&c["extraSupported"]).any(|e| e == "search"), words(&c["extraRequired"]).all(|e| e == "search"));
            for e in extra {
                let search = e["name"] == "search";
                can |= search;
                only &= search || e["isRequired"] != true;
            }
            (can && only).then(|| Some((c["type"].as_str()?.to_string(), c["id"].as_str()?.to_string()))).flatten()
        };
        self.manifest["catalogs"].as_array().into_iter().flatten().filter_map(each).collect()
    }

    /// What it is good for
    fn gives(&self) -> String {
        let has = |name: &str| self.manifest["resources"].as_array().into_iter().flatten().any(|r| r.as_str().or(r["name"].as_str()) == Some(name));
        let all = [("stream", tr("vídeos", "videos")), ("subtitles", tr("legendas", "subtitles")), ("catalog", tr("catálogo", "catalog"))];
        all.iter().filter(|a| has(a.0)).map(|a| a.1).collect::<Vec<_>>().join(", ")
    }

    fn row(&self, side: &str, go: Go) -> Row {
        let about = [self.gives(), described(&self.manifest["description"])];
        let about = about.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  ");
        Row { title: self.name(), about, side: side.into(), picture: Picture::Mark(if matches!(go, Go::Remove(_) | Go::Nothing) { "✓" } else { "+" }), go }
    }

    /// To install it, or first to its page, where the user says what the addon needs to know
    fn offer(&self) -> Row {
        match self.manifest["behaviorHints"]["configurationRequired"] == true {
            true => self.row(tr("configurar ↗", "set up ↗"), Go::Web(format!("{}/configure", self.base))),
            false => self.row(tr("instalar", "install"), Go::Install(self.clone())),
        }
    }
}

/// Of the addons that come here. They are saved in Portuguese, with the addon
const ABOUT: [Tr; 3] = [
    Tr("Os filmes e as séries, sem os vídeos", "The movies and the series, without the videos"),
    Tr("Legendas em várias línguas", "Subtitles in many languages"),
    Tr("Em que serviço de streaming cada um está", "Which streaming service has each one"),
];

fn described(v: &Value) -> String {
    let text = lines(v);
    ABOUT.iter().find(|a| a.0 == text).map_or(text, |a| a.now().into())
}

fn cinemeta() -> Addon {
    let search = |kind: &str| json!({ "type": kind, "id": "top", "extraSupported": ["search"] });
    let manifest = json!({ "id": "com.linvo.cinemeta", "name": "Cinemeta", "description": ABOUT[0].0, "resources": ["catalog", "meta"], "types": ["movie", "series"], "idPrefixes": ["tt"], "catalogs": [search("movie"), search("series")] });
    Addon { base: CINEMETA.into(), manifest }
}

/// The ones Stremio also starts with
fn first_addons() -> Vec<Addon> {
    let addon = |base: &str, id: &str, name: &str, about: &str, resource: &str| Addon {
        base: base.into(),
        manifest: json!({ "id": id, "name": name, "description": about, "resources": [resource], "types": ["movie", "series"], "idPrefixes": ["tt"], "catalogs": [] }),
    };
    vec![
        addon("https://opensubtitles-v3.strem.io", "org.stremio.opensubtitlesv3", "OpenSubtitles v3", ABOUT[1].0, "subtitles"),
        addon("https://watchhub.strem.io", "org.stremio.watchhub", "WatchHub", ABOUT[2].0, "stream"),
    ]
}

/// What it is called, and the year
fn title_row(v: &Value, from: &str) -> Option<Row> {
    let kind = v["type"].as_str()?.to_string();
    let word = match kind.as_str() { "movie" => tr("filme", "movie"), "series" => tr("série", "series"), "channel" => tr("canal", "channel"), "tv" => "tv", other => other };
    let about = [word.to_string(), text(&v["releaseInfo"]), from.to_string()];
    let about = about.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  ");
    let item = Item { id: v["id"].as_str()?.into(), name: text(&v["name"]), poster: v["poster"].as_str().and_then(web).unwrap_or_default(), kind };
    let (title, picture) = (item.name.clone(), Picture::Poster(item.poster.clone()));
    let go = if item.kind == "movie" { Go::Watch(item) } else { Go::Title(item) };
    Some(Row { title, about, side: String::new(), picture, go })
}

fn id_of(row: &Row) -> &str {
    match &row.go { Go::Title(i) | Go::Watch(i) => &i.id, _ => "" }
}

/// What has the name that was typed comes first. The rest stays as the addons gave it
fn best_first(rows: &mut Vec<Row>, query: &str) {
    let mut seen = std::collections::HashSet::new();
    rows.retain(|r| seen.insert(id_of(r).to_string()));
    let query = query.to_lowercase();
    rows.sort_by_key(|r| {
        let name = r.title.to_lowercase();
        if name == query { 0 } else if name.starts_with(&query) { 1 } else if name.contains(&query) { 2 } else { 3 }
    });
}

/// One of each at a time
fn mixed(lists: Vec<Vec<Row>>) -> Vec<Row> {
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    (0..longest).flat_map(|i| lists.iter().filter_map(move |l| l.get(i).cloned())).collect()
}

/// "2010-12-06T05:00" as "06/12/2010", or "Dec 6, 2010"
fn day(date: &str, today: &str) -> String {
    let date = date.get(..10).unwrap_or_default();
    let Some(day) = lang::full(date) else { return String::new() };
    if date > today { tr!("estreia {day}", "premieres {day}") } else { day }
}

/// The seasons with their episodes, or only the episodes when there is one season. The specials are the last
fn episodes(item: &Item, meta: &Value, today: &str) -> Vec<Row> {
    let mut seasons: BTreeMap<u64, Vec<(u64, Row)>> = BTreeMap::new();
    for v in meta["videos"].as_array().into_iter().flatten() {
        let Some(id) = v["id"].as_str() else { continue };
        let season = v["season"].as_u64().unwrap_or(1);
        let number = v["episode"].as_u64().or(v["number"].as_u64());
        let name = [text(&v["name"]), text(&v["title"])].into_iter().find(|n| !n.is_empty()).unwrap_or_default();
        let title = number.map_or(name.clone(), |n| format!("{n}. {name}"));
        let full = number.map_or(format!("{} · {name}", item.name), |n| format!("{} {season}x{n:02} · {name}", item.name));
        let about = [day(v["released"].as_str().or(v["firstAired"].as_str()).unwrap_or_default(), today), lines(&v["overview"])];
        let about = about.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  ");
        let picture = Picture::Wide(v["thumbnail"].as_str().and_then(web).unwrap_or_default());
        // The videos of YouTube have their address in the name, and no addon answers for them
        let tube = id.strip_prefix("yt_id:").and_then(|id| id.rsplit(':').next()).filter(|id| yt::is_id(id));
        let go = match tube {
            Some(id) => Go::Tube(yt::Video { id: id.into(), title: name.clone(), ..Default::default() }),
            None => Go::Watch(Item { id: id.into(), name: full, ..item.clone() }),
        };
        seasons.entry(if season == 0 { u64::MAX } else { season }).or_default().push((number.unwrap_or(0), Row { title, about, side: String::new(), picture, go }));
    }
    let only = seasons.len() == 1;
    let mut out = vec![];
    for (season, mut all) in seasons {
        all.sort_by_key(|e| e.0);
        let rows: Vec<Row> = all.into_iter().map(|e| e.1).collect();
        if only {
            return rows;
        }
        let title = if season == u64::MAX { tr("Especiais", "Specials").into() } else { tr!("Temporada {season}", "Season {season}") };
        let about = if rows.len() == 1 { tr("1 episódio", "1 episode").into() } else { tr!("{} episódios", "{} episodes", rows.len()) };
        out.push(Row { title, about, side: String::new(), picture: Picture::Poster(item.poster.clone()), go: Go::Rows(Arc::new(rows)) });
    }
    out
}

fn subtitles(v: &Value) -> Vec<(String, String)> {
    v.as_array().into_iter().flatten().filter_map(|s| Some((s["lang"].as_str()?.to_lowercase(), web(s["url"].as_str()?)?))).collect()
}

fn stream_row(v: &Value, item: &Item, addon: &str, server: bool) -> Option<Row> {
    let title = Some(lines(&v["name"])).filter(|n| !n.is_empty()).unwrap_or(addon.into());
    let about = [lines(&v["title"]), lines(&v["description"])].into_iter().find(|t| !t.is_empty()).unwrap_or(addon.into());
    let row = |mark, side: &str, go| Some(Row { title: title.clone(), about: about.clone(), side: side.into(), picture: Picture::Mark(mark), go });
    let clean = |s: &str| !s.contains(char::is_control);
    let headers = v["behaviorHints"]["proxyHeaders"]["request"].as_object().into_iter().flatten()
        .filter_map(|(k, v)| Some(format!("{k}: {}", v.as_str()?))).filter(|h| clean(h)).collect();
    let play = |source| Go::Play(item.clone(), Stream { source, headers, subtitles: subtitles(&v["subtitles"]) });
    if let Some(address) = v["url"].as_str().and_then(web) {
        return row("▶", "", play(Source::Address(address)));
    }
    if let Some(hash) = v["infoHash"].as_str().filter(|h| h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit())) {
        if !server {
            return row("↗", tr("precisa do Stremio", "needs Stremio"), Go::Web(DOWNLOAD.into()));
        }
        let peers = words(&v["sources"]).filter(|s| clean(s)).take(40).map(str::to_string).collect();
        return row("▶", "torrent", play(Source::Torrent { hash: hash.to_lowercase(), file: v["fileIdx"].as_u64(), peers }));
    }
    if let Some(id) = v["ytId"].as_str().filter(|id| yt::is_id(id)) {
        return row("▶", "YouTube", Go::Tube(yt::Video { id: id.into(), title: item.name.clone(), ..Default::default() }));
    }
    row("↗", tr("abre no navegador", "opens in the browser"), Go::Web(v["externalUrl"].as_str().and_then(web)?))
}

/// In the language of Metal. For Portuguese, that of Brazil first, and English for when there is none. Not all of them: mpv brings each one in
fn best_subtitles(all: &[(String, String)]) -> Vec<String> {
    let of = |langs: &[&str], n: usize| all.iter().filter(|s| langs.contains(&s.0.as_str())).take(n).map(|s| s.1.clone()).collect::<Vec<_>>();
    if lang::english() {
        return of(&["eng", "en"], 3);
    }
    [of(&["pob", "pt-br", "ptbr", "pb"], 3), of(&["por", "pt", "pt-pt"], 1), of(&["eng", "en"], 1)].concat()
}

// The server of Stremio

/// The program and what it runs, from the Stremio that is installed
fn server() -> Option<(PathBuf, PathBuf)> {
    let programs = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs");
    let both = |dir: PathBuf| (dir.join("stremio-runtime.exe"), dir.join("server.js"));
    ["Stremio", r"LNV\Stremio-4"].iter().map(|d| both(programs.join(d))).find(|(exe, js)| exe.exists() && js.exists())
}

/// The one metal opened, and how many films use it
static RUNNING: Mutex<(Option<Child>, usize)> = Mutex::new((None, 0));

/// While there is one, the server stays. The one that Stremio itself opened is left alone
struct Seat;

impl Seat {
    fn take() -> Option<Seat> {
        let answers = || TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], 11470)), Duration::from_millis(300)).is_ok();
        let mut running = lock(&RUNNING);
        if !answers() {
            let (exe, js) = server()?;
            // Without looking for televisions in the network
            let child = yt::quiet(&exe).arg(js).current_dir(exe.parent()?).env("CASTING_DISABLED", "1").env("NO_HTTPS_SERVER", "1").spawn().ok()?;
            running.0 = Some(child);
            let start = Instant::now();
            while !answers() {
                if start.elapsed() > Duration::from_secs(20) {
                    end(&mut running.0);
                    return None;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        running.1 += 1;
        Some(Seat)
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        let mut running = lock(&RUNNING);
        running.1 -= 1;
        if running.1 == 0 {
            end(&mut running.0);
        }
    }
}

fn end(server: &mut Option<Child>) {
    if let Some(mut child) = server.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// When metal closes. Otherwise it would go on sending the film to others with nobody watching
pub fn stop() {
    // Someone may be waiting for the server to open, and closing does not wait for that
    if let Ok(mut running) = RUNNING.try_lock() {
        end(&mut running.0);
    }
}

/// Season and episode, from "tt0944947:1:2"
fn numbers(item: &Item) -> Option<(u64, u64)> {
    let mut parts = item.id.rsplit(':');
    let (episode, season) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    (item.kind == "series" && parts.next().is_some()).then_some((season, episode))
}

/// Which file of the torrent, when the addon does not say it: the server looks at the names
fn guess(hash: &str, peers: &[String], (season, episode): (u64, u64)) -> Option<u64> {
    let order = json!({ "torrent": { "infoHash": hash }, "peerSearch": { "sources": peers, "min": 40, "max": 150 }, "guessFileIdx": { "season": season, "episode": episode } });
    let mut child = yt::curl().args(["--fail", "--max-time", "60", "-H", "Content-Type: application/json", "--data-binary", "@-"])
        .arg(format!("{SERVER}/{hash}/create")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
    child.stdin.take()?.write_all(order.to_string().as_bytes()).ok()?;
    serde_json::from_slice::<Value>(&child.wait_with_output().ok()?.stdout).ok()?["guessedFileIdx"].as_u64()
}

fn torrent(item: &Item, hash: &str, file: Option<u64>, peers: &[String]) -> String {
    let mut peers = peers.to_vec();
    let dht = format!("dht:{hash}");
    if !peers.contains(&dht) {
        peers.push(dht);
    }
    let file = file.or_else(|| guess(hash, &peers, numbers(item)?));
    // -1 is the largest one
    let file = file.map_or("-1".into(), |f| f.to_string());
    format!("{SERVER}/{hash}/{file}?{}", peers.iter().map(|p| format!("tr={}", encode(p))).collect::<Vec<_>>().join("&"))
}

fn options(stream: &Stream, subtitles: &[String]) -> Vec<String> {
    // Where each film stopped, to go on from there
    let mut out = vec!["--ytdl=no".into(), "--save-position-on-quit".into(), format!("--watch-later-dir={}", local().join("stremio").display())];
    out.extend(stream.headers.iter().map(|h| format!("--http-header-fields-append={h}")));
    out.extend(subtitles.iter().map(|s| format!("--sub-file={s}")));
    out
}

// What was installed and watched

fn file() -> PathBuf {
    local().join("stremio.json")
}

fn read(kept: &Value) -> Kept {
    let addon = |v: &Value| Addon::new(base(v["base"].as_str()?)?, v["manifest"].clone());
    let item = |v: &Value| {
        let field = |name: &str| v[name].as_str().map(str::to_string);
        Some(Item { kind: field("kind")?, id: field("id")?, name: field("name")?, poster: field("poster").as_deref().and_then(web).unwrap_or_default() })
    };
    Kept {
        addons: kept["addons"].as_array().map_or_else(first_addons, |all| all.iter().filter_map(addon).collect()),
        recent: kept["recent"].as_array().into_iter().flatten().filter_map(item).take(RECENT).collect(),
    }
}

fn write(kept: &Kept) -> Value {
    json!({
        "addons": kept.addons.iter().map(|a| json!({ "base": a.base, "manifest": a.manifest })).collect::<Vec<_>>(),
        "recent": kept.recent.iter().map(|i| json!({ "kind": i.kind, "id": i.id, "name": i.name, "poster": i.poster })).collect::<Vec<_>>(),
    })
}

fn addons_row(title: &str, about: String) -> Row {
    Row { title: title.into(), about, side: String::new(), picture: Picture::Mark("+"), go: Go::Addons }
}

impl Stremio {
    pub fn listen(&self, waker: Waker) {
        let _ = self.waker.set(waker);
    }

    /// Grows when there is something new to show
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    fn changed(&self) {
        self.version.fetch_add(1, Ordering::Release);
        if let Some(wake) = self.waker.get() {
            wake();
        }
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        lock(self.kept.get_or_init(|| {
            let kept = if cfg!(test) { None } else { std::fs::read(file()).ok() };
            Mutex::new(read(&kept.and_then(|k| serde_json::from_slice(&k).ok()).unwrap_or_default()))
        }))
    }

    fn keep(&self, change: impl FnOnce(&mut Kept)) {
        let mut kept = self.kept();
        change(&mut kept);
        if !cfg!(test) {
            let _ = std::fs::create_dir_all(local());
            let _ = std::fs::write(file(), write(&kept).to_string());
        }
    }

    /// All of them, Stremio's own first
    fn addons(&self) -> Vec<Addon> {
        std::iter::once(cinemeta()).chain(self.kept().addons.iter().cloned()).collect()
    }

    /// The rows of the page, whether they answer what was typed before, and why there are none
    pub fn page(&self) -> (Arc<Vec<Row>>, bool, &'static str) {
        let s = lock(&self.state);
        let page = s.trail.last().cloned().unwrap_or_default();
        (page.rows, page.stale, if page.waiting { tr("buscando...", "searching...") } else { page.why.now() })
    }

    /// The rows that Enter can use
    pub fn ready(&self) -> Arc<Vec<Row>> {
        let (rows, stale, _) = self.page();
        if stale { Arc::default() } else { rows }
    }

    /// Whether there is a page to go back to
    pub fn is_inside(&self) -> bool {
        lock(&self.state).trail.len() > 1
    }

    pub fn clear(&self) {
        self.turn.fetch_add(1, Ordering::AcqRel);
        *lock(&self.state) = State::default();
    }

    fn is_current(&self, turn: u64) -> bool {
        self.turn.load(Ordering::Acquire) == turn
    }

    fn next(&self) -> u64 {
        self.turn.fetch_add(1, Ordering::AcqRel) + 1
    }

    pub fn search(self: &Arc<Self>, query: &str) {
        let turn = {
            let mut s = lock(&self.state);
            if s.asked.as_deref() == Some(query) {
                return;
            }
            s.asked = Some(query.into());
            s.trail.truncate(1);
            let rows = s.trail.pop().unwrap_or_default().rows;
            s.trail.push(Page { stale: !rows.is_empty(), rows, waiting: true, ..Default::default() });
            self.next()
        };
        let (me, query) = (self.clone(), query.to_string());
        std::thread::spawn(move || {
            if !query.is_empty() {
                std::thread::sleep(PAUSE);
            }
            if me.is_current(turn) {
                let (rows, why) = me.look_for(&query);
                me.show(turn, rows, false, why);
            }
        });
    }

    fn look_for(&self, query: &str) -> (Vec<Row>, Tr) {
        if let Some(filter) = about_addons(query) {
            return (self.addon_rows(filter), Tr("nenhum addon encontrado. Dá para colar o link de um aqui", "no addon found. You can paste the link of one here"));
        }
        if query.contains("://") {
            return (self.pasted(query), Tr("não achei um addon nesse endereço", "found no addon at that address"));
        }
        if query.is_empty() {
            return (self.home(), Tr("o Stremio não respondeu", "Stremio didn't answer"));
        }
        (self.find(query), Tr("nada encontrado, ou o Stremio não respondeu", "nothing found, or Stremio didn't answer"))
    }

    /// What was being watched, the addons, and what is popular
    fn home(&self) -> Vec<Row> {
        let popular = |kind: &str| fetch(&format!("{CINEMETA}/catalog/{kind}/top.json")).map(|v| titles(&v, "")).unwrap_or_default();
        let popular = std::thread::scope(|s| {
            let all = ["movie", "series"].map(|kind| s.spawn(move || popular(kind)));
            all.into_iter().map(|t| t.join().unwrap_or_default().into_iter().take(15).collect()).collect()
        });
        let mut rows: Vec<Row> = self.kept().recent.iter().map(|i| Row {
            title: i.name.clone(), about: tr("continuar", "continue").into(), side: String::new(), picture: Picture::Poster(i.poster.clone()), go: Go::Watch(i.clone()),
        }).collect();
        let names: Vec<String> = self.kept().addons.iter().map(Addon::name).collect();
        rows.push(addons_row("Addons", if names.is_empty() { tr("instalar o primeiro", "install the first one").into() } else { names.join(", ") }));
        rows.extend(mixed(popular));
        rows
    }

    fn find(&self, query: &str) -> Vec<Row> {
        let mut asks = vec![];
        for (i, addon) in self.addons().into_iter().enumerate() {
            let from = if i == 0 { String::new() } else { addon.name() };
            asks.extend(addon.searchable().into_iter().map(|(kind, id)| (format!("{}/catalog/{}/{}/search={}.json", addon.base, encode(&kind), encode(&id), encode(query)), from.clone())));
        }
        let found = std::thread::scope(|s| {
            let all: Vec<_> = asks.iter().take(16).map(|(address, from)| s.spawn(move || fetch(address).map(|v| titles(&v, from)).unwrap_or_default())).collect();
            all.into_iter().map(|t| t.join().unwrap_or_default()).collect()
        });
        let mut rows = mixed(found);
        best_first(&mut rows, query);
        rows.truncate(40);
        rows
    }

    fn pasted(&self, link: &str) -> Vec<Row> {
        let Some(base) = base(link) else { return vec![] };
        let manifest = fetch(&format!("{base}/manifest.json"));
        manifest.and_then(|m| Addon::new(base, m)).map(|a| a.offer()).into_iter().collect()
    }

    /// The installed ones, and then the ones that Stremio lists
    fn addon_rows(&self, filter: &str) -> Vec<Row> {
        if filter.contains("://") {
            return self.pasted(filter);
        }
        let known = lock(&self.catalogue).clone();
        let listed = known.unwrap_or_else(|| {
            let read = |v: &Value| Addon::new(base(v["transportUrl"].as_str().filter(|u| u.ends_with("/manifest.json"))?)?, v["manifest"].clone());
            let ask = |id: &str| fetch(&format!("{CINEMETA}/addon_catalog/all/{id}.json")).map(|v| v["addons"].as_array().into_iter().flatten().filter_map(read).collect::<Vec<_>>()).unwrap_or_default();
            let all: Vec<Addon> = ["official", "community"].into_iter().flat_map(ask)
                .filter(|a| a.base != CINEMETA && a.base.starts_with("https://") && a.manifest["behaviorHints"]["adult"] != true).collect();
            let all = Arc::new(all);
            if !all.is_empty() {
                *lock(&self.catalogue) = Some(all.clone());
            }
            all
        });
        let mine = self.kept().addons.clone();
        let filter = filter.to_lowercase();
        let fits = |r: &Row| filter.is_empty() || r.title.to_lowercase().contains(&filter) || r.about.to_lowercase().contains(&filter);
        let mut rows: Vec<Row> = mine.iter().map(|a| a.row(tr("instalado", "installed"), Go::Remove(a.base.clone()))).collect();
        rows.push(cinemeta().row(tr("sempre", "always"), Go::Nothing));
        rows.extend(listed.iter().filter(|a| !mine.iter().any(|m| m.base == a.base || m.manifest["id"] == a.manifest["id"])).map(Addon::offer));
        rows.retain(fits);
        rows
    }

    /// Puts the rows in the page that waits for them, and then brings the pictures in
    fn show(&self, turn: u64, rows: Vec<Row>, waiting: bool, why: Tr) {
        {
            let mut s = lock(&self.state);
            if !self.is_current(turn) {
                return;
            }
            let Some(page) = s.trail.last_mut() else { return };
            (page.rows, page.waiting, page.stale, page.why) = (Arc::new(rows), waiting, false, why);
        }
        self.changed();
        if !waiting {
            self.fetch_pictures(turn);
        }
    }

    fn fetch_pictures(&self, turn: u64) {
        let mut missing: Vec<String> = vec![];
        {
            let s = lock(&self.state);
            for row in s.trail.last().iter().flat_map(|p| p.rows.iter()) {
                if let Picture::Poster(a) | Picture::Wide(a) = &row.picture && !a.is_empty() && !s.pictures.contains_key(a) && !missing.contains(a) {
                    missing.push(a.clone());
                }
            }
        }
        let files: Vec<_> = missing.iter().enumerate().map(|(i, a)| (i.to_string(), a.clone())).collect();
        yt::pictures(&format!("metal-stremio-{}-{turn}", std::process::id()), &files, || self.is_current(turn), |name, image| {
            let Some(address) = name.parse::<usize>().ok().and_then(|i| missing.get(i)) else { return };
            lock(&self.state).pictures.insert(address.clone(), image);
            self.changed();
        });
    }

    /// Another page over this one. `fill` runs in its own thread
    fn enter(self: &Arc<Self>, picked: usize, fill: impl FnOnce(&Arc<Self>, u64) + Send + 'static) -> After {
        let turn = {
            let mut s = lock(&self.state);
            if let Some(page) = s.trail.last_mut() {
                page.picked = picked;
            }
            s.trail.push(Page { waiting: true, ..Default::default() });
            self.next()
        };
        let me = self.clone();
        std::thread::spawn(move || fill(&me, turn));
        After::Fresh
    }

    /// To the page before. Where the mark was in it, or None if this is the first
    pub fn back(self: &Arc<Self>) -> Option<usize> {
        let (turn, picked) = {
            let mut s = lock(&self.state);
            if s.trail.len() < 2 {
                return None;
            }
            s.trail.pop();
            (self.next(), s.trail.last()?.picked)
        };
        // The ones that were still on their way
        let me = self.clone();
        std::thread::spawn(move || me.fetch_pictures(turn));
        Some(picked)
    }

    pub fn go(self: &Arc<Self>, picked: usize, spot: Option<AppHandle<Spot>>) -> After {
        let Some(row) = self.ready().get(picked).cloned() else { return After::Stay };
        match row.go {
            Go::Title(item) => self.enter(picked, move |me, turn| me.title(turn, item)),
            Go::Rows(rows) => self.enter(picked, move |me, turn| me.show(turn, rows.to_vec(), false, Tr::default())),
            Go::Watch(item) => self.enter(picked, move |me, turn| me.sources(turn, &item)),
            Go::Play(item, stream) => {
                self.play(item, stream, picked, spot);
                After::Close
            }
            Go::Tube(video) => {
                yt::play(&video);
                After::Close
            }
            Go::Web(address) => {
                sys::open(address, "");
                After::Close
            }
            Go::Addons => After::Type("/stremio addons "),
            Go::Install(addon) => {
                self.keep(|k| {
                    // The same one with other settings takes the place of the old
                    k.addons.retain(|a| a.manifest["id"] != addon.manifest["id"]);
                    k.addons.push(addon);
                });
                self.again()
            }
            Go::Remove(base) => {
                self.keep(|k| k.addons.retain(|a| a.base != base));
                self.again()
            }
            Go::Nothing => After::Stay,
        }
    }

    /// The addons are others now
    fn again(&self) -> After {
        lock(&self.state).asked = None;
        After::Type("/stremio addons ")
    }

    fn title(self: &Arc<Self>, turn: u64, item: Item) {
        let addons = self.addons();
        let meta = addons.iter().filter(|a| a.serves("meta", &item.kind, &item.id)).find_map(|a| a.ask("meta", &item.kind, &item.id).filter(|m| m["meta"].is_object()));
        let (y, m, d) = sys::today();
        let today = format!("{y:04}-{m:02}-{d:02}");
        let rows = meta.map(|m| episodes(&item, &m["meta"], &today)).unwrap_or_default();
        // A channel is watched as it is
        if rows.is_empty() && item.kind != "series" { self.sources(turn, &item) } else { self.show(turn, rows, false, Tr("nenhum episódio encontrado", "no episodes found")) }
    }

    /// What each addon has to watch this, as they answer. What opens in the browser comes last
    fn sources(&self, turn: u64, item: &Item) {
        let (send, answers) = mpsc::channel();
        for addon in self.addons().into_iter().filter(|a| a.serves("stream", &item.kind, &item.id)) {
            let (send, item) = (send.clone(), item.clone());
            std::thread::spawn(move || {
                let all = addon.ask("stream", &item.kind, &item.id);
                let has_server = server().is_some();
                let rows = all.iter().flat_map(|v| v["streams"].as_array().into_iter().flatten()).take(100).filter_map(|v| stream_row(v, &item, &addon.name(), has_server));
                let _ = send.send(rows.collect::<Vec<_>>());
            });
        }
        drop(send);
        let (mut here, mut away) = (vec![], vec![]);
        for rows in answers {
            let (web, play): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(|r| matches!(r.go, Go::Web(_)));
            away.extend(web);
            if !play.is_empty() {
                here.extend(play);
                self.show(turn, here.clone(), true, Tr::default());
            }
        }
        if here.is_empty() {
            let about = if away.is_empty() { tr("nenhum dos seus tem este vídeo", "none of yours has this video") } else { tr("nenhum dos seus toca aqui. Estes abrem no navegador:", "none of yours plays here. These open in the browser:") };
            away.insert(0, addons_row(tr("Procurar addons", "Look for addons"), about.into()));
        }
        here.extend(away);
        self.show(turn, here, false, Tr::default());
    }

    /// In mpv. If it does not open, the spotlight comes back to the list, to choose another
    fn play(self: &Arc<Self>, item: Item, stream: Stream, picked: usize, spot: Option<AppHandle<Spot>>) {
        self.keep(|k| {
            k.recent.retain(|r| r.id != item.id);
            k.recent.insert(0, item.clone());
            k.recent.truncate(RECENT);
        });
        let (me, before) = (self.clone(), lock(&self.state).clone());
        std::thread::spawn(move || {
            let Err(why) = me.watch(&item, &stream) else { return };
            let Some(spot) = spot else { return };
            spot.update(move |s, tx| {
                let mut before = before;
                if let Some(row) = before.trail.last_mut().and_then(|p| Arc::make_mut(&mut p.rows).get_mut(picked)) {
                    row.side = why.now().into();
                }
                let query = before.asked.clone().unwrap_or_default();
                spot::come_back(s, tx, &format!("/stremio {query}"), picked, |s| {
                    s.stremio.next();
                    *lock(&s.stremio.state) = before;
                });
            });
        });
    }

    /// Until the film is closed
    fn watch(&self, item: &Item, stream: &Stream) -> Result<(), Tr> {
        let subtitles = std::thread::spawn({
            let (item, addons, mut all) = (item.clone(), self.addons(), stream.subtitles.clone());
            move || {
                for addon in addons.iter().filter(|a| a.serves("subtitles", &item.kind, &item.id)) {
                    all.extend(addon.ask("subtitles", &item.kind, &item.id).map(|v| subtitles(&v["subtitles"])).unwrap_or_default());
                }
                best_subtitles(&all)
            }
        });
        let (_seat, address) = match &stream.source {
            Source::Address(address) => (None, address.clone()),
            Source::Torrent { hash, file, peers } => {
                let seat = Seat::take().ok_or(Tr("o servidor não abriu", "the server didn't open"))?;
                (Some(seat), torrent(item, hash, *file, peers))
            }
        };
        let subtitles = subtitles.join().unwrap_or_default();
        let end = yt::mpv(&item.name, &options(stream, &subtitles), &address).output();
        if end.is_err() {
            return Err(Tr("falta o mpv", "mpv is missing"));
        }
        if yt::failure(end).is_some() { Err(Tr("não abriu", "didn't open")) } else { Ok(()) }
    }

    pub fn picture(&self, row: &Row) -> El {
        let ((w, h), address) = match &row.picture {
            Picture::Poster(a) => ((36.0, 54.0), a.as_str()),
            Picture::Wide(a) => ((96.0, 54.0), a.as_str()),
            Picture::Mark(_) => ((36.0, 36.0), ""),
        };
        let out = el().size(w, h).clip_rounded(radius() * 0.4).fill(raised()).center();
        match (lock(&self.state).pictures.get(address), &row.picture) {
            (Some(image), _) => out.child(fades(el().key("picture")).size(w, h).pixels_fit(image.pixels(), SurfaceFit::Fill)),
            (_, Picture::Mark(mark)) => out.child(at_once(t(*mark, STRONG, accent()))),
            _ => out.child(at_once(t("▶", BODY, faint()))),
        }
    }

    #[cfg(test)]
    pub fn pretend(&self, query: &str, trail: Vec<Vec<Row>>) {
        let trail = trail.into_iter().map(|rows| Page { rows: Arc::new(rows), ..Default::default() }).collect();
        *lock(&self.state) = State { asked: Some(query.into()), trail, ..Default::default() };
    }

    /// Without the pause and the threads, for the pictures of the README. `inside` opens the first rows
    #[cfg(debug_assertions)]
    pub fn search_now(self: &Arc<Self>, query: &str, inside: usize) {
        *lock(&self.state) = State { asked: Some(query.into()), trail: vec![Page::default()], ..Default::default() };
        let (rows, why) = self.look_for(query);
        self.show(self.turn.load(Ordering::Acquire), rows, false, why);
        for _ in 0..inside {
            self.go(0, None);
            while lock(&self.state).trail.last().is_some_and(|p| p.waiting) {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        self.fetch_pictures(self.next());
    }
}

fn titles(v: &Value, from: &str) -> Vec<Row> {
    v["metas"].as_array().into_iter().flatten().filter_map(|m| title_row(m, from)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addon(manifest: Value) -> Addon {
        Addon::new("https://a.b".into(), manifest).unwrap()
    }

    #[test]
    fn knows_what_is_asked() {
        assert_eq!(wanted("/stremio cidade de deus "), Some("cidade de deus"));
        assert_eq!((wanted("/STREMIO "), wanted("/stremio"), wanted("/stremiox a")), (Some(""), None, None));
        assert_eq!((about_addons("addons"), about_addons("Addons legendas"), about_addons("addonsx")), (Some(""), Some("legendas"), None));
    }

    #[test]
    fn takes_only_links_of_addons() {
        for link in ["https://a.b/x/manifest.json", "stremio://a.b/x/manifest.json", " https://a.b/x/configure ", "https://a.b/x/"] {
            assert_eq!(base(link).as_deref(), Some("https://a.b/x"), "{link}");
        }
        assert_eq!(base("http://127.0.0.1:7000/manifest.json").as_deref(), Some("http://127.0.0.1:7000"));
        for link in ["http://a.b/manifest.json", "file:///c:/x/manifest.json", "https://a.b/\" -o x", "https://a.b/x?y", "a.b", "https://"] {
            assert_eq!(base(link), None, "{link}");
        }
    }

    #[test]
    fn asks_only_who_has_it() {
        let a = addon(json!({ "id": "a", "name": "A", "types": ["movie"], "idPrefixes": ["tt"], "resources": ["stream", { "name": "meta", "types": ["series"], "idPrefixes": ["kitsu"] }] }));
        assert!(a.serves("stream", "movie", "tt1") && !a.serves("stream", "series", "tt1") && !a.serves("stream", "movie", "yt1"));
        assert!(a.serves("meta", "series", "kitsu:1") && !a.serves("meta", "movie", "tt1") && !a.serves("subtitles", "movie", "tt1"));
        assert!(addon(json!({ "id": "a", "name": "A", "resources": ["stream"] })).serves("stream", "tv", "x"));
        assert_eq!(Addon::new("https://a.b".into(), json!({ "name": "A" })), None);
        let catalogs = json!([{ "type": "movie", "id": "1", "extra": [{ "name": "search" }, { "name": "skip" }] }, { "type": "movie", "id": "2" },
            { "type": "movie", "id": "3", "extra": [{ "name": "search" }, { "name": "genre", "isRequired": true }] }, { "type": "tv", "id": "4", "extraSupported": ["search"] }]);
        let all = addon(json!({ "id": "a", "name": "A", "resources": ["catalog"], "catalogs": catalogs })).searchable();
        assert_eq!(all, [("movie".into(), "1".into()), ("tv".into(), "4".into())]);
    }

    fn film() -> Item {
        Item { kind: "movie".into(), id: "tt1".into(), name: "Film".into(), poster: String::new() }
    }

    #[test]
    fn reads_where_to_watch() {
        let hash = "DD8255ECDC7CA55FB0BBF81323D87062DB1F6D1C";
        let row = |v: Value, server| stream_row(&v, &film(), "Addon", server);
        let r = row(json!({ "name": "4k\nHDR", "title": "a\n b", "infoHash": hash, "fileIdx": 1, "sources": ["tracker:udp://t:1"] }), true).unwrap();
        assert_eq!((r.title.as_str(), r.about.as_str()), ("4k  ·  HDR", "a  ·  b"));
        let Go::Play(item, Stream { source: Source::Torrent { hash, file, peers }, .. }) = r.go else { panic!() };
        assert_eq!(torrent(&item, &hash, file, &peers), format!("{SERVER}/{hash}/1?tr=tracker%3Audp%3A%2F%2Ft%3A1&tr=dht%3A{hash}"));
        assert_eq!(row(json!({ "infoHash": hash }), false).unwrap().go, Go::Web(DOWNLOAD.into()));
        assert_eq!(row(json!({ "externalUrl": "https://n.com/1" }), true).unwrap().go, Go::Web("https://n.com/1".into()));
        // Nothing that is not of the web, and no header that hides another one
        for bad in [json!({ "url": "file:///c:/a" }), json!({ "url": "--script=x" }), json!({ "externalUrl": "calc.exe" }), json!({ "infoHash": "../x" }), json!({ "ytId": "x" })] {
            assert_eq!(row(bad.clone(), true), None, "{bad}");
        }
        let r = row(json!({ "url": "https://a.b/v.mp4", "behaviorHints": { "proxyHeaders": { "request": { "Referer": "https://a.b", "X": "a\r\nY: b" } } } }), true).unwrap();
        let Go::Play(_, stream) = r.go else { panic!() };
        assert_eq!(stream.headers, ["Referer: https://a.b"]);
    }

    #[test]
    fn puts_the_episodes_in_seasons() {
        let show = Item { kind: "series".into(), id: "tt9".into(), name: "Show".into(), poster: String::new() };
        let video = |s: u64, e: u64, date: &str| json!({ "id": format!("tt9:{s}:{e}"), "season": s, "episode": e, "name": "Name", "released": date });
        let all = json!({ "videos": [video(0, 1, ""), video(2, 1, "2030-01-02T00"), video(1, 2, ""), video(1, 1, "2020-01-02T00")] });
        let rows = episodes(&show, &all, "2026-12-26");
        assert_eq!(rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["Temporada 1", "Temporada 2", "Especiais"]);
        let Go::Rows(first) = &rows[0].go else { panic!() };
        assert_eq!((first[0].title.as_str(), first[0].about.as_str(), first[1].title.as_str()), ("1. Name", "02/01/2020", "2. Name"));
        let Go::Watch(item) = &first[1].go else { panic!() };
        assert_eq!((item.name.as_str(), numbers(item)), ("Show 1x02 · Name", Some((1, 2))));
        let Go::Rows(second) = &rows[1].go else { panic!() };
        assert_eq!(second[0].about, "estreia 02/01/2030");
        assert_eq!(episodes(&show, &json!({ "videos": [video(1, 1, "")] }), "")[0].title, "1. Name");
        assert_eq!(numbers(&film()), None);
        let tube = episodes(&show, &json!({ "videos": [{ "id": "yt_id:UCq-Fj5jknLsUf-MWSy4_brA:b9V_q3Wvo8U", "title": "A" }] }), "");
        assert!(matches!(&tube[0].go, Go::Tube(v) if v.id == "b9V_q3Wvo8U"));
    }

    #[test]
    fn the_name_that_was_typed_comes_first() {
        let row = |id: &str, name: &str| title_row(&json!({ "type": "movie", "id": id, "name": name }), "").unwrap();
        let mut rows = mixed(vec![vec![row("1", "Other"), row("2", "Matrix")], vec![row("3", "The Matrix"), row("1", "Other")], vec![row("4", "Matrix 2")]]);
        best_first(&mut rows, "matrix");
        assert_eq!(rows.iter().map(id_of).collect::<Vec<_>>(), ["2", "4", "3", "1"]);
    }

    #[test]
    fn chooses_the_subtitles() {
        let all: Vec<_> = ["eng", "por", "fre", "pob", "eng"].iter().enumerate().map(|(i, l)| (l.to_string(), i.to_string())).collect();
        assert_eq!(best_subtitles(&all), ["3", "1", "0"]);
        crate::settings::change(|s| s.language = 2);
        assert_eq!(best_subtitles(&all), ["0", "4"]);
    }

    #[test]
    fn keeps_what_was_installed() {
        let me = Arc::new(Stremio::default());
        assert_eq!(me.addons().len(), 3);
        let new = |version: &str| Addon::new(format!("https://a.b/{version}"), json!({ "id": "x", "name": "X", "resources": ["stream"] })).unwrap();
        me.pretend("addons", vec![vec![new("1").offer(), new("2").offer()]]);
        // With other settings it is still the same one
        assert_eq!((me.go(0, None), me.go(1, None)), (After::Type("/stremio addons "), After::Type("/stremio addons ")));
        let kept = read(&write(&me.kept()));
        assert_eq!(kept.addons.last(), Some(&new("2")));
        assert_eq!(kept.addons.len(), 3);
        // Without any is not the same as never having chosen
        assert!(read(&json!({ "addons": [] })).addons.is_empty() && read(&Value::Null).addons.len() == 2);
    }

    #[test]
    fn goes_in_and_comes_back() {
        let me = Arc::new(Stremio::default());
        let row = |name: &str, go| Row { title: name.into(), about: String::new(), side: String::new(), picture: Picture::Mark("+"), go };
        let season = Arc::new(vec![row("episode", Go::Nothing)]);
        me.pretend("x", vec![vec![row("a", Go::Nothing), row("season", Go::Rows(season))]]);
        assert_eq!((me.go(0, None), me.is_inside()), (After::Stay, false));
        assert_eq!(me.go(1, None), After::Fresh);
        let start = Instant::now();
        while me.ready().is_empty() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!((me.ready()[0].title.as_str(), me.is_inside()), ("episode", true));
        assert_eq!((me.back(), me.back()), (Some(1), None));
        assert_eq!(me.ready().len(), 2);
    }

    /// Needs the internet: cargo test -- --ignored
    #[test]
    #[ignore]
    fn asks_stremio() {
        let me = Arc::new(Stremio::default());
        assert_eq!(id_of(&me.find("the matrix")[0]), "tt0133093");
        assert!(me.home().len() > 20 && me.addon_rows("").len() > 50);
        assert_eq!(me.pasted("stremio://opensubtitles-v3.strem.io/manifest.json")[0].side, "instalar");
        assert!(me.pasted("https://example.com/manifest.json").is_empty());
        // From the addon to where it plays
        me.pretend("", vec![me.pasted("https://caching.stremio.net/publicdomainmovies.now.sh/manifest.json")]);
        assert_eq!(me.go(0, None), After::Type("/stremio addons "));
        me.pretend("", vec![me.find("night of the living dead").into_iter().filter(|r| id_of(r) == "tt0063350").collect()]);
        assert_eq!(me.go(0, None), After::Fresh);
        let start = Instant::now();
        while me.page().2 == "buscando..." && start.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(matches!(&me.ready()[0].go, Go::Play(_, Stream { source: Source::Torrent { .. }, .. })));
    }

    /// Needs Stremio, mpv and the internet. Big Buck Bunny is free to share
    #[test]
    #[ignore]
    fn plays_a_torrent_and_closes_the_server() {
        let hash = "dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c";
        let there = || TcpStream::connect(("127.0.0.1", 11470)).is_ok();
        assert!(!there(), "Stremio is open");
        {
            let _seat = Seat::take().unwrap();
            let episode = Item { kind: "series".into(), id: "tt1:1:1".into(), ..film() };
            // The server finds the video among the files
            assert!(torrent(&episode, hash, None, &[]).contains(&format!("{hash}/1?")));
            let address = torrent(&film(), hash, None, &[]);
            let subtitle = "https://subs5.strem.io/en/download/subencoding-stremio-utf8/src-api/file/1951724580".to_string();
            let mut more = options(&Stream { source: Source::Address(String::new()), headers: vec!["X-A: b, c".into()], subtitles: vec![] }, &[subtitle]);
            more.extend(["--vo=null", "--ao=null", "--length=2", "--force-window=no", "--msg-level=cplayer=info", "--term-status-msg="].map(String::from));
            more.retain(|o| o != "--save-position-on-quit");
            let mut mpv = yt::mpv("Film", &more, &address);
            let out = mpv.output().unwrap();
            println!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            assert!(out.status.success());
        }
        assert!(!there());
        let gone = Stream { source: Source::Address("http://127.0.0.1:9/a.mp4".into()), headers: vec![], subtitles: vec![] };
        assert_eq!(Stremio::default().watch(&Item { kind: "other".into(), ..film() }, &gone), Err(Tr("não abriu", "didn't open")));
    }
}
