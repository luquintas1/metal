//! How good the internet is: every few seconds it asks a server that is close to everyone (1.1.1.1, the
//! same as `ping`) for an answer. What counts is how long that takes, how much this varies, and
//! how many never come back. Turned off in the settings, it asks nothing.
use crate::lang::tr;
use crate::net::{Level, Net};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::mpsc::Sender;
use std::time::Duration;
use windows::Win32::NetworkManagement::IpHelper::*;

const SERVER: [u8; 4] = [1, 1, 1, 1];
const EVERY: Duration = Duration::from_secs(5);
/// Milliseconds until it counts as lost
const PATIENCE: u32 = 1500;
/// The last minute
const KEPT: usize = 12;
/// Before this it could be only bad luck
const ENOUGH: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Quality {
    /// Milliseconds until the answer. The one in the middle, so a slow one alone changes nothing
    pub wait: u32,
    /// How much it varies from one to the next, in milliseconds
    pub shake: u32,
    /// Out of 100
    pub lost: u32,
}

impl Quality {
    /// 0 to 1, in steps, so that the bar does not move for nothing
    pub fn score(&self) -> f32 {
        const CURVE: [(f32, f32); 6] = [(0.0, 1.0), (25.0, 1.0), (60.0, 0.8), (120.0, 0.55), (250.0, 0.25), (600.0, 0.05)];
        // An unsteady one feels slower than it is
        let wait = self.wait as f32 + self.shake as f32;
        let quick = CURVE.windows(2).find(|w| wait <= w[1].0).map_or(0.05, |w| w[0].1 + (w[1].1 - w[0].1) * (wait - w[0].0) / (w[1].0 - w[0].0));
        // A fifth of it lost is already of no use for a call
        let whole = (1.0 - self.lost as f32 / 25.0).clamp(0.0, 1.0);
        ((quick * whole).max(0.05) * 20.0).round() / 20.0
    }

    pub fn word(&self) -> &'static str {
        match self.score() {
            s if s >= 0.8 => tr("ótima", "great"),
            s if s >= 0.55 => tr("boa", "good"),
            s if s >= 0.3 => tr("fraca", "weak"),
            _ => tr("ruim", "bad"),
        }
    }

    pub fn bad(&self) -> bool {
        self.score() < 0.3
    }
}

/// `None` in it: no answer. `ever`: this network has already let one through
fn judge(all: &VecDeque<Option<u32>>, ever: bool) -> Option<Quality> {
    let came: Vec<u32> = all.iter().flatten().copied().collect();
    // Many companies do not let these through. That tells nothing about the internet
    if all.len() < ENOUGH || (came.is_empty() && !ever) {
        return None;
    }
    if came.is_empty() {
        return Some(Quality { wait: PATIENCE, shake: 0, lost: 100 });
    }
    let mut sorted = came.clone();
    sorted.sort_unstable();
    let shake = came.windows(2).map(|w| w[0].abs_diff(w[1])).sum::<u32>() / (came.len() as u32 - 1).max(1);
    Some(Quality { wait: sorted[sorted.len() / 2], shake, lost: ((all.len() - came.len()) * 100 / all.len()) as u32 })
}

/// Milliseconds until the answer
fn ask() -> Option<u32> {
    #[repr(C)]
    struct Room(ICMP_ECHO_REPLY, [u8; 64]);
    unsafe {
        let way = IcmpCreateFile().ok()?;
        let (data, mut room) = ([0u8; 32], std::mem::zeroed::<Room>());
        let answers = IcmpSendEcho(way, u32::from_ne_bytes(SERVER), data.as_ptr() as _, data.len() as u16, None, &raw mut room as _, size_of::<Room>() as u32, PATIENCE);
        let _ = IcmpCloseHandle(way);
        // An answer may also be a router saying that it can't
        (answers > 0 && room.0.Status == 0).then_some(room.0.RoundTripTime)
    }
}

static NOW: Mutex<Option<Quality>> = Mutex::new(None);

pub fn now() -> Option<Quality> {
    *NOW.lock().unwrap()
}

/// Whether anything goes out
fn asks(level: Level, allowed: bool) -> bool {
    allowed && level == Level::Internet
}

/// For as long as the program runs. In a thread of its own: an answer may never come
pub fn run(net: fn() -> Net, dirty: Sender<()>) {
    std::thread::spawn(move || {
        let (mut all, mut through, mut ever) = (VecDeque::new(), String::new(), false);
        loop {
            let x = net();
            let here = format!("{} {} {}", x.name, x.ip, x.router);
            // Another network is another story. Without internet there is nobody to ask
            let ask_now = asks(x.level, crate::settings::now().ping);
            if here != through || !ask_now {
                (all, through, ever) = (VecDeque::new(), here, false);
            }
            if ask_now {
                let answer = ask();
                ever |= answer.is_some();
                all.push_back(answer);
                if all.len() > KEPT {
                    all.pop_front();
                }
            }
            let new = judge(&all, ever);
            if std::mem::replace(&mut *NOW.lock().unwrap(), new) != new && dirty.send(()).is_err() {
                return;
            }
            // The first ones come faster, so it does not take long to know
            std::thread::sleep(if all.len() < ENOUGH { Duration::from_secs(1) } else { EVERY });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(all: &[Option<u32>]) -> Option<Quality> {
        judge(&all.iter().copied().collect(), false)
    }

    #[test]
    fn it_judges_like_a_person_would() {
        let word = |wait, shake, lost| Quality { wait, shake, lost }.word();
        assert_eq!([word(12, 1, 0), word(40, 5, 0), word(90, 8, 0), word(180, 20, 0), word(400, 50, 0)], ["ótima", "ótima", "boa", "fraca", "ruim"]);
        // Fast, but it loses some
        assert_eq!([word(12, 1, 8), word(12, 1, 16), word(12, 1, 30)], ["boa", "fraca", "ruim"]);
        assert!(Quality { wait: 12, shake: 1, lost: 100 }.score() > 0.0);
    }

    #[test]
    fn one_slow_answer_changes_little() {
        let steady = vec![Some(20); 12];
        let mut one = steady.clone();
        one[5] = Some(400);
        assert_eq!((of(&steady).unwrap(), of(&one).unwrap().wait), (Quality { wait: 20, shake: 0, lost: 0 }, 20));
        one[5] = None;
        assert_eq!(of(&one).unwrap().lost, 8);
    }

    #[test]
    fn it_only_asks_when_allowed() {
        assert!(asks(Level::Internet, true));
        assert!(!asks(Level::Internet, false) && !asks(Level::Local, true) && !asks(Level::Off, true));
        // With nothing asked there is nothing to say, even where answers came before
        assert_eq!(judge(&VecDeque::new(), true), None);
    }

    #[test]
    fn it_does_not_guess() {
        assert_eq!(of(&[Some(20), Some(20)]), None);
        // Where they are not let through
        assert_eq!(of(&[None; 12]), None);
        // But where they were, it stopped
        assert!(judge(&[None; 12].into(), true).is_some_and(|q| q.lost == 100 && q.bad()));
    }

    #[test]
    #[ignore = "uses the internet"]
    fn asks_the_server() {
        let all: Vec<_> = (0..4).map(|_| ask()).collect();
        println!("{all:?} {:?}", of(&all));
        assert!(all.iter().flatten().count() > 0);
    }
}
