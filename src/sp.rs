//! Spotify in the spotlight: `/sp tim maia` lists the songs, and Enter plays without opening the
//! app. Who plays is another program, `sp.exe`, that does not come with metal: without it nothing
//! of this shows up. It starts with the first search and
//! goes away with metal. The island shows the song because the player tells Windows about it.
use crate::lang::{Said, Tr, tr};
use crate::look::*;
use crate::{folder as settings_folder, yt};
use rune::{El, Image, SecretString, SurfaceFit, Waker, el};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const PICTURE: f32 = 54.0;
/// Without a new letter for this long, the search goes out
const PAUSE: Duration = Duration::from_millis(250);

/// Where Spotify makes a key for Soloist, and where Soloist itself comes from
pub const KEY_PAGE: &str = "https://developer.spotify.com/dashboard/soloist";
pub const DOWNLOAD: &str = "https://developer.spotify.com/personal/documentation/soloist/reference/downloads-and-updates";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub uri: String,
    pub title: String,
    pub about: String,
    pub cover: String,
    pub length: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Login {
    /// The player has not said it yet
    #[default]
    Unknown,
    Out,
    /// In the browser
    Waiting,
    /// The account is in, and the player needs something else. `trouble` says what
    Setup,
    In,
}

#[derive(Default)]
struct State {
    asked: String,
    answered: String,
    songs: Arc<Vec<Song>>,
    pictures: HashMap<String, Image>,
    login: Login,
    trouble: Option<Said>,
    /// Enter came before the songs: the first one plays when they do
    eager: bool,
}

/// How it goes with the key that is being saved
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Setup {
    #[default]
    Still,
    Saving,
    Saved,
    Failed(Said),
}

#[derive(Default)]
pub struct Spotify {
    state: Mutex<State>,
    turn: AtomicU64,
    version: AtomicU64,
    /// The spotlight and the settings
    wakers: Mutex<Vec<Waker>>,
    setup: Mutex<Setup>,
    /// The program, and which one it is: the end of an old one says nothing about the new
    player: Mutex<(Option<Child>, u64)>,
}

/// What comes after `/sp`, if that is what was typed
pub fn wanted(typed: &str) -> Option<&str> {
    let (word, rest) = typed.trim().split_once(char::is_whitespace).filter(|_| there())?;
    word.eq_ignore_ascii_case("/sp").then_some(rest.trim())
}

/// Beside metal, or built in the dotfiles
fn program() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().map(|exe| exe.with_file_name("sp.exe"));
    let built = settings_folder().join("sp\\target\\release\\sp.exe");
    beside.into_iter().chain([built]).find(|p| p.exists())
}

/// Whether there is who plays
pub fn there() -> bool {
    static THERE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *THERE.get_or_init(|| cfg!(debug_assertions) || program().is_some())
}

/// Where Soloist lives, as `sp/` knows it. Not with the settings, because of the key
pub fn folder() -> PathBuf {
    crate::local().join("soloist")
}

pub fn has_soloist() -> bool {
    folder().join("soloist.exe").exists()
}

/// Only whether it is there: nobody but Soloist reads it
pub fn has_key() -> bool {
    folder().join(r"data\credentials\api_key").exists()
}

#[cfg(not(test))]
fn configured() -> bool {
    has_soloist() && has_key()
}

/// Tests give the same on a computer without Soloist
#[cfg(test)]
fn configured() -> bool {
    CONFIGURED.get()
}

#[cfg(test)]
thread_local!(static CONFIGURED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) });

/// Whether someone has already entered in the browser
pub fn has_account() -> bool {
    folder().with_file_name("spotify").join("credentials.json").exists()
}

const EXPIRED: Tr = Tr("O Soloist venceu. Baixe o novo: veja o README de dotfiles\\sp", "Soloist has expired. Download the new one: see the README of dotfiles\\sp");
const NOT_OPEN: Tr = Tr("O Soloist não abriu: {}", "Soloist didn't open: {}");

/// The player only speaks Portuguese. What it is known to say is said in both here
fn told(why: &str) -> Said {
    const FIXED: [Tr; 6] = [
        EXPIRED,
        Tr("Falta o Soloist, o tocador do Spotify. Veja o README de dotfiles\\sp", "Soloist, the Spotify player, is missing. See the README of dotfiles\\sp"),
        Tr("Falta a chave do Soloist. Veja o README de dotfiles\\sp", "The Soloist key is missing. See the README of dotfiles\\sp"),
        Tr("O Soloist não respondeu", "Soloist didn't answer"),
        Tr("sem conexão com o Spotify", "no connection to Spotify"),
        Tr("música inválida", "invalid song"),
    ];
    const WITH_MORE: [Tr; 2] = [NOT_OPEN, Tr("O Soloist fechou: {}", "Soloist closed: {}")];
    let fixed = FIXED.into_iter().find(|t| t.0 == why).map(Said::Ours);
    let longer = || WITH_MORE.into_iter().find_map(|t| Some(Said::About(t, why.strip_prefix(t.0.trim_end_matches("{}"))?.into())));
    // From another version of it
    let expired = || why.contains("venceu").then_some(Said::Ours(EXPIRED));
    fixed.or_else(longer).or_else(expired).unwrap_or_else(|| Said::Theirs(why.into()))
}

/// What Soloist would not take
fn wrong(key: &str) -> Option<Tr> {
    match key.trim() {
        "" => Some(Tr("Cole a chave antes de salvar", "Paste the key before saving")),
        k if k.contains(char::is_whitespace) || k.contains(char::is_control) || k.len() > 4096 => Some(Tr("Isso não parece uma chave: ela não tem espaços", "That doesn't look like a key: it has no spaces")),
        _ => None,
    }
}

/// Hands the key to Soloist, which keeps it. It goes through its input: what is in the command
/// line can be seen by every program
fn write_key(folder: &Path, key: &SecretString) -> Result<(), Said> {
    let mut last = String::new();
    // The old one may still be leaving its folder
    for _ in 0..15 {
        let mut child = yt::quiet(folder.join("soloist.exe")).args(["setup-api-key", "--data-dir"]).arg(folder.join("data"))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| Said::About(NOT_OPEN, e.to_string()))?;
        if let Some(mut pipe) = child.stdin.take() {
            let _ = key.expose_secret(|k| pipe.write_all(k.trim().as_bytes()).and_then(|_| pipe.write_all(b"\n")));
        }
        let out = child.wait_with_output().map_err(|e| Said::Theirs(e.to_string()))?;
        if out.status.success() {
            return Ok(());
        }
        let said = [out.stderr, out.stdout].concat();
        last = String::from_utf8_lossy(&said).lines().find_map(|l| l.trim().strip_prefix("Error: ").map(str::to_string)).unwrap_or_default();
        if !last.contains("lock") && !last.contains("another session") {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(Said::About(Tr("O Soloist não guardou a chave: {}", "Soloist didn't keep the key: {}"), last))
}

impl Spotify {
    pub fn listen(&self, waker: Waker) {
        self.wakers.lock().unwrap().push(waker);
    }

    pub fn setup(&self) -> Setup {
        self.setup.lock().unwrap().clone()
    }

    fn set_up(&self, how: Setup) {
        *self.setup.lock().unwrap() = how;
        self.changed();
    }

    /// Something that is done in the settings, and not in the browser
    pub fn needs_setup(&self) -> bool {
        !configured() || self.expired()
    }

    pub fn expired(&self) -> bool {
        self.state().trouble == Some(EXPIRED.into())
    }

    pub fn login_state(&self) -> Login {
        self.state().login
    }

    pub fn save_key(self: &Arc<Self>, key: SecretString) {
        if let Some(why) = key.expose_secret(wrong) {
            return self.set_up(Setup::Failed(why.into()));
        }
        if !has_soloist() {
            return self.set_up(Setup::Failed(Tr("Primeiro baixe o Soloist", "Download Soloist first").into()));
        }
        if self.setup() == Setup::Saving {
            return;
        }
        self.set_up(Setup::Saving);
        let me = self.clone();
        std::thread::spawn(move || {
            let done = {
                // Nobody starts another one meanwhile: Soloist only takes a key when it is not running
                let mut player = me.player.lock().unwrap();
                if let Some(mut old) = player.0.take() {
                    player.1 += 1;
                    let _ = old.kill();
                    let _ = old.wait();
                }
                write_key(&folder(), &key)
            };
            drop(key);
            match done {
                Ok(()) => {
                    {
                        let mut s = me.state();
                        (s.login, s.trouble) = (Login::Unknown, None);
                    }
                    me.set_up(Setup::Saved);
                    // With an account it does not open the browser: it only says whether all is well
                    if has_account() {
                        me.send(json!({ "do": "login" }));
                    }
                }
                Err(why) => me.set_up(Setup::Failed(why)),
            }
        });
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
        for wake in self.wakers.lock().unwrap().iter() {
            wake();
        }
    }

    /// The songs of the last search, and whether a newer one is on its way
    pub fn songs(&self) -> (Arc<Vec<Song>>, bool) {
        let s = self.state();
        (s.songs.clone(), s.asked != s.answered)
    }

    /// The songs that answer what is typed now
    pub fn ready(&self) -> Arc<Vec<Song>> {
        let (songs, waiting) = self.songs();
        if waiting { Arc::default() } else { songs }
    }

    /// Enter before the songs are here. It counts only for what is typed now
    pub fn hurry(&self) {
        let mut s = self.state();
        s.eager = s.asked != s.answered;
    }

    /// The song Enter was waiting for, once
    pub fn hurried(&self) -> Option<Song> {
        let mut s = self.state();
        if !s.eager || s.asked != s.answered {
            return None;
        }
        s.eager = false;
        s.songs.first().cloned()
    }

    pub fn needs_login(&self) -> bool {
        matches!(self.state().login, Login::Out | Login::Waiting | Login::Setup)
    }

    /// Why there are no songs
    pub fn why(&self) -> String {
        if self.expired() {
            return tr("O Soloist venceu. Enter mostra onde baixar o novo", "Soloist has expired. Enter shows where to download the new one").into();
        }
        if self.needs_login() && self.needs_setup() {
            return tr("Falta configurar o Spotify. Enter abre as configurações", "Spotify isn't set up yet. Enter opens the settings").into();
        }
        let s = self.state();
        match (&s.trouble, s.login) {
            (Some(trouble), _) => trouble.now(),
            (_, Login::Out) => tr("Conectar o Spotify: abre o navegador para você entrar na sua conta", "Connect Spotify: opens the browser for you to sign in").into(),
            (_, Login::Waiting) => tr("Esperando você entrar no navegador. Enter abre a página de novo", "Waiting for you to sign in, in the browser. Enter opens the page again").into(),
            _ if s.asked != s.answered => tr("buscando...", "searching...").into(),
            _ => tr("nenhuma música encontrada", "no songs found").into(),
        }
    }

    pub fn clear(&self) {
        self.turn.fetch_add(1, Ordering::AcqRel);
        let mut s = self.state();
        // What the player needs is still true the next time
        let trouble = s.trouble.take().filter(|_| s.login == Login::Setup);
        *s = State { login: s.login, trouble, ..Default::default() };
    }

    pub fn search(self: &Arc<Self>, query: &str) {
        {
            let mut s = self.state();
            if s.asked == query {
                return;
            }
            s.asked = query.into();
            s.eager = false;
            if s.login != Login::Setup {
                s.trouble = None;
            }
        }
        let turn = self.turn.fetch_add(1, Ordering::AcqRel) + 1;
        let (me, query) = (self.clone(), query.to_string());
        std::thread::spawn(move || {
            std::thread::sleep(PAUSE);
            if me.is_current(turn) {
                me.send(json!({ "do": "search", "turn": turn, "text": query }));
            }
        });
    }

    pub fn play(self: &Arc<Self>, song: &Song) {
        self.send(json!({ "do": "play", "uri": song.uri }));
    }

    pub fn login(self: &Arc<Self>) {
        // The page may have been closed, and only a new player asks for it again
        if self.state().login == Login::Waiting && let Some(mut old) = self.player.lock().unwrap().0.take() {
            let _ = old.kill();
            let _ = old.wait();
        }
        self.send(json!({ "do": "login" }));
    }

    fn is_current(&self, turn: u64) -> bool {
        self.turn.load(Ordering::Acquire) == turn
    }

    fn send(self: &Arc<Self>, order: Value) {
        let mut player = self.player.lock().unwrap();
        let alive = player.0.as_mut().is_some_and(|p| matches!(p.try_wait(), Ok(None)));
        if !alive {
            // It ends when its input closes, which also happens if metal falls
            let Some(Ok(mut child)) = program().map(|p| yt::quiet(p).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()) else {
                drop(player);
                return self.trouble(Tr("não achei o tocador do Spotify, o sp.exe", "couldn't find the Spotify player, sp.exe"));
            };
            let out = child.stdout.take().unwrap();
            player.0 = Some(child);
            player.1 += 1;
            let (me, which) = (self.clone(), player.1);
            std::thread::spawn(move || me.hear(out, which));
        }
        let pipe = player.0.as_mut().and_then(|p| p.stdin.as_mut());
        let sent = pipe.is_some_and(|p| writeln!(p, "{order}").and_then(|_| p.flush()).is_ok());
        drop(player);
        if !sent {
            self.trouble(Tr("o tocador do Spotify parou", "the Spotify player stopped"));
        }
    }

    fn trouble(&self, why: Tr) {
        self.state().trouble = Some(why.into());
        self.changed();
    }

    fn hear(self: Arc<Self>, out: ChildStdout, which: u64) {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Ok(said) = serde_json::from_str(&line) {
                self.take(&said);
            }
        }
        if self.player.lock().unwrap().1 == which {
            self.state().login = Login::Unknown;
            self.trouble(Tr("o tocador do Spotify parou", "the Spotify player stopped"));
        }
    }

    fn take(self: &Arc<Self>, said: &Value) {
        match said["is"].as_str() {
            Some("login") => {
                let login = match said["state"].as_str() {
                    Some("in") => Login::In,
                    Some("waiting") => Login::Waiting,
                    Some("setup") => Login::Setup,
                    _ => Login::Out,
                };
                let again = {
                    let mut s = self.state();
                    let came_in = login == Login::In && matches!(s.login, Login::Out | Login::Waiting);
                    s.login = login;
                    s.trouble = said["why"].as_str().map(told);
                    (came_in && s.asked != s.answered).then(|| s.asked.clone())
                };
                // What was typed before entering
                if let Some(text) = again {
                    self.send(json!({ "do": "search", "turn": self.turn.load(Ordering::Acquire), "text": text }));
                }
            }
            Some("found") => {
                let turn = said["turn"].as_u64().unwrap_or_default();
                let missing: Vec<(String, String)> = {
                    let mut s = self.state();
                    if !self.is_current(turn) {
                        return;
                    }
                    s.answered = s.asked.clone();
                    s.songs = Arc::new(said["songs"].as_array().into_iter().flatten().filter_map(read).collect());
                    s.trouble = said["why"].is_string().then(|| Tr("o Spotify não respondeu à busca", "Spotify didn't answer the search").into());
                    let songs = s.songs.clone();
                    s.pictures.retain(|uri, _| songs.iter().any(|v| v.uri == *uri));
                    songs.iter().filter(|v| !v.cover.is_empty() && !s.pictures.contains_key(&v.uri)).map(|v| (v.uri.clone(), v.cover.clone())).collect()
                };
                let me = self.clone();
                std::thread::spawn(move || {
                    // The files are named by their place: a ":" can't be in a name
                    let files: Vec<(String, String)> = missing.iter().enumerate().map(|(i, (_, cover))| (i.to_string(), cover.clone())).collect();
                    yt::pictures(&format!("metal-sp-{}-{turn}", std::process::id()), &files, || me.is_current(turn), |file, image| {
                        let Some((uri, _)) = file.parse::<usize>().ok().and_then(|i| missing.get(i)) else { return };
                        me.state().pictures.insert(uri.clone(), image);
                        me.changed();
                    });
                });
            }
            Some("error") => self.state().trouble = said["why"].as_str().map(told),
            _ => return,
        }
        self.changed();
    }

    pub fn picture(&self, song: &Song) -> El {
        let out = el().size(PICTURE, PICTURE).clip_rounded(radius() * 0.4).fill(raised()).center();
        match self.state().pictures.get(&song.uri) {
            Some(image) => out.child(fades(el().key("picture")).size(PICTURE, PICTURE).pixels_fit(image.pixels(), SurfaceFit::Fill)),
            None => out.child(at_once(t("♪", BODY, faint()))),
        }
    }

    /// As if the player had answered, for the tests and the pictures of the README
    #[cfg(any(test, debug_assertions))]
    pub fn pretend(&self, query: &str, login: Login, songs: Vec<Song>) {
        let answered = if login == Login::In { query } else { "" };
        *self.state() = State { asked: query.into(), answered: answered.into(), songs: Arc::new(songs), login, ..Default::default() };
    }
}

fn read(v: &Value) -> Option<Song> {
    let text = |name: &str| v[name].as_str().unwrap_or_default().to_string();
    let uri = text("uri");
    let id = uri.strip_prefix("spotify:track:")?;
    if id.len() != 22 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let about = [text("artist"), text("album")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  ");
    let cover = Some(text("cover")).filter(|c| c.starts_with("https://")).unwrap_or_default();
    Some(Song { title: text("title"), about, cover, length: yt::clock(v["length"].as_u64().unwrap_or_default() / 1000), uri })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(turn: u64) -> Value {
        json!({ "is": "found", "turn": turn, "songs": [
            { "uri": "spotify:track:0123456789012345678901", "title": "Azul da Cor do Mar", "artist": "Tim Maia", "album": "Tim Maia", "cover": "", "length": 201000 },
            { "uri": "spotify:track:..\\bad", "title": "Bad", "length": 1 },
        ] })
    }

    fn asked(query: &str) -> Arc<Spotify> {
        let sp = Arc::new(Spotify::default());
        sp.state().asked = query.into();
        sp
    }

    #[test]
    fn knows_what_is_not_a_key() {
        assert_eq!(wrong(" abc-123_x\n"), None);
        assert!(["", "  \n", "two words", "a\nb", &"x".repeat(5000)].iter().all(|k| wrong(k).is_some()));
        let sp = Arc::new(Spotify::default());
        sp.save_key(SecretString::from(String::from("two words")));
        assert!(matches!(sp.setup(), Setup::Failed(_)));
    }

    /// With the real Soloist, in a folder of its own: the key in use is not touched
    #[test]
    #[ignore]
    fn soloist_takes_a_key() {
        let dir = std::env::temp_dir().join(format!("metal-key-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        std::fs::copy(folder().join("soloist.exe"), dir.join("soloist.exe")).unwrap();
        let done = write_key(&dir, &SecretString::from(String::from("only-a-test")));
        let there = dir.join(r"data\credentials\api_key").exists();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((done, there), (Ok(()), true));
    }

    #[test]
    fn knows_what_is_asked() {
        assert_eq!(wanted("/sp tim maia "), Some("tim maia"));
        assert_eq!(wanted("/SP a"), Some("a"));
        assert_eq!((wanted("/sp "), wanted("/spx a"), wanted("sp a")), (None, None, None));
    }

    #[test]
    fn shows_only_the_answer_to_what_is_typed() {
        let sp = asked("tim maia");
        sp.turn.store(2, Ordering::Release);
        sp.take(&answer(1));
        assert!(sp.ready().is_empty() && sp.why() == "buscando...");
        sp.take(&answer(2));
        let songs = sp.ready();
        assert_eq!(songs.len(), 1);
        assert_eq!((songs[0].about.as_str(), songs[0].length.as_str()), ("Tim Maia  ·  Tim Maia", "3:21"));
    }

    #[test]
    fn enter_waits_for_the_songs() {
        let sp = asked("tim maia");
        sp.hurry();
        assert_eq!(sp.hurried(), None);
        sp.take(&answer(0));
        assert_eq!(sp.hurried().unwrap().title, "Azul da Cor do Mar");
        // Only once, and never for songs that were already here
        assert_eq!(sp.hurried(), None);
        sp.hurry();
        assert_eq!(sp.hurried(), None);
    }

    #[test]
    fn asks_to_enter_and_says_what_went_wrong() {
        let sp = asked("");
        sp.take(&json!({ "is": "login", "state": "out" }));
        assert!(sp.needs_login() && sp.why().starts_with("Conectar"));
        // Without Soloist or its key there is nowhere to enter yet
        CONFIGURED.set(false);
        assert!(sp.why().starts_with("Falta configurar"));
        CONFIGURED.set(true);
        sp.take(&json!({ "is": "login", "state": "setup", "why": "Falta a chave" }));
        assert!(sp.needs_login() && sp.why() == "Falta a chave");
        sp.clear();
        assert_eq!(sp.why(), "Falta a chave");
        sp.take(&json!({ "is": "login", "state": "in" }));
        assert!(!sp.needs_login() && sp.why() == "nenhuma música encontrada");
        sp.take(&json!({ "is": "error", "why": "sem conexão" }));
        assert_eq!(sp.why(), "sem conexão");
        // Closing the spotlight forgets the search and the trouble, not the login
        sp.clear();
        assert!(sp.why() == "nenhuma música encontrada" && sp.state().login == Login::In);
    }
}
