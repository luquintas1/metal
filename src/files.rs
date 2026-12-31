//! The names of the user's files, in as little memory as they take: there can be 200 thousand of them, they stay for as
//! long as Metal is open, and most are never looked for. Each one is its name and the folder it is in, and the path is
//! only put together for what is found.
use crate::search::{Action, Item, fold};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Right inside of the home folder
const HOME: u32 = u32::MAX >> 1;
const FOLDER: u32 = 1 << 31;

struct Entry {
    /// The number of the folder it is in, and `FOLDER` if it is one too
    parent: u32,
    /// Where the names begin. Both are the same if there is nothing to fold
    name: u32,
    folded: u32,
    /// In bytes. Windows has no names over 255 letters
    long: u16,
    folded_long: u16,
}

#[derive(Default)]
pub struct Files {
    home: PathBuf,
    entries: Vec<Entry>,
    names: String,
    /// The few with names that are not text, which could not be opened by them
    odd: HashMap<u32, PathBuf>,
}

/// One of them, still without its path
#[derive(Clone, Copy)]
pub struct File<'a> {
    pub name: &'a str,
    pub folded: &'a str,
    pub folder: bool,
    pub at: usize,
}

impl Files {
    pub fn new(home: &Path) -> Self {
        Files { home: home.into(), ..Default::default() }
    }

    /// `parent` is what this gave for the folder it is in, or `None` in the home folder. `None` if there is no more room
    pub fn push(&mut self, parent: Option<u32>, name: &std::ffi::OsStr, folder: bool) -> Option<u32> {
        let at = u32::try_from(self.entries.len()).ok().filter(|at| *at < HOME)?;
        let text = name.to_string_lossy();
        let folded = fold(&text);
        let begin = u32::try_from(self.names.len()).ok()?;
        let long = u16::try_from(text.len()).ok()?;
        let folded_long = u16::try_from(folded.len()).ok()?;
        u32::try_from(self.names.len() + text.len() + folded.len()).ok()?;
        if name.to_str().is_none() {
            self.odd.insert(at, self.folder(parent.unwrap_or(HOME)).join(name));
        }
        self.names.push_str(&text);
        let mut second = begin;
        if folded != text {
            second = self.names.len() as u32;
            self.names.push_str(&folded);
        }
        self.entries.push(Entry { parent: parent.unwrap_or(HOME) | if folder { FOLDER } else { 0 }, name: begin, folded: second, long, folded_long });
        Some(at)
    }

    /// Gives back what was taken in advance
    pub fn done(mut self) -> Self {
        self.entries.shrink_to_fit();
        self.names.shrink_to_fit();
        self
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn get(&self, at: usize) -> File<'_> {
        let e = &self.entries[at];
        let text = |from: u32, long: u16| &self.names[from as usize..from as usize + long as usize];
        File { name: text(e.name, e.long), folded: text(e.folded, e.folded_long), folder: e.parent & FOLDER != 0, at }
    }

    pub fn iter(&self) -> impl Iterator<Item = File<'_>> {
        (0..self.len()).map(|at| self.get(at))
    }

    fn folder(&self, at: u32) -> PathBuf {
        if at == HOME { self.home.clone() } else { self.path(at as usize) }
    }

    pub fn path(&self, at: usize) -> PathBuf {
        let (mut parts, mut at) = (vec![], at as u32);
        let mut path = loop {
            if at == HOME {
                break self.home.clone();
            }
            if let Some(odd) = self.odd.get(&at) {
                break odd.clone();
            }
            parts.push(self.get(at as usize).name);
            at = self.entries[at as usize].parent & !FOLDER;
        };
        path.extend(parts.into_iter().rev());
        path
    }

    pub fn item(&self, at: usize) -> Item {
        let f = self.get(at);
        Item { name: f.name.into(), folded: f.folded.into(), action: Action::File(self.path(at)), folder: f.folder, exe: String::new() }
    }
}

/// How often each file was opened, without putting together the path of the ones that never were
pub struct Used<'a> {
    usage: &'a HashMap<String, u32>,
    names: HashSet<&'a str>,
}

impl<'a> Used<'a> {
    pub fn new(usage: &'a HashMap<String, u32>) -> Self {
        Used { usage, names: usage.keys().map(|k| k.rsplit('\\').next().unwrap_or(k)).collect() }
    }

    pub fn times(&self, files: &Files, f: File) -> u32 {
        if !self.names.contains(f.name) {
            return 0;
        }
        self.usage.get(&*files.path(f.at).to_string_lossy()).copied().unwrap_or(0)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::ffi::OsStr;

    /// As if these were the only ones. The folders in between come along
    pub fn files(home: &str, paths: &[(&str, bool)]) -> Files {
        let mut out = Files::new(Path::new(home));
        for (path, folder) in paths {
            let rest = Path::new(path).strip_prefix(home).unwrap();
            let (mut parent, parts) = (None, rest.iter().collect::<Vec<_>>());
            for (i, part) in parts.iter().enumerate() {
                let here: PathBuf = Path::new(home).join(parts[..=i].iter().collect::<PathBuf>());
                let known = (0..out.len()).find(|n| out.path(*n) == here).map(|n| n as u32);
                parent = known.or_else(|| out.push(parent, part, *folder || i + 1 < parts.len()));
            }
        }
        out.done()
    }

    #[test]
    fn an_entry_is_small() {
        assert_eq!(size_of::<Entry>(), 16);
    }

    #[test]
    fn puts_the_path_together() {
        let f = files(r"C:\u", &[(r"C:\u\Ação\b\Relatório.TXT", false), (r"C:\u\same.txt", false)]);
        let all: Vec<_> = f.iter().map(|x| (x.name, x.folded, x.folder, f.path(x.at))).collect();
        assert_eq!(all, [
            ("Ação", "acao", true, r"C:\u\Ação".into()), ("b", "b", true, r"C:\u\Ação\b".into()),
            ("Relatório.TXT", "relatorio.txt", false, r"C:\u\Ação\b\Relatório.TXT".into()), ("same.txt", "same.txt", false, r"C:\u\same.txt".into()),
        ]);
        let item = f.item(2);
        assert!(item.action == Action::File(r"C:\u\Ação\b\Relatório.TXT".into()) && !item.folder && item.folded == "relatorio.txt");
    }

    #[test]
    fn a_name_that_is_not_text_still_opens() {
        use std::os::windows::ffi::OsStringExt;
        let odd = std::ffi::OsString::from_wide(&[0x61, 0xd800, 0x62]);
        let mut f = Files::new(Path::new(r"C:\u"));
        let dir = f.push(None, &odd, true);
        f.push(dir, OsStr::new("c.txt"), false);
        assert_eq!(f.path(0), Path::new(r"C:\u").join(&odd));
        assert_eq!(f.path(1), Path::new(r"C:\u").join(&odd).join("c.txt"));
    }

    #[test]
    fn counts_only_the_same_path() {
        let f = files(r"C:\u", &[(r"C:\u\a\x.txt", false), (r"C:\u\b\x.txt", false)]);
        let usage = HashMap::from([(r"C:\u\b\x.txt".to_string(), 3)]);
        let used = Used::new(&usage);
        assert_eq!(f.iter().map(|x| used.times(&f, x)).collect::<Vec<_>>(), [0, 0, 0, 3]);
    }
}
