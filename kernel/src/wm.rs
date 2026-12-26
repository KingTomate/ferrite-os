//! The desktop: windows, taskbar, Start menu, menus, notifications and the frame loop's compositor.
use crate::{apps, arch, fs, gfx::*, input::{Key, KeyEvent, Raw}, mem, net, os::*, uefi::Screen, vbox};
use alloc::{boxed::Box, format, string::{String, ToString}, vec::Vec};

const TITLE: i32 = 38;
const BAR: i32 = 50;
struct Win { id: u32, app: AppId, inner: AppBox, r: Rect, back: Rect, min: bool, max: bool, mem: i64, ticks: u64, cpu: u32, title: String }
impl Win {
    fn client(&self) -> Rect { rect(self.r.x + 1, self.r.y + TITLE, self.r.w - 2, self.r.h - TITLE - 1) }
    fn zone(&self) -> Rect { self.r.pad(26) }
    /// Runs app code while charging memory and CPU time to the window.
    fn run<T>(&mut self, f: impl FnOnce(&mut dyn App, Rect) -> T) -> T {
        let (m, t, c) = (mem::live(), arch::tsc(), self.client());
        let r = f(&mut *self.inner, c);
        self.mem += mem::live() as i64 - m as i64;
        self.ticks += arch::tsc() - t;
        r
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Drag { None, Move(u32, i32, i32), Size(u32, u8, Rect, i32, i32), Client(u32), Icon(usize, i32, i32) }
#[derive(Clone, PartialEq)]
enum Hit { Start, Pin(AppId), Clock, Tray, Launch(AppId), File(String), Web(String), Power(u32), Lock, Nothing, MonthBack, MonthNext, Toast(usize) }
struct Menu { r: Rect, items: Vec<(String, u32)>, owner: Option<u32>, path: String }
#[derive(PartialEq, Clone, Copy)]
enum Fly { None, Start, Calendar, Net }

pub struct Desk {
    fb: *mut u32, stride: usize, swap: bool, w: i32, h: i32, back: Vec<u32>, wall: Vec<u32>, dmg: Rect, wins: Vec<Win>, next: u32,
    mx: i32, my: i32, btn: u8, drag: Drag, snap: Option<Rect>, clicks: (u64, i32, i32, u8), vb: Option<vbox::VBox>, host_cursor: bool, shape: u8, cur_at: Rect, abs: (i32, i32),
    fly: Fly, fly_at: u64, search: TextBox, pick: usize, hits: Hits<Hit>, menu: Option<Menu>, toasts: Vec<(String, String, u64)>, tab: Option<usize>, month: (u32, u32), locked: bool, lock_at: u64,
    icons: Vec<(String, bool)>, sel: Option<usize>, rename: Option<(String, TextBox)>, seen: u32, last_min: u32, last_sec: u64, last_tick: u64, idle: u64, hint: Option<(usize, usize)>, hint_at: u64, online: bool,
}

const ARROW: [&str; 19] = ["X", "XX", "X.X", "X..X", "X...X", "X....X", "X.....X", "X......X", "X.......X", "X........X", "X.........X", "X......XXXXX", "X...X..X", "X..XX..X", "X.X  X..X", "XX   X..X", "X     X..X", "      X..X", "       XX"];
const IBEAM: [&str; 17] = ["XXX XXX", "X..X..X", "XXX.XXX", "  X.X", "  X.X", "  X.X", "  X.X", "  X.X", "  X.X", "  X.X", "  X.X", "  X.X", "  X.X", "  X.X", "XXX.XXX", "X..X..X", "XXX XXX"];
const SIZE: [&str; 15] = ["XXXXXXXX", "X.....X", "X....X", "X...X", "X....X", "X.X...X", "XX X...X   X", "X   X...X XX", "     X...X.X", "      X....X", "       X...X", "      X....X", "     X.....X", "    XXXXXXXX", ""];
fn cursor(shape: u8) -> (&'static [&'static str], (i32, i32)) { match shape { 1 => (&IBEAM, (3, 8)), 2 => (&SIZE, (6, 7)), _ => (&ARROW, (0, 0)) } }

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
fn weekday(y: u32, m: u32, d: u32) -> u32 { let y = if m < 3 { y - 1 } else { y }; (y + y / 4 - y / 100 + y / 400 + [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][m as usize - 1] + d + 6) % 7 } // 0 = Monday
fn days(y: u32, m: u32) -> u32 { match m { 2 => if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) { 29 } else { 28 }, 4 | 6 | 9 | 11 => 30, _ => 31 } }

impl Desk {
    pub fn new(s: &Screen, vb: Option<vbox::VBox>) -> Desk {
        let (w, h) = (s.w as i32, s.h as i32);
        let mut d = Desk { fb: s.base as *mut u32, stride: s.stride, swap: s.rgb, w, h, back: Vec::new(), wall: Vec::new(), dmg: rect(0, 0, w, h), wins: Vec::new(), next: 1, mx: w / 2, my: h / 2, btn: 0, drag: Drag::None, snap: None,
            clicks: (0, 0, 0, 0), vb, host_cursor: false, shape: 255, cur_at: rect(0, 0, 0, 0), abs: (-1, -1), fly: Fly::None, fly_at: 0, search: TextBox::new("", false, 15), pick: 0, hits: Hits::new(), menu: None, toasts: Vec::new(), tab: None,
            month: (2026, 1), locked: false, lock_at: 0, icons: Vec::new(), sel: None, rename: None, seen: u32::MAX, last_min: 99, last_sec: 0, last_tick: 0, idle: 0, hint: None, hint_at: 0, online: false };
        d.resize();
        d.set_cursor(0);
        d
    }
    fn resize(&mut self) {
        let n = (self.w * self.h) as usize;
        (self.back, self.wall) = (Vec::new(), Vec::new());
        (self.back, self.wall) = (alloc::vec![0; n], alloc::vec![0; n]);
        wallpaper(&mut self.wall, self.w, self.h, os().set.wall);
        os().screen = (self.w as usize, self.h as usize);
        for i in 0..self.wins.len() {
            if self.wins[i].max { self.wins[i].r = self.work() }
            else { let r = &mut self.wins[i].r; r.w = r.w.min(self.w - 8); r.h = r.h.min(self.h - BAR - 16); r.x = r.x.lim(0, self.w - r.w); r.y = r.y.lim(0, self.h - BAR - 14 - r.h.min(self.h - BAR - 14)) }
        }
        (self.mx, self.my) = (self.mx.min(self.w - 1), self.my.min(self.h - 1));
        self.all();
    }
    fn mode(&mut self, w: usize, h: usize) {
        if (w as i32, h as i32) == (self.w, self.h) || w * h > 2560 * 1600 { return }
        if let Some(s) = vbox::set_mode(w, h) { (self.w, self.h, self.stride) = (w as i32, h as i32, s); self.resize(); crate::log!("mode {}x{}", w, h) }
        else { os().toast("Display", "This resolution isn't available.") }
    }
    fn work(&self) -> Rect { rect(0, 0, self.w, self.h - BAR - 12) }
    fn all(&mut self) { self.dmg = rect(0, 0, self.w, self.h) }
    fn hurt(&mut self, r: Rect) { self.dmg = self.dmg.join(&r.cut(&rect(0, 0, self.w, self.h))) }
    fn hurt_win(&mut self, id: u32) { if let Some(w) = self.wins.iter().find(|w| w.id == id && !w.min) { let r = w.zone(); self.hurt(r) } }
    fn top(&self) -> Option<u32> { self.wins.iter().rev().find(|w| !w.min).map(|w| w.id) }
    fn win(&mut self, id: u32) -> Option<&mut Win> { self.wins.iter_mut().find(|w| w.id == id) }

    fn set_cursor(&mut self, s: u8) {
        if self.shape == s { return }
        self.shape = s;
        let (art, hot) = cursor(s);
        let mut px = [0u32; 24 * 24];
        for (y, l) in art.iter().enumerate() { for (x, b) in l.bytes().enumerate() { px[y * 24 + x] = match b { b'X' => 0xFF101216, b'.' => 0xFFFFFFFF, _ => 0 } } }
        self.host_cursor = self.vb.as_ref().is_some_and(|v| v.set_cursor(&px, 24, 24, (hot.0 as u32, hot.1 as u32)));
    }

    pub fn launch(&mut self, app: AppId, arg: &str) {
        let (w, h) = match app { AppId::Calculator => (330, 480), AppId::Browser => (1000, 660), AppId::Mines => (420, 500), AppId::Snake => (500, 560), AppId::Settings => (780, 560), AppId::Tasks => (640, 520), AppId::Terminal => (760, 460), AppId::Paint => (900, 600), _ => (820, 540) };
        let (w, h) = (w.min(self.w - 40), h.min(self.h - BAR - 40));
        let off = (self.next as i32 * 28) % 140;
        let r = rect(((self.w - w) / 2 - 50 + off).lim(0, self.w - w), ((self.h - BAR - h) / 2 - 40 + off).lim(0, (self.h - BAR - 14 - h).max(0)), w, h);
        let before = mem::live();
        let inner = apps::create(app, arg);
        let mem = mem::live() as i64 - before as i64;
        let title = inner.title();
        self.wins.push(Win { id: self.next, app, inner, r, back: r, min: false, max: false, mem, ticks: 0, cpu: 0, title });
        self.next += 1;
        self.fly = Fly::None;
        self.all();
    }
    fn focus(&mut self, id: u32) {
        if let Some(i) = self.wins.iter().position(|w| w.id == id) {
            let mut w = self.wins.remove(i);
            w.min = false;
            self.wins.push(w);
            self.all();
        }
    }
    fn close(&mut self, id: u32) {
        let Some(i) = self.wins.iter().position(|w| w.id == id) else { return };
        if self.wins[i].run(|a, _| a.close()) { self.wins.remove(i); } else { self.focus(id) }
        self.all();
    }
    fn toggle_max(&mut self, id: u32) { let work = self.work(); if let Some(w) = self.win(id) { if w.max { w.r = w.back } else { w.back = w.r; w.r = work } w.max = !w.max } self.all() }
    fn snap_to(&mut self, id: u32, r: Rect) { let work = self.work(); if let Some(w) = self.win(id) { if !w.max && w.r.w != work.w / 2 { w.back = w.r } w.r = r; w.max = r == work } self.all() }

    // ---- input ----
    pub fn raw(&mut self, r: Raw) {
        self.lock_at = arch::ms();
        match r {
            Raw::Key(k) => self.key(k),
            Raw::AltUp => if let Some(i) = self.tab.take() { let l: Vec<u32> = self.wins.iter().rev().map(|w| w.id).collect(); if let Some(id) = l.get(i) { self.focus(*id) } self.all() },
            Raw::Mouse { dx, dy, wheel, buttons } => {
                self.host_pointer();
                if self.abs.0 < 0 { let a = |v: i32| if v.abs() > 6 { v * 2 } else { v }; self.point((self.mx + a(dx)).lim(0, self.w - 1), (self.my + a(dy)).lim(0, self.h - 1)) }
                let old = core::mem::replace(&mut self.btn, buttons);
                for b in 0..2 {
                    if buttons & !old & 1 << b != 0 { self.down(b) }
                    if old & !buttons & 1 << b != 0 && b == 0 { self.up() }
                }
                if wheel != 0 { self.wheel(wheel) }
            }
        }
    }
    fn host_pointer(&mut self) {
        let Some(p) = self.vb.as_ref().and_then(|v| v.pointer()) else { self.abs = (-1, -1); return };
        if p == self.abs || p == (0, 0) { return }
        self.abs = p;
        self.point((p.0 * self.w / 65536).lim(0, self.w - 1), (p.1 * self.h / 65536).lim(0, self.h - 1));
    }
    fn point(&mut self, x: i32, y: i32) {
        if (x, y) == (self.mx, self.my) { return }
        (self.mx, self.my) = (x, y);
        self.lock_at = arch::ms();
        let mut shape = 0;
        match self.drag {
            Drag::Move(id, ox, oy) => {
                let (work, sw) = (self.work(), self.w);
                self.hurt_win(id);
                if let Some(w) = self.win(id) {
                    if w.max || w.r.w == sw / 2 && w.back.w != w.r.w { w.max = false; w.r = rect(x - w.back.w / 2, y - 16, w.back.w, w.back.h); let g = (x - w.r.x, y - w.r.y); self.drag = Drag::Move(id, g.0, g.1); self.all() }
                    else { w.r.x = x - ox; w.r.y = (y - oy).max(0); self.hurt_win(id) }
                }
                let s = if y < 6 { Some(work) } else if x < 6 { Some(rect(0, 0, work.w / 2, work.h)) } else if x > sw - 7 { Some(rect(work.w / 2, 0, work.w / 2, work.h)) } else { None };
                if s != self.snap { self.snap = s; self.all() }
            }
            Drag::Size(id, e, r, ox, oy) => {
                shape = 2;
                self.hurt_win(id);
                if let Some(w) = self.win(id) {
                    if e & 1 != 0 { w.r.w = (r.w + x - ox).max(280) }
                    if e & 2 != 0 { w.r.h = (r.h + y - oy).max(200) }
                    if e & 4 != 0 { w.r.w = (r.w - x + ox).max(280); w.r.x = r.x + r.w - w.r.w }
                    w.max = false;
                }
                self.hurt_win(id);
            }
            Drag::Client(id) => { if let Some(w) = self.win(id) { w.run(|a, c| a.event(Ev::Move(x - c.x, y - c.y, true), c.w, c.h)) } self.hurt_win(id) }
            Drag::Icon(..) => {}
            Drag::None => {
                if self.locked { return }
                let over = self.over_ui(x, y);
                if self.fly != Fly::None || self.menu.is_some() || y > self.h - BAR - 14 || self.my > self.h - BAR - 14 { let (w, h) = (self.w, self.h); self.hurt(rect(0, h - BAR - 14, w, BAR + 14)); if self.fly != Fly::None { let r = self.fly_rect().pad(30); self.hurt(r) } if let Some(m) = &self.menu { let r = m.r.pad(20); self.hurt(r) } }
                if !over { if let Some(i) = self.wins.iter().rposition(|w| !w.min && w.r.pad(4).has(x, y)) {
                    let w = &mut self.wins[i];
                    let (id, c) = (w.id, w.client());
                    if self.edge(i, x, y) != 0 { shape = 2 }
                    else if c.has(x, y) { if self.wins[i].inner.texty(x - c.x, y - c.y) { shape = 1 } self.wins[i].run(|a, c| a.event(Ev::Move(x - c.x, y - c.y, false), c.w, c.h)) }
                    self.hurt_win(id);
                } }
            }
        }
        self.set_cursor(shape);
    }
    fn edge(&self, i: usize, x: i32, y: i32) -> u8 {
        let w = &self.wins[i];
        if w.max { return 0 }
        let r = w.r;
        (x >= r.x + r.w - 5) as u8 | ((y >= r.y + r.h - 5) as u8) << 1 | ((x < r.x + 4) as u8) << 2
    }
    fn over_ui(&self, x: i32, y: i32) -> bool { self.hits.0.iter().any(|h| h.0.has(x, y)) || self.menu.as_ref().is_some_and(|m| m.r.has(x, y)) }
    fn wheel(&mut self, d: i32) {
        let (x, y) = (self.mx, self.my);
        if self.locked || self.over_ui(x, y) { return }
        if let Some(i) = self.wins.iter().rposition(|w| !w.min && w.r.has(x, y)) { let id = self.wins[i].id; self.wins[i].run(|a, c| a.event(Ev::Wheel(d), c.w, c.h)); self.hurt_win(id) }
    }
    fn up(&mut self) {
        let (x, y) = (self.mx, self.my);
        match core::mem::replace(&mut self.drag, Drag::None) {
            Drag::Move(id, ..) => if let Some(r) = self.snap.take() { self.snap_to(id, r) },
            Drag::Client(id) => { if let Some(w) = self.win(id) { w.run(|a, c| a.event(Ev::Up(x - c.x, y - c.y), c.w, c.h)) } self.hurt_win(id) }
            _ => {}
        }
    }
    fn down(&mut self, b: u8) {
        let (x, y) = (self.mx, self.my);
        if self.locked { self.locked = false; self.all(); return }
        let now = arch::ms();
        let n = if now < self.clicks.0 + 400 && (x - self.clicks.1).abs() < 5 && (y - self.clicks.2).abs() < 5 { self.clicks.3 + 1 } else { 1 };
        self.clicks = (now, x, y, n);
        if let Some((p, t)) = self.rename.take() { self.finish_rename(p, t) }
        if let Some(m) = self.menu.take() {
            self.all();
            if m.r.has(x, y) { let i = ((y - m.r.y - 6) / 32) as usize; if let Some((_, a)) = m.items.get(i) { self.pick_menu(m.owner, *a, &m.path) } return }
        }
        if let Some(h) = self.hits.at(x, y) { self.act(h, b); return }
        if self.fly != Fly::None { self.fly = Fly::None; self.all() }
        if let Some(i) = self.wins.iter().rposition(|w| !w.min && w.r.pad(if w.max { 0 } else { 4 }).has(x, y)) {
            let id = self.wins[i].id;
            let e = self.edge(i, x, y);
            if i + 1 != self.wins.len() { self.focus(id) }
            let w = self.wins.last_mut().unwrap();
            let r = w.r;
            if y < r.y + TITLE && y > r.y + 3 && x > r.x + r.w - 132 && x < r.x + r.w - 3 {
                if b == 0 { match (r.x + r.w - 1 - x) / 44 { 0 => self.close(id), 1 => self.toggle_max(id), _ => { w.min = true; self.all() } } }
            } else if e != 0 && b == 0 { w.back = r; self.drag = Drag::Size(id, e, r, x, y) }
            else if y < r.y + TITLE { if b == 0 { if n == 2 { self.toggle_max(id) } else { self.drag = Drag::Move(id, x - r.x, y - r.y) } } }
            else { w.run(|a, c| a.event(Ev::Down(x - c.x, y - c.y, b, n), c.w, c.h)); if b == 0 { self.drag = Drag::Client(id) } self.hurt_win(id) }
            return;
        }
        // The desktop itself.
        self.sel = (0..self.icons.len()).find(|&i| self.icon_rect(i).has(x, y));
        self.all();
        match (self.sel, b) {
            (Some(i), 0) if n == 2 => { let p = self.icons[i].0.clone(); os().open_path(&p) }
            (Some(i), 1) => { let p = self.icons[i].0.clone(); let it = if p == TRASH { &[("Open", 1), ("Empty Recycle Bin", 9)][..] } else if fs::parent(&p) != "/Desktop" { &[("Open", 1)][..] } else { &[("Open", 1), ("Rename", 2), ("Copy", 3), ("Cut", 4), ("Delete", 5)][..] }; self.show_menu(x, y, it, None, p) }
            (None, 1) => self.show_menu(x, y, &[("New folder", 10), ("New text file", 11), ("Paste", 12), ("Open Terminal", 13), ("Personalize", 14), ("Task Manager", 15)], None, String::new()),
            _ => {}
        }
    }
    fn show_menu(&mut self, x: i32, y: i32, items: &[(&str, u32)], owner: Option<u32>, path: String) { self.menu_at(x, y, items.iter().map(|(a, b)| (a.to_string(), *b)).collect(), owner, path) }
    fn menu_at(&mut self, x: i32, y: i32, items: Vec<(String, u32)>, owner: Option<u32>, path: String) {
        let w = items.iter().map(|i| width(&i.0, 14, false)).max().unwrap_or(0) + 48;
        let h = items.len() as i32 * 32 + 12;
        self.menu = Some(Menu { r: rect(x.min(self.w - w - 4), y.min(self.h - h - 4), w.max(170), h), items, owner, path });
        self.all();
    }
    fn pick_menu(&mut self, owner: Option<u32>, a: u32, path: &str) {
        if let Some(id) = owner { if let Some(w) = self.win(id) { w.run(|p, c| p.event(Ev::Menu(a), c.w, c.h)) } return }
        let o = os();
        match a {
            1 => o.open_path(path),
            2 => { let mut t = TextBox::new(fs::name(path), false, 13); t.select_all(); self.rename = Some((path.into(), t)) }
            3 | 4 => o.files = Some((alloc::vec![path.into()], a == 4)),
            5 => o.trash(path),
            9 => { for (n, _, _) in o.fs.list(TRASH) { let r = o.fs.remove(&fs::join(TRASH, &n)); o.report(r); } }
            10 => { let p = o.free_name("/Desktop", "New folder"); let r = o.fs.mkdir(&p); o.report(r); }
            11 => { let p = o.free_name("/Desktop", "New text file.txt"); let r = o.fs.write(&p, b""); o.report(r); }
            12 => o.paste_files("/Desktop"),
            13 => o.open(AppId::Terminal, "/Desktop"),
            14 => o.open(AppId::Settings, ""),
            15 => o.open(AppId::Tasks, ""),
            20 => self.power(2), 21 => self.power(0), 22 => self.lock(),
            _ => {}
        }
    }
    fn finish_rename(&mut self, p: String, t: TextBox) { let n = t.get(); let n = n.trim(); if !n.is_empty() && !n.contains('/') { let r = os().fs.rename(&p, &fs::join(fs::parent(&p), n)); os().report(r); } self.all() }
    fn lock(&mut self) { self.locked = true; self.fly = Fly::None; self.menu = None; self.all() }
    fn power(&mut self, kind: u32) {
        for id in self.wins.iter().map(|w| w.id).collect::<Vec<_>>() { if !self.win(id).unwrap().run(|a, _| a.close()) { self.focus(id); self.fly = Fly::None; os().toast("Not turned off yet", "Save your work or close this window again to discard it."); return } }
        if !os().fs.sync() { os().toast("Saving failed", "Your files could not be written to the disk. Nothing was turned off."); return }
        self.back.fill(0x101216);
        let (w, h) = (self.w, self.h);
        let mut c = Canvas { px: &mut self.back, stride: w, clip: rect(0, 0, w, h), ox: 0, oy: 0, mouse: (-1, -1) };
        c.center(if kind == 0 { "Restarting…" } else { "Shutting down…" }, rect(0, 0, w, h), 20, false, 0xECEDEF);
        self.present(rect(0, 0, w, h));
        crate::uefi::reset(kind)
    }
    fn open_fly(&mut self, f: Fly) {
        self.fly = if self.fly == f { Fly::None } else { f };
        self.fly_at = arch::ms();
        self.search.set("");
        self.pick = 0;
        self.menu = None;
        let c = arch::clock();
        self.month = (c.0, c.1);
        self.all();
    }
    fn act(&mut self, h: Hit, b: u8) {
        match h {
            Hit::Start => if b == 0 { self.open_fly(Fly::Start) } else { let (x, y) = (self.mx, self.h - BAR - 14); self.show_menu(x, y - 220, &[("Task Manager", 15), ("Settings", 14), ("Terminal", 13), ("Lock", 22), ("Restart", 21), ("Shut down", 20)], None, "/".into()) },
            Hit::Clock => self.open_fly(Fly::Calendar),
            Hit::Tray => self.open_fly(Fly::Net),
            Hit::Pin(a) => {
                let l: Vec<(u32, bool)> = self.wins.iter().filter(|w| w.app == a).map(|w| (w.id, w.min)).collect();
                if b == 1 || l.is_empty() { self.launch(a, "") }
                else if l.len() == 1 && Some(l[0].0) == self.top() { self.win(l[0].0).unwrap().min = true; self.all() }
                else { let id = l[0].0; self.focus(id) }
                if self.fly != Fly::None { self.fly = Fly::None; self.all() }
            }
            Hit::Launch(a) => self.launch(a, ""),
            Hit::File(p) => { self.fly = Fly::None; self.all(); os().open_path(&p) }
            Hit::Web(q) => { self.fly = Fly::None; self.all(); os().open(AppId::Browser, &q) }
            Hit::Power(k) => self.power(k),
            Hit::Lock => self.lock(),
            Hit::MonthBack => { self.month = if self.month.1 == 1 { (self.month.0 - 1, 12) } else { (self.month.0, self.month.1 - 1) }; self.all() }
            Hit::MonthNext => { self.month = if self.month.1 == 12 { (self.month.0 + 1, 1) } else { (self.month.0, self.month.1 + 1) }; self.all() }
            Hit::Toast(i) => { if i < self.toasts.len() { self.toasts.remove(i); } self.all() }
            Hit::Nothing => {}
        }
    }
    fn key(&mut self, k: KeyEvent) {
        if self.locked { self.locked = false; self.all(); return }
        if let Some((p, mut t)) = self.rename.take() {
            match k.key { Key::Enter => self.finish_rename(p, t), Key::Esc => {} _ => { t.key(k); self.rename = Some((p, t)) } }
            self.all();
            return;
        }
        if self.menu.is_some() && k.key == Key::Esc { self.menu = None; self.all(); return }
        let top = self.top();
        if k.sup {
            let work = self.work();
            match (k.key, top) {
                (Key::Left, Some(t)) => self.snap_to(t, rect(0, 0, work.w / 2, work.h)),
                (Key::Right, Some(t)) => self.snap_to(t, rect(work.w / 2, 0, work.w / 2, work.h)),
                (Key::Up, Some(t)) => self.snap_to(t, work),
                (Key::Down, Some(t)) => { let w = self.win(t).unwrap(); if w.max { w.max = false; w.r = w.back } else { w.min = true } self.all() }
                (Key::Char('e'), _) => self.launch(AppId::Files, ""),
                (Key::Char('i'), _) => self.launch(AppId::Settings, ""),
                (Key::Char('r'), _) => self.launch(AppId::Terminal, ""),
                (Key::Char('l'), _) => self.lock(),
                (Key::Char('d'), _) => { let any = self.wins.iter().any(|w| !w.min); for w in &mut self.wins { w.min = any } self.all() }
                _ => {}
            }
            return;
        }
        match k.key {
            Key::Super => return self.open_fly(Fly::Start),
            Key::Tab if k.alt => { let n = self.wins.len(); if n > 0 { self.tab = Some(self.tab.map_or(1 % n, |i| (i + if k.shift { n - 1 } else { 1 }) % n)); self.all() } return }
            Key::F(4) if k.alt => { if let Some(t) = top { self.close(t) } return }
            Key::Esc if k.ctrl => return if k.shift { self.launch(AppId::Tasks, "") } else { self.open_fly(Fly::Start) },
            Key::Delete if k.ctrl && k.alt => return self.launch(AppId::Tasks, ""),
            _ => {}
        }
        if self.fly == Fly::Start {
            let r = self.results();
            match k.key {
                Key::Esc => self.fly = Fly::None,
                Key::Enter => if let Some(h) = r.get(self.pick) { let h = h.1.clone(); self.act(h, 0) },
                Key::Down => self.pick = (self.pick + 1).min(r.len().saturating_sub(1)),
                Key::Up => self.pick = self.pick.saturating_sub(1),
                _ => { self.search.key(k); self.pick = 0 }
            }
            self.all();
            return;
        }
        if self.fly != Fly::None { self.fly = Fly::None; self.all(); if k.key == Key::Esc { return } }
        if let Some(id) = top { self.win(id).unwrap().run(|a, c| a.event(Ev::Key(k), c.w, c.h)); self.hurt_win(id) }
        else if let Some(p) = self.sel.and_then(|i| self.icons.get(i)).map(|i| i.0.clone()) { match k.key { Key::Enter => os().open_path(&p), Key::Delete if fs::parent(&p) == "/Desktop" => os().trash(&p), Key::F(2) if fs::parent(&p) == "/Desktop" => self.pick_menu(None, 2, &p), _ => {} } self.all() }
    }
    /// Search results for the Start menu: (label, action).
    fn results(&self) -> Vec<(String, Hit)> {
        let q = self.search.get().trim().to_lowercase();
        if q.is_empty() { return Vec::new() }
        let mut v: Vec<(String, Hit)> = APPS.iter().filter(|a| a.name().to_lowercase().contains(&q)).map(|a| (a.name().to_string(), Hit::Launch(*a))).collect();
        v.sort_by_key(|r| !r.0.to_lowercase().starts_with(&q));
        fn walk(d: &str, q: &str, v: &mut Vec<(String, Hit)>) {
            for (n, dir, _) in os().fs.list(d) { let p = fs::join(d, &n); if v.len() < 8 && n.to_lowercase().contains(q) { v.push((n, Hit::File(p.clone()))) } if dir && p != "/System" { walk(&p, q, v) } }
        }
        walk("/", &q, &mut v);
        v.push((format!("Search the web for \"{}\"", self.search.get().trim()), Hit::Web(self.search.get().trim().into())));
        v
    }

    // ---- per-frame work ----
    /// Returns true if something still needs attention right away.
    pub fn tick(&mut self) {
        let now = arch::ms();
        if now < self.last_tick + 16 { return }
        self.last_tick = now;
        self.host_pointer();
        for i in 0..self.wins.len() { if self.wins[i].run(|a, _| a.tick()) { let id = self.wins[i].id; self.hurt_win(id) } }
        for i in 0..self.wins.len() { let t = self.wins[i].inner.title(); if t != self.wins[i].title { self.wins[i].title = t; let id = self.wins[i].id; self.hurt_win(id) } }
        if self.fly != Fly::None && now < self.fly_at + 180 { self.all() }
        let n = self.toasts.len();
        self.toasts.retain(|t| now < t.2);
        if n != self.toasts.len() { self.all() }
        if os().changed != self.seen {
            self.seen = os().changed;
            self.icons = alloc::vec![("/".into(), true), (TRASH.into(), true)];
            for (n, d, _) in os().fs.list("/Desktop") { self.icons.push((fs::join("/Desktop", &n), d)) }
            self.sel = None;
            self.all();
        }
        if now / 1000 != self.last_sec {
            let span = (now / 1000 - self.last_sec).max(1);
            self.last_sec = now / 1000;
            let s = &mut os().stats;
            let total = (s.mhz * 1_000_000 * span).max(1);
            s.cpu.push(100 - (self.idle * 100 / total).min(100) as u8);
            s.mem.push((mem::usage().0 / 1024) as u32);
            if s.cpu.len() > 120 { s.cpu.remove(0); s.mem.remove(0); }
            self.idle = 0;
            for w in &mut self.wins { w.cpu = (w.ticks * 1000 / total) as u32; w.ticks = 0 }
            os().tasks = self.wins.iter().map(|w| Task { id: w.id, app: w.app, title: w.title.clone(), mem: w.mem.max(0), cpu: w.cpu }).collect();
            let c = arch::clock();
            if c.4 != self.last_min || os().set.seconds || self.locked { self.last_min = c.4; if self.locked { self.all() } else { let r = rect(self.w - 220, self.h - BAR - 10, 220, BAR + 10); self.hurt(r) } }
            let on = net::net().is_some_and(|n| n.ip != [0; 4]);
            if on != self.online { self.online = on; self.all() }
            if os().fs.error { os().fs.error = false; os().toast("Saving failed", "Your files could not be written to the disk.") }
            // Follow the VirtualBox window size, once it has settled.
            if os().modes { let h = self.vb.as_ref().and_then(|v| v.size_hint()); if h != self.hint { self.hint = h; self.hint_at = now } else if let Some((w, h)) = h { if self.hint_at != 0 { self.hint_at = 0; self.mode(w, h) } } }
        }
        os().fs.tick();
        for a in core::mem::take(&mut os().asks) {
            match a {
                Ask::Open(a, s) => self.launch(a, &s),
                Ask::Toast(a, b) => { self.toasts.push((a, b, now + 6000)); if self.toasts.len() > 3 { self.toasts.remove(0); } self.all() }
                Ask::Close(id) => { self.wins.retain(|w| w.id != id); self.all() }
                Ask::Focus(id) => self.focus(id),
                Ask::Wallpaper => { wallpaper(&mut self.wall, self.w, self.h, os().set.wall); self.all() }
                Ask::Mode(w, h) => self.mode(w, h),
                Ask::Power(k) => self.power(k),
                Ask::Menu(x, y, v) => if let Some(w) = self.wins.last() { let (c, id) = (w.client(), w.id); self.menu_at(c.x + x, c.y + y, v, Some(id), String::new()) },
            }
        }
    }
    pub fn slept(&mut self, t: u64) { self.idle += t }
    pub fn pending(&self) -> bool { !self.dmg.empty() || !os().asks.is_empty() }

    fn fly_rect(&self) -> Rect {
        let k = (180 - (arch::ms() - self.fly_at).min(180) as i32) * 24 / 180;
        let y = self.h - BAR - 16;
        match self.fly { Fly::Start => { let h = 540.min(self.h - BAR - 40); rect((self.w - 620) / 2, y - h + k, 620, h) } Fly::Calendar => rect(self.w - 330, y - 370 + k, 320, 370), Fly::Net => rect(self.w - 330, y - 170 + k, 320, 170), Fly::None => rect(0, 0, 0, 0) }
    }
    fn icon_rect(&self, i: usize) -> Rect { let rows = ((self.h - BAR - 30) / 100).max(1); rect(12 + i as i32 / rows * 100, 14 + i as i32 % rows * 100, 92, 94) }

    pub fn render(&mut self) {
        let (cx, cy) = (self.mx, self.my);
        let dmg = core::mem::take(&mut self.dmg);
        if !dmg.empty() {
            let t0 = arch::tsc();
            let mut back = core::mem::take(&mut self.back);
            let mut c = Canvas { px: &mut back, stride: self.w, clip: dmg, ox: 0, oy: 0, mouse: (self.mx, self.my) };
            self.compose(&mut c);
            self.back = back;
            self.present(dmg);
            let s = &mut os().stats;
            s.frame_us = (arch::tsc() - t0) / s.mhz.max(1);
        }
        if self.host_cursor && self.abs.0 >= 0 { if !self.cur_at.empty() { let r = core::mem::take(&mut self.cur_at); self.present(r) } return }
        let (art, hot) = cursor(self.shape);
        let r = rect(cx - hot.0, cy - hot.1, 13, 20);
        if r != self.cur_at || !dmg.cut(&r).empty() {
            let old = core::mem::replace(&mut self.cur_at, r);
            self.present(old);
            for (y, l) in art.iter().enumerate() { for (x, b) in l.bytes().enumerate() {
                let (px, py) = (r.x + x as i32, r.y + y as i32);
                if b != b' ' && px >= 0 && py >= 0 && px < self.w && py < self.h { unsafe { *self.fb.add(py as usize * self.stride + px as usize) = if b == b'X' { 0x101216 } else { 0xFFFFFF } } }
            } }
        }
    }
    fn present(&self, r: Rect) {
        let r = r.cut(&rect(0, 0, self.w, self.h));
        if r.empty() { return }
        for y in r.y..r.y + r.h {
            let s = &self.back[(y * self.w + r.x) as usize..][..r.w as usize];
            unsafe {
                let d = self.fb.add(y as usize * self.stride + r.x as usize);
                if self.swap { for (i, p) in s.iter().enumerate() { *d.add(i) = p.swap_bytes() >> 8 } } else { mem::copy(d as *mut u8, s.as_ptr() as *const u8, s.len() * 4) }
            }
        }
    }

    fn compose(&mut self, c: &mut Canvas) {
        let t = theme();
        let (w, h) = (self.w, self.h);
        self.hits.0.clear();
        let work = self.work();
        if !self.wins.iter().any(|v| v.max && !v.min) || c.clip.y + c.clip.h > work.h { c.image(&self.wall, w, h, 0, 0) }
        if self.locked { return self.draw_lock(c) }
        for i in 0..self.icons.len() { let r = self.icon_rect(i); if c.visible(r) { self.draw_icon(c, i, r) } }
        let top = self.top();
        // Skip windows hidden behind a maximized one.
        let first = self.wins.iter().rposition(|v| v.max && !v.min).unwrap_or(0);
        for i in first..self.wins.len() {
            let v = &mut self.wins[i];
            if v.min || !c.visible(v.zone()) { continue }
            let (r, active, rad) = (v.r, Some(v.id) == top, if v.max { 0 } else { 10 });
            if !v.max { c.shadow(r, 10, if active { 24 } else { 14 }, if active { 110 } else { 70 }) }
            let covered = self.menu.is_some() || self.fly != Fly::None;
            let cl = v.client();
            c.round(r, rad, t.panel);
            v.app.icon(c, r.x + 12, r.y + 10, 18);
            let title = v.title.clone();
            c.label(&title, r.x + 38, r.y + 9, r.w - 180, 13, false, if active { t.text } else { t.dim });
            for (k, p) in [ic::CLOSE, if v.max { ic::REST } else { ic::MAX }, ic::MIN].into_iter().enumerate() {
                let b = rect(r.x + r.w - 44 * (k as i32 + 1) - 1, r.y + 1, 44, TITLE - 6);
                let hot = c.hot(b) && active && !covered;
                if hot { c.shape(rect(b.x + 4, b.y + 4, 36, 26), 7, if k == 0 { 0xD83B3B } else { t.hover }, if k == 0 { 0xD83B3B } else { t.hover }, 255) }
                c.glyph(p, b.x + 17, b.y + 12, 10, 5, if hot && k == 0 { 0xFFFFFF } else if active { t.text } else { t.dim });
            }
            let hide = covered || !active;
            c.within(cl, |c| { if hide { c.mouse = (-999, -999) } let bg = rect(0, 0, cl.w, cl.h); c.fill(bg, t.bg); v.run(|a, r| a.draw(c, r.w, r.h)) });
            if rad > 0 {
                // Re-round the bottom corners over the square client area.
                for (sx, x0) in [(1, r.x), (-1, r.x + r.w - 1)] { for j in 0..8 { for k in 0..8 {
                    let (ex, ey) = ((8 - k) * 64 - 32, (8 - j) * 64 - 32);
                    let d = isqrt32(ex * ex + ey * ey);
                    let out = ((d - 8 * 64 + 32) * 4).lim(0, 255) as u32;
                    if out > 0 { let (px, py) = (x0 + sx * k, r.y + r.h - 1 - j); if px >= 0 && py >= 0 && px < w && py < h { let under = self.wall[(py * w + px) as usize]; c.dot(px, py, mix(under, 0, 60), out) } }
                } } }
                c.outline(r, 10, if active { mix(t.line, t.accent, 120) } else { t.line }, 255);
            }
        }
        if let Some(s) = self.snap { let s = s.pad(-8); c.shape(s, 12, t.accent, t.accent, 70); c.outline(s, 12, t.accent, 255) }
        self.draw_bar(c);
        match self.fly { Fly::Start => self.draw_start(c), Fly::Calendar => self.draw_calendar(c), Fly::Net => self.draw_net(c), Fly::None => {} }
        for i in 0..self.toasts.len() {
            let r = rect(w - 350, h - BAR - 24 - 84 * (self.toasts.len() - i) as i32, 338, 76);
            self.panel(c, r);
            self.hits.add(r, Hit::Toast(i));
            c.label(&self.toasts[i].0, r.x + 16, r.y + 10, r.w - 32, 14, true, t.text);
            c.label(&self.toasts[i].1, r.x + 16, r.y + 36, r.w - 32, 13, false, t.dim);
        }
        if let Some(m) = &self.menu {
            let r = m.r;
            c.shadow(r, 10, 18, 110);
            c.round(r, 10, t.raised);
            c.outline(r, 10, t.line, 255);
            for (i, (l, _)) in m.items.iter().enumerate() { let b = rect(r.x + 6, r.y + 6 + i as i32 * 32, r.w - 12, 32); if c.hot(b) { c.round(b, 6, t.hover) } c.text(l, b.x + 12, b.y + 6, 14, false, t.text); }
        }
        if let Some(sel) = self.tab {
            let n = self.wins.len() as i32;
            let r = rect((w - n * 92 - 24) / 2, h / 2 - 80, n * 92 + 24, 132);
            self.panel(c, r);
            for (i, v) in self.wins.iter().rev().enumerate() { let b = rect(r.x + 12 + i as i32 * 92, r.y + 12, 92, 80); if i == sel { c.round(b, 10, t.hover); c.outline(b, 10, t.accent, 255) } v.app.icon(c, b.x + 22, b.y + 16, 48) }
            if let Some(v) = self.wins.iter().rev().nth(sel) { c.center(&v.title, rect(r.x + 10, r.y + 98, r.w - 20, 26), 13, false, t.text) }
        }
    }
    fn panel(&self, c: &mut Canvas, r: Rect) { let t = theme(); c.shadow(r, 14, 26, 120); c.shape(r, 14, t.panel, t.panel, 246); c.outline(r, 14, t.line, 255) }
    fn draw_icon(&mut self, c: &mut Canvas, i: usize, r: Rect) {
        let (p, dir) = self.icons[i].clone();
        if self.sel == Some(i) { c.shape(r, 8, 0xFFFFFF, 0xFFFFFF, 50) } else if c.hot(r) { c.shape(r, 8, 0xFFFFFF, 0xFFFFFF, 26) }
        let x = r.x + (r.w - 46) / 2;
        let name = if p == "/" { AppId::Files.icon(c, x, r.y + 8, 46); "This PC" } else if p == TRASH { c.shape(rect(x, r.y + 8, 46, 46), 12, 0xE9ECF1, 0xB7BECA, 255); c.glyph(ic::TRASH, x + 9, r.y + 17, 28, 9, 0x4A5261); "Recycle Bin" } else { file_icon(c, &p, dir, x, r.y + 8, 46); fs::name(&p) };
        if let Some((q, tb)) = &mut self.rename { if *q == p { tb.field(c, rect(r.x, r.y + 60, r.w, 28), true, ""); return } }
        let s = fit(name, r.w - 6, 13, false);
        let tx = r.x + (r.w - width(&s, 13, false)) / 2;
        c.text(&s, tx + 1, r.y + 61, 13, false, 0x101216);
        c.text(&s, tx, r.y + 60, 13, false, 0xFFFFFF);
    }
    fn draw_bar(&mut self, c: &mut Canvas) {
        let t = theme();
        let r = rect(8, self.h - BAR - 8, self.w - 16, BAR);
        if !c.visible(r.pad(20)) { let z = Hit::Nothing; self.hits.add(r, z); }
        c.shadow(r, 14, 14, 80);
        c.shape(r, 14, t.panel, t.panel, 232);
        c.outline(r, 14, t.line, 200);
        self.hits.add(r, Hit::Nothing);
        let pins = [AppId::Files, AppId::Browser, AppId::Notepad, AppId::Terminal, AppId::Settings];
        let mut l: Vec<AppId> = pins.to_vec();
        for w in &self.wins { if !l.contains(&w.app) { l.push(w.app) } }
        let mut x = (self.w - (l.len() as i32 + 1) * 48) / 2;
        let y = r.y + 3;
        let b = rect(x, y, 44, 44);
        if c.hot(b) || self.fly == Fly::Start { c.round(b, 9, t.hover) }
        c.shape(rect(x + 8, y + 8, 28, 28), 8, mix(t.accent, 0xFFFFFF, 50), t.accent, 255);
        c.glyph(ic::LOGO, x + 13, y + 13, 18, 9, 0xFFFFFF);
        self.hits.add(b, Hit::Start);
        let top = self.top();
        for a in l {
            x += 48;
            let b = rect(x, y, 44, 44);
            let n = self.wins.iter().filter(|w| w.app == a).count();
            let act = self.wins.iter().any(|w| w.app == a && Some(w.id) == top);
            if act || c.hot(b) { c.round(b, 9, if act { t.raised } else { t.hover }) }
            a.icon(c, x + 8, y + 7, 28);
            if n > 0 { let w = if act { 18 } else { 6 }; c.round(rect(x + 22 - w / 2, y + 39, w, 3), 1, if act { t.accent } else { t.dim }) }
            self.hits.add(b, Hit::Pin(a));
        }
        let k = arch::clock();
        let time = if os().set.seconds { format!("{:02}:{:02}:{:02}", k.3, k.4, k.5) } else { format!("{:02}:{:02}", k.3, k.4) };
        let date = format!("{:02}.{:02}.{}", k.2, k.1, k.0);
        let b = rect(r.x + r.w - 98, y, 92, 44);
        if c.hot(b) { c.round(b, 9, t.hover) }
        c.center(&time, rect(b.x, b.y + 2, b.w, 22), 13, true, t.text);
        c.center(&date, rect(b.x, b.y + 21, b.w, 20), 12, false, t.dim);
        self.hits.add(b, Hit::Clock);
        let b = rect(b.x - 46, y, 44, 44);
        if c.hot(b) { c.round(b, 9, t.hover) }
        c.glyph(if self.online { ic::NET } else { ic::NONET }, b.x + 13, b.y + 13, 18, 7, if self.online { t.text } else { t.dim });
        self.hits.add(b, Hit::Tray);
    }
    fn draw_start(&mut self, c: &mut Canvas) {
        let t = theme();
        let r = self.fly_rect();
        self.panel(c, r);
        self.hits.add(r, Hit::Nothing);
        self.search.field(c, rect(r.x + 24, r.y + 22, r.w - 48, 40), true, "Search apps, files and the web");
        let res = self.results();
        if !res.is_empty() {
            for (i, (l, h)) in res.into_iter().enumerate() {
                let b = rect(r.x + 24, r.y + 76 + i as i32 * 44, r.w - 48, 42);
                if b.y + 42 > r.y + r.h - 64 { break }
                if i == self.pick || c.hot(b) { c.round(b, 8, t.hover) }
                match &h { Hit::Launch(a) => a.icon(c, b.x + 10, b.y + 7, 28), Hit::File(p) => file_icon(c, p, os().fs.is_dir(p), b.x + 10, b.y + 7, 28), _ => c.glyph(ic::SEARCH, b.x + 14, b.y + 11, 20, 8, t.accent) }
                c.label(&l, b.x + 52, b.y + 10, b.w - 70, 14, i == self.pick, t.text);
                self.hits.add(b, h);
            }
        } else {
            c.text("Apps", r.x + 28, r.y + 78, 14, true, t.text);
            for (i, a) in APPS.iter().enumerate() {
                let b = rect(r.x + 24 + i as i32 % 6 * 95, r.y + 106 + i as i32 / 6 * 98, 95, 94);
                if c.hot(b) { c.round(b, 10, t.hover) }
                a.icon(c, b.x + 25, b.y + 12, 45);
                c.center(a.name(), rect(b.x + 2, b.y + 64, 91, 22), 12, false, t.text);
                self.hits.add(b, Hit::Launch(*a));
            }
            c.text("Documents", r.x + 28, r.y + 314, 14, true, t.text);
            let docs: Vec<_> = os().fs.list("/Documents").into_iter().filter(|e| !e.1).take(6).collect();
            if docs.is_empty() { c.text("Files you save in Documents show up here.", r.x + 28, r.y + 342, 13, false, t.dim); }
            for (i, (n, _, s)) in docs.into_iter().enumerate() {
                let b = rect(r.x + 24 + i as i32 % 2 * 286, r.y + 340 + i as i32 / 2 * 44, 282, 42);
                if b.y + 42 > r.y + r.h - 58 { break }
                let p = fs::join("/Documents", &n);
                if c.hot(b) { c.round(b, 8, t.hover) }
                file_icon(c, &p, false, b.x + 8, b.y + 7, 28);
                c.label(&n, b.x + 46, b.y + 3, 226, 13, false, t.text);
                c.text(&size_text(s), b.x + 46, b.y + 21, 12, false, t.dim);
                self.hits.add(b, Hit::File(p));
            }
        }
        let y = r.y + r.h - 54;
        c.fill(rect(r.x + 1, y - 2, r.w - 2, 1), t.line);
        c.text("Ferrite OS", r.x + 28, y + 14, 13, true, t.dim);
        for (i, (p, h)) in [(ic::POWER, Hit::Power(2)), (ic::RESTART, Hit::Power(0)), (ic::LOCK, Hit::Lock)].into_iter().enumerate() {
            let b = rect(r.x + r.w - 62 - i as i32 * 46, y + 6, 40, 40);
            c.icon_button(b, p, true);
            if c.hot(b) { let s = ["Shut down", "Restart", "Lock"][i]; let w = width(s, 12, false); c.text(s, r.x + r.w - 170 - w, y + 16, 12, false, t.dim); }
            self.hits.add(b, h);
        }
    }
    fn draw_calendar(&mut self, c: &mut Canvas) {
        let t = theme();
        let r = self.fly_rect();
        self.panel(c, r);
        self.hits.add(r, Hit::Nothing);
        let k = arch::clock();
        c.text(&format!("{:02}:{:02}", k.3, k.4), r.x + 20, r.y + 10, 30, false, t.text);
        let (y, m) = self.month;
        c.text(&format!("{} {}", MONTHS[m as usize - 1], y), r.x + 20, r.y + 66, 15, true, t.text);
        for (i, (p, h)) in [(ic::FWD, Hit::MonthNext), (ic::BACK, Hit::MonthBack)].into_iter().enumerate() { let b = rect(r.x + r.w - 48 - i as i32 * 36, r.y + 60, 34, 34); c.icon_button(b, p, true); self.hits.add(b, h); }
        for (i, d) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].iter().enumerate() { c.center(d, rect(r.x + 16 + i as i32 * 41, r.y + 104, 41, 24), 12, false, t.dim) }
        let first = weekday(y, m, 1);
        for d in 1..=days(y, m) {
            let i = (first + d - 1) as i32;
            let b = rect(r.x + 16 + i % 7 * 41 + 3, r.y + 132 + i / 7 * 37, 35, 35);
            let today = (y, m, d) == (k.0, k.1, k.2);
            if today { c.round(b, 17, t.accent) }
            c.center(&d.to_string(), b, 13, today, if today { t.on_accent } else { t.text });
        }
    }
    fn draw_net(&mut self, c: &mut Canvas) {
        let t = theme();
        let r = self.fly_rect();
        self.panel(c, r);
        self.hits.add(r, Hit::Nothing);
        c.text("Network", r.x + 20, r.y + 16, 15, true, t.text);
        let lines = match net::net() {
            None => alloc::vec!["No network card found".to_string()],
            Some(n) if n.ip == [0; 4] => alloc::vec!["Looking for a connection…".to_string()],
            Some(n) => alloc::vec!["Connected by cable".to_string(), format!("Address  {}.{}.{}.{}", n.ip[0], n.ip[1], n.ip[2], n.ip[3]), format!("Received  {}", size_text(n.rx_bytes as usize)), format!("Sent  {}", size_text(n.tx_bytes as usize))],
        };
        for (i, l) in lines.iter().enumerate() { c.text(l, r.x + 20, r.y + 48 + i as i32 * 26, 13, false, if i == 0 { t.text } else { t.dim }); }
    }
    fn draw_lock(&mut self, c: &mut Canvas) {
        let (w, h) = (self.w, self.h);
        c.tint(rect(0, 0, w, h), 0x0B0D12, 70);
        let k = arch::clock();
        c.center(&format!("{:02}:{:02}", k.3, k.4), rect(0, h / 5, w, 120), 84, false, 0xFFFFFF);
        c.center(&format!("{}, {} {} {}", ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"][weekday(k.0, k.1, k.2) as usize], k.2, MONTHS[k.1 as usize - 1], k.0), rect(0, h / 5 + 124, w, 34), 20, false, 0xFFFFFF);
        c.center("Press any key or click to continue", rect(0, h - 90, w, 30), 14, false, 0xE6E8EC);
    }
    pub fn show_lock(&mut self) { self.lock() }
}
fn isqrt32(v: i32) -> i32 { (v as u32).isqrt() as i32 }
pub fn file_icon(c: &mut Canvas, p: &str, dir: bool, x: i32, y: i32, s: i32) {
    let l = p.to_lowercase();
    let (a, b, g) = if dir { (0xF6B73C, 0xDB8A1E, ic::FOLDER) } else if l.ends_with(".png") || l.ends_with(".jpg") || l.ends_with(".jpeg") { (0xF27BA4, 0xC23F74, ic::PIC) } else { (0xF4F6F9, 0xCDD5E0, ic::FILE) };
    c.shape(rect(x, y, s, s), s * 24 / 100, a, b, 255);
    let i = s * 66 / 100;
    c.glyph(g, x + (s - i) / 2, y + (s - i) / 2, i, (s / 5).max(5), if b == 0xCDD5E0 { 0x4A5A72 } else { 0xFFFFFF });
}
#[allow(dead_code)] fn _keep(_: Box<dyn App>) {}
