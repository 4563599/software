use super::{Config, NAMES, Report, Status, config};
use serde_json::json;
use std::{
    io::{self, Write},
    time::UNIX_EPOCH,
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

fn summary(r: &Report) -> serde_json::Value {
    let mut checks = serde_json::Map::new();
    for (key, row) in NAMES.iter().zip(&r.rows) {
        let status = match row.status {
            Status::Pass => "ok",
            Status::Fail => "fail",
            Status::Skip => "skip",
            Status::Warn => "warn",
            Status::Waiting => continue,
        };
        checks.insert((*key).to_owned(), json!(status));
    }
    json!({"checks":checks,"timestamp":r.finished.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d|d.as_secs())})
}
pub fn log(cfg: &Config, r: &Report) -> io::Result<()> {
    config::save(&cfg.data, "recent-status.json", &summary(r))
}
pub fn export(cfg: &Config, r: &Report) -> io::Result<String> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut bytes);
    for (name, data) in [
        (
            "environment.json",
            json!({"schema_version":1,"platform":"Windows","app_version":env!("CARGO_PKG_VERSION")}),
        ),
        ("recent-status.json", summary(r)),
        ("checks.json", json!(cfg.selection())),
    ] {
        zip.start_file(
            name,
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )?;
        zip.write_all(&serde_json::to_vec(&data)?)?;
    }
    zip.finish()?;
    if !cfg.data.exists() {
        std::fs::create_dir(&cfg.data)?;
    }
    crate::desktop::validate_parent(&cfg.data)?;
    let mut file = tempfile::Builder::new()
        .prefix("diagnostics-")
        .suffix(".zip")
        .tempfile_in(&cfg.data)?;
    file.write_all(bytes.get_ref())?;
    file.as_file().sync_all()?;
    let (_, path) = file.keep().map_err(|e| e.error)?;
    Ok(format!(
        "已导出本次检测状态及开关设置。未包含账号、IP、密钥或原始日志。\n\n{}",
        path.display()
    ))
}

pub fn cli() -> String {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let cli = std::env::split_paths(&path)
        .filter(|p| p.is_absolute() && !p.to_string_lossy().starts_with("\\\\"))
        .find_map(|p| {
            ["claude.exe", "claude.cmd", "claude.ps1", "claude.bat"]
                .into_iter()
                .map(|n| p.join(n))
                .find(|f| f.is_file())
        });
    match cli {
        None => "本地 PATH 中未发现 Claude Code 命令。".into(),
        Some(p) => {
            let name = p.to_string_lossy().to_lowercase();
            let method = if name.contains("npm") || name.contains("bun") {
                "npm / bun"
            } else if name.contains(".local") || name.contains(".claude") {
                "本地安装"
            } else {
                "未识别"
            };
            format!(
                "命令位置：{}\n\n安装方式：{method}\n未启动 Claude 或调用 npm。",
                p.display()
            )
        }
    }
}
pub fn device() -> String {
    use windows_sys::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};
    let mut display = DISPLAY_DEVICEW {
        cb: size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    unsafe {
        let gpu = if EnumDisplayDevicesW(std::ptr::null(), 0, &mut display, 0) != 0 {
            let name = String::from_utf16_lossy(&display.DeviceString);
            name.trim_end_matches('\0').to_owned()
        } else {
            "未知".into()
        };
        format!(
            "显示设备：{gpu}\n主屏尺寸：{} × {}\n显示器数量：{}\n系统地区：{}\n系统时区：{}",
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN),
            GetSystemMetrics(SM_CMONITORS),
            crate::diagnostics::locale(),
            crate::diagnostics::timezone()
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sanitized_archive() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::parse(
            "",
            r#"{"ipReputation":{"key":"secret-example","url":"https://example.org"}}"#,
            dir.path().to_owned(),
        )
        .unwrap();
        let mut r = Report::default();
        r.rows[0] = super::super::Row::fail("sensitive-example");
        let result = export(&cfg, &r).unwrap();
        let bytes = std::fs::read(result.lines().last().unwrap()).unwrap();
        let content = String::from_utf8_lossy(&bytes);
        assert!(!content.contains("example"));
        assert!(content.contains("fail"));
        let archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        assert_eq!(archive.len(), 3);
    }
}
