//! What the computer plays, as movement for the mixer (`lava.rs`): how strong the bass, the middle and the treble are,
//! when there is a beat, and how loud each program is. It only hears while the mixer is open, and what it hears is
//! gone as soon as it is measured: nothing is kept, and nothing leaves this computer.
use crate::sound::{RATE, SECOND};
use crate::{mixer, sound, sys};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::Result;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    /// Bass, middle and treble, 0 to 1. A song that plays low moves as much as a loud one
    pub bands: [f32; 3],
    /// Which of the five parts of the sound, from low to high, stands out
    pub tone: usize,
    /// How many there were. It only goes up
    pub beats: u32,
    /// Of each program, by the keys of `mixer.rs`, 0 to 1
    pub levels: HashMap<String, f32>,
}

#[derive(Default)]
pub struct Pulse {
    now: Mutex<Heard>,
    /// Ends the thread that hears
    stop: Mutex<Option<Arc<AtomicBool>>>,
}

impl Pulse {
    pub fn now(&self) -> Heard {
        self.now.lock().unwrap().clone()
    }

    pub fn open(self: &Arc<Self>) {
        let mut stop = self.stop.lock().unwrap();
        if stop.is_none() {
            let flag = Arc::new(AtomicBool::new(false));
            *stop = Some(flag.clone());
            let me = self.clone();
            std::thread::spawn(move || me.serve(&flag));
        }
    }

    pub fn close(&self) {
        if let Some(stop) = self.stop.lock().unwrap().take() {
            stop.store(true, Ordering::Release);
        }
    }

    fn serve(&self, stop: &AtomicBool) {
        const LOOK: Duration = Duration::from_millis(500);
        sys::init_com();
        let (mut ear, mut source, mut meters) = (Ear::default(), None::<Source>, vec![]);
        let (mut looked, mut last) = (None::<Instant>, Instant::now());
        while !stop.load(Ordering::Acquire) {
            // Programs come and go, and so do headphones
            if looked.is_none_or(|l| l.elapsed() > LOOK) {
                looked = Some(Instant::now());
                source = Source::follow(source.take()).ok();
                meters = mixer::meters();
            }
            let mut piece = vec![];
            if source.as_ref().is_some_and(|s| s.pull(&mut piece).is_err()) {
                source = None;
            }
            let time = last.elapsed().as_secs_f32();
            last = Instant::now();
            ear.hear(&piece, time);
            let mut levels = HashMap::new();
            for (key, meter) in &meters {
                let level = unsafe { meter.GetPeakValue() }.unwrap_or(0.0).clamp(0.0, 1.0).powf(0.7);
                let most: &mut f32 = levels.entry(key.clone()).or_default();
                *most = most.max(level);
            }
            *self.now.lock().unwrap() = Heard { bands: ear.bands, tone: ear.tone, beats: ear.beats, levels };
            std::thread::sleep(Duration::from_millis(12));
        }
        *self.now.lock().unwrap() = Heard::default();
    }
}

struct Source {
    id: String,
    client: IAudioClient,
    capture: IAudioCaptureClient,
}

impl Source {
    /// The one in use, or the old one if it still is
    fn follow(old: Option<Source>) -> Result<Source> {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let (device, id) = sound::default(&all, eRender)?;
            if let Some(old) = old.filter(|o| o.id == id) {
                return Ok(old);
            }
            const FLOAT: u16 = 3; // WAVE_FORMAT_IEEE_FLOAT
            let format = WAVEFORMATEX { wFormatTag: FLOAT, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | AUDCLNT_STREAMFLAGS_LOOPBACK, SECOND / 5, 0, &format, None)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Source { id, client, capture })
        }
    }

    /// Both sides as one. An error: the device is gone
    fn pull(&self, out: &mut Vec<f32>) -> Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut from, mut count, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut from, &mut count, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || from.is_null() {
                    out.extend(std::iter::repeat_n(0.0, count as usize));
                } else {
                    out.extend(std::slice::from_raw_parts(from as *const [f32; 2], count as usize).iter().map(|p| (p[0] + p[1]) * 0.5));
                }
                self.capture.ReleaseBuffer(count)?;
            }
        }
        Ok(())
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

/// Lets only what is lower than this pass, a bit
#[derive(Clone, Copy, Default)]
struct Low(f32);

impl Low {
    fn pass(&mut self, x: f32, hertz: f32) -> f32 {
        self.0 += (x - self.0) * (1.0 - (-std::f32::consts::TAU * hertz / RATE as f32).exp());
        self.0
    }
}

/// Splits the sound, and finds the beats
#[derive(Default)]
struct Ear {
    low: [Low; 4],
    /// The strongest of the last seconds: what counts as loud
    most: [f32; 3],
    bands: [f32; 3],
    /// Of the bass, to know what is more than usual
    usual: f32,
    /// The least of the bass since the last beat: a long note is only one
    rest: f32,
    since: f32,
    beats: u32,
    /// The five parts: what splits them, how strong each one is now, and how strong it has been
    split: [Low; 5],
    fast: [f32; 5],
    slow: [f32; 5],
    tone: usize,
    stood: f32,
}

/// Where the five parts end, in hertz, and how much each one counts: in music the high ones are always weaker
const PARTS: [f32; 4] = [120.0, 400.0, 1400.0, 5000.0];
const COUNTS: [f32; 5] = [0.8, 1.0, 1.6, 3.0, 5.0];

/// Seconds that the bands take to fall, and that it takes to forget how loud it was
const FALL: f32 = 0.16;
const FORGET: f32 = 7.0;
/// Under this it is silence, or the noise of a cable
const QUIET: f32 = 0.004;

impl Ear {
    /// The part that stands out: strong, and more than it usually is, or the bass would always be the one
    fn focus(&mut self, piece: &[f32], time: f32) {
        self.stood += time;
        if piece.is_empty() {
            return;
        }
        let mut sums = [0.0f32; 5];
        for &x in piece {
            let mut under = 0.0;
            for (n, hertz) in PARTS.into_iter().enumerate() {
                let to = self.split[n].pass(x, hertz);
                sums[n] += (to - under).powi(2);
                under = to;
            }
            // Twice, or what is a bit lower would count as the highest
            let over = x - under;
            sums[4] += (over - self.split[4].pass(over, PARTS[3])).powi(2);
        }
        let mut score = [0.0; 5];
        for (n, sum) in sums.into_iter().enumerate() {
            let strong = (sum / piece.len() as f32).sqrt() * COUNTS[n];
            self.fast[n] += (strong - self.fast[n]) * (1.0 - (-time / 0.12).exp());
            self.slow[n] += (strong - self.slow[n]) * (1.0 - (-time / 5.0).exp());
            score[n] = self.fast[n] / (self.slow[n] + QUIET).sqrt();
        }
        let best = (0..5).max_by(|a, b| score[*a].total_cmp(&score[*b])).unwrap_or(0);
        // Long enough to be seen, and not for a hair
        if self.fast[best] > QUIET && score[best] > score[self.tone] * 1.15 && self.stood > 0.7 {
            (self.tone, self.stood) = (best, 0.0);
        }
    }

    /// `time`: seconds since the last piece. It may be empty: Windows gives nothing while nothing plays
    fn hear(&mut self, piece: &[f32], time: f32) {
        self.focus(piece, time);
        let mut sums = [0.0f32; 3];
        for &x in piece {
            let bass = self.low[0].pass(x, 130.0);
            let bass = self.low[1].pass(bass, 130.0);
            let under = self.low[2].pass(x, 320.0);
            let voice = self.low[3].pass(x, 3200.0);
            for (sum, v) in sums.iter_mut().zip([bass, voice - under, x - voice]) {
                *sum += v * v;
            }
        }
        self.since += time;
        for (i, sum) in sums.into_iter().enumerate() {
            let strong = (sum / piece.len().max(1) as f32).sqrt();
            self.most[i] = (self.most[i] * (-time / FORGET).exp()).max(strong).max(QUIET);
            let now = if strong > QUIET * 0.5 { (strong / self.most[i]).powf(0.8) } else { 0.0 };
            self.bands[i] = (self.bands[i] * (-time / FALL).exp()).max(now);
            if i == 0 && !piece.is_empty() {
                if now > 0.45 && now > self.usual * 1.35 && now > self.rest + 0.25 && self.since > 0.22 {
                    self.beats += 1;
                    (self.since, self.rest) = (0.0, now);
                }
                self.rest = self.rest.min(now);
                self.usual += (now - self.usual) * (1.0 - (-time / 0.9).exp());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PIECE: usize = RATE as usize / 100;

    fn play(ear: &mut Ear, seconds: f32, sound: impl Fn(f32) -> f32) {
        for n in 0..(seconds * 100.0) as usize {
            let piece: Vec<f32> = (0..PIECE).map(|i| sound((n * PIECE + i) as f32 / RATE as f32)).collect();
            ear.hear(&piece, 0.01);
        }
    }

    fn tone(hertz: f32) -> impl Fn(f32) -> f32 {
        move |t| (t * hertz * std::f32::consts::TAU).sin() * 0.3
    }

    #[test]
    fn each_band_has_its_sounds() {
        // The three together first, so that all of them know what is loud
        for (i, hertz) in [55.0, 1000.0, 11000.0].into_iter().enumerate() {
            let mut ear = Ear::default();
            play(&mut ear, 1.0, |t| tone(55.0)(t) + tone(1000.0)(t) + tone(11000.0)(t));
            play(&mut ear, 1.0, tone(hertz));
            assert!(ear.bands[i] > 0.7, "{hertz}: {:?}", ear.bands);
            assert!((0..3).filter(|o| *o != i).all(|o| ear.bands[o] < 0.5), "{hertz}: {:?}", ear.bands);
        }
    }

    #[test]
    fn it_tells_which_part_stands_out() {
        let mut ear = Ear::default();
        for (n, hertz) in [(3, 2800.0), (0, 50.0), (4, 11000.0), (1, 220.0), (2, 800.0), (0, 50.0)] {
            play(&mut ear, 2.0, tone(hertz));
            assert_eq!(ear.tone, n, "{hertz}: {:?}", ear.fast);
        }
        // Silence changes nothing
        (0..200).for_each(|_| ear.hear(&[], 0.01));
        assert_eq!(ear.tone, 0);
    }

    #[test]
    fn it_counts_the_beats_and_not_a_long_note() {
        let mut ear = Ear::default();
        // Two in a second, as in most of what people dance to
        play(&mut ear, 6.0, |t| tone(60.0)(t) * (-(t % 0.5) * 14.0).exp());
        assert!((10..=13).contains(&ear.beats), "{}", ear.beats);
        let before = ear.beats;
        play(&mut ear, 4.0, tone(60.0));
        assert!(ear.beats - before <= 1, "{}", ear.beats - before);
    }

    #[test]
    fn a_low_song_moves_as_much_and_silence_stops() {
        let mut ear = Ear::default();
        play(&mut ear, 1.0, |t| tone(1000.0)(t) * 0.1);
        assert!(ear.bands[1] > 0.9);
        (0..200).for_each(|_| ear.hear(&[], 0.01));
        assert!(ear.bands.iter().all(|b| *b < 0.01), "{:?}", ear.bands);
        // The noise of a cable is not music
        let mut ear = Ear::default();
        play(&mut ear, 1.0, |t| tone(1000.0)(t) * 0.002);
        assert_eq!((ear.bands, ear.beats), ([0.0; 3], 0));
    }

    /// Hears this computer for some seconds, whatever it plays: `cargo test hears_for_real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn hears_for_real() {
        let pulse = Arc::new(Pulse::default());
        pulse.open();
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(250));
            println!("{:?}", pulse.now());
        }
        pulse.close();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(pulse.now(), Heard::default());
    }
}
