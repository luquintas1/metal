//! What can be found: open windows, installed programs, files in the user's folder and calculations.
use crate::calc;
use crate::open::Open;
use crate::render::{Image, Row};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use windows::core::{Interface, Result, GUID, HSTRING, PWSTR};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::Win32::UI::Shell::*;

const LINK_TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25), pid: 2 };
const MAX_FILES: usize = 200_000;
const MAX_DEPTH: usize = 9;

#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    Window(String),
    App(String),
    File(PathBuf),
    Copy(String),
    Web(String),
}

pub struct Item {
    pub name: String,
    pub folded: String,
    pub action: Action,
    pub folder: bool,
    pub exe: String, // Only of programs that are links
}

pub struct Found {
    pub row: Row,
    pub action: Action,
}

#[derive(Default)]
pub struct Index {
    pub apps: Vec<Item>,
    pub files: Vec<Item>,
}

/// Lower case and without accents, one character for each one
pub fn fold(s: &str) -> String {
    s.chars()
        .map(|c| {
            let c = c.to_lowercase().next().unwrap_or(c);
            match c {
                'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'í' | 'ì' | 'î' | 'ï' => 'i',
                'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
                'ú' | 'ù' | 'û' | 'ü' => 'u',
                'ç' => 'c',
                'ñ' => 'n',
                c => c,
            }
        })
        .collect()
}

fn word_start(name: &str, at: usize) -> bool {
    name[..at].chars().next_back().map_or(true, |c| !c.is_alphanumeric())
}

/// How well one word matches a name, and where (bytes of the folded name)
fn score_word(name: &str, word: &str, loose: bool) -> Option<(i32, Vec<(usize, usize)>)> {
    let mut best: Option<(i32, usize)> = None;
    for (at, _) in name.match_indices(word) {
        let points = match at {
            0 if name.len() == word.len() => 1000,
            0 => 800,
            _ if word_start(name, at) => 600,
            _ => 350,
        };
        if best.map_or(true, |b| points > b.0) {
            best = Some((points, at));
        }
        if points >= 600 {
            break;
        }
    }
    if let Some((points, at)) = best {
        return Some((points, vec![(at, word.len())]));
    }
    if !loose || word.chars().count() < 2 {
        return None;
    }
    // First letters: "vsc" finds "Visual Studio Code"
    let mut letters = word.chars().peekable();
    let mut marks = vec![];
    for (at, c) in name.char_indices() {
        if letters.peek() == Some(&c) && word_start(name, at) {
            marks.push((at, c.len_utf8()));
            letters.next();
        }
    }
    letters.peek().is_none().then_some((500, marks))
}

fn score(item: &Item, words: &[String], app: bool) -> Option<(i32, Vec<(usize, usize)>)> {
    let (mut total, mut marks) = (0, vec![]);
    for w in words {
        let (points, m) = score_word(&item.folded, w, app)?;
        total += points;
        marks.extend(m);
    }
    Some((total / words.len() as i32 - (item.folded.len() as i32 / 3).min(60), marks))
}

/// From bytes of the folded name to UTF-16 units of the real one
fn bold(item: &Item, marks: Vec<(usize, usize)>) -> Vec<(u32, u32)> {
    let units = |bytes: usize| -> u32 {
        let n = item.folded[..bytes].chars().count();
        item.name.chars().take(n).map(|c| c.len_utf16() as u32).sum()
    };
    marks.into_iter().map(|(at, len)| (units(at), units(at + len) - units(at))).collect()
}

fn key(a: &Action) -> String {
    match a {
        Action::App(id) => id.clone(),
        Action::File(p) => p.to_string_lossy().into_owned(),
        _ => String::new(),
    }
}

type Hit = (i32, u8, usize, Vec<(usize, usize)>, usize);

pub fn search(index: &Index, open: &[Open], usage: &HashMap<String, u32>, query: &str, home: &Path, max: usize) -> Vec<Found> {
    let query = query.trim();
    if query.is_empty() {
        return vec![];
    }
    let mut out = vec![];
    if let Some(r) = calc::eval(query) {
        out.push(Found {
            row: Row { title: format!("= {r}"), sub: "Enter copia o resultado".into(), icon: "\u{E8EF}".into(), bold: vec![] },
            action: Action::Copy(r),
        });
    }
    let words: Vec<String> = fold(query).split_whitespace().map(String::from).collect();
    // Points, kind (window, program or file), place in its list, letters that match, name of the window
    let mut hits: Vec<Hit> = vec![];
    for (i, w) in open.iter().enumerate() {
        // An open program comes before opening it again; a title that matches does not come before a program
        let names = w.names.iter().enumerate().filter_map(|(n, item)| score(item, &words, true).map(|(p, marks)| (p + 750, marks, n)));
        let best = names.max_by(|a, b| a.0.cmp(&b.0).then(b.2.cmp(&a.2)));
        if let Some((points, marks, n)) = best.or_else(|| score(&w.all, &words, false).map(|(p, _)| (p + 100, vec![], 0))) {
            hits.push((points, 2, i, marks, n));
        }
    }
    let mut add = |items: &'_ [Item], app: bool| {
        for (i, item) in items.iter().enumerate() {
            if let Some((mut points, marks)) = score(item, &words, app) {
                points += if app { 300 } else if item.folder { 20 } else { 0 };
                if !usage.is_empty() {
                    points += (*usage.get(&key(&item.action)).unwrap_or(&0) as i32 * 40).min(400);
                }
                hits.push((points, app as u8, i, marks, 0));
            }
        }
    };
    add(&index.apps, true);
    if words.iter().any(|w| w.chars().count() > 1) {
        add(&index.files, false);
    }
    let order = |a: &Hit, b: &Hit| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2));
    if hits.len() > max {
        hits.select_nth_unstable_by(max, order);
        hits.truncate(max);
    }
    hits.sort_unstable_by(order);
    let room = max - 1 - out.len(); // The last one is always the web
    for (_, kind, i, marks, n) in hits.into_iter().take(room) {
        if kind == 2 {
            let (w, item) = (&open[i], &open[i].names[n]);
            let sub = format!("Já aberta no workspace {} · {}", w.workspace, w.title);
            out.push(Found { row: Row { title: item.name.clone(), sub, icon: w.icon.clone(), bold: bold(item, marks) }, action: item.action.clone() });
            continue;
        }
        let item = if kind == 1 { &index.apps[i] } else { &index.files[i] };
        let (sub, icon) = match &item.action {
            Action::File(p) => (place(p, home), icon_key(p, item.folder)),
            Action::App(id) if open.iter().any(|w| w.app.as_ref() == Some(id)) => ("Abrir de novo".into(), format!("app:{id}")),
            a => ("Aplicativo".into(), format!("app:{}", key(a))),
        };
        out.push(Found { row: Row { title: item.name.clone(), sub, icon, bold: bold(item, marks) }, action: item.action.clone() });
    }
    out.push(Found {
        row: Row { title: query.into(), sub: "Pesquisar no Google".into(), icon: "\u{E774}".into(), bold: vec![] },
        action: Action::Web(query.into()),
    });
    out
}

fn place(p: &Path, home: &Path) -> String {
    let dir = p.parent().unwrap_or(p);
    match dir.strip_prefix(home) {
        Ok(r) if r.as_os_str().is_empty() => "Pasta pessoal".into(),
        Ok(r) => r.to_string_lossy().replace('\\', " › "),
        _ => dir.to_string_lossy().into_owned(),
    }
}

/// Files of the same type share an icon, except the ones that bring their own
fn icon_key(p: &Path, folder: bool) -> String {
    if folder {
        return "dir:".into();
    }
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "exe" | "lnk" | "ico" | "url" | "msc" | "appref-ms" => format!("file:{}", p.to_string_lossy()),
        _ => format!("ext:{ext}"),
    }
}

pub fn load_apps() -> Result<Vec<Item>> {
    let text = |p: PWSTR| unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    };
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let list: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut apps = vec![];
        let mut seen = HashSet::new();
        loop {
            let mut one = [None];
            if list.Next(&mut one, None).is_err() {
                break;
            }
            let Some(item) = one[0].take() else { break };
            let (Ok(name), Ok(id)) = (item.GetDisplayName(SIGDN_NORMALDISPLAY), item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)) else { continue };
            let (name, id) = (text(name), text(id));
            // Links to sites and manuals come along with some programs
            if name.is_empty() || id.starts_with("http") || !seen.insert(id.clone()) {
                continue;
            }
            let exe = item.cast::<IShellItem2>().and_then(|i| i.GetString(&LINK_TARGET)).map(text).unwrap_or_default();
            apps.push(Item { folded: fold(&name), name, action: Action::App(id), folder: false, exe });
        }
        Ok(apps)
    }
}

/// Names of the files in the user's folder. Only lists folders: nothing is opened or fetched from the cloud
pub fn load_files(home: &Path) -> Vec<Item> {
    const SKIP: [&str; 9] = ["appdata", "node_modules", "target", "__pycache__", "venv", "site-packages", "onedrivetemp", "tools", "vendor"];
    let mut files = vec![];
    // Nearest first, so that the limit leaves out only what is deep
    let mut todo = VecDeque::from([(home.to_path_buf(), 0)]);
    while let Some((dir, depth)) = todo.pop_front() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(kind) = e.file_type() else { continue };
            let folded = fold(&name);
            if kind.is_symlink() || name.starts_with(['.', '~', '$']) || folded.starts_with("ntuser.") || folded == "desktop.ini" || folded == "thumbs.db" {
                continue;
            }
            if kind.is_dir() {
                if SKIP.contains(&folded.as_str()) {
                    continue;
                }
                if depth < MAX_DEPTH {
                    todo.push_back((e.path(), depth + 1));
                }
            }
            files.push(Item { name, folded, action: Action::File(e.path()), folder: kind.is_dir(), exe: String::new() });
            if files.len() == MAX_FILES {
                return files;
            }
        }
    }
    files
}

/// Asks Windows for an icon by its key (see `icon_key`)
pub fn load_icon(key: &str, size: i32) -> Option<Image> {
    let (kind, value) = key.split_once(':')?;
    unsafe {
        let factory: IShellItemImageFactory = match kind {
            "app" => SHCreateItemFromParsingName(&HSTRING::from(format!("shell:AppsFolder\\{value}")), None).ok()?,
            "file" => SHCreateItemFromParsingName(&HSTRING::from(value), None).ok()?,
            _ => {
                // An imaginary file of that type
                let (name, attributes) = if kind == "dir" { ("C:\\x".to_string(), 0x10) } else { (format!("C:\\x.{value}"), 0x80) };
                return type_icon(&name, attributes);
            }
        };
        let bmp = factory.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY).ok()?;
        let image = pixels(bmp);
        let _ = DeleteObject(bmp);
        image
    }
}

unsafe fn type_icon(name: &str, attributes: u32) -> Option<Image> {
    use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
    use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};
    let mut info = SHFILEINFOW::default();
    SHGetFileInfoW(&HSTRING::from(name), FILE_FLAGS_AND_ATTRIBUTES(attributes), Some(&mut info), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | SHGFI_USEFILEATTRIBUTES);
    let list: IImageList = SHGetImageList(SHIL_EXTRALARGE as i32).ok()?;
    let icon = list.GetIcon(info.iIcon, ILD_TRANSPARENT.0).ok()?;
    let mut parts = ICONINFO::default();
    let ok = GetIconInfo(icon, &mut parts).is_ok();
    let _ = DestroyIcon(icon);
    if !ok {
        return None;
    }
    let mut image = pixels(parts.hbmColor);
    let _ = DeleteObject(parts.hbmColor);
    let _ = DeleteObject(parts.hbmMask);
    // Unlike the ones from GetImage, these colors are not multiplied by alpha
    if let Some(i) = &mut image {
        for p in i.px.chunks_exact_mut(4) {
            for c in 0..3 {
                p[c] = (p[c] as u32 * p[3] as u32 / 255) as u8;
            }
        }
    }
    image
}

unsafe fn pixels(bmp: HBITMAP) -> Option<Image> {
    let mut b = BITMAP::default();
    if GetObjectW(bmp, std::mem::size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _)) == 0 || b.bmWidth <= 0 || b.bmHeight == 0 {
        return None;
    }
    let (w, h) = (b.bmWidth, b.bmHeight.abs());
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
        ..Default::default()
    };
    let mut px = vec![0u8; (w * h * 4) as usize];
    let dc = GetDC(None);
    let lines = GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS);
    ReleaseDC(None, dc);
    if lines != h {
        return None;
    }
    if px.chunks_exact(4).all(|p| p[3] == 0) {
        px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
    }
    Some(Image { w: w as u32, h: h as u32, px })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(n: &str) -> Item {
        Item { name: n.into(), folded: fold(n), action: Action::App(n.into()), folder: false, exe: String::new() }
    }
    fn file(p: &str) -> Item {
        let p = PathBuf::from(p);
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        Item { folded: fold(&name), name, action: Action::File(p), folder: false, exe: String::new() }
    }
    fn titles(q: &str, usage: &[(&str, u32)]) -> Vec<String> {
        let index = Index {
            apps: vec![app("Visual Studio Code"), app("Calculadora"), app("Configurações"), app("Microsoft Edge"), app("Excel")],
            files: vec![file(r"C:\u\Documents\Relatório Final.docx"), file(r"C:\u\calculo.xlsx"), file(r"C:\u\recalculo.txt"), file(r"C:\u\ação 🦀 rust.md")],
        };
        let usage = usage.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        search(&index, &[], &usage, q, Path::new(r"C:\u"), 6).into_iter().map(|f| f.row.title).collect()
    }
    #[test]
    fn finds() {
        assert_eq!(titles("calc", &[]), ["Calculadora", "calculo.xlsx", "recalculo.txt", "calc"]);
        assert_eq!(titles("vsc", &[])[0], "Visual Studio Code");
        assert_eq!(titles("configuracoes", &[])[0], "Configurações");
        assert_eq!(titles("CONFIGURAÇÕES", &[])[0], "Configurações");
        assert_eq!(titles("final relatorio", &[])[0], "Relatório Final.docx");
        assert_eq!(titles("  ", &[]), Vec::<String>::new());
        assert_eq!(titles("zzz", &[]), ["zzz"]);
        assert_eq!(titles("2+2", &[]), ["= 4", "2+2"]);
    }
    #[test]
    fn learns_what_is_used() {
        assert_eq!(titles("e", &[])[0], "Excel");
        assert_eq!(titles("e", &[("Microsoft Edge", 9)])[0], "Microsoft Edge");
    }
    #[test]
    fn marks_letters_in_utf16() {
        let i = file(r"C:\ação 🦀 rust.md");
        let (_, m) = score(&i, &["rust".into()], false).unwrap();
        assert_eq!(bold(&i, m), [(8, 4)]);
    }
    #[test]
    fn open_windows_come_first() {
        let index = Index { apps: vec![app("Claude"), app("Excel"), app("Microsoft Edge")], files: vec![] };
        let window = |id: &str, title: &str, i: usize, exe: &str| crate::open::open(id.into(), title.into(), "2".into(), Some(&index.apps[i]), exe, "");
        let open = [window("a", "Barra — Claude", 0, "claude"), window("b", "Dicas de Excel", 2, "msedge")];
        let usage = HashMap::from([("Claude".to_string(), 99)]);
        let rows = |q: &str| -> Vec<_> { search(&index, &open, &usage, q, Path::new("C:\\"), 6).into_iter().map(|f| (f.row.title, f.row.sub)).collect() };
        assert_eq!(rows("claude code")[0], ("Claude Code".into(), "Já aberta no workspace 2 · Barra — Claude".into()));
        assert_eq!(rows("claude")[..2], [("Claude".into(), "Já aberta no workspace 2 · Barra — Claude".into()), ("Claude".into(), "Abrir de novo".into())]);
        // Excel is not open: a page about it comes after
        assert_eq!(rows("excel")[0], ("Excel".into(), "Aplicativo".into()));
        assert_eq!(rows("excel")[1].0, "Microsoft Edge");
    }
    #[test]
    fn respects_the_limit() {
        let index = Index { apps: (0..50).map(|i| app(&format!("app {i}"))).collect(), files: vec![] };
        assert_eq!(search(&index, &[], &HashMap::new(), "app", Path::new("C:\\"), 6).len(), 6);
    }
}
