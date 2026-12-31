//! What the computer plays, and the microphone if it is asked for, for `record.rs`.
//!
//! Windows gives nothing while nothing plays, and the clock of each device is a bit different. So
//! each piece goes to the time Windows says it is from, and what nobody filled is silence: the sound
//! never drifts away from the picture.
use std::collections::VecDeque;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::core::Result;

/// Of the file: pairs in a second, for the left and the right
pub const RATE: u32 = 48_000;
/// In the units of Windows, 100 ns
pub const SECOND: i64 = 10_000_000;
/// How long a piece may take to arrive
const LATE: i64 = SECOND * 15 / 100;
/// A piece this near the end of the last one goes right after it, or each would leave a click
const NEAR: i64 = RATE as i64 * 30 / 1000;
/// In a file, at least this much at a time
const PIECE: i64 = 1024;
/// WAVE_FORMAT_IEEE_FLOAT
const FLOAT: u16 = 3;

/// The clock of the sound cards, which is also the one of the picture
pub fn now() -> i64 {
    let (mut at, mut each) = (0, 1);
    unsafe {
        let _ = QueryPerformanceCounter(&mut at);
        let _ = QueryPerformanceFrequency(&mut each);
    }
    (at as i128 * SECOND as i128 / each as i128) as i64
}

/// Sound that waits to be written. Counted in pairs, from the start of the recording
#[derive(Default)]
struct Track {
    start: i64,
    pairs: VecDeque<[f32; 2]>,
}

impl Track {
    fn put(&mut self, at: i64, piece: &[[f32; 2]]) {
        let gap = at - (self.start + self.pairs.len() as i64);
        // Right after the last one, unless it is really from another time
        let skip = if gap.abs() <= NEAR && !self.pairs.is_empty() { 0 } else {
            self.pairs.extend((0..gap.max(0)).map(|_| [0.0; 2]));
            (-gap).max(0) as usize
        };
        self.pairs.extend(piece.iter().skip(skip));
    }

    /// Adds the ones from `start` on to `out`
    fn mix(&mut self, out: &mut [[f32; 2]]) {
        let some = out.len().min(self.pairs.len());
        for (out, pair) in out.iter_mut().zip(self.pairs.drain(..some)) {
            (out[0], out[1]) = (out[0] + pair[0], out[1] + pair[1]);
        }
        self.start += out.len() as i64;
    }
}

struct Source {
    flow: EDataFlow,
    id: String,
    client: IAudioClient,
    capture: IAudioCaptureClient,
    track: Track,
}

/// The device in use, and which one it is. Also for `ears.rs`
pub fn default(all: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<(IMMDevice, String)> {
    unsafe {
        let device = all.GetDefaultAudioEndpoint(flow, eConsole)?;
        let id = device.GetId()?;
        let text = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.0 as _));
        Ok((device, text))
    }
}

fn open(all: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<Source> {
    let (device, id) = default(all, flow)?;
    let format = WAVEFORMATEX { wFormatTag: FLOAT, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
    // Windows makes it what was asked, whatever the device has
    let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | if flow == eRender { AUDCLNT_STREAMFLAGS_LOOPBACK } else { 0 };
    unsafe {
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, SECOND, 0, &format, None)?;
        let capture = client.GetService()?;
        client.Start()?;
        Ok(Source { flow, id, client, capture, track: Track::default() })
    }
}

impl Source {
    /// Takes all that Windows has. An error: the device is gone
    fn pull(&mut self, start: i64) -> Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut from, mut count, mut flags, mut at) = (std::ptr::null_mut(), 0, 0, 0u64);
                self.capture.GetBuffer(&mut from, &mut count, &mut flags, None, Some(&mut at))?;
                let quiet = vec![[0.0f32; 2]; if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 { count as usize } else { 0 }];
                let piece = if quiet.is_empty() && count > 0 { std::slice::from_raw_parts(from as *const [f32; 2], count as usize) } else { &quiet };
                let known = flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 == 0;
                let at = if known { pairs(at as i64 - start) } else { self.track.start + self.track.pairs.len() as i64 };
                self.track.put(at, piece);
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

fn pairs(time: i64) -> i64 {
    time * RATE as i64 / SECOND
}

pub struct Sound {
    all: IMMDeviceEnumerator,
    sources: Vec<Source>,
    /// The time the recording started, in `now`
    start: i64,
    written: i64,
    /// When to see whether the user went to other headphones
    next: i64,
}

impl Sound {
    /// `None` when there is nothing to hear. Also tells whether the microphone was asked for and did
    /// not open
    pub fn new(mic: bool) -> (Option<Sound>, bool) {
        let Ok(all) = (unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) }) else { return (None, mic) };
        let sources: Vec<Source> = [Some(eRender), mic.then_some(eCapture)].into_iter().flatten().filter_map(|flow| open(&all, flow).ok()).collect();
        let deaf = mic && !sources.iter().any(|s| s.flow == eCapture);
        ((!sources.is_empty()).then(|| Sound { all, sources, start: now(), written: 0, next: 0 }), deaf)
    }

    /// From here on it is part of the recording
    pub fn begin(&mut self, start: i64) {
        self.start = start;
    }

    /// The sound since the last time, as the file wants it, and where it starts. `end` is the end of
    /// the recording, when there is nothing else to wait for
    pub fn take(&mut self, end: Option<i64>) -> Option<(i64, Vec<i16>)> {
        let time = now();
        let look = time >= self.next;
        if look {
            self.next = time + SECOND;
        }
        for s in &mut self.sources {
            let gone = s.pull(self.start).is_err();
            if (gone || look) && let Ok((_, id)) = default(&self.all, s.flow) && (gone || id != s.id) && let Ok(mut new) = open(&self.all, s.flow) {
                new.track = std::mem::take(&mut s.track);
                *s = new;
            }
        }
        let to = pairs(end.unwrap_or(time - LATE) - self.start);
        let some = to - self.written;
        if some < if end.is_some() { 1 } else { PIECE } {
            return None;
        }
        let mut out = vec![[0.0f32; 2]; some as usize];
        self.sources.iter_mut().for_each(|s| s.track.mix(&mut out));
        let at = std::mem::replace(&mut self.written, to);
        Some((at, out.iter().flatten().map(|s| (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(t: &mut Track, n: usize) -> Vec<f32> {
        let mut out = vec![[0.0; 2]; n];
        t.mix(&mut out);
        out.iter().map(|p| p[0]).collect()
    }

    #[test]
    fn silence_is_as_long_as_it_was() {
        let mut t = Track::default();
        t.put(3, &[[1.0; 2]; 2]);
        assert_eq!(all(&mut t, 7), [0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0]);
        // Much later, after what was written without it
        t.put(9, &[[2.0; 2]; 1]);
        assert_eq!(all(&mut t, 4), [0.0, 0.0, 2.0, 0.0]);
    }

    #[test]
    fn pieces_that_are_almost_together_have_no_hole() {
        let mut t = Track::default();
        t.put(0, &[[1.0; 2]; 2]);
        t.put(2 + NEAR, &[[2.0; 2]; 1]);
        t.put(1, &[[3.0; 2]; 1]);
        assert_eq!(all(&mut t, 4), [1.0, 1.0, 2.0, 3.0]);
        // But one from another time has
        t.put(4, &[[1.0; 2]; 1]);
        t.put(5 + NEAR + 1, &[[2.0; 2]; 1]);
        assert_eq!(all(&mut t, NEAR as usize + 3).iter().filter(|s| **s == 0.0).count(), NEAR as usize + 1);
    }

    #[test]
    fn what_came_too_late_is_left_out() {
        let mut t = Track::default();
        assert_eq!(all(&mut t, 5), [0.0; 5]);
        t.put(3, &[[1.0; 2], [2.0; 2], [3.0; 2]]);
        assert_eq!(all(&mut t, 2), [3.0, 0.0]);
        // Before the recording
        let mut t = Track::default();
        t.put(-2, &[[1.0; 2], [2.0; 2], [3.0; 2]]);
        assert_eq!(all(&mut t, 1), [3.0]);
    }
}
