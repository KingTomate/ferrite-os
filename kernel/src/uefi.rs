//! The bootloader half: talks to UEFI firmware, picks a screen mode, then takes the machine over.
use core::ffi::c_void;
use core::ptr::{null_mut, read_unaligned};

pub struct Screen { pub base: u64, pub w: usize, pub h: usize, pub stride: usize, pub rgb: bool, pub size: usize }
pub struct Region { pub start: u64, pub end: u64 }
pub struct Boot { pub screen: Screen, pub regions: [Region; 64], pub count: usize, pub top: u64 }

static mut RUNTIME: u64 = 0;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
static GOP: Guid = Guid(0x9042a9de, 0x23dc, 0x4a38, [0x96, 0xfb, 0x7a, 0xde, 0xd0, 0x80, 0x51, 0x6a]);

#[repr(C)]
struct ModeInfo { ver: u32, w: u32, h: u32, fmt: u32, mask: [u32; 4], stride: u32 }
#[repr(C)]
struct Mode { max: u32, cur: u32, info: *mut ModeInfo, info_size: usize, base: u64, size: usize }
#[repr(C)]
struct Gop {
    query: extern "efiapi" fn(*mut Gop, u32, *mut usize, *mut *mut ModeInfo) -> usize,
    set: extern "efiapi" fn(*mut Gop, u32) -> usize,
    blt: usize,
    mode: *mut Mode,
}

unsafe fn func(table: u64, index: u64) -> u64 { *((table + 24 + index * 8) as *const u64) }

/// 16-byte aligned scratch space for the memory map.
#[repr(C, align(16))]
struct MapBuf([u8; 32768]);
static mut MAP: MapBuf = MapBuf([0; 32768]);

pub unsafe fn take_over(handle: *mut c_void, st: u64) -> Boot {
    let bs = *((st + 96) as *const u64);
    RUNTIME = *((st + 88) as *const u64);
    let watchdog: extern "efiapi" fn(usize, u64, usize, *mut u16) -> usize = core::mem::transmute(func(bs, 29));
    watchdog(0, 0, 0, null_mut());
    let locate: extern "efiapi" fn(*const Guid, *mut c_void, *mut *mut Gop) -> usize = core::mem::transmute(func(bs, 37));
    let mut gop: *mut Gop = null_mut();
    if locate(&raw const GOP, null_mut(), &mut gop) != 0 || gop.is_null() { panic!("no graphics output") }
    let g = &mut *gop;
    let mut best = (0u32, u32::MAX);
    for m in 0..(*g.mode).max {
        let (mut size, mut info) = (0usize, null_mut());
        if (g.query)(gop, m, &mut size, &mut info) != 0 { continue }
        let i = &*info;
        if i.fmt > 1 { continue }
        crate::log!("mode {}: {}x{} fmt {}", m, i.w, i.h, i.fmt);
        let score = i.w.abs_diff(1280) + i.h.abs_diff(800);
        if score < best.1 { best = (m, score) }
    }
    if best.1 != u32::MAX && (*g.mode).cur != best.0 { (g.set)(gop, best.0); }
    let m = &*g.mode;
    let i = &*m.info;
    let screen = Screen { base: m.base, w: i.w as usize, h: i.h as usize, stride: i.stride as usize, rgb: i.fmt == 0, size: m.size };

    let get_map: extern "efiapi" fn(*mut usize, *mut u8, *mut usize, *mut usize, *mut u32) -> usize = core::mem::transmute(func(bs, 4));
    let exit: extern "efiapi" fn(*mut c_void, usize) -> usize = core::mem::transmute(func(bs, 26));
    let buf = &raw mut MAP.0 as *mut u8;
    let (mut size, mut key, mut dsize, mut ver);
    let mut tries = 0;
    loop {
        (size, key, dsize, ver) = (32768usize, 0usize, 0usize, 0u32);
        if get_map(&mut size, buf, &mut key, &mut dsize, &mut ver) != 0 { panic!("memory map") }
        if exit(handle, key) == 0 { break }
        tries += 1;
        if tries > 8 { panic!("firmware refused to exit") }
    }
    core::arch::asm!("cli");
    let mut b = Boot { screen, regions: [const { Region { start: 0, end: 0 } }; 64], count: 0, top: 0 };
    for n in 0..size / dsize {
        let d = buf.add(n * dsize);
        let kind = read_unaligned(d as *const u32);
        let start = read_unaligned(d.add(8) as *const u64);
        let end = start + read_unaligned(d.add(24) as *const u64) * 4096;
        // Boot services code (3), data (4) and conventional memory (7) are ours now.
        if !matches!(kind, 3 | 4 | 7) { continue }
        let start = start.max(0x10_0000);
        if end <= start { continue }
        b.top = b.top.max(end);
        if b.count > 0 && b.regions[b.count - 1].end == start { b.regions[b.count - 1].end = end }
        else if b.count < 64 { b.regions[b.count] = Region { start, end }; b.count += 1 }
    }
    b
}

/// kind: 0 = restart, 2 = power off
pub fn reset(kind: u32) -> ! {
    unsafe {
        core::arch::asm!("cli");
        if kind == 2 {
            // The PIIX4 power controller, as found in VirtualBox: request the soft-off state directly.
            if let Some(d) = crate::pci::scan().iter().find(|d| d.vendor == 0x8086 && d.device == 0x7113) {
                let base = (d.read(0x40) & 0xFFC0) as u16;
                if base != 0 { crate::arch::outw(base + 4, 5 << 10 | 1 << 13) }
            }
        }
        let f: extern "efiapi" fn(u32, usize, usize, *const u16) = core::mem::transmute(func(RUNTIME, 10));
        f(kind, 0, 0, null_mut());
        loop { core::arch::asm!("hlt") }
    }
}
