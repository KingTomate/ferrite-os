//! VirtualBox integration: absolute pointer, host-drawn cursor, window-size hints. All optional.
use crate::{arch::{inw, outl, outw}, pci::Dev};

pub struct VBox { port: u16, buf: *mut u32 }
impl VBox {
    pub fn new(devs: &[Dev]) -> Option<VBox> {
        let d = devs.iter().find(|d| d.vendor == 0x80EE && d.device == 0xCAFE)?;
        d.enable();
        let buf = crate::mem::alloc_pages(4) as *mut u32;
        if buf as u64 >> 32 != 0 { return None }
        let v = VBox { port: d.bar(0) as u16, buf };
        v.call(50, &[0x0001_0004, 0], 0)?;
        v.call(55, &[4], 0); // we handle resize hints
        v.call(2, &[1 | 0x10, 0, 0], 0)?;
        Some(v)
    }
    fn call(&self, kind: u32, body: &[u32], extra: usize) -> Option<&[u32]> {
        unsafe {
            let b = core::slice::from_raw_parts_mut(self.buf, 4096);
            b[..6].copy_from_slice(&[(24 + body.len() * 4 + extra) as u32, 0x10001, kind, !0, 0, 0]);
            b[6..6 + body.len()].copy_from_slice(body);
            core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
            outl(self.port, self.buf as u32);
            core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
            if (self.buf.add(3).read_volatile() as i32) < 0 { None } else { Some(&core::slice::from_raw_parts(self.buf, 4096)[6..]) }
        }
    }
    /// Pointer position in 0..=65535 on both axes, if the host sends absolute positions.
    pub fn pointer(&self) -> Option<(i32, i32)> {
        let r = self.call(1, &[0, 0, 0], 0)?;
        if r[0] & 2 == 0 { None } else { Some((r[1] as i32, r[2] as i32)) }
    }
    /// Hands the cursor image (BGRA, at most 32x32) to the host so it moves without lag.
    pub fn set_cursor(&self, px: &[u32], w: usize, h: usize, hot: (u32, u32)) -> bool {
        let and = (w.div_ceil(8) * h).next_multiple_of(4);
        unsafe {
            let b = core::slice::from_raw_parts_mut(self.buf, 4096);
            b[11..11 + and / 4].fill(0);
            b[11 + and / 4..11 + and / 4 + px.len()].copy_from_slice(px);
        }
        self.call(3, &[7, hot.0, hot.1, w as u32, h as u32], and + px.len() * 4).is_some()
    }
    pub fn size_hint(&self) -> Option<(usize, usize)> {
        let r = self.call(51, &[0, 0, 0, 0], 0)?;
        if r[0] < 640 || r[1] < 480 { None } else { Some((r[0] as usize & !7, r[1] as usize)) }
    }
}

fn dispi(i: u16, v: u16) { outw(0x1CE, i); outw(0x1CF, v) }
fn dispi_get(i: u16) -> u16 { outw(0x1CE, i); inw(0x1CF) }
pub fn can_set_mode() -> bool { (0xB0C0..=0xB0C6).contains(&dispi_get(0)) }
/// Changes the resolution through the Bochs display interface. Returns the stride in pixels.
pub fn set_mode(w: usize, h: usize) -> Option<usize> {
    let old = [1, 2, 6].map(dispi_get);
    let go = |w: u16, h: u16| { dispi(4, 0); dispi(1, w); dispi(2, h); dispi(3, 32); dispi(6, w); dispi(4, 0x41); };
    go(w as u16, h as u16);
    if dispi_get(1) as usize == w && dispi_get(2) as usize == h && dispi_get(4) & 1 == 1 { return Some((dispi_get(6) as usize).max(w)) }
    go(old[0], old[1]);
    None
}
