#![windows_subsystem = "windows"]

mod actions;
mod app;
mod art;
mod guard;
mod hotkeys;
mod programs;
mod recent;
mod settings;
mod studio;
mod toolbar;
mod update;
mod upgrade;

fn main() {
    if studio::run_elevated_if_requested() {
        return;
    }
    let mode = std::env::args().nth(1).unwrap_or_default();
    if let Err(error) = app::run(&mode) {
        if mode.is_empty() {
            app::message("桌面小工具", &error);
        } else {
            eprintln!("{error}");
        }
        std::process::exit(1);
    }
}
