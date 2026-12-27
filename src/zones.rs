//! What time it is somewhere else. The clocks of the world are the ones Windows keeps up to date,
//! with the daylight saving time of each year: here are only the names of the places.
use crate::lang::{self, Tr, tr};
use crate::convert::Region;
use crate::rates;
use std::collections::HashMap;
use std::sync::OnceLock;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::*;
use windows::Win32::System::SystemInformation::GetSystemTime;
use windows::Win32::System::Time::*;
use windows::core::PCWSTR;

/// How it is shown, its names without accents, and its zone in Windows
pub struct City(Tr, &'static [&'static str], &'static str);

#[derive(Clone, Copy)]
pub enum Place {
    Here,
    There(&'static City),
}

impl PartialEq for Place {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Place::Here, Place::Here) => true,
            (Place::There(a), Place::There(b)) => a.0 == b.0,
            _ => false,
        }
    }
}

impl Place {
    pub fn words(&self) -> String {
        match self {
            Place::Here => tr("aqui", "here").into(),
            Place::There(c) => tr!("em {}", "in {}", c.0.now()),
        }
    }
}

/// Countries with more than one time are not here, only their cities
#[rustfmt::skip]
const CITIES: &[City] = &[
    City(Tr::same("São Paulo"), &["sao paulo", "sp"], "E. South America Standard Time"),
    City(Tr::same("Brasília"), &["brasilia", "brt", "brasil", "brazil"], "E. South America Standard Time"),
    City(Tr::same("Rio de Janeiro"), &["rio de janeiro", "rio", "rj"], "E. South America Standard Time"),
    City(Tr::same("Belo Horizonte"), &["belo horizonte", "bh"], "E. South America Standard Time"),
    City(Tr::same("Curitiba"), &["curitiba"], "E. South America Standard Time"),
    City(Tr::same("Porto Alegre"), &["porto alegre"], "E. South America Standard Time"),
    City(Tr::same("Florianópolis"), &["florianopolis"], "E. South America Standard Time"),
    City(Tr::same("Salvador"), &["salvador"], "Bahia Standard Time"),
    City(Tr::same("Recife"), &["recife"], "SA Eastern Standard Time"),
    City(Tr::same("Fortaleza"), &["fortaleza"], "SA Eastern Standard Time"),
    City(Tr::same("Belém"), &["belem"], "SA Eastern Standard Time"),
    City(Tr::same("Manaus"), &["manaus"], "SA Western Standard Time"),
    City(Tr::same("Cuiabá"), &["cuiaba"], "Central Brazilian Standard Time"),
    City(Tr::same("Campo Grande"), &["campo grande"], "Central Brazilian Standard Time"),
    City(Tr::same("Rio Branco"), &["rio branco"], "SA Pacific Standard Time"),
    City(Tr::same("Fernando de Noronha"), &["fernando de noronha", "noronha"], "UTC-02"),
    City(Tr::same("Buenos Aires"), &["buenos aires", "argentina"], "Argentina Standard Time"),
    City(Tr("Montevidéu", "Montevideo"), &["montevideu", "montevideo", "uruguai", "uruguay"], "Montevideo Standard Time"),
    City(Tr::same("Santiago"), &["santiago", "chile"], "Pacific SA Standard Time"),
    City(Tr("Assunção", "Asunción"), &["assuncao", "asuncion", "paraguai", "paraguay"], "Paraguay Standard Time"),
    City(Tr::same("La Paz"), &["la paz", "bolivia"], "SA Western Standard Time"),
    City(Tr::same("Lima"), &["lima", "peru"], "SA Pacific Standard Time"),
    City(Tr::same("Bogotá"), &["bogota", "colombia"], "SA Pacific Standard Time"),
    City(Tr::same("Caracas"), &["caracas", "venezuela"], "Venezuela Standard Time"),
    City(Tr::same("Havana"), &["havana", "cuba"], "Cuba Standard Time"),
    City(Tr("Cidade do México", "Mexico City"), &["cidade do mexico", "mexico city"], "Central Standard Time (Mexico)"),
    City(Tr("Nova York", "New York"), &["nova york", "nova iorque", "new york", "ny", "nyc", "est", "edt", "et"], "Eastern Standard Time"),
    City(Tr::same("Washington"), &["washington"], "Eastern Standard Time"),
    City(Tr::same("Boston"), &["boston"], "Eastern Standard Time"),
    City(Tr::same("Miami"), &["miami"], "Eastern Standard Time"),
    City(Tr::same("Orlando"), &["orlando"], "Eastern Standard Time"),
    City(Tr::same("Atlanta"), &["atlanta"], "Eastern Standard Time"),
    City(Tr::same("Toronto"), &["toronto"], "Eastern Standard Time"),
    City(Tr::same("Montreal"), &["montreal"], "Eastern Standard Time"),
    City(Tr::same("Chicago"), &["chicago"], "Central Standard Time"),
    City(Tr::same("Houston"), &["houston"], "Central Standard Time"),
    City(Tr::same("Dallas"), &["dallas"], "Central Standard Time"),
    City(Tr::same("Austin"), &["austin"], "Central Standard Time"),
    City(Tr::same("Denver"), &["denver"], "Mountain Standard Time"),
    City(Tr::same("Phoenix"), &["phoenix"], "US Mountain Standard Time"),
    City(Tr::same("Los Angeles"), &["los angeles", "la", "california", "pst", "pdt"], "Pacific Standard Time"),
    City(Tr("São Francisco", "San Francisco"), &["sao francisco", "san francisco", "sf"], "Pacific Standard Time"),
    City(Tr::same("Seattle"), &["seattle"], "Pacific Standard Time"),
    City(Tr::same("Las Vegas"), &["las vegas"], "Pacific Standard Time"),
    City(Tr::same("Anchorage"), &["anchorage"], "Alaskan Standard Time"),
    City(Tr::same("Honolulu"), &["honolulu", "havai", "hawaii"], "Hawaiian Standard Time"),

    City(Tr::same("UTC"), &["utc", "gmt"], "UTC"),
    City(Tr("Londres", "London"), &["londres", "london", "inglaterra", "england", "reino unido", "uk"], "GMT Standard Time"),
    City(Tr::same("Dublin"), &["dublin", "irlanda", "ireland"], "GMT Standard Time"),
    City(Tr("Lisboa", "Lisbon"), &["lisboa", "lisbon"], "GMT Standard Time"),
    City(Tr::same("Porto"), &["porto"], "GMT Standard Time"),
    City(Tr::same("Reykjavik"), &["reykjavik", "islandia", "iceland"], "Greenwich Standard Time"),
    City(Tr("Madri", "Madrid"), &["madri", "madrid"], "Romance Standard Time"),
    City(Tr::same("Barcelona"), &["barcelona"], "Romance Standard Time"),
    City(Tr::same("Paris"), &["paris"], "Romance Standard Time"),
    City(Tr("Bruxelas", "Brussels"), &["bruxelas", "brussels", "belgica", "belgium"], "Romance Standard Time"),
    City(Tr("Copenhague", "Copenhagen"), &["copenhague", "copenhagen", "dinamarca", "denmark"], "Romance Standard Time"),
    City(Tr("Berlim", "Berlin"), &["berlim", "berlin", "alemanha", "germany", "cet"], "W. Europe Standard Time"),
    City(Tr("Munique", "Munich"), &["munique", "munich"], "W. Europe Standard Time"),
    City(Tr::same("Frankfurt"), &["frankfurt"], "W. Europe Standard Time"),
    City(Tr("Amsterdã", "Amsterdam"), &["amsterda", "amsterdam", "holanda", "netherlands"], "W. Europe Standard Time"),
    City(Tr("Roma", "Rome"), &["roma", "rome", "italia", "italy"], "W. Europe Standard Time"),
    City(Tr("Milão", "Milan"), &["milao", "milan"], "W. Europe Standard Time"),
    City(Tr("Zurique", "Zurich"), &["zurique", "zurich", "suica", "switzerland"], "W. Europe Standard Time"),
    City(Tr("Viena", "Vienna"), &["viena", "vienna", "austria"], "W. Europe Standard Time"),
    City(Tr("Estocolmo", "Stockholm"), &["estocolmo", "stockholm", "suecia", "sweden"], "W. Europe Standard Time"),
    City(Tr::same("Oslo"), &["oslo", "noruega", "norway"], "W. Europe Standard Time"),
    City(Tr("Praga", "Prague"), &["praga", "prague"], "Central Europe Standard Time"),
    City(Tr("Budapeste", "Budapest"), &["budapeste", "budapest", "hungria", "hungary"], "Central Europe Standard Time"),
    City(Tr("Varsóvia", "Warsaw"), &["varsovia", "warsaw", "polonia", "poland"], "Central European Standard Time"),
    City(Tr("Atenas", "Athens"), &["atenas", "athens", "grecia", "greece"], "GTB Standard Time"),
    City(Tr("Bucareste", "Bucharest"), &["bucareste", "bucharest", "romenia", "romania"], "GTB Standard Time"),
    City(Tr("Helsinque", "Helsinki"), &["helsinque", "helsinki", "finlandia", "finland"], "FLE Standard Time"),
    City(Tr("Kiev", "Kyiv"), &["kiev", "kyiv", "ucrania", "ukraine"], "FLE Standard Time"),
    City(Tr("Istambul", "Istanbul"), &["istambul", "istanbul", "turquia", "turkey"], "Turkey Standard Time"),
    City(Tr("Moscou", "Moscow"), &["moscou", "moscow"], "Russian Standard Time"),

    City(Tr::same("Cairo"), &["cairo", "egito", "egypt"], "Egypt Standard Time"),
    City(Tr::same("Casablanca"), &["casablanca", "marrocos", "morocco"], "Morocco Standard Time"),
    City(Tr::same("Lagos"), &["lagos", "nigeria"], "W. Central Africa Standard Time"),
    City(Tr::same("Luanda"), &["luanda", "angola"], "W. Central Africa Standard Time"),
    City(Tr::same("Maputo"), &["maputo", "mocambique", "mozambique"], "South Africa Standard Time"),
    City(Tr("Joanesburgo", "Johannesburg"), &["joanesburgo", "johannesburg", "africa do sul", "south africa"], "South Africa Standard Time"),
    City(Tr("Nairóbi", "Nairobi"), &["nairobi", "quenia", "kenya"], "E. Africa Standard Time"),
    City(Tr::same("Praia"), &["cabo verde", "cape verde"], "Cape Verde Standard Time"),
    City(Tr("Jerusalém", "Jerusalem"), &["jerusalem", "tel aviv", "israel"], "Israel Standard Time"),
    City(Tr("Riad", "Riyadh"), &["riad", "riyadh", "arabia saudita", "saudi arabia"], "Arab Standard Time"),
    City(Tr::same("Dubai"), &["dubai", "abu dhabi"], "Arabian Standard Time"),
    City(Tr("Teerã", "Tehran"), &["teera", "tehran"], "Iran Standard Time"),
    City(Tr::same("Karachi"), &["karachi", "paquistao", "pakistan"], "Pakistan Standard Time"),
    City(Tr("Nova Délhi", "New Delhi"), &["nova delhi", "delhi", "new delhi", "india"], "India Standard Time"),
    City(Tr::same("Mumbai"), &["mumbai", "bangalore"], "India Standard Time"),
    City(Tr("Katmandu", "Kathmandu"), &["katmandu", "kathmandu", "nepal"], "Nepal Standard Time"),
    City(Tr("Bangcoc", "Bangkok"), &["bangcoc", "bangkok", "tailandia", "thailand"], "SE Asia Standard Time"),
    City(Tr("Hanói", "Hanoi"), &["hanoi", "vietna", "vietnam"], "SE Asia Standard Time"),
    City(Tr("Jacarta", "Jakarta"), &["jacarta", "jakarta"], "SE Asia Standard Time"),
    City(Tr("Singapura", "Singapore"), &["singapura", "singapore"], "Singapore Standard Time"),
    City(Tr::same("Kuala Lumpur"), &["kuala lumpur"], "Singapore Standard Time"),
    City(Tr::same("Manila"), &["manila", "filipinas", "philippines"], "Singapore Standard Time"),
    City(Tr("Pequim", "Beijing"), &["pequim", "beijing", "china"], "China Standard Time"),
    City(Tr("Xangai", "Shanghai"), &["xangai", "shanghai"], "China Standard Time"),
    City(Tr::same("Hong Kong"), &["hong kong"], "China Standard Time"),
    City(Tr::same("Taipei"), &["taipei", "taiwan"], "Taipei Standard Time"),
    City(Tr("Seul", "Seoul"), &["seul", "seoul", "coreia do sul", "coreia", "south korea", "korea"], "Korea Standard Time"),
    City(Tr("Tóquio", "Tokyo"), &["toquio", "tokyo", "japao", "japan", "jst"], "Tokyo Standard Time"),
    City(Tr::same("Osaka"), &["osaka"], "Tokyo Standard Time"),
    City(Tr::same("Perth"), &["perth"], "W. Australia Standard Time"),
    City(Tr::same("Adelaide"), &["adelaide"], "Cen. Australia Standard Time"),
    City(Tr::same("Brisbane"), &["brisbane"], "E. Australia Standard Time"),
    City(Tr::same("Sydney"), &["sydney", "sidney"], "AUS Eastern Standard Time"),
    City(Tr::same("Melbourne"), &["melbourne"], "AUS Eastern Standard Time"),
    City(Tr::same("Auckland"), &["auckland", "nova zelandia", "new zealand"], "New Zealand Standard Time"),
];

pub fn place(name: &str) -> Option<Place> {
    // "9:30 em ny", "15h de brasília"
    let cut = ["em ", "de ", "do ", "da ", "no ", "na ", "in ", "at ", "from "].iter().find_map(|w| name.strip_prefix(w));
    let name = cut.unwrap_or(name).trim();
    if ["aqui", "here", "hora local", "local time"].contains(&name) {
        return Some(Place::Here);
    }
    CITIES.iter().find(|c| c.1.contains(&name)).map(Place::There)
}

/// "15h", "15h30", "15 horas", "9:30", "3pm" or "noon", and what comes after it. A number alone is not a time
pub fn clock(text: &str) -> Option<((u16, u16), &str)> {
    let text = text.strip_prefix("as ").or(text.strip_prefix("at ")).unwrap_or(text);
    for (word, h) in [("meio-dia", 12), ("meio dia", 12), ("noon", 12), ("midday", 12), ("meia-noite", 0), ("meia noite", 0), ("midnight", 0)] {
        if let Some(rest) = text.strip_prefix(word).filter(|r| r.is_empty() || r.starts_with(' ')) {
            return Some(((h, 0), rest.trim()));
        }
    }
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let n = digits(text);
    if !(1..=2).contains(&n) {
        return None;
    }
    let (mut h, mut m): (u16, u16) = (text[..n].parse().ok()?, 0);
    let mut rest = &text[n..];
    let mut said = false;
    if let Some(r) = rest.strip_prefix([':', 'h']).filter(|r| digits(r) == 2) {
        m = r[..2].parse().ok()?;
        (rest, said) = (&r[2..], true);
    } else if let Some(r) = ["horas", "hora", "hrs", "hs", "h"].iter().find_map(|w| rest.trim_start().strip_prefix(w)) {
        (rest, said) = (r, true);
    }
    for (word, late) in [("am", 0), ("pm", 12)] {
        if let Some(r) = rest.trim_start().strip_prefix(word).filter(|r| r.is_empty() || r.starts_with(' ')) {
            if !(1..=12).contains(&h) {
                return None;
            }
            h = h % 12 + late;
            (rest, said) = (r, true);
        }
    }
    (said && h < 24 && m < 60 && (rest.is_empty() || rest.starts_with(' '))).then(|| ((h, m), rest.trim()))
}

type Zone = DYNAMIC_TIME_ZONE_INFORMATION;

/// Of Windows, by name. Read once, the first time a place is asked for
fn zones() -> &'static HashMap<String, Zone> {
    static ZONES: OnceLock<HashMap<String, Zone>> = OnceLock::new();
    ZONES.get_or_init(|| {
        let mut out = HashMap::new();
        for i in 0..1000 {
            let mut zone = Zone::default();
            if unsafe { EnumDynamicTimeZoneInformation(i, &mut zone) } != 0 {
                break;
            }
            out.insert(text(&zone.TimeZoneKeyName), zone);
        }
        out
    })
}

fn text(units: &[u16]) -> String {
    String::from_utf16_lossy(&units[..units.iter().position(|&c| c == 0).unwrap_or(units.len())])
}

fn zone(place: Place) -> Option<Zone> {
    match place {
        Place::There(city) => zones().get(city.2).copied(),
        Place::Here => {
            let mut zone = Zone::default();
            // The only number that is not an answer
            (unsafe { GetDynamicTimeZoneInformation(&mut zone) } != u32::MAX).then_some(zone)
        }
    }
}

pub fn now() -> SYSTEMTIME {
    unsafe { GetSystemTime() }
}

pub struct Changed {
    pub from: String,
    pub to: String,
    /// When it is not the same day there
    pub day: String,
}

/// The time, or now, on today's date where it is said
pub fn change(time: Option<(u16, u16)>, from: Place, to: Place, utc: SYSTEMTIME) -> Option<Changed> {
    between(time, &zone(from)?, &zone(to)?, utc)
}

fn between(time: Option<(u16, u16)>, from: &Zone, to: &Zone, mut utc: SYSTEMTIME) -> Option<Changed> {
    let local = |zone: &Zone, utc: &SYSTEMTIME| {
        let mut out = SYSTEMTIME::default();
        unsafe { SystemTimeToTzSpecificLocalTimeEx(Some(zone), utc, &mut out) }.ok().map(|_| out)
    };
    if let Some((h, m)) = time {
        let mut said = local(from, &utc)?;
        (said.wHour, said.wMinute, said.wSecond, said.wMilliseconds) = (h, m, 0, 0);
        unsafe { TzSpecificLocalTimeToSystemTimeEx(Some(from), &said, &mut utc) }.ok()?;
    }
    // The first one again too: in the night the clocks go forward, some times do not exist
    let (a, b) = (local(from, &utc)?, local(to, &utc)?);
    let day = |t: &SYSTEMTIME| (t.wYear, t.wMonth, t.wDay);
    let show = |t: &SYSTEMTIME| format!("{:02}:{:02}", t.wHour, t.wMinute);
    let other = match day(&b).cmp(&day(&a)) {
        std::cmp::Ordering::Less => tr("no dia anterior", "the day before"),
        std::cmp::Ordering::Equal => "",
        std::cmp::Ordering::Greater => tr("no dia seguinte", "the day after"),
    };
    let day = if other.is_empty() { String::new() } else { format!("{other}, {}", lang::day(b.wDay, b.wMonth)) };
    Some(Changed { from: show(&a), to: show(&b), day })
}

/// The country and the format of numbers set in Windows
pub fn region() -> Region {
    let mut space = [0u16; 16];
    let locale = |what: u32| {
        let mut out = [0u16; 16];
        unsafe { GetLocaleInfoEx(PCWSTR::null(), what, Some(&mut out)) };
        text(&out)
    };
    let mut country = [0u16; 16];
    unsafe {
        if GetUserDefaultGeoName(&mut country) > 0 {
            GetGeoInfoEx(PCWSTR(country.as_ptr()), GEO_CURRENCYCODE, Some(&mut space));
        }
    }
    let coin = rates::coin(&text(&space).to_lowercase()).or_else(|| rates::coin(&locale(LOCALE_SINTLSYMBOL).trim().to_lowercase()));
    Region { coin, comma: locale(LOCALE_SDECIMAL) == "," }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(date: (u16, u16, u16), h: u16) -> SYSTEMTIME {
        SYSTEMTIME { wYear: date.0, wMonth: date.1, wDay: date.2, wHour: h, ..Default::default() }
    }

    fn ask(time: Option<(u16, u16)>, from: &str, to: &str, utc: SYSTEMTIME) -> (String, String) {
        let t = change(time, place(from).unwrap(), place(to).unwrap(), utc).unwrap();
        (t.to, t.day)
    }

    #[test]
    fn windows_knows_every_place() {
        for (i, c) in CITIES.iter().enumerate() {
            assert!(zones().contains_key(c.2), "{:?} {}", c.0, c.2);
            assert!(!CITIES[i + 1..].iter().any(|d| c.0 == d.0 || c.1.iter().any(|n| d.1.contains(n))), "{}", c.0.0);
            assert!(c.1.iter().all(|n| *n == crate::search::fold(n)), "{}", c.0.0);
        }
    }

    #[test]
    fn daylight_saving_is_the_one_of_the_date() {
        let same = |t: &str| (t.to_string(), String::new());
        // The clocks of New York change three weeks before the ones of Lisbon
        assert_eq!(ask(Some((9, 30)), "ny", "lisboa", at((2026, 1, 15), 12)), same("14:30"));
        assert_eq!(ask(Some((9, 30)), "ny", "lisboa", at((2026, 3, 15), 12)), same("13:30"));
        assert_eq!(ask(Some((9, 30)), "ny", "lisboa", at((2026, 7, 15), 12)), same("14:30"));
        // Brazil had it until 2019
        assert_eq!(ask(Some((15, 0)), "sp", "lisboa", at((2018, 1, 15), 12)), same("17:00"));
        assert_eq!(ask(Some((15, 0)), "sp", "lisboa", at((2026, 1, 15), 12)), same("18:00"));
        // GMT does not have it, London does
        assert_eq!(ask(Some((12, 0)), "gmt", "londres", at((2026, 7, 15), 12)), same("13:00"));
        assert_eq!(ask(Some((12, 0)), "utc", "nepal", at((2026, 7, 15), 12)), same("17:45"));
    }

    #[test]
    fn tells_when_it_is_another_day() {
        assert_eq!(ask(Some((15, 0)), "sp", "toquio", at((2026, 12, 31), 12)), ("03:00".into(), "no dia seguinte, 01/01".into()));
        assert_eq!(ask(Some((8, 0)), "toquio", "sp", at((2027, 1, 1), 1)), ("20:00".into(), "no dia anterior, 31/12".into()));
        // The day is the one of the place: at 23h UTC it is already tomorrow in Tokyo
        assert_eq!(ask(None, "utc", "toquio", at((2026, 5, 10), 23)), ("08:00".into(), "no dia seguinte, 11/05".into()));
        assert_eq!(ask(None, "sp", "ny", at((2026, 12, 27), 12)), ("07:00".into(), String::new()));
    }

    #[test]
    fn a_time_that_does_not_exist_becomes_the_next_one() {
        let t = change(Some((2, 30)), place("ny").unwrap(), place("utc").unwrap(), at((2026, 3, 8), 12)).unwrap();
        assert_eq!((t.from.as_str(), t.to.as_str()), ("03:30", "07:30"));
    }

    #[test]
    fn reads_clocks() {
        for (q, time, rest) in [
            ("15h", (15, 0), ""), ("15 h", (15, 0), ""), ("15h30 ny", (15, 30), "ny"), ("9:30 ny", (9, 30), "ny"), ("9:30am ny", (9, 30), "ny"), ("3 pm", (15, 0), ""), ("12 am", (0, 0), ""), ("0h", (0, 0), ""),
            ("noon london", (12, 0), "london"), ("meia-noite", (0, 0), ""), ("15 horas em ny", (15, 0), "em ny"),
        ] {
            assert_eq!(clock(q), Some((time, rest)), "{q}");
        }
        for q in ["", "15", "15 ny", "24h", "9:3", "9:60", "0am", "15hz", "15:300", "3pmx", "115h", "h", "noonday"] {
            assert_eq!(clock(q), None, "{q}");
        }
    }

    #[test]
    fn windows_tells_the_region() {
        assert!(region().coin.is_some());
    }
}
