//! The volume of the computer and of each program. Windows answers slowly, so another thread asks
//! it, and only while the mixer is open.
use crate::lang::tr;
use crate::sys;
use rune::Waker;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, S_OK};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, STGM_READ};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::core::{GUID, HSTRING, Interface, PWSTR};

/// The key of the whole computer
pub const ALL: &str = "";
const SYSTEM: &str = "system";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub key: String, // The path of the program, in lowercase
    pub name: String,
    pub icon: String,
    pub volume: f32, // 0 to 1
    pub muted: bool,
}

enum Ask {
    Volume(String, f32),
    Mute(String, bool),
}

#[derive(Default)]
pub struct Mixer {
    lines: Mutex<Vec<Line>>,
    version: AtomicU64,
    waker: OnceLock<Waker>,
    /// While it is open. Without it the thread ends
    ask: Mutex<Option<Sender<Ask>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Mixer {
    pub fn listen(&self, waker: Waker) {
        let _ = self.waker.set(waker);
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    pub fn lines(&self) -> Vec<Line> {
        lock(&self.lines).clone()
    }

    #[cfg(any(test, debug_assertions))]
    pub fn pretend(&self) {
        let line = |key: &str, name: &str, volume, muted| Line { key: key.into(), name: name.into(), volume, muted, ..Default::default() };
        self.publish(vec![line(ALL, tr("Alto-falantes (Realtek Audio)", "Speakers (Realtek Audio)"), 0.4, false), line("a", "Firefox", 0.8, false), line("b", "Discord", 0.55, true), line("c", "mpv", 1.0, false), line(SYSTEM, tr("Sons do sistema", "System sounds"), 0.0, false)]);
    }

    fn publish(&self, lines: Vec<Line>) {
        if std::mem::replace(&mut *lock(&self.lines), lines.clone()) != lines {
            self.version.fetch_add(1, Ordering::Release);
            if let Some(wake) = self.waker.get() {
                wake();
            }
        }
    }

    pub fn open(self: &std::sync::Arc<Self>) {
        let mut ask = lock(&self.ask);
        if ask.is_none() {
            let (send, asked) = channel();
            *ask = Some(send);
            let me = self.clone();
            std::thread::spawn(move || me.serve(asked));
        }
    }

    pub fn close(&self) {
        *lock(&self.ask) = None;
    }

    /// Shows at once, and Windows gets to know it right after
    pub fn set_volume(&self, key: &str, volume: f32) {
        let volume = volume.clamp(0.0, 1.0);
        for l in lock(&self.lines).iter_mut().filter(|l| l.key == key) {
            l.volume = volume;
        }
        self.tell(Ask::Volume(key.into(), volume));
    }

    pub fn toggle_mute(&self, key: &str) {
        let mut muted = false;
        for l in lock(&self.lines).iter_mut().filter(|l| l.key == key) {
            l.muted = !l.muted;
            muted = l.muted;
        }
        self.tell(Ask::Mute(key.into(), muted));
    }

    fn tell(&self, what: Ask) {
        if let Some(ask) = lock(&self.ask).as_ref() {
            let _ = ask.send(what);
        }
    }

    fn serve(&self, asked: Receiver<Ask>) {
        sys::init_com();
        let mut names = HashMap::new();
        self.publish(read(&mut names));
        loop {
            match asked.recv_timeout(Duration::from_millis(500)) {
                Ok(first) => {
                    // A drag asks for many volumes at once, and only the last one matters
                    let (mut volumes, mut mutes) = (HashMap::new(), HashMap::new());
                    for ask in std::iter::once(first).chain(asked.try_iter()) {
                        match ask {
                            Ask::Volume(key, v) => drop(volumes.insert(key, v)),
                            Ask::Mute(key, on) => drop(mutes.insert(key, on)),
                        }
                    }
                    let _ = apply(&volumes, &mutes);
                }
                // Not right after a change, or a drag would jump back to what Windows had before
                Err(RecvTimeoutError::Timeout) => self.publish(read(&mut names)),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

fn device() -> windows::core::Result<IMMDevice> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.GetDefaultAudioEndpoint(eRender, eMultimedia)
    }
}

/// Each program that has sound: its key, its path and its volume. A program can have several
fn sessions(device: &IMMDevice) -> windows::core::Result<Vec<(String, String, ISimpleAudioVolume)>> {
    let mut out = vec![];
    // Who only hears, for the big mixer and the captions, is there as if it played
    let me = std::env::current_exe().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default();
    unsafe {
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let all = manager.GetSessionEnumerator()?;
        for i in 0..all.GetCount()? {
            let Ok(session) = all.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            if session.GetState().is_ok_and(|s| s == AudioSessionStateExpired) {
                continue;
            }
            let path = if session.IsSystemSoundsSession() == S_OK { SYSTEM.into() } else { session.GetProcessId().map(path_of).unwrap_or_default() };
            if let (false, Ok(volume)) = (path.is_empty() || path.to_lowercase() == me, session.cast()) {
                out.push((path.to_lowercase(), path, volume));
            }
        }
    }
    Ok(out)
}

/// How loud each program is right now, for who asks many times in a second (`pulse.rs`)
pub fn meters() -> Vec<(String, IAudioMeterInformation)> {
    let all = device().and_then(|d| sessions(&d)).unwrap_or_default();
    all.into_iter().filter_map(|(key, _, volume)| Some((key, volume.cast().ok()?))).collect()
}

pub fn path_of(pid: u32) -> String {
    let (mut path, mut n) = ([0u16; 1024], 1024);
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(process);
        if ok { String::from_utf16_lossy(&path[..n as usize]) } else { String::new() }
    }
}

fn read(names: &mut HashMap<String, String>) -> Vec<Line> {
    let mut out = vec![];
    let Ok(device) = device() else { return out };
    unsafe {
        if let Ok(all) = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
            out.push(Line {
                key: ALL.into(), name: device_name(&device).unwrap_or_else(|| tr("Volume geral", "Main volume").into()), icon: String::new(),
                volume: all.GetMasterVolumeLevelScalar().unwrap_or_default(), muted: all.GetMute().is_ok_and(|m| m.as_bool()),
            });
        }
        let mut programs: Vec<Line> = vec![];
        for (key, path, volume) in sessions(&device).unwrap_or_default() {
            if programs.iter().any(|l| l.key == key) {
                continue;
            }
            let name = if key == SYSTEM { tr("Sons do sistema", "System sounds").into() } else { names.entry(key.clone()).or_insert_with(|| name_of(&path)).clone() };
            let icon = if key == SYSTEM { String::new() } else { format!("file:{path}") };
            programs.push(Line { volume: volume.GetMasterVolume().unwrap_or_default(), muted: volume.GetMute().is_ok_and(|m| m.as_bool()), key, name, icon });
        }
        // Windows changes their order all the time
        programs.sort_by_key(|l| (l.key == SYSTEM, l.name.to_lowercase()));
        out.append(&mut programs);
    }
    out
}

fn apply(volumes: &HashMap<String, f32>, mutes: &HashMap<String, bool>) -> windows::core::Result<()> {
    let device = device()?;
    let nobody = std::ptr::null();
    unsafe {
        let all: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
        if let Some(v) = volumes.get(ALL) {
            all.SetMasterVolumeLevelScalar(*v, nobody)?;
        }
        if let Some(m) = mutes.get(ALL) {
            all.SetMute(*m, nobody)?;
        }
        if volumes.keys().chain(mutes.keys()).any(|k| k != ALL) {
            for (key, _, volume) in sessions(&device)? {
                if let Some(v) = volumes.get(&key) {
                    volume.SetMasterVolume(*v, nobody)?;
                }
                if let Some(m) = mutes.get(&key) {
                    volume.SetMute(*m, nobody)?;
                }
            }
        }
    }
    Ok(())
}

fn device_name(device: &IMMDevice) -> Option<String> {
    // PKEY_Device_FriendlyName
    let key = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
    let name = unsafe { device.OpenPropertyStore(STGM_READ).ok()?.GetValue(&key).ok()? }.to_string();
    (!name.is_empty()).then_some(name)
}

/// What the program calls itself, like "Discord", or else the name of its file
pub fn name_of(path: &str) -> String {
    let stem = || Path::new(path).file_stem().unwrap_or_default().to_string_lossy().into_owned();
    description(path).map(|d| d.trim().to_string()).filter(|d| !d.is_empty()).unwrap_or_else(stem)
}

fn description(path: &str) -> Option<String> {
    let path = HSTRING::from(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, 0, size, data.as_mut_ptr() as _).ok()?;
        let find = |what: &str| {
            let (mut at, mut n) = (std::ptr::null_mut(), 0);
            let ok = VerQueryValueW(data.as_ptr() as _, &HSTRING::from(what), &mut at, &mut n).as_bool();
            (ok && n > 0 && !at.is_null()).then(|| std::slice::from_raw_parts(at as *const u16, n as usize))
        };
        // The languages it has. The length of this one is in bytes, and only the first two words matter
        let language = find(r"\VarFileInfo\Translation")?.get(..2)?;
        let text = find(&format!(r"\StringFileInfo\{:04x}{:04x}\FileDescription", language[0], language[1]))?;
        Some(String::from_utf16_lossy(text).trim_end_matches('\0').to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_have_names() {
        assert!(!name_of(r"C:\Windows\explorer.exe").is_empty());
        assert_eq!(name_of(r"C:\not there\Some Player.exe"), "Some Player");
    }

    /// Needs a computer with sound: cargo test -- --ignored. Changes nothing
    #[test]
    #[ignore]
    fn reads_the_volumes() {
        sys::init_com();
        let lines = read(&mut HashMap::new());
        println!("{lines:#?}");
        assert_eq!(lines[0].key, ALL);
        assert!(lines.iter().all(|l| (0.0..=1.0).contains(&l.volume) && !l.name.is_empty()));
    }
}
