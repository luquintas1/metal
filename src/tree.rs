//! Where each window goes, in Metal's own window manager. Nothing here knows Windows: `tiler.rs`
//! tells what happens and does what comes out of `places`.
//!
//! As in Hyprland, a new window takes half of the one in use, along its longest side, and nothing
//! else moves. A window keeps its place in the tree for as long as it is open, also in full
//! screen, minimized or floating: that is why it always comes back to where it was.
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

#[derive(Debug, PartialEq)]
enum Node {
    Leaf(Id),
    /// One over the other, or side by side. The first takes `share` of the room
    Split { stacked: bool, share: f32, kids: Box<[Node; 2]> },
}

use Node::{Leaf, Split};

impl Node {
    fn ids(&self, out: &mut Vec<Id>) {
        match self {
            Leaf(id) => out.push(*id),
            Split { kids, .. } => kids.iter().for_each(|k| k.ids(out)),
        }
    }

    fn has(&self, id: Id) -> bool {
        match self {
            Leaf(i) => *i == id,
            Split { kids, .. } => kids.iter().any(|k| k.has(id)),
        }
    }

    fn each(&mut self, f: &mut impl FnMut(&mut Id)) {
        match self {
            Leaf(id) => f(id),
            Split { kids, .. } => kids.iter_mut().for_each(|k| k.each(f)),
        }
    }

    fn without(self, id: Id) -> Option<Node> {
        match self {
            Leaf(i) => (i != id).then_some(Leaf(i)),
            Split { stacked, share, kids } => {
                let [a, b] = *kids;
                match (a.without(id), b.without(id)) {
                    (Some(a), Some(b)) => Some(Split { stacked, share, kids: Box::new([a, b]) }),
                    (a, b) => a.or(b),
                }
            }
        }
    }

    fn split(&mut self, old: Id, new: Id, stacked: bool) {
        match self {
            Leaf(id) if *id == old => *self = Split { stacked, share: 0.5, kids: Box::new([Leaf(old), Leaf(new)]) },
            Leaf(_) => {}
            Split { kids, .. } => kids.iter_mut().for_each(|k| k.split(old, new, stacked)),
        }
    }

    fn save(&self) -> Value {
        match self {
            Leaf(id) => json!(id),
            Split { stacked, share, kids } => json!([stacked, share, kids[0].save(), kids[1].save()]),
        }
    }

    fn load(v: &Value) -> Option<Node> {
        if let Some(id) = v.as_i64() {
            return Some(Leaf(id as Id));
        }
        let share = (v[1].as_f64()? as f32).clamp(LEAST, 1.0 - LEAST);
        Some(Split { stacked: v[0].as_bool()?, share, kids: Box::new([Node::load(&v[2])?, Node::load(&v[3])?]) })
    }
}

/// The least a window can take of what it divides with another
const LEAST: f32 = 0.1;

fn divide(area: Rect, stacked: bool, share: f32, gap: i32) -> [Rect; 2] {
    let Rect { x, y, w, h } = area;
    let all = (if stacked { h } else { w } - gap).max(2);
    let one = ((all as f32 * share).round() as i32).clamp(1, all - 1);
    if stacked {
        [Rect::new(x, y, w, one), Rect::new(x, y + one + gap, w, all - one)]
    } else {
        [Rect::new(x, y, one, h), Rect::new(x + one + gap, y, all - one, h)]
    }
}

#[derive(Debug, Default, PartialEq)]
struct Space {
    tree: Option<Node>,
    /// All its windows, the last one used first
    order: Vec<Id>,
    /// The monitor it was last on. One that is empty and not shown can go to any
    screen: Option<usize>,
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

    fn room(&self, node: &Node) -> bool {
        match node {
            Leaf(id) => self.wins.get(id).is_some_and(|w| w.state.room()),
            Split { kids, .. } => kids.iter().any(|k| self.room(k)),
        }
    }

    fn lay(&self, node: &Node, area: Rect, gap: i32, out: &mut Vec<(Id, Rect)>) {
        match node {
            Leaf(id) => out.push((*id, area)),
            Split { stacked, share, kids } => match [self.room(&kids[0]), self.room(&kids[1])] {
                [true, true] => divide(area, *stacked, *share, gap).into_iter().zip(kids.iter()).for_each(|(r, k)| self.lay(k, r, gap, out)),
                [one, two] => {
                    // The one that is away takes no room, but has where to go back to
                    if one { self.lay(&kids[0], area, gap, out) }
                    if two { self.lay(&kids[1], area, gap, out) }
                }
            },
        }
    }

    /// The windows of a workspace that have a place of their own, and which
    fn tiles(&self, space: usize) -> Vec<(Id, Rect)> {
        let (mut out, (area, gap)) = (vec![], self.area(space));
        if let Some(tree) = &self.spaces[space].tree {
            self.lay(tree, area, gap, &mut out);
        }
        out.retain(|(id, _)| self.wins[id].state.room());
        out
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

    /// Puts a window in the tree of its workspace: in half of the last one used there
    fn plant(&mut self, id: Id) {
        let space = self.wins[&id].space;
        let tiles = self.tiles(space);
        let beside = self.spaces[space].order.iter().filter(|o| **o != id).find_map(|o| tiles.iter().find(|t| t.0 == *o)).copied();
        let tree = &mut self.spaces[space].tree;
        match (tree.as_mut(), beside) {
            (None, _) => *tree = Some(Leaf(id)),
            (Some(node), Some((old, r))) => node.split(old, id, r.h > r.w),
            (Some(node), None) => {
                // All the others are away
                let mut all = vec![];
                node.ids(&mut all);
                node.split(all[all.len() - 1], id, false);
            }
        }
    }

    fn uproot(&mut self, id: Id) {
        let Some(space) = self.space(id) else { return };
        let s = &mut self.spaces[space];
        s.tree = s.tree.take().and_then(|t| t.without(id));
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
        if state.room() && !self.spaces[space].tree.as_ref().is_some_and(|t| t.has(id)) {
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

    /// Goes to another workspace, in half of the last one used there
    pub fn send(&mut self, id: Id, space: usize) {
        if space >= SPACES || self.space(id).is_none_or(|s| s == space) {
            return;
        }
        let from = self.screen_of(self.wins[&id].space);
        let tiled = self.spaces[self.wins[&id].space].tree.as_ref().is_some_and(|t| t.has(id));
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
        if self.space(a) == self.space(b) && let Some(tree) = self.space(a).and_then(|s| self.spaces[s].tree.as_mut()) {
            tree.each(&mut |id| *id = if *id == a { b } else if *id == b { a } else { *id });
        }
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

    /// `side`: only where it is the first of the two, or the second
    fn stretch(&mut self, id: Id, stacked: bool, side: Option<bool>, by: f32) {
        let Some(space) = self.space(id) else { return };
        let (area, gap) = self.area(space);
        let Some(mut tree) = self.spaces[space].tree.take() else { return };
        self.stretch_in(&mut tree, area, gap, id, stacked, side, by);
        self.spaces[space].tree = Some(tree);
    }

    /// The closest split is the one that changes
    #[allow(clippy::too_many_arguments)]
    fn stretch_in(&self, node: &mut Node, area: Rect, gap: i32, id: Id, stacked: bool, side: Option<bool>, by: f32) -> bool {
        let Split { stacked: way, share, kids } = node else { return false };
        let n = if kids[0].has(id) { 0 } else { 1 };
        let both = self.room(&kids[0]) && self.room(&kids[1]);
        let inside = if both { divide(area, *way, *share, gap)[n] } else { area };
        if self.stretch_in(&mut kids[n], inside, gap, id, stacked, side, by) {
            return true;
        }
        if !both || *way != stacked || side.is_some_and(|first| first != (n == 0)) {
            return false;
        }
        let all = (if stacked { area.h } else { area.w } - gap).max(1) as f32;
        *share = (*share + if n == 0 { by } else { -by } / all).clamp(LEAST, 1.0 - LEAST);
        true
    }

    /// To go on from here when Metal starts again: the windows are still the same
    pub fn save(&self) -> Value {
        let spaces: Vec<_> = self.spaces.iter().map(|s| json!({ "tree": s.tree.as_ref().map(Node::save), "order": s.order, "screen": s.screen })).collect();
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
            let tree = if s["tree"].is_null() { None } else { Some(Node::load(&s["tree"])?) };
            let order: Vec<Id> = s["order"].as_array()?.iter().filter_map(|o| Some(o.as_i64()? as Id)).collect();
            w.spaces[i] = Space { tree, order, screen: n(&s["screen"], w.screens.len()) };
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
            let mut tree = vec![];
            if let Some(t) = &s.tree { t.ids(&mut tree) }
            let (count, mut once) = (tree.len(), tree.clone());
            once.sort_unstable();
            once.dedup();
            seen += s.order.len();
            let here = |id: &Id| self.wins.get(id).is_some_and(|w| w.space == i);
            once.len() == count && tree.iter().all(|id| here(id) && s.order.contains(id)) && s.order.iter().all(here)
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

    #[test]
    fn a_new_window_takes_half_of_the_one_in_use() {
        let mut w = world();
        open(&mut w, 1);
        assert_eq!(w.tile(1), Some(Rect::new(8, 40, 1904, 1032)));
        open(&mut w, 2);
        assert_eq!((w.tile(1), w.tile(2)), (Some(Rect::new(8, 40, 948, 1032)), Some(Rect::new(964, 40, 948, 1032))));
        // Taller than wide: the next one goes below, and the first does not move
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
            for id in 1..=3 {
                let mut w = three();
                w.resized(1, Rect::new(8, 40, 1200, 1032));
                w.focus(id);
                let old = w.places();
                w.toggle(state);
                assert_ne!(w.places()[&id], old[&id]);
                // Also when another was used meanwhile
                w.focus(1);
                w.focus(id);
                if w.state(id) == Some(State::Min) { w.back(id) } else { w.toggle(state) }
                assert_eq!(w.places(), old, "{state:?} {id}");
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
        assert_eq!((w.space(1), w.current(), w.tile(2)), (Some(4), 4, Some(Rect::new(8, 40, 1904, 512))));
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
            match seed % 17 {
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
