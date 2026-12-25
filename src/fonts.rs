//! The font of everything Metal writes. One comes with it, and the others are the ones installed.
use crate::settings;
use rune::{Family, Tx};
use std::cell::Cell;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::LPARAM;
use windows::Win32::Graphics::Gdi::*;

pub const OWN: &str = "IBM Plex Mono";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub name: &'static str,
    /// All its letters have the same width
    pub mono: bool,
}

/// The same text for as long as the program runs. There are only as many as fonts
pub fn name(text: &str) -> &'static str {
    static ALL: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut all = ALL.lock().unwrap();
    let all = all.get_or_insert_default();
    if let Some(n) = all.get(text) {
        return n;
    }
    let n: &'static str = Box::leak(text.to_string().into_boxed_str());
    all.insert(n);
    n
}

/// What can be a name in a list of families
pub fn valid(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= 64 && !text.contains(['"', ',', '\\'])
}

/// Metal's own, then the ones of one width, then the others
pub fn all() -> &'static [Face] {
    static ALL: OnceLock<Vec<Face>> = OnceLock::new();
    ALL.get_or_init(|| sorted(installed()))
}

unsafe extern "system" fn each(font: *const LOGFONTW, _: *const TEXTMETRICW, kind: u32, out: LPARAM) -> i32 {
    let (font, out) = unsafe { (&*font, &mut *(out.0 as *mut Vec<(String, bool)>)) };
    let n = font.lfFaceName.iter().position(|c| *c == 0).unwrap_or(font.lfFaceName.len());
    // Letters, and not drawings. The old ones made of dots can only be drawn by Windows itself
    if ![SYMBOL_CHARSET, OEM_CHARSET].contains(&font.lfCharSet) && kind & RASTER_FONTTYPE == 0 {
        out.push((String::from_utf16_lossy(&font.lfFaceName[..n]), font.lfPitchAndFamily & 3 == FIXED_PITCH.0));
    }
    1
}

fn installed() -> Vec<(String, bool)> {
    let mut out = vec![];
    unsafe {
        let dc = GetDC(None);
        let any = LOGFONTW { lfCharSet: DEFAULT_CHARSET, ..Default::default() };
        EnumFontFamiliesExW(dc, &any, Some(each), LPARAM(&mut out as *mut _ as isize), 0);
        ReleaseDC(None, dc);
    }
    out
}

fn sorted(mut all: Vec<(String, bool)>) -> Vec<Face> {
    all.retain(|(n, _)| valid(n) && !n.starts_with('@') && n != OWN);
    all.sort_by_key(|(n, mono)| (!mono, n.to_lowercase()));
    all.dedup_by(|a, b| a.0 == b.0);
    // "Cascadia Code Light" is Cascadia Code, only lighter
    const KINDS: [&str; 18] = [
        "Thin", "ExtraLight", "Light", "SemiLight", "Semilight", "SemiBold", "Semibold", "Medium", "Bold", "ExtraBold", "Black", "Condensed", "SemiCondensed",
        "SemiConde", "SemiConden", "Cond", "Demi", "Retina",
    ];
    let names: HashSet<String> = all.iter().map(|a| a.0.clone()).collect();
    all.retain(|(n, _)| {
        let mut words: Vec<&str> = n.split(' ').collect();
        while words.len() > 1 && words.last().is_some_and(|w| KINDS.contains(w)) {
            words.pop();
        }
        let base = words.join(" ");
        base == *n || !names.contains(&base)
    });
    std::iter::once(Face { name: OWN, mono: true }).chain(all.into_iter().map(|(n, mono)| Face { name: name(&n), mono })).collect()
}

/// Whether all the letters of this font have the same width
pub fn mono(font: &'static str) -> bool {
    thread_local!(static LAST: Cell<(&'static str, bool)> = const { Cell::new((OWN, true)) });
    let (last, mono) = LAST.get();
    if last == font {
        return mono;
    }
    let mono = !all().iter().any(|f| f.name == font && !f.mono);
    LAST.set((font, mono));
    mono
}

/// Where the chosen font is for Rune. In a text of `Mono` it gives each accented letter the width
/// of a cell, and in the other fonts "vídeos" had a hole on each side of the í
pub fn family() -> Family {
    if mono(settings::now().font) { Family::Mono } else { Family::Sans }
}

/// As Rune wants them: the chosen one, and Metal's own for what it does not have
pub fn families(font: &'static str) -> (&'static str, &'static str) {
    let (sans, own) = rune_theme_opencode::FAMILIES;
    if font == OWN {
        return (sans, own);
    }
    let chosen = name(&format!("\"{font}\", {own}"));
    if mono(font) { (sans, chosen) } else { (chosen, own) }
}

/// Changes the letters of every window when the settings did. Tells whether it had to
pub fn follow(tx: &mut Tx) -> bool {
    thread_local!(static NOW: Cell<Option<&'static str>> = const { Cell::new(None) });
    let font = settings::now().font;
    let changed = NOW.replace(Some(font)) != Some(font);
    if changed {
        let (sans, mono) = families(font);
        tx.set_font_families(sans, mono);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_family_once() {
        let list = ["Verdana", "@Arial", "Cascadia Code Light", "Cascadia Code", "Consolas", "Segoe UI Light SemiCondensed", "Segoe UI", "Arial Black", "Consolas", "Bad, Name"];
        let faces = sorted(list.iter().map(|n| (n.to_string(), n.starts_with("Ca") || n.starts_with("Co"))).collect());
        let names: Vec<_> = faces.iter().map(|f| f.name).collect();
        assert_eq!(names, [OWN, "Cascadia Code", "Consolas", "Arial Black", "Segoe UI", "Verdana"]);
    }

    #[test]
    fn finds_the_ones_of_windows() {
        assert!(all().iter().any(|f| *f == Face { name: "Consolas", mono: true }), "{:?}", all());
        assert!(all().iter().any(|f| *f == Face { name: "Segoe UI", mono: false }));
        assert!(all().iter().all(|f| f.name != "Fixedsys" && f.name != "Wingdings"));
    }

    #[test]
    fn accents_have_their_own_width() {
        type Word = (&'static str, rune::TextStyle);
        let width = |word, font| {
            let family = if mono(font) { Family::Mono } else { Family::Sans };
            let spec = rune::AppSpec::<Word> {
                fonts: rune_theme_opencode::FONTS, families: families(font),
                ..rune::AppSpec::without_init("word", (400.0, 40.0), |s: &Word, _| rune::row().child(rune::text(s.0).key("word").font(s.1)))
            };
            let state = (word, rune::TextStyle { family, ..crate::look::BODY });
            let mut rt = rune::App::new(spec).with_state(state).headless_runtime((400.0, 40.0), rune::Env::default());
            rt.frame(0.0);
            crate::look::film::at(&rt, "word").unwrap()[2]
        };
        for font in ["Segoe UI", "Verdana", "Consolas", OWN] {
            assert!((width("vídeos", font) - width("videos", font)).abs() < 0.6, "{font}");
        }
        assert!(width("iiiiii", "Verdana") < width("mmmmmm", "Verdana") * 0.5);
    }
}
