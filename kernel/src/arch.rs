//! CPU setup: ports, GDT, IDT, page tables, interrupt controller, timer and serial log.
use core::arch::{asm, global_asm};
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

#[inline(always)] pub fn outb(p: u16, v: u8) { unsafe { asm!("out dx, al", in("dx") p, in("al") v, options(nomem, nostack)) } }
#[inline(always)] pub fn inb(p: u16) -> u8 { let v; unsafe { asm!("in al, dx", in("dx") p, out("al") v, options(nomem, nostack)) }; v }
#[inline(always)] pub fn outw(p: u16, v: u16) { unsafe { asm!("out dx, ax", in("dx") p, in("ax") v, options(nomem, nostack)) } }
#[inline(always)] pub fn inw(p: u16) -> u16 { let v; unsafe { asm!("in ax, dx", in("dx") p, out("ax") v, options(nomem, nostack)) }; v }
#[inline(always)] pub fn outl(p: u16, v: u32) { unsafe { asm!("out dx, eax", in("dx") p, in("eax") v, options(nostack)) } }
#[inline(always)] pub fn inl(p: u16) -> u32 { let v; unsafe { asm!("in eax, dx", in("dx") p, out("eax") v, options(nostack)) }; v }
pub fn insw(p: u16, buf: &mut [u8]) {
    unsafe { asm!("rep insw", in("dx") p, inout("rdi") buf.as_mut_ptr() => _, inout("rcx") buf.len() / 2 => _, options(nostack)) }
}
pub fn outsw(p: u16, buf: &[u8]) {
    unsafe { asm!("rep outsw", in("dx") p, inout("rsi") buf.as_ptr() => _, inout("rcx") buf.len() / 2 => _, options(nostack)) }
}
pub fn tsc() -> u64 { unsafe { core::arch::x86_64::_rdtsc() } }

pub struct Serial;
impl core::fmt::Write for Serial {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for b in s.bytes() {
            let mut n = 0;
            while inb(0x3FD) & 0x20 == 0 && n < 10000 { n += 1 }
            outb(0x3F8, b);
        }
        Ok(())
    }
}
#[macro_export]
macro_rules! log { ($($a:tt)*) => {{ use core::fmt::Write; let _ = writeln!($crate::arch::Serial, $($a)*); }} }

pub fn serial_init() {
    outb(0x3F9, 0); outb(0x3FB, 0x80); outb(0x3F8, 1); outb(0x3F9, 0); outb(0x3FB, 3); outb(0x3FA, 0xC7); outb(0x3FC, 3);
}

#[repr(C)]
pub struct Frame {
    pub regs: [u64; 15], // r15 r14 r13 r12 r11 r10 r9 r8 rbp rdi rsi rdx rcx rbx rax
    pub vector: u64, pub error: u64, pub rip: u64, pub cs: u64, pub flags: u64, pub rsp: u64, pub ss: u64,
}

global_asm!(r#"
.p2align 4
isr_stubs:
.set i, 0
.rept 256
  .p2align 4
  .if (i == 8) || ((i >= 10) && (i <= 14)) || (i == 17) || (i == 21) || (i == 29) || (i == 30)
  .else
    push 0
  .endif
  .byte 0x68
  .long i
  jmp isr_common
  .set i, i + 1
.endr
isr_common:
  push rax
  push rbx
  push rcx
  push rdx
  push rsi
  push rdi
  push rbp
  push r8
  push r9
  push r10
  push r11
  push r12
  push r13
  push r14
  push r15
  cld
  mov rdi, rsp
  mov rbx, rsp
  and rsp, -16
  call {handler}
  mov rsp, rbx
  pop r15
  pop r14
  pop r13
  pop r12
  pop r11
  pop r10
  pop r9
  pop r8
  pop rbp
  pop rdi
  pop rsi
  pop rdx
  pop rcx
  pop rbx
  pop rax
  add rsp, 16
  iretq
"#, handler = sym interrupt);
extern "C" { fn isr_stubs(); }

pub static TICKS: AtomicU64 = AtomicU64::new(0);
pub const HZ: u64 = 250;
/// Milliseconds since boot.
pub fn ms() -> u64 { TICKS.load(Relaxed) * 1000 / HZ }

extern "sysv64" fn interrupt(f: &mut Frame) {
    match f.vector {
        32 => { TICKS.fetch_add(1, Relaxed); }
        33 | 44 => crate::input::irq(),
        0..=31 => crate::crash(f),
        _ => {}
    }
    if (32..48).contains(&f.vector) {
        if f.vector >= 40 { outb(0xA0, 0x20) }
        outb(0x20, 0x20);
    }
}

static mut GDT: [u64; 3] = [0, 0x00AF9B000000FFFF, 0x00CF93000000FFFF];
static mut IDT: [[u64; 2]; 256] = [[0; 2]; 256];
#[repr(C, packed)]
struct Ptr(u16, u64);

pub unsafe fn init_tables() {
    let p = Ptr(23, &raw const GDT as u64);
    asm!("lgdt [{p}]", "mov ds, {d:x}", "mov es, {d:x}", "mov ss, {d:x}", "mov fs, {d:x}", "mov gs, {d:x}",
         "push 8", "lea {t}, [rip + 2f]", "push {t}", "retfq", "2:", p = in(reg) &p, d = in(reg) 16u64, t = out(reg) _);
    for v in 0..256u64 {
        let a = isr_stubs as *const () as u64 + v * 16;
        IDT[v as usize] = [a & 0xFFFF | 8 << 16 | 0x8E00 << 32 | (a >> 16 & 0xFFFF) << 48, a >> 32];
    }
    let p = Ptr(4095, &raw const IDT as u64);
    asm!("lidt [{}]", in(reg) &p);
}

/// Identity-maps everything with 2 MB pages in tables we own.
pub unsafe fn init_paging(top: u64) {
    let gigs = (top.max(1 << 32)).div_ceil(1 << 30).min(512) as usize;
    let page = || crate::mem::alloc_pages(1) as *mut u64;
    let (l4, l3) = (page(), page());
    core::ptr::write_bytes(l4, 0, 512);
    core::ptr::write_bytes(l3, 0, 512);
    *l4 = l3 as u64 | 3;
    for g in 0..gigs {
        let l2 = page();
        for i in 0..512 { *l2.add(i) = ((g * 512 + i) as u64) << 21 | 0x83 }
        *l3.add(g) = l2 as u64 | 3;
    }
    let mut cr0: u64;
    asm!("mov {}, cr0", out(reg) cr0);
    asm!("mov cr0, {}", in(reg) cr0 & !(1 << 16)); // firmware may set write protect
    asm!("mov cr3, {}", in(reg) l4);
}

unsafe fn rdmsr(m: u32) -> u64 { let (a, d): (u32, u32); asm!("rdmsr", in("ecx") m, out("eax") a, out("edx") d); (d as u64) << 32 | a as u64 }

pub unsafe fn init_interrupts() {
    // Route the legacy PIC through the local APIC.
    let lapic = rdmsr(0x1B);
    if lapic >> 10 & 1 == 0 {
        let b = (lapic & 0xF_FFFF_F000) as *mut u32;
        b.byte_add(0xF0).write_volatile(0x1FF);
        b.byte_add(0x320).write_volatile(0x10000);
        b.byte_add(0x350).write_volatile(0x700);
        b.byte_add(0x360).write_volatile(0x400);
        b.byte_add(0x80).write_volatile(0);
        b.byte_add(0xB0).write_volatile(0);
    } else {
        for (m, v) in [(0x80F, 0x1FFu32), (0x832, 0x10000), (0x835, 0x700), (0x836, 0x400), (0x808, 0), (0x80B, 0)] {
            asm!("wrmsr", in("ecx") m, in("eax") v, in("edx") 0);
        }
    }
    for (p, v) in [(0x20, 0x11), (0xA0, 0x11), (0x21, 32), (0xA1, 40), (0x21, 4), (0xA1, 2), (0x21, 1), (0xA1, 1)] {
        outb(p, v);
        outb(0x80, 0);
    }
    outb(0x21, 0b1111_1000); // timer, keyboard, cascade
    outb(0xA1, 0b1110_1111); // mouse
    let d = (1193182 / HZ) as u16;
    outb(0x43, 0x36);
    outb(0x40, d as u8);
    outb(0x40, (d >> 8) as u8);
    asm!("sti");
}

pub fn wait_for_interrupt() { unsafe { asm!("sti", "hlt") } }

pub fn cpu_name() -> alloc::string::String {
    let mut s = alloc::vec::Vec::new();
    for l in 0x80000002u32..=0x80000004 {
        let r = core::arch::x86_64::__cpuid(l);
        for v in [r.eax, r.ebx, r.ecx, r.edx] { s.extend_from_slice(&v.to_le_bytes()) }
    }
    s.retain(|&b| b != 0);
    alloc::string::String::from_utf8_lossy(&s).trim().into()
}

/// Reads the battery-backed clock: (year, month, day, hour, minute, second), as the machine keeps it.
pub fn clock() -> (u32, u32, u32, u32, u32, u32) {
    let rd = |r: u8| { outb(0x70, r); inb(0x71) };
    let all = || { while rd(10) & 0x80 != 0 {} [rd(0), rd(2), rd(4), rd(7), rd(8), rd(9)] };
    let mut a = all();
    loop { let b = all(); if a == b { break } a = b }
    let mode = rd(11);
    let pm = a[2] & 0x80 != 0;
    a[2] &= 0x7F;
    if mode & 4 == 0 { for v in &mut a { *v = (*v & 15) + (*v >> 4) * 10 } }
    if mode & 2 == 0 { a[2] = a[2] % 12 + if pm { 12 } else { 0 } }
    (2000 + a[5] as u32, a[4] as u32, a[3] as u32, a[2] as u32, a[1] as u32, a[0] as u32)
}
