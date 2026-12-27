//! What each currency is worth, from frankfurter.dev: free, without a key, made of what the central
//! banks publish. It is always the same request, for the whole table: not even the currencies of
//! the question leave the computer. Only asked for when a conversion of money is typed.
use crate::yt;
use rune::Waker;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const ADDRESS: &str = "https://api.frankfurter.dev/v2/rates?base=EUR";
/// The table has 12 KB
const MOST: &str = "1000000";
/// Without a new letter for this long, the request goes out
const PAUSE: Duration = Duration::from_millis(400);
/// The banks publish once a day, each at its own time
const FRESH: u64 = 6 * 3600;
/// After no answer, before asking again by itself
const REST: Duration = Duration::from_secs(30);

pub struct Coin {
    pub code: &'static str,
    names: &'static [&'static str],
    /// The code is not also a word or a kind of file
    clear: bool,
}

const fn coin_of(code: &'static str, names: &'static [&'static str]) -> Coin {
    Coin { code, names, clear: true }
}

/// The names are without accents
static COINS: [Coin; 24] = [
    coin_of("BRL", &["r$", "real", "reais", "real brasileiro", "reais brasileiros"]),
    coin_of("USD", &["$", "us$", "u$", "dolar", "dolares", "dollar", "dollars", "dolar americano", "dolares americanos", "us dollar", "us dollars"]),
    coin_of("EUR", &["€", "euro", "euros"]),
    coin_of("GBP", &["£", "libra", "libras", "libra esterlina", "libras esterlinas", "pound", "pounds", "british pounds"]),
    coin_of("JPY", &["¥", "iene", "ienes", "yen"]),
    coin_of("CHF", &["franco suico", "francos suicos", "swiss franc", "swiss francs"]),
    Coin { code: "CAD", names: &["c$", "dolar canadense", "dolares canadenses", "canadian dollar", "canadian dollars"], clear: false },
    Coin { code: "AUD", names: &["a$", "dolar australiano", "dolares australianos", "australian dollar", "australian dollars"], clear: false },
    coin_of("NZD", &["dolar neozelandes", "dolares neozelandeses", "new zealand dollar", "new zealand dollars"]),
    coin_of("ARS", &["peso", "pesos", "peso argentino", "pesos argentinos", "argentine pesos"]),
    coin_of("CLP", &["peso chileno", "pesos chilenos", "chilean pesos"]),
    coin_of("UYU", &["peso uruguaio", "pesos uruguaios", "uruguayan pesos"]),
    coin_of("MXN", &["peso mexicano", "pesos mexicanos", "mexican pesos"]),
    Coin { code: "COP", names: &["peso colombiano", "pesos colombianos", "colombian pesos"], clear: false },
    coin_of("PYG", &["guarani", "guaranis"]),
    Coin { code: "PEN", names: &["sol peruano", "soles"], clear: false },
    coin_of("CNY", &["yuan", "yuans", "renminbi", "rmb"]),
    coin_of("INR", &["₹", "rupia", "rupias", "rupia indiana", "rupias indianas", "rupee", "rupees"]),
    coin_of("KRW", &["₩", "won", "wons"]),
    coin_of("SEK", &["coroa sueca", "coroas suecas", "swedish krona"]),
    coin_of("NOK", &["coroa norueguesa", "coroas norueguesas", "norwegian krone"]),
    coin_of("DKK", &["coroa dinamarquesa", "coroas dinamarquesas", "danish krone"]),
    Coin { code: "TRY", names: &["₺", "lira turca", "liras turcas", "turkish lira"], clear: false },
    coin_of("BTC", &["₿", "bitcoin", "bitcoins"]),
];

/// Only by their codes, and only with all the words
#[rustfmt::skip]
static OTHERS: [Coin; 117] = {
    const CODES: [&str; 117] = [
        "AED", "AFN", "ALL", "AMD", "AOA", "AWG", "AZN", "BAM", "BBD", "BDT", "BHD", "BIF", "BMD", "BND", "BOB", "BSD", "BTN", "BWP", "BYN", "BZD", "CDF", "CRC", "CUP", "CVE", "CZK", "DJF", "DOP", "DZD", "EGP", "ERN",
        "ETB", "ETH", "FJD", "FKP", "GEL", "GHS", "GIP", "GMD", "GNF", "GTQ", "GYD", "HKD", "HNL", "HTG", "HUF", "IDR", "ILS", "IQD", "IRR", "ISK", "JMD", "JOD", "KES", "KGS", "KHR", "KMF", "KWD", "KYD", "KZT", "LAK",
        "LBP", "LKR", "LRD", "LSL", "LTC", "LYD", "MAD", "MDL", "MGA", "MKD", "MMK", "MNT", "MOP", "MRU", "MUR", "MVR", "MWK", "MYR", "MZN", "NAD", "NGN", "NIO", "NPR", "OMR", "PAB", "PGK", "PHP", "PKR", "PLN", "QAR",
        "RON", "RSD", "RUB", "RWF", "SAR", "SBD", "SCR", "SGD", "SRD", "SYP", "SZL", "THB", "TND", "TOP", "TTD", "TWD", "TZS", "UAH", "UGX", "UZS", "VES", "VND", "VUV", "XAU", "XOF", "ZAR", "ZMW",
    ];
    let mut out = [const { Coin { code: "", names: &[], clear: false } }; 117];
    let mut i = 0;
    while i < CODES.len() {
        out[i].code = CODES[i];
        i += 1;
    }
    out
};

#[cfg(test)]
pub const BRL: &Coin = &COINS[0];
#[cfg(test)]
pub const USD: &Coin = &COINS[1];

/// By its code, or by one of its names, in lower case
pub fn coin(name: &str) -> Option<&'static Coin> {
    COINS.iter().chain(&OTHERS).find(|c| c.code.eq_ignore_ascii_case(name) || c.names.contains(&name))
}

/// Whether it may be written before the number: signs and codes are, names are not ("euro 2024")
pub fn before(name: &str) -> bool {
    coin(name).is_some_and(|c| c.code.eq_ignore_ascii_case(name) || !name.chars().all(char::is_alphanumeric) && !name.contains(' '))
}

impl Coin {
    /// Whether this name of it means money without anything else being said
    pub fn known(&self, name: &str) -> bool {
        const DOUBTFUL: [&str; 6] = ["libra", "libras", "pound", "pounds", "won", "wons"];
        if self.code.eq_ignore_ascii_case(name) { self.clear } else { !DOUBTFUL.contains(&name) }
    }
}

/// Of one euro, and the day of each one, as "2026-12-24"
#[derive(Default, Debug)]
pub struct Table {
    asked: u64,
    rates: HashMap<&'static str, (f64, String)>,
}

impl Table {
    /// Only what has the shape it should. None when it is not the table at all
    fn read(v: &Value, asked: u64) -> Option<Table> {
        let each = |r: &Value| {
            let code = coin(&r["quote"].as_str()?.to_lowercase())?.code;
            let (rate, date) = (r["rate"].as_f64()?, r["date"].as_str()?);
            let dated = date.len() == 10 && date.bytes().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == b'-' } else { c.is_ascii_digit() });
            (r["base"] == "EUR" && rate.is_finite() && rate > 0.0 && dated).then(|| (code, (rate, date.to_string())))
        };
        let rates: HashMap<_, _> = v.as_array()?.iter().filter_map(each).collect();
        rates.contains_key("USD").then_some(Table { asked, rates })
    }

    fn write(&self) -> Value {
        let rates: Vec<Value> = self.rates.iter().map(|(code, (rate, date))| json!({ "base": "EUR", "quote": code, "rate": rate, "date": date })).collect();
        json!({ "asked": self.asked, "rates": rates })
    }

    /// And the day of the older of the two rates, as people here write it
    pub fn change(&self, v: f64, from: &str, to: &str) -> Option<(f64, String)> {
        let of = |code: &str| if code == "EUR" { Some((1.0, None)) } else { self.rates.get(code).map(|r| (r.0, Some(&r.1))) };
        let (a, b) = (of(from)?, of(to)?);
        let date = a.1.into_iter().chain(b.1).min()?;
        let result = v / a.0 * b.0;
        result.is_finite().then(|| (result, format!("{}/{}/{}", &date[8..], &date[5..7], &date[..4])))
    }
}

#[derive(Default)]
struct State {
    table: Option<Arc<Table>>,
    loaded: bool,
    failed: Option<Instant>,
}

#[derive(Default)]
pub struct Rates {
    /// Where the last table is kept. Nowhere in the tests
    file: Option<PathBuf>,
    state: Mutex<State>,
    /// Changes with each letter, so the request waits for the last one
    turn: AtomicU64,
    asking: AtomicBool,
    version: AtomicU64,
    news: AtomicBool,
    waker: OnceLock<Waker>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn fetch() -> Option<Table> {
    let out = yt::curl()
        .args(["--fail", "--compressed", "--proto", "=https", "--max-time", "10", "--max-filesize", MOST, "-A", "Metal", ADDRESS])
        .stdout(Stdio::piped()).output().ok()?;
    Table::read(&serde_json::from_slice(&out.stdout).ok()?, now())
}

impl Rates {
    pub fn kept_in(file: PathBuf) -> Self {
        Rates { file: Some(file), ..Default::default() }
    }

    pub fn listen(&self, waker: Waker) {
        let _ = self.waker.set(waker);
    }

    /// Grows when there is something new to show
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    /// Whether something came since the last time this was asked
    pub fn news(&self) -> bool {
        self.news.swap(false, Ordering::AcqRel)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The last table, and whether the service did not answer when it was asked for a newer one
    pub fn table(&self) -> (Option<Arc<Table>>, bool) {
        let s = self.state();
        (s.table.clone(), s.failed.is_some())
    }

    /// Nobody wants it any more: what has not gone out does not go
    pub fn rest(&self) {
        self.turn.fetch_add(1, Ordering::AcqRel);
    }

    /// Asks again now, after no answer
    pub fn retry(self: &Arc<Self>) {
        self.state().failed = None;
        self.want();
    }

    /// Looks for a table if there is none from the last hours. Returns at once
    pub fn want(self: &Arc<Self>) {
        {
            let mut s = self.state();
            if !std::mem::replace(&mut s.loaded, true) {
                let kept = self.file.as_ref().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok());
                s.table = kept.and_then(|v| Table::read(&v["rates"], v["asked"].as_u64()?)).map(Arc::new);
            }
            // A table from the future comes from a clock that was wrong
            let fresh = s.table.as_ref().is_some_and(|t| now().checked_sub(t.asked).is_some_and(|age| age < FRESH));
            if fresh || s.failed.is_some_and(|f| f.elapsed() < REST) || self.asking.load(Ordering::Acquire) {
                return;
            }
        }
        let turn = self.turn.fetch_add(1, Ordering::AcqRel) + 1;
        let me = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(PAUSE);
            if me.turn.load(Ordering::Acquire) == turn && !me.asking.swap(true, Ordering::AcqRel) {
                me.take(fetch());
            }
        });
    }

    fn take(&self, table: Option<Table>) {
        if let (Some(t), Some(file)) = (&table, &self.file) {
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(file, t.write().to_string());
        }
        {
            let mut s = self.state();
            s.failed = table.is_none().then(Instant::now);
            if let Some(t) = table {
                s.table = Some(Arc::new(t));
            }
        }
        self.asking.store(false, Ordering::Release);
        self.news.store(true, Ordering::Release);
        self.version.fetch_add(1, Ordering::Release);
        if let Some(wake) = self.waker.get() {
            wake();
        }
    }

    /// Two rates that were never asked for
    #[cfg(any(test, debug_assertions))]
    pub fn pretend(&self, failed: bool) {
        let rate = |code, rate| (code, (rate, "2026-12-24".to_string()));
        let table = Table { asked: now(), rates: HashMap::from([rate("USD", 1.0), rate("BRL", 5.6)]) };
        *self.state() = State { table: Some(Arc::new(table)), loaded: true, failed: failed.then(Instant::now) };
    }

    #[cfg(test)]
    pub fn pretend_none(&self) {
        *self.state() = State { table: None, loaded: true, failed: Some(Instant::now()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(code: &str, rate: f64, date: &str) -> Value {
        json!({ "base": "EUR", "quote": code, "rate": rate, "date": date })
    }

    #[test]
    fn finds_currencies() {
        for (name, code) in [("r$", "BRL"), ("usd", "USD"), ("$", "USD"), ("€", "EUR"), ("pesos", "ARS"), ("huf", "HUF"), ("dolar canadense", "CAD")] {
            assert_eq!(coin(name).map(|c| c.code), Some(code), "{name}");
        }
        assert!(coin("").is_none() && coin("moeda").is_none());
        assert!(before("r$") && before("€") && before("usd") && !before("euro") && !before("dolar"));
        assert!(!coin("top").unwrap().known("top") && !coin("cad").unwrap().known("cad") && coin("euros").unwrap().known("euros"));
        let codes: Vec<&str> = COINS.iter().chain(&OTHERS).map(|c| c.code).collect();
        assert!(codes.iter().enumerate().all(|(i, c)| c.len() == 3 && !codes[i + 1..].contains(c)));
    }

    #[test]
    fn believes_only_what_has_the_right_shape() {
        let good = line("USD", 1.25, "2026-12-24");
        let t = Table::read(&json!([
            good, line("BRL", 5.0, "2026-12-23"), line("GBP", -1.0, "2026-12-24"), line("JPY", 1.0, "2026/12/24"), line("CHF", 1.0, "24 de dezembro"), line("???", 1.0, "2026-12-24"),
            { "base": "USD", "quote": "CNY", "rate": 7.0, "date": "2026-12-24" }, { "quote": 3 }, "x",
        ]), 7).unwrap();
        let mut codes: Vec<_> = t.rates.keys().copied().collect();
        codes.sort();
        assert_eq!(codes, ["BRL", "USD"]);
        // By the older of the two days
        assert_eq!(t.change(10.0, "USD", "BRL"), Some((40.0, "23/12/2026".into())));
        assert_eq!(t.change(10.0, "EUR", "USD"), Some((12.5, "24/12/2026".into())));
        assert_eq!(t.change(10.0, "EUR", "GBP"), None);
        for v in [json!(null), json!({}), json!([]), json!([line("BRL", 5.0, "2026-12-24")]), json!("<html>")] {
            assert!(Table::read(&v, 0).is_none(), "{v}");
        }
        // What is kept comes back the same
        let kept = t.write();
        let again = Table::read(&kept["rates"], kept["asked"].as_u64().unwrap()).unwrap();
        assert_eq!((again.asked, again.rates), (t.asked, t.rates));
    }

    #[test]
    fn keeps_the_last_table_when_there_is_no_answer() {
        let r = Arc::new(Rates::default());
        r.pretend(false);
        assert!(!r.news());
        r.take(None);
        assert!(r.news() && !r.news());
        let (table, failed) = r.table();
        assert!(table.is_some() && failed);
    }

    /// Asks the real service, once: `cargo test real_rates -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_rates() {
        let t = fetch().expect("no answer");
        println!("{} currencies, 50 USD in BRL: {:?}", t.rates.len(), t.change(50.0, "USD", "BRL"));
        let missing: Vec<_> = COINS.iter().chain(&OTHERS).map(|c| c.code).filter(|c| *c != "EUR" && !t.rates.contains_key(c)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
}
