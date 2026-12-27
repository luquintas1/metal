//! Conversions typed in the spotlight: units, currencies (`rates.rs`) and time zones (`zones.rs`).
//! Only a complete sentence is an answer, so that an ordinary search stays one.
use crate::lang::{Tr, tr};
use crate::calc;
use crate::rates::{self, Coin, Rates};
use crate::render::Row;
use crate::search::{Action, Found, fold};
use crate::zones::{self, Place};
use Kind::*;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Length,
    Mass,
    Volume,
    Area,
    Speed,
    Time,
    Data,
    Flow,
    Heat,
    Energy,
    Power,
    Pressure,
}

/// What it is, how it is shown, its names without accents, and how much of the first of its kind it is worth
struct Unit(Kind, Tr, &'static [&'static str], f64);

const FOOT: f64 = 0.3048;
const MILE: f64 = 1609.344;
const POUND: f64 = 0.45359237;
const GALLON: f64 = 3.785411784;
/// Of the Gregorian calendar, on average
const YEAR: f64 = 365.2425 * 86400.0;

/// The same name may be in two kinds ("oz"): what is asked for tells which
#[rustfmt::skip]
const UNITS: &[Unit] = &[
    Unit(Length, Tr::same("m"), &["m", "metro", "metros", "meter", "meters", "metre", "metres"], 1.0),
    Unit(Length, Tr::same("km"), &["km", "kms", "quilometro", "quilometros", "kilometer", "kilometers", "kilometre", "kilometres"], 1e3),
    Unit(Length, Tr::same("cm"), &["cm", "cms", "centimetro", "centimetros", "centimeter", "centimeters", "centimetre", "centimetres"], 1e-2),
    Unit(Length, Tr::same("mm"), &["mm", "milimetro", "milimetros", "millimeter", "millimeters", "millimetre", "millimetres"], 1e-3),
    Unit(Length, Tr::same("µm"), &["um", "µm", "μm", "micron", "microns", "micrometro", "micrometros", "micrometer", "micrometers"], 1e-6),
    Unit(Length, Tr::same("nm"), &["nm", "nanometro", "nanometros", "nanometer", "nanometers"], 1e-9),
    Unit(Length, Tr("pol", "in"), &["pol", "polegada", "polegadas", "in", "inch", "inches", "\"", "''"], 0.0254),
    Unit(Length, Tr("pés", "ft"), &["pe", "pes", "ft", "foot", "feet", "'"], FOOT),
    Unit(Length, Tr("jardas", "yd"), &["jarda", "jardas", "yd", "yds", "yard", "yards"], 0.9144),
    Unit(Length, Tr::same("mi"), &["mi", "milha", "milhas", "mile", "miles"], MILE),
    Unit(Length, Tr("milhas náuticas", "nautical miles"), &["nmi", "milha nautica", "milhas nauticas", "nautical mile", "nautical miles"], 1852.0),
    Unit(Length, Tr("anos-luz", "light years"), &["ano-luz", "anos-luz", "ano luz", "anos luz", "light year", "light years", "light-year", "light-years", "ly"], 9460730472580800.0),

    Unit(Mass, Tr::same("kg"), &["kg", "kgs", "quilo", "quilos", "kilo", "kilos", "quilograma", "quilogramas", "kilogram", "kilograms"], 1.0),
    Unit(Mass, Tr::same("g"), &["g", "grama", "gramas", "gram", "grams"], 1e-3),
    Unit(Mass, Tr::same("mg"), &["mg", "miligrama", "miligramas", "milligram", "milligrams"], 1e-6),
    Unit(Mass, Tr::same("µg"), &["ug", "µg", "μg", "mcg", "micrograma", "microgramas", "microgram", "micrograms"], 1e-9),
    Unit(Mass, Tr::same("t"), &["t", "ton", "tonelada", "toneladas", "tonne", "tonnes"], 1e3),
    Unit(Mass, Tr::same("lb"), &["lb", "lbs", "libra", "libras", "pound", "pounds"], POUND),
    Unit(Mass, Tr::same("oz"), &["oz", "onca", "oncas", "ounce", "ounces"], POUND / 16.0),
    Unit(Mass, Tr::same("st"), &["st", "stone", "stones"], POUND * 14.0),
    Unit(Mass, Tr::same("arrobas"), &["arroba", "arrobas"], 15.0),
    Unit(Mass, Tr("quilates", "carats"), &["quilate", "quilates", "carat", "carats"], 2e-4),

    Unit(Volume, Tr::same("L"), &["l", "lt", "litro", "litros", "liter", "liters", "litre", "litres"], 1.0),
    Unit(Volume, Tr::same("mL"), &["ml", "mililitro", "mililitros", "milliliter", "milliliters", "millilitre", "millilitres", "cm3", "cc"], 1e-3),
    Unit(Volume, Tr::same("m³"), &["m3", "metro cubico", "metros cubicos", "cubic meter", "cubic meters"], 1e3),
    Unit(Volume, Tr("gal (EUA)", "US gal"), &["gal", "galao", "galoes", "gallon", "gallons"], GALLON),
    Unit(Volume, Tr("quartos (EUA)", "US quarts"), &["qt", "quart", "quarts"], GALLON / 4.0),
    Unit(Volume, Tr("pints (EUA)", "US pints"), &["pint", "pints"], GALLON / 8.0),
    Unit(Volume, Tr("cups (EUA)", "US cups"), &["cup", "cups"], GALLON / 16.0),
    Unit(Volume, Tr("oz (EUA)", "US fl oz"), &["fl oz", "floz", "oz", "onca", "oncas", "ounce", "ounces", "onca liquida", "oncas liquidas", "fluid ounce", "fluid ounces"], GALLON / 128.0),
    Unit(Volume, Tr("tbsp (EUA)", "US tbsp"), &["tbsp", "tablespoon", "tablespoons"], GALLON / 256.0),
    Unit(Volume, Tr("tsp (EUA)", "US tsp"), &["tsp", "teaspoon", "teaspoons"], GALLON / 768.0),
    Unit(Volume, Tr("xícaras de 240 mL", "240 mL cups"), &["xicara", "xicaras"], 0.24),
    Unit(Volume, Tr("colheres de sopa", "15 mL tablespoons"), &["colher de sopa", "colheres de sopa"], 0.015),
    Unit(Volume, Tr("colheres de chá", "5 mL teaspoons"), &["colher de cha", "colheres de cha"], 0.005),
    Unit(Volume, Tr("barris", "barrels"), &["barril", "barris", "barrel", "barrels", "bbl"], GALLON * 42.0),
    Unit(Volume, Tr("pés³", "ft³"), &["ft3", "pe cubico", "pes cubicos", "cubic foot", "cubic feet"], FOOT * FOOT * FOOT * 1e3),

    Unit(Area, Tr::same("m²"), &["m2", "mt2", "metro quadrado", "metros quadrados", "sqm", "sq m", "square meter", "square meters"], 1.0),
    Unit(Area, Tr::same("cm²"), &["cm2", "centimetro quadrado", "centimetros quadrados", "square centimeter", "square centimeters"], 1e-4),
    Unit(Area, Tr::same("km²"), &["km2", "quilometro quadrado", "quilometros quadrados", "sq km", "square kilometer", "square kilometers"], 1e6),
    Unit(Area, Tr::same("ha"), &["ha", "hectare", "hectares"], 1e4),
    Unit(Area, Tr::same("acres"), &["acre", "acres"], 43560.0 * FOOT * FOOT),
    Unit(Area, Tr("pés²", "ft²"), &["ft2", "pe quadrado", "pes quadrados", "sqft", "sq ft", "square foot", "square feet"], FOOT * FOOT),
    Unit(Area, Tr("pol²", "in²"), &["in2", "pol2", "polegada quadrada", "polegadas quadradas", "sq in", "square inch", "square inches"], 0.0254 * 0.0254),
    Unit(Area, Tr::same("mi²"), &["mi2", "milha quadrada", "milhas quadradas", "sq mi", "square mile", "square miles"], MILE * MILE),

    Unit(Speed, Tr::same("m/s"), &["m/s", "metro por segundo", "metros por segundo", "meters per second"], 1.0),
    Unit(Speed, Tr::same("km/h"), &["km/h", "kmh", "kph", "km por hora", "quilometro por hora", "quilometros por hora", "kilometers per hour"], 1.0 / 3.6),
    Unit(Speed, Tr::same("mph"), &["mph", "mi/h", "milha por hora", "milhas por hora", "miles per hour"], MILE / 3600.0),
    Unit(Speed, Tr("nós", "knots"), &["no", "nos", "kt", "kts", "kn", "knot", "knots"], 1852.0 / 3600.0),
    Unit(Speed, Tr("pés/s", "ft/s"), &["ft/s", "fps", "pes por segundo", "feet per second"], FOOT),

    Unit(Time, Tr::same("s"), &["s", "seg", "segundo", "segundos", "sec", "secs", "second", "seconds"], 1.0),
    Unit(Time, Tr::same("ms"), &["ms", "milissegundo", "milissegundos", "millisecond", "milliseconds"], 1e-3),
    Unit(Time, Tr::same("min"), &["min", "mins", "minuto", "minutos", "minute", "minutes"], 60.0),
    Unit(Time, Tr::same("h"), &["h", "hr", "hrs", "hora", "horas", "hour", "hours"], 3600.0),
    Unit(Time, Tr("dias", "days"), &["d", "dia", "dias", "day", "days"], 86400.0),
    Unit(Time, Tr("semanas", "weeks"), &["semana", "semanas", "week", "weeks"], 604800.0),
    Unit(Time, Tr("meses", "months"), &["mes", "meses", "month", "months"], YEAR / 12.0),
    Unit(Time, Tr("anos", "years"), &["ano", "anos", "year", "years"], YEAR),

    Unit(Data, Tr::same("bytes"), &["b", "byte", "bytes"], 1.0),
    Unit(Data, Tr::same("kB"), &["kb", "kilobyte", "kilobytes", "quilobyte", "quilobytes"], 1e3),
    Unit(Data, Tr::same("MB"), &["mb", "megabyte", "megabytes", "mega", "megas"], 1e6),
    Unit(Data, Tr::same("GB"), &["gb", "gigabyte", "gigabytes", "giga", "gigas"], 1e9),
    Unit(Data, Tr::same("TB"), &["tb", "terabyte", "terabytes", "tera", "teras"], 1e12),
    Unit(Data, Tr::same("PB"), &["pb", "petabyte", "petabytes"], 1e15),
    Unit(Data, Tr::same("KiB"), &["kib", "kibibyte", "kibibytes"], 1024.0),
    Unit(Data, Tr::same("MiB"), &["mib", "mebibyte", "mebibytes"], 1048576.0),
    Unit(Data, Tr::same("GiB"), &["gib", "gibibyte", "gibibytes"], 1073741824.0),
    Unit(Data, Tr::same("TiB"), &["tib", "tebibyte", "tebibytes"], 1099511627776.0),
    Unit(Data, Tr::same("bits"), &["bit", "bits"], 0.125),
    Unit(Data, Tr::same("kbit"), &["kbit", "kbits", "kilobit", "kilobits", "quilobit", "quilobits"], 125.0),
    Unit(Data, Tr::same("Mbit"), &["mbit", "mbits", "megabit", "megabits"], 125e3),
    Unit(Data, Tr::same("Gbit"), &["gbit", "gbits", "gigabit", "gigabits"], 125e6),

    Unit(Flow, Tr::same("bit/s"), &["bps", "bit/s"], 1.0),
    Unit(Flow, Tr::same("kbit/s"), &["kbps", "kbit/s"], 1e3),
    Unit(Flow, Tr::same("Mbit/s"), &["mbps", "mbit/s", "mega", "megas"], 1e6),
    Unit(Flow, Tr::same("Gbit/s"), &["gbps", "gbit/s", "giga", "gigas"], 1e9),
    Unit(Flow, Tr::same("kB/s"), &["kb/s"], 8e3),
    Unit(Flow, Tr::same("MB/s"), &["mb/s"], 8e6),
    Unit(Flow, Tr::same("GB/s"), &["gb/s"], 8e9),
    Unit(Flow, Tr::same("MiB/s"), &["mib/s"], 8388608.0),

    // The zero of each one is in `ZEROS`
    Unit(Heat, Tr::same("K"), &["k", "kelvin", "kelvins"], 1.0),
    Unit(Heat, Tr::same("°C"), &["c", "celsius", "centigrados", "grau", "graus", "degree", "degrees", "graus c", "graus celsius", "grau celsius", "degrees celsius"], 1.0),
    Unit(Heat, Tr::same("°F"), &["f", "fahrenheit", "graus f", "graus fahrenheit", "grau fahrenheit", "degrees fahrenheit"], 5.0 / 9.0),

    Unit(Energy, Tr::same("J"), &["j", "joule", "joules"], 1.0),
    Unit(Energy, Tr::same("kJ"), &["kj", "quilojoule", "quilojoules", "kilojoule", "kilojoules"], 1e3),
    Unit(Energy, Tr::same("kcal"), &["kcal", "caloria", "calorias", "calorie", "calories", "quilocaloria", "quilocalorias"], 4184.0),
    Unit(Energy, Tr::same("Wh"), &["wh", "watt-hora", "watt-hour", "watt-hours"], 3600.0),
    Unit(Energy, Tr::same("kWh"), &["kwh", "quilowatt-hora", "quilowatts-hora", "kilowatt-hour", "kilowatt-hours"], 3.6e6),
    Unit(Energy, Tr::same("BTU"), &["btu", "btus"], 1055.05585262),

    Unit(Power, Tr::same("W"), &["w", "watt", "watts"], 1.0),
    Unit(Power, Tr::same("kW"), &["kw", "quilowatt", "quilowatts", "kilowatt", "kilowatts"], 1e3),
    Unit(Power, Tr("cv", "metric hp"), &["cv", "cavalo", "cavalos"], 735.49875),
    Unit(Power, Tr::same("hp"), &["hp", "horsepower"], 550.0 * FOOT * POUND * 9.80665),
    Unit(Power, Tr::same("BTU/h"), &["btu/h", "btus/h"], 1055.05585262 / 3600.0),

    Unit(Pressure, Tr::same("Pa"), &["pa", "pascal", "pascals"], 1.0),
    Unit(Pressure, Tr::same("kPa"), &["kpa", "quilopascal", "quilopascals"], 1e3),
    Unit(Pressure, Tr::same("hPa"), &["hpa", "mbar", "milibar", "milibares"], 100.0),
    Unit(Pressure, Tr::same("bar"), &["bar", "bars", "bares"], 1e5),
    Unit(Pressure, Tr::same("psi"), &["psi"], POUND * 9.80665 / (0.0254 * 0.0254)),
    Unit(Pressure, Tr::same("atm"), &["atm", "atmosfera", "atmosferas", "atmosphere", "atmospheres"], 101325.0),
    Unit(Pressure, Tr::same("mmHg"), &["mmhg"], 133.322387415),
];

/// Where each scale starts, in kelvins
const ZEROS: [(&str, f64); 2] = [("°C", 273.15), ("°F", 459.67 * 5.0 / 9.0)];

/// What people here do not measure with, and what it becomes when nothing else is asked. Only names that say nothing else
const OBVIOUS: [(&[&str], &str); 9] = [
    (&["lb", "lbs"], "kg"),
    (&["oz", "ounces"], "g"),
    (&["pol", "polegada", "polegadas", "inch", "inches"], "cm"),
    (&["ft", "feet"], "m"),
    (&["yd", "yards", "jardas"], "m"),
    (&["milhas", "miles"], "km"),
    (&["mph", "milhas por hora"], "km/h"),
    (&["fahrenheit", "graus fahrenheit", "graus f"], "c"),
    (&["gallons", "galoes"], "l"),
];

const TO: [&str; 9] = ["em", "para", "pra", "in", "to", "into", "->", "→", "="];

/// What Windows is set to
#[derive(Clone, Copy)]
pub struct Region {
    pub coin: Option<&'static Coin>,
    /// 1.500 is a thousand and a half, and not one and a half
    pub comma: bool,
}

enum Asked {
    Units(f64, &'static Unit, &'static Unit),
    Money(f64, &'static Coin, &'static Coin),
    /// The time, or now
    Hour(Option<(u16, u16)>, Place, Place),
}

/// "1.234,56", "1,234.56" or "1234". A lone point or comma before three digits depends on the region
fn number(s: &str, comma: bool) -> Option<f64> {
    if !s.starts_with(|c: char| c.is_ascii_digit()) || !s.ends_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let last = s.rfind(['.', ',']);
    let Some(last) = last else { return s.parse().ok() };
    let mark = s[last..].chars().next()?;
    let other = if mark == '.' { ',' } else { '.' };
    let lone = s.matches(['.', ',']).count() == 1;
    let looks_whole = s.len() - last == 4 && last <= 3 && !s.starts_with('0');
    let decimal = if lone { !looks_whole || (mark == ',') == comma } else { s.contains(other) };
    let (whole, rest) = if decimal { (&s[..last], &s[last + 1..]) } else { (s, "") };
    let groups: Vec<&str> = whole.split(if decimal { other } else { mark }).collect();
    let digits = |s: &str| s.bytes().all(|c| c.is_ascii_digit());
    let grouped = groups.len() == 1 || (1..=3).contains(&groups[0].len()) && groups[1..].iter().all(|g| g.len() == 3);
    if !grouped || !digits(rest) || !groups.iter().all(|g| digits(g)) {
        return None;
    }
    format!("{}.{rest}0", groups.concat()).parse().ok()
}

/// The amount and what it is of: "5 mil reais", "1/2 pol", "r$ 100"
fn amount(text: &str, comma: bool) -> Option<(f64, String)> {
    // "r$ 100" is "100 r$"
    let turned = text.find(|c: char| c.is_ascii_digit()).filter(|&at| at > 0).and_then(|at| {
        let before = text[..at].trim();
        rates::before(before).then(|| format!("{} {before}", &text[at..]))
    });
    let text = turned.as_deref().unwrap_or(text);
    let (sign, text) = match text.strip_prefix(['-', '−']) {
        Some(rest) => (-1.0, rest),
        None => (1.0, text),
    };
    let cut = |s: &str| s.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').unwrap_or(s.len());
    let (n, mut rest) = text.split_at(cut(text));
    let mut value = number(n, comma)?;
    if let Some(under) = rest.strip_prefix('/') {
        let (n, after) = under.split_at(cut(under));
        value /= number(n, comma).filter(|n| *n > 0.0)?;
        rest = after;
    }
    rest = rest.trim();
    if let Some((word, more)) = rest.split_once(' ') {
        let times = match word {
            "mil" | "thousand" | "k" => 1e3,
            "mi" | "milhao" | "milhoes" | "million" | "millions" => 1e6,
            "bi" | "bilhao" | "bilhoes" | "billion" | "billions" => 1e9,
            _ => 1.0,
        };
        if times > 1.0 {
            value *= times;
            rest = more.strip_prefix("de ").or(more.strip_prefix("of ")).unwrap_or(more);
        }
    }
    Some((sign * value, rest.to_string()))
}

fn units(name: &str) -> impl Iterator<Item = &'static Unit> {
    UNITS.iter().filter(move |u| u.2.contains(&name))
}

fn pair(from: &str, to: &str) -> Option<(&'static Unit, &'static Unit)> {
    units(from).find_map(|a| units(to).find(|b| a.0 == b.0 && a.1 != b.1).map(|b| (a, b)))
}

fn read_pair(from: &str, sep: &str, to: &str, region: Region) -> Option<Asked> {
    if let Some((v, name)) = amount(from, region.comma) {
        if let Some((a, b)) = pair(&name, to).filter(|(a, _)| v >= 0.0 || a.0 == Heat) {
            return Some(Asked::Units(v, a, b));
        }
        if let (Some(a), Some(b)) = (rates::coin(&name), rates::coin(to)) && a.code != b.code && v >= 0.0 {
            return Some(Asked::Money(v, a, b));
        }
    }
    // "dólar em reais" is of one of them
    if let (Some(a), Some(b)) = (rates::coin(from), rates::coin(to)) && a.code != b.code && a.known(from) {
        return Some(Asked::Money(1.0, a, b));
    }
    let to = zones::place(to)?;
    let asks_now = match from {
        "agora" | "now" | "hora" | "horas" | "que horas sao" | "que horas" | "que hora e" | "hora atual" | "what time is it" | "current time" => true,
        // A "time" in Portuguese plays football
        "time" => sep == "in",
        _ => false,
    };
    if asks_now {
        return (to != Place::Here).then_some(Asked::Hour(None, Place::Here, to));
    }
    let (time, rest) = zones::clock(from)?;
    // "1h30 em min" was looked for above, among the units
    let from = if rest.is_empty() { Place::Here } else { zones::place(rest)? };
    (from != to).then_some(Asked::Hour(Some(time), from, to))
}

/// What the text asks for, and whether it says so with all the words
fn read(text: &str, region: Region) -> Option<(Asked, bool)> {
    if text.len() > 100 {
        return None;
    }
    let text = fold(text).replace("->", " -> ").replace('→', " → ").replace('=', " = ").replace('²', "2").replace('³', "3");
    // The sign makes the letter say one thing only
    let degrees = |w: &str| w.strip_suffix("°f").or(w.strip_suffix("ºf")).map_or(w.to_string(), |n| format!("{n} fahrenheit"));
    let text = text.split_whitespace().map(degrees).collect::<Vec<_>>().join(" ").replace(['°', 'º'], " ");
    let mut words: Vec<&str> = text.split_whitespace().collect();
    for i in 1..words.len().saturating_sub(1) {
        if !TO.contains(&words[i]) {
            continue;
        }
        let (from, to) = (words[..i].join(" "), words[i + 1..].join(" "));
        // "2h30 em min"
        if let Some(((h, m), "")) = zones::clock(&from).filter(|_| from.contains('h')) && let Some((a, b)) = pair("h", &to) {
            return Some((Asked::Units(h as f64 + m as f64 / 60.0, a, b), true));
        }
        if let Some(asked) = read_pair(&from, words[i], &to, region) {
            return Some((asked, true));
        }
    }
    // Still being typed
    if words.len() > 2 && words.last().is_some_and(|w| TO.contains(w)) {
        words.pop();
    }
    let all = words.join(" ");
    if let Some((time, rest)) = zones::clock(&all) {
        let from = zones::place(rest).filter(|p| *p != Place::Here)?;
        return Some((Asked::Hour(Some(time), from, Place::Here), false));
    }
    let (v, name) = amount(&all, region.comma)?;
    if let Some((_, to)) = OBVIOUS.iter().find(|o| o.0.contains(&name.as_str())) {
        let (a, b) = pair(&name, to).filter(|(a, _)| v >= 0.0 || a.0 == Heat)?;
        return Some((Asked::Units(v, a, b), false));
    }
    let (a, b) = (rates::coin(&name).filter(|c| c.known(&name))?, region.coin?);
    (a.code != b.code && v >= 0.0).then_some((Asked::Money(v, a, b), false))
}

fn zero(u: &Unit) -> f64 {
    ZEROS.iter().find(|z| z.0 == u.1.0).map_or(0.0, |z| z.1)
}

fn change(v: f64, from: &Unit, to: &Unit) -> f64 {
    (v * from.3 + zero(from) - zero(to)) / to.3
}

/// Six digits that mean something, never fewer than two after the comma, and all of the ones before it
fn neat(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return calc::format(0.0);
    }
    let size = v.abs().log10().floor() as i32;
    if size < -4 || size >= 15 {
        return calc::format(format!("{v:.5e}").parse().unwrap_or(0.0));
    }
    let s = format!("{v:.*}", (5 - size).max(2) as usize);
    s.trim_end_matches('0').trim_end_matches('.').replace('.', ",")
}

/// A number as it was typed, but in one style
fn plain(v: f64) -> String {
    if v.abs() < 1e15 { v.to_string().replace('.', ",") } else { calc::format(v) }
}

/// Cents, except of what is worth less than one unit
fn cents(v: f64) -> String {
    if v >= 0.995 || v == 0.0 {
        return format!("{v:.2}").replace('.', ",");
    }
    calc::format(format!("{v:.3e}").parse().unwrap_or(0.0))
}

fn note(a: &Unit, b: &Unit) -> &'static str {
    let binary = |u: &Unit| u.1.0.contains("iB");
    let whole = |u: &Unit| matches!(u.1.0, "bytes" | "bits");
    match a.0 {
        Data | Flow if binary(a) && binary(b) || binary(a) && whole(b) || whole(a) && binary(b) => tr(" · de 1024 em 1024", " · in steps of 1024"),
        Data | Flow if binary(a) || binary(b) => tr(" · GB é de 1000 em 1000, GiB é de 1024", " · GB goes in steps of 1000, GiB in 1024"),
        Data if !(whole(a) && whole(b)) => tr(" · de 1000 em 1000 (de 1024: KiB, MiB, GiB)", " · in steps of 1000 (1024 is KiB, MiB, GiB)"),
        Time if [a, b].iter().any(|u| matches!(u.1.0, "meses" | "anos")) => tr(" · mês e ano médios", " · average month and year"),
        _ => "",
    }
}

fn row(title: String, sub: String, action: Action) -> Found {
    Found { row: Row { title, sub, icon: "\u{E8EF}".into(), bold: vec![] }, action }
}

fn done(result: String, unit: &str, about: String) -> Found {
    row(format!("= {result} {unit}"), tr!("{about} · Enter copia {result}", "{about} · Enter copies {result}"), Action::Copy(result))
}

fn money(v: f64, a: &Coin, b: &Coin, rates: &Arc<Rates>) -> Found {
    rates.want();
    let asked = tr!("{} {} em {}", "{} {} to {}", plain(v), a.code, b.code);
    let (table, failed) = rates.table();
    let Some(table) = table else {
        return if failed {
            row(tr("Sem cotação", "No exchange rate").into(), tr("O serviço não respondeu, e não há uma guardada · Enter tenta de novo", "The service didn't answer, and none is saved · Enter tries again").into(), Action::Wait)
        } else {
            row(tr("Buscando a cotação...", "Getting the exchange rate...").into(), asked, Action::Wait)
        };
    };
    match table.change(v, a.code, b.code) {
        Some((v, date)) => {
            let kept = if failed { tr("sem resposta, vale a guardada de", "no answer, using the saved rate of") } else { tr("cotação de", "rate of") };
            done(cents(v), b.code, format!("{asked} · {kept} {date}"))
        }
        None => row(tr("Sem cotação", "No exchange rate").into(), tr!("{asked} · o frankfurter.dev não tem uma dessas moedas", "{asked} · frankfurter.dev doesn't have one of these currencies"), Action::Wait),
    }
}

/// Puts the answer before what the search found, when there is one. A sentence that may be
/// something else stays after what has exactly that in its name
pub fn answer(typed: &str, found: &mut Vec<Found>, rates: &Arc<Rates>, most: usize) {
    // The calculator has already answered
    if found.first().is_some_and(|f| matches!(f.action, Action::Copy(_))) {
        return;
    }
    let Some((asked, sure)) = read(typed, zones::region()) else { return };
    let new = match asked {
        Asked::Units(v, a, b) => {
            let result = change(v, a, b);
            if !result.is_finite() {
                return;
            }
            done(neat(result), b.1.now(), tr!("{} {} em {}{}", "{} {} to {}{}", plain(v), a.1.now(), b.1.now(), note(a, b)))
        }
        Asked::Money(v, a, b) => money(v, a, b, rates),
        Asked::Hour(time, from, to) => {
            let Some(t) = zones::change(time, from, to, zones::now()) else { return };
            let about = format!("{}{} {}", if t.day.is_empty() { String::new() } else { format!("{} · ", t.day) }, t.from, from.words());
            done(t.to, &to.words(), about)
        }
    };
    let same = fold(typed);
    let after = !sure && found.first().is_some_and(|f| !matches!(f.action, Action::Web(_)) && fold(&f.row.title).contains(same.trim()));
    found.insert(after as usize, new);
    if found.len() > most {
        // The last one is always the web
        found.remove(found.len() - 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: Region = Region { coin: Some(rates::BRL), comma: true };
    const THERE: Region = Region { coin: Some(rates::USD), comma: false };

    fn say(q: &str, region: Region) -> Option<String> {
        Some(match read(q, region)?.0 {
            Asked::Units(v, a, b) => format!("{} {}", neat(change(v, a, b)), b.1.0),
            Asked::Money(v, a, b) => format!("{} {} {}", plain(v), a.code, b.code),
            Asked::Hour(time, a, b) => format!("{time:?} {} > {}", a.words(), b.words()),
        })
    }

    fn all(region: Region, table: &[(&str, &str)]) {
        for (q, r) in table {
            assert_eq!(say(q, region).as_deref(), Some(*r), "{q}");
        }
    }

    #[test]
    fn converts_units() {
        all(HERE, &[
            ("10 pol em cm", "25,4 cm"), ("5 mi em km", "8,04672 km"), ("180 lb em kg", "81,6466 kg"), ("2 l em ml", "2000 mL"),
            ("100 km/h em mph", "62,1371 mph"), ("10 in to cm", "25,4 cm"), ("10 in in cm", "25,4 cm"), ("10 inches in cm", "25,4 cm"), ("10\" em cm", "25,4 cm"),
            ("6 pés em metros", "1,8288 m"), ("6 PES EM METROS", "1,8288 m"), ("1 pé para cm", "30,48 cm"), ("1/2 pol em mm", "12,7 mm"), ("3/4 pol em mm", "19,05 mm"),
            ("1 milha = km", "1,60934 km"), ("1 mi -> km", "1,60934 km"), ("1mi->km", "1,60934 km"), ("1 mi → km", "1,60934 km"), ("10km pra milhas", "6,21371 mi"),
            ("180 libras para quilos", "81,6466 kg"), ("16 oz em g", "453,592 g"), ("16 onças em gramas", "453,592 g"), ("8 oz em ml", "236,588 mL"), ("1 tonelada em kg", "1000 kg"),
            ("1 galão em litros", "3,78541 L"), ("2 xícaras em ml", "480 mL"), ("3 colheres de sopa em ml", "45 mL"), ("1 m³ em litros", "1000 L"),
            ("1 ha em m2", "10000 m²"), ("1 hectare em m²", "10000 m²"), ("100 metros quadrados em pés quadrados", "1076,39 pés²"), ("1 acre in square feet", "43560 pés²"),
            ("20 nós em km/h", "37,04 km/h"), ("10 m/s em km/h", "36 km/h"),
            ("90 min em horas", "1,5 h"), ("1h30 em min", "90 min"), ("15h em min", "900 min"), ("2 dias em horas", "48 h"), ("1 ano em dias", "365,243 dias"), ("1 semana em s", "604800 s"),
            ("1 kwh em kj", "3600 kJ"), ("100 cv em hp", "98,632 hp"), ("32 psi em bar", "2,20632 bar"), ("1 atm em pa", "101325 Pa"), ("500 kcal em kj", "2092 kJ"),
            ("5 mil metros em km", "5 km"), ("0 km em mi", "0 mi"), ("1 mm em km", "0,000001 km"), ("12345678 pes em m", "3762962,65 m"),
        ]);
    }

    #[test]
    fn temperatures_have_a_zero_of_their_own() {
        all(HERE, &[
            ("72 f em c", "22,2222 °C"), ("72°F em °C", "22,2222 °C"), ("72 ºf para ºc", "22,2222 °C"), ("32 f em c", "0 °C"), ("100 c em f", "212 °F"), ("-40 c em f", "-40 °F"),
            ("0 c em k", "273,15 K"), ("0 k em c", "-273,15 °C"), ("30 graus celsius em fahrenheit", "86 °F"), ("30 graus em f", "86 °F"), ("300 k in f", "80,33 °F"),
        ]);
    }

    #[test]
    fn data_is_decimal_unless_it_says_binary() {
        all(HERE, &[
            ("1,5 gb em mb", "1500 MB"), ("1 gib em mib", "1024 MiB"), ("1 tb em gib", "931,323 GiB"), ("1 mb em bytes", "1000000 bytes"), ("1 kib em b", "1024 bytes"),
            ("500 mega em mb/s", "62,5 MB/s"), ("500 mbps em mb/s", "62,5 MB/s"), ("1 byte em bits", "8 bits"),
        ]);
        let says = |q: &str| match read(q, HERE).unwrap().0 {
            Asked::Units(_, a, b) => note(a, b),
            _ => "",
        };
        assert!(says("1,5 gb em mb").contains("1000 em 1000"));
        assert!(says("1 gib em mib").contains("1024 em 1024") && !says("1 gib em mib").contains("1000"));
        assert!(says("1 tb em gib").contains("1000") && says("1 tb em gib").contains("1024"));
        assert_eq!((says("10 pol em cm"), says("1 byte em bits")), ("", ""));
    }

    #[test]
    fn converts_money() {
        all(HERE, &[
            ("50 usd em brl", "50 USD BRL"), ("R$ 100 em dólar", "100 BRL USD"), ("R$100 em dólares", "100 BRL USD"), ("€20 em reais", "20 EUR BRL"), ("20€ em reais", "20 EUR BRL"),
            ("us$ 5,50 em reais", "5,5 USD BRL"), ("$50 to eur", "50 USD EUR"), ("usd 50 to eur", "50 USD EUR"), ("£10 in dollars", "10 GBP USD"), ("50 libras em reais", "50 GBP BRL"),
            ("50 pounds to euros", "50 GBP EUR"), ("1000 ienes para reais", "1000 JPY BRL"), ("10 pesos argentinos em real", "10 ARS BRL"), ("10 dólares canadenses em reais", "10 CAD BRL"),
            ("5 mil reais em dólar", "5000 BRL USD"), ("R$ 5 mil em dólar", "5000 BRL USD"), ("2 milhões de dólares em reais", "2000000 USD BRL"), ("5k usd em brl", "5000 USD BRL"),
            ("dólar em reais", "1 USD BRL"), ("usd em brl", "1 USD BRL"), ("euro para dólar", "1 EUR USD"), ("1.234,56 usd em brl", "1234,56 USD BRL"), ("1,234.56 usd em brl", "1234,56 USD BRL"),
        ]);
    }

    #[test]
    fn reads_the_time_and_the_places() {
        all(HERE, &[
            ("15h em tóquio", "Some((15, 0)) aqui > em Tóquio"), ("15h30 em toquio", "Some((15, 30)) aqui > em Tóquio"), ("9:30 ny em lisboa", "Some((9, 30)) em Nova York > em Lisboa"),
            ("9:30 em nova york para lisboa", "Some((9, 30)) em Nova York > em Lisboa"), ("agora em londres", "None aqui > em Londres"),
            ("now in london", "None aqui > em Londres"), ("time in tokyo", "None aqui > em Tóquio"), ("que horas são em paris", "None aqui > em Paris"), ("3pm in tokyo", "Some((15, 0)) aqui > em Tóquio"),
            ("3:15 pm new york to london", "Some((15, 15)) em Nova York > em Londres"), ("12am ny em lisboa", "Some((0, 0)) em Nova York > em Lisboa"), ("12pm ny em lisboa", "Some((12, 0)) em Nova York > em Lisboa"),
            ("meio-dia em londres", "Some((12, 0)) aqui > em Londres"), ("15 horas em lisboa", "Some((15, 0)) aqui > em Lisboa"), ("às 15h em lisboa", "Some((15, 0)) aqui > em Lisboa"),
            ("9:30 ny", "Some((9, 30)) em Nova York > aqui"), ("18:00 utc em sp", "Some((18, 0)) em UTC > em São Paulo"),
        ]);
    }

    #[test]
    fn numbers_come_in_two_styles() {
        for (s, comma, point) in [
            ("10", Some(10.0), Some(10.0)), ("1,5", Some(1.5), Some(1.5)), ("1.5", Some(1.5), Some(1.5)), ("1.234,56", Some(1234.56), Some(1234.56)), ("1,234.56", Some(1234.56), Some(1234.56)),
            ("1.500", Some(1500.0), Some(1.5)), ("1,500", Some(1.5), Some(1500.0)), ("0.500", Some(0.5), Some(0.5)), ("1500.500", Some(1500.5), Some(1500.5)),
            ("1.234.567", Some(1234567.0), Some(1234567.0)), ("1,234,567", Some(1234567.0), Some(1234567.0)), ("1.234.567,8", Some(1234567.8), Some(1234567.8)),
            ("1.2.3", None, None), ("1.23.456", None, None), ("1,2,3.4", None, None), ("1.", None, None), (",5", None, None), ("", None, None), ("1..2", None, None), ("1.234,567,8", None, None),
        ] {
            assert_eq!((number(s, true), number(s, false)), (comma, point), "{s}");
        }
    }

    #[test]
    fn the_other_side_may_be_obvious() {
        all(HERE, &[
            ("50 usd", "50 USD BRL"), ("€20", "20 EUR BRL"), ("100 dólares", "100 USD BRL"), ("50 usd em", "50 USD BRL"), ("180 lb", "81,6466 kg"), ("10 pol", "25,4 cm"), ("72°F", "22,2222 °C"), ("72 °f em", "22,2222 °C"), ("72 fahrenheit", "22,2222 °C"),
        ]);
        all(THERE, &[("50 brl", "50 BRL USD"), ("1,500 brl", "1500 BRL USD"), ("R$ 20", "20 BRL USD")]);
        for q in ["50 brl", "50 reais", "R$ 20"] {
            assert_eq!(say(q, HERE), None, "{q}");
        }
        for (q, sure) in [("50 usd", false), ("50 usd em brl", true), ("180 lb", false), ("180 lb em kg", true), ("9:30 ny", false)] {
            assert_eq!(read(q, HERE).unwrap().1, sure, "{q}");
        }
    }

    #[test]
    fn an_ordinary_search_stays_one() {
        let long = "1".repeat(99) + " m em km";
        for q in [
            "", " ", "10", "10 em", "em", "to do", "to", "in", "5 km", "5 km.txt", "10 in", "10 m", "2 l", "3 d", "5 c", "em 10", "10 em 10", "5 to 9", "10 para 5", "5 km em", "5 km em kg", "10 km em km",
            "10 usd em cm", "10 usd em usd", "euro 2024", "euro", "real", "dolar", "libra", "50 libras", "10 try", "try 10", "top 10", "all 5", "3 mad max", "10 cop", "cup 3", "5 minutes to midnight", "24 to london", "24h em londres",
            "15h", "15:30", "agora", "agora em", "agora em casa", "time em portugal", "londres", "viagem em londres", "em londres", "3 dias em londres", "plano para paris", "relatorio 2024", "carta para maria",
            "windows 11 em portugues", "1.2.3 m em km", "-5 km em mi", "-5 usd em brl", "2+2", "10/4", "50%", "10/0 m em km", "15h lista", "25:00 em londres", "13pm em londres", "9:75 em londres", "9:30 aqui em aqui", &long,
        ] {
            assert_eq!(say(q, HERE), None, "{q}");
        }
    }

    #[test]
    fn unit_names_say_one_thing_in_each_kind() {
        for (i, a) in UNITS.iter().enumerate() {
            assert!(a.3 > 0.0 && a.2.iter().all(|n| *n == fold(n)), "{}", a.1.0);
            for b in UNITS[i + 1..].iter().filter(|b| a.0 == b.0) {
                assert!(a.1 != b.1 && !a.2.iter().any(|n| b.2.contains(n)), "{} {}", a.1.0, b.1.0);
            }
        }
        for (names, to) in OBVIOUS {
            assert!(names.iter().all(|n| pair(n, to).is_some()), "{names:?}");
        }
    }

    fn file(name: &str) -> Found {
        row(name.into(), String::new(), Action::File(name.into()))
    }
    fn web() -> Found {
        row("x".into(), String::new(), Action::Web("x".into()))
    }

    #[test]
    fn the_answer_comes_first_and_the_web_stays_last() {
        let rates = Arc::new(Rates::default());
        let mut found: Vec<Found> = (0..7).map(|i| file(&format!("{i}"))).chain([web()]).collect();
        answer("10 pol em cm", &mut found, &rates, 8);
        assert_eq!((found.len(), found[0].row.title.as_str(), &found[0].action), (8, "= 25,4 cm", &Action::Copy("25,4".into())));
        assert!(matches!(found[7].action, Action::Web(_)));
        // Without the word for it, a file called so comes before
        let mut found = vec![file("180 lb.txt"), web()];
        answer("180 lb", &mut found, &rates, 8);
        assert_eq!((found[0].row.title.as_str(), found[1].row.title.as_str()), ("180 lb.txt", "= 81,6466 kg"));
        let mut found = vec![web()];
        answer("180 lb", &mut found, &rates, 8);
        assert_eq!(found[0].row.title, "= 81,6466 kg");
        let mut found = vec![row("= 4".into(), String::new(), Action::Copy("4".into())), web()];
        answer("10 pol em cm", &mut found, &rates, 8);
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn money_shows_the_date_or_that_there_is_none() {
        let rates = Arc::new(Rates::default());
        let first = |q: &str| {
            let mut found = vec![web()];
            answer(q, &mut found, &rates, 8);
            found.remove(0)
        };
        rates.pretend(false);
        let f = first("50 usd em brl");
        assert_eq!((f.row.title.as_str(), f.action), ("= 280,00 BRL", Action::Copy("280,00".into())));
        assert!(f.row.sub.contains("cotação de 24/12/2026"), "{}", f.row.sub);
        assert_eq!(first("1 brl em usd").row.title, "= 0,1786 USD");
        rates.pretend(true);
        assert!(first("50 usd em brl").row.sub.contains("guardada de 24/12/2026"));
        rates.pretend_none();
        let f = first("50 usd em brl");
        assert_eq!((f.row.title.as_str(), f.action), ("Sem cotação", Action::Wait));
    }

    #[test]
    fn answers_in_the_language_of_metal() {
        let ask = |q: &str| {
            let mut found = vec![];
            answer(q, &mut found, &Default::default(), 8);
            let row = found.remove(0).row;
            (row.title, row.sub)
        };
        assert_eq!(ask("10 cm em pol"), ("= 3,93701 pol".into(), "10 cm em pol · Enter copia 3,93701".into()));
        crate::settings::change(|s| s.language = 2);
        assert_eq!(ask("10 cm em pol"), ("= 3,93701 in".into(), "10 cm to in · Enter copies 3,93701".into()));
        assert_eq!(ask("14 days to weeks").0, "= 2 weeks");
        assert!(ask("1 gb to mb").1.contains("steps of 1000"));
    }
}
