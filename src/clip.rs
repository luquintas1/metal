//! What was copied, in the spotlight: Alt+4 there lists it, and Enter pastes one of them in the window
//! that was in use before. It lives in memory only and never goes to the disk, the pinned ones too.
//! What a password manager copies is left alone, and `/config` turns all of it off.
use crate::lang::tr;
use crate::look::*;
use crate::search::fold;
use crate::worker::SharedIndex;
use crate::{keys, open, settings, sys, tiler};
use rune::{El, Icon, Pixels, SurfaceFit, Waker, el, icon};
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::Compression::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

/// How many there are, and how much memory all of them take. The oldest go first
const MOST: usize = 100;
const ROOM: usize = 64 << 20;
/// Pinned ones never go by themselves, so they get a part of it
const PINS: (usize, usize) = (30, 32 << 20);
/// A longer text, or a list of files, is not kept
const LONG: usize = 4 << 20;
/// An image as it comes, which is not compressed (two 4K monitors fit), and as it is kept
const RAW: usize = 80 << 20;
const PACKED: usize = 24 << 20;
/// How much of a text can be searched
const SEARCHED: usize = 20_000;
/// On the screen, and twice as many pixels for big screens
const PICTURE: (f32, f32) = (96.0, 54.0);
const SMALLER: (usize, usize) = (192, 108);

const TEXT: u32 = 13; // CF_UNICODETEXT
const DIB: u32 = 8;
const DIB5: u32 = 17;
const FILES: u32 = 15; // CF_HDROP

static PIN: Icon = Icon { name: "pin", view: 16.0, body: r#"<path d="M5.5 2h5M6.3 2v4.200L4 9h8L9.700 6.200V2M8 9v5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"# };

// ---- What is kept ----

pub enum What {
    Text(String),
    /// Their paths, and all of it as Windows has it
    Files(Vec<String>, Vec<u8>),
    Image(Picture),
}

pub struct Picture {
    size: (usize, usize),
    small: Option<Pixels>,
    format: u32,
    pixels: Packed,
    /// The same image, from the programs that also give this one: only here it has transparency
    png: Option<Vec<u8>>,
}

impl What {
    fn text(text: String) -> Option<What> {
        (!text.is_empty() && text.len() <= LONG).then_some(What::Text(text))
    }

    /// The same thing copied again has the same one
    fn mark(&self) -> u64 {
        let mut h = DefaultHasher::new();
        match self {
            What::Text(text) => (TEXT, text).hash(&mut h),
            What::Files(all, _) => (FILES, all).hash(&mut h),
            What::Image(p) => (DIB, p.size, p.pixels.mark).hash(&mut h),
        }
        h.finish()
    }

    fn weight(&self) -> usize {
        match self {
            What::Text(text) => text.len(),
            What::Files(all, raw) => all.iter().map(String::len).sum::<usize>() + raw.len(),
            What::Image(p) => p.pixels.bytes.len() + p.png.as_ref().map_or(0, Vec::len) + SMALLER.0 * SMALLER.1 * 4,
        }
    }

    /// In one line
    fn title(&self) -> String {
        match self {
            What::Text(text) => {
                let mut out = String::new();
                for word in text.split_whitespace() {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.extend(word.chars().take(200));
                    if out.len() > 200 {
                        break;
                    }
                }
                if out.is_empty() { tr("(só espaços)", "(only spaces)").into() } else { out }
            }
            What::Files(all, _) => all.iter().take(12).map(|p| name(p)).collect::<Vec<_>>().join(", "),
            What::Image(p) => tr!("Imagem {} × {}", "Image {} × {}", p.size.0, p.size.1),
        }
    }

    fn about(&self) -> Option<String> {
        match self {
            What::Text(text) => Some(text.trim().lines().count()).filter(|n| *n > 1).map(|n| tr!("{n} linhas", "{n} lines")),
            What::Files(all, _) if all.len() > 1 => Some(tr!("{} arquivos", "{} files", all.len())),
            What::Files(all, _) => all[0].rsplit_once('\\').map(|p| p.0.to_string()),
            What::Image(_) => None,
        }
    }
}

fn name(path: &str) -> &str {
    path.trim_end_matches('\\').rsplit('\\').next().unwrap_or(path)
}

/// One of them. What is heavy is shared
#[derive(Clone)]
pub struct Entry {
    id: u64,
    what: Arc<What>,
    mark: u64,
    weight: usize,
    folded: Arc<str>,
    pub pinned: bool,
    /// The program
    from: String,
    at: Instant,
}

impl Entry {
    /// Not kept: it may be in the other language the next time
    pub fn title(&self) -> String {
        self.what.title()
    }

    /// Where it came from, when, and how much of it there is
    pub fn about(&self) -> String {
        let when = ago(self.at.elapsed());
        [Some(self.from.clone()).filter(|f| !f.is_empty()), Some(when), self.what.about()].into_iter().flatten().collect::<Vec<_>>().join("  ·  ")
    }

    pub fn picture(&self) -> El {
        let (w, h) = PICTURE;
        let out = el().size(w, h).clip_rounded(radius() * 0.4).fill(raised()).center();
        match &*self.what {
            What::Image(Picture { small: Some(small), .. }) => out.child(at_once(el()).size(w, h).pixels_fit(small, SurfaceFit::Fit)),
            What::Image(_) => out.child(t("▦", LARGE, faint())),
            What::Files(all, _) => out.child(t(if all.len() > 1 { "▤▤" } else { "▤" }, LARGE, faint())),
            What::Text(_) => out.child(t("¶", LARGE, faint())),
        }
    }

    fn answers(&self, words: &[String]) -> bool {
        let from = fold(&self.from);
        words.iter().all(|w| self.folded.contains(w) || from.contains(w))
    }
}

fn ago(time: Duration) -> String {
    match time.as_secs() / 60 {
        0 => tr("agora", "now").into(),
        m @ 1..60 => tr!("há {m} min", "{m} min ago"),
        m if m < 24 * 60 => tr!("há {} h", "{} h ago", m / 60),
        m if m < 48 * 60 => tr("há 1 dia", "1 day ago").into(),
        m => tr!("há {} dias", "{} days ago", m / 60 / 24),
    }
}

/// All of them, the newest first
#[derive(Default)]
pub struct Copies {
    all: Mutex<Vec<Entry>>,
    next: AtomicU64,
    version: AtomicU64,
    waker: OnceLock<Waker>,
}

impl Copies {
    pub fn listen(&self, waker: Waker) {
        let _ = self.waker.set(waker);
    }

    /// Grows when there is something new to show
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Entry>> {
        self.all.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn change<T>(&self, f: impl FnOnce(&mut Vec<Entry>) -> T) -> T {
        let out = f(&mut self.lock());
        self.version.fetch_add(1, Ordering::Release);
        if let Some(wake) = self.waker.get() {
            wake();
        }
        out
    }

    /// Copied now. If it is already here it only comes to the top, pinned if it was
    fn keep(&self, what: What, from: String) {
        let mark = what.mark();
        let words = match &what {
            What::Text(text) => fold(&text.chars().take(SEARCHED).collect::<String>()),
            What::Files(all, _) => fold(&all.join("\n").chars().take(SEARCHED).collect::<String>()),
            // Found by either name
            What::Image(p) => format!("imagem image {} × {}", p.size.0, p.size.1),
        };
        let weight = what.weight() + words.len();
        let new = Entry { id: self.next.fetch_add(1, Ordering::Relaxed), what: Arc::new(what), mark, weight, folded: words.into(), pinned: false, from, at: Instant::now() };
        self.change(|all| {
            let new = match all.iter().position(|e| e.mark == mark) {
                Some(i) => Entry { from: new.from, at: new.at, ..all.remove(i) },
                None => new,
            };
            all.insert(0, new);
            trim(all);
        });
    }

    /// It is what Windows has now
    fn raise(&self, id: u64) {
        self.change(|all| if let Some(i) = all.iter().position(|e| e.id == id) {
            let one = all.remove(i);
            all.insert(0, Entry { at: Instant::now(), ..one });
        });
    }

    /// Whether there was room for it among the pinned ones
    fn pin(&self, id: u64) -> bool {
        self.change(|all| {
            let (n, weight) = all.iter().filter(|e| e.pinned).fold((0, 0), |(n, w), e| (n + 1, w + e.weight));
            let Some(e) = all.iter_mut().find(|e| e.id == id) else { return true };
            if !e.pinned && (n >= PINS.0 || weight + e.weight > PINS.1) {
                return false;
            }
            e.pinned = !e.pinned;
            true
        })
    }

    fn remove(&self, id: u64) {
        self.change(|all| all.retain(|e| e.id != id));
    }

    /// The pinned ones stay
    fn clear(&self) {
        self.change(|all| all.retain(|e| e.pinned));
    }

    fn find(&self, typed: &str) -> Vec<Entry> {
        let words: Vec<String> = fold(typed).split_whitespace().map(String::from).collect();
        self.lock().iter().filter(|e| e.answers(&words)).cloned().collect()
    }

    /// Goes to the clipboard, and then to the window `to`. With none, or if it does not come to the
    /// front, it is only copied
    fn paste(self: &Arc<Self>, one: Entry, to: isize) {
        let me = self.clone();
        std::thread::spawn(move || {
            // Without this the window would get what was there before
            if !put(&one.what) {
                return;
            }
            me.raise(one.id);
            if to != 0 && in_front(to) {
                press_paste();
            }
        });
    }

    /// Made up, for the pictures
    #[cfg(debug_assertions)]
    pub fn pretend(&self) {
        let (w, h) = (320usize, 180usize);
        let mut dib: Vec<u8> = [40u32, w as u32, h as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0].iter().flat_map(|n| n.to_le_bytes()).collect();
        for y in 0..h {
            for x in 0..w {
                let hill = 60.0 + 25.0 * (x as f32 / 40.0).sin() + 12.0 * (x as f32 / 17.0).cos();
                dib.extend(if (y as f32) < hill { [70, 90 + (y / 2) as u8, 50, 0] } else { [230 - (y / 3) as u8, 140, 90 + (y / 2) as u8, 0] });
            }
        }
        let text = |s: &str| What::Text(s.into());
        let files = |all: &[&str]| What::Files(all.iter().map(|s| s.to_string()).collect(), vec![]);
        let all = [
            (text(tr("Rua das Laranjeiras, 120, apto 31", "120 Orange Street, apt 31")), "Firefox"),
            (files(&[r"C:\Users\ana\Documentos\orçamento 2027.xlsx"]), tr("Explorador de Arquivos", "File Explorer")),
            (text("SELECT nome, total\r\nFROM pedidos\r\nWHERE total > 100\r\nORDER BY total DESC;"), "DBeaver"),
            (files(&[r"C:\Users\ana\Imagens\praia.jpg", r"C:\Users\ana\Imagens\serra.jpg", r"C:\Users\ana\Imagens\coelho.png"]), tr("Explorador de Arquivos", "File Explorer")),
            (image(DIB, dib, None).unwrap(), tr("Ferramenta de Captura", "Snipping Tool")),
            (text("cargo test -j 3"), "Terminal"),
            (text("https://github.com/luquintas1/metal"), "Firefox"),
        ];
        for (what, from) in all {
            self.keep(what, from.into());
        }
        let ago = |s: u64| Instant::now().checked_sub(Duration::from_secs(s)).unwrap_or_else(Instant::now);
        self.change(|all| for (i, e) in all.iter_mut().enumerate() {
            (e.at, e.pinned) = (ago(i as u64 * i as u64 * 200), i == 3);
        });
    }
}

/// The one that has just come always stays
fn trim(all: &mut Vec<Entry>) {
    let mut weight: usize = all.iter().map(|e| e.weight).sum();
    while all.len() > MOST || weight > ROOM {
        let Some(i) = (1..all.len()).rev().find(|&i| !all[i].pinned) else { return };
        weight -= all.remove(i).weight;
    }
}

// ---- What Windows gives ----

/// Until the end of it, or of what there is
fn text(raw: &[u8]) -> String {
    let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    String::from_utf16_lossy(&units)
}

fn number(raw: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(raw.get(at..at + 4)?.try_into().ok()?))
}

/// `DROPFILES`: where the paths start and whether they are Unicode. Then they come, each with a zero
/// at its end, and one more after the last
fn files(raw: Vec<u8>) -> Option<What> {
    let (start, wide) = (number(&raw, 0)? as usize, number(&raw, 16)? != 0);
    let list = raw.get(start..)?;
    let all: Vec<String> = if wide {
        let units: Vec<u16> = list.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        units.split(|c| *c == 0).take_while(|p| !p.is_empty()).map(String::from_utf16_lossy).collect()
    } else {
        list.split(|c| *c == 0).take_while(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).collect()
    };
    (!all.is_empty()).then_some(What::Files(all, raw))
}

/// How the pixels are in a `BITMAPINFO`. Any program can write one, so none of it is taken for granted
#[derive(Debug, PartialEq)]
struct Shape {
    size: (usize, usize),
    /// The first row is the one at the top
    down: bool,
    bits: usize,
    masks: [u32; 3],
    row: usize,
    start: usize,
    end: usize,
}

impl Shape {
    fn read(raw: &[u8]) -> Option<Shape> {
        let n = |at| number(raw, at);
        let header = n(0)? as usize;
        let (w, h) = (n(4)? as i32, n(8)? as i32);
        let (bits, packing, colors) = ((n(12)? >> 16) as usize, n(16)?, n(32)? as usize);
        let sides = 1..=1 << 16;
        if !(40..=1024).contains(&header) || !sides.contains(&w) || !sides.contains(&h.checked_abs()?) || !matches!(packing, 0 | 3 | 6) || colors > 256 {
            return None;
        }
        let palette = match bits {
            1 | 4 | 8 => if colors == 0 { 1 << bits } else { colors },
            16 | 24 | 32 => colors,
            _ => return None,
        };
        // The short header has them after it, and the longer ones inside
        let after = match packing { 3 if header == 40 => 12, 6 if header == 40 => 16, _ => 0 };
        let masks = match bits {
            _ if packing != 0 => [n(40)?, n(44)?, n(48)?],
            16 => [0x7c00, 0x3e0, 0x1f],
            _ => [0xff0000, 0xff00, 0xff],
        };
        let (w, rows) = (w as usize, h.unsigned_abs() as usize);
        let row = (w * bits).div_ceil(32) * 4;
        let start = header + after + palette * 4;
        let end = start.checked_add(row.checked_mul(rows)?)?;
        (end <= raw.len()).then_some(Shape { size: (w, rows), down: h < 0, bits, masks, row, start, end })
    }

    fn pixel(&self, raw: &[u8], x: usize, y: usize) -> [u32; 3] {
        let y = if self.down { y } else { self.size.1 - 1 - y };
        let (each, mut value) = (self.bits / 8, [0; 4]);
        let at = self.start + y * self.row + x * each;
        value[..each].copy_from_slice(&raw[at..at + each]);
        let value = u32::from_le_bytes(value);
        self.masks.map(|m| {
            let shift = m.trailing_zeros().min(31);
            let most = (m >> shift).max(1) as u64;
            (((value & m) >> shift) as u64 * 255 / most) as u32
        })
    }

    /// A miniature of the whole image. Few pixels are looked at, however big it is
    fn small(&self, raw: &[u8]) -> Option<Pixels> {
        if self.bits < 16 {
            return None;
        }
        let (w, h) = self.size;
        let scale = (SMALLER.0 as f64 / w as f64).min(SMALLER.1 as f64 / h as f64).min(1.0);
        let side = |n: usize| ((n as f64 * scale).round() as usize).max(1);
        let (sw, sh) = (side(w), side(h));
        const EACH: usize = 4;
        let mut out = Vec::with_capacity(sw * sh * 4);
        for y in 0..sh {
            for x in 0..sw {
                let mut sum = [0; 3];
                for i in 0..EACH * EACH {
                    let at = |n: usize, small: usize, all: usize, part: usize| ((n * EACH + part) * all / (small * EACH)).min(all - 1);
                    let p = self.pixel(raw, at(x, sw, w, i % EACH), at(y, sh, h, i / EACH));
                    (0..3).for_each(|c| sum[c] += p[c]);
                }
                out.extend(sum.map(|c| (c / (EACH * EACH) as u32) as u8));
                out.push(255);
            }
        }
        Some(Pixels::from_rgba(sw as u32, sh as u32, out))
    }
}

fn image(format: u32, raw: Vec<u8>, png: Option<Vec<u8>>) -> Option<What> {
    let shape = Shape::read(&raw)?;
    let mut h = DefaultHasher::new();
    // There may be anything after the end
    raw[..shape.end].hash(&mut h);
    let pixels = Packed::new(&raw, h.finish());
    let png = png.filter(|p| p.len() + pixels.bytes.len() <= PACKED);
    (pixels.bytes.len() <= PACKED).then(|| What::Image(Picture { size: shape.size, small: shape.small(&raw), format, pixels, png }))
}

/// Screens are full of the same color, and take many times less memory like this
struct Packed {
    bytes: Vec<u8>,
    /// Before it was packed. The same as `bytes` when that did not help
    size: usize,
    mark: u64,
}

impl Packed {
    fn new(raw: &[u8], mark: u64) -> Packed {
        let pack = || unsafe {
            let mut with = COMPRESSOR_HANDLE::default();
            CreateCompressor(COMPRESS_ALGORITHM_XPRESS_HUFF, None, &mut with).ok()?;
            let (mut out, mut n) = (vec![0u8; raw.len()], 0);
            let done = Compress(with, Some(raw.as_ptr() as _), raw.len(), Some(out.as_mut_ptr() as _), out.len(), &mut n);
            let _ = CloseCompressor(with);
            done.ok()?;
            out.truncate(n);
            out.shrink_to_fit();
            (n < raw.len()).then_some(out)
        };
        Packed { bytes: pack().unwrap_or_else(|| raw.to_vec()), size: raw.len(), mark }
    }

    fn open(&self) -> Option<Vec<u8>> {
        if self.bytes.len() == self.size {
            return Some(self.bytes.clone());
        }
        unsafe {
            let mut with = DECOMPRESSOR_HANDLE::default();
            CreateDecompressor(COMPRESS_ALGORITHM_XPRESS_HUFF, None, &mut with).ok()?;
            let (mut out, mut n) = (vec![0u8; self.size], 0);
            let done = Decompress(with, Some(self.bytes.as_ptr() as _), self.bytes.len(), Some(out.as_mut_ptr() as _), out.len(), Some(&mut n));
            let _ = CloseDecompressor(with);
            (done.is_ok() && n == self.size).then_some(out)
        }
    }
}

/// What password managers say about what they copy. `value` is the number in a format, if it is there
/// and has one
fn secret(there: impl Fn(&str) -> bool, value: impl Fn(&str) -> Option<u32>) -> bool {
    const ALLOWED: &str = "CanIncludeInClipboardHistory";
    there("ExcludeClipboardContentFromMonitorProcessing") || there("Clipboard Viewer Ignore") || there(ALLOWED) && value(ALLOWED).is_none_or(|v| v == 0)
}

// ---- The clipboard ----

/// It is of only one program at a time, and never for long
struct Hold;

impl Hold {
    fn new(window: HWND) -> Option<Hold> {
        for _ in 0..12 {
            if unsafe { OpenClipboard(window) }.is_ok() {
                return Some(Hold);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        None
    }

    fn get(&self, format: u32, most: usize) -> Option<Vec<u8>> {
        unsafe {
            let m = HGLOBAL(GetClipboardData(format).ok()?.0);
            let n = GlobalSize(m);
            if n == 0 || n > most {
                return None;
            }
            let p = GlobalLock(m) as *const u8;
            if p.is_null() {
                return None;
            }
            let out = std::slice::from_raw_parts(p, n).to_vec();
            let _ = GlobalUnlock(m);
            Some(out)
        }
    }

    fn set(&self, format: u32, bytes: &[u8]) -> bool {
        unsafe {
            let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else { return false };
            let p = GlobalLock(m) as *mut u8;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
                let _ = GlobalUnlock(m);
                // Windows owns it from here
                if SetClipboardData(format, HANDLE(m.0)).is_ok() {
                    return true;
                }
            }
            let _ = GlobalFree(m);
            false
        }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

fn format(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }
}

/// What was copied, if it can be kept
fn take(window: HWND) -> Option<What> {
    let c = Hold::new(window)?;
    let there = |name: &str| unsafe { IsClipboardFormatAvailable(format(name)) }.is_ok();
    if secret(there, |name| c.get(format(name), 64).and_then(|raw| number(&raw, 0))) {
        return None;
    }
    let mut formats = vec![];
    let mut next = 0;
    loop {
        next = unsafe { EnumClipboardFormats(next) };
        if next == 0 {
            break;
        }
        formats.push(next);
    }
    if formats.contains(&FILES) {
        return files(c.get(FILES, LONG)?);
    }
    if formats.contains(&TEXT) {
        return What::text(text(&c.get(TEXT, LONG)?));
    }
    // The first one is what the program gave, and Windows makes the other from it
    let own = *formats.iter().find(|f| matches!(**f, DIB | DIB5))?;
    let raw = c.get(own, RAW)?;
    // A screenshot of Metal's only promises it: asking would keep the clipboard from everybody until it is made
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetClipboardOwner().unwrap_or_default(), Some(&mut pid)) };
    let png = Some(format("PNG")).filter(|f| pid != std::process::id() && formats.contains(f)).and_then(|f| c.get(f, PACKED));
    drop(c);
    image(own, raw, png)
}

fn put(what: &What) -> bool {
    let all: Vec<(u32, Vec<u8>)> = match what {
        What::Text(text) => vec![(TEXT, text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect())],
        // To copy them, also when they had been cut
        What::Files(_, raw) => vec![(FILES, raw.clone()), (format("Preferred DropEffect"), 5u32.to_le_bytes().into())],
        What::Image(p) => {
            let Some(raw) = p.pixels.open() else { return false };
            p.png.iter().map(|png| (format("PNG"), png.clone())).chain([(p.format, raw)]).collect()
        }
    };
    // As the owner, or `take` would hear it as something new
    let Some(c) = Hold::new(window()) else { return false };
    if unsafe { EmptyClipboard() }.is_err() {
        return false;
    }
    all.iter().fold(true, |done, (format, bytes)| c.set(*format, bytes) && done)
}

/// Who hears about each copy, and owns what is copied here
static WINDOW: AtomicIsize = AtomicIsize::new(0);
const FOLLOW: u32 = WM_APP + 1;
/// A program may write it in more than one go, or want it for itself again right away
const SETTLE: u32 = 60;

fn window() -> HWND {
    HWND(WINDOW.load(Ordering::Acquire) as _)
}

/// The settings are others. Turned off, it forgets everything
pub fn follow() {
    let window = window();
    if !window.is_invalid() {
        let _ = unsafe { PostMessageW(window, FOLLOW, WPARAM(0), LPARAM(0)) };
    }
}

/// From now on, what is copied is kept
pub fn run(copies: Arc<Copies>, index: SharedIndex) {
    std::thread::spawn(move || unsafe {
        sys::init_com();
        // Its messages come by the queue, so it does not have to be of any special kind
        let Ok(me) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("Metal clipboard"), WINDOW_STYLE(0), 0, 0, 0, 0, HWND_MESSAGE, None, None, None) else { return };
        WINDOW.store(me.0 as isize, Ordering::Release);
        let mut on = false;
        let mut look = |copies: &Copies| {
            let new = settings::now().copies;
            if new != on {
                on = new;
                if on {
                    let _ = AddClipboardFormatListener(me);
                } else {
                    let _ = RemoveClipboardFormatListener(me);
                    copies.change(Vec::clear);
                }
            }
            on
        };
        look(&copies);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            match m.message {
                WM_CLIPBOARDUPDATE => { SetTimer(me, 1, SETTLE, None); }
                WM_TIMER if m.wParam.0 == 1 => {
                    let _ = KillTimer(me, 1);
                    let owner = GetClipboardOwner().unwrap_or_default();
                    if look(&copies) && owner != me && let Some(what) = take(me) {
                        copies.keep(what, program(owner, &index));
                    }
                }
                FOLLOW => { look(&copies); }
                _ => { DispatchMessageW(&m); }
            }
        }
    });
}

/// Who copied it. Some have no window left to tell
fn program(owner: HWND, index: &SharedIndex) -> String {
    if owner.is_invalid() {
        return String::new();
    }
    let (id, exe) = open::owner(owner);
    let index = index.read().unwrap().clone();
    let stem = || std::path::Path::new(&exe).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    open::find(&index.apps, &id, &exe).map_or_else(stem, |app| app.name.clone())
}

// ---- Pasting ----

/// Whether what is pressed here gets to a window. Windows keeps it from the ones of an administrator
fn reaches(to: isize) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(HWND(to as _), Some(&mut pid)) };
    pid != 0 && pid != std::process::id() && !tiler::locked(to)
}

/// Brings it there, while the spotlight goes away
fn in_front(to: isize) -> bool {
    let start = Instant::now();
    while sys::foreground() != to {
        if start.elapsed() > Duration::from_millis(600) {
            return false;
        }
        let _ = unsafe { SetForegroundWindow(HWND(to as _)) };
        std::thread::sleep(Duration::from_millis(10));
    }
    // It has to give the focus to the field inside it
    std::thread::sleep(Duration::from_millis(40));
    sys::foreground() == to
}

/// Ctrl+V, as (key, whether it goes up). Whoever holds other keys would press another shortcut, so they
/// go up first. Alt or Win going up alone would open a menu: `0xe8` is no key, and keeps them from it
fn strokes(held: &[VIRTUAL_KEY]) -> Vec<(VIRTUAL_KEY, bool)> {
    const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xe8);
    let mut out = vec![];
    if !held.is_empty() {
        out.extend([(NOTHING, false), (NOTHING, true)]);
    }
    out.extend(held.iter().map(|k| (*k, true)));
    out.extend([(VK_CONTROL, false), (VK_V, false), (VK_V, true), (VK_CONTROL, true)]);
    out
}

fn press_paste() {
    let down = |k: &VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) as u16 & 0x8000 != 0 };
    let held: Vec<_> = [VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN, VK_LCONTROL, VK_RCONTROL].into_iter().filter(down).collect();
    let one = |(key, up): (VIRTUAL_KEY, bool)| {
        // The ones at the right, and Win, have a mark of their own
        let far = matches!(key, VK_RMENU | VK_RCONTROL | VK_LWIN | VK_RWIN);
        let flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) } | if far { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
        let scan = unsafe { MapVirtualKeyW(key.0 as u32, MAPVK_VK_TO_VSC) } as u16;
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: scan, dwFlags: flags, dwExtraInfo: crate::cast::MINE, ..Default::default() } } }
    };
    // All at once: nothing that is pressed for real gets between them
    let all: Vec<INPUT> = strokes(&held).into_iter().map(one).collect();
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
}

// ---- The keys, while the spotlight is open ----

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    /// Alt+4: to the history, or back
    Switch,
    Up,
    Down,
    Enter,
}

/// Whether the history is on the screen
static INSIDE: AtomicBool = AtomicBool::new(false);

/// The arrows and Enter only for who has not let go of Alt since Alt+4: with it they are shortcuts of the windows
fn meant(mods: u32, key: u32, inside: bool) -> Option<Press> {
    if mods != MOD_ALT.0 {
        return None;
    }
    match VIRTUAL_KEY(key as u16) {
        VK_4 => Some(Press::Switch),
        VK_UP if inside => Some(Press::Up),
        VK_DOWN if inside => Some(Press::Down),
        VK_RETURN if inside => Some(Press::Enter),
        _ => None,
    }
}

/// Alt+4 also goes to a workspace, or wherever the user has put it. This hears it before any shortcut,
/// whoever has it, and only while the spotlight is open: until it is dropped
pub struct Keys(u32);

struct Ear {
    tell: Box<dyn Fn(Press)>,
    /// The key that was taken and did not go up yet
    held: u32,
    leaving: bool,
}

thread_local!(static EAR: RefCell<Option<Ear>> = const { RefCell::new(None) });
const ENOUGH: u32 = WM_APP + 1;

impl Keys {
    fn new(tell: impl Fn(Press) + Send + 'static) -> Option<Keys> {
        let (send, ready) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            EAR.with(|e| *e.borrow_mut() = Some(Ear { tell: Box::new(tell), held: 0, leaving: false }));
            let mut m = MSG::default();
            let _ = PeekMessageW(&mut m, None, WM_USER, WM_USER, PM_NOREMOVE);
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(heard), None, 0);
            let _ = send.send(hook.is_ok().then(|| GetCurrentThreadId()));
            let Ok(hook) = hook else { return };
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                match m.message {
                    // While it is held it would do what it does everywhere else: Alt+Enter opens a terminal
                    ENOUGH if EAR.with(|e| e.borrow_mut().as_mut().is_some_and(|e| { e.leaving = true; e.held != 0 })) => { SetTimer(None, 0, 2000, None); }
                    ENOUGH | WM_TIMER => break,
                    _ => {}
                }
            }
            let _ = UnhookWindowsHookEx(hook);
        });
        ready.recv().ok().flatten().map(Keys)
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.0, ENOUGH, WPARAM(0), LPARAM(0)) };
    }
}

/// Whether the window in front is of Metal: the shortcut is only of the spotlight
fn ours() -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    pid == std::process::id()
}

unsafe extern "system" fn heard(code: i32, what: WPARAM, about: LPARAM) -> LRESULT {
    let pass = || unsafe { CallNextHookEx(None, code, what, about) };
    if code != HC_ACTION as i32 {
        return pass();
    }
    let key = unsafe { (*(about.0 as *const KBDLLHOOKSTRUCT)).vkCode };
    let down = matches!(what.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let (held, leaving) = EAR.with(|e| e.borrow().as_ref().map_or((0, true), |e| (e.held, e.leaving)));
    let hold = |key: u32| EAR.with(|e| if let Some(e) = e.borrow_mut().as_mut() { e.held = key });
    if !down {
        if held != key {
            return pass();
        }
        hold(0);
        crate::cast::hear(what, about);
        if leaving {
            unsafe { PostQuitMessage(0) };
        }
        return LRESULT(1);
    }
    let again = held == key;
    let press = if leaving { None } else { meant(keys::mods(), key, INSIDE.load(Ordering::Relaxed)).filter(|_| ours()) };
    if !again && press.is_none() {
        return pass();
    }
    crate::cast::hear(what, about);
    if let Some(press) = press.filter(|p| !again || matches!(p, Press::Up | Press::Down)) {
        hold(key);
        EAR.with(|e| if let Some(e) = e.borrow().as_ref() { (e.tell)(press) });
        // Nothing is borrowed here: this one comes back to this same function
        keys::not_alone();
    }
    LRESULT(1)
}

// ---- In the spotlight ----

#[derive(Default)]
pub struct Clip {
    pub all: Arc<Copies>,
    /// Whether it is on the screen, in place of the search
    pub open: bool,
    pub shown: Vec<Entry>,
    /// Asks again before it clears everything
    pub sure: bool,
    /// There is no room for one more pinned
    pub full: bool,
    /// The window that was in use before, if it can be pasted into
    to: Option<isize>,
    keys: Option<Keys>,
}

impl Clip {
    pub fn new(all: Arc<Copies>) -> Clip {
        Clip { all, ..Default::default() }
    }

    /// The spotlight is about to open, and the window in use is still in front
    pub fn start(&mut self, tell: impl Fn(Press) + Send + 'static) {
        self.turn(false);
        self.to = Some(sys::foreground()).filter(|to| reaches(*to));
        self.keys = None;
        self.keys = Keys::new(tell);
    }

    pub fn turn(&mut self, on: bool) {
        self.open = on;
        (self.sure, self.full) = (false, false);
        self.shown.clear();
        INSIDE.store(on, Ordering::Relaxed);
    }

    /// The spotlight has closed
    pub fn leave(&mut self) {
        self.turn(false);
        self.keys = None;
    }

    pub fn search(&mut self, typed: &str) {
        (self.sure, self.full) = (false, false);
        self.shown = self.all.find(typed);
    }

    /// There may be others now. Gives where the picked one is
    pub fn again(&mut self, typed: &str, picked: usize) -> usize {
        let old = self.shown.get(picked).map(|e| e.id);
        self.shown = self.all.find(typed);
        self.shown.iter().position(|e| Some(e.id) == old).unwrap_or(picked.min(self.shown.len().saturating_sub(1)))
    }

    /// Whether Enter also pastes, or only copies
    pub fn pastes(&self) -> bool {
        self.to.is_some()
    }

    pub fn paste(&self, i: usize) -> bool {
        let one = self.shown.get(i);
        if let Some(one) = one {
            self.all.paste(one.clone(), self.to.unwrap_or(0));
        }
        one.is_some()
    }

    pub fn pin(&mut self, i: usize) {
        self.sure = false;
        self.full = self.shown.get(i).is_some_and(|e| !self.all.pin(e.id));
    }

    pub fn remove(&mut self, i: usize) {
        (self.sure, self.full) = (false, false);
        if let Some(e) = self.shown.get(i) {
            self.all.remove(e.id);
        }
    }

    /// The first time it only asks
    pub fn clear(&mut self) {
        self.full = false;
        if self.sure {
            self.all.clear();
        }
        self.sure = !self.sure;
    }

    pub fn why(&self, typed: &str) -> &'static str {
        if !settings::now().copies {
            tr("o histórico está desligado: ligue em /config, Geral", "the history is off: turn it on in /config, General")
        } else if typed.trim().is_empty() {
            tr("nada copiado ainda. O que você copiar aparece aqui", "nothing copied yet. What you copy shows up here")
        } else {
            tr("nada encontrado", "nothing found")
        }
    }
}

pub fn pin_icon(on: bool) -> El {
    icon(&PIN, 14.0).color(if on { accent() } else { faint() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copies(all: &[&str]) -> Copies {
        let out = Copies::default();
        all.iter().for_each(|s| out.keep(What::Text(s.to_string()), "Firefox".into()));
        out
    }

    fn titles(c: &Copies, typed: &str) -> Vec<String> {
        c.find(typed).into_iter().map(|e| e.title()).collect()
    }

    /// `rows` from the top. 32 bits
    fn dib(w: usize, rows: &[[u8; 3]]) -> Vec<u8> {
        let mut out: Vec<u8> = [40u32, w as u32, -(rows.len() as i32) as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0].iter().flat_map(|n| n.to_le_bytes()).collect();
        rows.iter().for_each(|[r, g, b]| (0..w).for_each(|_| out.extend([*b, *g, *r, 0])));
        out
    }

    #[test]
    fn the_same_thing_again_comes_to_the_top() {
        let c = copies(&["one", "two", "three"]);
        let id = c.find("one")[0].id;
        assert!(c.pin(id));
        c.keep(What::Text("one".into()), "Terminal".into());
        assert_eq!(titles(&c, ""), ["one", "three", "two"]);
        let one = &c.find("one")[0];
        assert!(one.pinned && one.id == id && one.from == "Terminal");
        c.raise(c.find("two")[0].id);
        assert_eq!(titles(&c, ""), ["two", "one", "three"]);
    }

    #[test]
    fn typing_finds_without_accents() {
        let c = copies(&["Coração\r\nvalente", "outra coisa"]);
        assert_eq!(titles(&c, "coracao VAL"), ["Coração valente"]);
        // And by the program
        assert_eq!(titles(&c, "firefox outra"), ["outra coisa"]);
        assert!(titles(&c, "nada").is_empty());
        assert_eq!(titles(&c, " ").len(), 2);
    }

    #[test]
    fn the_oldest_go_but_not_the_pinned() {
        let c = copies(&["first", "second"]);
        assert!(c.pin(c.find("first")[0].id));
        (0..MOST).for_each(|i| c.keep(What::Text(format!("number {i}")), String::new()));
        assert_eq!(c.find("").len(), MOST);
        assert!(titles(&c, "second").is_empty() && titles(&c, "first").len() == 1);
        // By weight too, and the newest stays whatever it weighs
        let mut all = c.find("");
        all.iter_mut().for_each(|e| e.weight = ROOM / 4);
        all[0].weight = ROOM * 2;
        trim(&mut all);
        assert_eq!(all.iter().map(|e| e.title()).collect::<Vec<_>>(), ["number 99", "first"]);
        c.clear();
        assert_eq!(titles(&c, ""), ["first"]);
        c.remove(c.find("")[0].id);
        assert!(titles(&c, "").is_empty());
    }

    #[test]
    fn pinned_ones_have_a_limit() {
        let c = Copies::default();
        (0..=PINS.0).for_each(|i| c.keep(What::Text(i.to_string()), String::new()));
        let done: Vec<bool> = c.find("").iter().map(|e| c.pin(e.id)).collect();
        assert_eq!(done.iter().filter(|d| **d).count(), PINS.0);
        assert!(!done[PINS.0]);
        // Out of there always can
        assert!(c.pin(c.find("")[0].id) && !c.find("")[0].pinned);
    }

    #[test]
    fn passwords_are_left_alone() {
        let with = |name: &'static str, value: Option<u32>| secret(|n| n == name, |_| value);
        assert!(with("ExcludeClipboardContentFromMonitorProcessing", None));
        assert!(with("Clipboard Viewer Ignore", None));
        assert!(with("CanIncludeInClipboardHistory", Some(0)) && with("CanIncludeInClipboardHistory", None));
        assert!(!with("CanIncludeInClipboardHistory", Some(1)) && !with("HTML Format", None));
    }

    #[test]
    fn reads_text_and_files() {
        let wide = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        assert_eq!(text(&wide("olá 🐇\r\n\0rubbish")), "olá 🐇\r\n");
        assert_eq!(text(&[b'a', 0, b'b']), "a");
        let drop = |start: u32, wide: u32, list: &[u8]| files([start, 0, 0, 0, wide].iter().flat_map(|n| n.to_le_bytes()).chain(list.iter().copied()).collect());
        let Some(What::Files(all, _)) = drop(20, 1, &wide("C:\\a\\é.txt\0C:\\b\\\0\0junk")) else { panic!() };
        assert_eq!(all, ["C:\\a\\é.txt", "C:\\b\\"]);
        let two = What::Files(all, vec![]);
        assert_eq!((two.title().as_str(), two.about().as_deref()), ("é.txt, b", Some("2 arquivos")));
        let Some(What::Files(all, _)) = drop(20, 0, b"C:\\a.txt\0\0") else { panic!() };
        assert_eq!(all, ["C:\\a.txt"]);
        assert!(drop(9999, 1, b"").is_none() && drop(20, 1, &[0, 0]).is_none() && files(vec![1, 2]).is_none());
    }

    #[test]
    fn an_image_comes_back_whole() {
        let mut raw = dib(300, &[[250, 10, 20]; 200]);
        let end = raw.len();
        // What was allocated may be more than what was asked for
        raw.extend([7; 9]);
        let what = image(DIB, raw.clone(), Some(vec![1, 2, 3])).unwrap();
        let mark = what.mark();
        let What::Image(p) = &what else { panic!() };
        assert!(p.pixels.bytes.len() < raw.len() / 20);
        assert_eq!(p.pixels.open().unwrap(), raw);
        assert_eq!((p.size, p.png.as_deref()), ((300, 200), Some(&[1u8, 2, 3][..])));
        assert!(p.small.is_some());
        assert_eq!(image(DIB, raw[..end].to_vec(), None).unwrap().mark(), mark);
        // Without anything to win it is kept as it is
        let noise: Vec<u8> = (0..64u32).flat_map(|i| i.wrapping_mul(2654435761).to_le_bytes()).collect();
        assert_eq!(Packed::new(&noise, 0).open().unwrap(), noise);
    }

    #[test]
    fn strange_images_are_refused() {
        let good = dib(2, &[[255, 0, 0], [0, 255, 0]]);
        let shape = Shape::read(&good).unwrap();
        assert_eq!((shape.size, shape.down, shape.end), ((2, 2), true, good.len()));
        assert_eq!((shape.pixel(&good, 1, 0), shape.pixel(&good, 0, 1)), ([255, 0, 0], [0, 255, 0]));
        assert!((0..good.len()).all(|n| Shape::read(&good[..n]).is_none()));
        let with = |at: usize, value: u32| {
            let mut raw = good.clone();
            raw[at..at + 4].copy_from_slice(&value.to_le_bytes());
            Shape::read(&raw)
        };
        for (at, value) in [(0, 12), (0, u32::MAX), (4, 0), (4, u32::MAX), (4, i32::MAX as u32), (8, i32::MIN as u32), (8, 0), (12, 1 | 7 << 16), (16, 1), (16, 4), (32, u32::MAX)] {
            assert_eq!(with(at, value), None, "{at} {value}");
        }
        // The other way up
        let up = with(8, 2).unwrap();
        assert_eq!(up.pixel(&good, 0, 0), [0, 255, 0]);
        // 16 bits, with a green of six
        let mut raw: Vec<u8> = [40u32, 1, 1, 1 | 16 << 16, 3, 0, 0, 0, 0, 0, 0xf800, 0x7e0, 0x1f].iter().flat_map(|n| n.to_le_bytes()).collect();
        raw.extend([0xe0, 0x07, 0, 0]);
        assert_eq!(Shape::read(&raw).unwrap().pixel(&raw, 0, 0), [0, 255, 0]);
        // Masks that make no sense only give strange colors
        raw[40..52].fill(0);
        assert_eq!(Shape::read(&raw).unwrap().pixel(&raw, 0, 0), [0, 0, 0]);
    }

    #[test]
    fn says_what_it_is_in_one_line() {
        let text = What::Text("  let a = 1;\r\n\tlet b = 2;\r\n".into());
        assert_eq!((text.title().as_str(), text.about().as_deref()), ("let a = 1; let b = 2;", Some("2 linhas")));
        assert_eq!(What::Text(" \r\n".into()).title(), "(só espaços)");
        assert!(What::Text("á".repeat(100_000)).title().len() < 500);
        assert!(What::text(String::new()).is_none() && What::text("a".repeat(LONG + 1)).is_none());
        let of = |minutes: u64| ago(Duration::from_secs(minutes * 60 + 5));
        assert_eq!([of(0), of(59), of(60), of(24 * 60), of(72 * 60)], ["agora", "há 59 min", "há 1 h", "há 1 dia", "há 3 dias"]);
    }

    #[test]
    fn paste_lets_go_of_alt_first() {
        assert_eq!(strokes(&[]), [(VK_CONTROL, false), (VK_V, false), (VK_V, true), (VK_CONTROL, true)]);
        let all = strokes(&[VK_LMENU, VK_LSHIFT]);
        assert_eq!(all[2..5], [(VK_LMENU, true), (VK_LSHIFT, true), (VK_CONTROL, false)]);
        // Something else was pressed with it, or its menu would open
        assert!(!all[0].1 && all[0].0 != VK_LMENU);
    }

    #[test]
    fn only_alt_4_is_taken() {
        let alt = MOD_ALT.0;
        assert_eq!(meant(alt, VK_4.0 as u32, false), Some(Press::Switch));
        assert_eq!(meant(alt, VK_4.0 as u32, true), Some(Press::Switch));
        for (mods, key) in [(alt, VK_3), (alt, VK_5), (0, VK_4), (alt | MOD_SHIFT.0, VK_4), (alt | MOD_CONTROL.0, VK_4), (alt | MOD_WIN.0, VK_4), (alt, VK_NUMPAD4), (alt, VK_RETURN), (alt, VK_UP)] {
            assert_eq!(meant(mods, key.0 as u32, false), None);
        }
        assert_eq!(meant(alt, VK_RETURN.0 as u32, true), Some(Press::Enter));
        assert_eq!(meant(0, VK_RETURN.0 as u32, true), None);
    }

    /// Which clipboard this program sees: each window station has its own, and `WinSta0` is the user's
    fn station() -> String {
        use windows::Win32::System::StationsAndDesktops::*;
        let mut name = [0u16; 128];
        unsafe { GetUserObjectInformationW(HANDLE(GetProcessWindowStation().unwrap().0), UOI_NAME, Some(name.as_mut_ptr() as _), 256, None).unwrap() };
        name.iter().take_while(|c| **c != 0).map(|c| char::from_u32(*c as u32).unwrap()).collect()
    }

    /// Copies for real, but in a window station made only for this, where the clipboard is not the one
    /// of the user: `cargo test copies_for_real -- --ignored`
    #[test]
    #[ignore]
    fn copies_for_real() {
        use windows::Win32::System::Console::*;
        use windows::Win32::System::StationsAndDesktops::*;
        use windows::Win32::System::Threading::*;
        use windows::core::{PCWSTR, PWSTR};
        if station() != "WinSta0" {
            return inside_the_station();
        }
        unsafe {
            let (own, new) = (GetProcessWindowStation().unwrap(), CreateWindowStationW(PCWSTR::null(), 0, 0x37f, None).unwrap());
            SetProcessWindowStation(new).unwrap();
            let (name, desk) = (station(), CreateDesktopW(w!("metal"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1ff, None));
            SetProcessWindowStation(own).unwrap();
            let _desk = desk.unwrap();
            let wide = |s: String| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
            let mut at = wide(format!("{name}\\metal"));
            let mut line = wide(format!("\"{}\" copies_for_real --ignored --nocapture", std::env::current_exe().unwrap().display()));
            let out = |which| GetStdHandle(which).unwrap_or_default();
            let how = STARTUPINFOW {
                cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: PWSTR(at.as_mut_ptr()), dwFlags: STARTF_USESTDHANDLES,
                hStdOutput: out(STD_OUTPUT_HANDLE), hStdError: out(STD_ERROR_HANDLE), ..Default::default()
            };
            let (mut child, mut code) = (PROCESS_INFORMATION::default(), 1);
            CreateProcessW(None, PWSTR(line.as_mut_ptr()), None, None, true, CREATE_NO_WINDOW, None, None, &how, &mut child).unwrap();
            WaitForSingleObject(child.hProcess, 20_000);
            GetExitCodeProcess(child.hProcess, &mut code).unwrap();
            assert_eq!(code, 0);
        }
    }

    fn inside_the_station() {
        assert_ne!(station(), "WinSta0");
        let c = Arc::new(Copies::default());
        run(c.clone(), Default::default());
        // Who owns what is there is told when it goes, and has to listen
        let rest = |time: u64| {
            let (start, mut m) = (Instant::now(), MSG::default());
            while start.elapsed() < Duration::from_millis(time) {
                let _ = unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) };
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let wait = |what: &str, done: &dyn Fn() -> bool| {
            let start = Instant::now();
            while !done() {
                assert!(start.elapsed() < Duration::from_secs(3), "{what}");
                rest(10);
            }
        };
        wait("window", &|| !window().is_invalid());
        rest(100);
        let other = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, HWND_MESSAGE, None, None, None) }.unwrap();
        let copy = |all: &[(u32, Vec<u8>)]| {
            let hold = Hold::new(other).unwrap();
            unsafe { EmptyClipboard() }.unwrap();
            assert!(all.iter().all(|(f, bytes)| hold.set(*f, bytes)));
        };
        let wide = |s: &str| s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        copy(&[(TEXT, wide("olá\r\n🐇"))]);
        wait("text", &|| titles(&c, "") == ["olá 🐇"]);
        assert!(c.find("")[0].from.starts_with("metal"));
        for (name, bytes) in [("ExcludeClipboardContentFromMonitorProcessing", vec![0]), ("Clipboard Viewer Ignore", vec![0]), ("CanIncludeInClipboardHistory", vec![0; 4])] {
            copy(&[(TEXT, wide("secret")), (format(name), bytes)]);
            rest(300);
            assert_eq!(c.find("").len(), 1, "{name}");
        }
        let raw = dib(40, &[[10, 200, 30]; 30]);
        copy(&[(DIB, raw.clone()), (format("PNG"), vec![5; 50])]);
        wait("image", &|| titles(&c, "imagem") == ["Imagem 40 × 30"]);
        let list: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|n| n.to_le_bytes()).chain(wide("C:\\a\\b.txt")).chain([0, 0]).collect();
        copy(&[(FILES, list)]);
        wait("files", &|| titles(&c, "") == ["b.txt", "Imagem 40 × 30", "olá 🐇"]);
        // Each one goes back whole, to the top, and is not heard as a new one
        for (typed, format, bytes) in [("ola", TEXT, wide("olá\r\n🐇")), ("imagem", DIB, raw)] {
            let before = c.version();
            c.paste(c.find(typed)[0].clone(), 0);
            wait(typed, &|| c.find("")[0].id == c.find(typed)[0].id);
            rest(300);
            assert_eq!((c.find("").len(), c.version()), (3, before + 1));
            let there = Hold::new(other).unwrap().get(format, RAW).unwrap();
            assert!(there.starts_with(&bytes));
        }
        c.paste(c.find("b.txt")[0].clone(), 0);
        wait("files again", &|| c.find("")[0].title() == "b.txt");
        assert!(matches!(take(other), Some(What::Files(all, _)) if all == ["C:\\a\\b.txt"]));
        println!("copied in {}", station());
    }

    #[test]
    fn clearing_asks_first() {
        let mut c = Clip::new(Arc::new(copies(&["a", "b"])));
        c.search("");
        c.clear();
        assert!(c.sure && c.all.find("").len() == 2);
        c.search("");
        assert!(!c.sure);
        c.clear();
        c.clear();
        assert!(!c.sure && c.all.find("").is_empty());
    }

    #[test]
    fn it_says_when_in_both_languages() {
        let all = || [5, 90, 7200, 90_000, 200_000].map(|s| ago(Duration::from_secs(s)));
        assert_eq!(all(), ["agora", "há 1 min", "há 2 h", "há 1 dia", "há 2 dias"]);
        settings::change(|s| s.language = 2);
        assert_eq!(all(), ["now", "1 min ago", "2 h ago", "1 day ago", "2 days ago"]);
        assert_eq!(What::Text(" ".into()).title(), "(only spaces)");
    }
}
