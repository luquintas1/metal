//! What time it is somewhere else. The clocks of the world are the ones Windows keeps up to date,
//! with the daylight saving time of each year: here are only the names of the places.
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
pub struct City(&'static str, &'static [&'static str], &'static str);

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
            Place::Here => "aqui".into(),
            Place::There(c) => format!("em {}", c.0),
        }
    }
}

/// Countries with more than one time are not here, only their cities
#[rustfmt::skip]
const CITIES: &[City] = &[
    City("São Paulo", &["sao paulo", "sp"], "E. South America Standard Time"),
    City("Brasília", &["brasilia", "brt", "brasil", "brazil"], "E. South America Standard Time"),
    City("Rio de Janeiro", &["rio de janeiro", "rio", "rj"], "E. South America Standard Time"),
    City("Belo Horizonte", &["belo horizonte", "bh"], "E. South America Standard Time"),
    City("Curitiba", &["curitiba"], "E. South America Standard Time"),
    City("Porto Alegre", &["porto alegre"], "E. South America Standard Time"),
    City("Florianópolis", &["florianopolis"], "E. South America Standard Time"),
    City("Salvador", &["salvador"], "Bahia Standard Time"),
    City("Recife", &["recife"], "SA Eastern Standard Time"),
    City("Fortaleza", &["fortaleza"], "SA Eastern Standard Time"),
    City("Belém", &["belem"], "SA Eastern Standard Time"),
    City("Manaus", &["manaus"], "SA Western Standard Time"),
    City("Cuiabá", &["cuiaba"], "Central Brazilian Standard Time"),
    City("Campo Grande", &["campo grande"], "Central Brazilian Standard Time"),
    City("Rio Branco", &["rio branco"], "SA Pacific Standard Time"),
    City("Fernando de Noronha", &["fernando de noronha", "noronha"], "UTC-02"),
    City("Buenos Aires", &["buenos aires", "argentina"], "Argentina Standard Time"),
    City("Montevidéu", &["montevideu", "montevideo", "uruguai", "uruguay"], "Montevideo Standard Time"),
    City("Santiago", &["santiago", "chile"], "Pacific SA Standard Time"),
    City("Assunção", &["assuncao", "asuncion", "paraguai", "paraguay"], "Paraguay Standard Time"),
    City("La Paz", &["la paz", "bolivia"], "SA Western Standard Time"),
    City("Lima", &["lima", "peru"], "SA Pacific Standard Time"),
    City("Bogotá", &["bogota", "colombia"], "SA Pacific Standard Time"),
    City("Caracas", &["caracas", "venezuela"], "Venezuela Standard Time"),
    City("Havana", &["havana", "cuba"], "Cuba Standard Time"),
    City("Cidade do México", &["cidade do mexico", "mexico city"], "Central Standard Time (Mexico)"),
    City("Nova York", &["nova york", "nova iorque", "new york", "ny", "nyc", "est", "edt", "et"], "Eastern Standard Time"),
    City("Washington", &["washington"], "Eastern Standard Time"),
    City("Boston", &["boston"], "Eastern Standard Time"),
    City("Miami", &["miami"], "Eastern Standard Time"),
    City("Orlando", &["orlando"], "Eastern Standard Time"),
    City("Atlanta", &["atlanta"], "Eastern Standard Time"),
    City("Toronto", &["toronto"], "Eastern Standard Time"),
    City("Montreal", &["montreal"], "Eastern Standard Time"),
    City("Chicago", &["chicago"], "Central Standard Time"),
    City("Houston", &["houston"], "Central Standard Time"),
    City("Dallas", &["dallas"], "Central Standard Time"),
    City("Austin", &["austin"], "Central Standard Time"),
    City("Denver", &["denver"], "Mountain Standard Time"),
    City("Phoenix", &["phoenix"], "US Mountain Standard Time"),
    City("Los Angeles", &["los angeles", "la", "california", "pst", "pdt"], "Pacific Standard Time"),
    City("São Francisco", &["sao francisco", "san francisco", "sf"], "Pacific Standard Time"),
    City("Seattle", &["seattle"], "Pacific Standard Time"),
    City("Las Vegas", &["las vegas"], "Pacific Standard Time"),
    City("Anchorage", &["anchorage"], "Alaskan Standard Time"),
    City("Honolulu", &["honolulu", "havai", "hawaii"], "Hawaiian Standard Time"),

    City("UTC", &["utc", "gmt"], "UTC"),
    City("Londres", &["londres", "london", "inglaterra", "england", "reino unido", "uk"], "GMT Standard Time"),
    City("Dublin", &["dublin", "irlanda", "ireland"], "GMT Standard Time"),
    City("Lisboa", &["lisboa", "lisbon"], "GMT Standard Time"),
    City("Porto", &["porto"], "GMT Standard Time"),
    City("Reykjavik", &["reykjavik", "islandia", "iceland"], "Greenwich Standard Time"),
    City("Madri", &["madri", "madrid"], "Romance Standard Time"),
    City("Barcelona", &["barcelona"], "Romance Standard Time"),
    City("Paris", &["paris"], "Romance Standard Time"),
    City("Bruxelas", &["bruxelas", "brussels", "belgica", "belgium"], "Romance Standard Time"),
    City("Copenhague", &["copenhague", "copenhagen", "dinamarca", "denmark"], "Romance Standard Time"),
    City("Berlim", &["berlim", "berlin", "alemanha", "germany", "cet"], "W. Europe Standard Time"),
    City("Munique", &["munique", "munich"], "W. Europe Standard Time"),
    City("Frankfurt", &["frankfurt"], "W. Europe Standard Time"),
    City("Amsterdã", &["amsterda", "amsterdam", "holanda", "netherlands"], "W. Europe Standard Time"),
    City("Roma", &["roma", "rome", "italia", "italy"], "W. Europe Standard Time"),
    City("Milão", &["milao", "milan"], "W. Europe Standard Time"),
    City("Zurique", &["zurique", "zurich", "suica", "switzerland"], "W. Europe Standard Time"),
    City("Viena", &["viena", "vienna", "austria"], "W. Europe Standard Time"),
    City("Estocolmo", &["estocolmo", "stockholm", "suecia", "sweden"], "W. Europe Standard Time"),
    City("Oslo", &["oslo", "noruega", "norway"], "W. Europe Standard Time"),
    City("Praga", &["praga", "prague"], "Central Europe Standard Time"),
    City("Budapeste", &["budapeste", "budapest", "hungria", "hungary"], "Central Europe Standard Time"),
    City("Varsóvia", &["varsovia", "warsaw", "polonia", "poland"], "Central European Standard Time"),
    City("Atenas", &["atenas", "athens", "grecia", "greece"], "GTB Standard Time"),
    City("Bucareste", &["bucareste", "bucharest", "romenia", "romania"], "GTB Standard Time"),
    City("Helsinque", &["helsinque", "helsinki", "finlandia", "finland"], "FLE Standard Time"),
    City("Kiev", &["kiev", "kyiv", "ucrania", "ukraine"], "FLE Standard Time"),
    City("Istambul", &["istambul", "istanbul", "turquia", "turkey"], "Turkey Standard Time"),
    City("Moscou", &["moscou", "moscow"], "Russian Standard Time"),

    City("Cairo", &["cairo", "egito", "egypt"], "Egypt Standard Time"),
    City("Casablanca", &["casablanca", "marrocos", "morocco"], "Morocco Standard Time"),
    City("Lagos", &["lagos", "nigeria"], "W. Central Africa Standard Time"),
    City("Luanda", &["luanda", "angola"], "W. Central Africa Standard Time"),
    City("Maputo", &["maputo", "mocambique", "mozambique"], "South Africa Standard Time"),
    City("Joanesburgo", &["joanesburgo", "johannesburg", "africa do sul", "south africa"], "South Africa Standard Time"),
    City("Nairóbi", &["nairobi", "quenia", "kenya"], "E. Africa Standard Time"),
    City("Praia", &["cabo verde", "cape verde"], "Cape Verde Standard Time"),
    City("Jerusalém", &["jerusalem", "tel aviv", "israel"], "Israel Standard Time"),
    City("Riad", &["riad", "riyadh", "arabia saudita", "saudi arabia"], "Arab Standard Time"),
    City("Dubai", &["dubai", "abu dhabi"], "Arabian Standard Time"),
    City("Teerã", &["teera", "tehran"], "Iran Standard Time"),
    City("Karachi", &["karachi", "paquistao", "pakistan"], "Pakistan Standard Time"),
    City("Nova Délhi", &["nova delhi", "delhi", "new delhi", "india"], "India Standard Time"),
    City("Mumbai", &["mumbai", "bangalore"], "India Standard Time"),
    City("Katmandu", &["katmandu", "kathmandu", "nepal"], "Nepal Standard Time"),
    City("Bangcoc", &["bangcoc", "bangkok", "tailandia", "thailand"], "SE Asia Standard Time"),
    City("Hanói", &["hanoi", "vietna", "vietnam"], "SE Asia Standard Time"),
    City("Jacarta", &["jacarta", "jakarta"], "SE Asia Standard Time"),
    City("Singapura", &["singapura", "singapore"], "Singapore Standard Time"),
    City("Kuala Lumpur", &["kuala lumpur"], "Singapore Standard Time"),
    City("Manila", &["manila", "filipinas", "philippines"], "Singapore Standard Time"),
    City("Pequim", &["pequim", "beijing", "china"], "China Standard Time"),
    City("Xangai", &["xangai", "shanghai"], "China Standard Time"),
    City("Hong Kong", &["hong kong"], "China Standard Time"),
    City("Taipei", &["taipei", "taiwan"], "Taipei Standard Time"),
    City("Seul", &["seul", "seoul", "coreia do sul", "coreia", "south korea", "korea"], "Korea Standard Time"),
    City("Tóquio", &["toquio", "tokyo", "japao", "japan", "jst"], "Tokyo Standard Time"),
    City("Osaka", &["osaka"], "Tokyo Standard Time"),
    City("Perth", &["perth"], "W. Australia Standard Time"),
    City("Adelaide", &["adelaide"], "Cen. Australia Standard Time"),
    City("Brisbane", &["brisbane"], "E. Australia Standard Time"),
    City("Sydney", &["sydney", "sidney"], "AUS Eastern Standard Time"),
    City("Melbourne", &["melbourne"], "AUS Eastern Standard Time"),
    City("Auckland", &["auckland", "nova zelandia", "new zealand"], "New Zealand Standard Time"),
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
        std::cmp::Ordering::Less => "no dia anterior",
        std::cmp::Ordering::Equal => "",
        std::cmp::Ordering::Greater => "no dia seguinte",
    };
    let day = if other.is_empty() { String::new() } else { format!("{other}, {:02}/{:02}", b.wDay, b.wMonth) };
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
            assert!(zones().contains_key(c.2), "{} {}", c.0, c.2);
            assert!(!CITIES[i + 1..].iter().any(|d| c.0 == d.0 || c.1.iter().any(|n| d.1.contains(n))), "{}", c.0);
            assert!(c.1.iter().all(|n| *n == crate::search::fold(n)), "{}", c.0);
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
