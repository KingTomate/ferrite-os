//! Builds a UEFI-bootable ISO: a FAT16 system partition holding the kernel, wrapped in ISO 9660 with an El Torito entry.
use std::{env, fs, process::exit};

const SEC: usize = 512;

fn w16(b: &mut [u8], o: usize, v: u16) { b[o..o + 2].copy_from_slice(&v.to_le_bytes()) }
fn w32(b: &mut [u8], o: usize, v: u32) { b[o..o + 4].copy_from_slice(&v.to_le_bytes()) }
fn both16(b: &mut [u8], o: usize, v: u16) { w16(b, o, v); b[o + 2..o + 4].copy_from_slice(&v.to_be_bytes()) }
fn both32(b: &mut [u8], o: usize, v: u32) { w32(b, o, v); b[o + 4..o + 8].copy_from_slice(&v.to_be_bytes()) }

/// A FAT16 image containing /EFI/BOOT/BOOTX64.EFI.
fn fat16(file: &[u8]) -> Vec<u8> {
    let file_clusters = file.len().div_ceil(SEC);
    let clusters = (file_clusters + 64).max(4200); // FAT16 needs at least 4085 clusters
    let fat_secs = ((clusters + 2) * 2).div_ceil(SEC);
    let root_secs = 32;
    let data = 1 + 2 * fat_secs + root_secs;
    let total = (data + clusters).next_multiple_of(4);
    assert!(clusters < 65000, "kernel too large for the boot image");
    let mut d = vec![0u8; total * SEC];
    d[0..3].copy_from_slice(&[0xEB, 0x3C, 0x90]);
    d[3..11].copy_from_slice(b"FERRITE ");
    w16(&mut d, 11, SEC as u16);
    d[13] = 1;
    w16(&mut d, 14, 1);
    d[16] = 2;
    w16(&mut d, 17, 512);
    w16(&mut d, 19, if total < 65536 { total as u16 } else { 0 });
    d[21] = 0xF8;
    w16(&mut d, 22, fat_secs as u16);
    w16(&mut d, 24, 32);
    w16(&mut d, 26, 64);
    w32(&mut d, 32, if total < 65536 { 0 } else { total as u32 });
    d[36] = 0x80;
    d[38] = 0x29;
    w32(&mut d, 39, 0xFE22_17E0);
    d[43..54].copy_from_slice(b"FERRITE OS ");
    d[54..62].copy_from_slice(b"FAT16   ");
    d[510] = 0x55;
    d[511] = 0xAA;
    let mut fat = vec![0u16; fat_secs * SEC / 2];
    fat[0] = 0xFFF8;
    fat[1] = 0xFFFF;
    fat[2] = 0xFFFF;
    fat[3] = 0xFFFF;
    for i in 0..file_clusters {
        fat[4 + i] = if i + 1 == file_clusters { 0xFFFF } else { (5 + i) as u16 };
    }
    for copy in 0..2 {
        for (i, v) in fat.iter().enumerate() {
            w16(&mut d, (1 + copy * fat_secs) * SEC + i * 2, *v);
        }
    }
    let entry = |d: &mut [u8], at: usize, name: &[u8; 11], attr: u8, cluster: u16, size: u32| {
        d[at..at + 11].copy_from_slice(name);
        d[at + 11] = attr;
        w16(d, at + 24, 0x5C21);
        w16(d, at + 26, cluster);
        w32(d, at + 28, size);
    };
    let cl = |c: usize| (data + c - 2) * SEC;
    entry(&mut d, (1 + 2 * fat_secs) * SEC, b"EFI        ", 0x10, 2, 0);
    entry(&mut d, cl(2), b".          ", 0x10, 2, 0);
    entry(&mut d, cl(2) + 32, b"..         ", 0x10, 0, 0);
    entry(&mut d, cl(2) + 64, b"BOOT       ", 0x10, 3, 0);
    entry(&mut d, cl(3), b".          ", 0x10, 3, 0);
    entry(&mut d, cl(3) + 32, b"..         ", 0x10, 2, 0);
    entry(&mut d, cl(3) + 64, b"BOOTX64 EFI", 0x20, 4, file.len() as u32);
    d[cl(4)..cl(4) + file.len()].copy_from_slice(file);
    d
}

fn dir_record(name: &[u8], lba: u32, size: u32, dir: bool) -> Vec<u8> {
    let len = (33 + name.len()).next_multiple_of(2);
    let mut r = vec![0u8; len];
    r[0] = len as u8;
    both32(&mut r, 2, lba);
    both32(&mut r, 10, size);
    r[18..25].copy_from_slice(&[126, 12, 26, 12, 0, 0, 0]);
    r[25] = if dir { 2 } else { 0 };
    both16(&mut r, 28, 1);
    r[32] = name.len() as u8;
    r[33..33 + name.len()].copy_from_slice(name);
    r
}

fn iso(img: &[u8]) -> Vec<u8> {
    const S: usize = 2048;
    let img_lba = 23u32;
    let total = img_lba as usize + img.len().div_ceil(S);
    let mut o = vec![0u8; total * S];
    let v = &mut o[16 * S..17 * S];
    v[0] = 1;
    v[1..6].copy_from_slice(b"CD001");
    v[6] = 1;
    v[8..72].fill(b' ');
    v[40..50].copy_from_slice(b"FERRITE_OS");
    both32(v, 80, total as u32);
    both16(v, 120, 1);
    both16(v, 124, 1);
    both16(v, 128, S as u16);
    both32(v, 132, 10);
    w32(v, 140, 19);
    v[148..152].copy_from_slice(&20u32.to_be_bytes());
    v[156..190].copy_from_slice(&dir_record(&[0], 21, S as u32, true));
    v[190..813].fill(b' ');
    for at in [813, 830, 847, 864] {
        v[at..at + 16].fill(b'0');
    }
    v[881] = 1;
    let b = &mut o[17 * S..18 * S];
    b[1..6].copy_from_slice(b"CD001");
    b[6] = 1;
    b[7..30].copy_from_slice(b"EL TORITO SPECIFICATION");
    w32(b, 71, 22);
    let t = &mut o[18 * S..19 * S];
    t[0] = 255;
    t[1..6].copy_from_slice(b"CD001");
    t[6] = 1;
    o[19 * S..19 * S + 10].copy_from_slice(&[1, 0, 21, 0, 0, 0, 1, 0, 0, 0]);
    o[20 * S..20 * S + 10].copy_from_slice(&[1, 0, 0, 0, 0, 21, 0, 1, 0, 0]);
    let mut at = 21 * S;
    for r in [
        dir_record(&[0], 21, S as u32, true),
        dir_record(&[1], 21, S as u32, true),
        dir_record(b"EFIBOOT.IMG;1", img_lba, img.len() as u32, false),
    ] {
        o[at..at + r.len()].copy_from_slice(&r);
        at += r.len();
    }
    let c = &mut o[22 * S..23 * S];
    c[0] = 1;
    c[1] = 0xEF; // platform: UEFI
    c[4..14].copy_from_slice(b"FERRITE OS");
    c[30] = 0x55;
    c[31] = 0xAA;
    let sum = (0..16).fold(0u16, |s, i| s.wrapping_add(u16::from_le_bytes([c[i * 2], c[i * 2 + 1]])));
    w16(c, 28, 0u16.wrapping_sub(sum));
    c[32] = 0x88;
    w16(c, 38, (img.len() / SEC).min(65535) as u16);
    w32(c, 40, img_lba);
    o[img_lba as usize * S..img_lba as usize * S + img.len()].copy_from_slice(img);
    o
}

fn main() {
    let a: Vec<String> = env::args().collect();
    if a.len() != 3 {
        eprintln!("usage: mkiso <kernel.efi> <out.iso>");
        exit(2);
    }
    let k = fs::read(&a[1]).expect("read kernel");
    let out = iso(&fat16(&k));
    fs::write(&a[2], &out).expect("write iso");
    println!("{}: {} KB (kernel {} KB)", a[2], out.len() / 1024, k.len() / 1024);
}
