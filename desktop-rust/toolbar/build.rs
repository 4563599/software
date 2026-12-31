use std::env;
use std::process::Command;

fn main() {
    for path in [
        "render.ps1",
        "../../desktop/codex-floating-button.ps1",
        "../../desktop/icons/codex-c-1024.png",
        "../../help/claude/assets/claude-assistant.png",
        "../../desktop/dev-tools/text.json",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let status = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "RemoteSigned",
            "-File",
            "render.ps1",
        ])
        .arg(env::var_os("OUT_DIR").unwrap())
        .status()
        .expect("Windows PowerShell is needed to render the original GDI+ artwork");
    assert!(status.success(), "Could not render toolbar assets");
}
