//! State shared by the desktop and the apps, plus reusable widgets.
use crate::{fs::Fs, gfx::*, input::{Key, KeyEvent}};
use alloc::{boxed::Box, format, string::{String, ToString}, vec::Vec};
use ferrite_core::font::Font;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AppId { Files, Browser, Notepad, Terminal, Calculator, Paint, Photos, Tasks, Settings, Mines, Snake }
use AppId::*;
pub const APPS: [AppId; 11] = [Files, Browser, Notepad, Terminal, Calculator, Paint, Photos, Tasks, Settings, Mines, Snake];
impl AppId {
    pub fn name(self) -> &'static str { match self { Files => "Files", Browser => "Browser", Notepad => "Notepad", Terminal => "Terminal", Calculator => "Calculator", Paint => "Paint", Photos => "Photos", Tasks => "Task Manager", Settings => "Settings", Mines => "Minesweeper", Snake => "Snake" } }
    fn look(self) -> (u32, u32, &'static str) {
        match self {
            Files => (0xF6B73C, 0xDB8A1E, "14 26 14 74 40 74 48 66 86 66 86 26 14 26;14 54 86 54"),
            Browser => (0xF0804F, 0xC94A28, "a50 50 36 36 0 360;a50 50 15 36 0 360;14 50 86 50"),
            Notepad => (0x5AA7F2, 0x2F6FCB, "26 14 26 86 74 86 74 14 26 14;38 66 62 66;38 50 62 50;38 34 52 34"),
            Terminal => (0x4A505C, 0x262A33, "20 70 42 50 20 30;50 28 80 28"),
            Calculator => (0x47BFA0, 0x238A73, "26 14 26 86 74 86 74 14 26 14;38 72 62 72;38 50 38 51;50 50 50 51;62 50 62 51;38 32 38 33;50 32 50 33;62 32 62 33"),
            Paint => (0xB48BFF, 0x7A4FD8, "a50 50 36 34 40 350;a34 62 4 4 0 360;a54 68 4 4 0 360;a30 40 4 4 0 360;84 44 64 44 60 34"),
            Photos => (0xF27BA4, 0xC23F74, "14 22 14 78 86 78 86 22 14 22;18 30 40 54 56 38 66 48 82 32;a66 62 5 5 0 360"),
            Tasks => (0x6FCF7C, 0x31974A, "12 46 30 46 42 76 58 22 68 46 88 46"),
            Settings => (0x9AA3B2, 0x5E6777, "14 70 86 70;14 50 86 50;14 30 86 30;a62 70 7 7 0 360;a34 50 7 7 0 360;a58 30 7 7 0 360"),
            Mines => (0xEF6A6A, 0xB93A3A, "a50 48 22 22 0 360;50 80 50 16;18 48 82 48;28 70 72 26;28 26 72 70"),
            Snake => (0x9CCB4A, 0x5E9422, "18 28 18 50 44 50 44 72 80 72 80 40 64 40"),
        }
    }
    pub fn icon(self, c: &mut Canvas, x: i32, y: i32, s: i32) {
        let (a, b, p) = self.look();
        c.shape(rect(x, y, s, s), s * 26 / 100, a, b, 255);
        let i = s * 74 / 100;
        c.glyph(p, x + (s - i) / 2, y + (s - i) / 2, i, (s * 5 / 20).max(5), 0xFFFFFF);
    }
}
pub mod ic {
    pub const FOLDER: &str = "10 22 10 78 40 78 48 68 90 68 90 22 10 22;10 56 90 56";
    pub const FILE: &str = "24 10 24 90 60 90 76 72 76 10 24 10;60 90 60 72 76 72;36 52 64 52;36 36 64 36";
    pub const PIC: &str = "10 18 10 82 90 82 90 18 10 18;14 28 40 56 58 38 68 48 86 30;a68 64 6 6 0 360";
    pub const BACK: &str = "58 82 26 50 58 18"; pub const FWD: &str = "42 82 74 50 42 18"; pub const UP: &str = "50 14 50 86;20 56 50 86 80 56"; pub const RELOAD: &str = "a50 50 34 34 60 340;84 72 68 80 60 62"; pub const HOME: &str = "10 48 50 86 90 48;22 58 22 14 78 14 78 58";
    pub const CLOSE: &str = "16 16 84 84;16 84 84 16"; pub const MIN: &str = "16 50 84 50"; pub const MAX: &str = "18 18 18 82 82 82 82 18 18 18"; pub const REST: &str = "14 14 14 68 68 68 68 14 14 14;32 68 32 86 86 86 86 32 68 32";
    pub const SEARCH: &str = "a42 58 30 30 0 360;64 36 90 10"; pub const PLUS: &str = "50 16 50 84;16 50 84 50"; pub const TRASH: &str = "14 78 86 78;36 78 36 90 64 90 64 78;24 78 30 10 70 10 76 78;42 62 42 26;58 62 58 26"; pub const SAVE: &str = "14 14 14 86 72 86 86 72 86 14 14 14;30 86 30 62 66 62 66 86;28 14 28 42 72 42 72 14";
    pub const POWER: &str = "50 92 50 52;a50 44 36 36 -225 45"; pub const NET: &str = "a50 20 60 60 45 135;a50 20 38 38 45 135;a50 20 16 16 45 135;50 16 50 18"; pub const NONET: &str = "a50 20 60 60 45 135;a50 20 38 38 45 135;14 14 86 86"; pub const LOCK: &str = "20 12 20 54 80 54 80 12 20 12;a50 54 20 30 0 180"; pub const CHECK: &str = "14 50 40 22 88 76"; pub const DISK: &str = "10 24 10 60 90 60 90 24 10 24;10 60 24 80 76 80 90 60;72 42 74 42"; pub const RESTART: &str = "a50 48 36 36 120 420;24 92 30 72 50 80";
    /// The Ferrite mark: a bar magnet's poles with field arcs.
    pub const LOGO: &str = "28 12 28 88 80 88;28 50 66 50;a74 26 12 12 0 360";
}

pub struct Settings { pub dark: bool, pub accent: usize, pub wall: usize, pub german: bool, pub seconds: bool }
pub struct Stats { pub cpu: Vec<u8>, pub mem: Vec<u32>, pub mhz: u64, pub frame_us: u64 }
#[derive(Clone)]
pub struct Task { pub id: u32, pub app: AppId, pub title: String, pub mem: i64, pub cpu: u32 }
pub enum Ask { Open(AppId, String), Toast(String, String), Close(u32), Focus(u32), Wallpaper, Mode(usize, usize), Power(u32), Menu(i32, i32, Vec<(String, u32)>) }
pub struct Os { pub fs: Fs, pub font: Font, pub set: Settings, pub clip: String, pub files: Option<(Vec<String>, bool)>, pub asks: Vec<Ask>, pub stats: Stats, pub tasks: Vec<Task>, pub changed: u32, pub screen: (usize, usize), pub modes: bool }
static mut OS: Option<Os> = None;
pub fn ready() -> bool { unsafe { OS.is_some() } }
pub fn os() -> &'static mut Os { unsafe { OS.as_mut().unwrap() } }
pub const TRASH: &str = "/System/Recycle Bin";

pub fn init(screen: (usize, usize), modes: bool) {
    let mut fs = Fs::mount();
    if !fs.exists(TRASH) { let _ = fs.mkdir(TRASH); }
    let mut set = Settings { dark: true, accent: 0, wall: 0, german: true, seconds: false };
    if let Some(t) = fs.read("/System/settings.txt").and_then(|d| core::str::from_utf8(d).ok()) {
        for (k, v) in t.lines().filter_map(|l| l.split_once('=')) {
            let n = v.parse::<usize>().unwrap_or(0);
            match k { "dark" => set.dark = n == 1, "accent" => set.accent = n, "wallpaper" => set.wall = n, "german" => set.german = n == 1, "seconds" => set.seconds = n == 1, _ => {} }
        }
    }
    unsafe { OS = Some(Os { fs, font: Font::new(), set, clip: String::new(), files: None, asks: Vec::new(), stats: Stats { cpu: Vec::new(), mem: Vec::new(), mhz: 0, frame_us: 0 }, tasks: Vec::new(), changed: 0, screen, modes }) }
}
impl Os {
    pub fn open(&mut self, a: AppId, arg: &str) { self.asks.push(Ask::Open(a, arg.into())) }
    pub fn toast(&mut self, title: &str, text: &str) { self.asks.push(Ask::Toast(title.into(), text.into())) }
    /// Shows the reason when a file operation fails.
    pub fn report(&mut self, r: Result<(), &'static str>) -> bool { self.changed += 1; if let Err(e) = r { self.toast("That didn't work", e); false } else { true } }
    pub fn save_settings(&mut self) {
        let s = &self.set;
        let t = format!("dark={}\naccent={}\nwallpaper={}\ngerman={}\nseconds={}\n", s.dark as u8, s.accent, s.wall, s.german as u8, s.seconds as u8);
        let r = self.fs.write("/System/settings.txt", t.as_bytes());
        self.report(r);
    }
    pub fn open_path(&mut self, p: &str) {
        if self.fs.is_dir(p) { self.open(AppId::Files, p) }
        else { let l = p.to_lowercase(); self.open(if l.ends_with(".png") || l.ends_with(".jpg") || l.ends_with(".jpeg") { AppId::Photos } else if l.ends_with(".html") || l.ends_with(".htm") { AppId::Browser } else { AppId::Notepad }, p) }
    }
    /// A path in `dir` that isn't taken, based on `name`.
    pub fn free_name(&self, dir: &str, name: &str) -> String {
        let (a, b) = match name.rfind('.') { Some(i) if i > 0 => name.split_at(i), _ => (name, "") };
        (1..).map(|i| crate::fs::join(dir, &if i == 1 { name.to_string() } else { format!("{a} ({i}){b}") })).find(|p| !self.fs.exists(p)).unwrap()
    }
    pub fn trash(&mut self, p: &str) {
        let r = if p.starts_with(TRASH) { if p == TRASH { Err("This folder is part of the system.") } else { self.fs.remove(p) } } else { let to = self.free_name(TRASH, crate::fs::name(p)); self.fs.rename(p, &to) };
        self.report(r);
    }
    pub fn copy_tree(&mut self, from: &str, to: &str) -> Result<(), &'static str> {
        if !self.fs.is_dir(from) { let d = self.fs.read(from).ok_or("The file no longer exists.")?.to_vec(); return self.fs.write(to, &d) }
        if to == from || to.starts_with(&format!("{from}/")) { return Err("A folder can't be copied into itself.") }
        self.fs.mkdir(to)?;
        for (n, _, _) in self.fs.list(from) { self.copy_tree(&crate::fs::join(from, &n), &crate::fs::join(to, &n))? }
        Ok(())
    }
    pub fn paste_files(&mut self, dir: &str) {
        let Some((list, cut)) = self.files.clone() else { return };
        for p in &list {
            if cut && crate::fs::parent(p) == dir { continue }
            let to = self.free_name(dir, crate::fs::name(p));
            let r = if cut { self.fs.rename(p, &to) } else { self.copy_tree(p, &to) };
            self.report(r);
        }
        if cut { self.files = None }
    }
}
pub fn size_text(n: usize) -> String { if n < 1024 { format!("{n} B") } else if n < 1 << 20 { format!("{} KB", n.div_ceil(1024)) } else { format!("{}.{} MB", n >> 20, (n & 0xFFFFF) * 10 >> 20) } }

#[derive(Clone, Copy, Debug)]
pub enum Ev { Key(KeyEvent), Down(i32, i32, u8, u8), Up(i32, i32), Move(i32, i32, bool), Wheel(i32), Menu(u32) } // Down: x, y, button (0 left, 1 right), click count
pub trait App {
    fn title(&self) -> String;
    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32);
    /// Handles input; `w`/`h` are the client size.
    fn event(&mut self, e: Ev, w: i32, h: i32);
    /// Called about 60 times a second; return true to redraw.
    fn tick(&mut self) -> bool { false }
    /// Asked before closing; false keeps the window open.
    fn close(&mut self) -> bool { true }
    /// Text goes here, so show the text cursor.
    fn texty(&self, _x: i32, _y: i32) -> bool { false }
}
pub type AppBox = Box<dyn App>;

/// Clickable areas recorded while drawing.
pub struct Hits<A>(pub Vec<(Rect, A)>);
impl<A: Clone> Hits<A> {
    pub fn new() -> Self { Hits(Vec::new()) }
    pub fn at(&self, x: i32, y: i32) -> Option<A> { self.0.iter().rev().find(|h| h.0.has(x, y)).map(|h| h.1.clone()) }
    pub fn add(&mut self, r: Rect, a: A) -> Rect { self.0.push((r, a)); r }
}

/// Text editor widget, single or multi line.
pub struct TextBox { pub text: Vec<char>, pub cur: usize, anchor: usize, pub multi: bool, sx: i32, sy: i32, size: i32, undo: Vec<(Vec<char>, usize)>, redo: Vec<(Vec<char>, usize)>, goal: Option<i32>, pub dirty: bool, typing: bool, area: Rect, reveal: bool }
impl TextBox {
    pub fn new(s: &str, multi: bool, size: i32) -> TextBox {
        let text: Vec<char> = s.chars().filter(|c| *c != '\r').collect();
        TextBox { cur: if multi { 0 } else { text.len() }, anchor: if multi { 0 } else { text.len() }, text, multi, sx: 0, sy: 0, size, undo: Vec::new(), redo: Vec::new(), goal: None, dirty: false, typing: false, area: rect(0, 0, 100, 30), reveal: false }
    }
    pub fn get(&self) -> String { self.text.iter().collect() }
    pub fn set(&mut self, s: &str) { *self = TextBox { area: self.area, ..TextBox::new(s, self.multi, self.size) } }
    pub fn select_all(&mut self) { self.anchor = 0; self.cur = self.text.len() }
    fn range(&self) -> (usize, usize) { (self.cur.min(self.anchor), self.cur.max(self.anchor)) }
    pub fn selected(&self) -> String { let (a, b) = self.range(); self.text[a..b].iter().collect() }
    fn lh(&self) -> i32 { self.size * 3 / 2 + if self.multi { 2 } else { 0 } }
    fn adv(&self, c: char) -> i32 { if c == '\t' { os().font.get(' ', self.size, false).advance * 4 } else { os().font.get(c, self.size, false).advance } }
    fn start(&self, i: usize) -> usize { self.text[..i].iter().rposition(|c| *c == '\n').map_or(0, |p| p + 1) }
    fn end(&self, i: usize) -> usize { self.text[i..].iter().position(|c| *c == '\n').map_or(self.text.len(), |p| i + p) }
    fn x_of(&self, i: usize) -> i32 { self.text[self.start(i)..i].iter().map(|c| self.adv(*c)).sum() }
    fn at_x(&self, line: usize, x: i32) -> usize { let (mut w, mut i) = (0, line); let e = self.end(line); while i < e { let a = self.adv(self.text[i]); if w + a / 2 >= x { break } w += a; i += 1 } i }
    fn row(&self, i: usize) -> i32 { self.text[..i].iter().filter(|c| **c == '\n').count() as i32 }
    fn save(&mut self, typing: bool) {
        if !(typing && self.typing) { self.undo.push((self.text.clone(), self.cur)); if self.undo.len() > 60 { self.undo.remove(0); } self.redo.clear() }
        self.typing = typing;
        self.dirty = true;
    }
    pub fn insert(&mut self, s: &str) {
        let typing = s.chars().count() == 1 && s != "\n" && s != " ";
        self.save(typing);
        let (a, b) = self.range();
        let v: Vec<char> = s.chars().filter(|c| *c != '\r' && (self.multi || *c != '\n')).collect();
        self.cur = a + v.len();
        self.anchor = self.cur;
        self.text.splice(a..b, v);
        self.reveal = true;
    }
    fn erase(&mut self, a: usize, b: usize) { if a < b { self.save(false); self.text.drain(a..b); self.cur = a; self.anchor = a; self.reveal = true } }
    fn word(&self, mut i: usize, fwd: bool) -> usize {
        let w = |c: char| c.is_alphanumeric() || c == '_';
        if fwd { while i < self.text.len() && w(self.text[i]) { i += 1 } while i < self.text.len() && !w(self.text[i]) { i += 1 } }
        else { while i > 0 && !w(self.text[i - 1]) { i -= 1 } while i > 0 && w(self.text[i - 1]) { i -= 1 } }
        i
    }
    /// Returns true if the key was used.
    pub fn key(&mut self, k: KeyEvent) -> bool {
        let (a, b) = self.range();
        if !matches!(k.key, Key::Up | Key::Down | Key::PageUp | Key::PageDown) { self.goal = None }
        let mut go = |s: &mut Self, to: usize| { s.cur = to; if !k.shift { s.anchor = to } s.typing = false; s.reveal = true };
        match k.key {
            Key::Char(c) if k.ctrl => match c.to_ascii_lowercase() {
                'a' => self.select_all(),
                'c' | 'x' => { if a != b { os().clip = self.selected(); if c.eq_ignore_ascii_case(&'x') { self.erase(a, b) } } }
                'v' => { let s = os().clip.clone(); if !s.is_empty() { self.insert(&s) } }
                'z' => if let Some((t, c)) = self.undo.pop() { self.redo.push((core::mem::replace(&mut self.text, t), self.cur)); self.cur = c.min(self.text.len()); self.anchor = self.cur; self.typing = false; self.dirty = true; self.reveal = true },
                'y' => if let Some((t, c)) = self.redo.pop() { self.undo.push((core::mem::replace(&mut self.text, t), self.cur)); self.cur = c.min(self.text.len()); self.anchor = self.cur; self.dirty = true; self.reveal = true },
                _ => return false,
            },
            Key::Char(c) => { let mut b = [0; 4]; self.insert(c.encode_utf8(&mut b)) }
            Key::Enter if self.multi => {
                let s = self.start(a);
                let ind: String = self.text[s..a].iter().take_while(|c| **c == ' ').collect();
                self.insert(&format!("\n{ind}"));
            }
            Key::Tab if self.multi => self.insert("    "),
            Key::Back => if a != b { self.erase(a, b) } else if a > 0 { let s = if k.ctrl { self.word(a, false) } else { a - 1 }; self.erase(s, a) },
            Key::Delete => if a != b { self.erase(a, b) } else if a < self.text.len() { let e = if k.ctrl { self.word(a, true) } else { a + 1 }; self.erase(a, e) },
            Key::Left => { let t = if k.ctrl { self.word(self.cur, false) } else if a != b && !k.shift { a } else { self.cur.saturating_sub(1) }; go(self, t) }
            Key::Right => { let t = if k.ctrl { self.word(self.cur, true) } else if a != b && !k.shift { b } else { (self.cur + 1).min(self.text.len()) }; go(self, t) }
            Key::Home => { let t = if k.ctrl { 0 } else { self.start(self.cur) }; go(self, t) }
            Key::End => { let t = if k.ctrl { self.text.len() } else { self.end(self.cur) }; go(self, t) }
            Key::Up | Key::Down | Key::PageUp | Key::PageDown if self.multi => {
                let x = *self.goal.get_or_insert(self.x_of(self.cur));
                let n = if matches!(k.key, Key::PageUp | Key::PageDown) { (self.area.h / self.lh()).max(2) - 1 } else { 1 };
                let mut l = self.start(self.cur);
                for _ in 0..n { if matches!(k.key, Key::Up | Key::PageUp) { if l > 0 { l = self.start(l - 1) } } else { let e = self.end(l); if e < self.text.len() { l = e + 1 } } }
                let t = self.at_x(l, x);
                go(self, t);
                self.goal = Some(x);
            }
            _ => return false,
        }
        true
    }
    fn hit(&self, x: i32, y: i32) -> usize {
        let row = if self.multi { ((y - self.area.y - 6 + self.sy) / self.lh()).max(0) } else { 0 };
        let mut l = 0;
        for _ in 0..row { let e = self.end(l); if e >= self.text.len() { break } l = e + 1 }
        self.at_x(l, x - self.area.x - 10 + self.sx)
    }
    pub fn mouse(&mut self, e: Ev) {
        match e {
            Ev::Down(x, y, 0, n) => {
                self.cur = self.hit(x, y);
                self.anchor = self.cur;
                self.typing = false;
                if n == 2 { let c = self.cur; self.anchor = self.word((c + 1).min(self.text.len()), false); while self.cur < self.text.len() && self.text[self.cur].is_alphanumeric() { self.cur += 1 } }
                if n >= 3 { self.anchor = self.start(self.cur); self.cur = self.end(self.cur) }
            }
            Ev::Move(x, y, true) => { self.cur = self.hit(x, y); self.reveal = true }
            Ev::Wheel(d) if self.multi => self.sy = (self.sy + d * self.lh() * 3).lim(0, self.max_y()),
            _ => {}
        }
    }
    fn max_y(&self) -> i32 { ((self.row(self.text.len()) + 1) * self.lh() + 20 - self.area.h).max(0) }
    pub fn draw(&mut self, c: &mut Canvas, r: Rect, focus: bool, hint: &str) {
        let t = theme();
        self.area = r;
        let lh = self.lh();
        if core::mem::take(&mut self.reveal) {
            let x = self.x_of(self.cur);
            self.sx = self.sx.lim((x - r.w + 40).max(0), x.max(0));
            let y = self.row(self.cur) * lh;
            self.sy = self.sy.lim((y - r.h + lh + 14).max(0), y);
        }
        self.sy = self.sy.min(self.max_y());
        let (a, b) = self.range();
        let y0 = if self.multi { 6 - self.sy } else { (r.h - lh) / 2 };
        let total = self.max_y() + r.h;
        c.within(r, |c| {
            if self.text.is_empty() { c.label(hint, 10, y0, r.w - 20, self.size, false, t.dim); }
            let (mut i, mut y) = (0, y0);
            loop {
                let e = self.end(i);
                if y + lh > 0 && y < r.h {
                    let mut x = 10 - self.sx;
                    for k in i..=e {
                        if k == self.cur && focus { c.fill(rect(x - 1, y + 1, 2, lh - 2), t.accent) }
                        let ch = self.text.get(k).copied().unwrap_or('\n');
                        let w = if k == e { 6 } else { self.adv(ch) };
                        if k >= a && k < b { c.tint(rect(x, y, w, lh), t.accent, 90) }
                        if k < e && x < r.w && x + w > 0 && ch != '\t' { let mut s = [0; 4]; c.text(ch.encode_utf8(&mut s), x, y, self.size, false, t.text); }
                        x += w;
                    }
                }
                y += lh;
                if e >= self.text.len() || y > r.h { break }
                i = e + 1;
            }
            if self.multi { c.scrollbar(rect(0, 0, r.w, r.h), self.sy, total) }
        });
    }
    /// Draws the box with a border, for single-line fields.
    pub fn field(&mut self, c: &mut Canvas, r: Rect, focus: bool, hint: &str) {
        let t = theme();
        c.round(r, 8, if t.dark { 0x17191D } else { 0xFFFFFF });
        c.outline(r, 8, if focus { t.accent } else { t.line }, 255);
        self.draw(c, r, focus, hint);
    }
}
