//! Memory: a coalescing page allocator with a small-object allocator on top.
use core::alloc::{GlobalAlloc, Layout};
use core::arch::asm;
use core::ptr::null_mut;

const PAGE: usize = 4096;
struct Run { len: usize, next: *mut Run } // len in bytes, list sorted by address
struct Heap { runs: *mut Run, bins: [*mut usize; 8], total: usize, used: usize, live: usize }
static mut HEAP: Heap = Heap { runs: null_mut(), bins: [null_mut(); 8], total: 0, used: 0, live: 0 };

struct Alloc;
#[global_allocator]
static ALLOC: Alloc = Alloc;

/// Interrupt handlers never allocate, and there is one CPU, so no lock is needed.
unsafe fn heap() -> &'static mut Heap { &mut *(&raw mut HEAP) }

pub unsafe fn add_region(start: u64, end: u64) {
    let s = (start as usize).next_multiple_of(PAGE);
    let e = end as usize & !(PAGE - 1);
    if e > s + PAGE {
        heap().total += e - s;
        heap().used += e - s;
        free_pages(s as *mut u8, (e - s) / PAGE);
    }
}

pub fn alloc_pages(n: usize) -> *mut u8 {
    unsafe {
        let need = n * PAGE;
        let mut link = &raw mut heap().runs;
        while !(*link).is_null() {
            let r = *link;
            if (*r).len >= need {
                heap().used += need;
                (*r).len -= need;
                let at = r as usize + (*r).len; // take from the end
                if (*r).len == 0 { *link = (*r).next }
                return at as *mut u8;
            }
            link = &raw mut (*r).next;
        }
        null_mut()
    }
}

pub fn free_pages(p: *mut u8, n: usize) {
    unsafe {
        let len = n * PAGE;
        heap().used -= len;
        let (mut prev, mut next) = (null_mut::<Run>(), heap().runs);
        while !next.is_null() && (next as usize) < p as usize { prev = next; next = (*next).next }
        let r = p as *mut Run;
        *r = Run { len, next };
        if !next.is_null() && r as usize + len == next as usize { (*r).len += (*next).len; (*r).next = (*next).next }
        if prev.is_null() { heap().runs = r }
        else if prev as usize + (*prev).len == r as usize { (*prev).len += (*r).len; (*prev).next = (*r).next }
        else { (*prev).next = r }
    }
}

fn bin(l: &Layout) -> Option<usize> {
    let s = l.size().max(l.align()).max(16);
    if s > 2048 { None } else { Some(s.next_power_of_two().trailing_zeros() as usize - 4) }
}

unsafe impl GlobalAlloc for Alloc {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        heap().live += l.size();
        let Some(b) = bin(&l) else { return alloc_pages(l.size().div_ceil(PAGE)) };
        let h = heap();
        if h.bins[b].is_null() {
            let p = alloc_pages(4);
            if p.is_null() { return p }
            let size = 16 << b;
            for o in (0..4 * PAGE).step_by(size) {
                let c = p.add(o) as *mut usize;
                *c = h.bins[b] as usize;
                h.bins[b] = c;
            }
        }
        let c = h.bins[b];
        h.bins[b] = *c as *mut usize;
        c as *mut u8
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        heap().live -= l.size();
        match bin(&l) {
            None => free_pages(p, l.size().div_ceil(PAGE)),
            Some(b) => { let c = p as *mut usize; *c = heap().bins[b] as usize; heap().bins[b] = c }
        }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        let new = Layout::from_size_align_unchecked(size, l.align());
        match (bin(&l), bin(&new)) {
            (Some(a), Some(b)) if a == b => { heap().live = heap().live + size - l.size(); return p }
            (None, None) if l.size().div_ceil(PAGE) == size.div_ceil(PAGE) => { heap().live = heap().live + size - l.size(); return p }
            _ => {}
        }
        let q = self.alloc(new);
        if !q.is_null() { copy(q, p, l.size().min(size)); self.dealloc(p, l) }
        q
    }
}

#[inline]
pub unsafe fn copy(d: *mut u8, s: *const u8, n: usize) {
    asm!("rep movsb", inout("rdi") d => _, inout("rsi") s => _, inout("rcx") n => _, options(nostack, preserves_flags))
}

/// (bytes in use, bytes the kernel manages)
pub fn usage() -> (usize, usize) { unsafe { (heap().used, heap().total) } }
/// Bytes currently allocated by code.
pub fn live() -> usize { unsafe { heap().live } }
