//! What the settings screen changes (`/config`). What is only Metal's is in `metal.json`, and the
//! look in `appearance.json`, beside it. Who has an `appearance.ps1` there takes the look to other
//! programs too: it is given the new values, and writes the file.
//!
//! Metal itself changes at once. The files wait until nothing has changed for a moment, or a
//! slider would write them for each pixel.
use crate::fonts;
use crate::lang::{self, Tr, tr};
use crate::lava;
use crate::switch;
use crate::themes::{self, THEMES};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub accent: u32, // 0xrrggbb
    pub radius: u32,
    pub gap: u32,
    pub dim: u32, // Opacity of the windows without focus, in %
    pub theme: usize, // In `THEMES`
    pub bar: u32, // The color of the bar, the dock and the island, or `OF_THEME`
    pub font: &'static str,
    pub text: u32, // How big the letters are, in %
    pub flow: bool,
    pub pointer: bool, // The mouse pointer is of metal too
    pub intro: bool, // The planet that melts into the logo when Metal opens
    pub melt: bool, // Windows melt into the dock when minimized, and stretch when maximized
    pub cube: bool, // The monitor turns, as a block of metal, to show another workspace
    pub switch: usize, // Alt+Tab, in `switch::STYLES`
    pub slide: bool, // Windows glide to their new places (`slide.rs`)
    pub buttons: bool, // The three of the window in use are drops of metal (`buttons.rs`)
    pub numbers: bool,
    pub island: bool,
    pub toasts: bool, // The notifications are shown by Metal, and not by Windows
    pub privacy: bool, // The bar tells who uses the microphone and the camera
    pub tiles: bool, // Metal puts each window in its place
    pub ping: bool, // How good the internet is gets measured, which sends something out
    pub lyrics: bool, // The island can ask LRCLIB for the words of the music
    pub updates: bool, // Metal asks GitHub for new versions, and installs them when it opens
    pub language: usize, // In `LANGUAGES`
    pub copies: bool, // What is copied can be found again in the spotlight, until Metal closes
    pub accents: bool, // A letter that is held shows its accents (`accents.rs`)
    pub mixer: usize, // In `lava::STYLES`
    pub rave: u32, // How many colors the mixer has beside the ones of the programs, in %
    pub dock: Dock,
    pub cast: Cast,
    pub captions: Captions,
}

/// Where the dock is and how it behaves
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dock {
    pub side: usize, // In `SIDES`
    pub size: u32,   // Of the icons
    pub zoom: u32,   // How much they grow under the mouse, in %
    pub hide: bool,  // Only comes when the mouse touches its edge of the screen
    pub trash: bool,
}

/// The keys that are pressed, on the screen (`cast.rs`)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cast {
    pub on: bool,
    pub corner: usize, // In `CORNERS`
    pub size: u32,     // Of a key
    pub seconds: u32,  // How long they stay
    pub lines: u32,    // How many shortcuts, or pieces of text, are seen at once
    pub quiet: bool,   // Only the shortcuts, and not what is typed
}

/// What is said, written on the screen (`captions.rs`)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Captions {
    pub on: bool,       // Never saved: Metal does not open the microphone by itself
    pub source: usize,  // In `SOURCES`
    pub spoken: usize,  // In `SPOKEN`
    pub target: usize,  // In `TARGETS`
    pub original: bool, // What was said is there too, and not only the translation
    pub size: u32,      // Of the letters
    pub top: bool,
}

pub const SOURCES: [Tr; 2] = [Tr("Microfone", "Microphone"), Tr("Computador", "Computer")];
const SOURCE_NAMES: [&str; 2] = ["microphone", "computer"];
pub const SPOKEN: [Tr; 8] = [
    Tr("Automático", "Automatic"), Tr("Português", "Portuguese"), Tr("Inglês", "English"), Tr("Espanhol", "Spanish"), Tr("Francês", "French"), Tr("Alemão", "German"), Tr("Italiano", "Italian"), Tr("Japonês", "Japanese"),
];
/// As the model of the speech knows them, and as they are in `metal.json`
pub const SPOKEN_CODES: [&str; 8] = ["auto", "pt-BR", "en-US", "es-US", "fr-FR", "de-DE", "it-IT", "ja-JP"];
pub const TARGETS: [Tr; 8] = [
    Tr("Não traduzir", "Do not translate"), Tr("Português", "Portuguese"), Tr("Inglês", "English"), Tr("Espanhol", "Spanish"), Tr("Francês", "French"), Tr("Alemão", "German"), Tr("Italiano", "Italian"), Tr("Japonês", "Japanese"),
];
/// The same for the translator
pub const TARGET_NAMES: [&str; 8] = ["", "Brazilian Portuguese", "English", "Spanish", "French", "German", "Italian", "Japanese"];

impl Default for Captions {
    fn default() -> Self {
        Captions { on: false, source: 0, spoken: 1, target: 2, original: true, size: 24, top: false }
    }
}

/// The corners of the screen, from left to right and from top to bottom
pub const CORNERS: [Tr; 4] = [
    Tr("Superior esquerda", "Top left"), Tr("Superior direita", "Top right"), Tr("Inferior esquerda", "Bottom left"), Tr("Inferior direita", "Bottom right"),
];
const CORNER_NAMES: [&str; 4] = ["top-left", "top-right", "bottom-left", "bottom-right"];

impl Default for Cast {
    fn default() -> Self {
        Cast { on: false, corner: 2, size: 44, seconds: 3, lines: 3, quiet: false }
    }
}

/// The sides of the screen, as they are called on the screen and in `metal.json`
pub const SIDES: [Tr; 2] = [Tr("Embaixo", "Bottom"), Tr("À direita", "Right")];
const SIDE_NAMES: [&str; 2] = ["bottom", "right"];
pub const BOTTOM: usize = 0;

impl Default for Dock {
    fn default() -> Self {
        Dock { side: BOTTOM, size: 48, zoom: 60, hide: false, trash: true }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings { accent: 0xff9e64, radius: 16, gap: 8, dim: 80, theme: 0, bar: OF_THEME, font: fonts::OWN, text: 100, flow: true, pointer: false, intro: true, melt: true, cube: true, switch: 0, slide: true, buttons: false, numbers: true, island: true, toasts: true, privacy: true, tiles: true, ping: true, lyrics: true, updates: true, language: 0, copies: true, accents: false, mixer: 0, rave: 70, dock: Dock::default(), cast: Cast::default(), captions: Captions::default() }
    }
}

/// No color of its own
pub const OF_THEME: u32 = u32::MAX;

/// In Portuguese, the same names as in `appearance.ps1`, without spaces and accents
pub const COLORS: [(Tr, u32); 16] = [
    (Tr("Laranja", "Orange"), 0xff9e64),
    (Tr("Âmbar", "Amber"), 0xffb454),
    (Tr("Vermelho", "Red"), 0xff7a7a),
    (Tr("Rosa", "Pink"), 0xff8fc7),
    (Tr("Roxo", "Purple"), 0xb99bff),
    (Tr("Azul", "Blue"), 0x7ab0ff),
    (Tr("Ciano", "Cyan"), 0x6fd3ff),
    (Tr("Verde", "Green"), 0x95d56e),
    (Tr("Rosa claro", "Light pink"), 0xffc2dd),
    (Tr("Pink", "Hot pink"), 0xff66ad),
    (Tr("Salmão", "Salmon"), 0xffa08f),
    (Tr("Lilás", "Lilac"), 0xd9b8ff),
    (Tr("Lavanda", "Lavender"), 0xa9b4ff),
    (Tr("Menta", "Mint"), 0x8ff0c8),
    (Tr("Amarelo", "Yellow"), 0xffe066),
    (Tr("Branco", "White"), 0xf0f0f0),
];

/// For the bar
pub const BARS: [(Tr, u32); 16] = [
    (Tr("Do tema", "From the theme"), OF_THEME),
    (Tr("Rosa-bebê", "Baby pink"), 0xffd1e3),
    (Tr("Rosa", "Pink"), 0xff8fc7),
    (Tr("Pink", "Hot pink"), 0xff4f9e),
    (Tr("Cereja", "Cherry"), 0xb3124f),
    (Tr("Vinho", "Wine"), 0x3d1026),
    (Tr("Ameixa", "Plum"), 0x2a1030),
    (Tr("Roxo", "Purple"), 0x4a2a8a),
    (Tr("Azul-noite", "Midnight blue"), 0x101d3a),
    (Tr("Azul", "Blue"), 0x2a63c9),
    (Tr("Petróleo", "Teal"), 0x0d3b3e),
    (Tr("Verde", "Green"), 0x1f5c3a),
    (Tr("Laranja", "Orange"), 0xff9e64),
    (Tr("Amarelo", "Yellow"), 0xffe066),
    (Tr("Cinza", "Gray"), 0x3a3a3a),
    (Tr("Branco", "White"), 0xf5f5f5),
];

/// What `appearance.ps1` takes
pub const RADIUS: (u32, u32) = (0, 24);
pub const GAP: (u32, u32) = (0, 40);
pub const DIM: (u32, u32) = (40, 100);
/// Of the dock
pub const SIZE: (u32, u32) = (32, 72);
pub const ZOOM: (u32, u32) = (0, 100);
pub const TEXT: (u32, u32) = (85, 120);
/// Of the keycaster
pub const CAP: (u32, u32) = (28, 72);
pub const SECONDS: (u32, u32) = (1, 10);
pub const LINES: (u32, u32) = (1, 6);
/// Of the mixer
pub const RAVE: (u32, u32) = (0, 100);
/// Of the captions
pub const LETTERS: (u32, u32) = (16, 40);

fn read(file: &Path) -> Value {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    // PowerShell may start it with a mark
    serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default()
}

fn load(dir: &Path) -> Settings {
    let (look, own) = (read(&dir.join("appearance.json")), read(&dir.join("metal.json")));
    let old = Settings::default();
    let within = |v: &Value, old: u32, (low, high): (u32, u32)| v.as_f64().map_or(old, |n| (n.round().max(0.0) as u32).clamp(low, high));
    let color = |v: &Value| v.as_str().and_then(|c| u32::from_str_radix(c.strip_prefix('#')?, 16).ok()).filter(|c| *c <= 0xffffff);
    let number = |key: &str, old: u32, limits| within(&look[key], old, limits);
    let on = |key: &str, old: bool| own[key].as_bool().unwrap_or(old);
    Settings {
        accent: color(&look["accent"]).unwrap_or(old.accent),
        radius: number("radius", old.radius, RADIUS),
        gap: number("gap", old.gap, GAP),
        dim: number("dim", old.dim, DIM),
        theme: own["theme"].as_str().and_then(themes::find).unwrap_or(old.theme),
        bar: color(&own["bar"]).unwrap_or(old.bar),
        font: own["font"].as_str().filter(|f| fonts::valid(f)).map_or(old.font, fonts::name),
        text: within(&own["text"], old.text, TEXT),
        flow: on("flow", old.flow),
        pointer: on("pointer", old.pointer),
        intro: on("intro", old.intro),
        melt: on("melt", old.melt),
        cube: on("cube", old.cube),
        switch: own["switch"].as_str().and_then(|s| switch::STYLE_NAMES.iter().position(|n| *n == s)).unwrap_or(old.switch),
        slide: on("slide", old.slide),
        buttons: on("buttons", old.buttons),
        numbers: on("numbers", old.numbers),
        island: on("island", old.island),
        toasts: on("toasts", old.toasts),
        privacy: on("privacy", old.privacy),
        tiles: on("tiles", old.tiles),
        ping: on("ping", old.ping),
        lyrics: on("lyrics", old.lyrics),
        updates: on("updates", old.updates),
        language: own["language"].as_str().and_then(|l| lang::NAMES.iter().position(|n| *n == l)).unwrap_or(old.language),
        copies: on("copies", old.copies),
        accents: on("accents", old.accents),
        mixer: own["mixer"].as_str().and_then(|s| lava::STYLE_NAMES.iter().position(|n| *n == s)).unwrap_or(old.mixer),
        rave: within(&own["rave"], old.rave, RAVE),
        dock: {
            let (d, old) = (&own["dock"], old.dock);
            Dock {
                side: d["side"].as_str().and_then(|s| SIDE_NAMES.iter().position(|n| *n == s)).unwrap_or(old.side),
                size: within(&d["size"], old.size, SIZE),
                zoom: within(&d["zoom"], old.zoom, ZOOM),
                hide: d["hide"].as_bool().unwrap_or(old.hide),
                trash: d["trash"].as_bool().unwrap_or(old.trash),
            }
        },
        cast: {
            let (c, old) = (&own["cast"], old.cast);
            Cast {
                on: c["on"].as_bool().unwrap_or(old.on),
                corner: c["corner"].as_str().and_then(|s| CORNER_NAMES.iter().position(|n| *n == s)).unwrap_or(old.corner),
                size: within(&c["size"], old.size, CAP),
                seconds: within(&c["seconds"], old.seconds, SECONDS),
                lines: within(&c["lines"], old.lines, LINES),
                quiet: c["quiet"].as_bool().unwrap_or(old.quiet),
            }
        },
        captions: {
            let (c, old) = (&own["captions"], old.captions);
            let named = |key: &str, all: &[&str], old: usize| c[key].as_str().and_then(|s| all.iter().position(|n| *n == s)).unwrap_or(old);
            Captions {
                on: false,
                source: named("source", &SOURCE_NAMES, old.source),
                spoken: named("spoken", &SPOKEN_CODES, old.spoken),
                target: named("target", &TARGET_NAMES, old.target),
                original: c["original"].as_bool().unwrap_or(old.original),
                size: within(&c["size"], old.size, LETTERS),
                top: c["top"].as_bool().unwrap_or(old.top),
            }
        },
    }
}

#[cfg(not(test))]
fn with<T>(f: impl FnOnce(&mut Settings) -> T) -> T {
    static NOW: OnceLock<Mutex<Settings>> = OnceLock::new();
    let start = || {
        #[cfg_attr(not(debug_assertions), allow(unused_mut))]
        let mut s = load(&crate::folder());
        #[cfg(debug_assertions)]
        if let Some(language) = lang::asked() {
            s.language = language;
        }
        lang::choose(s.language);
        Mutex::new(s)
    };
    f(&mut NOW.get_or_init(start).lock().unwrap())
}

/// Tests run at the same time, and each has its own
#[cfg(test)]
fn with<T>(f: impl FnOnce(&mut Settings) -> T) -> T {
    thread_local!(static NOW: std::cell::RefCell<Settings> = Default::default());
    NOW.with(|now| f(&mut now.borrow_mut()))
}

/// Whether the look goes to other programs too
pub fn shared() -> bool {
    static SCRIPT: OnceLock<bool> = OnceLock::new();
    *SCRIPT.get_or_init(|| cfg!(test) || crate::folder().join("appearance.ps1").exists())
}

pub fn now() -> Settings {
    with(|s| *s)
}

/// Goes up with each change, and when a save ends
static VERSION: AtomicU64 = AtomicU64::new(0);

pub fn version() -> u64 {
    VERSION.load(Ordering::Acquire)
}

/// Why the last ones could not be saved
static PROBLEM: Mutex<Option<String>> = Mutex::new(None);

pub fn problem() -> Option<String> {
    PROBLEM.lock().unwrap().clone()
}

pub fn change(f: impl FnOnce(&mut Settings)) {
    let changed = with(|s| {
        let old = *s;
        f(s);
        if s.language != old.language {
            lang::choose(s.language);
        }
        *s != old
    });
    // Without a listener this only draws pictures, and has to leave the files alone
    if changed && let Some(tell) = LISTENER.get() {
        VERSION.fetch_add(1, Ordering::Release);
        tell();
        let _ = saver().send(());
    }
}

static LISTENER: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// From now on changes are saved, and `changed` runs for each of them
pub fn keep(changed: impl Fn() + Send + Sync + 'static) {
    let _ = LISTENER.set(Box::new(changed));
}

fn saver() -> Sender<()> {
    static SAVER: OnceLock<Mutex<Sender<()>>> = OnceLock::new();
    let start = || {
        let (send, asked) = channel();
        std::thread::spawn(move || {
            while asked.recv().is_ok() {
                while asked.recv_timeout(Duration::from_millis(600)).is_ok() {}
                let problem = save(&crate::folder(), now()).err();
                *PROBLEM.lock().unwrap() = problem;
                VERSION.fetch_add(1, Ordering::Release);
                if let Some(tell) = LISTENER.get() {
                    tell();
                }
            }
        });
        Mutex::new(send)
    };
    SAVER.get_or_init(start).lock().unwrap().clone()
}

fn save(dir: &Path, new: Settings) -> Result<(), String> {
    let old = load(dir);
    let own = |s: &Settings| (s.theme, s.bar, s.font, s.text, s.flow, s.numbers, s.island, s.toasts, s.tiles, (s.ping, s.lyrics, s.updates, s.copies, s.privacy, s.language, s.pointer, s.intro, s.melt, s.cube, s.slide, s.buttons), (s.switch, s.dock, s.accents, s.mixer, s.rave), (s.cast, Captions { on: false, ..s.captions }));
    if own(&old) != own(&new) {
        let d = new.dock;
        let bar = (new.bar != OF_THEME).then(|| format!("#{:06x}", new.bar));
        let dock = json!({ "side": SIDE_NAMES[d.side], "size": d.size, "zoom": d.zoom, "hide": d.hide, "trash": d.trash });
        let c = new.cast;
        let cast = json!({ "on": c.on, "corner": CORNER_NAMES[c.corner], "size": c.size, "seconds": c.seconds, "lines": c.lines, "quiet": c.quiet });
        let c = new.captions;
        let captions = json!({ "source": SOURCE_NAMES[c.source], "spoken": SPOKEN_CODES[c.spoken], "target": TARGET_NAMES[c.target], "original": c.original, "size": c.size, "top": c.top });
        let all = json!({ "theme": THEMES[new.theme].name.0, "bar": bar, "font": new.font, "text": new.text, "flow": new.flow, "pointer": new.pointer, "intro": new.intro, "melt": new.melt, "cube": new.cube, "switch": switch::STYLE_NAMES[new.switch], "slide": new.slide, "buttons": new.buttons, "numbers": new.numbers, "island": new.island, "toasts": new.toasts, "privacy": new.privacy, "tiles": new.tiles, "ping": new.ping, "lyrics": new.lyrics, "updates": new.updates, "language": lang::NAMES[new.language], "copies": new.copies, "accents": new.accents, "mixer": lava::STYLE_NAMES[new.mixer], "rave": new.rave, "dock": dock, "cast": cast, "captions": captions });
        let text = serde_json::to_string_pretty(&all).unwrap_or_default();
        std::fs::write(dir.join("metal.json"), text + "\n").map_err(|e| e.to_string())?;
    }
    let look = |s: &Settings| (s.accent, s.radius, s.gap, s.dim);
    if look(&old) == look(&new) {
        return Ok(());
    }
    let script = dir.join("appearance.ps1");
    if !script.exists() {
        let all = json!({ "accent": format!("#{:06x}", new.accent), "radius": new.radius, "gap": new.gap, "dim": new.dim });
        let text = serde_json::to_string_pretty(&all).unwrap_or_default();
        return std::fs::write(dir.join("appearance.json"), text + "\n").map_err(|e| e.to_string());
    }
    let shell = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or(r"C:\Windows".into())).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let out = crate::yt::quiet(shell)
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(script)
        .args(["-Accent", &format!("#{:06x}", new.accent), "-Radius", &new.radius.to_string()])
        .args(["-Gap", &new.gap.to_string(), "-Dim", &new.dim.to_string()])
        .stderr(std::process::Stdio::piped())
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    Err(said.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(tr("appearance.ps1 falhou", "appearance.ps1 failed")).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("metal-settings-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_what_makes_sense() {
        let dir = folder("read");
        assert_eq!(load(&dir), Settings::default());
        std::fs::write(dir.join("appearance.json"), "\u{feff}{\"accent\": \"#7ab0ff\", \"radius\": 99, \"gap\": 12, \"dim\": \"x\"}").unwrap();
        std::fs::write(dir.join("metal.json"), "{\"flow\": false, \"theme\": \"Nord\", \"dock\": {\"side\": \"right\", \"size\": 500, \"hide\": 1}}").unwrap();
        let dock = Dock { side: 1, size: SIZE.1, ..Default::default() };
        assert_eq!(load(&dir), Settings { accent: 0x7ab0ff, radius: 24, gap: 12, theme: themes::find("Nord").unwrap(), flow: false, dock, ..Default::default() });
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// With a script that only writes down what it was given
    #[test]
    fn saves_each_thing_in_its_place() {
        let dir = folder("save");
        let script = "param([string]$Accent, [int]$Radius, [int]$Gap, [int]$Dim)\nif ($Gap -eq 13) { throw 'no luck' }\n\
            [IO.File]::WriteAllText(\"$PSScriptRoot\\appearance.json\", \"{`\"accent`\": `\"$Accent`\", `\"radius`\": $Radius, `\"gap`\": $Gap, `\"dim`\": $Dim}\")";
        std::fs::write(dir.join("appearance.ps1"), script).unwrap();
        let dock = Dock { side: 1, size: 40, zoom: 0, hide: true, trash: false };
        let own = Settings { theme: themes::find("Frosted").unwrap(), bar: 0xff8fc7, font: "Consolas", text: 110, flow: false, pointer: true, intro: false, melt: false, cube: false, switch: 1, slide: false, buttons: true, toasts: false, privacy: false, tiles: false, ping: false, lyrics: false, updates: false, language: 2, copies: false, accents: true, mixer: 1, rave: 30, dock, cast: Cast { on: true, corner: 1, size: 60, seconds: 7, lines: 5, quiet: true }, captions: Captions { on: false, source: 1, spoken: 2, target: 0, original: false, size: 30, top: true }, ..Default::default() };
        save(&dir, own).unwrap();
        assert!(dir.join("metal.json").exists() && !dir.join("appearance.json").exists());
        let all = Settings { accent: 0x00d56e, radius: 4, gap: 0, dim: 100, ..own };
        save(&dir, all).unwrap();
        assert_eq!(load(&dir), all);
        assert!(save(&dir, Settings { gap: 13, ..all }).unwrap_err().contains("no luck"));
        assert_eq!(load(&dir), all);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_microphone_never_opens_by_itself() {
        let dir = folder("captions");
        let on = Settings { captions: Captions { on: true, size: 30, ..Default::default() }, ..Default::default() };
        save(&dir, on).unwrap();
        assert_eq!(load(&dir).captions, Captions { size: 30, ..Default::default() });
        std::fs::write(dir.join("metal.json"), "{\"captions\": {\"on\": true, \"spoken\": \"klingon\", \"target\": \"Japanese\"}}").unwrap();
        assert_eq!(load(&dir).captions, Captions { target: 7, ..Default::default() });
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saves_the_look_without_a_script() {
        let dir = folder("alone");
        let all = Settings { accent: 0x00d56e, radius: 4, gap: 0, dim: 100, text: 110, ..Default::default() };
        save(&dir, all).unwrap();
        assert_eq!(load(&dir), all);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Only where the script is
    #[test]
    fn colors_are_the_ones_of_the_script() {
        let Ok(script) = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../appearance.ps1")) else { return };
        for (name, color) in COLORS {
            let name: String = name.0.to_lowercase().chars().filter(|c| *c != ' ').map(|c| match c { 'â' | 'ã' | 'á' => 'a', c => c }).collect();
            assert!(script.contains(&format!("{name} = '#{color:06x}'")), "{name}");
        }
    }

    #[test]
    fn the_language_is_kept_by_its_name() {
        let dir = folder("language");
        assert_eq!(load(&dir).language, 0, "the one of Windows");
        for (language, name) in lang::NAMES.into_iter().enumerate() {
            let all = Settings { language, theme: themes::find("Claro").unwrap(), ..Default::default() };
            save(&dir, all).unwrap();
            let text = std::fs::read_to_string(dir.join("metal.json")).unwrap();
            // The rest is written the same in all of them
            assert!(text.contains(&format!("\"{name}\"")) && text.contains("\"Claro\""), "{text}");
            assert_eq!(load(&dir), all);
        }
        std::fs::write(dir.join("metal.json"), "{\"language\": \"klingon\"}").unwrap();
        assert_eq!(load(&dir).language, 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn no_two_colors_have_the_same_name() {
        let two = |all: Vec<Tr>| {
            let names = |of: fn(Tr) -> &'static str| all.iter().map(|t| of(*t)).collect::<std::collections::HashSet<_>>().len();
            assert_eq!((names(|t| t.0), names(|t| t.1)), (all.len(), all.len()));
        };
        two(COLORS.iter().map(|c| c.0).collect());
        two(BARS.iter().map(|c| c.0).collect());
        two(themes::THEMES.iter().map(|t| t.name).collect());
    }
}
