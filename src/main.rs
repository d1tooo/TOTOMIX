#![windows_subsystem = "windows"]
#[cfg(windows)]
mod audio;
#[cfg_attr(not(windows), allow(dead_code))]
mod drift;
#[cfg_attr(not(windows), allow(dead_code))]
mod dsp;
#[cfg(windows)]
mod sound;
#[cfg(windows)]
mod ui;

#[cfg(windows)]
fn main() -> eframe::Result {
    ui::run()
}

#[cfg(not(windows))]
fn main() {}
