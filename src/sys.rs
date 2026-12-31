//! Small questions and orders to Windows.
use std::path::Path;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::System::Com::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, IsPwrHibernateAllowed, SYSTEM_POWER_STATUS, SetSuspendState};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::SystemInformation::{GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::Shell::{ASSOCF_IS_PROTOCOL, ASSOCSTR_EXECUTABLE, AssocQueryStringW, QUNS_RUNNING_D3D_FULL_SCREEN, SHQUERYRBINFO, SHQueryRecycleBinW, SHQueryUserNotificationState, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

pub fn init_com() {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

#[derive(Default)]
pub struct Meter {
    cpu: (u64, u64), // Idle, total
    net: Option<(u64, u64, std::time::Instant)>,
}

impl Meter {
    /// Use of the processor since the last time, 0 to 1
    pub fn cpu(&mut self) -> f32 {
        let (mut idle, mut kernel, mut user) = Default::default();
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_err() {
            return 0.0;
        }
        let n = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
        let now = (n(idle), n(kernel) + n(user)); // The kernel's time includes the idle one
        let (idle, total) = (now.0 - self.cpu.0, now.1 - self.cpu.1);
        self.cpu = now;
        if total == 0 { 0.0 } else { 1.0 - idle as f32 / total as f32 }
    }

    /// Bytes per second since the last time: (down, up)
    pub fn net(&mut self) -> (u64, u64) {
        let (mut down, mut up) = (0, 0);
        unsafe {
            let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
            if GetIfTable2(&mut table).is_err() || table.is_null() {
                return (0, 0);
            }
            let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
            for r in rows {
                // Only real cards: filters and virtual ones repeat the same bytes
                if r.OperStatus == IfOperStatusUp && r.InterfaceAndOperStatusFlags._bitfield & 1 == 1 {
                    down += r.InOctets;
                    up += r.OutOctets;
                }
            }
            FreeMibTable(table as _);
        }
        let now = std::time::Instant::now();
        let old = self.net.replace((down, up, now));
        let Some((d, u, at)) = old else { return (0, 0) };
        let seconds = (now - at).as_secs_f64().max(0.1);
        let rate = |new: u64, old: u64| (new.saturating_sub(old) as f64 / seconds) as u64;
        (rate(down, d), rate(up, u))
    }
}

pub fn memory() -> f32 {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_err() { 0.0 } else { m.dwMemoryLoad as f32 / 100.0 }
}

/// Bytes: in use, and all there are
pub fn ram() -> (u64, u64) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let _ = unsafe { GlobalMemoryStatusEx(&mut m) };
    (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys)
}

pub fn battery() -> Option<(u32, bool)> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    let none = s.BatteryFlag & 128 != 0 || s.BatteryFlag == 255 || s.BatteryLifePercent > 100;
    (!none).then_some((s.BatteryLifePercent as u32, s.ACLineStatus == 1))
}

fn endpoint() -> windows::core::Result<IAudioEndpointVolume> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
    }
}

pub fn volume() -> Option<(u32, bool)> {
    unsafe {
        let e = endpoint().ok()?;
        Some(((e.GetMasterVolumeLevelScalar().ok()? * 100.0).round() as u32, e.GetMute().ok()?.as_bool()))
    }
}

pub fn set_volume(volume: f32) {
    std::thread::spawn(move || unsafe {
        init_com();
        if let Ok(e) = endpoint() {
            let _ = e.SetMasterVolumeLevelScalar(volume, std::ptr::null());
        }
    });
}

pub fn toggle_mute() {
    std::thread::spawn(|| unsafe {
        init_com();
        if let Ok(e) = endpoint() && let Ok(muted) = e.GetMute() {
            let _ = e.SetMute(!muted.as_bool(), std::ptr::null());
        }
    });
}

/// ("qui 24 dez", "15:42")
pub fn clock() -> (String, String) {
    let t = unsafe { GetLocalTime() };
    (crate::lang::date((t.wDayOfWeek, t.wDay, t.wMonth)), format!("{:02}:{:02}", t.wHour, t.wMinute))
}

/// Year, month and day, from 1
pub fn today() -> (i32, i32, i32) {
    let t = unsafe { GetLocalTime() };
    (t.wYear as i32, t.wMonth as i32, t.wDay as i32)
}

pub fn title(hwnd: HWND) -> String {
    let mut text = [0u16; 300];
    let n = unsafe { GetWindowTextW(hwnd, &mut text) }.max(0) as usize;
    String::from_utf16_lossy(&text[..n])
}

pub fn class(hwnd: HWND) -> String {
    let mut text = [0u16; 128];
    let n = unsafe { GetClassNameW(hwnd, &mut text) }.max(0) as usize;
    String::from_utf16_lossy(&text[..n])
}

/// The windows a taskbar would show. The ones in other workspaces are hidden the same way
/// Windows hides sleeping apps, so `known` tells which hidden ones are real
pub fn windows(known: &dyn Fn(isize) -> bool) -> Vec<isize> {
    unsafe extern "system" fn each(hwnd: HWND, out: LPARAM) -> BOOL {
        unsafe { (*(out.0 as *mut Vec<HWND>)).push(hwnd) };
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
        let me = std::process::id();
        all.retain(|&h| {
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
            if !IsWindowVisible(h).as_bool() || ex & WS_EX_TOOLWINDOW.0 != 0 || (owned && ex & WS_EX_APPWINDOW.0 == 0) || ex & WS_EX_NOACTIVATE.0 != 0 {
                return false;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
            pid != me && GetWindowTextLengthW(h) > 0 && class(h) != "Progman" && (cloaked == 0 || known(h.0 as isize))
        });
    }
    all.into_iter().map(|h| h.0 as isize).collect()
}

/// Puts `low` right under `high`, if it is over it. It doesn't wait for the thread of the windows
pub fn keep_under(low: isize, high: isize) {
    let (low, high) = (HWND(low as _), HWND(high as _));
    unsafe {
        let mut above = GetWindow(high, GW_HWNDPREV);
        // The order can change while it looks, so it doesn't go on forever
        for _ in 0..2000 {
            match above {
                Ok(h) if h == low => {
                    let _ = SetWindowPos(low, high, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS);
                    return;
                }
                Ok(h) if !h.is_invalid() => above = GetWindow(h, GW_HWNDPREV),
                _ => return,
            }
        }
    }
}

pub fn foreground() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// What belongs to Windows itself, and comes and goes over the programs: the desktop, the taskbar, the
/// start menu and Alt+Tab. Some of it covers the whole screen
fn shell(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "XamlExplorerHostIslandWindow" | "MultitaskingViewFrame" | "ForegroundStaging" | "Windows.UI.Core.CoreWindow")
}

/// The corner of the monitor that a window in full screen covers whole
pub fn full_screen(hwnd: isize) -> Option<(i32, i32)> {
    let hwnd = HWND(hwnd as _);
    if hwnd.is_invalid() || shell(&class(hwnd)) {
        return None;
    }
    unsafe {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut r = RECT::default();
        GetWindowRect(hwnd, &mut r).ok()?;
        let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info);
        let m = info.rcMonitor;
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let full = r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
        (full && pid != std::process::id()).then_some((m.left, m.top))
    }
}

/// The monitor of a window, and whether it covers it whole. `None` for what is not a program in use
fn stands(hwnd: isize) -> Option<((i32, i32), bool)> {
    let h = HWND(hwnd as _);
    let (mut pid, mut cloaked) = (0, 0u32);
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        if pid == 0 || pid == std::process::id() || cloaked != 0 || IsIconic(h).as_bool() || shell(&class(h)) {
            return None;
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info);
        Some(((info.rcMonitor.left, info.rcMonitor.top), full_screen(hwnd).is_some()))
    }
}

/// The monitors where something is in full screen: a game goes on there while the other one is
/// used. `windows` goes from the front to the back
pub fn covered(front: isize, windows: &[isize]) -> Vec<(i32, i32)> {
    under(std::iter::once(front).chain(windows.iter().copied()).filter_map(stands))
}

/// The first one of each monitor tells
fn under(all: impl Iterator<Item = ((i32, i32), bool)>) -> Vec<(i32, i32)> {
    let mut first: Vec<((i32, i32), bool)> = vec![];
    for one in all {
        if !first.iter().any(|f| f.0 == one.0) {
            first.push(one);
        }
    }
    first.into_iter().filter(|f| f.1).map(|f| f.0).collect()
}

/// Whether a window is a game that has the whole screen, and wants the whole keyboard too. There is
/// no way to ask, so it is anything that is not known to be a video or a page
pub fn game(hwnd: isize) -> bool {
    if full_screen(hwnd).is_none() {
        return false;
    }
    let h = HWND(hwnd as _);
    unsafe {
        // It has the screen only for itself
        if SHQueryUserNotificationState().is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN) {
            return true;
        }
        // With a title it was us, or its user, who made it that big
        GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0 && !shows(&class(h))
    }
}

/// Browsers and what is made with them, players, slides, the terminal and other computers
fn shows(class: &str) -> bool {
    ["Chrome_WidgetWin", "Mozilla", "mpv", "MediaPlayerClassic", "PotPlayer", "screenClass", "CASCADIA_HOSTING", "TscShellContainer"].iter().any(|c| class.starts_with(c))
}

pub fn focus(hwnd: isize) {
    // Both wait for the program of that window, which may be busy
    std::thread::spawn(move || unsafe {
        let hwnd = HWND(hwnd as _);
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    });
}

pub fn minimize(hwnd: isize) {
    unsafe {
        let _ = ShowWindowAsync(HWND(hwnd as _), SW_MINIMIZE);
    }
}

/// Asks a window to close, like its own button: it may still ask to save something
pub fn close(hwnd: isize) {
    unsafe {
        let _ = PostMessageW(HWND(hwnd as _), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

/// Opens a file, a program, a site or `shell:AppsFolder\...`, like a double click
pub fn open(what: impl Into<String>, args: &str) {
    let (what, args) = (what.into(), HSTRING::from(args));
    // Some take seconds to answer
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let dir = Path::new(&what).parent().filter(|d| d.is_dir()).map(|d| HSTRING::from(d.as_os_str()));
        let dir = dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr()));
        ShellExecuteW(None, w!("open"), &HSTRING::from(&what), &args, dir, SW_SHOWNORMAL);
    });
}

/// Whether there is something in the trash
pub fn trash() -> bool {
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(None, &mut info) }.is_ok() && info.i64NumItems > 0
}

/// The program that opens sites
pub fn browser() -> Option<String> {
    let mut text = [0u16; 1024];
    let mut n = text.len() as u32;
    let found = unsafe { AssocQueryStringW(ASSOCF_IS_PROTOCOL, ASSOCSTR_EXECUTABLE, w!("https"), w!("open"), PWSTR(text.as_mut_ptr()), &mut n) };
    // The length counts the zero at the end
    found.is_ok().then(|| String::from_utf16_lossy(&text[..n.saturating_sub(1) as usize]))
}

pub fn copy(text: &str) {
    use windows::Win32::System::DataExchange::*;
    use windows::Win32::System::Memory::*;
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2) {
            let p = GlobalLock(m) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(units.as_ptr(), p, units.len());
                let _ = GlobalUnlock(m);
                let _ = SetClipboardData(13, HANDLE(m.0)); // 13: Unicode text. Windows owns it from here
            }
        }
        let _ = CloseClipboard();
    }
}

pub fn lock() {
    let _ = unsafe { LockWorkStation() };
}

/// `deep`: writes the memory to the disk and turns off
pub fn suspend(deep: bool) {
    std::thread::spawn(move || unsafe { SetSuspendState(deep, false, false) });
}

pub fn can_hibernate() -> bool {
    unsafe { IsPwrHibernateAllowed() }.as_bool()
}

/// `/s` turns off, `/r` restarts, `/l` logs off
pub fn shutdown(args: &[&str]) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("shutdown").args(args).creation_flags(0x0800_0000).spawn();
}

/// The monitors, the main one first: corner and size
#[cfg(debug_assertions)]
pub fn displays() -> Vec<((i32, i32), (u32, u32))> {
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    unsafe extern "system" fn each(_: HMONITOR, _: HDC, r: *mut RECT, out: LPARAM) -> BOOL {
        unsafe { (*(out.0 as *mut Vec<RECT>)).push(*r) };
        true.into()
    }
    let mut all: Vec<RECT> = vec![];
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut all as *mut _ as isize)) };
    all.sort_by_key(|r| (r.left != 0 || r.top != 0, r.left));
    all.into_iter().map(|r| ((r.left, r.top), ((r.right - r.left) as u32, (r.bottom - r.top) as u32))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The game in a monitor, and the user in another
    #[test]
    fn full_screen_is_of_each_monitor() {
        let (one, two) = ((0, 0), (1920, 0));
        let of = |all: &[((i32, i32), bool)]| under(all.iter().copied());
        assert_eq!(of(&[(one, true)]), [one]);
        assert_eq!(of(&[(two, false), (one, true), (two, false)]), [one]);
        // Something of the same monitor came over it
        assert!(of(&[(one, false), (one, true)]).is_empty());
        assert_eq!(of(&[(two, true), (one, true)]), [two, one]);
    }

    /// With real windows, that are never shown
    #[test]
    fn the_island_goes_back_over_its_bar() {
        let make = || unsafe { CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), w!(""), WS_POPUP, -32000, -32000, 10, 10, None, None, None, None).unwrap() };
        let (island, bar) = (make(), make());
        let over = |a: HWND, b: HWND| std::iter::successors(Some(b), |h| unsafe { GetWindow(*h, GW_HWNDPREV) }.ok().filter(|h| !h.is_invalid())).any(|h| h == a);
        let raise = |h: HWND| unsafe { SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).unwrap() };
        raise(bar);
        assert!(over(bar, island));
        keep_under(bar.0 as isize, island.0 as isize);
        assert!(over(island, bar) && !over(bar, island));
        // Already right: nothing changes
        keep_under(bar.0 as isize, island.0 as isize);
        assert!(over(island, bar));
        unsafe {
            assert!(GetWindowLongW(bar, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0);
            let _ = (DestroyWindow(bar), DestroyWindow(island));
        }
    }

    #[test]
    fn the_start_menu_is_not_full_screen() {
        assert!(shell("Windows.UI.Core.CoreWindow") && shell("MultitaskingViewFrame") && !shell("ApplicationFrameWindow") && !shell("RiotWindowClass"));
    }

    #[test]
    fn videos_are_not_games() {
        assert!(shows("Chrome_WidgetWin_1") && shows("MozillaWindowClass") && shows("mpv"));
        assert!(!shows("RiotWindowClass") && !shows("waApplication Window") && !shows("UnityWndClass"));
    }
}
