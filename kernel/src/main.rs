//! Ferrite OS: a desktop operating system written from scratch in Rust.
#![no_std]
#![no_main]
#![allow(static_mut_refs)]
extern crate alloc;

mod apps;
#[macro_use]
mod arch;
mod disk;
mod fs;
mod gfx;
mod input;
mod mem;
mod net;
mod os;
mod pci;
mod uefi;
mod vbox;
mod wm;

use core::arch::asm;
use core::ffi::c_void;

static mut BOOT: Option<uefi::Boot> = None;
/// The region holding the first allocations: (start, end of the early half, end).
static mut EARLY: (u64, u64, u64) = (0, 0, 0);
const STACK: usize = 1 << 20;

#[no_mangle]
extern "efiapi" fn efi_main(handle: *mut c_void, st: u64) -> usize {
    arch::serial_init();
    log!("Ferrite OS booting");
    unsafe {
        BOOT = Some(uefi::take_over(handle, st));
        let b = BOOT.as_ref().unwrap();
        arch::init_tables();
        log!("screen {}x{} stride {} at {:#x}", b.screen.w, b.screen.h, b.screen.stride, b.screen.base);
        // We still run on the firmware's stack and page tables, which sit near the top of memory we are about
        // to reuse. So the first allocations come only from the lower half of the largest region.
        let r = b.regions[..b.count].iter().max_by_key(|r| r.end - r.start).unwrap();
        EARLY = (r.start, r.start + (r.end - r.start) / 2 & !4095, r.end);
        mem::add_region(EARLY.0, EARLY.1);
        arch::init_paging(b.top.max(b.screen.base + b.screen.size as u64));
        let stack = mem::alloc_pages(STACK / 4096) as u64 + STACK as u64;
        asm!("mov rsp, {s}", "xor ebp, ebp", "sub rsp, 32", "call {f}", "ud2", s = in(reg) stack, f = sym start, options(noreturn));
    }
}

extern "C" fn start() -> ! {
    let b = unsafe { BOOT.as_ref().unwrap() };
    let mut input = input::init();
    unsafe {
        for r in &b.regions[..b.count] { if r.start == EARLY.0 { mem::add_region(EARLY.1, EARLY.2) } else { mem::add_region(r.start, r.end) } }
        arch::init_interrupts();
    }
    let (t, m) = (arch::tsc(), arch::ms());
    while arch::ms() < m + 40 { arch::wait_for_interrupt() }
    let mhz = (arch::tsc() - t) / 40_000;
    let devs = pci::scan();
    for d in &devs { log!("pci {:04x}:{:04x} class {:04x}", d.vendor, d.device, d.class) }
    let vb = vbox::VBox::new(&devs);
    log!("virtualbox integration: {}", vb.is_some());
    os::init((b.screen.w, b.screen.h), vbox::can_set_mode());
    os::os().stats.mhz = mhz;
    net::init(&devs);
    let mut desk = wm::Desk::new(&b.screen, vb);
    if os::os().fs.store != fs::Store::Disk { os::os().toast("Files won't be saved", "No usable disk was found. Attach an empty one in VirtualBox.") }
    desk.show_lock();
    desk.render();
    let (u, t) = mem::usage();
    log!("desktop ready after {} ms, {} KB used of {} KB, {} MHz", arch::ms(), u / 1024, t / 1024, mhz);
    loop {
        input.german = os::os().set.german;
        while let Some(r) = input.next() { desk.raw(r) }
        net::poll();
        desk.tick();
        desk.render();
        if !desk.pending() {
            let t = arch::tsc();
            arch::wait_for_interrupt();
            desk.slept(arch::tsc() - t);
        }
    }
}

/// Shows why the system stopped, on screen and on the serial port.
fn stop(text: core::fmt::Arguments) -> ! {
    log!("{}", text);
    static mut AGAIN: bool = false;
    unsafe {
        if !AGAIN {
            AGAIN = true;
            if let (Some(b), true) = (BOOT.as_ref(), os_ready()) {
                let (w, h) = (os::os().screen.0 as i32, os::os().screen.1 as i32);
                if w as usize == b.screen.w && w as usize == b.screen.stride {
                    let px = core::slice::from_raw_parts_mut(b.screen.base as *mut u32, (w * h) as usize);
                    px.fill(0x2A1512);
                    let mut c = gfx::Canvas { px, stride: w, clip: gfx::rect(0, 0, w, h), ox: 0, oy: 0, mouse: (-1, -1) };
                    c.text("Ferrite OS stopped", 80, 100, 34, true, 0xFFFFFF);
                    c.text("Something went wrong inside the system. Your saved files are safe. Restart the machine to continue.", 80, 160, 15, false, 0xF0D9D2);
                    let s = alloc::format!("{text}");
                    for (i, l) in s.as_bytes().chunks(110).enumerate() { c.mono(core::str::from_utf8(l).unwrap_or("?"), 80, 210 + i as i32 * 22, 14, 0xE4A58E); }
                }
            }
        }
        loop { asm!("cli", "hlt") }
    }
}
fn os_ready() -> bool { arch::ms() > 0 && mem::usage().1 > 0 && os::ready() }

pub fn crash(f: &arch::Frame) -> ! {
    let cr2: u64;
    unsafe { asm!("mov {}, cr2", out(reg) cr2) }
    stop(format_args!("CRASH: exception {} error {:#x} at {:#x} (base {:#x}) address {:#x}", f.vector, f.error, f.rip, efi_main as *const () as u64, cr2))
}
#[panic_handler]
fn panic(i: &core::panic::PanicInfo) -> ! { stop(format_args!("PANIC: {i}")) }
