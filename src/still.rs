//! The frozen screen of `shot.rs`: what is picked on it, and how that is drawn. It knows nothing of
//! windows. Everything is in pixels of the screen, which may be negative, and never in points.
use crate::lang::Tr;
use crate::{colors, settings, themes};
use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::core::HSTRING;

/// A mouse that moves less than this between going down and up only clicked, in points
const STILL: f64 = 4.0;
/// Lines in the magnifier, and points for each of its pixels. Its columns fill the panel
const LINES: i32 = 13;
const ZOOM: f64 = 8.0;
/// Inside the panel of the magnifier, and from it to the mouse
const PAD: f64 = 8.0;
const AWAY: f64 = 20.0;
const HINT: Tr = Tr("Enter: tela  Esc: sair", "Enter: screen  Esc: exit");
/// What the T key changes to
const TO_WORDS: Tr = Tr("T: copiar o texto", "T: copy the text");
const TO_PICTURE: Tr = Tr("T: copiar a imagem", "T: copy the picture");

/// What is done with what is picked
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    Picture,
    /// The text in it (`words.rs`)
    Words,
    /// It will be recorded
    Film,
}

pub fn size(r: &RECT) -> (i32, i32) {
    (r.right - r.left, r.bottom - r.top)
}

pub fn empty(r: &RECT) -> bool {
    r.right <= r.left || r.bottom <= r.top
}

pub fn within(r: &RECT, (x, y): (i32, i32)) -> bool {
    (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y)
}

/// What both have. It may be `empty`
pub fn common(a: &RECT, b: &RECT) -> RECT {
    RECT { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) }
}

/// The smallest one with both
pub fn both(a: &RECT, b: &RECT) -> RECT {
    RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }
}

fn grown(r: &RECT, by: i32) -> RECT {
    RECT { left: r.left - by, top: r.top - by, right: r.right + by, bottom: r.bottom + by }
}

/// Pixels that both GDI and we can write: 0xrrggbb each, top to bottom
pub struct Paper {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    pub wide: i32,
    pub tall: i32,
}

impl Paper {
    pub fn new(wide: i32, tall: i32) -> Option<Paper> {
        if wide < 1 || tall < 1 {
            return None;
        }
        let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: wide, biHeight: -tall, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        unsafe {
            let bitmap = CreateDIBSection(None, &BITMAPINFO { bmiHeader: header, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, bitmap);
            Some(Paper { dc, bitmap, old, bits: bits as _, wide, tall })
        }
    }

    fn len(&self) -> usize {
        self.wide as usize * self.tall as usize
    }

    pub fn px(&self) -> &[u32] {
        unsafe { std::slice::from_raw_parts(self.bits, self.len()) }
    }

    pub fn px_mut(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.len()) }
    }

    /// A part of a line
    fn line(&self, y: i32, from: i32, to: i32) -> &[u32] {
        &self.px()[y as usize * self.wide as usize..][from as usize..to as usize]
    }

    /// The same, to write on it
    fn line_mut(&mut self, y: i32, from: i32, to: i32) -> &mut [u32] {
        let wide = self.wide as usize;
        &mut self.px_mut()[y as usize * wide..][from as usize..to as usize]
    }
}

impl Drop for Paper {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap);
        }
    }
}

/// What was taken: blue, green, red and 255 for each pixel, top to bottom
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub wide: i32,
    pub tall: i32,
    pub px: Vec<u8>,
}

/// The colors and the letters, for a monitor
pub struct Look {
    bg: u32,
    ink: u32,
    faint: u32,
    line: u32,
    accent: u32,
    scale: f64,
    font: HFONT,
    /// Of a line of text
    high: i32,
    radius: f32,
    /// Columns of the magnifier, always odd: one is in the middle
    columns: i32,
}

impl Look {
    pub fn new(scale: f64) -> Look {
        let (s, t) = (settings::now(), themes::now());
        let high = -(12.0 * s.text as f64 / 100.0 * scale).round() as i32;
        unsafe {
            let font = CreateFontW(high, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET.0 as u32, 0, 0, ANTIALIASED_QUALITY.0 as u32, 0, &HSTRING::from(s.font));
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, font);
            let mut most = SIZE::default();
            for text in [HINT.now(), TO_WORDS.now(), TO_PICTURE.now(), &sized(Aim::Words, (99999, 99999))] {
                let mut size = SIZE::default();
                let _ = GetTextExtentPoint32W(dc, &text.encode_utf16().collect::<Vec<_>>(), &mut size);
                most = SIZE { cx: most.cx.max(size.cx), cy: most.cy.max(size.cy) };
            }
            SelectObject(dc, old);
            let _ = DeleteDC(dc);
            let zoom = Look::zoom(scale);
            let columns = (most.cx as u32).div_ceil(zoom as u32) as i32 | 1;
            let accent = colors::legible(s.accent, t.bg, 4.4);
            Look { bg: t.bg, ink: t.ink, faint: t.muted, line: t.line, accent, scale, font, high: most.cy, radius: s.radius as f32 * 0.6 * scale as f32, columns }
        }
    }

    fn zoom(scale: f64) -> i32 {
        (ZOOM * scale).round().max(2.0) as i32
    }

    fn px(&self, points: f64) -> i32 {
        (points * self.scale).round() as i32
    }

    /// Of the panel with the magnifier and these lines of text
    fn panel(&self, lines: i32) -> (i32, i32) {
        let (zoom, pad) = (Look::zoom(self.scale), self.px(PAD));
        (self.columns * zoom + 2 * pad, LINES * zoom + 3 * pad + lines * self.high)
    }
}

impl Drop for Look {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.font) };
    }
}

pub struct Still {
    /// All the monitors
    pub all: RECT,
    pub shot: Paper,
    /// The same, darker
    pub dim: Paper,
    /// Each monitor, and how it draws
    pub screens: Vec<(RECT, Look)>,
    /// From the front to the back
    windows: Vec<RECT>,
    mouse: (i32, i32),
    /// Where the button went down
    from: Option<(i32, i32)>,
    dragging: bool,
    aim: Aim,
}

/// The size of what is picked, and that it is the text, if it is
fn sized(aim: Aim, (wide, tall): (i32, i32)) -> String {
    match aim {
        Aim::Words => tr!("Texto  {wide} × {tall}", "Text  {wide} × {tall}"),
        _ => format!("{wide} × {tall}"),
    }
}

impl Still {
    /// Nothing is in the picture yet
    pub fn new(screens: &[(RECT, f64)], windows: Vec<RECT>, mouse: (i32, i32)) -> Option<Still> {
        let all = screens.iter().map(|s| s.0).reduce(|a, b| both(&a, &b))?;
        let (wide, tall) = size(&all);
        let screens = screens.iter().map(|s| (s.0, Look::new(s.1))).collect();
        let windows = windows.iter().map(|w| common(w, &all)).filter(|w| !empty(w)).collect();
        Some(Still { all, shot: Paper::new(wide, tall)?, dim: Paper::new(wide, tall)?, screens, windows, mouse, from: None, dragging: false, aim: Aim::Picture })
    }

    /// What is picked will be recorded, and not photographed
    pub fn redden(&mut self) {
        self.aim = Aim::Film;
        self.screens.iter_mut().for_each(|s| s.1.accent = crate::record::RED);
    }

    pub fn aim(&self) -> Aim {
        self.aim
    }

    /// From the picture to the text in it, and back. A recording stays one
    pub fn turn(&mut self) {
        self.aim = match self.aim {
            Aim::Picture => Aim::Words,
            Aim::Words => Aim::Picture,
            Aim::Film => Aim::Film,
        };
    }

    /// Makes the darker one of this part
    pub fn darken(&mut self, part: &RECT) {
        let (from, to) = (part.left - self.all.left, part.right - self.all.left);
        for y in part.top - self.all.top..part.bottom - self.all.top {
            for (to, from) in self.dim.line_mut(y, from, to).iter_mut().zip(self.shot.line(y, from, to)) {
                // 7/16 of each color, without looking at them one by one
                *to = (from >> 1 & 0x7f7f7f) - (from >> 4 & 0x0f0f0f);
            }
        }
    }

    /// The monitor with the mouse
    pub fn screen(&self) -> usize {
        self.screens.iter().position(|s| within(&s.0, self.mouse)).unwrap_or(0)
    }

    pub fn move_to(&mut self, mouse: (i32, i32)) {
        // It goes on being heard out of the monitors while the button is down
        self.mouse = (mouse.0.clamp(self.all.left, self.all.right - 1), mouse.1.clamp(self.all.top, self.all.bottom - 1));
        if let Some(from) = self.from {
            let far = self.screens[self.screen()].1.px(STILL);
            self.dragging |= (self.mouse.0 - from.0).abs().max((self.mouse.1 - from.1).abs()) >= far;
        }
    }

    pub fn press(&mut self) {
        (self.from, self.dragging) = (Some(self.mouse), false);
    }

    pub fn pressed(&self) -> bool {
        self.from.is_some()
    }

    /// What letting go of the button takes. Both corners of what was dragged are in it
    pub fn picked(&self) -> RECT {
        let (x, y) = self.mouse;
        match self.from.filter(|_| self.dragging) {
            Some((a, b)) => RECT { left: a.min(x), top: b.min(y), right: a.max(x) + 1, bottom: b.max(y) + 1 },
            None => self.windows.iter().find(|w| within(w, self.mouse)).copied().unwrap_or(self.screens[self.screen()].0),
        }
    }

    /// Beside the mouse, at the side where there is room
    fn panel(&self) -> RECT {
        let (screen, look) = &self.screens[self.screen()];
        let ((wide, tall), away) = (look.panel(if self.aim == Aim::Film { 2 } else { 3 }), look.px(AWAY));
        let place = |at: i32, long: i32, end: i32| if at + away + long <= end { at + away } else { at - away - long };
        let (left, top) = (place(self.mouse.0, wide, screen.right).max(screen.left), place(self.mouse.1, tall, screen.bottom).max(screen.top));
        RECT { left, top, right: left + wide, bottom: top + tall }
    }

    fn thick(&self) -> i32 {
        self.screens[self.screen()].1.px(2.0).max(1)
    }

    /// All that is different from the dark picture: to be drawn again when it changes
    pub fn marked(&self) -> RECT {
        common(&both(&grown(&self.picked(), self.thick()), &self.panel()), &self.all)
    }

    /// Draws `part` of the screen at the corner of `to`
    pub fn draw(&self, to: &mut Paper, part: &RECT) {
        let part = common(part, &self.all);
        let part = common(&part, &RECT { left: part.left, top: part.top, right: part.left + to.wide, bottom: part.top + to.tall });
        if empty(&part) {
            return;
        }
        let picked = self.picked();
        let light = common(&picked, &part);
        for y in part.top..part.bottom {
            let at = y - self.all.top;
            to.line_mut(y - part.top, 0, part.right - part.left).copy_from_slice(self.dim.line(at, part.left - self.all.left, part.right - self.all.left));
            if !empty(&light) && (light.top..light.bottom).contains(&y) {
                to.line_mut(y - part.top, light.left - part.left, light.right - part.left).copy_from_slice(self.shot.line(at, light.left - self.all.left, light.right - self.all.left));
            }
        }
        let look = &self.screens[self.screen()].1;
        // Around what is picked, or inside of it at the end of the screen
        let outer = common(&grown(&picked, self.thick()), &self.all);
        let inner = grown(&outer, -self.thick());
        for r in [RECT { bottom: inner.top, ..outer }, RECT { top: inner.bottom, ..outer }, RECT { right: inner.left, ..outer }, RECT { left: inner.right, ..outer }] {
            fill(to, &part, &r, look.accent);
        }
        let panel = self.panel();
        if !empty(&common(&panel, &part)) {
            self.draw_panel(to, &part, &panel, look);
        }
    }

    fn draw_panel(&self, to: &mut Paper, part: &RECT, panel: &RECT, look: &Look) {
        round(to, part, panel, look.radius, look.line);
        round(to, part, &grown(panel, -1), look.radius - 1.0, look.bg);
        let (zoom, pad) = (Look::zoom(look.scale), look.px(PAD));
        let picked = self.picked();
        let (left, top) = (panel.left + pad, panel.top + pad);
        for i in 0..look.columns * LINES {
            let (column, line) = (i % look.columns, i / look.columns);
            let (x, y) = (self.mouse.0 + column - look.columns / 2, self.mouse.1 + line - LINES / 2);
            let cell = RECT { left: left + column * zoom, top: top + line * zoom, right: left + (column + 1) * zoom, bottom: top + (line + 1) * zoom };
            let from = if within(&picked, (x, y)) { &self.shot } else { &self.dim };
            let color = if within(&self.all, (x, y)) { from.line(y - self.all.top, x - self.all.left, x - self.all.left + 1)[0] } else { look.bg };
            if (x, y) == self.mouse {
                fill(to, part, &cell, look.accent);
                fill(to, part, &grown(&cell, -(zoom / 4)), color);
            } else {
                fill(to, part, &cell, color);
            }
        }
        let y = top + LINES * zoom + pad;
        write(to, part, (left, y), &sized(self.aim, size(&picked)), look, if self.aim == Aim::Words { look.accent } else { look.ink });
        write(to, part, (left, y + look.high), HINT.now(), look, look.faint);
        match self.aim {
            Aim::Picture => write(to, part, (left, y + 2 * look.high), TO_WORDS.now(), look, look.faint),
            Aim::Words => write(to, part, (left, y + 2 * look.high), TO_PICTURE.now(), look, look.faint),
            Aim::Film => {}
        }
    }

    pub fn cut(&self, part: &RECT) -> Option<Cut> {
        let part = common(part, &self.all);
        if empty(&part) {
            return None;
        }
        let (wide, tall) = size(&part);
        let mut px = Vec::with_capacity(wide as usize * tall as usize * 4);
        for y in part.top..part.bottom {
            let line = self.shot.line(y - self.all.top, part.left - self.all.left, part.right - self.all.left);
            // Whatever GDI left there, no program should see through it
            px.extend(line.iter().flat_map(|p| (p | 0xff00_0000).to_le_bytes()));
        }
        Some(Cut { wide, tall, px })
    }
}

fn fill(to: &mut Paper, part: &RECT, r: &RECT, color: u32) {
    let r = common(r, part);
    if !empty(&r) {
        (r.top..r.bottom).for_each(|y| to.line_mut(y - part.top, r.left - part.left, r.right - part.left).fill(color));
    }
}

/// With round corners, smooth
fn round(to: &mut Paper, part: &RECT, r: &RECT, radius: f32, color: u32) {
    let shown = common(r, part);
    if empty(&shown) {
        return;
    }
    let radius = radius.max(0.0).min((r.right - r.left).min(r.bottom - r.top) as f32 / 2.0);
    // How far the middle of a pixel is into a corner
    let into = |at: i32, from: i32, to: i32| (radius - (at - from).min(to - 1 - at) as f32 - 0.5).max(0.0);
    for y in shown.top..shown.bottom {
        let deep = into(y, r.top, r.bottom);
        for (x, p) in (shown.left..).zip(to.line_mut(y - part.top, shown.left - part.left, shown.right - part.left)) {
            let much = (radius - into(x, r.left, r.right).hypot(deep) + 0.5).clamp(0.0, 1.0);
            *p = if much >= 1.0 { color } else { colors::mix(*p & 0xffffff, color, much) };
        }
    }
}

fn write(to: &mut Paper, part: &RECT, at: (i32, i32), text: &str, look: &Look, color: u32) {
    let [_, r, g, b] = color.to_be_bytes();
    unsafe {
        let old = SelectObject(to.dc, look.font);
        SetBkMode(to.dc, TRANSPARENT);
        SetTextColor(to.dc, COLORREF(u32::from_le_bytes([r, g, b, 0])));
        let _ = TextOutW(to.dc, at.0 - part.left, at.1 - part.top, &text.encode_utf16().collect::<Vec<_>>());
        SelectObject(to.dc, old);
        // The next ones write on it without GDI
        let _ = GdiFlush();
    }
}

/// The letters of Metal, which are not installed, for GDI. Only this program sees them
pub fn load_font() {
    let (font, count) = (rune_theme_opencode::FONTS[1], 0u32);
    unsafe { AddFontMemResourceEx(font.as_ptr() as _, font.len() as u32, None, &count) };
}

/// A made-up screen, with two windows on it
#[cfg(any(test, debug_assertions))]
pub fn pretend(screens: &[(RECT, f64)], mouse: (i32, i32)) -> Still {
    let all = screens.iter().map(|s| s.0).reduce(|a, b| both(&a, &b)).unwrap();
    let at = |l: i32, t: i32, r: i32, b: i32| RECT { left: all.left + l, top: all.top + t, right: all.left + r, bottom: all.top + b };
    let windows = vec![at(300, 220, 1100, 760), at(700, 120, 1500, 600)];
    let mut still = Still::new(screens, windows.clone(), mouse).unwrap();
    let (wide, tall) = size(&all);
    for (i, p) in still.shot.px_mut().iter_mut().enumerate() {
        let (x, y) = (i as i32 % wide, i as i32 / wide);
        *p = ((40 + x * 120 / wide) as u32) << 16 | ((60 + y * 120 / tall) as u32) << 8 | 150;
    }
    for (w, paper) in windows.iter().rev().zip([0xf4f4f4, 0x20242c]) {
        fill(&mut still.shot, &all, w, paper);
        fill(&mut still.shot, &all, &RECT { bottom: w.top + 32, ..*w }, 0x8090a0);
        for line in 0..12 {
            let top = w.top + 60 + line * 30;
            fill(&mut still.shot, &all, &RECT { left: w.left + 30, top, right: w.right - 60 - line * 23 % 170, bottom: top + 9 }, 0x7a8290);
        }
    }
    still.darken(&all);
    still
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: RECT = RECT { left: -1600, top: -200, right: 0, bottom: 700 };
    const MAIN: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };

    fn two() -> Still {
        pretend(&[(MAIN, 1.0), (LEFT, 1.5)], (-1500, 0))
    }

    /// Red, green and blue at a place of the screen
    fn at(s: &Still, paper: &Paper, (x, y): (i32, i32)) -> u32 {
        paper.line(y - s.all.top, x - s.all.left, x - s.all.left + 1)[0] & 0xffffff
    }

    #[test]
    fn a_drag_has_both_corners_whatever_its_way() {
        let mut s = two();
        assert_eq!(s.all, RECT { left: -1600, top: -200, right: 1920, bottom: 1080 });
        for (from, to) in [((-20, 30), (79, 129)), ((79, 129), (-20, 30)), ((79, 30), (-20, 129))] {
            s.move_to(from);
            s.press();
            s.move_to(to);
            assert_eq!(s.picked(), RECT { left: -20, top: 30, right: 80, bottom: 130 });
        }
        // Out of the monitors it stops at their end
        s.move_to((-9999, 9999));
        assert_eq!(s.picked(), RECT { left: -1600, top: 30, right: 80, bottom: 1080 });
        // Back where it started it is still a drag, of one pixel
        s.move_to((79, 30));
        assert_eq!(size(&s.picked()), (1, 1));
    }

    #[test]
    fn a_click_takes_the_window_in_front_or_the_monitor() {
        let mut s = two();
        // Both windows are here
        s.move_to((-1600 + 800, -200 + 300));
        let front = RECT { left: -1300, top: 20, right: -500, bottom: 560 };
        assert_eq!(s.picked(), front);
        s.press();
        s.move_to((-1600 + 802, -200 + 303));
        assert_eq!(s.picked(), front, "the hand trembled");
        let mut s = two();
        assert_eq!((s.picked(), s.screen()), (LEFT, 1));
        s.move_to((1000, 500));
        assert_eq!((s.picked(), s.screen()), (MAIN, 0));
    }

    #[test]
    fn the_cut_is_the_screen_pixel_by_pixel() {
        let s = two();
        let part = RECT { left: -3, top: 10, right: 4, bottom: 15 };
        let cut = s.cut(&part).unwrap();
        assert_eq!((cut.wide, cut.tall, cut.px.len()), (7, 5, 7 * 5 * 4));
        for (i, p) in cut.px.chunks_exact(4).enumerate() {
            let want = at(&s, &s.shot, (part.left + i as i32 % 7, part.top + i as i32 / 7));
            assert_eq!([p[2], p[1], p[0], p[3]], [(want >> 16) as u8, (want >> 8) as u8, want as u8, 255]);
        }
        assert!(s.cut(&RECT { left: 5000, top: 0, right: 5010, bottom: 10 }).is_none());
        assert_eq!(s.cut(&grown(&s.all, 50)).map(|c| (c.wide, c.tall)), Some(size(&s.all)));
    }

    #[test]
    fn only_what_is_marked_is_not_dark() {
        let mut s = two();
        s.move_to((-1200, 0));
        s.press();
        s.move_to((-700, 250));
        let (marked, picked) = (s.marked(), s.picked());
        let mut whole = Paper::new(s.shot.wide, s.shot.tall).unwrap();
        s.draw(&mut whole, &s.all.clone());
        let mut light = 0;
        for y in (s.all.top..s.all.bottom).step_by(7) {
            for x in (s.all.left..s.all.right).step_by(7) {
                let drawn = at(&s, &whole, (x, y));
                if !within(&marked, (x, y)) {
                    assert_eq!(drawn, at(&s, &s.dim, (x, y)), "{x} {y}");
                } else if within(&picked, (x, y)) && !within(&s.panel(), (x, y)) {
                    light += 1;
                    assert_eq!(drawn, at(&s, &s.shot, (x, y)), "{x} {y}");
                }
            }
        }
        assert!(light > 1000);
        // A part alone is the same as in the whole
        let part = RECT { left: picked.right - 40, top: picked.bottom - 40, right: picked.right + 260, bottom: picked.bottom + 200 };
        let mut small = Paper::new(300, 240).unwrap();
        s.draw(&mut small, &part);
        for y in 0..240 {
            for x in 0..300 {
                assert_eq!(small.line(y, x, x + 1)[0] & 0xffffff, at(&s, &whole, (part.left + x, part.top + y)), "{x} {y}");
            }
        }
    }

    #[test]
    fn the_magnifier_stays_on_the_monitor_and_off_the_mouse() {
        let mut s = two();
        for mouse in [(0, 0), (1919, 1079), (0, 1079), (1919, 0), (-1, 100), (-1600, -200), (-1, 699)] {
            s.move_to(mouse);
            let (p, screen) = (s.panel(), s.screens[s.screen()].0);
            assert_eq!(common(&p, &screen), p, "{mouse:?}");
            assert!(!within(&p, mouse), "{mouse:?}");
        }
    }

    #[test]
    fn the_key_goes_to_the_text_and_back() {
        let mut s = two();
        let panel = s.panel();
        let aims = [(); 3].map(|_| { s.turn(); s.aim() });
        assert_eq!((aims, s.panel()), ([Aim::Words, Aim::Picture, Aim::Words], panel));
        // Not in a recording, whose panel does not speak of it
        s.redden();
        s.turn();
        assert_eq!(s.aim(), Aim::Film);
        assert!(size(&s.panel()).1 < size(&panel).1);
    }

    #[test]
    fn dark_is_darker_and_never_wraps() {
        let mut s = pretend(&[(RECT { left: 0, top: 0, right: 2000, bottom: 1000 }, 1.0)], (0, 0));
        s.shot.px_mut()[..4].copy_from_slice(&[0xffffffff, 0, 0xff0000, 0xff10ff01]);
        s.darken(&RECT { left: 0, top: 0, right: 4, bottom: 1 });
        assert_eq!(s.dim.px()[..4], [0x707070, 0, 0x700000, 0x077000]);
    }
}
