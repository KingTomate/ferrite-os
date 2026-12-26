//! PCI configuration space.
use crate::arch::{inl, outl};
use alloc::vec::Vec;

#[derive(Clone, Copy)]
pub struct Dev { pub addr: u32, pub vendor: u16, pub device: u16, pub class: u16 }
fn select(addr: u32, reg: u32) { outl(0xCF8, 1 << 31 | addr | reg & 0xFC) }
impl Dev {
    pub fn read(&self, reg: u32) -> u32 { select(self.addr, reg); inl(0xCFC) }
    pub fn write(&self, reg: u32, v: u32) { select(self.addr, reg); outl(0xCFC, v) }
    pub fn bar(&self, n: u32) -> u64 {
        let v = self.read(0x10 + n * 4);
        if v & 1 == 1 { (v & !3) as u64 }
        else if v >> 1 & 3 == 2 { (v & !15) as u64 | (self.read(0x14 + n * 4) as u64) << 32 }
        else { (v & !15) as u64 }
    }
    /// Turns on port, memory and bus-master access.
    pub fn enable(&self) { let v = self.read(4); self.write(4, v & 0xFFFF | 7) }
}
pub fn scan() -> Vec<Dev> {
    let mut v = Vec::new();
    for bus in 0..8u32 { for slot in 0..32u32 { for f in 0..8u32 {
        let mut d = Dev { addr: bus << 16 | slot << 11 | f << 8, vendor: 0, device: 0, class: 0 };
        let id = d.read(0);
        if id == u32::MAX { if f == 0 { break } continue }
        d.vendor = id as u16;
        d.device = (id >> 16) as u16;
        d.class = (d.read(8) >> 16) as u16;
        v.push(d);
        if f == 0 && d.read(12) >> 23 & 1 == 0 { break }
    } } }
    v
}
