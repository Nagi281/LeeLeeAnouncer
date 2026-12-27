#![allow(non_snake_case)]
#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

mod schedule;
#[cfg(windows)]
mod app;
#[cfg(windows)]
mod audio;

fn main() {
    #[cfg(windows)]
    unsafe {
        app::run()
    }
}
