//! `/nvim`: a project in Neovide, the window of its own for Neovim. The projects are the folders with a `.git`.
use crate::lang::tr;
use crate::search::{Action, Found, Item, by_name};
use crate::render::Row;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// What comes after `/nvim`, if that is what was typed
pub fn wanted(typed: &str) -> Option<&str> {
    let (word, rest) = typed.trim_start().split_once(char::is_whitespace)?;
    word.eq_ignore_ascii_case("/nvim").then_some(rest.trim())
}

/// From the tools of the user, from its installer, or from the PATH
fn find(name: &str, places: &[PathBuf]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    places.iter().cloned().chain(std::env::split_paths(&path)).map(|d| d.join(name)).find(|p| p.is_file())
}

/// The one the installer of Metal brings, beside Metal, with a configuration apart from any other
fn own() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|exe| own_in(exe.parent()?))
}

fn own_in(metal: &Path) -> Option<PathBuf> {
    let dir = metal.join("neovim");
    (dir.join(r"neovide\neovide.exe").is_file() && dir.join(r"nvim\nvim-win64\bin\nvim.exe").is_file()).then_some(dir)
}

fn neovide() -> Option<PathBuf> {
    if let Some(own) = own() {
        return Some(own.join(r"neovide\neovide.exe"));
    }
    let programs = std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("Neovide"));
    find("neovide.exe", &[Some(crate::home().join(r"tools\neovide")), programs].into_iter().flatten().collect::<Vec<_>>())
}

/// Whether there is what opens them
pub fn there() -> bool {
    static THERE: OnceLock<bool> = OnceLock::new();
    *THERE.get_or_init(|| cfg!(debug_assertions) || neovide().is_some())
}

/// When git last did something there: what is being worked on goes first
fn touched(project: &Path) -> std::time::SystemTime {
    let git = project.join(".git");
    [git.join("logs").join("HEAD"), git.join("index"), git]
        .iter().filter_map(|p| p.metadata().ok()?.modified().ok()).max().unwrap_or(std::time::UNIX_EPOCH)
}

pub fn by_use(projects: &mut [Item]) {
    projects.sort_by_cached_key(|p| std::cmp::Reverse(if let Action::Nvim(Some(p)) = &p.action { touched(p) } else { std::time::UNIX_EPOCH }));
}

/// The projects, then the other folders with that name, then Neovim by itself
pub fn search(projects: &[Item], files: &[Item], usage: &HashMap<String, u32>, wanted: &str, home: &Path, max: usize) -> Vec<Found> {
    let row = |item: &Item, path: &Path, bold| Found {
        row: Row { title: item.name.clone(), sub: crate::search::place(path, home), icon: "dir:".into(), bold },
        action: Action::Nvim(Some(path.to_path_buf())),
    };
    let mut out = vec![];
    for (item, bold) in by_name(projects.iter(), usage, wanted, max - 1) {
        if let Action::Nvim(Some(path)) = &item.action {
            out.push(row(item, path, bold));
        }
    }
    if !wanted.is_empty() {
        for (item, bold) in by_name(files.iter().filter(|f| f.folder), usage, wanted, max - 1) {
            let Action::File(path) = &item.action else { continue };
            if out.len() < max - 1 && !out.iter().any(|f| f.action == Action::Nvim(Some(path.clone()))) {
                out.push(row(item, path, bold));
            }
        }
    }
    out.push(Found { row: Row { title: "Neovim".into(), sub: tr("Sem projeto", "No project").into(), icon: "nvim".into(), bold: vec![] }, action: Action::Nvim(None) });
    out
}

pub fn open(project: Option<&Path>) {
    let Some(program) = neovide() else { return };
    let tools = crate::home().join("tools");
    // Metal may be open since before they were installed, with the PATH of then
    let mut path = std::env::join_paths([tools.join(r"nvim\bin"), tools.join("bin")]).unwrap_or_default();
    path.push(";");
    path.push(std::env::var_os("PATH").unwrap_or_default());
    let mut c = crate::yt::quiet(program);
    c.env("PATH", path).current_dir(project.unwrap_or(&crate::home()));
    if let Some(own) = own() {
        // Metal moves and closes the window, so it needs no title bar
        c.env("NVIM_APPNAME", "metal-nvim").args(["--frame", "none", "--neovim-bin"]).arg(own.join(r"nvim\nvim-win64\bin\nvim.exe"));
    } else if let Some(nvim) = find("nvim.exe", &[tools.join(r"nvim\bin")]) {
        c.arg("--neovim-bin").arg(nvim);
    }
    if project.is_some() {
        // The configuration can see this, to begin by asking for a file
        c.env("METAL_PROJECT", "1");
    }
    let _ = c.spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::fold;

    #[test]
    fn knows_when_it_is_wanted() {
        assert_eq!((wanted("/nvim metal "), wanted("/NVIM "), wanted("/nvim"), wanted("/nvimx a")), (Some("metal"), Some(""), None, None));
    }

    #[test]
    fn prefers_the_one_that_came_with_it() {
        let dir = std::env::temp_dir().join(format!("metal-own-nvim-{}", std::process::id()));
        let write = |file: &str| {
            let file = dir.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "").unwrap();
        };
        write(r"neovim\neovide\neovide.exe");
        assert_eq!(own_in(&dir), None); // Half of it isn't enough
        write(r"neovim\nvim\nvim-win64\bin\nvim.exe");
        assert_eq!(own_in(&dir), Some(dir.join("neovim")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn projects_come_before_folders() {
        let item = |p: &str, project: bool| {
            let path = PathBuf::from(p);
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            Item { folded: fold(&name), name, action: if project { Action::Nvim(Some(path)) } else { Action::File(path) }, folder: true, exe: String::new() }
        };
        let projects = [item(r"C:\u\new", true), item(r"C:\u\dotfiles\metal", true), item(r"C:\u\old", true)];
        let mut files = vec![item(r"C:\u\Metalúrgica", false), item(r"C:\u\dotfiles\metal", false)];
        files.push(Item { folder: false, ..item(r"C:\u\metal.txt", false) });
        let rows = |q: &str, usage: &[(&str, u32)], max| -> Vec<_> {
            let usage = usage.iter().map(|(k, n)| (k.to_string(), *n)).collect();
            search(&projects, &files, &usage, q, Path::new(r"C:\u"), max).into_iter().map(|f| (f.row.title, f.row.sub)).collect()
        };
        let names = |r: Vec<(String, String)>| r.into_iter().map(|r| r.0).collect::<Vec<_>>();
        // As they come, which is by when they were last used
        assert_eq!(names(rows("", &[], 8)), ["new", "metal", "old", "Neovim"]);
        assert_eq!(names(rows("", &[], 3)), ["new", "metal", "Neovim"]);
        assert_eq!(names(rows("metal", &[], 8)), ["metal", "Metalúrgica", "Neovim"]);
        assert_eq!(rows("metal", &[], 8)[0].1, "dotfiles");
        assert_eq!(names(rows("zzz", &[], 8)), ["Neovim"]);
    }

    #[test]
    fn finds_the_projects_of_a_folder() {
        let dir = std::env::temp_dir().join(format!("metal-nvim-{}", std::process::id()));
        for d in [r"a\.git\logs", r"a\inside\.git", "b", r"c"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        // In a worktree it is a file
        std::fs::write(dir.join(r"c\.git"), "gitdir: x").unwrap();
        let (files, mut projects) = crate::search::load_files(&dir);
        by_use(&mut projects);
        let mut names: Vec<_> = projects.iter().map(|p| p.name.clone()).collect();
        names.sort();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(names, ["a", "c", "inside"]);
        assert!(files.iter().all(|f| f.name != ".git") && files.iter().any(|f| f.name == "b"));
    }
}
