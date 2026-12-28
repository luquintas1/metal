//! What Metal says, in Portuguese and in English. Both are always written side by side, where they
//! are used, so that neither can be forgotten: a text with only one of them does not compile.
//!
//! - `tr("agora", "now")` is a fixed text, and costs nothing
//! - `tr!("{n} linhas", "{n} lines")` is a text with values, as `format!`
//! - `Tr("Cantos", "Corners")` is both of them, for tables and for what is kept. `now()` chooses
//!
//! What is saved in files and the keys of the elements never change with the language: where a `Tr`
//! has a name in them, it is always `.0`.
use std::sync::OnceLock;
#[cfg(not(test))]
use std::sync::atomic::{AtomicU8, Ordering};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

/// Portuguese, and English
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tr(pub &'static str, pub &'static str);

impl Tr {
    /// What is called the same in both
    pub const fn same(text: &'static str) -> Tr {
        Tr(text, text)
    }

    /// In the one that is not in use
    pub fn other(self) -> &'static str {
        if english() { self.0 } else { self.1 }
    }

    pub fn now(self) -> &'static str {
        if english() { self.1 } else { self.0 }
    }
}

impl From<Tr> for String {
    fn from(text: Tr) -> String {
        text.now().into()
    }
}

pub fn tr(pt: &'static str, en: &'static str) -> &'static str {
    Tr(pt, en).now()
}

/// `format!` in the two languages, with the same values. Everybody has it: `main.rs` brings this module
/// before the others
macro_rules! tr {
    ($pt:literal, $en:literal $(, $value:expr)* $(,)?) => {
        if $crate::lang::english() { format!($en $(, $value)*) } else { format!($pt $(, $value)*) }
    };
}

/// Something that is kept to be shown later, maybe in the other language by then
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Ours(Tr),
    /// With something in the place of `{}`
    About(Tr, String),
    /// Of another program, or of Windows
    Theirs(String),
}

impl Said {
    pub fn now(&self) -> String {
        match self {
            Said::Ours(text) => text.now().into(),
            Said::About(text, what) => text.now().replace("{}", what),
            Said::Theirs(text) => text.clone(),
        }
    }
}

impl From<Tr> for Said {
    fn from(text: Tr) -> Said {
        Said::Ours(text)
    }
}

/// The choices of `/config`, each one in its own language. The first is the one of Windows
pub const LANGUAGES: [Tr; 3] = [Tr("Automático", "Automatic"), Tr::same("Português"), Tr::same("English")];
/// As they are in `metal.json`
pub const NAMES: [&str; 3] = ["auto", "pt", "en"];
const AUTO: usize = 0;
const EN: usize = 2;

/// Whether the texts of Windows are in one that is not Portuguese, of Brazil or of any other place
fn foreign(language: u16) -> bool {
    const PORTUGUESE: u16 = 0x16;
    language & 0x3ff != PORTUGUESE
}

/// What the choice gives here. It asks Windows only once: there a new language needs a new session
fn is_english(choice: usize) -> bool {
    static FOREIGN: OnceLock<bool> = OnceLock::new();
    match choice {
        // The tests do not depend on the computer
        AUTO => !cfg!(test) && *FOREIGN.get_or_init(|| foreign(unsafe { GetUserDefaultUILanguage() })),
        choice => choice == EN,
    }
}

/// 0 until the settings are read, and then 1 for Portuguese and 2 for English. Not in the settings
/// themselves, which are locked while something changes them
#[cfg(not(test))]
static NOW: AtomicU8 = AtomicU8::new(0);

#[cfg(not(test))]
pub fn english() -> bool {
    if NOW.load(Ordering::Relaxed) == 0 {
        crate::settings::now();
    }
    NOW.load(Ordering::Relaxed) == 2
}

/// From `settings.rs`, each time they change
#[cfg(not(test))]
pub fn choose(choice: usize) {
    NOW.store(1 + is_english(choice) as u8, Ordering::Relaxed);
}

// Tests run at the same time, and each has its own. All of them start in Portuguese
#[cfg(test)]
thread_local!(static NOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

#[cfg(test)]
pub fn english() -> bool {
    NOW.get()
}

#[cfg(test)]
pub fn choose(choice: usize) {
    NOW.set(is_english(choice));
}

/// `METAL_LANGUAGE=en metal --window ... --snap ...` draws in that one, whatever the settings say
#[cfg(all(debug_assertions, not(test)))]
pub fn asked() -> Option<usize> {
    let name = std::env::var("METAL_LANGUAGE").ok()?;
    NAMES.iter().position(|n| *n == name)
}

const MONTHS: [Tr; 12] = [
    Tr("janeiro", "January"), Tr("fevereiro", "February"), Tr("março", "March"), Tr("abril", "April"), Tr("maio", "May"), Tr("junho", "June"),
    Tr("julho", "July"), Tr("agosto", "August"), Tr("setembro", "September"), Tr("outubro", "October"), Tr("novembro", "November"), Tr("dezembro", "December"),
];
const DAYS: [Tr; 7] = [Tr("dom", "Sun"), Tr("seg", "Mon"), Tr("ter", "Tue"), Tr("qua", "Wed"), Tr("qui", "Thu"), Tr("sex", "Fri"), Tr("sáb", "Sat")];

/// From 0
pub fn month(n: usize) -> &'static str {
    MONTHS[n % 12].now()
}

/// The first three letters of the name
fn short(n: usize) -> &'static str {
    let name = month(n);
    &name[..name.char_indices().nth(3).map_or(name.len(), |c| c.0)]
}

/// "qui 24 dez", or "Thu Dec 24". The day of the week counts from Sunday, and the month from 1
pub fn date((week, day, month): (u16, u16, u16)) -> String {
    let (week, month) = (DAYS[week as usize % 7].now(), short(month as usize + 11));
    tr!("{week} {day} {month}", "{week} {month} {day}")
}

/// "24/12", or "Dec 24": the numbers alone would say another day to half of the world
pub fn day(day: u16, month: u16) -> String {
    let name = short(month as usize + 11);
    tr!("{day:02}/{month:02}", "{name} {day}")
}

/// Of a date like "2026-12-24". It comes from the internet: whatever is not one gives nothing
pub fn full(date: &str) -> Option<String> {
    let [y, m, d] = date.split('-').collect::<Vec<_>>()[..] else { return None };
    let (month, of_month) = (m.parse().ok().filter(|m| (1..=12).contains(m))?, d.parse().ok()?);
    let short = day(of_month, month);
    Some(tr!("{d}/{m}/{y}", "{short}, {y}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings;

    #[test]
    fn windows_in_portuguese_gives_portuguese() {
        // pt-BR, pt-PT; en-US, en-GB, es-ES, de-DE, ja-JP
        assert!([0x0416, 0x0816].iter().all(|l| !foreign(*l)));
        assert!([0x0409, 0x0809, 0x0c0a, 0x0407, 0x0411].iter().all(|l| foreign(*l)));
    }

    #[test]
    fn the_language_changes_at_once() {
        let kept = Said::About(Tr("Não deu para entrar em {}", "Couldn't join {}"), "Casa".into());
        let n = 3;
        let all = || (tr("agora", "now"), tr!("{n} linhas, {}", "{n} lines, {}", 1 + 1), kept.now(), LANGUAGES[0].now());
        assert_eq!(all(), ("agora", "3 linhas, 2".into(), "Não deu para entrar em Casa".into(), "Automático"));
        settings::change(|s| s.language = 2);
        assert_eq!(all(), ("now", "3 lines, 2".into(), "Couldn't join Casa".into(), "Automatic"));
        settings::change(|s| s.language = 1);
        assert_eq!(all().0, "agora");
        // The one of Windows, that in the tests is always Portuguese
        settings::change(|s| s.language = 2);
        settings::change(|s| s.language = 0);
        assert_eq!(all().0, "agora");
    }

    #[test]
    fn dates_are_written_as_people_do() {
        let all = || (date((4, 24, 12)), date((6, 1, 3)), day(5, 9), full("2026-09-05"), month(2));
        assert_eq!(all(), ("qui 24 dez".into(), "sáb 1 mar".into(), "05/09".into(), Some("05/09/2026".into()), "março"));
        let short = || (1..=12).map(|m| date((0, 1, m))).collect::<Vec<_>>().join(" ");
        assert!(short().contains("jan") && short().contains("mai") && short().contains("out"));
        settings::change(|s| s.language = 2);
        assert_eq!(all(), ("Thu Dec 24".into(), "Sat Mar 1".into(), "Sep 5".into(), Some("Sep 5, 2026".into()), "March"));
        for odd in ["", "2026", "2026-13-01", "2026-00-01", "a-b-c", "1-2-3-4"] {
            assert_eq!(full(odd), None, "{odd}");
        }
    }
}
