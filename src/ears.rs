//! `metal --ears`: hears the microphone, or what the computer plays, and says what was spoken, and the same in
//! another language. It is a program of its own, so that the models leave the memory with it, and one that falls
//! does not take the bar along. `captions.rs` starts it, tells it what to do in its input, and shows what it writes.
//!
//! Nothing leaves this computer and nothing is written on the disk. The speech is Nemotron, in the processor, by
//! sherpa-onnx. The translation is Hy-MT2, in the graphics card, by llama.cpp: another program, which only answers
//! to this one, with a key made up each time. What they need is in `folder`, and does not come with Metal.
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char, c_void};
use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{FreeLibrary, HANDLE, HMODULE};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
use windows::Win32::System::Threading::{ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentProcess, SetPriorityClass};
use windows::core::{HSTRING, s};

/// Of what the model hears
pub const RATE: u32 = 16_000;
/// Seconds of silence that end a sentence, how long one can be without any, and the silence after which what
/// was heard is forgotten
const PAUSE: f32 = 1.3;
const LONG: f32 = 16.0;
const REST: f32 = 4.0;
/// Louder than this somebody may be speaking
const NOISE: f32 = 0.001;
const THREADS: i32 = 4;

/// Where the models and the programs that run them are
pub fn folder() -> PathBuf {
    crate::local().join("captions")
}

pub fn can_hear() -> bool {
    let dir = folder();
    ["engine\\sherpa-onnx-c-api.dll", "speech\\encoder.int8.onnx", "speech\\decoder.int8.onnx", "speech\\joiner.int8.onnx", "speech\\tokens.txt"].iter().all(|f| dir.join(f).exists())
}

fn can_translate() -> bool {
    let dir = folder();
    dir.join("translator\\llama-server.exe").exists() && dir.join("translator.gguf").exists()
}

// ---- What is asked and what is told ----

/// What `captions.rs` wants, one line each time that it changes
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Order {
    /// What the computer plays, and not the microphone
    pub playing: bool,
    /// As the model knows it: "pt-BR", or "auto"
    pub spoken: String,
    /// As the translator knows it: "English". Empty: nothing is translated
    pub to: String,
}

impl Order {
    pub fn write(&self) -> String {
        json!({ "playing": self.playing, "spoken": self.spoken, "to": self.to }).to_string()
    }

    fn read(line: &str) -> Option<Order> {
        let v: Value = serde_json::from_str(line).ok()?;
        Some(Order { playing: v["playing"].as_bool()?, spoken: v["spoken"].as_str()?.into(), to: v["to"].as_str()?.into() })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    Ready,
    /// The sentence with this number, so far or to its end
    Heard { id: u64, text: String, done: bool },
    /// The same one, in the other language
    Translated { id: u64, text: String },
    /// There is nothing to hear it with
    NoSound,
    NoModel,
    NoTranslator,
}

impl Told {
    fn write(&self) -> String {
        match self {
            Told::Ready => json!({ "ready": true }),
            Told::Heard { id, text, done } => json!({ "id": id, "text": text, "done": done }),
            Told::Translated { id, text } => json!({ "id": id, "to": text }),
            Told::NoSound => json!({ "wrong": "sound" }),
            Told::NoModel => json!({ "wrong": "model" }),
            Told::NoTranslator => json!({ "wrong": "translator" }),
        }.to_string()
    }

    pub fn read(line: &str) -> Option<Told> {
        let v: Value = serde_json::from_str(line).ok()?;
        if v["ready"] == true {
            return Some(Told::Ready);
        }
        match v["wrong"].as_str() {
            Some("sound") => return Some(Told::NoSound),
            Some("model") => return Some(Told::NoModel),
            Some("translator") => return Some(Told::NoTranslator),
            _ => {}
        }
        let id = v["id"].as_u64()?;
        match v["to"].as_str() {
            Some(text) => Some(Told::Translated { id, text: text.into() }),
            None => Some(Told::Heard { id, text: v["text"].as_str()?.into(), done: v["done"].as_bool()? }),
        }
    }
}

/// Who started this one is gone when it can't be told anything
fn tell(what: Told) {
    let mut out = std::io::stdout().lock();
    if writeln!(out, "{}", what.write()).and_then(|_| out.flush()).is_err() {
        std::process::exit(0);
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- Where a sentence ends ----

#[derive(Debug, PartialEq)]
enum Step {
    Same,
    Now(String),
    End(String),
    /// Nobody speaks for a while
    Rest,
}

/// The model gives one text that only grows. A sentence is a piece of it. It never starts again at a pause: the next
/// word may have begun already, and would lose its beginning
#[derive(Default)]
struct Cut {
    seen: String,
    used: usize,
    quiet: f32,
    since: f32,
    shown: String,
}

fn tidy(text: &str) -> &str {
    text.trim().trim_start_matches(['.', ',', ';', ':', '!', '?', ' '])
}

impl Cut {
    /// `text` is all of it so far, and `seconds` how much was heard since the last time
    fn step(&mut self, text: &str, seconds: f32) -> Step {
        self.quiet = if text == self.seen { self.quiet + seconds } else { 0.0 };
        if self.seen != text {
            self.seen = text.into();
        }
        if !text.is_char_boundary(self.used) {
            self.used = text.len();
        }
        let new = &text[self.used..];
        if !new.chars().any(char::is_alphanumeric) {
            self.since = 0.0;
            return if self.quiet >= REST && !text.is_empty() { Step::Rest } else { Step::Same };
        }
        self.since += seconds;
        let end = if self.quiet >= PAUSE { Some(text.len()) } else if self.since >= LONG { new.rfind(' ').filter(|i| new[..*i].chars().any(char::is_alphanumeric)).map(|i| self.used + i) } else { None };
        if let Some(end) = end {
            let said = tidy(&text[self.used..end]).to_string();
            (self.used, self.since) = (end, 0.0);
            self.shown.clear();
            return Step::End(said);
        }
        let now = tidy(new);
        if now == self.shown {
            return Step::Same;
        }
        self.shown = now.into();
        Step::Now(now.into())
    }
}

// ---- The model of the speech ----

/// `SherpaOnnxOnlineRecognizerConfig` of `c-api.h`, of version 1.13.8. What is not used is only a place, and zero
#[repr(C)]
struct Config {
    rate: i32,
    features: i32,
    encoder: *const c_char,
    decoder: *const c_char,
    joiner: *const c_char,
    paraformer_and_zipformer: [*const c_char; 3],
    tokens: *const c_char,
    threads: i32,
    provider: *const c_char,
    debug: i32,
    model_type_unit_bpe_buffer: [*const c_char; 4],
    tokens_size: i32,
    nemo_and_t_one: [*const c_char; 2],
    decoding: *const c_char,
    paths: i32,
    endpoint: i32,
    rules: [f32; 3],
    hotwords: *const c_char,
    hotwords_score: f32,
    graph: *const c_char,
    max_active: i32,
    rule_files: [*const c_char; 2],
    blank_penalty: f32,
    hotwords_buffer: *const c_char,
    hotwords_size: i32,
    homophones: [*const c_char; 3],
}

type Ptr = *const c_void;

struct Speech {
    library: HMODULE,
    model: Ptr,
    stream: Ptr,
    language: CString,
    create_stream: unsafe extern "C" fn(Ptr) -> Ptr,
    destroy_stream: unsafe extern "C" fn(Ptr),
    set: unsafe extern "C" fn(Ptr, *const c_char, *const c_char),
    accept: unsafe extern "C" fn(Ptr, i32, *const f32, i32),
    is_ready: unsafe extern "C" fn(Ptr, Ptr) -> i32,
    decode: unsafe extern "C" fn(Ptr, Ptr),
    result: unsafe extern "C" fn(Ptr, Ptr) -> *const *const c_char,
    free_result: unsafe extern "C" fn(*const *const c_char),
    destroy: unsafe extern "C" fn(Ptr),
}

impl Speech {
    fn open(dir: &Path) -> Option<Speech> {
        let text = |p: PathBuf| CString::new(p.to_string_lossy().into_owned()).ok();
        let model = dir.join("speech");
        let [encoder, decoder, joiner, tokens] = ["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"].map(|f| text(model.join(f)));
        let (encoder, decoder, joiner, tokens) = (encoder?, decoder?, joiner?, tokens?);
        unsafe {
            // With what it needs from its own folder: Windows has an onnxruntime.dll too, and an older one
            let library = LoadLibraryExW(&HSTRING::from(dir.join("engine\\sherpa-onnx-c-api.dll").as_os_str()), None, LOAD_WITH_ALTERED_SEARCH_PATH).ok()?;
            macro_rules! find {
                ($name:literal) => {
                    std::mem::transmute(GetProcAddress(library, s!($name)).or_else(|| { let _ = FreeLibrary(library); None })?)
                };
            }
            let create: unsafe extern "C" fn(*const Config) -> Ptr = find!("SherpaOnnxCreateOnlineRecognizer");
            let mut out = Speech {
                library, model: std::ptr::null(), stream: std::ptr::null(), language: CString::default(),
                create_stream: find!("SherpaOnnxCreateOnlineStream"),
                destroy_stream: find!("SherpaOnnxDestroyOnlineStream"),
                set: find!("SherpaOnnxOnlineStreamSetOption"),
                accept: find!("SherpaOnnxOnlineStreamAcceptWaveform"),
                is_ready: find!("SherpaOnnxIsOnlineStreamReady"),
                decode: find!("SherpaOnnxDecodeOnlineStream"),
                result: find!("SherpaOnnxGetOnlineStreamResult"),
                free_result: find!("SherpaOnnxDestroyOnlineRecognizerResult"),
                destroy: find!("SherpaOnnxDestroyOnlineRecognizer"),
            };
            let mut c: Config = std::mem::zeroed();
            (c.rate, c.features, c.threads) = (RATE as i32, 80, THREADS);
            (c.encoder, c.decoder, c.joiner, c.tokens) = (encoder.as_ptr(), decoder.as_ptr(), joiner.as_ptr(), tokens.as_ptr());
            (c.provider, c.decoding) = (c"cpu".as_ptr(), c"greedy_search".as_ptr());
            out.model = create(&c);
            if out.model.is_null() {
                return None;
            }
            out.begin();
            Some(out)
        }
    }

    /// Forgets what was heard
    fn begin(&mut self) {
        unsafe {
            if !self.stream.is_null() {
                (self.destroy_stream)(self.stream);
            }
            self.stream = (self.create_stream)(self.model);
            (self.set)(self.stream, c"language".as_ptr(), self.language.as_ptr());
        }
    }

    fn speak(&mut self, language: &str) {
        self.language = CString::new(language).unwrap_or_default();
        self.begin();
    }

    /// All the text since `begin`, when there is something new to know
    fn hear(&mut self, sound: &[f32]) -> Option<String> {
        unsafe {
            (self.accept)(self.stream, RATE as i32, sound.as_ptr(), sound.len() as i32);
            let mut some = false;
            while (self.is_ready)(self.model, self.stream) != 0 {
                (self.decode)(self.model, self.stream);
                some = true;
            }
            if !some {
                return None;
            }
            let r = (self.result)(self.model, self.stream);
            if r.is_null() {
                return None;
            }
            let text = if (*r).is_null() { String::new() } else { CStr::from_ptr(*r).to_string_lossy().into_owned() };
            (self.free_result)(r);
            Some(text)
        }
    }
}

impl Drop for Speech {
    fn drop(&mut self) {
        unsafe {
            if !self.stream.is_null() { (self.destroy_stream)(self.stream) }
            if !self.model.is_null() { (self.destroy)(self.model) }
            let _ = FreeLibrary(self.library);
        }
    }
}

// ---- The sound ----

struct Device {
    id: String,
    client: IAudioClient,
    capture: IAudioCaptureClient,
}

impl Device {
    fn open(all: &IMMDeviceEnumerator, playing: bool) -> windows::core::Result<Device> {
        let (device, id) = crate::sound::default(all, if playing { eRender } else { eCapture })?;
        // Windows makes it what was asked, whatever the device has
        let format = WAVEFORMATEX { wFormatTag: 3, nChannels: 1, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 4, nBlockAlign: 4, wBitsPerSample: 32, cbSize: 0 };
        let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | if playing { AUDCLNT_STREAMFLAGS_LOOPBACK } else { 0 };
        unsafe {
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            // What waits while a busy computer is late. More than this is lost, and it catches up
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 4 * crate::sound::SECOND, 0, &format, None)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Device { id, client, capture })
        }
    }

    fn pull(&self, out: &mut Vec<f32>) -> windows::core::Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut from, mut count, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut from, &mut count, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || from.is_null() {
                    out.resize(out.len() + count as usize, 0.0);
                } else {
                    out.extend_from_slice(std::slice::from_raw_parts(from as *const f32, count as usize));
                }
                self.capture.ReleaseBuffer(count)?;
            }
        }
        Ok(())
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

/// The one Windows uses now, also after the user goes to other headphones
struct Sound {
    all: IMMDeviceEnumerator,
    playing: bool,
    device: Option<Device>,
    look: Instant,
    /// Windows gives nothing while nothing plays. That is silence, and it counts
    last: Instant,
}

impl Sound {
    fn new(playing: bool) -> Option<Sound> {
        let all: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()?;
        let device = Device::open(&all, playing).ok();
        Some(Sound { all, playing, device, look: Instant::now(), last: Instant::now() })
    }

    fn take(&mut self) -> Vec<f32> {
        let mut out = vec![];
        if self.device.as_ref().is_some_and(|d| d.pull(&mut out).is_err()) {
            self.device = None;
        }
        if self.look.elapsed() > Duration::from_secs(1) {
            self.look = Instant::now();
            let now = crate::sound::default(&self.all, if self.playing { eRender } else { eCapture }).ok().map(|d| d.1);
            if self.device.as_ref().map(|d| &d.id) != now.as_ref() {
                self.device = Device::open(&self.all, self.playing).ok();
            }
        }
        let quiet = self.last.elapsed();
        if !out.is_empty() {
            self.last = Instant::now();
        } else if quiet > Duration::from_millis(200) {
            self.last = Instant::now();
            out.resize((quiet.as_secs_f32().min(1.0) * RATE as f32) as usize, 0.0);
        }
        out
    }
}

/// Where the sound comes from: a file only in the tests, at the pace of who speaks
enum Source {
    Real(Sound),
    #[cfg(debug_assertions)]
    File { all: Vec<f32>, at: usize, start: Instant },
}

impl Source {
    fn take(&mut self) -> Vec<f32> {
        match self {
            Source::Real(s) => s.take(),
            #[cfg(debug_assertions)]
            Source::File { all, at, start } => {
                let to = (start.elapsed().as_secs_f32() * RATE as f32) as usize;
                let mut out = all[(*at).min(all.len())..to.min(all.len())].to_vec();
                out.resize(to - *at, 0.0);
                *at = to;
                out
            }
        }
    }
}

// ---- The translator ----

#[derive(Default)]
struct Work {
    /// Whole sentences, that are all translated
    done: VecDeque<(u64, String)>,
    /// The one being said: only its newest words matter
    now: Option<(u64, String)>,
    to: String,
}

#[derive(Default)]
struct Desk {
    work: Mutex<Work>,
    bell: Condvar,
}

/// It ends with this program, however this one ends
struct Server {
    child: Child,
    _job: HANDLE,
    port: u16,
    key: String,
}

impl Server {
    fn open(dir: &Path) -> Option<Server> {
        let port = TcpListener::bind(("127.0.0.1", 0)).ok()?.local_addr().ok()?.port();
        let key = secret()?;
        let home = dir.join("translator");
        let args = ["-ngl", "99", "-c", "2048", "-np", "1", "--host", "127.0.0.1", "--port", &port.to_string()].map(String::from);
        let mut child = crate::yt::quiet(home.join("llama-server.exe")).arg("-m").arg(dir.join("translator.gguf")).args(args).current_dir(&home).env("LLAMA_API_KEY", &key).spawn().ok()?;
        let job = unsafe {
            let limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION { BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION { LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, ..Default::default() }, ..Default::default() };
            CreateJobObjectW(None, None).and_then(|job| {
                SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limits as *const _ as _, size_of_val(&limits) as u32)?;
                AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()))?;
                Ok(job)
            })
        };
        let Ok(job) = job else {
            let _ = child.kill();
            return None;
        };
        let mut out = Server { child, _job: job, port, key };
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(60) {
            if !matches!(out.child.try_wait(), Ok(None)) {
                return None;
            }
            if out.ask("GET", "/health", "").is_some() {
                // Each size of text makes the graphics card compile something, which takes seconds the first time
                for n in [1, 4, 10, 20, 45, 90] {
                    out.translate(&"uma frase ".repeat(n), "English", 8);
                }
                return Some(out);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        None
    }

    fn ask(&self, how: &str, what: &str, body: &str) -> Option<Value> {
        let address = std::net::SocketAddr::from(([127, 0, 0, 1], self.port));
        let mut s = TcpStream::connect_timeout(&address, Duration::from_secs(1)).ok()?;
        s.set_read_timeout(Some(Duration::from_secs(30))).ok()?;
        write!(s, "{how} {what} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", self.key, body.len()).ok()?;
        let mut all = vec![];
        s.read_to_end(&mut all).ok()?;
        reply(&all)
    }

    fn translate(&self, text: &str, to: &str, most: u32) -> Option<String> {
        let say = format!("Translate the following segment into {to}, without additional explanation.\n\n{text}");
        let body = json!({ "messages": [{ "role": "user", "content": say }], "temperature": 0, "max_tokens": most });
        let answer = self.ask("POST", "/v1/chat/completions", &body.to_string())?;
        let text = answer["choices"][0]["message"]["content"].as_str()?;
        Some(text.split_whitespace().collect::<Vec<_>>().join(" "))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self._job) };
    }
}

/// What a server answers, if it is good
fn reply(all: &[u8]) -> Option<Value> {
    let at = all.windows(4).position(|w| w == b"\r\n\r\n")?;
    let good = all[..at].split(|b| *b == b' ').nth(1)? == b"200";
    good.then(|| serde_json::from_slice(&all[at + 4..]).ok()).flatten()
}

/// So that no other program of this computer uses the translator
fn secret() -> Option<String> {
    use windows::Win32::Security::Cryptography::*;
    let mut bytes = [0u8; 16];
    unsafe { BCryptGenRandom(BCRYPT_ALG_HANDLE::default(), &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().ok()?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Opens the translator with the first thing to translate, and lets go of it when nothing is translated any more
fn translate(desk: &Desk, dir: &Path) {
    /// Between two looks at a sentence that is still being said
    const AGAIN: Duration = Duration::from_millis(400);
    /// Fewer words change too much with the next one
    const WORDS: usize = 3;
    let (mut server, mut failed, mut last) = (None::<Server>, false, Instant::now());
    loop {
        let mut work = lock(&desk.work);
        if work.to.is_empty() {
            (server, failed) = (None, false);
            work.done.clear();
            work.now = None;
            drop(desk.bell.wait(work));
            continue;
        }
        if server.is_none() {
            let to = work.to.clone();
            if failed {
                work.done.clear();
                work.now = None;
                drop(desk.bell.wait(work));
                continue;
            }
            drop(work);
            server = can_translate().then(|| Server::open(dir)).flatten();
            failed = server.is_none();
            if failed && !to.is_empty() {
                tell(Told::NoTranslator);
            }
            continue;
        }
        let to = work.to.clone();
        let next = work.done.pop_front().or_else(|| work.now.take_if(|n| last.elapsed() >= AGAIN && n.1.split_whitespace().count() >= WORDS));
        let Some((id, text)) = next else {
            drop(desk.bell.wait_timeout(work, AGAIN));
            continue;
        };
        drop(work);
        last = Instant::now();
        match server.as_ref().and_then(|s| s.translate(&text, &to, 200)) {
            Some(text) => tell(Told::Translated { id, text }),
            // It may have fallen: the next one opens it again
            None => if server.as_mut().is_some_and(|s| !matches!(s.child.try_wait(), Ok(None))) { server = None },
        }
    }
}

// ---- All of it ----

/// `args`: only in the tests, a file with samples of 32 bits instead of the microphone
pub fn run(#[cfg_attr(not(debug_assertions), allow(unused))] args: &[String]) {
    crate::sys::init_com();
    // Speech does not wait for a computer that is busy with something else
    let _ = unsafe { SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS) };
    let (orders, asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            match line.ok().and_then(|l| Order::read(&l)) {
                Some(o) => { let _ = orders.send(o); }
                None => break,
            }
        }
        std::process::exit(0); // Metal has closed, or does not want it any more
    });
    let Ok(mut order) = asked.recv() else { return };
    let dir = folder();
    let desk = Arc::new(Desk::default());
    lock(&desk.work).to = order.to.clone();
    let (d, home) = (desk.clone(), dir.clone());
    std::thread::spawn(move || translate(&d, &home));
    let Some(mut speech) = Speech::open(&dir) else { return tell(Told::NoModel) };
    speech.speak(&order.spoken);
    let open = |playing: bool| {
        #[cfg(debug_assertions)]
        if let Some(bytes) = args.first().and_then(|f| std::fs::read(f).ok()) {
            return Some(Source::File { all: bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(), at: 0, start: Instant::now() });
        }
        Sound::new(playing).filter(|s| s.device.is_some()).map(Source::Real)
    };
    let Some(mut sound) = open(order.playing) else { return tell(Told::NoSound) };
    tell(Told::Ready);
    let (mut cut, mut id, mut text) = (Cut::default(), 1, String::new());
    // The last second, for who starts to speak after a rest
    let (mut past, mut asleep) = (VecDeque::<f32>::new(), true);
    loop {
        std::thread::sleep(Duration::from_millis(60));
        while let Ok(new) = asked.try_recv() {
            if new.playing != order.playing {
                let Some(s) = open(new.playing) else { return tell(Told::NoSound) };
                sound = s;
            }
            if new.playing != order.playing || new.spoken != order.spoken {
                speech.speak(&new.spoken);
                (cut, text, asleep) = (Cut::default(), String::new(), true);
                past.clear();
                id += 1;
            }
            lock(&desk.work).to = new.to.clone();
            desk.bell.notify_all();
            order = new;
        }
        let new = sound.take();
        if new.is_empty() {
            continue;
        }
        past.extend(&new);
        past.drain(..past.len().saturating_sub(RATE as usize));
        // In silence there is nothing for the processor to do
        if asleep && !new.iter().any(|s| s.abs() > NOISE) {
            continue;
        }
        let heard = if std::mem::take(&mut asleep) { speech.hear(past.make_contiguous()) } else { speech.hear(&new) };
        text = heard.unwrap_or(text);
        match cut.step(&text, new.len() as f32 / RATE as f32) {
            Step::Same => {}
            Step::Now(text) => {
                tell(Told::Heard { id, text: text.clone(), done: false });
                lock(&desk.work).now = Some((id, text));
                desk.bell.notify_all();
            }
            Step::End(text) => {
                tell(Told::Heard { id, text: text.clone(), done: true });
                let mut work = lock(&desk.work);
                work.now = None;
                work.done.push_back((id, text));
                desk.bell.notify_all();
                id += 1;
            }
            Step::Rest => {
                speech.begin();
                (cut, text, asleep) = (Cut::default(), String::new(), true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_as_the_library_wants_it() {
        // In c-api.h of 1.13.8, with the padding of 64 bits
        assert_eq!(size_of::<Config>(), 272);
        assert_eq!((std::mem::offset_of!(Config, tokens), std::mem::offset_of!(Config, provider), std::mem::offset_of!(Config, decoding)), (56, 72, 144));
    }

    #[test]
    fn what_is_told_comes_back_the_same() {
        let all = [
            Told::Ready, Told::Heard { id: 3, text: "ele disse \"oi\"\nção".into(), done: true }, Told::Heard { id: 4, text: String::new(), done: false },
            Told::Translated { id: 3, text: "こんにちは".into() }, Told::NoSound, Told::NoModel, Told::NoTranslator,
        ];
        for one in all {
            let line = one.write();
            assert!(!line.contains('\n'));
            assert_eq!(Told::read(&line), Some(one));
        }
        assert_eq!((Told::read(""), Told::read("{}"), Told::read("loading...")), (None, None, None));
        let order = Order { playing: true, spoken: "pt-BR".into(), to: "English".into() };
        assert_eq!(Order::read(&order.write()), Some(order));
    }

    #[test]
    fn a_pause_ends_a_sentence_and_the_next_one_is_whole() {
        let mut c = Cut::default();
        assert_eq!(c.step("", 0.5), Step::Same);
        assert_eq!(c.step(" Oi", 0.5), Step::Now("Oi".into()));
        assert_eq!(c.step(" Oi, tudo", 0.5), Step::Now("Oi, tudo".into()));
        assert_eq!(c.step(" Oi, tudo", 1.0), Step::Same);
        assert_eq!(c.step(" Oi, tudo", 0.4), Step::End("Oi, tudo".into()));
        // The point comes late, and is of the other one
        assert_eq!(c.step(" Oi, tudo.", 0.5), Step::Same);
        assert_eq!(c.step(" Oi, tudo. É", 0.5), Step::Now("É".into()));
        assert_eq!(c.step(" Oi, tudo. É", 1.4), Step::End("É".into()));
        assert_eq!(c.step(" Oi, tudo. É", 1.0), Step::Same);
        assert_eq!(c.step(" Oi, tudo. É", 2.0), Step::Rest);
    }

    #[test]
    fn who_never_stops_is_cut_between_words() {
        let (mut c, mut text, mut said) = (Cut::default(), String::new(), vec![]);
        for n in 0..100 {
            text += &format!(" palavra{n}");
            if let Step::End(s) = c.step(&text, 0.5) { said.push(s) }
        }
        assert_eq!(said.len(), 3);
        assert!(said[0].starts_with("palavra0 ") && said.iter().all(|s| s.split(' ').all(|w| w.starts_with("palavra"))));
        let all = said.join(" ") + " ";
        assert!(text.trim_start().starts_with(&all), "nothing is lost or said twice");
        // One endless word has nowhere to be cut
        let mut c = Cut::default();
        assert!((0..50).all(|n| !matches!(c.step(&format!(" {}", "a".repeat(n + 1)), 0.5), Step::End(_))));
    }

    #[test]
    fn only_a_good_answer_counts() {
        assert_eq!(reply(b"HTTP/1.1 200 OK\r\nA: b\r\n\r\n{\"a\":1}").unwrap()["a"], 1);
        assert_eq!(reply(b"HTTP/1.1 503 Service Unavailable\r\n\r\n{\"a\":1}"), None);
        assert_eq!(reply(b"HTTP/1.1 200 OK\r\n"), None);
    }
}
