//! The bunny as a pet: what it needs, what time does to it, and what care does. `bunny.rs` moves it and
//! `care.rs` is its home, here are only the numbers.
//!
//! It never dies. While nobody is at the computer everything is slow and stops before it gets bad, so
//! that a night, or a holiday, is no punishment. How it is stays in `%LOCALAPPDATA%\Metal\pet.json`.
use crate::lang::{Tr, tr};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Below this it asks for it
pub const LOW: f32 = 0.3;
/// How much can be on its floor
pub const MOST: usize = 4;
const CARROTS: u32 = 99;
/// Letters
pub const NAME: usize = 16;
/// Seconds without the mouse and the keys, or without Metal, until it counts as nobody there
const ALONE: u64 = 600;
/// Hours of hunger or dirt that make it sick
const PATIENCE: f32 = 3.0;
/// What each age is called, and how much care it takes to get there
pub const AGES: [(Tr, u32); 3] = [(Tr("Filhote", "Baby"), 0), (Tr("Jovem", "Young"), 40), (Tr("Adulto", "Adult"), 150)];
/// Until it gets another one. In the file it is always the first
const FIRST_NAME: Tr = Tr("Coelhinho", "Bunny");

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Need {
    #[default]
    None,
    Food,
    Bath,
    Cure,
    Play,
    Sleep,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Food {
    /// Always there
    Hay,
    /// Better, and comes from the game
    Carrot,
}

/// What can be seen of it from outside
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub need: Need,
    pub age: usize, // In `AGES`
    pub dirt: u8,   // 0 to 4
    pub asleep: bool,
    /// Where there is something on the floor, 1 to 255 from left to right. 0: nothing
    pub mess: [u8; MOST],
    /// It is in the panel, and not in the bar
    pub home: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pet {
    pub name: String,
    pub born: u64, // Seconds since 1970, like the others
    // 0 to 1, 1 is good
    pub food: f32,
    pub joy: f32,
    pub energy: f32,
    pub clean: f32,
    pub carrots: u32,
    pub mess: Vec<u8>,
    pub asleep: bool,
    pub sick: bool,
    /// All the care it had. This is what makes it grow
    pub care: u32,
    /// The record of the game
    pub best: u32,
    /// What it ate and is still inside, and the hours since it was enough
    tummy: f32,
    wait: f32,
    /// Hours of hunger or dirt
    bad: f32,
    petted: u64,
    seen: u64,
    pub home: bool,
}

impl Default for Pet {
    fn default() -> Self {
        let now = today();
        Pet {
            name: FIRST_NAME.0.into(), born: now, food: 0.6, joy: 0.7, energy: 0.9, clean: 1.0, carrots: 3, mess: vec![], asleep: false, sick: false, care: 0, best: 0,
            tummy: 0.0, wait: 0.0, bad: 0.0, petted: 0, seen: now, home: false,
        }
    }
}

/// Why it does not want to
pub type Answer = Result<(), &'static str>;

impl Pet {
    /// Hours with somebody at the computer
    fn live(&mut self, h: f32) {
        let less = |v: f32, by: f32| (v - by).max(0.0);
        self.food = less(self.food, h / if self.asleep { 16.0 } else { 8.0 });
        self.clean = less(self.clean, h / 16.0 + self.mess.len() as f32 * h / 12.0);
        if self.asleep {
            self.energy = (self.energy + h / 1.5).min(1.0);
            self.asleep = self.energy < 1.0;
        } else {
            self.energy = less(self.energy, h / 10.0);
            self.joy = less(self.joy, h / if self.sick { 3.0 } else { 6.0 });
            // It does not wait to be told
            self.asleep = self.energy == 0.0;
        }
        if self.tummy >= 0.5 {
            self.wait += h;
            if self.wait >= 0.33 {
                (self.tummy, self.wait) = (self.tummy - 0.5, 0.0);
                if self.mess.len() < MOST {
                    // Far from each other, and never the same twice
                    let place = (self.care * 97 + self.mess.len() as u32 * 61 + self.seen as u32 % 53) % 200;
                    self.mess.push(28 + place as u8);
                }
            }
        }
        if self.food == 0.0 || self.clean == 0.0 {
            self.bad += h;
            self.sick |= self.bad >= PATIENCE;
        } else {
            self.bad = less(self.bad, 2.0 * h);
        }
    }

    /// Hours alone. Whatever was already worse than this stays as it was
    fn alone(&mut self, h: f32) {
        let slow = |v: f32, by: f32| if v > 0.2 { (v - by).max(0.2) } else { v };
        self.food = slow(self.food, h / 48.0);
        self.joy = slow(self.joy, h / 48.0);
        self.clean = slow(self.clean, h / 96.0);
        self.energy = (self.energy + h / 6.0).min(1.0);
        self.asleep &= self.energy < 1.0;
    }

    fn until(&mut self, now: u64, somebody: bool) {
        // The clock may also go back
        let gap = now.saturating_sub(std::mem::replace(&mut self.seen, now));
        let hours = gap as f32 / 3600.0;
        if somebody && gap < ALONE { self.live(hours) } else { self.alone(hours) }
    }

    pub fn need(&self) -> Need {
        match self {
            p if p.sick => Need::Cure,
            p if p.asleep => Need::None,
            p if p.food < LOW => Need::Food,
            p if p.energy < 0.2 => Need::Sleep,
            p if p.clean < LOW => Need::Bath,
            p if p.joy < LOW => Need::Play,
            _ => Need::None,
        }
    }

    pub fn age(&self) -> usize {
        AGES.iter().rposition(|a| self.care >= a.1).unwrap_or(0)
    }

    pub fn look(&self) -> Look {
        let mut mess = [0; MOST];
        mess.iter_mut().zip(&self.mess).for_each(|(to, from)| *to = *from);
        Look { need: self.need(), age: self.age(), dirt: ((0.8 - self.clean).max(0.0) * 5.0).ceil() as u8, asleep: self.asleep, mess, home: self.home }
    }

    /// The day of its life, from 1
    pub fn day(&self) -> u64 {
        self.seen.saturating_sub(self.born) / 86_400 + 1
    }

    /// What it would say
    pub fn says(&self) -> &'static str {
        match self.need() {
            Need::Cure => tr("Não estou me sentindo bem...", "I don't feel so good..."),
            Need::Food => tr("Que fome!", "I'm so hungry!"),
            Need::Sleep => tr("Que sono...", "So sleepy..."),
            Need::Bath => tr("Preciso de um banho", "I need a bath"),
            Need::Play => tr("Vamos brincar?", "Shall we play?"),
            Need::None if self.asleep => "zzz...",
            Need::None if !self.mess.is_empty() => tr("Ops. Limpa pra mim?", "Oops. Clean it up for me?"),
            Need::None if self.joy > 0.8 => tr("Que dia bom!", "What a nice day!"),
            Need::None => tr("Tudo certo por aqui", "All good here"),
        }
    }

    pub fn can_eat(&self, what: Food) -> Answer {
        match what {
            _ if self.asleep => Err(tr("Está dormindo", "Asleep")),
            _ if self.food > 0.95 => Err(tr("Está de barriga cheia", "Already full")),
            Food::Carrot if self.carrots == 0 => Err(tr("Acabaram. Tem mais no jogo", "All gone. There are more in the game")),
            _ => Ok(()),
        }
    }

    pub fn eat(&mut self, what: Food) -> Answer {
        self.can_eat(what)?;
        let (much, joy, care) = match what {
            Food::Hay => (0.25, 0.0, 2),
            Food::Carrot => {
                self.carrots -= 1;
                (0.35, 0.15, 3)
            }
        };
        self.food = (self.food + much).min(1.0);
        self.joy = (self.joy + joy).min(1.0);
        self.tummy += much;
        self.care += care;
        Ok(())
    }

    pub fn wash(&mut self) -> Answer {
        match self {
            p if p.asleep => return Err(tr("Está dormindo", "Asleep")),
            p if p.clean > 0.95 => return Err(tr("Já está brilhando", "Already sparkling")),
            _ => {}
        }
        self.clean = 1.0;
        self.care += 3;
        Ok(())
    }

    /// `at` as it is in `mess`
    pub fn sweep(&mut self, at: u8) {
        if let Some(i) = self.mess.iter().position(|m| *m == at) {
            self.mess.remove(i);
            self.care += 1;
        }
    }

    /// A hand on its head. Always welcome, but only counts now and then
    pub fn stroke(&mut self) {
        if !self.asleep && self.seen.max(self.petted) - self.petted >= 30 {
            self.petted = self.seen;
            self.joy = (self.joy + 0.05).min(1.0);
            self.care += 1;
        }
    }

    pub fn heal(&mut self) -> Answer {
        if !self.sick {
            return Err(tr("Não está doente", "Not sick"));
        }
        (self.sick, self.bad) = (false, 0.0);
        self.care += 3;
        Ok(())
    }

    /// To bed, or out of it
    pub fn bed(&mut self) -> Answer {
        if !self.asleep && self.energy > 0.9 {
            return Err(tr("Está sem sono", "Not sleepy"));
        }
        self.asleep = !self.asleep;
        Ok(())
    }

    pub fn can_play(&self) -> Answer {
        match self {
            p if p.asleep => Err(tr("Está dormindo", "Asleep")),
            p if p.sick => Err(tr("Está doente: precisa de remédio", "Sick: needs medicine")),
            p if p.food < 0.1 => Err(tr("Está com fome demais para jogar", "Too hungry to play")),
            p if p.energy < 0.12 => Err(tr("Está cansado demais para jogar", "Too tired to play")),
            _ => Ok(()),
        }
    }

    /// A game has ended. Whether it is a new record
    pub fn played(&mut self, score: u32, carrots: u32) -> bool {
        self.carrots = (self.carrots + carrots).min(CARROTS);
        self.joy = (self.joy + 0.08 + (score as f32 / 400.0).min(0.27)).min(1.0);
        self.energy = (self.energy - 0.06).max(0.01);
        self.food = (self.food - 0.03).max(0.01);
        self.care += 1 + (score / 50).min(4);
        let better = score > self.best;
        self.best = self.best.max(score);
        better
    }

    pub fn called(&self) -> String {
        if self.name == FIRST_NAME.0 { FIRST_NAME.into() } else { self.name.clone() }
    }

    pub fn call(&mut self, name: &str) {
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(NAME).collect();
        if !name.is_empty() {
            self.name = if name == FIRST_NAME.1 { FIRST_NAME.0.into() } else { name };
        }
    }

    fn write(&self) -> Value {
        json!({
            "name": self.name, "born": self.born, "food": self.food, "joy": self.joy, "energy": self.energy, "clean": self.clean, "carrots": self.carrots, "mess": self.mess,
            "asleep": self.asleep, "sick": self.sick, "care": self.care, "best": self.best, "tummy": self.tummy, "wait": self.wait, "bad": self.bad, "petted": self.petted, "seen": self.seen,
        })
    }

    /// What makes no sense is as in a new one
    fn read(v: &Value) -> Self {
        let mut p = Pet::default();
        let share = |key: &str, old: f32| v[key].as_f64().map_or(old, |n| (n as f32).clamp(0.0, 1.0));
        let hours = |key: &str| v[key].as_f64().map_or(0.0, |n| (n as f32).clamp(0.0, 24.0));
        let whole = |key: &str, old: u64| v[key].as_u64().unwrap_or(old);
        (p.food, p.joy, p.energy, p.clean) = (share("food", p.food), share("joy", p.joy), share("energy", p.energy), share("clean", p.clean));
        (p.tummy, p.wait, p.bad) = (hours("tummy"), hours("wait"), hours("bad"));
        (p.born, p.seen, p.petted) = (whole("born", p.born), whole("seen", p.seen), whole("petted", 0));
        p.carrots = whole("carrots", p.carrots as u64).min(CARROTS as u64) as u32;
        (p.care, p.best) = (whole("care", 0).min(1_000_000) as u32, whole("best", 0).min(1_000_000) as u32);
        (p.asleep, p.sick) = (v["asleep"].as_bool().unwrap_or(false), v["sick"].as_bool().unwrap_or(false));
        p.mess = v["mess"].as_array().into_iter().flatten().filter_map(|m| u8::try_from(m.as_u64()?).ok()).filter(|m| *m > 0).take(MOST).collect();
        p.call(v["name"].as_str().unwrap_or(""));
        p
    }
}

fn today() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(not(test))]
fn with<T>(f: impl FnOnce(&mut Pet) -> T) -> T {
    static NOW: OnceLock<Mutex<Pet>> = OnceLock::new();
    let start = || Mutex::new(FILE.get().map_or_else(Pet::default, |file| load(file)));
    f(&mut NOW.get_or_init(start).lock().unwrap_or_else(|e| e.into_inner()))
}

/// Tests run at the same time, and each has its own
#[cfg(test)]
fn with<T>(f: impl FnOnce(&mut Pet) -> T) -> T {
    thread_local!(static NOW: std::cell::RefCell<Pet> = Default::default());
    NOW.with(|now| f(&mut now.borrow_mut()))
}

/// Without this it is only for pictures: no time passes and nothing is saved
static FILE: OnceLock<PathBuf> = OnceLock::new();

/// From now on it lives. Before anything asks for it
pub fn keep() {
    let dir = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Metal");
    let _ = FILE.set(dir.join("pet.json"));
}

fn load(file: &Path) -> Pet {
    let read = |file: &Path| serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok();
    if let Some(v) = read(file) {
        return Pet::read(&v);
    }
    if file.exists() {
        // Something is wrong with it, but it may still be worth something to who wants to repair it
        let _ = std::fs::rename(file, file.with_extension("broken.json"));
    }
    Pet::default()
}

/// First beside it: if the computer stops in the middle, the old one is still whole
fn save(file: &Path, pet: &Pet) {
    let _ = file.parent().map(std::fs::create_dir_all);
    let new = file.with_extension("new");
    if std::fs::write(&new, pet.write().to_string()).is_ok() {
        let _ = std::fs::rename(new, file);
    }
}

/// Whether somebody used the mouse or the keys lately
fn somebody() -> bool {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let known = unsafe { GetLastInputInfo(&mut last) }.as_bool();
    !known || (unsafe { GetTickCount() }.wrapping_sub(last.dwTime) as u64) < ALONE * 1000
}

pub fn now() -> Pet {
    with(|p| p.clone())
}

/// Lets the time pass and says how it looks. The hub asks for it every second
pub fn look() -> Look {
    static SAVED: Mutex<Option<Instant>> = Mutex::new(None);
    with(|p| {
        if let Some(file) = FILE.get() {
            p.until(today(), somebody());
            let mut saved = SAVED.lock().unwrap_or_else(|e| e.into_inner());
            if saved.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(300) {
                *saved = Some(Instant::now());
                save(file, p);
            }
        }
        p.look()
    })
}

/// What is done to it. Whoever does it tells the hub to look again
pub fn change<T>(f: impl FnOnce(&mut Pet) -> T) -> T {
    with(|p| {
        let old = p.clone();
        let out = f(p);
        // Going home and leaving it is not worth writing down
        if let Some(file) = FILE.get().filter(|_| Pet { home: p.home, ..old } != *p) {
            save(file, p);
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One second at a time, as it happens
    fn hours(p: &mut Pet, h: f32, somebody: bool) {
        for _ in 0..(h * 3600.0) as u32 {
            p.until(p.seen + 1, somebody);
        }
    }

    #[test]
    fn it_needs_things_during_the_day() {
        let mut p = Pet { food: 1.0, joy: 1.0, energy: 1.0, ..Default::default() };
        assert_eq!(p.need(), Need::None);
        hours(&mut p, 4.0, true);
        assert!((p.food - 0.5).abs() < 0.02 && (p.joy - 0.33).abs() < 0.02 && (p.energy - 0.6).abs() < 0.02, "{p:?}");
        hours(&mut p, 2.0, true);
        assert_eq!(p.need(), Need::Food);
        // Hungry for hours: sick, but alive, and easy to cure
        hours(&mut p, 6.0, true);
        assert!(p.sick && p.need() == Need::Cure);
        assert!(p.can_play().is_err());
        p.heal().unwrap();
        p.asleep = false;
        assert_eq!(p.eat(Food::Hay), Ok(()));
        assert!(!p.sick && p.food > 0.2 && p.heal().is_err());
    }

    #[test]
    fn being_alone_is_no_punishment() {
        let mut p = Pet::default();
        // Metal was closed for a month, or the computer was on for a night
        p.until(p.seen + 30 * 86_400, true);
        assert_eq!((p.food, p.joy, p.clean, p.energy, p.sick), (0.2, 0.2, 0.7f32.min(p.clean), 1.0, false));
        let mut q = Pet { food: 0.9, ..Default::default() };
        hours(&mut q, 10.0, false);
        assert!(q.food > 0.6 && q.mess.is_empty(), "{q:?}");
        // What was bad does not get better by itself
        let mut r = Pet { food: 0.05, sick: true, ..Default::default() };
        r.until(r.seen + 86_400, false);
        assert!(r.food == 0.05 && r.sick);
        // Nor does a clock that goes back do anything
        let old = p.clone();
        p.until(p.seen - 5000, true);
        assert_eq!((p.food, p.joy), (old.food, old.joy));
    }

    #[test]
    fn it_eats_and_then_there_is_something_to_clean() {
        let mut p = Pet { food: 0.1, carrots: 1, ..Default::default() };
        assert_eq!(p.eat(Food::Carrot), Ok(()));
        assert!(p.eat(Food::Carrot).is_err());
        assert_eq!(p.eat(Food::Hay), Ok(()));
        hours(&mut p, 0.5, true);
        assert_eq!(p.mess.len(), 1);
        assert!(p.look().mess[0] > 0);
        p.sweep(p.mess[0]);
        assert!(p.mess.is_empty());
        // Never more than there is room for, and full it wants no more
        for _ in 0..200 {
            p.food = 0.0;
            let _ = p.eat(Food::Hay);
            hours(&mut p, 0.2, true);
            p.asleep = false;
        }
        assert_eq!(p.mess.len(), MOST);
        p.food = 1.0;
        assert!(p.eat(Food::Hay).is_err());
    }

    #[test]
    fn it_sleeps_until_it_is_rested() {
        let mut p = Pet { energy: 0.3, ..Default::default() };
        p.bed().unwrap();
        assert!(p.eat(Food::Hay).is_err() && p.can_play().is_err() && p.wash().is_err());
        hours(&mut p, 1.2, true);
        assert!(!p.asleep && p.energy > 0.9);
        assert!(p.bed().is_err());
        // Nobody told it to, but it could not stand any more
        p.energy = 0.001;
        hours(&mut p, 0.1, true);
        assert!(p.asleep);
        // And it can be woken up
        assert_eq!(p.bed(), Ok(()));
        assert!(!p.asleep);
    }

    #[test]
    fn care_makes_it_grow() {
        let mut p = Pet::default();
        assert_eq!(p.age(), 0);
        for _ in 0..100 {
            p.stroke();
        }
        assert_eq!(p.care, 1, "a hundred at once count as one");
        for _ in 0..160 {
            p.seen += 30;
            p.stroke();
        }
        assert_eq!((p.age(), p.joy), (2, 1.0));
        assert!(p.played(120, 200) && !p.played(80, 0));
        assert_eq!((p.best, p.carrots), (120, CARROTS));
    }

    #[test]
    fn it_is_the_same_after_a_restart() {
        let dir = std::env::temp_dir().join(format!("metal-pet-{}", std::process::id()));
        let file = dir.join("pet.json");
        let mut p = Pet { mess: vec![40, 200], sick: true, care: 77, tummy: 0.25, bad: 0.5, food: 0.25, joy: 0.5, energy: 0.75, ..Default::default() };
        p.call("  Tim Maia o coelho mais bonito ");
        assert_eq!(p.name.chars().count(), NAME);
        p.call("   ");
        save(&file, &p);
        let mut q = load(&file);
        for (a, b) in [(&mut q.food, p.food), (&mut q.joy, p.joy)] {
            assert!((*a - b).abs() < 0.001);
            *a = b;
        }
        assert_eq!(q, Pet { clean: q.clean, energy: q.energy, ..p });
        // A file that makes no sense starts again, and is not lost
        std::fs::write(&file, "{\"food\": ").unwrap();
        assert_eq!(load(&file).care, 0);
        assert!(dir.join("pet.broken.json").exists());
        assert_eq!(Pet::read(&json!({ "food": 9, "carrots": 100_000, "mess": [0, 300, 5, "x"], "bad": -3 })), Pet { food: 1.0, carrots: CARROTS, mess: vec![5], ..Pet::read(&json!({})) });
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn it_has_a_name_in_each_language_until_it_gets_one() {
        let mut p = Pet::default();
        crate::settings::change(|s| s.language = 2);
        assert_eq!((p.called().as_str(), p.name.as_str()), ("Bunny", "Coelhinho"));
        // Opened to be changed, and left as it was
        p.call("Bunny");
        assert_eq!(p.name, "Coelhinho");
        p.call("Tim");
        assert_eq!(p.called(), "Tim");
    }
}
