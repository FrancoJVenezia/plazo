#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod anim;
mod app;
mod gdi;
mod layout;
mod model;
mod storage;
mod theme;

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

fn enable_dpi_awareness() {
    let user32: Vec<u16> = "user32.dll\0".encode_utf16().collect();
    unsafe {
        let hmod = GetModuleHandleW(user32.as_ptr());
        if !hmod.is_null() {
            if let Some(proc_addr) =
                GetProcAddress(hmod, b"SetProcessDpiAwarenessContext\0".as_ptr())
            {
                let f: extern "system" fn(isize) -> i32 = std::mem::transmute(proc_addr);
                // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = -4
                if f(-4isize) != 0 {
                    return;
                }
            }
            if let Some(proc_addr) = GetProcAddress(hmod, b"SetProcessDPIAware\0".as_ptr()) {
                let f: extern "system" fn() -> i32 = std::mem::transmute(proc_addr);
                f();
            }
        }
    }
}

fn main() {
    enable_dpi_awareness();
    let _gdiplus = gdi::GdiPlusGuard::init();
    app::run();
}
