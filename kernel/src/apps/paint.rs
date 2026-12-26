use crate::{fs, gfx::*, input::Key, os::*};
use alloc::{format, string::String, vec::Vec};
use ferrite_core::img;
#[derive(Clone, Copy, PartialEq)]
enum Tool { Brush, Line, Rect, Oval, Fill, Eraser, Pick }
use Tool::*;
#[derive(Clone)]
enum A { Tool(Tool), Color(u32), Size(i32), Undo, Redo, New, Save }
const COLORS: [u32; 18] = [0, 0x5B616B, 0xFFFFFF, 0xC62828, 0xE4693A, 0xF6B73C, 0xF7E463, 0x7CB342, 0x2E7D4F, 0x26A69A, 0x4FC3F7, 0x2F6FCB, 0x283593, 0x7A4FD8, 0xC23F74, 0xF8BBD0, 0x8D5B3A, 0xE8C9A0];
pub struct Paint { w: i32, h: i32, px: Vec<u32>, tool: Tool, color: u32, size: i32, last: Option<(i32, i32)>, start: (i32, i32), before: Vec<u32>, undo: Vec<Vec<u32>>, redo: Vec<Vec<u32>>, hits: Hits<A>, path: Option<String>, dirty: bool, warned: bool }
const TOP: i32 = 84;
impl Paint {
    pub fn new(p: &str) -> Paint {
        let mut a = Paint { w: 860, h: 480, px: Vec::new(), tool: Brush, color: 0, size: 6, last: None, start: (0, 0), before: Vec::new(), undo: Vec::new(), redo: Vec::new(), hits: Hits::new(), path: None, dirty: false, warned: false };
        if let Some(i) = os().fs.read(p).and_then(img::decode) { if i.w * i.h < 4_000_000 { (a.w, a.h, a.px) = (i.w as i32, i.h as i32, i.px); a.path = Some(p.into()) } }
        if a.px.is_empty() { a.px = alloc::vec![0xFFFFFF; (a.w * a.h) as usize] }
        a
    }
    fn dab(&mut self, x: i32, y: i32, c: u32) {
        let r = self.size * 32;
        for py in (y - self.size / 2 - 1).max(0)..(y + self.size / 2 + 2).min(self.h) { for px in (x - self.size / 2 - 1).max(0)..(x + self.size / 2 + 2).min(self.w) {
            let (dx, dy) = ((px - x) * 64, (py - y) * 64);
            let a = ((r - ((dx * dx + dy * dy) as u32).isqrt() as i32 + 32) * 4).lim(0, 255) as u32;
            if a > 0 { let p = &mut self.px[(py * self.w + px) as usize]; *p = mix(*p, c, a) }
        } }
    }
    fn line(&mut self, a: (i32, i32), b: (i32, i32), c: u32) { let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1); for i in 0..=n { self.dab(a.0 + (b.0 - a.0) * i / n, a.1 + (b.1 - a.1) * i / n, c) } }
    fn flood(&mut self, x: i32, y: i32) {
        let old = self.px[(y * self.w + x) as usize];
        if old == self.color { return }
        let mut s = alloc::vec![(x, y)];
        while let Some((x, y)) = s.pop() {
            let row = y * self.w;
            let mut l = x;
            while l >= 0 && self.px[(row + l) as usize] == old { l -= 1 }
            l += 1;
            let (mut up, mut dn) = (false, false);
            while l < self.w && self.px[(row + l) as usize] == old {
                self.px[(row + l) as usize] = self.color;
                for (ny, f) in [(y - 1, &mut up), (y + 1, &mut dn)] { if ny >= 0 && ny < self.h { let m = self.px[(ny * self.w + l) as usize] == old; if m && !*f { s.push((l, ny)) } *f = m } }
                l += 1;
            }
        }
    }
    fn act(&mut self, a: A) {
        match a {
            A::Tool(t) => self.tool = t, A::Color(c) => self.color = c, A::Size(s) => self.size = s,
            A::Undo => if let Some(p) = self.undo.pop() { self.redo.push(core::mem::replace(&mut self.px, p)); self.dirty = true },
            A::Redo => if let Some(p) = self.redo.pop() { self.undo.push(core::mem::replace(&mut self.px, p)); self.dirty = true },
            A::New => os().open(AppId::Paint, ""),
            A::Save => {
                let p = match &self.path { Some(p) if p.to_lowercase().ends_with(".png") => p.clone(), _ => os().free_name("/Pictures", "Drawing.png") };
                let r = os().fs.write(&p, &img::encode_png(&self.px, self.w as usize, self.h as usize));
                if os().report(r) { os().toast("Picture saved", &p); self.path = Some(p); self.dirty = false }
            }
        }
    }
    fn origin(&self, w: i32, h: i32) -> (i32, i32) { (((w - self.w) / 2).max(8), TOP + ((h - TOP - self.h) / 2).max(8)) }
}
impl App for Paint {
    fn title(&self) -> String { format!("{}{} - Paint", if self.dirty { "• " } else { "" }, self.path.as_deref().map_or("Untitled", fs::name)) }
    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let t = theme();
        self.hits.0.clear();
        let o = self.origin(w, h);
        c.within(rect(0, TOP, w, h - TOP), |c| c.image(&self.px, self.w, self.h, o.0, o.1 - TOP));
        c.fill(rect(0, 0, w, TOP), t.panel);
        let mut x = 8;
        for (l, a, on) in [("Brush", A::Tool(Brush), self.tool == Brush), ("Line", A::Tool(Line), self.tool == Line), ("Box", A::Tool(Rect), self.tool == Rect), ("Oval", A::Tool(Oval), self.tool == Oval), ("Fill", A::Tool(Fill), self.tool == Fill), ("Eraser", A::Tool(Eraser), self.tool == Eraser), ("Pick", A::Tool(Pick), self.tool == Pick), ("Undo", A::Undo, false), ("Redo", A::Redo, false), ("New", A::New, false), ("Save", A::Save, false)] {
            let bw = width(l, 13, on) + 22;
            let r = rect(x, 7, bw, 30);
            c.button(r, l, on);
            self.hits.add(r, a);
            x += bw + 5;
        }
        for (i, k) in COLORS.iter().enumerate() { let r = rect(10 + i as i32 * 29, 46, 26, 26); c.round(r, 13, *k); c.outline(r, 13, t.dim, 160); if *k == self.color { c.outline(r.pad(3), 16, t.accent, 255) } self.hits.add(r, A::Color(*k)); }
        for (i, s) in [2, 6, 12, 24].into_iter().enumerate() { let r = rect(550 + i as i32 * 36, 43, 32, 32); if s == self.size { c.round(r, 7, t.hover) } c.round(rect(r.x + 16 - s / 2, r.y + 16 - s / 2, s, s), s / 2, t.text); self.hits.add(r, A::Size(s)); }
    }
    fn event(&mut self, e: Ev, w: i32, h: i32) {
        let o = self.origin(w, h);
        match e {
            Ev::Down(x, y, 0, _) if y < TOP => if let Some(a) = self.hits.at(x, y) { self.act(a) },
            Ev::Down(x, y, 0, _) => {
                self.warned = false;
                let p = (x - o.0, y - o.1);
                if p.0 < 0 || p.1 < 0 || p.0 >= self.w || p.1 >= self.h { return }
                if self.tool == Pick { self.color = self.px[(p.1 * self.w + p.0) as usize]; self.tool = Brush; return }
                self.undo.push(self.px.clone());
                if self.undo.len() > 8 { self.undo.remove(0); }
                self.redo.clear();
                self.dirty = true;
                self.start = p;
                match self.tool { Fill => return self.flood(p.0, p.1), Brush => self.dab(p.0, p.1, self.color), Eraser => self.dab(p.0, p.1, 0xFFFFFF), _ => self.before = self.px.clone() }
                self.last = Some(p);
            }
            Ev::Move(x, y, true) => if let Some(l) = self.last {
                let p = (x - o.0, y - o.1);
                let (s, c) = (self.start, self.color);
                match self.tool {
                    Brush => self.line(l, p, c), Eraser => self.line(l, p, 0xFFFFFF),
                    Line => { self.px.copy_from_slice(&self.before); self.line(s, p, c) }
                    Rect => { self.px.copy_from_slice(&self.before); for (a, b) in [((s.0, s.1), (p.0, s.1)), ((p.0, s.1), p), (p, (s.0, p.1)), ((s.0, p.1), s)] { self.line(a, b, c) } }
                    Oval => {
                        self.px.copy_from_slice(&self.before);
                        use ferrite_core::font::{cos, sin};
                        let (cx, cy, rx, ry) = ((s.0 + p.0) / 2, (s.1 + p.1) / 2, (s.0 - p.0).abs() / 2, (s.1 - p.1).abs() / 2);
                        let q = |d: i32| (cx + rx * cos(d) / 4096, cy + ry * sin(d) / 4096);
                        for d in (0..360).step_by(5) { self.line(q(d), q(d + 5), c) }
                    }
                    _ => {}
                }
                self.last = Some(p);
            },
            Ev::Up(..) => { self.last = None; self.before = Vec::new() }
            Ev::Key(k) if k.ctrl => match k.key { Key::Char('z') => self.act(A::Undo), Key::Char('y') => self.act(A::Redo), Key::Char('s') => self.act(A::Save), _ => {} },
            _ => {}
        }
    }
    fn close(&mut self) -> bool { if !self.dirty || self.warned { return true } self.warned = true; os().toast("Unsaved drawing", "Press Ctrl+S to save, or close again to discard."); false }
}
