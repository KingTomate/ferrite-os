# Ferrite OS

A small desktop operating system written from scratch in Rust. It has its own boot code, kernel, drivers, window manager, network stack, TLS and web browser. It is not based on Linux or any other system, and it uses no third-party crates.

![Desktop with Start menu](docs/start.png)

![Browser](docs/browser.png)

Measured in VirtualBox 7.2 with one CPU at 1280x800:

| | |
|---|---|
| Memory in use on the desktop | about 9.4 MB |
| Kernel start to desktop | about 0.1 s |
| VM power-on to desktop, including firmware | about 2 s |
| Smallest VM memory setting that boots | 80 MB (the firmware needs most of it; 128 MB recommended) |
| ISO size | 2.2 MB |

## Run it in VirtualBox

1. Download `ferrite-os-virtualbox.zip` from the [latest release](https://github.com/KingTomate/ferrite-os/releases/latest) and extract it.
2. Double-click `setup-virtualbox.cmd`. It creates a virtual machine named "Ferrite OS" and starts it.

To set it up by hand, create a machine of type "Other/Unknown (64-bit)" with **EFI enabled**, 128 MB of memory, a PS/2 mouse, an Intel PRO/1000 MT Desktop network card (NAT) and a small hard disk on the **IDE** controller, then insert `ferrite-os.iso`.

Files are saved on the virtual disk. Before using a disk for the first time, Ferrite OS checks its first 32 KB and leaves the disk alone if anything is stored there.

## What's in it

- **Desktop:** Start menu with search, taskbar, window snapping, Alt+Tab, right-click menus, notifications, calendar, lock screen, dark and light themes, wallpapers. The resolution follows the VirtualBox window.
- **Apps:** Files (with Recycle Bin), Browser, Notepad, Terminal, Calculator, Paint, Photos, Task Manager, Settings, Minesweeper, Snake.
- **Browser:** HTML, a useful part of CSS, PNG and JPEG images, links, search forms, HTTPS with TLS 1.3 and certificate checks.

Useful keys: `Win` Start, `Win+E` Files, `Win+D` show desktop, `Win+Left/Right` snap, `Alt+Tab`, `Alt+F4`, `Ctrl+Shift+Esc` Task Manager.

## What it can't do

- It doesn't run Windows or Linux programs.
- The browser has no JavaScript, video or logins, so many modern sites look plain or don't work. Sites without TLS 1.3 don't load.
- There is no sound, no user accounts and no USB support.
- Apps are part of the kernel and are not isolated from each other. Don't keep important data in it.
- The TLS code is new and has not been audited. Don't enter passwords.
- It has only been tested in VirtualBox, not on real hardware.

## Build

You need Windows, [Rust](https://rustup.rs) and the UEFI target:

```powershell
rustup target add x86_64-unknown-uefi
.\scripts\build.ps1
.\scripts\create-vm.ps1 -Start
```

Run the tests with `cargo test -p ferrite-core`.

| Folder | Contents |
|---|---|
| `kernel` | Boot code, memory, drivers, file system, network, window manager, apps |
| `core` | Hardware-independent parts with tests: font, HTML, images, cryptography, TLS, certificates |
| `mkiso` | Builds the bootable ISO |
| `scripts` | Build and VirtualBox setup |

## License

[MIT](LICENSE)
