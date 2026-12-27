//! Where each window goes, in Metal's own window manager. Nothing here knows Windows: `tiler.rs`
//! tells what happens and does what comes out of `places`.
//!
//! The windows of a workspace are in a line, and its layout tells the place of each one, whatever
//! they are and whoever came first. A window keeps its place in the line for as long as it is open,
//! also in full screen, minimized or floating: that is why it always comes back to where it was.
use serde_json::{Value, json};
use std::collections::HashMap;

pub type Id = isize;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn has(&self, (x, y): (i32, i32)) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }
    pub fn covers(&self, o: &Rect) -> bool {
        self.x <= o.x && self.y <= o.y && self.right() >= o.right() && self.bottom() >= o.bottom()
    }
    pub fn middle(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
    fn less(&self, by: i32) -> Rect {
        Rect::new(self.x + by, self.y + by, (self.w - 2 * by).max(1), (self.h - 2 * by).max(1))
    }
    /// The same size, in the middle of `area` and never bigger than it
    pub fn centered(&self, area: &Rect) -> Rect {
        let (w, h) = (self.w.min(area.w), self.h.min(area.h));
        Rect::new(area.x + (area.w - w) / 2, area.y + (area.h - h) / 2, w, h)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

impl Dir {
    /// How far `to` is from `from` in this direction, if it is there at all
    fn far(self, from: &Rect, to: &Rect) -> Option<i32> {
        let (gap, beside) = match self {
            Dir::Left => (from.x - to.right(), true),
            Dir::Right => (to.x - from.right(), true),
            Dir::Up => (from.y - to.bottom(), false),
            Dir::Down => (to.y - from.bottom(), false),
        };
        let meets = if beside { from.y < to.bottom() && to.y < from.bottom() } else { from.x < to.right() && to.x < from.right() };
        (gap >= 0 && meets).then_some(gap)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Tiled,
    Max,
    Full,
    Min,
    Float,
}

const STATES: [State; 5] = [State::Tiled, State::Max, State::Full, State::Min, State::Float];

impl State {
    /// Whether the others leave room for it
    fn room(self) -> bool {
        matches!(self, State::Tiled | State::Max | State::Full)
    }
}

/// How the windows of a workspace divide the room. On a monitor that is taller than wide, all but
/// columns and rows lie on their side
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Layout {
    /// The first takes half, the second half of what is left, each time in the other direction
    #[default]
    Fibonacci,
    /// The first takes half, and the others share the rest, one over the other
    Main,
    Columns,
    Rows,
    Grid,
}

impl Layout {
    pub const ALL: [(&str, Layout); 5] =
        [("fibonacci", Layout::Fibonacci), ("main", Layout::Main), ("columns", Layout::Columns), ("rows", Layout::Rows), ("grid", Layout::Grid)];

    pub fn read(name: &str) -> Option<Layout> {
        Self::ALL.iter().find(|l| l.0 == name).map(|l| l.1)
    }
    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|l| l.1 == self).map_or("", |l| l.0)
    }

    /// How to divide the room of the windows `from..to` of `all`: one over the other or not, where
    /// the second part starts, and how many equal parts there are, of which the first takes one
    fn cut(self, from: usize, to: usize, all: usize, tall: bool) -> (bool, usize, usize) {
        let even = |stacked| (stacked, from + 1, to - from);
        match self {
            Layout::Fibonacci => (tall ^ (from % 2 == 1), from + 1, 2),
            Layout::Main if from == 0 => (tall, 1, 2),
            Layout::Main => even(!tall),
            Layout::Columns => even(false),
            Layout::Rows => even(true),
            Layout::Grid => {
                // The last columns take what is left over, so the first windows are the big ones
                let columns = (1..).find(|c| c * c >= all).unwrap_or(1);
                let (n, end) = (1..=columns).map(|n| (n, n * all / columns)).find(|c| c.1 > from).unwrap_or((columns, all));
                if end < to { (tall, end, columns + 1 - n) } else { even(!tall) }
            }
        }
    }
}

/// One division of the room: the windows before `at` on one side, and from it on, on the other
#[derive(Clone, Copy, Debug)]
struct Cut {
    from: usize,
    at: usize,
    to: usize,
    stacked: bool,
    area: Rect,
    share: f32,
}

/// The least a window can take of what it divides with another
const LEAST: f32 = 0.1;

fn divide(area: Rect, stacked: bool, share: f32, gap: i32) -> [Rect; 2] {
    let Rect { x, y, w, h } = area;
    let long = if stacked { h } else { w };
    // Too small for the gap too: the windows matter more
    let gap = gap.min(long - 2).max(0);
    let all = (long - gap).max(2);
    let one = ((all as f32 * share).round() as i32).clamp(1, all - 1);
    if stacked {
        [Rect::new(x, y, w, one), Rect::new(x, y + one + gap, w, all - one)]
    } else {
        [Rect::new(x, y, one, h), Rect::new(x + one + gap, y, all - one, h)]
    }
}

/// The windows of a workspace as Metal saved them until 0.1.1, when each could divide any other. The
/// biggest comes first, so that it stays the biggest
fn from_tree(v: &Value) -> Option<Vec<Id>> {
    fn walk(v: &Value, size: f64, out: &mut Vec<(f64, Id)>) -> Option<()> {
        if let Some(id) = v.as_i64() {
            out.push((size, id as Id));
            return Some(());
        }
        let share = v[1].as_f64()?;
        walk(&v[2], size * share, out)?;
        walk(&v[3], size * (1.0 - share), out)
    }
    let mut out = vec![];
    if !v.is_null() {
        walk(v, 1.0, &mut out)?;
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    Some(out.into_iter().map(|w| w.1).collect())
}

#[derive(Debug, Default, PartialEq)]
struct Space {
    /// Its windows in the order of their places, also those that are away. Only the ones born
    /// floating are not here
    line: Vec<Id>,
    layout: Layout,
    /// What was given another size: for each `Cut::at`, but for one, how much the first part takes
    shares: Vec<Option<f32>>,
    /// How many windows there were then. The columns of a grid change with it
    sized: usize,
    /// All its windows, the last one used first
    order: Vec<Id>,
    /// The monitor it was last on. One that is empty and not shown can go to any
    screen: Option<usize>,
}

impl Space {
    fn share(&self, at: usize, windows: usize) -> Option<f32> {
        let counts = self.layout != Layout::Grid || self.sized == windows;
        self.shares.get(at - 1).copied().flatten().filter(|_| counts)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Win {
    state: State,
    /// What it goes back to
    before: State,
    space: usize,
    /// Where it floats
    rect: Rect,
}

/// A monitor: all of it, and what the bar and the dock leave free
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub all: Rect,
    pub free: Rect,
    /// Around and between the windows
    pub gap: i32,
}

/// What a window should be on the screen
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Tile(Rect),
    /// With the place it takes when it is not maximized anymore
    Max(Rect),
    Full(Rect),
    Float(Rect),
    Min,
    /// In a workspace that is not shown
    Away,
}

pub const SPACES: usize = 9;

#[derive(Debug, PartialEq)]
pub struct World {
    pub screens: Vec<Screen>,
    spaces: Vec<Space>,
    wins: HashMap<Id, Win>,
    /// The workspace on each monitor
    shown: Vec<usize>,
    /// The monitor in use, and the workspace that was before this one
    at: usize,
    last: usize,
    pub focused: Option<Id>,
}

impl World {
    pub fn new(screens: Vec<Screen>) -> Self {
        let mut spaces: Vec<Space> = (0..SPACES).map(|_| Space::default()).collect();
        let shown: Vec<usize> = (0..screens.len().min(SPACES)).collect();
        shown.iter().for_each(|&i| spaces[i].screen = Some(i));
        World { screens, spaces, wins: HashMap::new(), shown, at: 0, last: 0, focused: None }
    }

    pub fn has(&self, id: Id) -> bool {
        self.wins.contains_key(&id)
    }
    /// The monitor in use
    pub fn here(&self) -> usize {
        self.at
    }
    /// The workspace on a monitor
    pub fn on(&self, screen: usize) -> usize {
        self.shown[screen]
    }
    pub fn ids(&self) -> Vec<Id> {
        self.wins.keys().copied().collect()
    }
    pub fn state(&self, id: Id) -> Option<State> {
        self.wins.get(&id).map(|w| w.state)
    }
    pub fn space(&self, id: Id) -> Option<usize> {
        self.wins.get(&id).map(|w| w.space)
    }
    /// The workspace in use
    pub fn current(&self) -> usize {
        self.shown[self.at]
    }
    pub fn is_shown(&self, id: Id) -> bool {
        self.space(id).is_some_and(|s| self.shown.contains(&s))
    }
    /// For each workspace: whether it has windows, is shown, and the monitor it is on
    pub fn overview(&self) -> Vec<(bool, bool, usize)> {
        self.spaces.iter().enumerate().map(|(i, s)| (!s.order.is_empty(), self.shown.contains(&i), s.screen.unwrap_or(self.at))).collect()
    }
    pub fn screen_at(&self, at: (i32, i32)) -> Option<usize> {
        self.screens.iter().position(|s| s.all.has(at))
    }

    fn screen_of(&self, space: usize) -> usize {
        self.spaces[space].screen.filter(|s| *s < self.screens.len()).unwrap_or(self.at)
    }

    /// The room of its windows. Alone, one takes it all, but for the gap
    fn area(&self, space: usize) -> (Rect, i32) {
        let s = self.screens[self.screen_of(space)];
        (s.free.less(s.gap), s.gap)
    }

    /// The windows that take room, in the order of their places
    fn placed(&self, space: usize) -> Vec<Id> {
        self.spaces[space].line.iter().copied().filter(|id| self.wins[id].state.room()).collect()
    }

    /// The place of each of `windows` windows, and each time the room was divided to get there: the
    /// bigger parts first
    fn lay(&self, space: usize, windows: usize) -> (Vec<Rect>, Vec<Cut>) {
        let ((area, gap), s) = (self.area(space), &self.spaces[space]);
        let (mut tiles, mut cuts, mut left) = (vec![], vec![], vec![(0, windows, area)]);
        while let Some((from, to, r)) = left.pop() {
            if to - from < 2 {
                tiles.extend((from < to).then_some(r));
                continue;
            }
            let (stacked, at, parts) = s.layout.cut(from, to, windows, area.h > area.w);
            let share = s.share(at, windows).unwrap_or_else(|| {
                let long = if stacked { r.h } else { r.w };
                (long - (parts as i32 - 1) * gap) as f32 / parts as f32 / (long - gap).max(1) as f32
            });
            cuts.push(Cut { from, at, to, stacked, area: r, share });
            let [one, two] = divide(r, stacked, share, gap);
            // The first one comes out first, so the tiles are in order
            left.extend([(at, to, two), (from, at, one)]);
        }
        (tiles, cuts)
    }

    /// The windows of a workspace that have a place of their own, and which
    fn tiles(&self, space: usize) -> Vec<(Id, Rect)> {
        let ids = self.placed(space);
        let tiles = self.lay(space, ids.len()).0;
        ids.into_iter().zip(tiles).collect()
    }

    pub fn tile(&self, id: Id) -> Option<Rect> {
        self.tiles(self.space(id)?).into_iter().find(|t| t.0 == id).map(|t| t.1)
    }

    pub fn places(&self) -> HashMap<Id, Place> {
        let mut out: HashMap<Id, Place> = self.wins.iter().map(|(id, w)| (*id, if w.state == State::Min { Place::Min } else { Place::Away })).collect();
        for &s in &self.shown {
            let tiles: HashMap<Id, Rect> = self.tiles(s).into_iter().collect();
            for id in &self.spaces[s].order {
                let (w, tile) = (&self.wins[id], tiles.get(id).copied());
                let place = match w.state {
                    State::Tiled => Place::Tile(tile.unwrap_or(w.rect)),
                    State::Max => Place::Max(tile.unwrap_or(w.rect)),
                    State::Full => Place::Full(self.screens[self.screen_of(s)].all),
                    State::Float => Place::Float(w.rect),
                    State::Min => Place::Min,
                };
                out.insert(*id, place);
            }
        }
        out
    }

    /// Gives a window the last place of its workspace
    fn plant(&mut self, id: Id) {
        let space = self.wins[&id].space;
        self.spaces[space].line.push(id);
    }

    fn uproot(&mut self, id: Id) {
        let Some(space) = self.space(id) else { return };
        let s = &mut self.spaces[space];
        s.line.retain(|o| *o != id);
        s.shares.truncate(s.line.len().saturating_sub(1));
        s.order.retain(|o| *o != id);
    }

    /// A new window. In the workspace in use, if none is told
    pub fn open(&mut self, id: Id, state: State, rect: Rect, space: Option<usize>) {
        if self.has(id) {
            return;
        }
        let space = space.filter(|s| *s < SPACES).unwrap_or_else(|| self.current());
        if self.spaces[space].screen.is_none() {
            self.spaces[space].screen = Some(self.at);
        }
        let before = if state == State::Float { State::Float } else { State::Tiled };
        self.wins.insert(id, Win { state, before, space, rect });
        if state != State::Float {
            self.plant(id);
        }
        self.spaces[space].order.push(id);
    }

    pub fn close(&mut self, id: Id) {
        self.uproot(id);
        self.wins.remove(&id);
        if self.focused == Some(id) {
            self.fall_back();
        }
    }

    /// The last window used in the workspace in use
    fn fall_back(&mut self) {
        let order = &self.spaces[self.current()].order;
        self.focused = order.iter().copied().find(|o| self.wins[o].state != State::Min);
    }

    fn show(&mut self, space: usize) {
        let old = self.current();
        if let Some(screen) = self.shown.iter().position(|s| *s == space) {
            self.at = screen;
        } else {
            self.at = self.screen_of(space);
            let hidden = std::mem::replace(&mut self.shown[self.at], space);
            if self.spaces[hidden].order.is_empty() {
                self.spaces[hidden].screen = None;
            }
            self.spaces[space].screen = Some(self.at);
        }
        if old != space {
            self.last = old;
        }
    }

    /// This window is the one in use now
    pub fn focus(&mut self, id: Id) {
        let Some(space) = self.space(id) else { return };
        self.show(space);
        self.touch(id);
        self.focused = Some(id);
    }

    /// The last one used in its workspace, which may not be shown
    pub fn touch(&mut self, id: Id) {
        let Some(space) = self.space(id) else { return };
        let order = &mut self.spaces[space].order;
        order.retain(|o| *o != id);
        order.insert(0, id);
    }

    /// Someone clicked where there is no window
    pub fn enter(&mut self, screen: usize) {
        if screen != self.at && screen < self.screens.len() {
            self.show(self.shown[screen]);
            self.focused = None;
        }
    }

    /// The mouse dropped a window here: over another one they change places, and on another monitor
    /// it goes there
    pub fn drop_at(&mut self, id: Id, at: (i32, i32)) {
        let Some(screen) = self.screen_at(at) else { return };
        let to = self.shown[screen];
        if self.space(id) != Some(to) {
            self.send(id, to);
            self.focus(id);
        } else if let Some((other, _)) = self.tiles(to).into_iter().find(|(o, r)| *o != id && r.has(at)) {
            self.swap(id, other);
        }
    }

    pub fn go(&mut self, space: usize) {
        self.show(space);
        self.fall_back();
    }

    pub fn go_back(&mut self) {
        self.go(self.last);
    }

    /// The next workspace with something in it
    pub fn go_next(&mut self, by: i32) {
        let used: Vec<usize> = (0..SPACES).filter(|s| self.shown.contains(s) || !self.spaces[*s].order.is_empty()).collect();
        let at = used.iter().position(|s| *s == self.current()).unwrap_or(0) as i32;
        self.go(used[(at + by).rem_euclid(used.len() as i32) as usize]);
    }

    /// Windows says that it is like this now, or the user wants it to
    pub fn set(&mut self, id: Id, state: State) {
        let Some(w) = self.wins.get_mut(&id) else { return };
        if w.state == state {
            return;
        }
        // A maximized one that is minimized goes back to maximized
        if state == State::Min || matches!(w.state, State::Tiled | State::Float) {
            w.before = w.state;
        }
        w.state = state;
        let space = w.space;
        if state.room() && !self.spaces[space].line.contains(&id) {
            // It was born floating
            if matches!(state, State::Tiled) {
                self.plant(id);
            }
        }
        if state == State::Min && self.focused == Some(id) {
            self.fall_back();
        }
    }

    /// It turned out to have a size of its own: `size`, or else the one it opened with
    pub fn loosen(&mut self, id: Id, size: Option<Rect>) {
        let Some(space) = self.space(id) else { return };
        let (area, _) = self.area(space);
        let w = self.wins.get_mut(&id).unwrap();
        w.rect = size.unwrap_or(w.rect).centered(&area);
        self.set(id, State::Float);
    }

    /// Back to what it was before
    pub fn back(&mut self, id: Id) {
        let Some(w) = self.wins.get(&id) else { return };
        let (to, was_min) = (w.before, w.state == State::Min);
        self.set(id, to);
        if was_min && matches!(to, State::Max | State::Full) {
            self.wins.get_mut(&id).unwrap().before = State::Tiled;
        }
    }

    pub fn toggle(&mut self, state: State) {
        let Some(id) = self.focused else { return };
        let now = self.wins[&id].state;
        if state == State::Float {
            let (area, _) = self.area(self.wins[&id].space);
            let to = if now == State::Float { State::Tiled } else { State::Float };
            let w = self.wins.get_mut(&id).unwrap();
            // It could have been under the bar
            w.rect = w.rect.centered(&area);
            self.set(id, to);
        } else if now == state {
            self.back(id);
        } else {
            self.set(id, state);
        }
    }

    /// Where a floating one is now
    pub fn put(&mut self, id: Id, rect: Rect) {
        if let Some(w) = self.wins.get_mut(&id) {
            w.rect = rect;
        }
    }

    /// Goes to another workspace, to the last place there
    pub fn send(&mut self, id: Id, space: usize) {
        if space >= SPACES || self.space(id).is_none_or(|s| s == space) {
            return;
        }
        let from = self.screen_of(self.wins[&id].space);
        let tiled = self.spaces[self.wins[&id].space].line.contains(&id);
        self.uproot(id);
        self.wins.get_mut(&id).unwrap().space = space;
        if self.spaces[space].screen.is_none() {
            self.spaces[space].screen = Some(self.at);
        }
        if tiled {
            self.plant(id);
        }
        self.spaces[space].order.push(id);
        let to = self.screen_of(space);
        if from != to {
            let (a, b, w) = (self.screens[from].free, self.screens[to].free, self.wins.get_mut(&id).unwrap());
            (w.rect.x, w.rect.y) = (w.rect.x + b.x - a.x, w.rect.y + b.y - a.y);
        }
    }

    /// What is beside the window in use: another one, or another monitor
    fn beside(&self, dir: Dir) -> (Option<Id>, Option<usize>) {
        let space = self.current();
        let all = self.screens[self.at].all;
        let from = self.focused.and_then(|id| if self.wins[&id].state == State::Float { Some(self.wins[&id].rect) } else { self.tile(id) });
        let near = from.and_then(|from| {
            let order = &self.spaces[space].order;
            let mut near: Vec<_> = self.tiles(space).into_iter().filter(|t| Some(t.0) != self.focused).filter_map(|(id, r)| Some((dir.far(&from, &r)?, order.iter().position(|o| *o == id), id))).collect();
            near.sort();
            near.first().map(|n| n.2)
        });
        let screen = || (0..self.screens.len()).filter_map(|i| Some((dir.far(&all, &self.screens[i].all)?, i))).min().map(|s| s.1);
        (near, if near.is_some() { None } else { screen() })
    }

    pub fn look(&mut self, dir: Dir) {
        match self.beside(dir) {
            (Some(id), _) => self.focus(id),
            (_, Some(screen)) => self.go(self.shown[screen]),
            _ => {}
        }
    }

    /// Changes places with the one beside it, or goes to the monitor beside
    pub fn carry(&mut self, dir: Dir) {
        let Some(id) = self.focused.filter(|id| self.wins[id].state.room()) else { return };
        match self.beside(dir) {
            (Some(other), _) => self.swap(id, other),
            (_, Some(screen)) => {
                self.send(id, self.shown[screen]);
                self.focus(id);
            }
            _ => {}
        }
    }

    pub fn swap(&mut self, a: Id, b: Id) {
        let Some(space) = self.space(a).filter(|s| self.space(b) == Some(*s)) else { return };
        for id in &mut self.spaces[space].line {
            *id = if *id == a { b } else if *id == b { a } else { *id };
        }
    }

    /// The window in use changes places with the biggest one. Among equals the first counts, so that
    /// it stays when it is already there
    pub fn promote(&mut self) {
        let Some(id) = self.focused else { return };
        let tiles = self.tiles(self.current());
        if !tiles.iter().any(|t| t.0 == id) { return }
        let Some(biggest) = tiles.iter().rev().max_by_key(|t| t.1.w * t.1.h) else { return };
        self.swap(id, biggest.0);
    }

    /// The whole workspace goes to the monitor beside, and the one there comes to this
    pub fn carry_space(&mut self, dir: Dir) {
        let all = self.screens[self.at].all;
        let Some((_, to)) = (0..self.screens.len()).filter_map(|i| Some((dir.far(&all, &self.screens[i].all)?, i))).min() else { return };
        self.shown.swap(self.at, to);
        self.spaces[self.shown[self.at]].screen = Some(self.at);
        self.spaces[self.shown[to]].screen = Some(to);
        self.at = to;
    }

    /// The next floating one, or back to the others
    pub fn cycle(&mut self) {
        let floats = |id: &Id| self.wins[id].state == State::Float;
        let now = self.focused.is_some_and(|id| floats(&id));
        let to = self.spaces[self.current()].order.iter().copied().find(|id| self.wins[id].state != State::Min && floats(id) != now);
        if let Some(id) = to {
            self.focus(id);
        }
    }

    /// The window in use gets wider or taller by `percent` of the monitor
    pub fn grow(&mut self, stacked: bool, percent: f32) {
        let Some(id) = self.focused else { return };
        let (area, _) = self.area(self.current());
        let by = (if stacked { area.h } else { area.w }) as f32 * percent / 100.0;
        if self.wins[&id].state == State::Float {
            let w = self.wins.get_mut(&id).unwrap();
            let old = w.rect;
            if stacked { w.rect.h = (old.h + by as i32).clamp(80, area.h) } else { w.rect.w = (old.w + by as i32).clamp(120, area.w) }
            (w.rect.x, w.rect.y) = (old.x - (w.rect.w - old.w) / 2, old.y - (w.rect.h - old.h) / 2);
        } else {
            self.stretch(id, stacked, None, by);
        }
    }

    /// The mouse gave it another size: the edge between it and the next one follows
    pub fn resized(&mut self, id: Id, new: Rect) {
        let Some(old) = self.tile(id) else { return };
        for (stacked, first, by) in [
            (false, true, new.right() - old.right()),
            (false, false, old.x - new.x),
            (true, true, new.bottom() - old.bottom()),
            (true, false, old.y - new.y),
        ] {
            if by.abs() > 2 {
                self.stretch(id, stacked, Some(first), by as f32);
            }
        }
    }

    /// The closest edge in this direction is the one that moves. `side`: only where the window is
    /// before it, or after
    fn stretch(&mut self, id: Id, stacked: bool, side: Option<bool>, by: f32) {
        let Some(space) = self.space(id) else { return };
        let (ids, (_, gap)) = (self.placed(space), self.area(space));
        let Some(n) = ids.iter().position(|o| *o == id) else { return };
        let mut cuts = self.lay(space, ids.len()).1.into_iter().rev();
        let Some(c) = cuts.find(|c| (c.from..c.to).contains(&n) && c.stacked == stacked && side.is_none_or(|first| first == (n < c.at))) else { return };
        let all = (if stacked { c.area.h } else { c.area.w } - gap).max(1) as f32;
        let s = &mut self.spaces[space];
        if s.layout == Layout::Grid && s.sized != ids.len() {
            s.shares.clear();
        }
        if s.shares.len() < c.at {
            s.shares.resize(c.at, None);
        }
        s.shares[c.at - 1] = Some((c.share + if n < c.at { by } else { -by } / all).clamp(LEAST, 1.0 - LEAST));
        s.sized = ids.len();
    }

    /// Another layout for the workspace in use, and all the sizes as they come in it. So the one it
    /// already has puts them back
    pub fn arrange(&mut self, layout: Layout) {
        let s = &mut self.spaces[self.shown[self.at]];
        s.layout = layout;
        s.shares.clear();
    }

    /// To go on from here when Metal starts again: the windows are still the same
    pub fn save(&self) -> Value {
        let spaces: Vec<_> = self.spaces.iter().map(|s| json!({ "line": s.line, "layout": s.layout.name(), "shares": s.shares, "sized": s.sized, "order": s.order, "screen": s.screen })).collect();
        let number = |s: State| STATES.iter().position(|x| *x == s);
        let wins: Vec<_> = self.wins.iter().map(|(id, w)| json!([id, w.space, number(w.state), number(w.before), w.rect.x, w.rect.y, w.rect.w, w.rect.h])).collect();
        json!({ "screens": self.screens.len(), "spaces": spaces, "wins": wins, "shown": self.shown, "at": self.at, "last": self.last, "focused": self.focused })
    }

    /// Nothing when it makes no sense, or the monitors are others
    pub fn load(v: &Value, screens: Vec<Screen>) -> Option<World> {
        let mut w = World::new(screens);
        let n = |v: &Value, below: usize| v.as_u64().map(|n| n as usize).filter(|n| *n < below);
        if v["screens"].as_u64()? as usize != w.screens.len() {
            return None;
        }
        for x in v["wins"].as_array()? {
            let i = |k: usize| x[k].as_i64().map(|i| i as i32);
            let rect = Rect::new(i(4)?, i(5)?, i(6)?, i(7)?);
            w.wins.insert(x[0].as_i64()? as Id, Win { space: n(&x[1], SPACES)?, state: STATES[n(&x[2], 5)?], before: STATES[n(&x[3], 5)?], rect });
        }
        for (i, s) in v["spaces"].as_array()?.iter().take(SPACES).enumerate() {
            let line = match s["line"].as_array() {
                Some(line) => line.iter().map(|o| Some(o.as_i64()? as Id)).collect::<Option<_>>()?,
                None => from_tree(&s["tree"])?,
            };
            let layout = s["layout"].as_str().and_then(Layout::read).unwrap_or_default();
            let shares = s["shares"].as_array().into_iter().flatten().map(|x| x.as_f64().map(|x| (x as f32).clamp(LEAST, 1.0 - LEAST))).collect();
            let sized = s["sized"].as_u64().unwrap_or(0) as usize;
            let order: Vec<Id> = s["order"].as_array()?.iter().filter_map(|o| Some(o.as_i64()? as Id)).collect();
            w.spaces[i] = Space { line, layout, shares, sized, order, screen: n(&s["screen"], w.screens.len()) };
        }
        w.shown = v["shown"].as_array()?.iter().map(|s| n(s, SPACES)).collect::<Option<_>>()?;
        (w.at, w.last) = (n(&v["at"], w.screens.len())?, n(&v["last"], SPACES)?);
        w.focused = v["focused"].as_i64().map(|f| f as Id);
        w.sound().then_some(w)
    }

    /// Whether every part agrees with the others
    fn sound(&self) -> bool {
        let mut seen = 0;
        let spaces = self.spaces.iter().enumerate().all(|(i, s)| {
            let (count, mut once) = (s.line.len(), s.line.clone());
            once.sort_unstable();
            once.dedup();
            seen += s.order.len();
            let here = |id: &Id| self.wins.get(id).is_some_and(|w| w.space == i);
            once.len() == count && s.shares.len() <= count.saturating_sub(1) && s.line.iter().all(|id| here(id) && s.order.contains(id)) && s.order.iter().all(here)
        });
        let mut shown = self.shown.clone();
        shown.sort_unstable();
        shown.dedup();
        spaces && seen == self.wins.len() && shown.len() == self.screens.len() && self.focused.is_none_or(|f| self.has(f))
            && self.shown.iter().enumerate().all(|(i, s)| self.spaces[*s].screen == Some(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> World {
        let one = Screen { all: Rect::new(0, 0, 1920, 1080), free: Rect::new(0, 32, 1920, 1048), gap: 8 };
        let two = Screen { all: Rect::new(1920, 0, 1920, 1080), free: Rect::new(1920, 32, 1920, 1048), gap: 8 };
        World::new(vec![one, two])
    }

    /// Opens it and uses it, as Windows does
    fn open(w: &mut World, id: Id) {
        w.open(id, State::Tiled, Rect::new(0, 0, 800, 600), None);
        w.focus(id);
        assert!(w.sound());
    }

    fn three() -> World {
        let mut w = world();
        (1..=3).for_each(|id| open(&mut w, id));
        w
    }

    /// Where the windows of the workspace in use are, in the order they came
    fn seen(w: &World) -> Vec<[i32; 4]> {
        let mut all = w.tiles(w.current());
        all.sort_by_key(|t| t.0);
        all.iter().map(|(_, r)| [r.x, r.y, r.w, r.h]).collect()
    }

    /// Whoever is in use when the others come, there is one big at the left
    #[test]
    fn the_shape_is_always_the_same() {
        let (mut w, mut o) = (world(), world());
        (1..=4).for_each(|id| open(&mut w, id));
        for id in 1..=4 {
            open(&mut o, id);
            o.focus(1);
        }
        assert_eq!(seen(&w), seen(&o));
        assert_eq!(seen(&w), [[8, 40, 948, 1032], [964, 40, 948, 512], [964, 560, 470, 512], [1442, 560, 470, 512]]);
        // Any of them can be the big one, and any can go: the shape stays
        let old = seen(&w);
        w.focus(4);
        w.carry(Dir::Left);
        w.carry(Dir::Left);
        assert_eq!(w.tile(4), Some(Rect::new(8, 40, 948, 1032)));
        w.close(4);
        assert_eq!(seen(&w)[..].iter().map(|r| r[2] * r[3]).max(), Some(948 * 1032));
        open(&mut w, 5);
        let mut now = seen(&w);
        now.sort();
        assert_eq!(now, old);
    }

    #[test]
    fn layouts() {
        let mut w = world();
        (1..=5).for_each(|id| open(&mut w, id));
        w.arrange(Layout::Main);
        assert_eq!(seen(&w), [[8, 40, 948, 1032], [964, 40, 948, 252], [964, 300, 948, 252], [964, 560, 948, 252], [964, 820, 948, 252]]);
        w.arrange(Layout::Columns);
        assert!(seen(&w).iter().all(|r| r[3] == 1032 && (r[2] - 374).abs() <= 1), "{:?}", seen(&w));
        w.arrange(Layout::Rows);
        assert!(seen(&w).iter().all(|r| r[2] == 1904 && (r[3] - 200).abs() <= 1), "{:?}", seen(&w));
        w.arrange(Layout::Grid);
        assert_eq!(seen(&w).iter().map(|r| r[3]).collect::<Vec<_>>(), [1032, 512, 512, 512, 512]);
        assert!(seen(&w).iter().all(|r| (r[2] - 629).abs() <= 1), "{:?}", seen(&w));
        // The same again puts the sizes back
        let old = seen(&w);
        w.focus(1);
        w.grow(false, 10.0);
        assert_ne!(seen(&w), old);
        w.arrange(Layout::Grid);
        assert_eq!(seen(&w), old);
        // Only this workspace
        w.go(3);
        assert_eq!(w.spaces[3].layout, Layout::Fibonacci);
        w.go(0);
        let again = World::load(&w.save(), w.screens.clone()).unwrap();
        assert_eq!(again, w);
    }

    /// What Metal 0.1.1 saved, with two at the left of the biggest
    #[test]
    fn the_old_tree_becomes_a_line() {
        let mut w = world();
        (1..=3).for_each(|id| open(&mut w, id));
        let mut v = w.save();
        let s = v["spaces"][0].as_object_mut().unwrap();
        for k in ["line", "layout", "shares", "sized"] { s.remove(k); }
        s.insert("tree".into(), json!([false, 0.5, [true, 0.5, 1, 2], 3]));
        let w = World::load(&v, w.screens.clone()).unwrap();
        assert_eq!(w.spaces[0].line, [3, 1, 2]);
        assert_eq!(w.tile(3), Some(Rect::new(8, 40, 948, 1032)));
        v["spaces"][0]["tree"] = json!([false, 0.5, 1]);
        assert_eq!(World::load(&v, w.screens.clone()), None);
    }

    #[test]
    fn a_new_window_takes_the_last_place() {
        let mut w = world();
        open(&mut w, 1);
        assert_eq!(w.tile(1), Some(Rect::new(8, 40, 1904, 1032)));
        open(&mut w, 2);
        assert_eq!((w.tile(1), w.tile(2)), (Some(Rect::new(8, 40, 948, 1032)), Some(Rect::new(964, 40, 948, 1032))));
        // The next one goes below, and the first does not move
        open(&mut w, 3);
        assert_eq!(w.tile(1), Some(Rect::new(8, 40, 948, 1032)));
        assert_eq!((w.tile(2), w.tile(3)), (Some(Rect::new(964, 40, 948, 512)), Some(Rect::new(964, 560, 948, 512))));
        w.close(2);
        assert_eq!(w.tile(3), Some(Rect::new(964, 40, 948, 1032)));
        assert_eq!(w.focused, Some(3));
        w.close(3);
        assert_eq!(w.focused, Some(1));
    }

    /// What GlazeWM and `autotile.js` got wrong: Alt-T twice changed the sides
    #[test]
    fn it_comes_back_to_where_it_was() {
        for state in [State::Max, State::Full, State::Float, State::Min] {
            for (id, (_, layout)) in (1..=3).flat_map(|id| Layout::ALL.map(|l| (id, l))) {
                let mut w = three();
                w.arrange(layout);
                let r = w.tile(1).unwrap();
                w.resized(1, Rect { w: r.w + 200, h: r.h + 100, ..r });
                w.focus(id);
                let old = w.places();
                w.toggle(state);
                assert_ne!(w.places()[&id], old[&id]);
                // Also when another was used meanwhile
                w.focus(1);
                w.focus(id);
                if w.state(id) == Some(State::Min) { w.back(id) } else { w.toggle(state) }
                assert_eq!(w.places(), old, "{state:?} {id} {layout:?}");
                assert!(w.sound());
            }
        }
    }

    #[test]
    fn what_is_away_gives_its_room() {
        let mut w = three();
        w.focus(2);
        w.toggle(State::Min);
        assert_eq!((w.tile(3), w.focused), (Some(Rect::new(964, 40, 948, 1032)), Some(3)));
        // Maximized, the others stay where they are behind it
        let old = w.places();
        w.toggle(State::Max);
        assert_eq!((w.places()[&1], w.places()[&3]), (old[&1], Place::Max(Rect::new(964, 40, 948, 1032))));
        // Minimized while maximized, it comes back maximized, and then to its place
        w.set(3, State::Min);
        w.back(3);
        assert_eq!(w.state(3), Some(State::Max));
        w.back(3);
        assert_eq!(w.places(), old);
        // With all the others away, a new one still finds a place
        for id in [1, 3] { w.set(id, State::Min) }
        open(&mut w, 4);
        assert_eq!(w.tile(4), Some(Rect::new(8, 40, 1904, 1032)));
    }

    #[test]
    fn born_floating() {
        let mut w = three();
        let old = w.places();
        w.open(9, State::Float, Rect::new(100, 100, 400, 300), None);
        w.focus(9);
        assert_eq!(w.places()[&9], Place::Float(Rect::new(100, 100, 400, 300)));
        assert!(old.iter().all(|(id, p)| w.places()[id] == *p));
        w.cycle();
        assert_eq!(w.focused, Some(3));
        w.cycle();
        assert_eq!(w.focused, Some(9));
        w.toggle(State::Float);
        assert!(w.sound() && w.tile(9).is_some());
        w.toggle(State::Float);
        assert_eq!(w.places()[&9], Place::Float(Rect::new(760, 406, 400, 300)), "in the middle");
    }

    #[test]
    fn goes_and_moves_in_every_direction() {
        let mut w = three();
        let go = |w: &mut World, dir| { w.look(dir); w.focused };
        assert_eq!([Dir::Up, Dir::Left, Dir::Right, Dir::Down].map(|d| go(&mut w, d)), [Some(2), Some(1), Some(2), Some(3)]);
        let (one, three) = (w.tile(1), w.tile(3));
        w.carry(Dir::Left);
        assert_eq!((w.tile(3), w.tile(1), w.focused), (one, three, Some(3)));
        // Nothing at the left. At the right end comes the other monitor, which is empty
        assert_eq!(go(&mut w, Dir::Left), Some(3));
        w.focus(1);
        assert_eq!((go(&mut w, Dir::Right), w.current()), (None, 1));
        assert_eq!(go(&mut w, Dir::Left), Some(1));
        w.carry(Dir::Right);
        assert_eq!((w.space(1), w.tile(1), w.focused), (Some(1), Some(Rect::new(1928, 40, 1904, 1032)), Some(1)));
        assert_eq!(w.tile(2), Some(Rect::new(964, 40, 948, 1032)));
        assert!(w.sound());
    }

    #[test]
    fn sizes_follow_the_keys_and_the_mouse() {
        let mut w = three();
        w.focus(1);
        w.grow(false, 10.0);
        assert_eq!(w.tile(1).unwrap().w, 948 + 190);
        w.focus(3);
        w.grow(true, 10.0);
        assert_eq!(w.tile(3).unwrap().h, 512 + 103);
        // The second of the two grows to its left
        w.grow(false, 10.0);
        assert!((w.tile(1).unwrap().w - 948).abs() <= 1);
        let mut to = w.tile(2).unwrap();
        (to.x, to.w) = (to.x - 100, to.w + 100);
        w.resized(2, to);
        assert!((w.tile(2).unwrap().x - to.x).abs() <= 1);
        // The edge of the screen does not move
        w.resized(1, Rect { x: -50, ..w.tile(1).unwrap() });
        assert_eq!(w.tile(1).unwrap().x, 8);
        (0..50).for_each(|_| w.grow(false, 10.0));
        assert!(w.tile(1).unwrap().w > 100, "never without room");
    }

    #[test]
    fn workspaces() {
        let mut w = three();
        let old = w.places();
        w.go(4);
        assert_eq!((w.current(), w.focused), (4, None));
        assert!(w.places().values().all(|p| *p == Place::Away));
        open(&mut w, 7);
        w.go_back();
        assert_eq!((w.current(), w.focused, w.places()[&7]), (0, Some(3), Place::Away));
        assert!(old.iter().all(|(id, p)| w.places()[id] == *p));
        // Someone uses a window of another workspace: it comes
        w.focus(7);
        assert_eq!((w.current(), w.is_shown(1)), (4, false));
        w.go_next(1);
        assert_eq!(w.current(), 0);
        w.go_next(1);
        assert_eq!(w.current(), 1, "the one of the other monitor");
        w.go_next(1);
        assert_eq!((w.current(), w.at), (4, 0), "it opens where it was");
        w.focus(1);
        w.send(1, 4);
        w.focus(1);
        assert_eq!((w.space(1), w.current(), w.tile(2)), (Some(4), 4, Some(Rect::new(8, 40, 948, 1032))));
        w.carry_space(Dir::Right);
        assert_eq!((w.shown.clone(), w.at, w.tile(1).unwrap().x > 1920), (vec![1, 4], 1, true));
        assert!(w.sound());
    }

    #[test]
    fn the_mouse_takes_a_window_to_another_place() {
        let mut w = three();
        let (one, three) = (w.tile(1), w.tile(3));
        w.drop_at(1, (1000, 900));
        assert_eq!((w.tile(3), w.tile(1)), (one, three));
        // Over its own place, nothing changes
        let old = w.places();
        w.drop_at(1, (1000, 900));
        assert_eq!(w.places(), old);
        w.drop_at(1, (2500, 500));
        assert_eq!((w.space(1), w.here(), w.focused), (Some(1), 1, Some(1)));
        w.enter(0);
        assert_eq!((w.current(), w.focused, w.sound()), (0, None, true));
    }

    #[test]
    fn goes_on_after_starting_again() {
        let mut w = three();
        w.toggle(State::Max);
        w.go(4);
        open(&mut w, 7);
        w.toggle(State::Float);
        let text = w.save().to_string();
        let again = World::load(&serde_json::from_str(&text).unwrap(), w.screens.clone()).unwrap();
        assert_eq!(again, w);
        assert_eq!(World::load(&serde_json::from_str(&text).unwrap(), w.screens[..1].to_vec()), None);
        for bad in ["null", "{}", &text.replace("\"order\":[3,2,1]", "\"order\":[3,2]"), &text.replace("[7,4,", "[7,44,")] {
            assert_eq!(World::load(&serde_json::from_str(bad).unwrap(), w.screens.clone()), None, "{bad}");
        }
    }

    #[test]
    fn promote_takes_the_biggest_place() {
        let mut w = three();
        let (big, small) = (w.tile(1), w.tile(3));
        w.promote();
        assert_eq!((w.tile(3), w.tile(1)), (big, small));
    }

    #[test]
    fn promote_leaves_floating_ones_alone() {
        let mut w = three();
        let big = w.tile(1);
        w.open(9, State::Float, Rect::new(100, 100, 400, 300), None);
        w.focus(9);
        w.promote();
        assert_eq!(w.tile(1), big);
    }

    #[test]
    fn promote_among_equals_goes_to_the_first() {
        let mut w = world();
        (1..=2).for_each(|id| open(&mut w, id));
        let (one, two) = (w.tile(1), w.tile(2));
        for _ in 0..2 {
            w.promote();
            assert_eq!((w.tile(2), w.tile(1)), (one, two));
        }
    }

    /// Many things in any order: it always makes sense, and no window is ever over another
    #[test]
    fn anything_can_happen() {
        let (mut w, mut seed, mut next) = (world(), 7u32, 1);
        for step in 0..6000 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let r = (seed >> 8) as usize;
            let ids = w.ids();
            let any = ids.get(r % ids.len().max(1)).copied().unwrap_or(0);
            let dir = [Dir::Left, Dir::Right, Dir::Up, Dir::Down][r % 4];
            match seed % 19 {
                0 | 1 if ids.len() < 14 => { open(&mut w, next); next += 1 }
                2 => w.close(any),
                3 => w.focus(any),
                4 => w.look(dir),
                5 => w.carry(dir),
                6 => w.go(r % SPACES),
                7 => w.toggle([State::Max, State::Full, State::Float, State::Min][r % 4]),
                8 => w.back(any),
                9 => w.grow(r % 2 == 0, (r % 40) as f32 - 20.0),
                10 => w.send(any, r % SPACES),
                11 => w.carry_space(dir),
                12 => w.go_next(1),
                13 => w.cycle(),
                14 => w.set(any, STATES[r % 5]),
                15 => w.go_back(),
                16 => w.arrange(Layout::ALL[r % 5].1),
                17 => w.promote(),
                _ => {}
            }
            assert!(w.sound(), "step {step}: {w:?}");
            for &s in &w.shown {
                let tiles = w.tiles(s);
                for (i, (a, x)) in tiles.iter().enumerate() {
                    assert!(w.screens[w.screen_of(s)].free.covers(x), "step {step}: {a} {x:?}");
                    assert!(tiles[..i].iter().all(|(_, y)| x.x >= y.right() || y.x >= x.right() || x.y >= y.bottom() || y.y >= x.bottom()), "step {step}");
                }
            }
        }
    }
}
