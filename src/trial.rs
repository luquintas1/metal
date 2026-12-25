//! `metal --tiles out.txt`: the window manager with real windows, but only its own, beside whoever
//! takes care of the others. It covers the screen and takes the focus for some seconds, so it only
//! starts when nobody is using the computer. With `now` at the end, after 3 seconds of rest.
use super::*;
use crate::tree::Dir;
use std::fmt::Write;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::core::w;

const CLASS: windows::core::PCWSTR = w!("MetalTrial");

fn own(_: &dyn Fn(Id) -> bool) -> Vec<Id> {
    MADE.lock().unwrap().iter().copied().filter(|id| unsafe { IsWindow(win(*id)).as_bool() && IsWindowVisible(win(*id)).as_bool() }).collect()
}

static MADE: Mutex<Vec<Id>> = Mutex::new(vec![]);

unsafe extern "system" fn window_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// A window in a thread of its own, like another program
fn open_one() -> Id {
    open_as(WS_OVERLAPPEDWINDOW, Rect::new(300, 300, 700, 500))
}

fn open_as(style: WINDOW_STYLE, r: Rect) -> Id {
    let (send, made) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let brush = windows::Win32::Graphics::Gdi::GetSysColorBrush(windows::Win32::Graphics::Gdi::COLOR_APPWORKSPACE);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance.into(), lpszClassName: CLASS, hbrBackground: brush, ..Default::default() });
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, w!("Teste do metal"), style, r.x, r.y, r.w, r.h, None, None, instance, None).unwrap();
        MADE.lock().unwrap().push(h.0 as Id);
        let _ = ShowWindow(h, SW_SHOW);
        send.send(h.0 as Id).unwrap();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
    let id = made.recv().unwrap();
    // A program that the user opens gets the focus, but this one is in the background
    std::thread::sleep(Duration::from_millis(30));
    tell(Do::Reach(id));
    id
}

pub fn idle() -> u32 {
    // A game that is loading, or a film
    if sys::full_screen(sys::foreground()).is_some() {
        return 0;
    }
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let _ = unsafe { GetLastInputInfo(&mut i) };
    unsafe { windows::Win32::System::SystemInformation::GetTickCount() }.wrapping_sub(i.dwTime) / 1000
}

struct Log(String, u32, String, Id);

impl Log {
    /// Waits for it, and tells how long it took
    fn see(&mut self, what: &str, f: impl Fn() -> bool) {
        let start = Instant::now();
        while !f() && start.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(2));
        }
        let ms = start.elapsed().as_millis();
        // Also a moment later: nothing may undo it. And if the user came back, the screen is theirs
        let mut mouse = cursor();
        for _ in 0..35 {
            std::thread::sleep(Duration::from_millis(10));
            let key = (8..0xe0).find(|k| unsafe { GetAsyncKeyState(*k) } as u16 & 0x8000 != 0);
            // A table that shakes is nobody
            let now = cursor();
            // We take it to the window that gets the focus in another monitor
            let jumped = place::screens().iter().any(|s| now == (s.at.0 + s.size.0 as i32 / 2, s.at.1 + s.size.1 as i32 / 2)) || own(&|_| true).iter().any(|id| now == inner(*id).middle());
            if jumped {
                mouse = now;
            }
            if (now.0 - mouse.0).abs().max((now.1 - mouse.1).abs()) > 20 || key.is_some() {
                let _ = std::fs::write(&self.2, format!("{}interrompido em {what}: mouse {mouse:?} {:?}, tecla {key:?}\n", self.0, cursor()));
                let _ = unsafe { SetForegroundWindow(win(self.3)) };
                std::process::exit(3);
            }
        }
        let ok = f();
        self.1 += !ok as u32;
        let _ = writeln!(self.0, "{} {what} ({ms} ms)", if ok { "ok   " } else { "FALHA" });
        if !ok {
            let front = sys::foreground();
            for id in own(&|_| true) {
                let _ = writeln!(self.0, "        {:?} iconic {} zoomed {} cloaked {} front {}", inner(id), iconic(id), zoomed(id), cloaked(id), id == front);
            }
        }
    }
}

pub fn run(out: &str, now: bool) {
    let start = Instant::now();
    while idle() < if now { 3 } else { 45 } {
        if start.elapsed() > Duration::from_secs(540) {
            let _ = std::fs::write(out, "em uso o tempo todo\n");
            return;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    let all = sys::displays();
    let screens = all.iter().map(|&(at, size)| place::Screen { at, size, scale: 1.0 }).collect();
    place::set(screens);
    start_com();
    let before = sys::foreground();
    let mut log = Log(format!("monitores {all:?}\n"), 0, out.into(), before);

    // Another program that has a shortcut before us, and tells when it is called
    static STOLEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    std::thread::spawn(|| unsafe {
        let _ = RegisterHotKey(None, 1, MOD_CONTROL | MOD_ALT | MOD_SHIFT, VK_F23.0 as u32);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            STOLEN.fetch_or(m.message == WM_HOTKEY, Ordering::Relaxed);
        }
    });
    std::thread::sleep(Duration::from_millis(100));

    let told: Arc<Mutex<Option<Wm>>> = Default::default();
    let (tell_to, state_file) = (told.clone(), std::path::Path::new(out).with_extension("json"));
    let file = state_file.clone();
    let thread = std::thread::spawn(move || {
        start_com();
        let mut m = MSG::default();
        let _ = unsafe { PeekMessageW(&mut m, None, WM_USER, WM_USER, PM_NOREMOVE) };
        THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::Release);
        let mut t = Tiler::new(World::new(super::screens()), Box::new(move |wm| *tell_to.lock().unwrap() = wm));
        (t.list, t.file, t.rule) = (own, Some(file), |_| Some(State::Tiled));
        t.keys = keys::read("ctrl+alt+shift+f24 = max\nctrl+alt+shift+f23 = max").keys;
        t.bind();
        t.run(true);
        THREAD.store(0, Ordering::Release);
        t.problem
    });
    std::thread::sleep(Duration::from_millis(200));

    let s = super::screens()[0];
    let area = Rect::new(s.free.x + s.gap, s.free.y + s.gap, s.free.w - 2 * s.gap, s.free.h - 2 * s.gap);
    let is = |id: Id, r: Rect| move || !iconic(id) && !zoomed(id) && !cloaked(id) && near(&inner(id), &r);
    let front = |id: Id| move || sys::foreground() == id;

    let a = open_one();
    log.see("sozinha ocupa tudo", is(a, area));
    let b = open_one();
    let half = (area.w - s.gap) / 2;
    let (ra, rb) = (Rect { w: half, ..area }, Rect::new(area.x + half + s.gap, area.y, area.w - half - s.gap, area.h));
    log.see("a segunda divide com a primeira", || is(a, ra)() && is(b, rb)());
    let c = open_one();
    let low = (area.h - s.gap) / 2;
    let (rb, rc) = (Rect { h: low, ..rb }, Rect::new(rb.x, rb.y + low + s.gap, rb.w, area.h - low - s.gap));
    let home = || is(a, ra)() && is(b, rb)() && is(c, rc)();
    log.see("a terceira divide com a segunda", home);

    for (name, id) in [("esquerda", a), ("direita em cima", b), ("direita embaixo", c)] {
        tell(Do::Reach(id));
        log.see(&format!("{name}: foco"), front(id));
        tell(Do::Toggle(State::Max));
        log.see(&format!("{name}: alt+t maximiza"), || zoomed(id));
        tell(Do::Toggle(State::Max));
        log.see(&format!("{name}: alt+t de novo volta ao lugar"), home);
    }
    for _ in 0..7 {
        tell(Do::Toggle(State::Max));
        std::thread::sleep(Duration::from_millis(30));
    }
    log.see("alt+t sete vezes depressa", || zoomed(c));
    tell(Do::Toggle(State::Max));
    log.see("e mais uma", home);
    tell(Do::Toggle(State::Full));
    log.see("tela cheia", || outer(c).covers(&s.all));
    tell(Do::Toggle(State::Full));
    log.see("volta da tela cheia", home);
    tell(Do::Toggle(State::Float));
    log.see("flutua, e a outra usa o espaço", || !home() && is(b, Rect { h: area.h, ..rb })());
    tell(Do::Toggle(State::Float));
    log.see("volta de flutuar", home);

    let whole = |id: Id| move || near(&outer(id), &s.all) && unsafe { GetWindowLongPtrW(win(id), GWL_EXSTYLE) } as u32 & WS_EX_LAYERED.0 == 0;
    let close = |id: Id| { let _ = unsafe { PostMessageW(win(id), WM_CLOSE, WPARAM(0), LPARAM(0)) }; };
    let game = open_as(WS_POPUP, s.all);
    log.see("um jogo que já abre em tela cheia fica nela", whole(game));
    tell(Do::Reach(a));
    log.see("e também sem o foco", || front(a)() && whole(game)());
    close(game);
    log.see("fechado, as outras estão no lugar", home);
    // The usual one: a window that only then takes the screen
    let game = open_one();
    std::thread::sleep(Duration::from_millis(60));
    unsafe {
        SetWindowLongPtrW(win(game), GWL_STYLE, (WS_POPUP | WS_VISIBLE).0 as isize);
        let _ = SetWindowPos(win(game), None, s.all.x, s.all.y, s.all.w, s.all.h, SWP_NOZORDER | SWP_FRAMECHANGED);
    }
    log.see("um que abre pequeno e toma a tela logo depois fica nela", whole(game));
    close(game);
    log.see("e as outras voltam", home);
    // Like the client of League of Legends: with edges only for a moment, and it only draws one size
    let client = open_as(WS_OVERLAPPEDWINDOW, Rect::new(295, 196, 1280, 720));
    std::thread::sleep(Duration::from_millis(120));
    unsafe {
        SetWindowLongPtrW(win(client), GWL_STYLE, (WS_POPUP | WS_VISIBLE | WS_MINIMIZEBOX).0 as isize);
        let _ = SetWindowPos(win(client), None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
    }
    let own_size = || (outer(client).w, outer(client).h) == (1280, 720) && !zoomed(client) && home();
    log.see("um cliente de jogo, de tamanho fixo, fica com o tamanho dele e solto", own_size);
    tell(Do::Reach(client));
    for state in [State::Max, State::Full, State::Float] {
        tell(Do::Toggle(state));
    }
    tell(Do::Width(10.0));
    log.see("e nenhum atalho muda isso", own_size);
    tell(Do::Reach(a));
    log.see("sem o foco, não deixa ver através dele", || front(a)() && own_size() && unsafe { GetWindowLongPtrW(win(client), GWL_EXSTYLE) } as u32 & WS_EX_LAYERED.0 == 0);
    close(client);
    log.see("e fecha", home);
    let client = open_one();
    std::thread::sleep(Duration::from_millis(120));
    unsafe {
        SetWindowLongPtrW(win(client), GWL_STYLE, (WS_POPUP | WS_VISIBLE | WS_MINIMIZEBOX).0 as isize);
        let _ = SetWindowPos(win(client), None, 200, 200, 1024, 576, SWP_NOZORDER | SWP_FRAMECHANGED);
    }
    log.see("outro, que só escolhe o tamanho depois, fica com ele", || (outer(client).w, outer(client).h) == (1024, 576) && home());
    close(client);
    log.see("e fecha também", home);

    let show = |id: Id, how| { let _ = unsafe { ShowWindowAsync(win(id), how) }; };
    show(b, SW_MINIMIZE);
    log.see("minimizada pelo botão dela", || iconic(b) && is(c, Rect { y: rb.y, h: area.h, ..rc })());
    show(b, SW_RESTORE);
    log.see("e volta", home);
    show(a, SW_MAXIMIZE);
    log.see("maximizada pelo botão dela", || zoomed(a) && is(b, rb)());
    show(a, SW_RESTORE);
    log.see("e volta", home);
    let _ = unsafe { SetWindowPos(win(a), None, 500, 500, 400, 400, SWP_NOZORDER | SWP_NOACTIVATE) };
    log.see("saiu do lugar sozinha: volta", || home());

    let name = || told.lock().unwrap().as_ref().and_then(|wm| wm.workspaces.iter().find(|w| w.focused).map(|w| w.name.clone())).unwrap_or_default();
    // With the mouse in the other monitor, which must not take the focus with it
    if let Some(t) = super::screens().get(1) {
        let _ = unsafe { SetCursorPos(t.free.middle().0, t.free.middle().1) };
    }
    tell(Do::Space(4));
    log.see("workspace 5: as três somem", || [a, b, c].iter().all(|i| cloaked(*i)) && name() == "5" && is_desktop(sys::foreground()));
    let saved = std::fs::read_to_string(&state_file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or_default();
    log.see("o arquivo de resgate tem as três", || { let l = left(&saved); [a, b, c].iter().all(|i| l.contains(i)) });
    let d = open_one();
    log.see("uma nova abre nele, sozinha", || is(d, area)() && cloaked(a));
    tell(Do::Last);
    log.see("volta para o 1", || home() && cloaked(d) && name() == "1");
    tell(Do::Reach(d));
    log.see("chamar a do 5 leva até ela", || front(d)() && cloaked(a) && name() == "5");
    let _ = unsafe { PostMessageW(win(d), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    log.see("fechada, continua no 5", || name() == "5" && cloaked(a) && cloaked(b) && cloaked(c));
    tell(Do::Space(0));
    log.see("workspace 1 de novo", home);

    tell(Do::Reach(b));
    tell(Do::Focus(Dir::Left));
    log.see("foco para a esquerda", front(a));
    tell(Do::Move(Dir::Right));
    log.see("troca de lugar com a da direita", || inner(a).x > ra.x + 100 && (is(b, ra)() || is(c, ra)()));
    tell(Do::Move(Dir::Left));
    log.see("e destroca", home);
    if let Some(t) = super::screens().get(1).copied() {
        tell(Do::Send(1));
        log.see("vai para o outro monitor inteiro", is(a, Rect::new(t.free.x + t.gap, t.free.y + t.gap, t.free.w - 2 * t.gap, t.free.h - 2 * t.gap)));
        tell(Do::Toggle(State::Max));
        log.see("maximiza nele", || zoomed(a) && t.all.has(inner(a).middle()));
        tell(Do::Toggle(State::Max));
        log.see("os do primeiro não mudam", || is(b, Rect { x: area.x, w: area.w, ..rb })() && is(c, Rect { x: area.x, w: area.w, ..rc })());
    }

    let press = |k: VIRTUAL_KEY, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
    for (name, last) in [("o atalho do teclado chega", VK_F24), ("também o que outro programa já tem", VK_F23)] {
        let (was, all) = (zoomed(a), [VK_CONTROL, VK_MENU, VK_SHIFT, last]);
        let keys: Vec<INPUT> = all.iter().map(|k| press(*k, false)).chain(all.iter().rev().map(|k| press(*k, true))).collect();
        unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
        log.see(name, || zoomed(a) != was && !STOLEN.load(Ordering::Relaxed));
    }

    tell(Do::Space(6));
    std::thread::sleep(Duration::from_millis(300));
    let hid = cloaked(a) || cloaked(b);
    stop();
    log.see("ao terminar, todas aparecem", || hid && [a, b, c].iter().all(|i| !cloaked(*i)) && !state_file.exists());
    let problem = thread.join().ok().flatten();
    let _ = writeln!(log.0, "{} falhas, atalhos: {problem:?}", log.1);
    let _ = unsafe { SetForegroundWindow(win(before)) };
    let _ = std::fs::write(out, log.0);
}
