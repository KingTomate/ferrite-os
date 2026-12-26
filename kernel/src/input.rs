//! PS/2 keyboard and mouse, turned into key and pointer events.
use crate::arch::{inb, outb};
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::*};

const N: usize = 1024;
static RING: [AtomicU32; N] = [const { AtomicU32::new(0) }; N];
static HEAD: AtomicUsize = AtomicUsize::new(0);
static TAIL: AtomicUsize = AtomicUsize::new(0);

/// Called from the interrupt handler: moves controller bytes into the ring.
pub fn irq() {
    for _ in 0..32 {
        let s = inb(0x64);
        if s & 1 == 0 { break }
        let b = inb(0x60) as u32 | (s as u32 & 0x20) << 3;
        let h = HEAD.load(Relaxed);
        if h.wrapping_sub(TAIL.load(Acquire)) < N { RING[h % N].store(b, Relaxed); HEAD.store(h.wrapping_add(1), Release) }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key { Char(char), Enter, Back, Delete, Tab, Esc, Left, Right, Up, Down, Home, End, PageUp, PageDown, F(u8), Super }
#[derive(Clone, Copy, Debug)]
pub struct KeyEvent { pub key: Key, pub ctrl: bool, pub shift: bool, pub alt: bool, pub sup: bool }
pub enum Raw { Key(KeyEvent), AltUp, Mouse { dx: i32, dy: i32, wheel: i32, buttons: u8 } }

pub struct Input { shift: bool, ctrl: bool, alt: bool, altgr: bool, caps: bool, ext: bool, solo: bool, sup: bool, dead: Option<char>, pkt: [u8; 4], n: usize, last: u64, wheel: bool, pub german: bool }

fn wait_write() { let mut n = 0; while inb(0x64) & 2 != 0 && n < 100000 { n += 1 } }
fn wait_read() -> u8 { let mut n = 0; while inb(0x64) & 1 == 0 && n < 100000 { n += 1 } inb(0x60) }
fn mouse(b: u8) { wait_write(); outb(0x64, 0xD4); wait_write(); outb(0x60, b); wait_read(); }

/// Runs before interrupts are enabled.
pub fn init() -> Input {
    for c in [0xAD, 0xA7] { wait_write(); outb(0x64, c) }
    let mut n = 0;
    while inb(0x64) & 1 != 0 && n < 100 { inb(0x60); n += 1 }
    wait_write(); outb(0x64, 0x20);
    let cfg = (wait_read() | 0x43) & !0x30;
    wait_write(); outb(0x64, 0x60); wait_write(); outb(0x60, cfg);
    for c in [0xAE, 0xA8] { wait_write(); outb(0x64, c) }
    mouse(0xF6);
    for r in [200, 100, 80] { mouse(0xF3); mouse(r) }
    mouse(0xF2);
    let wheel = wait_read() == 3;
    mouse(0xF3); mouse(100);
    mouse(0xF4);
    wait_write(); outb(0x60, 0xF4); wait_read();
    let mut n = 0;
    while inb(0x64) & 1 != 0 && n < 100 { inb(0x60); n += 1 }
    Input { shift: false, ctrl: false, alt: false, altgr: false, caps: false, ext: false, solo: false, sup: false, dead: None, pkt: [0; 4], n: 0, last: 0, wheel, german: true }
}

const US: [&str; 4] = ["1234567890-=", "qwertyuiop[]", "asdfghjkl;'`", "\\zxcvbnm,./"];
const US_S: [&str; 4] = ["!@#$%^&*()_+", "QWERTYUIOP{}", "ASDFGHJKL:\"~", "|ZXCVBNM<>?"];
const DE: [&str; 4] = ["1234567890ß´", "qwertzuiopü+", "asdfghjklöä^", "#yxcvbnm,.-"];
const DE_S: [&str; 4] = ["!\"§$%&/()=?`", "QWERTZUIOPÜ*", "ASDFGHJKLÖÄ°", "'YXCVBNM;:_"];

impl Input {
    pub fn next(&mut self) -> Option<Raw> {
        loop {
            let t = TAIL.load(Relaxed);
            if t == HEAD.load(Acquire) { return None }
            let v = RING[t % N].load(Relaxed);
            TAIL.store(t.wrapping_add(1), Release);
            let r = if v & 0x100 != 0 { self.mouse(v as u8) } else { self.scan(v as u8) };
            if r.is_some() { return r }
        }
    }
    fn mouse(&mut self, b: u8) -> Option<Raw> {
        // A pause means a new packet starts, which also recovers from a lost byte.
        let now = crate::arch::ms();
        if now > self.last + 100 { self.n = 0 }
        self.last = now;
        if self.n == 0 && b & 8 == 0 { return None }
        self.pkt[self.n] = b;
        self.n += 1;
        if self.n < if self.wheel { 4 } else { 3 } { return None }
        self.n = 0;
        let p = self.pkt;
        let dx = p[1] as i32 - ((p[0] as i32) << 4 & 256);
        let dy = p[2] as i32 - ((p[0] as i32) << 3 & 256);
        Some(Raw::Mouse { dx, dy: -dy, wheel: if self.wheel { p[3] as i8 as i32 } else { 0 }, buttons: p[0] & 7 })
    }
    fn scan(&mut self, b: u8) -> Option<Raw> {
        if b == 0xE0 { self.ext = true; return None }
        if b == 0xFA || b == 0xE1 { return None }
        let ext = core::mem::take(&mut self.ext);
        let (down, c) = (b & 0x80 == 0, b & 0x7F);
        let ev = |s: &Self, key| Some(Raw::Key(KeyEvent { key, ctrl: s.ctrl && !s.altgr, shift: s.shift, alt: s.alt, sup: s.sup }));
        if c != 0x5B && c != 0x5C { self.solo = false }
        match (c, ext) {
            (0x2A | 0x36, false) => { self.shift = down; return None }
            (0x2A | 0x36, true) => return None,
            (0x1D, _) => { self.ctrl = down; return None }
            (0x38, false) => { self.alt = down; return if down { None } else { Some(Raw::AltUp) } }
            (0x38, true) => { self.altgr = down; return None }
            (0x3A, _) => { if down { self.caps = !self.caps } return None }
            (0x5B | 0x5C, true) => {
                // The Windows key acts on release, and only when pressed alone.
                self.sup = down;
                if down { self.solo = true; return None }
                return if core::mem::take(&mut self.solo) { ev(self, Key::Super) } else { None };
            }
            _ => {}
        }
        if !down { return None }
        let key = match (c, ext) {
            (0x01, _) => Key::Esc, (0x0E, _) => Key::Back, (0x0F, _) => Key::Tab, (0x1C, _) => Key::Enter, (0x39, _) => Key::Char(' '),
            (0x3B..=0x44, _) => Key::F(c - 0x3A), (0x57, _) => Key::F(11), (0x58, _) => Key::F(12),
            (0x47, _) if ext => Key::Home, (0x48, _) if ext => Key::Up, (0x49, _) if ext => Key::PageUp, (0x4B, _) if ext => Key::Left,
            (0x4D, _) if ext => Key::Right, (0x4F, _) if ext => Key::End, (0x50, _) if ext => Key::Down, (0x51, _) if ext => Key::PageDown, (0x53, _) if ext => Key::Delete,
            (0x35, true) => Key::Char('/'),
            (0x37, false) => Key::Char('*'),
            (0x47..=0x53, false) => Key::Char("789-456+1230.".as_bytes()[c as usize - 0x47] as char),
            (0x56, _) => Key::Char(if self.german { if self.altgr { '|' } else if self.shift { '>' } else { '<' } } else if self.shift { '|' } else { '\\' }),
            _ => {
                let (row, i) = match c { 0x02..=0x0D => (0, c - 2), 0x10..=0x1B => (1, c - 0x10), 0x1E..=0x29 => (2, c - 0x1E), 0x2B..=0x35 => (3, c - 0x2B), _ => return None };
                let (plain, shifted) = if self.german { (DE, DE_S) } else { (US, US_S) };
                let base = plain[row].chars().nth(i as usize)?;
                let mut ch = if self.shift != (self.caps && base.is_alphabetic() && base != 'ß') { shifted[row].chars().nth(i as usize)? } else { base };
                if self.altgr && self.german {
                    ch = match base { 'q' => '@', 'e' => '€', '7' => '{', '8' => '[', '9' => ']', '0' => '}', 'ß' => '\\', '+' => '~', '2' => '²', '3' => '³', 'm' => 'µ', _ => return None };
                } else if self.german && matches!(ch, '´' | '`' | '^') && !self.ctrl { self.dead = Some(ch); return None }
                Key::Char(ch)
            }
        };
        let key = match (key, self.dead.take()) {
            (Key::Char(c), Some(d)) => {
                let i = match d { '´' => 0, '`' => 1, _ => 2 };
                let set = match c { 'a' => "áàâ", 'e' => "éèê", 'i' => "íìî", 'o' => "óòô", 'u' => "úùû", 'E' => "ÉÈÊ", 'A' => "ÁÀÂ", _ => "" };
                Key::Char(set.chars().nth(i).unwrap_or(if c == ' ' { d } else { c }))
            }
            (k, _) => k,
        };
        ev(self, key)
    }
}
