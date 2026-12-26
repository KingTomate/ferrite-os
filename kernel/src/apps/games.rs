use crate::{arch, gfx::*, input::Key, net::random, os::*};
use alloc::{format, string::{String, ToString}, vec::Vec};
fn rnd(n: usize) -> usize { let r = random(); u32::from_le_bytes(r[..4].try_into().unwrap()) as usize % n }

#[derive(Clone, Copy, Default)]
struct Cell { mine: bool, open: bool, flag: bool, near: u8 }
pub struct Mines { g: Vec<Cell>, state: u8, start: u64, end: u64, cell: i32, ox: i32, reset: Rect }
const MW: i32 = 12; const MH: i32 = 12; const MINES: usize = 22;
impl Mines {
    pub fn new() -> Mines { Mines { g: alloc::vec![Cell::default(); (MW * MH) as usize], state: 0, start: 0, end: 0, cell: 32, ox: 0, reset: rect(0, 0, 0, 0) } }
    fn around(i: usize) -> impl Iterator<Item = usize> { let (x, y) = (i as i32 % MW, i as i32 / MW); (0..9).filter(|k| *k != 4).map(move |k| (x + k % 3 - 1, y + k / 3 - 1)).filter(|p| p.0 >= 0 && p.1 >= 0 && p.0 < MW && p.1 < MH).map(|p| (p.1 * MW + p.0) as usize) }
    fn open(&mut self, i: usize) {
        if self.state == 0 {
            // The first click is always safe.
            let mut n = 0;
            while n < MINES { let k = rnd(self.g.len()); if k != i && !self.g[k].mine && !Self::around(i).any(|a| a == k) { self.g[k].mine = true; n += 1 } }
            for k in 0..self.g.len() { self.g[k].near = Self::around(k).filter(|a| self.g[*a].mine).count() as u8 }
            self.state = 1;
            self.start = arch::ms();
        }
        let mut s = alloc::vec![i];
        while let Some(i) = s.pop() {
            if self.g[i].open || self.g[i].flag { continue }
            self.g[i].open = true;
            if self.g[i].mine { self.state = 3; self.end = arch::ms(); return }
            if self.g[i].near == 0 { s.extend(Self::around(i)) }
        }
        if self.g.iter().all(|c| c.open || c.mine) { self.state = 2; self.end = arch::ms() }
    }
}
impl App for Mines {
    fn title(&self) -> String { "Minesweeper".into() }
    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let t = theme();
        self.cell = ((w - 20) / MW).min((h - 70) / MH).max(12);
        self.ox = (w - self.cell * MW) / 2;
        let secs = match self.state { 0 => 0, 1 => (arch::ms() - self.start) / 1000, _ => (self.end - self.start) / 1000 };
        c.text(&match self.state { 2 => format!("You won in {secs} s!"), 3 => "Boom! Try again.".to_string(), _ => format!("Mines {}     Time {secs}", MINES as i32 - self.g.iter().filter(|c| c.flag).count() as i32) }, self.ox + 2, 16, 15, true, t.text);
        self.reset = rect(w - self.ox - 100, 11, 100, 34);
        c.button(self.reset, "New game", self.state > 1);
        for (i, k) in self.g.iter().enumerate() {
            let r = rect(self.ox + i as i32 % MW * self.cell + 1, 56 + i as i32 / MW * self.cell + 1, self.cell - 2, self.cell - 2);
            let show = k.open || (self.state == 3 && k.mine);
            c.round(r, 5, if show { if k.mine { 0xC62828 } else { t.panel } } else if c.hot(r) { t.hover } else { t.raised });
            if show && k.mine { c.round(r.pad(-self.cell / 4), 20, 0xFFFFFF) }
            else if show && k.near > 0 { c.center(&k.near.to_string(), r, self.cell / 2, true, [0x3E8EF7, 0x2BA884, 0xE0527E, 0x9A6BFF, 0xE4693A, 0x26A69A, 0xC79A1E, 0x888888][k.near as usize - 1]) }
            else if k.flag { let s = self.cell / 2; c.glyph("30 6 30 94 82 72 30 48", r.x + (r.w - s) / 2, r.y + (r.h - s) / 2, s, 8, t.accent) }
        }
    }
    fn event(&mut self, e: Ev, _: i32, _: i32) {
        let Ev::Down(x, y, b, _) = e else { return };
        if self.reset.has(x, y) { *self = Mines::new(); return }
        let (cx, cy) = ((x - self.ox).div_euclid(self.cell), (y - 56).div_euclid(self.cell));
        if cx < 0 || cy < 0 || cx >= MW || cy >= MH || self.state > 1 { return }
        let i = (cy * MW + cx) as usize;
        if b == 1 { if !self.g[i].open { self.g[i].flag = !self.g[i].flag } }
        else if self.g[i].open { if Self::around(i).filter(|a| self.g[*a].flag).count() == self.g[i].near as usize { for a in Self::around(i).collect::<Vec<_>>() { if self.state == 1 { self.open(a) } } } }
        else if !self.g[i].flag { self.open(i) }
    }
    fn tick(&mut self) -> bool { self.state == 1 && arch::ms() % 1000 < 20 }
}

pub struct Snake { body: Vec<(i32, i32)>, dir: (i32, i32), turns: Vec<(i32, i32)>, food: (i32, i32), next: u64, state: u8, best: usize }
const SN: i32 = 20;
impl Snake {
    pub fn new() -> Snake { Snake { body: alloc::vec![(8, 10), (7, 10), (6, 10)], dir: (1, 0), turns: Vec::new(), food: (14, 10), next: 0, state: 0, best: os().fs.read("/System/snake.txt").and_then(|d| core::str::from_utf8(d).ok()?.trim().parse().ok()).unwrap_or(0) } }
    fn step(&mut self) {
        if !self.turns.is_empty() { let d = self.turns.remove(0); if d != (-self.dir.0, -self.dir.1) { self.dir = d } }
        let h = (self.body[0].0 + self.dir.0, self.body[0].1 + self.dir.1);
        let eat = h == self.food;
        if !eat { self.body.pop(); }
        if h.0 < 0 || h.1 < 0 || h.0 >= SN || h.1 >= SN || self.body.contains(&h) {
            self.state = 2;
            if self.body.len() - 2 > self.best { self.best = self.body.len() - 2; let r = os().fs.write("/System/snake.txt", self.best.to_string().as_bytes()); os().report(r); }
            return;
        }
        self.body.insert(0, h);
        if eat { loop { self.food = (rnd(SN as usize) as i32, rnd(SN as usize) as i32); if !self.body.contains(&self.food) { break } } }
    }
}
impl App for Snake {
    fn title(&self) -> String { "Snake".into() }
    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let t = theme();
        let s = ((w - 20) / SN).min((h - 60) / SN).max(8);
        let (ox, oy) = ((w - s * SN) / 2, 46);
        c.text(&format!("Score {}     Best {}", self.body.len() - 3, self.best), ox + 2, 12, 15, true, t.text);
        c.round(rect(ox - 4, oy - 4, s * SN + 8, s * SN + 8), 10, t.panel);
        let f = self.food;
        c.round(rect(ox + f.0 * s + 2, oy + f.1 * s + 2, s - 4, s - 4), s, 0xE0527E);
        for (i, b) in self.body.iter().enumerate().rev() { c.round(rect(ox + b.0 * s + 1, oy + b.1 * s + 1, s - 2, s - 2), 6, if i == 0 { t.accent } else { mix(t.accent, 0xF6D36B, 90) }) }
        if self.state != 1 { let r = rect(w / 2 - 170, h / 2 - 40, 340, 84); c.shadow(r, 12, 16, 100); c.round(r, 12, t.raised); c.center(if self.state == 0 { "Snake" } else { "Game over" }, rect(r.x, r.y + 10, r.w, 30), 18, true, t.text); c.center("Press Space, then steer with the arrow keys", rect(r.x, r.y + 44, r.w, 24), 13, false, t.dim) }
    }
    fn event(&mut self, e: Ev, _: i32, _: i32) {
        let Ev::Key(k) = e else { return };
        let d = match k.key { Key::Left | Key::Char('a') => (-1, 0), Key::Right | Key::Char('d') => (1, 0), Key::Up | Key::Char('w') => (0, -1), Key::Down | Key::Char('s') => (0, 1),
            Key::Char(' ') | Key::Enter if self.state != 1 => { *self = Snake { state: 1, best: self.best, ..Snake::new() }; return }
            _ => return };
        if self.state == 1 && self.turns.len() < 3 { self.turns.push(d) }
    }
    fn tick(&mut self) -> bool { if self.state != 1 || arch::ms() < self.next { return false } self.next = arch::ms() + 125u64.saturating_sub(self.body.len() as u64).max(60); self.step(); true }
}
