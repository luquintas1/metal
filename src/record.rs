//! Metal's own screen recorder, on Alt+Shift+G (`record` in `keys.txt`): what to record is picked on
//! the frozen screen of the screenshots (`shot.rs`), and the same keys stop it. It ends as an MP4 in
//! the Videos, and in the clipboard to be pasted in a conversation.
//!
//! It has to cost nothing beside what is being recorded. The picture never leaves the graphics card
//! (`grab.rs`), whose own encoder makes the video, and there is only a new one when something in the
//! area has changed: a screen where nothing moves takes no work and almost no room in the file.
//! Media Foundation, that comes with Windows, puts it together with the sound (`sound.rs`).
//!
//! Everything only exists while it records, even the libraries of Windows (`build.rs`): some
//! editions of Windows do not have them, and Metal has to open there too.
use crate::grab::{self, Grab};
use crate::hub::{Hub, Snap};
use crate::lang::tr;
use crate::look::*;
use crate::sound::{self, RATE, SECOND, Sound};
use crate::toasts::{Feed, Toast};
use crate::{bar::Bar, shot, sys};
use rune::{Color, El, el, row};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, E_FAIL, HANDLE, RECT};
use windows::Win32::Graphics::Direct3D11::{D3D11_BIND_RENDER_TARGET, D3D11_BIND_VIDEO_ENCODER, ID3D11Texture2D};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::{FOLDERID_Videos, KF_FLAG_CREATE, SHGetKnownFolderPath};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, Result, w};

/// Pictures in a second, at most
const FAST: u32 = 60;
/// How long each one is, in the units of Windows
const TICK: i64 = SECOND / FAST as i64;
/// When nothing changes there is still one this often: some players only go to where there is one
const STILL: i64 = SECOND;
/// Pictures that wait for the encoder. If it can't keep up some are left out, and memory does not grow
const WAITING: u32 = 8;
/// How long until it hears that it has to stop, in milliseconds
const HEARS: u32 = 50;
/// Of the sound, in bytes per second: 160 kbit
const SOUND: u32 = 20_000;

pub const RED: u32 = 0xff4d4d;

// ---- The one that is being made ----

struct Running {
    /// `None` until the first picture is taken: opening the encoder takes a moment
    since: Option<Instant>,
    area: RECT,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

static NOW: Mutex<Option<Running>> = Mutex::new(None);
/// The last one, for the click on its notification
static LAST: Mutex<Option<(u32, PathBuf)>> = Mutex::new(None);
static HUB: OnceLock<Arc<Hub>> = OnceLock::new();

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Who shows that it is recording
pub fn follow(hub: Arc<Hub>) {
    let _ = HUB.set(hub);
}

pub fn on() -> bool {
    lock(&NOW).is_some()
}

/// How long the one of now is. `None` when there is none, or it is still opening: who sees that it
/// records has to be able to trust it
pub fn seconds() -> Option<u64> {
    lock(&NOW).as_ref().and_then(|r| r.since).map(|since| since.elapsed().as_secs())
}

pub fn area() -> Option<RECT> {
    lock(&NOW).as_ref().filter(|r| r.since.is_some()).map(|r| r.area)
}

fn changed() {
    shot::recording();
    if let Some(hub) = HUB.get() {
        hub.restyle();
    }
}

/// It goes on for a moment, to write the end of the file
pub fn stop() {
    if let Some(r) = lock(&NOW).as_ref() {
        r.stop.store(true, Ordering::Relaxed);
    }
}

/// Before Metal closes: without its end the file is lost
pub fn finish() {
    stop();
    let thread = lock(&NOW).as_mut().and_then(|r| r.thread.take());
    let start = Instant::now();
    while thread.as_ref().is_some_and(|t| !t.is_finished()) && start.elapsed() < Duration::from_secs(8) {
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn says(title: String, body: &str) -> Toast {
    Toast { id: shot::new_id(), app: String::new(), name: tr("Gravação da tela", "Screen recording").into(), title, body: body.into(), ..Default::default() }
}

/// Records this part of the screen until `stop`. `mic`: with the microphone too
pub fn start(area: RECT, mic: bool, feed: Arc<Feed>) {
    let mut now = lock(&NOW);
    if now.is_some() {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let hears = stop.clone();
    let thread = std::thread::spawn(move || {
        let made = path().ok_or(E_FAIL.into()).and_then(|path| {
            let deaf = || feed.show(says(tr("Gravando sem o microfone", "Recording without the microphone").into(), tr("O Windows não deixou abrir", "Windows didn't let it open")), Instant::now());
            let begun = || {
                if let Some(r) = lock(&NOW).as_mut() {
                    r.since = Some(Instant::now());
                }
                changed();
            };
            record(area, mic, &path, &hears, deaf, begun).map(|end| (path, end))
        });
        *lock(&NOW) = None;
        match made {
            Ok((path, end)) => {
                let toast = says(tr!("{} gravados", "{} recorded", clock(end.long.as_secs())), if end.whole {
                    tr("Salvo em Vídeos e copiado. Clique para ver", "Saved in Videos and copied. Click to watch")
                } else {
                    tr("A tela mudou, e parou aqui. Clique para ver", "The screen changed, and it stopped here. Click to watch")
                });
                *lock(&LAST) = Some((toast.id, path.clone()));
                shot::copy_file(path);
                feed.show(toast, Instant::now());
            }
            Err(e) => feed.show(says(tr("Não deu para gravar", "Couldn't record").into(), &e.message()), Instant::now()),
        }
        changed();
    });
    *now = Some(Running { since: None, area, stop, thread: Some(thread) });
    drop(now);
    changed();
}

/// The click on its notification. False if it is of another one
pub fn open(id: u32) -> bool {
    let path = lock(&LAST).as_ref().filter(|l| l.0 == id).map(|l| l.1.clone());
    if let Some(path) = &path {
        sys::open(path.to_string_lossy(), "");
    }
    path.is_some()
}

fn clock(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// For the pictures: one that goes on for a while
#[cfg(debug_assertions)]
pub fn pretend(hub: &Hub) {
    let since = Instant::now().checked_sub(Duration::from_secs(83));
    *lock(&NOW) = Some(Running { since, area: RECT::default(), stop: Arc::default(), thread: None });
    hub.restyle();
}

/// In the bar while it records. A click stops it
pub fn sign(x: &Snap) -> Option<El> {
    let time = clock(x.recording?);
    Some(pops(row().key("recording").role("button").label(tr!("Gravando há {time}. Parar", "Recording for {time}. Stop")).h(22.0).px(9.0).gap(7.0).radius(radius() * 0.5).center_y().fill(raised()).hover_fill(hover())
        .on_press(|_: &mut Bar| stop())
        .child(el().size(8.0, 8.0).radius(4.0).fill(Color::srgb(RED)))
        .child(t(time, BODY, ink()).min_w(30.0 * zoom()))))
}

// ---- The file ----

/// A new one, in the Videos wherever the user has put them
fn path() -> Option<PathBuf> {
    let videos = unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Videos, KF_FLAG_CREATE, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as _));
        PathBuf::from(text?)
    };
    let folder = videos.join(tr("Gravações de tela", "Screen Recordings"));
    std::fs::create_dir_all(&folder).ok()?;
    let t = unsafe { GetLocalTime() };
    let name = tr!("Gravação {}-{:02}-{:02} {:02}{:02}{:02}", "Recording {}-{:02}-{:02} {:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    (1..100).map(|n| folder.join(if n == 1 { format!("{name}.mp4") } else { format!("{name} ({n}).mp4") })).find(|p| !p.exists())
}

/// They come with Windows, but not with the editions without media
fn has_media() -> bool {
    [w!("mfplat.dll"), w!("mfreadwrite.dll"), w!("d3d11.dll"), w!("d3dcompiler_47.dll")].iter().all(|name| unsafe { LoadLibraryExW(*name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_ok())
}

/// Media Foundation, for as long as this exists
struct Media;

impl Media {
    fn new() -> Result<Media> {
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL)? };
        Ok(Media)
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        let _ = unsafe { MFShutdown() };
    }
}

fn attributes() -> Result<IMFAttributes> {
    let mut out = None;
    unsafe { MFCreateAttributes(&mut out, 8)? };
    out.ok_or(E_FAIL.into())
}

fn kind(major: GUID, sub: GUID, numbers: &[(GUID, u32)], pairs: &[(GUID, u32, u32)]) -> Result<IMFMediaType> {
    unsafe {
        let out = MFCreateMediaType()?;
        out.SetGUID(&MF_MT_MAJOR_TYPE, &major)?;
        out.SetGUID(&MF_MT_SUBTYPE, &sub)?;
        for (what, n) in numbers {
            out.SetUINT32(what, *n)?;
        }
        for (what, a, b) in pairs {
            out.SetUINT64(what, (*a as u64) << 32 | *b as u64)?;
        }
        Ok(out)
    }
}

struct Film {
    writer: IMFSinkWriter,
    /// The pictures go around: each comes back when the encoder is done with it
    pool: IMFVideoSampleAllocatorEx,
    video: u32,
    audio: Option<u32>,
}

impl Film {
    fn new(path: &Path, grab: &Grab, (wide, tall): (u32, u32), sound: bool) -> Result<Film> {
        unsafe {
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager: IMFDXGIDeviceManager = manager.ok_or(E_FAIL)?;
            manager.ResetDevice(&grab.device, token)?;
            let how = attributes()?;
            how.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            how.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &manager)?;
            // Or it waits for the sound before it takes a picture. `WAITING` is what keeps it small
            how.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, &how)?;

            let colors = [
                (MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32), (MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32), (MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32),
                (MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32), (MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32),
            ];
            let sizes = [(MF_MT_FRAME_SIZE, wide, tall), (MF_MT_FRAME_RATE, FAST, 1), (MF_MT_PIXEL_ASPECT_RATIO, 1, 1)];
            // Enough for everything moving at the same time. It only uses what it needs
            let most = (wide as u64 * tall as u64 * FAST as u64 / 8).clamp(2_000_000, 50_000_000) as u32;
            let coded = [colors.as_slice(), &[(MF_MT_AVG_BITRATE, most), (MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32), (MF_MT_MAX_KEYFRAME_SPACING, 2 * FAST)]].concat();
            let video = writer.AddStream(&kind(MFMediaType_Video, MFVideoFormat_H264, &coded, &sizes)?)?;
            let raw = kind(MFMediaType_Video, MFVideoFormat_NV12, &colors, &sizes)?;
            // The same quality all the time, instead of the same size. Not every encoder knows how
            let quality = attributes()?;
            quality.SetUINT32(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_Quality.0 as u32)?;
            quality.SetUINT32(&CODECAPI_AVEncCommonQuality, QUALITY)?;
            writer.SetInputMediaType(video, &raw, &quality).or_else(|_| writer.SetInputMediaType(video, &raw, None))?;

            let mut audio = None;
            if sound {
                let same = [(MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE), (MF_MT_AUDIO_NUM_CHANNELS, 2), (MF_MT_AUDIO_BITS_PER_SAMPLE, 16)];
                let coded = [same.as_slice(), &[(MF_MT_AUDIO_AVG_BYTES_PER_SECOND, SOUND)]].concat();
                let raw = [same.as_slice(), &[(MF_MT_AUDIO_BLOCK_ALIGNMENT, 4), (MF_MT_AUDIO_AVG_BYTES_PER_SECOND, RATE * 4)]].concat();
                let stream = writer.AddStream(&kind(MFMediaType_Audio, MFAudioFormat_AAC, &coded, &[])?)?;
                writer.SetInputMediaType(stream, &kind(MFMediaType_Audio, MFAudioFormat_PCM, &raw, &[])?, None)?;
                audio = Some(stream);
            }

            let mut pool = std::ptr::null_mut();
            MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut pool)?;
            let pool = IMFVideoSampleAllocatorEx::from_raw(pool);
            pool.SetDirectXManager(&manager)?;
            let how = attributes()?;
            how.SetUINT32(&MF_SA_D3D11_BINDFLAGS, (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_VIDEO_ENCODER.0) as u32)?;
            pool.InitializeSampleAllocatorEx(2, WAITING, &how, &raw)?;
            writer.BeginWriting()?;
            Ok(Film { writer, pool, video, audio })
        }
    }

    /// False if the encoder is still busy with all the others
    fn picture(&self, grab: &Grab, at: i64) -> Result<bool> {
        unsafe {
            let sample = match self.pool.AllocateSample() {
                Err(e) if e.code() == MF_E_SAMPLEALLOCATOR_EMPTY => return Ok(false),
                other => other?,
            };
            let buffer = sample.GetBufferByIndex(0)?;
            let on_card: IMFDXGIBuffer = buffer.cast()?;
            let mut texture = std::ptr::null_mut();
            on_card.GetResource(&ID3D11Texture2D::IID, &mut texture)?;
            let texture = ID3D11Texture2D::from_raw(texture);
            grab.give(&texture, on_card.GetSubresourceIndex()?)?;
            // It comes empty, and nothing empty is written
            buffer.SetCurrentLength(buffer.GetMaxLength()?)?;
            sample.SetSampleTime(at)?;
            sample.SetSampleDuration(TICK)?;
            self.writer.WriteSample(self.video, &sample)?;
            Ok(true)
        }
    }

    fn sound(&self, at: i64, sound: &[i16]) -> Result<()> {
        let Some(stream) = self.audio else { return Ok(()) };
        let time = |pairs: i64| pairs * SECOND / RATE as i64;
        unsafe {
            let bytes = size_of_val(sound) as u32;
            let buffer = MFCreateMemoryBuffer(bytes)?;
            let mut to = std::ptr::null_mut();
            buffer.Lock(&mut to, None, None)?;
            std::ptr::copy_nonoverlapping(sound.as_ptr() as *const u8, to, bytes as usize);
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time(at))?;
            sample.SetSampleDuration(time(sound.len() as i64 / 2))?;
            self.writer.WriteSample(stream, &sample)
        }
    }
}

/// From 1 to 100. Letters stay sharp from here on
const QUALITY: u32 = 70;

/// Waits for a time of `sound::now`. The one of `Sleep` comes up to 15 ms late
struct Alarm(HANDLE);

impl Alarm {
    fn new() -> Result<Alarm> {
        unsafe { CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) }.map(Alarm)
    }

    fn wait(&self, until: i64) {
        let left = until - sound::now();
        // Under zero it is from now on
        if left > 0 && unsafe { SetWaitableTimer(self.0, &-left, 0, None, None, false) }.is_ok() {
            unsafe { WaitForSingleObject(self.0, 1000) };
        }
    }
}

impl Drop for Alarm {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// How it ended
struct End {
    long: Duration,
    /// It was the user who stopped it
    whole: bool,
    /// Pictures in the file, and the ones the encoder had no time for
    #[cfg_attr(not(test), allow(dead_code))]
    pictures: (u32, u32),
}

/// Makes the whole file, until `stop`. When something goes wrong in the middle, what there is stays
fn record(area: RECT, mic: bool, path: &Path, stop: &AtomicBool, deaf: impl FnOnce(), begun: impl FnOnce()) -> Result<End> {
    if !has_media() {
        return Err(windows::core::Error::new(E_FAIL, tr("Falta o Media Feature Pack do Windows", "Windows' Media Feature Pack is missing")));
    }
    sys::init_com();
    let _media = Media::new()?;
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        // The computer does not sleep in the middle. It ends with this thread
        SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
        // Until the windows of the choice are really gone from the screen
        let _ = windows::Win32::Graphics::Dwm::DwmFlush();
    }
    let mut grab = Grab::new(area, FAST)?;
    let (mut sound, no_mic) = Sound::new(mic);
    let film = Film::new(path, &grab, grab::video_size(&area), sound.is_some())?;
    if no_mic {
        deaf();
    }
    let done = roll(&film, &mut grab, &mut sound, stop, begun);
    let ended = unsafe { film.writer.Finalize() };
    match (done, ended) {
        (Ok(end), Ok(())) => Ok(end),
        (Err(e), _) | (_, Err(e)) => {
            let _ = std::fs::remove_file(path);
            Err(e)
        }
    }
}

fn roll(film: &Film, grab: &mut Grab, sound: &mut Option<Sound>, stop: &AtomicBool, begun: impl FnOnce()) -> Result<End> {
    let alarm = Alarm::new()?;
    // Windows gives the whole screen at once, unless there is something it does not want to show
    let asked = Instant::now();
    while !grab.look(HEARS)? && asked.elapsed() < Duration::from_secs(1) {}
    let start = sound::now();
    if let Some(s) = sound {
        s.begin(start);
    }
    film.picture(grab, 0)?;
    begun();
    // The last picture that was written, counted in ticks, and whether there is a newer one to write
    let (mut last, mut fresh, mut pictures) = (0, false, (1, 0));
    let mut whole = true;
    while !stop.load(Ordering::Relaxed) {
        // Never two in the same tick, however fast the monitor is
        alarm.wait(start + (last + 1) * TICK);
        let wait = if fresh { 1 } else { HEARS };
        match grab.look(wait) {
            Ok(new) => fresh |= new,
            Err(e) => {
                // What there is of it is still good
                whole = false;
                if last == 0 {
                    return Err(e);
                }
                break;
            }
        }
        let now = (sound::now() - start) / TICK;
        if now > last && (fresh || (now - last) * TICK >= STILL) {
            if film.picture(grab, now * TICK)? {
                (last, fresh) = (now, false);
                pictures.0 += 1;
            } else {
                fresh = true;
                pictures.1 += 1;
            }
        }
        if let Some((at, piece)) = sound.as_mut().and_then(|s| s.take(None)) {
            film.sound(at, &piece)?;
        }
    }
    // The last one goes until the end, or the video would be shorter than the sound
    let end = (sound::now() - start) / TICK;
    if end > last && whole && film.picture(grab, end * TICK)? {
        pictures.0 += 1;
    }
    if let Some((at, piece)) = sound.as_mut().and_then(|s| s.take(Some(start + (end + 1) * TICK))) {
        film.sound(at, &piece)?;
    }
    Ok(End { long: Duration::from_nanos((end + 1) as u64 * TICK as u64 * 100), whole, pictures })
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{COLORREF, FILETIME};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
    use windows::Win32::UI::WindowsAndMessaging::*;

    #[test]
    fn the_clock_of_the_bar() {
        assert_eq!([0, 9, 75, 3600, 36_061].map(clock), ["0:00", "0:09", "1:15", "1:00:00", "10:01:01"]);
    }

    /// What is in a file: when each picture is, how long the sound is, the loudest of it, and the
    /// pixels in the middle of a picture
    fn read(path: &Path, picture: usize) -> Result<(Vec<i64>, i64, i16, [u8; 3])> {
        const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
        let (mut times, mut long, mut loud, mut color) = (vec![], 0, 0, [0; 3]);
        unsafe {
            let how = attributes()?;
            how.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), &how)?;
            reader.SetCurrentMediaType(VIDEO, None, &kind(MFMediaType_Video, MFVideoFormat_RGB32, &[], &[])?)?;
            let hears = reader.SetCurrentMediaType(AUDIO, None, &kind(MFMediaType_Audio, MFAudioFormat_PCM, &[(MF_MT_AUDIO_BITS_PER_SAMPLE, 16)], &[])?).is_ok();
            let size = reader.GetCurrentMediaType(VIDEO)?.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (wide, tall) = ((size >> 32) as usize, size as u32 as usize);
            for stream in [Some(VIDEO), hears.then_some(AUDIO)].into_iter().flatten() {
                loop {
                    let (mut flags, mut at, mut sample) = (0, 0, None);
                    reader.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample))?;
                    if let Some(sample) = sample {
                        let buffer = sample.ConvertToContiguousBuffer()?;
                        let (mut from, mut bytes) = (std::ptr::null_mut(), 0);
                        buffer.Lock(&mut from, None, Some(&mut bytes))?;
                        if stream == VIDEO {
                            if times.len() == picture {
                                let p = std::slice::from_raw_parts(from.add((tall / 2 * wide + wide / 4) * 4), 4);
                                color = [p[2], p[1], p[0]];
                                dump(path, wide, tall, std::slice::from_raw_parts(from, wide * tall * 4));
                            }
                            times.push(at);
                        } else {
                            long = at + sample.GetSampleDuration()?;
                            loud = std::slice::from_raw_parts(from as *const i16, bytes as usize / 2).iter().map(|s| s.saturating_abs()).max().unwrap_or(0).max(loud);
                        }
                        buffer.Unlock()?;
                    }
                    if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                        break;
                    }
                }
            }
        }
        Ok((times, long, loud, color))
    }

    /// The picture beside the file, to be looked at
    fn dump(path: &Path, wide: usize, tall: usize, px: &[u8]) {
        let header = BITMAPINFOHEADER { biSize: 40, biWidth: wide as i32, biHeight: -(tall as i32), biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut out = b"BM\0\0\0\0\0\0\0\0\x36\0\0\0".to_vec();
        out.extend(unsafe { std::slice::from_raw_parts(&header as *const _ as *const u8, 40) });
        out.extend(px);
        let _ = std::fs::write(path.with_extension("bmp"), out);
    }

    /// How long this program has used the processor
    fn used() -> f64 {
        let mut t = [FILETIME::default(); 4];
        let [a, b, kernel, user] = &mut t;
        let _ = unsafe { GetProcessTimes(GetCurrentProcess(), a, b, kernel, user) };
        [t[2], t[3]].iter().map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7).sum()
    }

    /// From the choice to the notification, with a file in the Videos that it takes out again. The
    /// clipboard is not touched: `cargo test from_start_to_end -- --ignored`
    #[test]
    #[ignore]
    fn from_start_to_end() {
        sys::init_com();
        let _media = Media::new().unwrap();
        let feed = Arc::new(Feed::default());
        let until = |what: &str, done: &dyn Fn() -> bool| {
            let start = Instant::now();
            while !done() {
                assert!(start.elapsed() < Duration::from_secs(10), "{what}");
                std::thread::sleep(Duration::from_millis(5));
            }
            println!("{what}: {} ms", start.elapsed().as_millis());
        };
        let area = RECT { left: 100, top: 100, right: 500, bottom: 400 };
        start(area, false, feed.clone());
        assert!(on() && seconds().is_none(), "it says that it records before it does");
        until("the first picture", &|| seconds().is_some());
        assert_eq!(super::area(), Some(area));
        // Another one does not start over it
        start(RECT::default(), false, feed.clone());
        std::thread::sleep(Duration::from_millis(1200));
        stop();
        until("the end of the file", &|| !on() && lock(&LAST).is_some());
        let (id, path) = lock(&LAST).clone().unwrap();
        let read = read(&path, 0);
        std::fs::remove_file(&path).unwrap();
        let _ = std::fs::remove_file(path.with_extension("bmp"));
        assert!(read.unwrap().0.len() > 1);
        until("the notification", &|| feed.has(id));
        assert!(!open(id + 1));
    }

    /// Records a small window of its own for some seconds, with something that moves in it and then
    /// with nothing, and the whole monitor, and reads the files again. Takes all of them out, unless
    /// `METAL_OUT` says where they stay: `cargo test records_for_real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn records_for_real() {
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let kept = std::env::var_os("METAL_OUT").map(PathBuf::from);
        let folder = kept.clone().unwrap_or_else(|| std::env::temp_dir().join(format!("metal-record-{}", std::process::id())));
        std::fs::create_dir_all(&folder).unwrap();
        let area = RECT { left: 200, top: 200, right: 840, bottom: 560 };
        let (moves, over) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicBool::new(false)));
        let (m, o) = (moves.clone(), over.clone());
        let painter = std::thread::spawn(move || unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let how = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
            let hwnd = CreateWindowExW(how, w!("Static"), None, WS_POPUP | WS_VISIBLE, area.left, area.top, 640, 360, None, None, None, None).unwrap();
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            let (red, blue, white) = (CreateSolidBrush(COLORREF(0x2020e0)), CreateSolidBrush(COLORREF(0xc04020)), CreateSolidBrush(COLORREF(0xffffff)));
            let mut n = 0;
            let mut message = MSG::default();
            while !o.load(Ordering::Relaxed) {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
                if m.load(Ordering::Relaxed) || n < 3 {
                    let dc = GetDC(hwnd);
                    let at = 320 + n * 3 % 280;
                    FillRect(dc, &RECT { left: 0, top: 0, right: 320, bottom: 360 }, red);
                    FillRect(dc, &RECT { left: 320, top: 0, right: at, bottom: 360 }, blue);
                    FillRect(dc, &RECT { left: at + 40, top: 0, right: 640, bottom: 360 }, blue);
                    FillRect(dc, &RECT { left: at, top: 0, right: at + 40, bottom: 360 }, white);
                    ReleaseDC(hwnd, dc);
                    n += 1;
                }
                let _ = windows::Win32::Graphics::Dwm::DwmFlush();
            }
            let _ = DestroyWindow(hwnd);
        });
        std::thread::sleep(Duration::from_millis(300));
        let whole = RECT { left: 0, top: 0, right: unsafe { GetSystemMetrics(SM_CXSCREEN) } & !1, bottom: unsafe { GetSystemMetrics(SM_CYSCREEN) } & !1 };
        sys::init_com();
        for (name, area, moving) in [("moving", area, true), ("still", area, false), ("monitor", whole, true)] {
            moves.store(moving, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(300));
            let path = folder.join(format!("{name}.mp4"));
            let stop = Arc::new(AtomicBool::new(false));
            let later = stop.clone();
            let before = used();
            let start = Instant::now();
            let timer = std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(5)); later.store(true, Ordering::Relaxed) });
            let end = record(area, false, &path, &stop, || {}, || {}).unwrap();
            let (all, cpu) = (start.elapsed().as_secs_f64(), used() - before);
            timer.join().unwrap();
            let _media = Media::new().unwrap();
            let (times, sound, loud, color) = read(&path, if moving { 30 } else { 0 }).unwrap();
            let long = end.long.as_secs_f64();
            println!("{name:8} {long:.2} s in {all:.2} s, {} pictures and {} left out, {} KB, sound {:.2} s up to {loud}, {:.1}% of one processor, color {color:?}",
                end.pictures.0, end.pictures.1, std::fs::metadata(&path).unwrap().len() / 1024, sound as f64 / SECOND as f64, cpu / all * 100.0);
            assert_eq!(times.len(), end.pictures.0 as usize);
            assert!(times.windows(2).all(|t| t[0] < t[1]), "{times:?}");
            assert!((times[times.len() - 1] as f64 / SECOND as f64 - long).abs() < 0.1);
            assert!(sound == 0 || (sound as f64 / SECOND as f64 - long).abs() < 0.1);
            if area.right == 840 {
                assert!(color.iter().zip([0xe0, 0x20, 0x20]).all(|(a, b): (&u8, i32)| (*a as i32 - b).abs() < 10), "{color:?}");
                assert!(if moving { times.len() > 200 } else { times.len() < 40 }, "{}", times.len());
            }
        }
        over.store(true, Ordering::Relaxed);
        painter.join().unwrap();
        if kept.is_none() {
            std::fs::remove_dir_all(&folder).unwrap();
        }
    }
}
