use super::{Config, guard, local};
use crate::{desktop, diagnostics};
use serde_yaml_ng::Value;
use std::{
    fs::File,
    io::{self, Error, Read, Write},
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_RoamingAppData,
};

const CLASH_DIR: &str = "io.github.clash-verge-rev.clash-verge-rev";
const BEGIN: &str = "// >>> claude-switcher managed rules >>>";
const END: &str = "// <<< claude-switcher managed rules <<<";
const MAX: u64 = 2_000_000;

fn clash_name(name: &str) -> bool {
    matches!(name, "clash-verge.exe" | "clash verge.exe")
}

fn program() -> io::Result<PathBuf> {
    let mut matches = Vec::new();
    for (id, suffix) in [
        (&FOLDERID_LocalAppData, "Programs"),
        (&FOLDERID_ProgramFiles, ""),
        (&FOLDERID_ProgramFilesX86, ""),
    ] {
        let Ok(base) = desktop::folder(id) else {
            continue;
        };
        for name in ["Clash Verge", "Clash Verge Rev", "clash-verge"] {
            let dir = base.join(suffix).join(name);
            if !desktop::directory(&dir)? {
                continue;
            }
            desktop::validate_parent(&dir)?;
            for exe in ["clash-verge.exe", "Clash Verge.exe"] {
                let path = dir.join(exe);
                if desktop::metadata(&path)?.is_some_and(|m| m.is_file())
                    && !matches.contains(&path)
                {
                    matches.push(path);
                }
            }
        }
    }
    match matches.as_slice() {
        [exe] => Ok(exe.clone()),
        [] => Err(Error::other(
            "未找到标准安装目录中的 Clash Verge，请手动启动",
        )),
        _ => Err(Error::other("存在多套 Clash Verge，无法确定要重启哪套")),
    }
}

fn launch(exe: &Path) -> io::Result<()> {
    Command::new(exe)
        .current_dir(exe.parent().unwrap())
        .spawn()?;
    Ok(())
}

fn restart(exe: &Path) -> io::Result<()> {
    let expected = exe.to_string_lossy().to_ascii_lowercase();
    let (targets, failed) =
        guard::matching_processes(clash_name, |_, path| path == expected, clash_name)?;
    if failed > 0 {
        return Err(Error::other("无法确认 Clash Verge 进程权限，已跳过重启"));
    }
    guard::quit_processes(&targets, Duration::from_secs(3))?;
    if desktop::process_exists(clash_name)? {
        return Err(Error::other("仍有 Clash Verge 在运行，请手动重启"));
    }
    launch(exe)
}

fn wait(secs: u64, mut ready: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if ready() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        thread::sleep(Duration::from_secs(1));
    }
}

fn path_up(cfg: &Config) -> bool {
    local::core_online(&cfg.mode) && diagnostics::interfaces().is_some_and(|a| a.tun)
}

pub(super) fn prepare(cfg: &Config) -> String {
    let mut attempted = false;
    if cfg.mode == "clash-verge"
        && !local::core_online(&cfg.mode)
        && let Err(e) = (|| {
            if desktop::process_exists(clash_name)? {
                return Ok(());
            }
            launch(&program()?)?;
            attempted = true;
            Ok::<_, io::Error>(())
        })()
    {
        return format!("代理启动未完成：{e}");
    }
    let online = if cfg.mode == "clash-verge" {
        wait(40, || path_up(cfg))
    } else {
        path_up(cfg)
    };
    if online {
        if attempted {
            "代理已启动，TUN 在线".into()
        } else {
            "代理与 TUN 在线".into()
        }
    } else {
        "代理或 TUN 未就绪，请检查客户端。".into()
    }
}

fn pinned_text(group: &str) -> io::Result<Vec<String>> {
    if group.trim().is_empty() || group.chars().any(|c| c == ',' || c.is_control()) {
        return Err(Error::other("代理组无效，未修改规则"));
    }
    Ok(local::DOMAINS
        .iter()
        .map(|d| format!("DOMAIN-SUFFIX,{d},{group}"))
        .chain(local::PORTS.iter().map(|p| format!("DST-PORT,{p},{group}")))
        .collect())
}

fn script(before: Option<&str>, items: &[String]) -> io::Result<String> {
    let list = serde_json::to_string(items)?;
    let block = format!(
        "{BEGIN}\n  const pinnedRules = {list};\n  config.rules = pinnedRules.concat((config.rules || []).filter(r => !pinnedRules.includes(r)));\n{END}"
    );
    let Some(old) = before else {
        return Ok(format!(
            "function main(config) {{\n{block}\n  return config;\n}}\n"
        ));
    };
    if let (Some(a), Some(b)) = (old.find(BEGIN), old.find(END))
        && a < b
        && old.matches(BEGIN).count() == 1
        && old.matches(END).count() == 1
        && old[..a].contains("function main(")
    {
        return Ok(format!("{}{block}{}", &old[..a], &old[b + END.len()..]));
    }
    let compact: String = old.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    if matches!(
        compact.as_str(),
        "functionmain(config){returnconfig;}" | "functionmain(config,profileName){returnconfig;}"
    ) {
        let brace = old.find('{').unwrap() + 1;
        return Ok(format!("{}\n{block}\n{}", &old[..brace], &old[brace..]));
    }
    // Don't splice arbitrary user JavaScript. A managed block can be replaced safely.
    Err(Error::other(
        "已有自定义 Script.js，未覆盖；请在 Clash Verge 手动合并规则",
    ))
}

fn legacy(before: &str, items: &[String]) -> io::Result<Option<String>> {
    let mut doc: Value = serde_yaml_ng::from_str(before)
        .map_err(|_| Error::other("Merge.yaml 结构不明确，未覆盖原文件"))?;
    let Some(map) = doc.as_mapping_mut() else {
        return Ok(None);
    };
    let key = Value::String("prepend-rules".into());
    let Some(rows) = map.get_mut(&key).and_then(Value::as_sequence_mut) else {
        return Ok(None);
    };
    let count = rows.len();
    rows.retain(|row| {
        !row.as_str()
            .is_some_and(|rule| items.iter().any(|x| x == rule))
    });
    if rows.len() == count {
        return Ok(None);
    }
    if rows.is_empty() {
        map.remove(&key);
    }
    serde_yaml_ng::to_string(&doc)
        .map(Some)
        .map_err(Error::other)
}

fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    desktop::validate_parent(path.parent().unwrap())?;
    let Some(meta) = desktop::metadata(path)? else {
        return Ok(None);
    };
    if !meta.is_file() || meta.len() > MAX {
        return Err(Error::other("代理文件过大或不是普通文件"));
    }
    let mut data = Vec::new();
    File::open(path)?.take(MAX + 1).read_to_end(&mut data)?;
    if data.len() as u64 > MAX {
        return Err(Error::other("代理文件过大"));
    }
    Ok(Some(data))
}

fn utf8(bytes: Option<&[u8]>) -> io::Result<Option<&str>> {
    bytes
        .map(|v| {
            std::str::from_utf8(v)
                .map(|s| s.trim_start_matches('\u{feff}'))
                .map_err(Error::other)
        })
        .transpose()
}

struct Change {
    file: PathBuf,
    before: Option<Vec<u8>>,
    after: Vec<u8>,
}
impl Change {
    fn replace(&self, previous: Option<&[u8]>, next: Option<&[u8]>) -> io::Result<()> {
        if read(&self.file)?.as_deref() != previous {
            return Err(Error::other("代理文件被其他程序修改，未覆盖"));
        }
        if let Some(contents) = next {
            let mut out = tempfile::NamedTempFile::new_in(self.file.parent().unwrap())?;
            out.write_all(contents)?;
            out.as_file().sync_all()?;
            if previous.is_none() {
                out.persist_noclobber(&self.file).map_err(|e| e.error)?;
            } else {
                out.persist(&self.file).map_err(|e| e.error)?;
            }
        } else {
            std::fs::remove_file(&self.file)?;
        }
        Ok(())
    }
    fn apply(&self) -> io::Result<()> {
        if let Some(before) = &self.before {
            let name = self.file.file_name().unwrap_or_default().to_string_lossy();
            let mut backup = tempfile::Builder::new()
                .prefix(&format!("{name}.claude-help-"))
                .suffix(".bak")
                .tempfile_in(self.file.parent().unwrap())?;
            backup.write_all(before)?;
            backup.as_file().sync_all()?;
            backup.keep().map_err(|e| e.error)?;
        }
        self.replace(self.before.as_deref(), Some(&self.after))
    }
    fn rollback(&self) -> io::Result<()> {
        self.replace(Some(&self.after), self.before.as_deref())
    }
}

fn already_pinned(rules: Option<&serde_json::Value>) -> bool {
    rules
        .and_then(|v| v["rules"].as_array())
        .is_some_and(|rows| local::pinned(rows))
}

pub(super) fn rules(cfg: &Config) -> io::Result<String> {
    if cfg.mode != "clash-verge" {
        return Ok("当前不是 Clash Verge，未自动修改代理规则。".into());
    }
    let (mode, active, _) = local::rules_snapshot(&cfg.mode, true);
    if !matches!(mode.as_str(), "rule" | "global" | "direct") {
        return Ok("无法确认 Clash Verge 内核运行模式，未修改规则。".into());
    }
    let roots: Vec<_> = [&FOLDERID_RoamingAppData, &FOLDERID_LocalAppData]
        .into_iter()
        .filter_map(|id| desktop::folder(id).ok())
        .map(|p| p.join(CLASH_DIR))
        .filter(|p| p.is_dir())
        .collect();
    let [root] = roots.as_slice() else {
        return Err(Error::other(
            "无法唯一确定 Clash Verge 配置目录，未修改规则",
        ));
    };
    let profiles = root.join("profiles");
    let items = pinned_text(&cfg.proxy_group)?;
    let merge = profiles.join("Merge.yaml");
    let mut changes = Vec::new();
    let before = read(&merge)?;
    if let Some(text) = utf8(before.as_deref())?
        && let Some(after) = legacy(text, &items)?
    {
        changes.push(Change {
            file: merge,
            before,
            after: after.into_bytes(),
        });
    }
    if mode == "rule" {
        let file = profiles.join("Script.js");
        let before = read(&file)?;
        let after = script(utf8(before.as_deref())?, &items)?.into_bytes();
        if before.as_deref() != Some(after.as_slice()) {
            changes.push(Change {
                file,
                before,
                after,
            });
        }
    }
    if changes.is_empty() && (mode != "rule" || already_pinned(active.as_ref())) {
        return Ok(if mode == "rule" {
            "置顶规则已生效，无需重启".into()
        } else {
            format!("{mode} 模式不需要置顶规则，无需重启")
        });
    }
    let exe = program()?;
    let mut applied = 0;
    let mut attempted_restart = false;
    let result = (|| {
        for change in &changes {
            change.apply()?;
            applied += 1;
        }
        attempted_restart = true;
        restart(&exe)?;
        if mode == "rule"
            && !wait(40, || {
                let (new_mode, rules, _) = local::rules_snapshot(&cfg.mode, true);
                new_mode == "rule" && already_pinned(rules.as_ref())
            })
        {
            return Err(Error::other("重启后未能验证置顶规则"));
        }
        if mode != "direct" && !wait(20, || path_up(cfg)) {
            return Err(Error::other("重启后代理或 TUN 未恢复"));
        }
        Ok(())
    })();
    if let Err(e) = result {
        let mut rollback_failed = false;
        for change in changes[..applied].iter().rev() {
            rollback_failed |= change.rollback().is_err();
        }
        if !rollback_failed && attempted_restart && applied > 0 {
            rollback_failed = restart(&exe).is_err();
        }
        return Err(Error::other(format!(
            "{e}。{}",
            if rollback_failed {
                "回滚未完成，请检查配置目录中的 .bak 文件"
            } else {
                "未保留本次代理配置变更"
            }
        )));
    }
    Ok(if mode == "rule" {
        "Clash Verge 已重启，置顶规则已验证".into()
    } else {
        format!("{mode} 模式：已清理旧规则并重启代理")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_script_preserves_surrounding_content() {
        let items = pinned_text("GLOBAL").unwrap();
        assert_eq!(items.len(), 16);
        assert!(pinned_text("fake,REJECT").is_err());
        let initial = script(None, &items).unwrap();
        assert!(initial.contains("claude.ai"));
        assert_eq!(script(Some(&initial), &items).unwrap(), initial);
        let stub = script(
            Some("function main(config, profileName) { return config; }"),
            &items,
        )
        .unwrap();
        assert!(stub.contains(BEGIN));
        assert!(stub.contains("return config;"));
        assert!(
            script(
                Some("function main(config) { alter(config); return config; }"),
                &items
            )
            .is_err()
        );
    }

    #[test]
    fn legacy_retains_unrelated_rules_and_data() {
        let before = "prepend-rules:\n  - DOMAIN-SUFFIX,claude.ai,GLOBAL\n  - DOMAIN-SUFFIX,example.org,DIRECT\nmode: rule\n";
        let after = legacy(before, &pinned_text("GLOBAL").unwrap())
            .unwrap()
            .unwrap();
        assert!(!after.contains("claude.ai"));
        assert!(after.contains("example.org"));
        assert!(after.contains("mode: rule"));
        assert!(
            legacy(&after, &pinned_text("GLOBAL").unwrap())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn atomic_repair_can_rollback_without_overwriting_external_edits() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Script.js");
        std::fs::write(&file, b"original").unwrap();
        let c = Change {
            file,
            before: Some(b"original".to_vec()),
            after: b"repaired".to_vec(),
        };
        c.apply().unwrap();
        c.rollback().unwrap();
        assert_eq!(std::fs::read(&c.file).unwrap(), b"original");
        c.apply().unwrap();
        std::fs::write(&c.file, b"user change").unwrap();
        assert!(c.rollback().is_err());
        assert_eq!(std::fs::read(&c.file).unwrap(), b"user change");
    }
}
