#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(target_os = "android"))]
fn main() -> eframe::Result {
    kitty::run()
}

// No Android o programa é uma biblioteca, aberta pela MainActivity.
#[cfg(target_os = "android")]
fn main() {}
