//! The quick panel, under the bar: whether there is internet and through what, the Bluetooth of
//! who has it, the volume, and what is turned on and off most.
use crate::lang::{Tr, tr};
use crate::hub::Snap;
use crate::look::*;
use crate::mixer::ALL;
use crate::net::{self, By, Found, Level, Net, Order};
use crate::panel::{self, Kind, Panel, button, switch};
use crate::settings::{self, Settings};
use crate::{bar, sys};
use rune::{El, Icon, Tx, col, el, icon, row};
use std::sync::atomic::Ordering;

/// In few words, for the bar. `None`: nothing to worry about
pub fn trouble(net: &Net) -> Option<&'static str> {
    match net.level {
        Level::Internet | Level::Unknown => None,
        Level::Off => Some(tr("DESCONECTADO", "DISCONNECTED")),
        Level::Local => Some(tr("SEM INTERNET", "NO INTERNET")),
        Level::Login => Some(tr("ENTRAR NA REDE", "SIGN IN TO NETWORK")),
    }
}

/// What is happening, and what to do about it
fn says(net: &Net) -> (&'static str, String) {
    let speed = match net.speed / 1_000_000 {
        0 => String::new(),
        m if m < 1000 => format!("  ·  {m} Mbps"),
        m if m % 1000 == 0 => format!("  ·  {} Gbps", m / 1000),
        m => format!("  ·  {:.1} Gbps", m as f32 / 1000.0),
    };
    let through = match (net.by, net.signal) {
        (By::Cable, _) => tr!("Cabo{speed}", "Cable{speed}"),
        (By::Wifi, Some(signal)) => tr!("{}  ·  sinal {signal}%", "{}  ·  signal {signal}%", net.name),
        (_, _) => format!("{}{speed}", net.name),
    };
    match net.level {
        Level::Unknown => (tr("Verificando a rede", "Checking the network"), String::new()),
        Level::Internet => (tr("Conectado à internet", "Connected to the internet"), through),
        Level::Local => (tr("Sem internet", "No internet"), through),
        Level::Login => (tr("Falta entrar na rede", "The network wants a sign-in"), tr!("{through}. Abra o navegador", "{through}. Open the browser")),
        Level::Off => (tr("Desconectado", "Disconnected"), tr("Nenhum cabo nem Wi-Fi", "No cable and no Wi-Fi").into()),
    }
}

/// "2 h 13 min"
fn lasts(minutes: u64) -> String {
    match (minutes / 1440, minutes / 60 % 24, minutes % 60) {
        (0, 0, m) => format!("{m} min"),
        (0, h, m) => format!("{h} h {m} min"),
        (d, h, _) => format!("{d} d {h} h"),
    }
}

fn sign(what: &'static Icon, on: bool) -> El {
    let out = el().size(36.0, 36.0).radius(radius().min(18.0)).center().child(icon(what, 18.0).color(if on { bg() } else { muted() }));
    if on { out.fill(accent()) } else { out.border(1.0, line()) }
}

pub fn card(key: &'static str) -> El {
    at_once(col().key(key)).w_full().padding(12.0).gap(10.0).radius(radius() * 0.6).border(1.0, line())
}

pub fn head(what: &'static Icon, on: bool, title: &'static str, about: String, color: rune::Color) -> El {
    let mut words = col().grow(1.0).min_w(0.0).gap(2.0).child(t(title, STRONG, color).truncate());
    if !about.is_empty() {
        words = words.child(t(about, SMALL, muted()).w_full().max_lines(2));
    }
    row().w_full().gap(12.0).center_y().child(sign(what, on)).child(words)
}

fn fact(name: &'static str, value: String) -> El {
    row().w_full().h(20.0).center_y().child(t(name, SMALL, faint()).grow(1.0)).child(t(value, SMALL, ink()))
}

fn web(page: &'static str) -> impl Fn(&mut Panel, &mut Tx) {
    move |_, tx| {
        sys::open(page, "");
        tx.close_window();
    }
}

fn network(s: &Panel, x: &Snap) -> El {
    let net = &x.net;
    let good = net.level == Level::Internet;
    let (title, about) = says(net);
    let mut out = card("net").child(head(if net.by == By::Wifi { &WIFI } else { &GLOBE }, good, title, about, if trouble(net).is_some() { accent() } else { ink() }));
    if !matches!(net.level, Level::Off | Level::Unknown) {
        let mut facts = col().w_full().child(fact(tr("Agora", "Now"), format!("↓ {}/s   ↑ {}/s", bar::rate(x.down), bar::rate(x.up))));
        if let Some(q) = x.quality.filter(|_| good) {
            let lost = if q.lost > 0 { tr!("  ·  {}% perdido", "  ·  {}% lost", q.lost) } else { String::new() };
            facts = facts.child(fact(tr("Qualidade", "Quality"), if q.lost == 100 { tr("sem resposta", "no answer").into() } else { format!("{}  ·  {} ms{lost}", q.word(), q.wait) }));
        }
        if !net.ip.is_empty() {
            facts = facts.child(fact(tr("Endereço deste PC", "Address of this PC"), net.ip.clone()));
        }
        // With the list of networks there is less room
        if !net.router.is_empty() && net.wifi.is_none() {
            facts = facts.child(fact(tr("Roteador", "Router"), net.router.clone()));
        }
        out = out.child(facts);
    }
    let page = if net.by == By::Wifi || net.level == Level::Off { "ms-settings:network" } else { "ms-settings:network-status" };
    let mut buttons = row().gap(8.0).child(button("net-page", tr("Ajustes ↗", "Settings ↗"), !good && net.level != Level::Unknown, web(page)));
    if !net.ip.is_empty() {
        let ip = net.ip.clone();
        buttons = buttons.child(button("net-copy", if s.copied { tr("Copiado", "Copied") } else { tr("Copiar endereço", "Copy address") }, false, move |s, _| {
            sys::copy(&ip);
            s.copied = true;
        }));
    }
    out.child(buttons)
}

/// The top of a radio: its name goes to the settings of Windows, and the switch turns it on and off
fn radio(what: &'static Icon, used: bool, name: &'static str, about: String, on: bool, page: &'static str, turn: fn(bool) -> Order) -> El {
    let words = el().key(format!("page-{name}")).role("button").label(tr!("Ajustes: {name}", "Settings: {name}")).grow(1.0).min_w(0.0).on_press(web(page)).child(head(what, used, name, about, ink()));
    let turn = el().key(format!("turn-{name}")).role("switch").label(name).h(36.0).pl(8.0).center().hit().on_press(move |_: &mut Panel| net::tell(turn(!on))).child(switch(on));
    row().w_full().center_y().child(words).child(turn)
}

/// Networks on the list. The others are in the settings of Windows
const NETWORKS: usize = 3;

fn found(n: usize, f: &Found) -> El {
    let saved = f.saved.clone().filter(|_| !f.current);
    let state = if f.current { tr("conectada", "connected") } else if saved.is_some() { tr("salva", "saved") } else { tr("nova ↗", "new ↗") };
    at_once(row().key(format!("wifi-{n}"))).role("button").label(f.name.clone()).w_full().h(26.0).px(8.0).gap(8.0).center_y().radius(radius() * 0.4).hover_fill(hover())
        .on_press(move |_: &mut Panel, tx: &mut Tx| match &saved {
            Some(name) => net::tell(Order::Join(name.clone())),
            // Its password is for Windows to ask
            None => {
                sys::open("ms-settings:network-wifi", "");
                tx.close_window();
            }
        })
        .child(t(f.name.clone(), SMALL, if f.current { ink() } else { muted() }).min_w(0.0).grow(1.0).truncate())
        .child(t(state, SMALL, if f.current { accent() } else { faint() })).child(t(format!("{}%", f.signal), SMALL, faint()))
}

/// Only for who has it
fn wifi(net: &Net) -> Option<El> {
    let w = net.wifi.as_ref()?;
    let about = match (w.on, w.found.iter().find(|f| f.current)) {
        (false, _) => tr("Desligado", "Off").into(),
        (_, Some(f)) => f.name.clone(),
        (_, None) if w.found.is_empty() => tr("Procurando redes", "Looking for networks").into(),
        _ => tr("Escolha uma rede", "Choose a network").into(),
    };
    let mut out = card("wifi").child(radio(&WIFI, w.on && net.by == By::Wifi, "Wi-Fi", about, w.on, "ms-settings:network-wifi", Order::Wifi));
    if !w.found.is_empty() {
        out = out.child(col().w_full().children(w.found.iter().take(NETWORKS).enumerate().map(|(n, f)| found(n, f)).collect::<Vec<_>>()));
    }
    Some(out)
}

/// Only for who has it too
fn bluetooth(net: &Net) -> Option<El> {
    let b = net.bluetooth.as_ref()?;
    let used: Vec<&str> = b.devices.iter().filter(|d| d.1).map(|d| d.0.as_str()).collect();
    let about = match (b.on, used.as_slice(), b.devices.len()) {
        (false, ..) => tr("Desligado", "Off").into(),
        (_, [], 0) => tr("Nenhum aparelho", "No devices").into(),
        (_, [], 1) => tr!("{} não está conectado", "{} is not connected", b.devices[0].0),
        (_, [], n) => tr!("Nenhum dos {n} aparelhos conectado", "None of the {n} devices is connected"),
        (_, all, _) => all.join(", "),
    };
    Some(card("bluetooth").child(radio(&BLUETOOTH, !used.is_empty(), "Bluetooth", about, b.on, "ms-settings:bluetooth", Order::Bluetooth)))
}

fn tile(name: Tr, on: bool, press: impl Fn(&mut Panel) + 'static) -> El {
    let out = row().key(format!("tile-{}", name.0)).role("switch").label(name.now()).w(0.0).grow(1.0).h(40.0).px(12.0).gap(8.0).center_y().radius(radius() * 0.6).press_scale(0.97)
        .on_press(move |s: &mut Panel| press(s))
        .child(t(name, SMALL, if on { bg() } else { muted() }).min_w(0.0).grow(1.0).truncate())
        .child(t(if on { tr("sim", "on") } else { tr("não", "off") }, SMALL, if on { bg() } else { faint() }));
    at_once(if on { out.fill(accent()) } else { out.border(1.0, line()).hover_fill(hover()) })
}

pub fn view(s: &Panel) -> El {
    let (x, now) = (s.hub.snap(), settings::now());
    let small = |key: &'static str, what: &'static Icon, name: &'static str, kind: Kind| {
        el().key(key).role("button").label(name).size(28.0, 28.0).radius(radius() * 0.4).center().hover_fill(raised())
            .on_press(move |s: &mut Panel, tx: &mut Tx| panel::toggle(s, tx, kind)).child(icon(what, 15.0).color(muted()))
    };
    let minutes = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } / 60_000;
    let top = row().w_full().h(28.0).pl(4.0).gap(4.0).center_y().child(t(tr!("Ligado há {}", "On for {}", lasts(minutes)), SMALL, faint()).grow(1.0))
        .child(small("quick-settings", &SLIDERS, tr("Configuração", "Settings"), Kind::Settings)).child(small("quick-power", &POWER, tr("Energia", "Power"), Kind::Power));
    let sound = s.mixer.lines().into_iter().find(|l| l.key == ALL).map(|l| panel::volume(s, usize::MAX, &l));
    let own = |name, on: bool, of: fn(&mut Settings) -> &mut bool| tile(name, on, move |_| settings::change(|s| { let v = of(s); *v = !*v }));
    let why = x.net.why.clone().map(|why| t(why.now(), SMALL, accent()).w_full().max_lines(2));
    let taskbar = s.hub.want_taskbar.load(Ordering::Relaxed);
    let tiles = col().w_full().gap(8.0)
        .child(row().w_full().gap(8.0).child(own(Tr("Janelas", "Windows"), now.tiles, |s| &mut s.tiles)).child(own(Tr("Notificações", "Notifications"), now.toasts, |s| &mut s.toasts)))
        .child(row().w_full().gap(8.0).child(own(Tr("Esconder dock", "Hide dock"), now.dock.hide, |s| &mut s.dock.hide)).child(tile(Tr("Barra Windows", "Windows bar"), taskbar, |s| bar::toggle_taskbar(&s.hub))));
    at_once(col().key("quick")).w_full().padding(12.0).gap(10.0).child(top).child(network(s, &x)).children(wifi(&x.net)).children(bluetooth(&x.net)).children(why).children(sound).child(tiles)
}

/// For the pictures and the tests: a laptop without luck
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut Panel, level: Level) {
    use crate::net::{Bluetooth, Wifi};
    let found = |name: &str, signal, saved: bool, current| Found { name: name.into(), signal, saved: saved.then(|| name.into()), current };
    let mut snap = (*s.hub.snap()).clone();
    snap.net = Net {
        level, by: By::Wifi, name: "Casa 5G".into(), speed: 866_000_000, signal: Some(72), ip: "192.168.0.23".into(), router: "192.168.0.1".into(),
        bluetooth: Some(Bluetooth { on: true, devices: vec![(tr("Fone JBL", "JBL headphones").into(), true), ("MX Master 3".into(), true), (tr("Teclado", "Keyboard").into(), false)] }),
        wifi: Some(Wifi { on: true, found: vec![found("Casa 5G", 72, true, true), found(tr("Celular do trabalho", "Work phone"), 88, true, false), found(tr("Vizinho", "Neighbor"), 41, false, false), found(tr("Padaria", "Bakery"), 20, false, false)] }),
        why: None,
    };
    snap.quality = Some(crate::quality::Quality { wait: 86, shake: 9, lost: 8 });
    s.kind = Kind::Quick;
    s.mixer.pretend();
    s.hub.publish(snap);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_is_wrong() {
        let net = |level, by| Net { level, by, name: "Casa".into(), speed: 2_500_000_000, signal: (by == By::Wifi).then_some(50), ..Default::default() };
        assert_eq!(says(&net(Level::Internet, By::Cable)), ("Conectado à internet", "Cabo  ·  2.5 Gbps".into()));
        assert_eq!(says(&net(Level::Internet, By::Wifi)).1, "Casa  ·  sinal 50%");
        assert_eq!(says(&Net { speed: 1_000_000_000, ..net(Level::Internet, By::Other) }).1, "Casa  ·  1 Gbps");
        assert_eq!(trouble(&net(Level::Internet, By::Cable)), None);
        // Before Windows answers there is nothing to say
        assert_eq!(trouble(&Net::default()), None);
        assert_eq!((trouble(&net(Level::Local, By::Wifi)), trouble(&net(Level::Off, By::Wifi))), (Some("SEM INTERNET"), Some("DESCONECTADO")));
        assert_eq!([5, 133, 3000].map(lasts), ["5 min", "2 h 13 min", "2 d 2 h"]);
    }
}
