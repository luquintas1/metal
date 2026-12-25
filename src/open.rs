//! Windows that are already open, for the spotlight, and the program each one belongs to. Their titles stay in memory only.
use crate::search::{fold, Action, Item};
use std::path::Path;
use windows::core::{BSTR, GUID, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow, PROPERTYKEY};
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

const APP_ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };

/// Other names for a program: (name of the .exe, name to search for)
const ALSO: [(&str, &str); 1] = [("claude", "Claude Code")];

pub struct Open {
    pub names: Vec<Item>, // The program's, the first one is the usual
    pub all: Item,        // Its name and the title of the window
    pub title: String,
    pub workspace: String,
    pub app: Option<String>,
    pub icon: String,
}

/// The identity a window or its package declares, and its program
pub fn owner(hwnd: HWND) -> (String, String) {
    unsafe {
        let mut id = SHGetPropertyStoreForWindow::<_, IPropertyStore>(hwnd)
            .and_then(|s| s.GetValue(&APP_ID))
            .and_then(|v| BSTR::try_from(&v))
            .map(|s| s.to_string())
            .unwrap_or_default();
        let (mut pid, mut exe) = (0, String::new());
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut text = [0u16; 1024];
            let mut n = text.len() as u32;
            if QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(text.as_mut_ptr()), &mut n).is_ok() {
                exe = String::from_utf16_lossy(&text[..n as usize]);
            }
            let mut n = text.len() as u32;
            if id.is_empty() && GetApplicationUserModelId(p, &mut n, PWSTR(text.as_mut_ptr())).0 == 0 {
                id = String::from_utf16_lossy(&text[..n.saturating_sub(1) as usize]);
            }
            let _ = CloseHandle(p);
        }
        (id, exe)
    }
}

/// The installed program a window belongs to
pub fn find<'a>(apps: &'a [Item], id: &str, exe: &str) -> Option<&'a Item> {
    let app_id = |i: &Item| if let Action::App(a) = &i.action { a.to_lowercase() } else { String::new() };
    let id = id.to_lowercase();
    if !id.is_empty() {
        // Browsers add the profile: "MSEdge.UserData.Profile1"
        let found = apps.iter().find(|i| app_id(i) == id).or_else(|| apps.iter().find(|i| id.starts_with(&(app_id(i) + "."))));
        if found.is_some() {
            return found;
        }
    }
    // Some link to a launcher of the same name, one folder above the program. When several
    // programs share the .exe there is no way to know which one it is
    let exe = exe.to_lowercase();
    let exe = Path::new(&exe);
    let mut same = apps.iter().filter(|i| {
        let link = i.exe.to_lowercase();
        let link = Path::new(&link);
        link.file_name().is_some() && link.file_name() == exe.file_name() && link.parent().is_some_and(|d| exe.starts_with(d))
    });
    same.next().filter(|_| same.next().is_none())
}

pub fn open(id: String, title: String, workspace: String, app: Option<&Item>, stem: &str, exe: &str) -> Open {
    let item = |name: String| Item { folded: fold(&name), name, action: Action::Window(id.clone()), folder: false, exe: String::new() };
    let name = app.map_or(stem, |a| a.name.as_str()).to_string();
    let app = app.and_then(|a| if let Action::App(id) = &a.action { Some(id.clone()) } else { None });
    let also = ALSO.iter().filter(|(e, _)| stem.eq_ignore_ascii_case(e)).map(|(_, n)| n.to_string());
    Open {
        all: item(format!("{name} {title}")),
        names: std::iter::once(name).chain(also).map(item).collect(),
        icon: app.as_ref().map_or_else(|| format!("file:{exe}"), |a| format!("app:{a}")),
        title,
        workspace,
        app,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_the_program_of_a_window() {
        let app = |id: &str, exe: &str| Item { name: id.into(), folded: fold(id), action: Action::App(id.into()), folder: false, exe: exe.into() };
        let apps = [app("MSEdge", r"C:\E\msedge.exe"), app("com.claude", r"C:\A\claude.exe"), app("one", r"C:\W\cmd.exe"), app("two", r"C:\W\cmd.exe"), app("Pad!App", "")];
        let name = |id: &str, exe: &str| find(&apps, id, exe).map(|i| i.name.clone()).unwrap_or_default();
        assert_eq!(name("MSEdge.UserData.Profile1", r"C:\E\msedge.exe"), "MSEdge");
        assert_eq!(name("", r"C:\A\app-19.1\claude.exe"), "com.claude");
        assert_eq!(name("pad!app", r"C:\WindowsApps\pad.exe"), "Pad!App");
        assert_eq!(name("", r"C:\W\cmd.exe"), "");
        assert_eq!(name("", r"C:\Other\claude.exe"), "");
    }
}
