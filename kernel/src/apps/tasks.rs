use crate::{arch, gfx::*, input::Key, mem, os::*};
use alloc::{format, string::String, vec::Vec};
pub struct Tasks { sel: Option<u32>, hits: Hits<u32>, end: Rect, seen: usize, last: u64 }
impl Tasks { pub fn new() -> Tasks { Tasks { sel: None, hits: Hits::new(), end: rect(0, 0, 0, 0), seen: 0, last: 0 } } }
fn graph(c: &mut Canvas, r: Rect, title: &str, value: &str, v: &[i32], color: u32) {
    let t = theme();
    c.round(r, 10, t.panel);
    c.text(title, r.x + 14, r.y + 8, 13, false, t.dim);
    c.text(value, r.x + 14, r.y + 28, 20, true, t.text);
    let g = rect(r.x + 14, r.y + 66, r.w - 28, r.h - 80);
    c.fill(rect(g.x, g.y + g.h, g.w, 1), t.line);
    let n = v.len() as i32;
    for i in 1..n { let f = |i: i32| (g.x + g.w - (n - 1 - i) * g.w / 119, g.y + g.h - 1 - v[i as usize].min(1000) * (g.h - 2) / 1000); let (a, b) = (f(i - 1), f(i)); for x in a.0..b.0 { let y = a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0); c.tint(rect(x, y, 1, g.y + g.h - y), color, 50) } c.line(a.0, a.1, b.0, b.1, color) }
}
impl App for Tasks {
    fn title(&self) -> String { "Task Manager".into() }
    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let t = theme();
        let s = &os().stats;
        self.hits.0.clear();
        let (used, total) = mem::usage();
        let gw = (w - 36) / 2;
        graph(c, rect(12, 12, gw, 170), "Processor", &format!("{} %", s.cpu.last().unwrap_or(&0)), &s.cpu.iter().map(|v| *v as i32 * 10).collect::<Vec<_>>(), 0x3E8EF7);
        graph(c, rect(24 + gw, 12, gw, 170), "Memory", &format!("{} of {}", size_text(used), size_text(total)), &s.mem.iter().map(|v| (*v as usize * 1000 / (total / 1024)) as i32).collect::<Vec<_>>(), t.accent);
        c.text("App", 24, 194, 12, false, t.dim); c.text("Memory", w - 220, 194, 12, false, t.dim); c.text("Processor", w - 110, 194, 12, false, t.dim);
        c.fill(rect(12, 217, w - 24, 1), t.line);
        for (i, k) in os().tasks.iter().enumerate() {
            let r = rect(12, 222 + i as i32 * 36, w - 24, 34);
            if r.y + 34 > h - 56 { break }
            if self.sel == Some(k.id) { c.shape(r, 7, t.accent, t.accent, 60) } else if c.hot(r) { c.round(r, 7, t.panel) }
            k.app.icon(c, r.x + 8, r.y + 5, 24);
            c.label(&k.title, r.x + 42, r.y + 7, w - 290, 13, false, t.text);
            c.text(&size_text(k.mem as usize), w - 220, r.y + 7, 13, false, t.text);
            c.text(&format!("{}.{} %", k.cpu / 10, k.cpu % 10), w - 110, r.y + 7, 13, false, t.text);
            self.hits.add(r, k.id);
        }
        c.fill(rect(0, h - 50, w, 50), t.panel);
        let up = arch::ms() / 1000;
        c.text(&format!("Up {}:{:02}:{:02}     {} MHz     Last frame {}.{} ms", up / 3600, up / 60 % 60, up % 60, s.mhz, s.frame_us / 1000, s.frame_us / 100 % 10), 16, h - 34, 12, false, t.dim);
        self.end = rect(w - 116, h - 42, 104, 34);
        if self.sel.is_some() { c.button(self.end, "End task", true) } else { c.outline(self.end, 7, t.line, 255); c.center("End task", self.end, 13, false, t.dim) }
    }
    fn event(&mut self, e: Ev, _: i32, _: i32) {
        match e {
            Ev::Down(x, y, 0, _) => if self.end.has(x, y) { if let Some(i) = self.sel.take() { os().asks.push(Ask::Close(i)) } } else { self.sel = self.hits.at(x, y) },
            Ev::Key(k) if k.key == Key::Delete => if let Some(i) = self.sel.take() { os().asks.push(Ask::Close(i)) },
            _ => {}
        }
    }
    fn tick(&mut self) -> bool { let s = arch::ms() / 1000; if s != self.last || self.seen != os().tasks.len() { self.last = s; self.seen = os().tasks.len(); true } else { false } }
}
