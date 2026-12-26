//! Hardware-independent parts of Ferrite OS. These run in the kernel and are unit tested on the host.
#![cfg_attr(not(test), no_std)]
extern crate alloc;
pub mod calc;
pub mod crypto;
pub mod font;
pub mod html;
pub mod img;
pub mod tls;
pub mod x509;
