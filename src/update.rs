//! New versions of Metal, that install themselves when it opens, before it takes the place of the
//! taskbar. One that comes out while it is open is only brought: it goes in the next time it opens,
//! or with a click on the bar. A shell never closes by itself in the middle of something.
//!
//! The installer comes from the release, has to have the hash that GitHub tells for it, and runs
//! without asking anything: it closes this Metal, puts the new one in its place and opens it again
//! (`/REOPEN=1`, in `installer/metal.iss`).
use crate::lang::Tr;
use crate::net::{Level, Net};
use crate::{local, settings, sys, yt};
use rune::Waker;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, MutexGuard};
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
/// Seconds for the question and for the file. Whoever is opening Metal waits for them
const OPENING: (u32, u32) = (4, 30);
const OPEN: (u32, u32) = (30, 900);
/// One that does not install would close Metal each time it opens
const TRIES: u64 = 2;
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
    /// It is here, and goes in the next time Metal opens
    Ready(Release),
    Bringing(Release),
    Installing(Release),
    /// Why, and the one that was being installed
    Failed(Tr, Option<Release>),
}

impl State {
    fn found(&self) -> Option<&Release> {
        match self {
            State::Ready(r) | State::Bringing(r) | State::Installing(r) | State::Failed(_, Some(r)) => Some(r),
            _ => None,
        }
    }
}

// ---- What there is ----

pub const EARLY: Tr = Tr("a versão nova ainda não tem instalador", "the new version has no installer yet");
pub const BROKEN: Tr = Tr("o arquivo baixado não confere", "the downloaded file isn't right");

fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|n| n.parse().ok());
    let out = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(out)
}

/// The version in the answer, when it is newer than `mine`. An error if the answer makes no sense
fn read(answer: &Value, mine: &str) -> Result<Option<Release>, Tr> {
    const ODD: Tr = Tr("o GitHub respondeu algo estranho", "GitHub answered something odd");
    let version = answer["tag_name"].as_str().and_then(|t| t.strip_prefix('v')).ok_or(ODD)?;
    if numbers(version).ok_or(ODD)? <= numbers(mine).ok_or(ODD)? {
        return Ok(None);
    }
    let name = format!("metal-{version}-setup.exe");
    let file = answer["assets"].as_array().into_iter().flatten().find(|a| a["name"] == *name).ok_or(EARLY)?;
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
    c.args(["--fail", "--location", "--proto", "=https", "-A", concat!("metal/", env!("CARGO_PKG_VERSION"))]);
    c
}

fn ask(mine: &str, seconds: u32) -> Result<Option<Release>, Tr> {
    const SILENT: Tr = Tr("o GitHub não respondeu", "GitHub didn't answer");
    let out = curl().args(["--max-time", &seconds.to_string(), "-H", "Accept: application/vnd.github+json", "-H", "X-GitHub-Api-Version: 2022-11-28", LATEST])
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
fn bring(r: &Release, dir: &Path, seconds: u32) -> Result<PathBuf, Tr> {
    const DISK: Tr = Tr("não deu para guardar o instalador", "couldn't save the installer");
    std::fs::create_dir_all(dir).map_err(|_| DISK)?;
    let file = dir.join(format!("metal-{}-setup.exe", r.version));
    let good = || std::fs::read(&file).ok().and_then(|b| hash(&b)).as_deref() == Some(&r.hash);
    if good() {
        return Ok(file);
    }
    let done = curl().args(["--max-time", &seconds.to_string(), "--max-filesize", &MOST.to_string(), "-o"]).arg(&file).arg(&r.address).status();
    if !done.is_ok_and(|s| s.success()) {
        let _ = std::fs::remove_file(&file);
        return Err(Tr("não deu para baixar", "couldn't download it"));
    }
    if !good() {
        let _ = std::fs::remove_file(&file);
        return Err(BROKEN);
    }
    Ok(file)
}

/// Written beside the installer: right after the computer starts there may be no internet to ask
fn keep(r: &Release, dir: &Path) {
    let _ = std::fs::write(dir.join("ready.json"), json!({ "version": r.version, "address": r.address, "hash": r.hash }).to_string());
}

fn kept(dir: &Path, mine: &str) -> Option<Release> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("ready.json")).ok()?).ok()?;
    let text = |name: &str| v[name].as_str().map(str::to_string);
    let r = Release { version: text("version")?, address: text("address")?, hash: text("hash")? };
    (numbers(&r.version)? > numbers(mine)? && r.address.starts_with(FILES)).then_some(r)
}

/// How many times this version was already tried
fn tries(dir: &Path, version: &str) -> u64 {
    let v: Value = std::fs::read_to_string(dir.join("tries.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if v["version"] == *version { v["tries"].as_u64().unwrap_or(0) } else { 0 }
}

/// Where the installer has put this one. A copy that was compiled here has nothing to update
fn installed() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    dir.join("unins000.exe").exists().then_some(dir)
}

/// Opens the installer, which only shows how far it is, and opens Metal again. Not when the try can't
/// be written down: with a full disk Metal would go on closing and opening
fn installer(setup: &Path, dir: &Path, r: &Release) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    let done = tries(&folder(), &r.version) + 1;
    std::fs::write(folder().join("tries.json"), json!({ "version": r.version, "tries": done }).to_string())?;
    yt::quiet(setup).args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CURRENTUSER", "/REOPEN=1"])
        // Inno wants the quotes after the equals sign
        .raw_arg(format!("/DIR=\"{}\"", dir.display())).spawn()
}

const UNFINISHED: Tr = Tr("a instalação não terminou", "the installation didn't finish");

/// The one to install now, if any. Without an answer it is the one that was brought before
fn choose(answer: Result<Option<Release>, Tr>, kept: Option<Release>) -> Option<Release> {
    answer.unwrap_or(kept)
}

/// Before anything is on the screen. True when a new version is on its way, and this one has to
/// leave: the installer opens the new one
pub fn opening() -> bool {
    let Some(dir) = installed().filter(|_| settings::now().updates) else { return false };
    let answer = ask(MINE, OPENING.0);
    let known = answer.is_ok();
    let Some(r) = choose(answer, kept(&folder(), MINE)) else {
        if known {
            set(State::Current);
        }
        return false;
    };
    if tries(&folder(), &r.version) >= TRIES {
        set(State::Failed(UNFINISHED, Some(r)));
        return false;
    }
    // Too slow for now: `run` brings it, for the next time
    let Ok(setup) = bring(&r, &folder(), OPENING.1) else { return false };
    installer(&setup, &dir, &r).is_ok()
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
        State::Ready(r) | State::Installing(r) | State::Failed(_, Some(r)) => Some(r.version),
        _ => None,
    }
}

/// Whoever has it is the only one that looks, brings or installs
fn work() -> MutexGuard<'static, ()> {
    static WORK: Mutex<()> = Mutex::new(());
    WORK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Asks, and brings what is new. Tells whether it all went well
fn look(_turn: &MutexGuard<()>) -> bool {
    let old = now();
    // What is already on the screen stays there meanwhile
    if old.found().is_none() {
        set(State::Looking);
    }
    let new = match ask(MINE, OPEN.0) {
        Ok(Some(r)) if old.found() == Some(&r) && matches!(old, State::Ready(_)) => old,
        Ok(Some(r)) if tries(&folder(), &r.version) >= TRIES => State::Failed(UNFINISHED, Some(r)),
        // A copy that was compiled here only tells about it
        Ok(Some(r)) if installed().is_none() => State::Ready(r),
        Ok(Some(r)) => {
            set(State::Bringing(r.clone()));
            match bring(&r, &folder(), OPEN.1) {
                Ok(_) => {
                    keep(&r, &folder());
                    State::Ready(r)
                }
                Err(why) => State::Failed(why, Some(r)),
            }
        }
        Ok(None) => {
            // Also one that was taken back after it was brought
            let _ = std::fs::remove_dir_all(folder());
            State::Current
        }
        Err(_) if old.found().is_some() => old,
        Err(why) => State::Failed(why, None),
    };
    let good = matches!(new, State::Ready(_) | State::Current);
    if new != now() {
        set(new);
    }
    good
}

/// What the button does: looks for a new version, or installs right now the one that there is
pub fn press() {
    if now().found().is_some() && installed().is_none() {
        return sys::open(PAGE, "");
    }
    std::thread::spawn(|| {
        let turn = work();
        let (Some(r), Some(dir)) = (now().found().cloned(), installed()) else {
            look(&turn);
            return;
        };
        set(State::Bringing(r.clone()));
        let why = match bring(&r, &folder(), OPEN.1) {
            Ok(setup) => {
                set(State::Installing(r.clone()));
                // It closes Metal, so what comes after this is only for when it could not
                let _ = installer(&setup, &dir, &r).and_then(|mut c| c.wait());
                UNFINISHED
            }
            Err(why) => why,
        };
        set(State::Failed(why, Some(r)));
    });
}

/// For as long as the program runs
pub fn run(net: fn() -> Net) {
    std::thread::spawn(move || {
        std::thread::sleep(FIRST);
        // Who opened Metal has just asked, when there was internet
        let mut next = Instant::now() + if now() == State::Current { EVERY } else { Duration::ZERO };
        loop {
            if settings::now().updates && net().level == Level::Internet && Instant::now() >= next {
                next = Instant::now() + if look(&work()) { EVERY } else { AGAIN };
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

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("metal-update-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn without_internet_it_installs_what_it_has() {
        let dir = dir("kept");
        let r = read(&answer("0.2.0"), "0.1.0").unwrap().unwrap();
        assert_eq!(kept(&dir, "0.1.0"), None);
        keep(&r, &dir);
        assert_eq!(kept(&dir, "0.1.0"), Some(r.clone()));
        // Already in
        assert_eq!(kept(&dir, "0.2.0"), None);
        assert_eq!(choose(Err(BROKEN), Some(r.clone())), Some(r.clone()));
        // It was taken back, or there is one that is even newer
        assert_eq!(choose(Ok(None), Some(r.clone())), None);
        let newer = read(&answer("0.3.0"), "0.1.0").unwrap();
        assert_eq!(choose(Ok(newer.clone()), Some(r.clone())), newer);
        keep(&Release { address: "https://example.com/a.exe".into(), ..r }, &dir);
        assert_eq!(kept(&dir, "0.1.0"), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_was_brought_is_not_brought_again() {
        let dir = dir("brought");
        let r = Release { version: "0.2.0".into(), address: "https://localhost:1/nothing".into(), hash: hash(b"abc").unwrap() };
        std::fs::write(dir.join("metal-0.2.0-setup.exe"), b"abc").unwrap();
        assert!(bring(&r, &dir, 2).is_ok());
        // Somebody changed it
        std::fs::write(dir.join("metal-0.2.0-setup.exe"), b"abd").unwrap();
        assert!(bring(&r, &dir, 2).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn it_counts_the_tries_of_each_version() {
        let dir = dir("tries");
        assert_eq!(tries(&dir, "0.2.0"), 0);
        std::fs::write(dir.join("tries.json"), r#"{"version": "0.2.0", "tries": 2}"#).unwrap();
        assert_eq!((tries(&dir, "0.2.0"), tries(&dir, "0.3.0")), (2, 0));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_bar_tells_when_it_is_here() {
        for (state, tells) in [(State::Current, false), (State::Bringing(pretend()), false), (State::Ready(pretend()), true), (State::Failed(BROKEN, Some(pretend())), true), (State::Failed(BROKEN, None), false)] {
            set(state);
            assert_eq!(news().is_some(), tells);
        }
    }

    #[test]
    fn it_knows_the_hash() {
        assert_eq!(hash(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    #[ignore = "uses the internet, and brings an installer without opening it"]
    fn brings_the_last_one() {
        let found = ask("0.0.1", 30).unwrap().unwrap();
        let dir = std::env::temp_dir().join(format!("metal-update-{}", std::process::id()));
        let file = bring(&found, &dir, 60).unwrap();
        println!("{found:?} {file:?}");
        assert_eq!(ask("999.0.0", 30), Ok(None));
        assert_eq!(bring(&Release { hash: "0".repeat(64), ..found }, &dir, 60), Err(BROKEN));
        assert!(!file.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
