//! Small FFI boundary for AppKit file dragging.
#![cfg(target_os = "macos")]

use std::{ffi::CString, os::unix::ffi::OsStrExt, path::Path};

unsafe extern "C" {
    fn pdf_show_export(path: *const std::ffi::c_char, pixels: *const u8, w: usize, h: usize, dark: bool, zh: bool) -> bool;
}

pub fn show(path: &Path, preview: Option<&[u8]>, width: usize, height: usize, dark: bool, zh: bool) -> bool {
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else { return false };
    let pixels = preview.filter(|data| (1..=1024).contains(&width) && (1..=1024).contains(&height) && data.len() == width * height * 4);
    // SAFETY: AppKit checks the main thread before accessing UI state and copies
    // the NUL-terminated path and validated RGBA bytes before returning.
    unsafe { pdf_show_export(path.as_ptr(), pixels.map_or(std::ptr::null(), |p| p.as_ptr()), width, height, dark, zh) }
}

pub fn services() {
    unsafe extern "C" {fn pdf_services();}
    // SAFETY: the provider checks the main thread and registers only once.
    unsafe {pdf_services()}
}
