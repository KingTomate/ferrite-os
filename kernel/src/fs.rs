//! The file tree lives in memory and is written to disk as a checksummed snapshot.
//! Two slots alternate, so a crash while saving always leaves the previous snapshot intact.
use crate::disk::{Disk, SECTOR};
use alloc::{collections::BTreeMap, string::{String, ToString}, vec::Vec};
use ferrite_core::crypto::sha256;

pub enum Node { Dir, File(Vec<u8>) }
#[derive(PartialEq, Clone, Copy)]
pub enum Store { Disk, Foreign, None }
pub struct Fs { nodes: BTreeMap<String, Node>, disk: Option<Disk>, pub store: Store, gen: u64, dirty: Option<u64>, pub error: bool }
const MAGIC: &[u8; 8] = b"FERRITE1";
pub const LIMIT: usize = 48 << 20;
pub type Res<T> = Result<T, &'static str>;

pub fn parent(p: &str) -> &str { match p.rfind('/') { Some(0) | None => "/", Some(i) => &p[..i] } }
pub fn name(p: &str) -> &str { p.rsplit('/').next().unwrap_or(p) }
pub fn join(d: &str, n: &str) -> String { if d == "/" { alloc::format!("/{n}") } else { alloc::format!("{d}/{n}") } }

impl Fs {
    pub fn mount() -> Fs {
        let mut f = Fs { nodes: BTreeMap::new(), disk: Disk::new(), store: Store::None, gen: 0, dirty: None, error: false };
        if let Some(d) = &f.disk {
            crate::log!("disk: {} MB", d.sectors / 2048);
            let mut best: Option<(u64, Vec<u8>)> = None;
            for slot in 0..2 {
                let mut h = [0u8; SECTOR];
                if !d.read(Self::slot(d, slot), &mut h) || &h[..8] != MAGIC { continue }
                let gen = u64::from_le_bytes(h[8..16].try_into().unwrap());
                let len = u64::from_le_bytes(h[16..24].try_into().unwrap()) as usize;
                if len > LIMIT * 2 || best.as_ref().is_some_and(|b| b.0 > gen) { continue }
                let mut data = alloc::vec![0; len.next_multiple_of(SECTOR)];
                if d.read(Self::slot(d, slot) + 1, &mut data) && sha256(&data[..len]) == h[24..56] { data.truncate(len); best = Some((gen, data)) }
            }
            f.store = Store::Disk;
            if let Some((gen, data)) = best { f.gen = gen; f.load(&data) }
            else {
                // Never overwrite a disk that already holds something else.
                let mut h = alloc::vec![0u8; 64 * SECTOR];
                let ours = { let mut a = [0u8; SECTOR]; d.read(Self::slot(d, 0), &mut a) && &a[..8] == MAGIC };
                if !d.read(0, &mut h) || (!ours && h.iter().any(|&b| b != 0)) { f.store = Store::Foreign }
            }
        }
        for d in ["/", "/Desktop", "/Documents", "/Pictures", "/Downloads", "/System"] { if !f.nodes.contains_key(d) { f.nodes.insert(d.into(), Node::Dir); } }
        if f.gen == 0 {
            let _ = f.write("/Documents/Welcome.txt", include_bytes!("welcome.txt"));
        }
        f
    }
    fn slot(d: &Disk, n: u64) -> u64 { 64 + n * ((d.sectors - 64) / 2) }
    fn load(&mut self, mut d: &[u8]) {
        while d.len() >= 9 {
            let (k, nl, l) = (d[0], u32::from_le_bytes(d[1..5].try_into().unwrap()) as usize, u32::from_le_bytes(d[5..9].try_into().unwrap()) as usize);
            if d.len() < 9 + nl + l { break }
            let n = String::from_utf8_lossy(&d[9..9 + nl]).to_string();
            self.nodes.insert(n, if k == 0 { Node::Dir } else { Node::File(d[9 + nl..9 + nl + l].to_vec()) });
            d = &d[9 + nl + l..];
        }
    }
    pub fn sync(&mut self) -> bool {
        self.dirty = None;
        if self.store != Store::Disk { return true }
        let Some(d) = &self.disk else { return true };
        let mut o = Vec::new();
        for (n, v) in &self.nodes {
            let (k, b): (u8, &[u8]) = match v { Node::Dir => (0, &[]), Node::File(b) => (1, b) };
            o.push(k);
            o.extend_from_slice(&(n.len() as u32).to_le_bytes());
            o.extend_from_slice(&(b.len() as u32).to_le_bytes());
            o.extend_from_slice(n.as_bytes());
            o.extend_from_slice(b);
        }
        let mut h = [0u8; SECTOR];
        h[..8].copy_from_slice(MAGIC);
        h[8..16].copy_from_slice(&(self.gen + 1).to_le_bytes());
        h[16..24].copy_from_slice(&(o.len() as u64).to_le_bytes());
        h[24..56].copy_from_slice(&sha256(&o));
        o.resize(o.len().next_multiple_of(SECTOR), 0);
        let at = Self::slot(d, (self.gen + 1) % 2);
        let fits = ((o.len() / SECTOR) as u64) < (d.sectors - 64) / 2 - 1;
        let ok = fits && d.write(at + 1, &o) && d.flush() && d.write(at, &h) && d.flush();
        if ok { self.gen += 1 }
        self.error = !ok;
        crate::log!("fs: saved {} KB, ok {}", o.len() / 1024, ok);
        ok
    }
    /// Saves shortly after the last change.
    pub fn tick(&mut self) { if self.dirty.is_some_and(|t| crate::arch::ms() > t + 700) { self.sync(); } }
    fn touch(&mut self) { self.dirty = Some(crate::arch::ms()) }

    pub fn is_dir(&self, p: &str) -> bool { matches!(self.nodes.get(p), Some(Node::Dir)) }
    pub fn exists(&self, p: &str) -> bool { self.nodes.contains_key(p) }
    pub fn read(&self, p: &str) -> Option<&[u8]> { match self.nodes.get(p) { Some(Node::File(d)) => Some(d), _ => None } }
    pub fn used(&self) -> usize { self.nodes.iter().map(|(n, v)| n.len() + 9 + if let Node::File(d) = v { d.len() } else { 0 }).sum() }
    /// Entries of a folder, folders first: (name, is folder, size)
    pub fn list(&self, dir: &str) -> Vec<(String, bool, usize)> {
        let mut v: Vec<_> = self.nodes.iter().filter(|(p, _)| p.as_str() != "/" && parent(p) == dir)
            .map(|(p, n)| (name(p).to_string(), matches!(n, Node::Dir), if let Node::File(d) = n { d.len() } else { 0 })).collect();
        v.sort_by_key(|e| (!e.1, e.0.to_lowercase()));
        v
    }
    fn check(&self, p: &str) -> Res<()> {
        let n = name(p);
        if n.is_empty() || n.len() > 120 || n == "." || n == ".." { return Err("That name isn't allowed.") }
        if !self.is_dir(parent(p)) { return Err("The folder doesn't exist.") }
        Ok(())
    }
    pub fn write(&mut self, p: &str, d: &[u8]) -> Res<()> {
        self.check(p)?;
        if self.is_dir(p) { return Err("A folder with that name already exists.") }
        if self.used() - self.read(p).map_or(0, |o| o.len()) + d.len() > LIMIT { return Err("The disk is full.") }
        self.nodes.insert(p.into(), Node::File(d.to_vec()));
        self.touch();
        Ok(())
    }
    pub fn mkdir(&mut self, p: &str) -> Res<()> {
        self.check(p)?;
        if self.exists(p) { return Err("That name is already taken.") }
        self.nodes.insert(p.into(), Node::Dir);
        self.touch();
        Ok(())
    }
    pub fn remove(&mut self, p: &str) -> Res<()> {
        if matches!(p, "/" | "/Desktop" | "/Documents" | "/Pictures" | "/Downloads" | "/System") { return Err("This folder is part of the system.") }
        if !self.exists(p) { return Err("It doesn't exist.") }
        let pre = alloc::format!("{p}/");
        self.nodes.retain(|k, _| k != p && !k.starts_with(&pre));
        self.touch();
        Ok(())
    }
    pub fn rename(&mut self, a: &str, b: &str) -> Res<()> {
        if a == b { return Ok(()) }
        self.check(b)?;
        if matches!(a, "/" | "/Desktop" | "/Documents" | "/Pictures" | "/Downloads" | "/System") { return Err("This folder is part of the system.") }
        if self.exists(b) { return Err("That name is already taken.") }
        let pre = alloc::format!("{a}/");
        if b.starts_with(&pre) { return Err("A folder can't be moved into itself.") }
        let keys: Vec<String> = self.nodes.keys().filter(|k| *k == a || k.starts_with(&pre)).cloned().collect();
        if keys.is_empty() { return Err("It doesn't exist.") }
        for k in keys { let v = self.nodes.remove(&k).unwrap(); self.nodes.insert(alloc::format!("{b}{}", &k[a.len()..]), v); }
        self.touch();
        Ok(())
    }
}
