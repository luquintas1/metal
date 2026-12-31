//! What can be done with a notification besides reading it: its buttons, the field to answer in, and
//! what a click on it opens. The list that Windows gives (`toasts.rs`) has only the texts, but the
//! history of each program has the notification whole, as the program wrote it.
//!
//! The answer goes to the program the way Windows itself does it: each program that takes answers
//! says which COM class hears them, in its shortcut, its package or the registry. One that has none
//! can't be answered by anybody but Windows, and its field is not shown.
use crate::sys;
use windows::ApplicationModel::AppInfo;
use windows::Data::Xml::Dom::{XmlDocument, XmlElement};
use windows::UI::Notifications::ToastNotificationManager;
use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CoAllowSetForegroundWindow, CoCreateInstance};
use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::UI::Notifications::{INotificationActivationCallback, NOTIFICATION_USER_INPUT_DATA};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, Result, w};

/// Buttons that fit side by side
pub const BUTTONS: usize = 3;

/// Who does what a button asks
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum By {
    /// The program, that may come to the front for it
    #[default]
    App,
    /// The program, without showing itself
    Quietly,
    /// Whoever opens this address
    Link,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Button {
    pub name: String,
    /// Only the program knows what it means
    pub args: String,
    pub by: By,
}

/// Where the answer is typed, and the button that sends it
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub id: String,
    pub hint: String,
    pub send: Button,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ways {
    /// The click on it
    pub open: Option<Button>,
    pub field: Option<Field>,
    pub buttons: Vec<Button>,
    /// What is already chosen in its lists, that goes with any answer
    pub chosen: Vec<(String, String)>,
}

fn elements(doc: &XmlDocument, tag: &str) -> Result<Vec<XmlElement>> {
    let all = doc.GetElementsByTagName(&HSTRING::from(tag))?;
    (0..all.Length()?).map(|i| all.Item(i)?.cast()).collect()
}

/// Empty when it is not there
fn attr(e: &XmlElement, name: &str) -> String {
    e.GetAttribute(&HSTRING::from(name)).map(|v| v.to_string_lossy()).unwrap_or_default()
}

fn by(kind: &str) -> Option<By> {
    match kind {
        "" | "foreground" => Some(By::App),
        "background" => Some(By::Quietly),
        "protocol" => Some(By::Link),
        // To put it off, and to dismiss it: Windows does those by itself
        _ => None,
    }
}

/// `heard`: the program has who takes the answers
fn ways(doc: &XmlDocument, heard: bool) -> Result<Ways> {
    let can = |by: By| by == By::Link || heard;
    let root = doc.DocumentElement()?;
    let open = by(&attr(&root, "activationType")).filter(|b| can(*b)).map(|by| Button { name: String::new(), args: attr(&root, "launch"), by });
    let (mut field, mut chosen) = (None, vec![]);
    for e in elements(doc, "input")? {
        let id = attr(&e, "id");
        if attr(&e, "type") == "text" {
            field = field.or(Some((id, attr(&e, "placeHolderContent"))));
        } else if !attr(&e, "defaultInput").is_empty() {
            chosen.push((id, attr(&e, "defaultInput")));
        }
    }
    let (mut buttons, mut send) = (vec![], None);
    for e in elements(doc, "action")? {
        let Some(by) = by(&attr(&e, "activationType")).filter(|b| can(*b)) else { continue };
        let b = Button { name: attr(&e, "content"), args: attr(&e, "arguments"), by };
        if field.as_ref().is_some_and(|f| !f.0.is_empty() && attr(&e, "hint-inputId") == f.0) {
            send = Some(b);
        } else if attr(&e, "placement") != "contextMenu" && !b.name.is_empty() {
            buttons.push(b);
        }
    }
    // Some do not say which button is the one of the field: Windows shows them in order, and it is the first
    if field.is_some() && send.is_none() && let Some(i) = buttons.iter().position(|b| b.by != By::Link) {
        send = Some(buttons.remove(i));
    }
    let field = field.zip(send).map(|((id, hint), send)| Field { id, hint, send });
    buttons.truncate(BUTTONS);
    Ok(Ways { open, field, buttons, chosen })
}

/// The same notification has the same texts in both places
fn says(doc: &XmlDocument, texts: &[String]) -> bool {
    let tidy = |e: &XmlElement| e.InnerText().map(|t| super::toasts::tidy(&t.to_string_lossy())).unwrap_or_default();
    let all: Vec<String> = elements(doc, "text").unwrap_or_default().iter().map(tidy).collect();
    texts.iter().all(|t| all.contains(t))
}

/// Everything a program still has in the list of Windows, whole
pub struct Past {
    all: Vec<XmlDocument>,
    heard: bool,
}

impl Past {
    pub fn of(app: &str, about: Option<&AppInfo>) -> Past {
        let all = || -> Result<Vec<XmlDocument>> {
            let past = ToastNotificationManager::History()?.GetHistoryWithId(&HSTRING::from(app))?;
            Ok(past.into_iter().filter_map(|n| n.Content().ok()).collect())
        };
        Past { all: all().unwrap_or_default(), heard: class(app, about).is_some() }
    }

    /// The one with these texts, that is not given again. `None` if it is not there
    pub fn take(&mut self, texts: &[String]) -> Option<Ways> {
        let i = self.all.iter().position(|d| says(d, texts))?;
        ways(&self.all.remove(i), self.heard).ok()
    }
}

// ---- Who hears the answers ----

const CLASS: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 26 };

fn guid(text: &str) -> Option<GUID> {
    let hex: String = text.chars().filter(|c| !matches!(c, '{' | '}' | '-')).collect();
    (hex.len() == 32).then(|| u128::from_str_radix(&hex, 16).ok()).flatten().map(GUID::from_u128)
}

/// Its shortcut in the Start menu says it
fn in_shortcut(app: &str) -> Option<GUID> {
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(format!(r"shell:AppsFolder\{app}")), None).ok()?;
        item.GetCLSID(&CLASS).ok().filter(|g| *g != GUID::zeroed())
    }
}

fn in_registry(root: HKEY, app: &str) -> Option<GUID> {
    let mut text = [0u16; 64];
    let mut size = size_of_val(&text) as u32;
    let key = HSTRING::from(format!(r"Software\Classes\AppUserModelId\{app}"));
    unsafe { RegGetValueW(root, &key, w!("CustomActivator"), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr() as _), Some(&mut size)) }.ok().ok()?;
    guid(String::from_utf16_lossy(&text).trim_end_matches('\0'))
}

/// The manifest of its package
fn in_package(about: &AppInfo) -> Option<GUID> {
    let folder = about.Package().ok()?.InstalledLocation().ok()?.Path().ok()?;
    let text = std::fs::read_to_string(std::path::Path::new(&folder.to_os_string()).join("AppxManifest.xml")).ok()?;
    in_manifest(&text, &about.Id().ok()?.to_string_lossy())
}

/// A package may have more than one program
fn in_manifest(text: &str, program: &str) -> Option<GUID> {
    let doc = XmlDocument::new().ok()?;
    doc.LoadXml(&HSTRING::from(text.trim_start_matches('\u{feff}'))).ok()?;
    let own = elements(&doc, "Application").ok()?.into_iter().find(|a| attr(a, "Id") == program)?;
    // The names have a prefix, that each package chooses
    let all = own.GetElementsByTagName(&HSTRING::from("*")).ok()?;
    (0..all.Length().ok()?).filter_map(|i| all.Item(i).ok()?.cast::<XmlElement>().ok()).find_map(|e| guid(&attr(&e, "ToastActivatorCLSID")))
}

fn class(app: &str, about: Option<&AppInfo>) -> Option<GUID> {
    in_registry(HKEY_CURRENT_USER, app).or_else(|| in_registry(HKEY_LOCAL_MACHINE, app)).or_else(|| in_shortcut(app)).or_else(|| in_package(about?))
}

// ---- Doing it ----

/// What a notification may open: a site, or a program by its own address. Never a file
fn is_link(text: &str) -> bool {
    let Some((scheme, _)) = text.split_once(':') else { return false };
    scheme.len() > 1 && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) && !["file", "shell", "search-ms"].iter().any(|s| scheme.eq_ignore_ascii_case(s))
}

/// Tells the program. It waits for it, and some have to open first. Needs COM
pub fn press(app: &str, ways: &Ways, b: &Button, typed: Option<&str>) -> Result<()> {
    if b.by == By::Link {
        if !is_link(&b.args) {
            return Err(windows::Win32::Foundation::E_INVALIDARG.into());
        }
        sys::open(b.args.clone(), "");
        return Ok(());
    }
    let about = AppInfo::GetFromAppUserModelId(&HSTRING::from(app)).ok();
    let class = class(app, about.as_ref()).ok_or(windows::Win32::Foundation::E_NOINTERFACE)?;
    let typed = ways.field.as_ref().zip(typed).map(|(f, t)| (f.id.clone(), t.to_string()));
    let all: Vec<(HSTRING, HSTRING)> = ways.chosen.iter().cloned().chain(typed).map(|(k, v)| (HSTRING::from(k), HSTRING::from(v))).collect();
    let data: Vec<_> = all.iter().map(|(k, v)| NOTIFICATION_USER_INPUT_DATA { Key: PCWSTR(k.as_ptr()), Value: PCWSTR(v.as_ptr()) }).collect();
    unsafe {
        let hears: INotificationActivationCallback = CoCreateInstance(&class, None, CLSCTX_LOCAL_SERVER)?;
        if b.by == By::App {
            // The click was here, and only who had it may give the front away
            let _ = CoAllowSetForegroundWindow(&hears, None);
        }
        hears.Activate(&HSTRING::from(app), &HSTRING::from(&b.args), &data)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn read(xml: &str, heard: bool) -> Ways {
        let doc = XmlDocument::new().unwrap();
        doc.LoadXml(&HSTRING::from(xml)).unwrap();
        ways(&doc, heard).unwrap()
    }

    /// As the one of WhatsApp
    pub const CHAT: &str = r#"<toast launch="chat=1"><visual><binding template="ToastGeneric"><text>Maria</text><text>Oi</text></binding></visual><actions>
        <input id="box" type="text" placeHolderContent="Responda"/><action content="Send" arguments="reply=1" activationType="background" hint-inputId="box"/>
        <action content="Silenciar" arguments="mute=1" activationType="background" placement="contextMenu"/></actions></toast>"#;

    #[test]
    fn the_field_has_its_button() {
        let w = read(CHAT, true);
        let f = w.field.unwrap();
        assert_eq!((f.id.as_str(), f.hint.as_str(), f.send.args.as_str(), f.send.by), ("box", "Responda", "reply=1", By::Quietly));
        assert!(w.buttons.is_empty());
        assert_eq!(w.open, Some(Button { args: "chat=1".into(), ..Default::default() }));
        // Nobody would hear it
        assert_eq!(read(CHAT, false), Ways::default());
        // It does not say which one sends
        let w = read(r#"<toast><actions><input id="a" type="text"/><input id="when" type="selection" defaultInput="5"><selection id="5" content="5 min"/></input>
            <action content="Site" arguments="https://a.b" activationType="protocol"/><action content="Enviar" arguments="s"/><action content="Curtir" arguments="l"/>
            <action content="" arguments="dismiss" activationType="system"/></actions></toast>"#, true);
        assert_eq!(w.field.unwrap().send.name, "Enviar");
        assert_eq!(w.buttons.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["Site", "Curtir"]);
        assert_eq!(w.chosen, [("when".into(), "5".into())]);
    }

    #[test]
    fn a_notification_does_not_open_files() {
        assert!(["https://a.b", "ms-settings:privacy", "msteams:/l/chat"].iter().all(|l| is_link(l)));
        assert!(!["", r"C:\a.exe", "file:///C:/a.exe", "FILE:a", "shell:startup", r"\\server\a.exe", "a b:c"].iter().any(|l| is_link(l)));
    }

    #[test]
    fn the_manifest_tells_who_hears() {
        let one = |id: &str, class: &str| format!(r#"<Application Id="{id}"><Extensions><d:Extension Category="windows.toastNotificationActivation"><d:ToastNotificationActivation ToastActivatorCLSID="{class}"/></d:Extension></Extensions></Application>"#);
        let text = format!(r#"<Package xmlns="p" xmlns:d="d"><Applications>{}{}<Application Id="C"/></Applications></Package>"#, one("A", "bebd6a5e-1b14-4a57-a195-c772d28b6d15"), one("B", "{cf57ab46-9d90-5e9d-b5ec-b13a74e5b68f}"));
        assert_eq!(in_manifest(&text, "A"), Some(GUID::from_u128(0xbebd6a5e_1b14_4a57_a195_c772d28b6d15)));
        assert_eq!(in_manifest(&text, "B"), Some(GUID::from_u128(0xcf57ab46_9d90_5e9d_b5ec_b13a74e5b68f)));
        assert_eq!((in_manifest(&text, "C"), in_manifest(&text, "D")), (None, None));
    }

    /// With what is in the list of Windows now, and changes nothing: cargo test -- --ignored --nocapture.
    /// It never writes what they say
    #[test]
    #[ignore]
    fn who_can_be_answered() {
        use windows::UI::Notifications::Management::UserNotificationListener;
        use windows::UI::Notifications::NotificationKinds;
        sys::init_com();
        let all = UserNotificationListener::Current().unwrap().GetNotificationsAsync(NotificationKinds::Toast).unwrap().get().unwrap();
        for n in all {
            let about = n.AppInfo().unwrap();
            let app = about.AppUserModelId().unwrap().to_string_lossy();
            let places = (in_registry(HKEY_CURRENT_USER, &app).is_some(), in_shortcut(&app).is_some(), in_package(&about).is_some());
            let texts = super::super::toasts::texts(&n).unwrap();
            let ways = Past::of(&app, Some(&about)).take(&texts);
            println!("{app}: registry, shortcut, package {places:?}; found {}, field {}, buttons {}", ways.is_some(), ways.as_ref().is_some_and(|w| w.field.is_some()), ways.map_or(0, |w| w.buttons.len()));
        }
    }
}
