#![windows_subsystem = "windows"]

mod audit;
mod desktop;
mod diagnostics;
mod profiles;
mod switching;
mod ui;

fn main() -> std::process::ExitCode {
    if std::env::args_os().nth(1).as_deref()
        == Some(std::ffi::OsStr::new(audit::guard::BACKGROUND_ARG))
    {
        return match audit::guard::run_background() {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(_) => std::process::ExitCode::FAILURE,
        };
    }
    ui::run();
    std::process::ExitCode::SUCCESS
}
