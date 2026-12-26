use crate::{fs, gfx::*, input::Key, os::*};
use alloc::{format, string::String};
pub struct Notepad { path: Option<String>, text: TextBox, ask: Option<TextBox>, area: Rect, warned: bool, bar: [Rect; 4] }
impl Notepad {
    pub fn new(p: &str) -> Notepad {
        let mut n = Notepad { path: None, text: TextBox::new("", true, 15), ask: None, area: rect(0, 0, 0, 0), warned: false, bar: [rect(0, 0, 0, 0); 4] };
        if let Some(d) = os().fs.read(p) {
            if d.len() > 1 << 20 { os().toast("File too large", "Notepad opens files up to 1 MB."); return n }
            if d.contains(&0) { os().toast("Can't open this file", "It isn't a text file."); return n }
            n.text = TextBox::new(&String::from_utf8_lossy(d), true, 15);
            n.path = Some(p.into());
        }
        n
    }
    fn save(&mut self, as_new: bool) {
        match (&self.path, as_new) {
            (Some(p), false) => { let r = os().fs.write(p, self.text.get().as_bytes()); if os().report(r) { self.text.dirty = false } }
            _ => { let mut t = TextBox::new(self.path.as_deref().unwrap_or("/Documents/Untitled.txt"), false, 14); t.select_all(); self.ask = Some(t) }
        }
    }
}
impl App for Notepad {
    fn title(&self) -> String { format!("{}{} - Notepad", if self.text.dirty { "• " } else { "" }, self.path.as_deref().map_or("Untitled", fs::name)) }
    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        let t = theme();
        c.fill(rect(0, 0, w, 42), t.panel);
        let mut x = 8;
        for (i, l) in ["New", "Save", "Save as"].iter().enumerate() { let bw = width(l, 13, false) + 26; self.bar[i] = rect(x, 6, bw, 30); c.button(self.bar[i], l, false); x += bw + 6 }
        self.area = rect(0, 42, w, h - 42 - 26);
        self.text.draw(c, self.area, self.ask.is_none(), "Start typing…");
        c.fill(rect(0, h - 26, w, 26), t.panel);
        let line = self.text.text[..self.text.cur].iter().filter(|c| **c == '\n').count() + 1;
        let col = self.text.text[..self.text.cur].iter().rev().take_while(|c| **c != '\n').count() + 1;
        c.text(&format!("Line {line}, column {col}     {} characters", self.text.text.len()), 12, h - 23, 12, false, t.dim);
        if let Some(a) = &mut self.ask {
            let r = rect((w - 440) / 2, 60, 440, 130);
            c.shadow(r, 12, 20, 110); c.round(r, 12, t.panel); c.outline(r, 12, t.line, 255);
            c.text("Save as", r.x + 18, r.y + 10, 15, true, t.text);
            a.field(c, rect(r.x + 18, r.y + 40, r.w - 36, 34), true, "/Documents/name.txt");
            self.bar[3] = rect(r.x + r.w - 98, r.y + 86, 80, 32);
            c.button(self.bar[3], "Save", true);
        }
    }
    fn event(&mut self, e: Ev, _: i32, _: i32) {
        self.warned = false;
        let mut done = false;
        if let Some(a) = &mut self.ask {
            match e { Ev::Key(k) => match k.key { Key::Enter => done = true, Key::Esc => { self.ask = None; return } _ => { a.key(k); } }, Ev::Down(x, y, ..) if self.bar[3].has(x, y) => done = true, Ev::Down(_, y, ..) if y > 200 => { self.ask = None; return } _ => a.mouse(e) }
            if !done { return }
            let mut p = a.get();
            p = String::from(p.trim());
            if !p.starts_with('/') { p = format!("/Documents/{p}") }
            if !fs::name(&p).contains('.') { p.push_str(".txt") }
            let r = os().fs.write(&p, self.text.get().as_bytes());
            if os().report(r) { self.path = Some(p); self.text.dirty = false; self.ask = None }
            return;
        }
        match e {
            Ev::Down(x, y, ..) if y < 42 => { if self.bar[0].has(x, y) { os().open(AppId::Notepad, "") } else if self.bar[1].has(x, y) { self.save(false) } else if self.bar[2].has(x, y) { self.save(true) } }
            Ev::Key(k) if k.ctrl && matches!(k.key, Key::Char('s' | 'S')) => self.save(k.shift),
            Ev::Key(k) if k.ctrl && k.key == Key::Char('n') => os().open(AppId::Notepad, ""),
            Ev::Key(k) => { self.text.key(k); }
            e => self.text.mouse(e),
        }
    }
    fn close(&mut self) -> bool {
        if !self.text.dirty || self.warned { return true }
        self.warned = true;
        os().toast("Unsaved changes", "Press Ctrl+S to save, or close again to discard.");
        false
    }
    fn texty(&self, x: i32, y: i32) -> bool { self.area.has(x, y) && x < self.area.w - 12 }
}
