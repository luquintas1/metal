//! New versions of Metal. GitHub is asked which one is the last, and nothing is installed without a
//! click: a shell that closes by itself in the middle of something would be worse than an old one.
//!
//! The installer comes from the release, has to have the hash that GitHub tells for it, and runs
//! without asking anything: it closes this Metal, puts the new one in its place and opens it again
//! (`/REOPEN=1`, in `installer/metal.iss`).
use crate::net::{Level, Net};
use crate::{local, settings, sys, yt};
use rune::Waker;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Who tells which version is the last. Another server only has to answer the same fields
const LATEST: &str = "https://api.github.com/repos/luquintas1/metal/releases/latest";
/// Nothing is brought from anywhere else, whatever the answer says
const FILES: &str = "https://github.com/luquintas1/metal/releases/download/";
pub const PAGE: &str = "https://github.com/luquintas1/metal/releases/latest";
pub const MINE: &str = env!("CARGO_PKG_VERSION");

/// Metal has just started, and there is more to do
const FIRST: Duration = Duration::from_secs(60);
const EVERY: Duration = Duration::from_secs(3 * 60 * 60);
/// GitHub did not answer
const AGAIN: Duration = Duration::from_secs(30 * 60);
/// The installer has 16 MB. Something much bigger is not it
const MOST: u64 = 200_000_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    address: String,
    /// SHA-256, in lower case
    hash: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Unknown,
    Looking,
    /// This one is the last
    Current,
    Ready(Release),
    Bringing(Release),
    Installing(Release),
    /// Why, and the one that was being installed
    Failed(&'static str, Option<Release>),
}

impl State {
    fn busy(&self) -> bool {
        matches!(self, State::Looking | State::Bringing(_) | State::Installing(_))
    }
}

// ---- What there is ----

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|n| n.parse().ok());
    let out = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(out)
}

/// The version in the answer, when it is newer than `mine`. An error if the answer makes no sense
fn read(answer: &Value, mine: &str) -> Result<Option<Release>, &'static str> {
    const ODD: &str = "o GitHub respondeu algo estranho";
    let version = answer["tag_name"].as_str().and_then(|t| t.strip_prefix('v')).ok_or(ODD)?;
    if numbers(version).ok_or(ODD)? <= numbers(mine).ok_or(ODD)? {
        return Ok(None);
    }
    let name = format!("metal-{version}-setup.exe");
    let file = answer["assets"].as_array().into_iter().flatten().find(|a| a["name"] == *name).ok_or("a versão nova ainda não tem instalador")?;
    let address = format!("{FILES}v{version}/{name}");
    let hash = file["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())).ok_or(ODD)?;
    if file["browser_download_url"] != *address || file["size"].as_u64().is_none_or(|n| n > MOST) {
        return Err(ODD);
    }
    Ok(Some(Release { version: version.into(), address, hash: hash.to_lowercase() }))
}

/// Never by http, not even when it is sent to another address
fn curl() -> std::process::Command {
    let mut c = yt::curl();
    c.args(["--fail", "--location", "--proto", "=https", "--connect-timeout", "15", "-A", concat!("metal/", env!("CARGO_PKG_VERSION"))]);
    c
}

fn ask(mine: &str) -> Result<Option<Release>, &'static str> {
    const SILENT: &str = "o GitHub não respondeu";
    let out = curl().args(["--max-time", "30", "-H", "Accept: application/vnd.github+json", "-H", "X-GitHub-Api-Version: 2022-11-28", LATEST])
        .stdout(Stdio::piped()).output().map_err(|_| SILENT)?;
    if !out.status.success() {
        return Err(SILENT);
    }
    read(&serde_json::from_slice(&out.stdout).map_err(|_| SILENT)?, mine)
}

// ---- Bringing it ----

fn hash(bytes: &[u8]) -> Option<String> {
    use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    let mut out = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut out) }.is_ok().then(|| out.iter().map(|b| format!("{b:02x}")).collect())
}

fn folder() -> PathBuf {
    local().join("update")
}

/// The installer, only if it is the one that GitHub has
fn bring(r: &Release, dir: &Path) -> Result<PathBuf, &'static str> {
    const DISK: &str = "não deu para guardar o instalador";
    std::fs::create_dir_all(dir).map_err(|_| DISK)?;
    let file = dir.join(format!("metal-{}-setup.exe", r.version));
    let done = curl().args(["--max-time", "900", "--max-filesize", &MOST.to_string(), "-o"]).arg(&file).arg(&r.address).status();
    if !done.is_ok_and(|s| s.success()) {
        let _ = std::fs::remove_file(&file);
        return Err("não deu para baixar");
    }
    if std::fs::read(&file).ok().and_then(|b| hash(&b)).as_deref() != Some(&r.hash) {
        let _ = std::fs::remove_file(&file);
        return Err("o arquivo baixado não confere");
    }
    Ok(file)
}

/// Where the installer has put this one. A copy that was compiled here has nothing to update
fn installed() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    dir.join("unins000.exe").exists().then_some(dir)
}

/// Only comes back if something went wrong: the installer closes Metal
fn install(setup: &Path, dir: &Path) -> &'static str {
    use std::os::windows::process::CommandExt;
    let _ = yt::quiet(setup).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CURRENTUSER", "/REOPEN=1"])
        // Inno wants the quotes after the equals sign
        .raw_arg(format!("/DIR=\"{}\"", dir.display())).status();
    "o instalador não terminou"
}

// ---- What the windows see ----

static VERSION: AtomicU64 = AtomicU64::new(0);
static WAKERS: Mutex<Vec<Waker>> = Mutex::new(vec![]);

#[cfg(not(test))]
fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    static NOW: Mutex<State> = Mutex::new(State::Unknown);
    f(&mut NOW.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Tests run at the same time, and each has its own
#[cfg(test)]
fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    thread_local!(static NOW: std::cell::RefCell<State> = Default::default());
    NOW.with(|now| f(&mut now.borrow_mut()))
}

pub fn now() -> State {
    with(|s| s.clone())
}

/// Goes up with each change
pub fn version() -> u64 {
    VERSION.load(Ordering::Acquire)
}

pub fn listen(waker: Waker) {
    WAKERS.lock().unwrap().push(waker);
}

pub fn set(new: State) {
    with(|s| *s = new);
    changed();
}

fn changed() {
    VERSION.fetch_add(1, Ordering::Release);
    WAKERS.lock().unwrap().iter().for_each(|wake| wake());
}

/// The version that the bar tells about
pub fn news() -> Option<String> {
    match now() {
        State::Ready(r) | State::Bringing(r) | State::Installing(r) | State::Failed(_, Some(r)) if settings::now().updates => Some(r.version),
        _ => None,
    }
}

/// False when it is already doing something
fn begin(f: impl FnOnce(&State) -> State) -> bool {
    let free = with(|s| {
        let free = !s.busy();
        if free {
            *s = f(s);
        }
        free
    });
    if free {
        changed();
    }
    free
}

/// Tells whether there was an answer
fn look() -> bool {
    if !begin(|_| State::Looking) {
        return true;
    }
    let found = ask(MINE);
    let answered = found.is_ok();
    set(match found {
        Ok(Some(r)) => State::Ready(r),
        Ok(None) => State::Current,
        Err(why) => State::Failed(why, None),
    });
    answered
}

/// What the button does: looks for a new version, or installs the one that was found
pub fn press() {
    let found = match now() {
        State::Ready(r) | State::Failed(_, Some(r)) => r,
        _ => {
            std::thread::spawn(look);
            return;
        }
    };
    let Some(dir) = installed() else { return sys::open(PAGE, "") };
    if !begin(|_| State::Bringing(found.clone())) {
        return;
    }
    std::thread::spawn(move || {
        let why = match bring(&found, &folder()) {
            Ok(setup) => {
                set(State::Installing(found.clone()));
                install(&setup, &dir)
            }
            Err(why) => why,
        };
        set(State::Failed(why, Some(found)));
    });
}

/// Whether it is time to ask by itself. One that was already found stays on the screen
fn due(state: &State, allowed: bool, level: Level, next: Instant, now: Instant) -> bool {
    allowed && level == Level::Internet && now >= next && !state.busy() && !matches!(state, State::Failed(_, Some(_)))
}

/// For as long as the program runs
pub fn run(net: fn() -> Net) {
    std::thread::spawn(move || {
        std::thread::sleep(FIRST);
        // The installer that brought this one is done by now
        let _ = std::fs::remove_dir_all(folder());
        let mut next = Instant::now();
        loop {
            if due(&now(), settings::now().updates, net().level, next, Instant::now()) {
                next = Instant::now() + if look() { EVERY } else { AGAIN };
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

/// For the pictures and the tests
#[cfg(any(test, debug_assertions))]
pub fn pretend() -> Release {
    Release { version: "9.8.7".into(), address: String::new(), hash: String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn answer(version: &str) -> Value {
        let name = format!("metal-{version}-setup.exe");
        json!({ "tag_name": format!("v{version}"), "assets": [
            { "name": "SHA256SUMS.txt" },
            { "name": name, "size": 16_000_000, "digest": format!("sha256:{}", "Ab".repeat(32)), "browser_download_url": format!("{FILES}v{version}/{name}") },
        ] })
    }

    #[test]
    fn only_a_newer_one_is_news() {
        let found = |new: &str, mine: &str| read(&answer(new), mine).unwrap().map(|r| r.version);
        assert_eq!(found("0.2.0", "0.1.9"), Some("0.2.0".into()));
        // As numbers, and not as letters
        assert_eq!(found("0.10.0", "0.9.0"), Some("0.10.0".into()));
        assert_eq!((found("0.1.1", "0.1.1"), found("0.1.0", "0.1.1"), found("0.9.9", "1.0.0")), (None, None, None));
        assert_eq!(read(&answer("0.2.0"), "0.1.0").unwrap().unwrap().hash, "ab".repeat(32));
    }

    #[test]
    fn what_is_odd_is_not_installed() {
        let with = |f: fn(&mut Value)| {
            let mut a = answer("0.2.0");
            f(&mut a);
            read(&a, "0.1.0")
        };
        assert!(with(|_| {}).is_ok());
        assert!(with(|a| a["assets"][1]["browser_download_url"] = "https://example.com/metal-0.2.0-setup.exe".into()).is_err());
        assert!(with(|a| a["assets"][1]["digest"] = Value::Null).is_err());
        assert!(with(|a| a["assets"][1]["digest"] = "sha256:123".into()).is_err());
        assert!(with(|a| a["assets"][1]["size"] = (MOST + 1).into()).is_err());
        assert!(with(|a| a["assets"] = json!([])).is_err());
        for tag in ["0.2.0", "v0.2", "v0.2.0.1", "v0.2.0-beta", r"v..\..\0.2.0"] {
            let mut a = answer("0.2.0");
            a["tag_name"] = tag.into();
            assert!(read(&a, "0.1.0").is_err(), "{tag}");
        }
        assert!(read(&json!({ "message": "API rate limit exceeded" }), "0.1.0").is_err());
    }

    #[test]
    fn it_asks_only_when_allowed() {
        let now = Instant::now();
        let late = now + Duration::from_secs(1);
        assert!(due(&State::Unknown, true, Level::Internet, now, now));
        assert!(!due(&State::Unknown, false, Level::Internet, now, now) && !due(&State::Unknown, true, Level::Local, now, now));
        assert!(!due(&State::Current, true, Level::Internet, late, now) && !due(&State::Bringing(pretend()), true, Level::Internet, now, now));
        // Why it failed stays until somebody reads it
        assert!(due(&State::Failed("", None), true, Level::Internet, now, now) && !due(&State::Failed("", Some(pretend())), true, Level::Internet, now, now));
    }

    #[test]
    fn who_turned_it_off_is_not_told() {
        set(State::Ready(pretend()));
        assert_eq!(news(), Some("9.8.7".into()));
        settings::change(|s| s.updates = false);
        assert_eq!(news(), None);
    }

    #[test]
    fn it_knows_the_hash() {
        assert_eq!(hash(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    #[ignore = "uses the internet, and brings an installer without opening it"]
    fn brings_the_last_one() {
        let found = ask("0.0.1").unwrap().unwrap();
        let dir = std::env::temp_dir().join(format!("metal-update-{}", std::process::id()));
        let file = bring(&found, &dir).unwrap();
        println!("{found:?} {file:?}");
        assert_eq!(ask("999.0.0"), Ok(None));
        assert_eq!(bring(&Release { hash: "0".repeat(64), ..found }, &dir), Err("o arquivo baixado não confere"));
        assert!(!file.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
