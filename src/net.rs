//! Whether there is internet, through what, and what is connected by Bluetooth. It only asks Windows
//! what it already knows. Only the panel (`quick.rs`) makes it look for Wi-Fi, turn things on and off
//! and go to another network.
use crate::lang::{Said, Tr, tr};
use crate::radios;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::*;
use windows::core::{GUID, HSTRING, PCWSTR, PWSTR};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Level {
    /// Not asked yet
    #[default]
    Unknown,
    /// No cable and no Wi-Fi
    Off,
    /// There is a network, that goes nowhere
    Local,
    /// Like in a hotel: it wants something in the browser first
    Login,
    Internet,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum By {
    #[default]
    Cable,
    Wifi,
    /// A VPN, a phone
    Other,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bluetooth {
    pub on: bool,
    /// Whether each is in use now. The others are only known
    pub devices: Vec<(String, bool)>,
}

/// A Wi-Fi within reach
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub name: String,
    /// In percent
    pub signal: u32,
    /// Its password is already in Windows, under this name
    pub saved: Option<String>,
    pub current: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wifi {
    pub on: bool,
    pub found: Vec<Found>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub level: Level,
    pub by: By,
    /// Of the Wi-Fi, or how Windows calls the card
    pub name: String,
    /// Bits per second
    pub speed: u64,
    /// Of the Wi-Fi, in percent
    pub signal: Option<u32>,
    pub ip: String,
    pub router: String,
    /// `None`: this computer does not have it
    pub wifi: Option<Wifi>,
    pub bluetooth: Option<Bluetooth>,
    /// What could not be done
    pub why: Option<Said>,
}

// ---- The network ----

fn level() -> Level {
    let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
    if unsafe { GetNetworkConnectivityHint(&mut hint) }.is_err() {
        return Level::Unknown;
    }
    match hint.ConnectivityLevel.0 {
        1 => Level::Off,
        2 => Level::Local,
        3 => Level::Internet,
        4 => Level::Login,
        5 => Level::Local, // "Hidden": there is one, and Windows can't tell more
        _ => Level::Unknown,
    }
}

fn text(p: PWSTR) -> String {
    if p.is_null() { String::new() } else { unsafe { p.to_string() }.unwrap_or_default() }
}

/// Only the old kind, which is the one people type
fn ip(a: &SOCKET_ADDRESS) -> Option<String> {
    let p = a.lpSockaddr;
    unsafe {
        (!p.is_null() && (*p).sa_family == AF_INET).then(|| {
            let b = (*(p as *const SOCKADDR_IN)).sin_addr.S_un.S_un_b;
            format!("{}.{}.{}.{}", b.s_b1, b.s_b2, b.s_b3, b.s_b4)
        })
    }
}

/// Fills in the card that goes to the internet, or would
fn card(net: &mut Net) {
    let mut best = 0;
    // Only asks which way it would go
    let found = unsafe { GetBestInterface(u32::from_ne_bytes([1, 1, 1, 1]), &mut best) } == 0;
    let mut size = 32 * 1024u32;
    let mut room: Vec<u64> = vec![];
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let done = (0..3).any(|_| {
        room = vec![0; size as usize / 8 + 1];
        unsafe { GetAdaptersAddresses(AF_UNSPEC.0 as u32, flags, None, Some(room.as_mut_ptr() as _), &mut size) == 0 }
    });
    let mut next = if done { room.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH } else { std::ptr::null() };
    let mut chosen: Option<&IP_ADAPTER_ADDRESSES_LH> = None;
    while let Some(a) = unsafe { next.as_ref() } {
        next = a.Next;
        let index = unsafe { a.Anonymous1.Anonymous.IfIndex };
        if a.OperStatus != IfOperStatusUp || a.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
            continue;
        }
        if found && index == best {
            chosen = Some(a);
            break;
        }
        // The virtual ones have no way out
        if chosen.is_none() && !a.FirstGatewayAddress.is_null() {
            chosen = Some(a);
        }
    }
    let Some(a) = chosen else { return };
    net.by = match a.IfType {
        IF_TYPE_ETHERNET_CSMACD => By::Cable,
        IF_TYPE_IEEE80211 => By::Wifi,
        _ => By::Other,
    };
    (net.name, net.speed) = (text(a.FriendlyName), if a.ReceiveLinkSpeed == u64::MAX { 0 } else { a.ReceiveLinkSpeed });
    let mut own = a.FirstUnicastAddress;
    while let Some(u) = unsafe { own.as_ref() } {
        if let Some(ip) = ip(&u.Address) {
            net.ip = ip;
            break;
        }
        own = u.Next;
    }
    let mut way = a.FirstGatewayAddress;
    while let Some(g) = unsafe { way.as_ref() } {
        if let Some(ip) = ip(&g.Address) {
            net.router = ip;
            break;
        }
        way = g.Next;
    }
    if net.by == By::Wifi && let Some((name, signal)) = unsafe { a.AdapterName.to_string() }.ok().and_then(|g| Client::new()?.current(&guid(&g)?)) {
        (net.name, net.signal) = (name, Some(signal));
    }
}

// ---- What the features of `windows` in Cargo.toml do not have ----
// With them all of Rune would be compiled again, for some functions

#[link(name = "wlanapi.dll", kind = "raw-dylib", modifiers = "+verbatim")]
unsafe extern "system" {
    fn WlanOpenHandle(version: u32, reserved: *const u8, negotiated: *mut u32, handle: *mut HANDLE) -> u32;
    fn WlanCloseHandle(handle: HANDLE, reserved: *const u8) -> u32;
    fn WlanQueryInterface(handle: HANDLE, card: *const GUID, what: u32, reserved: *const u8, size: *mut u32, data: *mut *mut Wlan, kind: *mut u32) -> u32;
    fn WlanEnumInterfaces(handle: HANDLE, reserved: *const u8, list: *mut *mut Cards) -> u32;
    fn WlanGetAvailableNetworkList(handle: HANDLE, card: *const GUID, flags: u32, reserved: *const u8, list: *mut *mut Networks) -> u32;
    fn WlanScan(handle: HANDLE, card: *const GUID, name: *const u8, data: *const u8, reserved: *const u8) -> u32;
    fn WlanConnect(handle: HANDLE, card: *const GUID, how: *const Join, reserved: *const u8) -> u32;
    fn WlanFreeMemory(data: *const u8);
}

#[link(name = "bthprops.cpl", kind = "raw-dylib", modifiers = "+verbatim")]
unsafe extern "system" {
    fn BluetoothFindFirstDevice(params: *const Search, device: *mut Device) -> isize;
    fn BluetoothFindNextDevice(find: isize, device: *mut Device) -> i32;
    fn BluetoothFindDeviceClose(find: isize) -> i32;
}

/// The start of `WLAN_CONNECTION_ATTRIBUTES`
#[repr(C)]
struct Wlan {
    state: u32,
    mode: u32,
    profile: [u16; 256],
    name_length: u32,
    name: [u8; 32],
    kind: u32,
    station: [u8; 6],
    phy: u32,
    phy_index: u32,
    signal: u32,
}

/// `WLAN_INTERFACE_INFO_LIST`, with the start of the first
#[repr(C)]
struct Cards {
    count: u32,
    index: u32,
    first: GUID,
}

/// `WLAN_AVAILABLE_NETWORK`
#[repr(C)]
struct Network {
    profile: [u16; 256],
    name_length: u32,
    name: [u8; 32],
    kind: u32,
    stations: u32,
    connectable: i32,
    why_not: u32,
    phys: u32,
    phy: [u32; 8],
    more: i32,
    signal: u32,
    locked: i32,
    auth: u32,
    cipher: u32,
    flags: u32,
    reserved: u32,
}

/// `WLAN_AVAILABLE_NETWORK_LIST`
#[repr(C)]
struct Networks {
    count: u32,
    index: u32,
    first: Network,
}

/// `WLAN_CONNECTION_PARAMETERS`
#[repr(C)]
struct Join {
    mode: u32,
    profile: PCWSTR,
    name: *const u8,
    stations: *const u8,
    kind: u32,
    flags: u32,
}

/// `BLUETOOTH_DEVICE_SEARCH_PARAMS`
#[repr(C)]
struct Search {
    size: u32,
    authenticated: i32,
    remembered: i32,
    unknown: i32,
    connected: i32,
    /// Would look around, for many seconds
    inquiry: i32,
    timeout: u8,
    radio: HANDLE,
}

/// `BLUETOOTH_DEVICE_INFO`
#[repr(C)]
struct Device {
    size: u32,
    address: u64,
    class: u32,
    connected: i32,
    remembered: i32,
    authenticated: i32,
    seen: [u16; 8],
    used: [u16; 8],
    name: [u16; 248],
}

const _: () = assert!(size_of::<Device>() == 560 && size_of::<Search>() == 40 && std::mem::offset_of!(Wlan, signal) == 576);
const _: () = assert!(size_of::<Network>() == 628 && size_of::<Join>() == 40 && std::mem::offset_of!(Networks, first) == 8 && std::mem::offset_of!(Cards, first) == 8);

/// From "{...}"
fn guid(text: &str) -> Option<GUID> {
    Some(GUID::from_u128(u128::from_str_radix(&text.trim_matches(['{', '}']).replace('-', ""), 16).ok()?))
}

fn wide(text: &[u16]) -> String {
    String::from_utf16_lossy(&text[..text.iter().position(|c| *c == 0).unwrap_or(text.len())])
}

fn ssid(length: u32, name: &[u8; 32]) -> String {
    String::from_utf8_lossy(&name[..(length as usize).min(32)]).into_owned()
}

/// Talks to the Wi-Fi of Windows
struct Client(HANDLE);

impl Drop for Client {
    fn drop(&mut self) {
        unsafe { WlanCloseHandle(self.0, std::ptr::null()) };
    }
}

impl Client {
    /// `None` where that service does not run
    fn new() -> Option<Client> {
        let mut handle = HANDLE::default();
        (unsafe { WlanOpenHandle(2, std::ptr::null(), &mut 0, &mut handle) } == 0).then_some(Client(handle))
    }

    fn card(&self) -> Option<GUID> {
        unsafe {
            let mut list = std::ptr::null_mut();
            if WlanEnumInterfaces(self.0, std::ptr::null(), &mut list) != 0 || list.is_null() {
                return None;
            }
            // Without any, what comes after the count is not there
            let out = ((*list).count > 0).then(|| std::ptr::read(&raw const (*list).first));
            WlanFreeMemory(list as _);
            out
        }
    }

    /// Name and signal of the one in use
    fn current(&self, card: &GUID) -> Option<(String, u32)> {
        const CURRENT: u32 = 7;
        unsafe {
            let (mut size, mut data) = (0, std::ptr::null_mut());
            let asked = WlanQueryInterface(self.0, card, CURRENT, std::ptr::null(), &mut size, &mut data, std::ptr::null_mut());
            if asked != 0 || data.is_null() {
                return None;
            }
            let out = (size as usize >= size_of::<Wlan>()).then(|| (ssid((*data).name_length, &(*data).name), (*data).signal.min(100)));
            WlanFreeMemory(data as _);
            out
        }
    }

    fn found(&self, card: &GUID) -> Vec<Found> {
        unsafe {
            let mut list = std::ptr::null_mut();
            if WlanGetAvailableNetworkList(self.0, card, 0, std::ptr::null(), &mut list) != 0 || list.is_null() {
                return vec![];
            }
            let first = &raw const (*list).first;
            let one = |i: usize| {
                let n = &*first.add(i);
                let profile = wide(&n.profile);
                Found { name: ssid(n.name_length, &n.name), signal: n.signal.min(100), saved: (n.flags & 2 != 0 && !profile.is_empty()).then_some(profile), current: n.flags & 1 != 0 }
            };
            let out = (0..(*list).count as usize).map(one).collect();
            WlanFreeMemory(list as _);
            tidy(out)
        }
    }

    fn join(&self, card: &GUID, profile: &str) -> bool {
        let profile = HSTRING::from(profile);
        const ANY: u32 = 3;
        let how = Join { mode: 0, profile: PCWSTR(profile.as_ptr()), name: std::ptr::null(), stations: std::ptr::null(), kind: ANY, flags: 0 };
        unsafe { WlanConnect(self.0, card, &how, std::ptr::null()) == 0 }
    }
}

/// Each name once: Windows tells one for each kind, and another for the one that is saved
fn tidy(all: Vec<Found>) -> Vec<Found> {
    let mut out: Vec<Found> = vec![];
    for f in all.into_iter().filter(|f| !f.name.is_empty()) {
        match out.iter_mut().find(|o| o.name == f.name) {
            Some(o) => {
                o.signal = o.signal.max(f.signal);
                o.current |= f.current;
                o.saved = o.saved.take().or(f.saved);
            }
            None => out.push(f),
        }
    }
    out.sort_by(|a, b| (b.current, b.saved.is_some(), b.signal, &a.name).cmp(&(a.current, a.saved.is_some(), a.signal, &b.name)));
    out
}

fn wifi(radio: Option<bool>) -> Option<Wifi> {
    let client = Client::new();
    let card = client.as_ref().and_then(Client::card);
    if radio.is_none() && card.is_none() {
        return None;
    }
    let on = radio.unwrap_or(true);
    let found = match (&client, &card) {
        (Some(client), Some(card)) if on => client.found(card),
        _ => vec![],
    };
    Some(Wifi { on, found })
}

fn bluetooth(on: bool) -> Bluetooth {
    let mut out = Bluetooth { on, devices: vec![] };
    if !on {
        return out;
    }
    unsafe {
        // Without a radio: in all of them
        let what = Search { size: size_of::<Search>() as u32, authenticated: 1, remembered: 1, unknown: 0, connected: 1, inquiry: 0, timeout: 0, radio: HANDLE::default() };
        let mut d = Device { size: size_of::<Device>() as u32, ..std::mem::zeroed() };
        let find = BluetoothFindFirstDevice(&what, &mut d);
        if find != 0 {
            loop {
                let name = wide(&d.name);
                out.devices.push((if name.is_empty() { tr("Sem nome", "No name").into() } else { name }, d.connected != 0));
                if BluetoothFindNextDevice(find, &mut d) == 0 {
                    break;
                }
            }
            BluetoothFindDeviceClose(find);
        }
    }
    out.devices.sort_by(|a, b| (!a.1, &a.0).cmp(&(!b.1, &b.0)));
    out
}

// ---- Watching ----

static NOW: Mutex<Option<Net>> = Mutex::new(None);

pub fn now() -> Net {
    NOW.lock().unwrap().clone().unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// Someone is looking: what is around now
    Look,
    Wifi(bool),
    Bluetooth(bool),
    /// To a network that is saved, with the name it is saved with
    Join(String),
}

static ORDERS: Mutex<Option<Sender<Order>>> = Mutex::new(None);

pub fn tell(order: Order) {
    if let Some(to) = ORDERS.lock().unwrap().as_ref() {
        let _ = to.send(order);
    }
}

pub const DENIED: Tr = Tr("O Windows não deixou. Veja Ajustes, Privacidade, Rádios", "Windows didn't allow it. See Settings, Privacy, Radios");

/// Why it could not be done
fn obey(order: &Order) -> Option<Said> {
    let turned = |kind, on| match radios::turn(kind, on) {
        Ok(true) => None,
        Ok(false) => Some(DENIED.into()),
        Err(e) => Some(Said::Theirs(e.message())),
    };
    match order {
        Order::Look => {
            if let Some(client) = Client::new() && let Some(card) = client.card() {
                unsafe { WlanScan(client.0, &card, std::ptr::null(), std::ptr::null(), std::ptr::null()) };
            }
            None
        }
        Order::Wifi(on) => turned(radios::WIFI, *on),
        Order::Bluetooth(on) => turned(radios::BLUETOOTH, *on),
        Order::Join(name) => {
            let done = Client::new().is_some_and(|c| c.card().is_some_and(|card| c.join(&card, name)));
            (!done).then(|| Said::About(Tr("Não deu para entrar em {}", "Couldn't join {}"), name.clone()))
        }
    }
}

/// `turn`: seconds since the start, or since the last order
fn look(old: &Net, turn: u64) -> Net {
    let level = level();
    let mut new = if level != old.level || turn % 3 == 0 {
        let mut new = Net { level, wifi: old.wifi.clone(), bluetooth: old.bluetooth.clone(), why: old.why.clone(), ..Default::default() };
        if level != Level::Off {
            card(&mut new);
        }
        new
    } else {
        old.clone()
    };
    // One may still be plugged in. And what was ordered takes some seconds
    let often = old.wifi.is_some() || old.bluetooth.is_some();
    if turn % if often { 5 } else { 30 } == 0 || (often && turn < 6) {
        // Without an answer, what is known is still the best there is
        if let Ok(all) = radios::all() {
            let radio = |kind| all.iter().filter(|r| r.0 == kind).map(|r| r.1).reduce(|a, b| a || b);
            new.wifi = wifi(radio(radios::WIFI));
            new.bluetooth = radio(radios::BLUETOOTH).map(bluetooth);
        }
    }
    new
}

fn follow(orders: Receiver<Order>, dirty: Sender<()>) {
    crate::sys::init_com();
    let (mut old, mut turn) = (Net::default(), 0);
    loop {
        let new = look(&old, turn);
        if new != old {
            *NOW.lock().unwrap() = Some(new.clone());
            let _ = dirty.send(());
            old = new;
        }
        match orders.recv_timeout(Duration::from_secs(1)) {
            Ok(order) => {
                let why = obey(&order);
                if why != old.why {
                    old.why = why;
                    *NOW.lock().unwrap() = Some(old.clone());
                    let _ = dirty.send(());
                }
                turn = 0;
            }
            Err(RecvTimeoutError::Timeout) => turn += 1,
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// For as long as the program runs. In a thread of its own: a radio takes its time to answer
pub fn run(dirty: Sender<()>) {
    let (send, orders) = channel();
    *ORDERS.lock().unwrap() = Some(send);
    std::thread::spawn(move || follow(orders, dirty));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What this computer has, whatever it is
    #[test]
    fn asks_windows() {
        crate::sys::init_com();
        let start = std::time::Instant::now();
        let net = look(&Net::default(), 0);
        println!("{net:?} in {:?}", start.elapsed());
        assert_ne!(net.level, Level::Unknown);
        if net.level == Level::Internet {
            assert!(!net.name.is_empty() && !net.name.starts_with("vEthernet"), "{net:?}");
        }
        // What was found stays until it is asked again
        assert_eq!(look(&net, 1), net);
    }

    #[test]
    fn each_network_is_there_once() {
        let f = |name: &str, signal, saved: bool, current| Found { name: name.into(), signal, saved: saved.then(|| name.into()), current };
        let all = tidy(vec![f("Vizinho", 90, false, false), f("Casa", 40, false, false), f("", 99, false, false), f("Café", 30, true, false), f("Casa", 60, true, true)]);
        assert_eq!(all, [f("Casa", 60, true, true), f("Café", 30, true, false), f("Vizinho", 90, false, false)]);
        assert_eq!(guid("{252118DF-B33E-416A-875F-1CF38AE2D83E}"), Some(GUID::from_u128(0x252118df_b33e_416a_875f_1cf38ae2d83e)));
        assert_eq!((wide(&[72, 105, 0, 9]), ssid(4, b"Casa5G__________________________")), ("Hi".into(), "Casa".into()));
    }

    /// An order for what is not here says so, and breaks nothing
    #[test]
    fn a_network_that_does_not_exist() {
        crate::sys::init_com();
        assert!(obey(&Order::Join("metal: no such network".into())).is_some());
        assert_eq!(obey(&Order::Look), None);
    }
}
