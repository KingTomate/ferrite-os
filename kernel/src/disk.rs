//! ATA disk on the primary IDE channel, programmed I/O.
use crate::arch::*;
const B: u16 = 0x1F0;
pub const SECTOR: usize = 512;
pub struct Disk { pub sectors: u64 }
fn wait(drq: bool) -> bool {
    let end = ms() + 3000;
    loop {
        let s = inb(B + 7);
        if s & 0x80 == 0 { if s & 0x21 != 0 { return false } if !drq || s & 8 != 0 { return true } }
        if ms() > end { return false }
    }
}
impl Disk {
    pub fn new() -> Option<Disk> {
        outb(0x3F6, 2);
        outb(B + 6, 0xE0);
        for _ in 0..5 { inb(0x3F6); }
        if matches!(inb(B + 7), 0 | 0xFF) { return None }
        for r in 2..6 { outb(B + r, 0) }
        outb(B + 7, 0xEC);
        if inb(B + 7) == 0 || !wait(false) || inb(B + 4) != 0 || !wait(true) { return None }
        let mut id = [0u8; 512];
        insw(B, &mut id);
        let sectors = u32::from_le_bytes(id[120..124].try_into().unwrap()) as u64;
        if sectors < 4096 { None } else { Some(Disk { sectors }) }
    }
    fn setup(&self, lba: u64, n: usize, cmd: u8) -> bool {
        if lba + n as u64 > self.sectors || lba >> 28 != 0 || !wait(false) { return false }
        outb(B + 6, 0xE0 | (lba >> 24) as u8);
        outb(B + 2, n as u8);
        for i in 0..3 { outb(B + 3 + i, (lba >> (8 * i)) as u8) }
        outb(B + 7, cmd);
        true
    }
    pub fn read(&self, mut lba: u64, buf: &mut [u8]) -> bool {
        for c in buf.chunks_mut(128 * SECTOR) {
            if !self.setup(lba, c.len() / SECTOR, 0x20) { return false }
            for s in c.chunks_mut(SECTOR) { if !wait(true) { return false } insw(B, s) }
            lba += 128;
        }
        true
    }
    pub fn write(&self, mut lba: u64, buf: &[u8]) -> bool {
        for c in buf.chunks(128 * SECTOR) {
            if !self.setup(lba, c.len() / SECTOR, 0x30) { return false }
            for s in c.chunks(SECTOR) { if !wait(true) { return false } outsw(B, s) }
            lba += 128;
        }
        wait(false)
    }
    pub fn flush(&self) -> bool { outb(B + 7, 0xE7); wait(false) }
}
