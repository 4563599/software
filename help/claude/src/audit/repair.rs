use super::{Config, Row, guard_task, proxy_repair};
use crate::{desktop::wide, diagnostics};
use std::{
    io::{self, Error},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{Foundation::*, System::Threading::*, UI::Shell::*},
    core::w,
};

use crate::desktop::system_directory as system;
const PS: &str = r"WindowsPowerShell\v1.0\powershell.exe";
const QUERY: &str = "$ErrorActionPreference='Stop'; $b=@(Get-NetAdapterBinding -ComponentID ms_tcpip6); [Console]::Write((@{total=$b.Count;enabled=@($b | Where-Object Enabled).Count} | ConvertTo-Json -Compress))";

#[derive(serde::Deserialize)]
pub(super) struct Bindings {
    total: usize,
    enabled: usize,
}

fn parse_bindings(data: &[u8]) -> io::Result<Bindings> {
    let counts: Bindings =
        serde_json::from_slice(data).map_err(|_| Error::other("IPv6 查询结果无效"))?;
    if counts.total == 0 || counts.enabled > counts.total {
        return Err(Error::other("未取得有效的网卡绑定，无法确认 IPv6 状态"));
    }
    Ok(counts)
}

pub(super) fn bindings() -> io::Result<Bindings> {
    let dir = system()?;
    let mut child = Command::new(dir.join(PS))
        .current_dir(dir)
        .args(["-NoProfile", "-NonInteractive", "-Command", QUERY])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    while child.try_wait()?.is_none() {
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::other("IPv6 网卡绑定查询超时"));
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        return Err(Error::other(
            "无法查询 ms_tcpip6 绑定，请检查 NetAdapter 模块和权限",
        ));
    }
    parse_bindings(&out.stdout)
}
pub(super) fn binding_row(count: io::Result<Bindings>) -> Row {
    match count {
        Ok(Bindings { total, enabled: 0 }) => Row::pass(format!("{total} 张网卡全部关闭")),
        Ok(Bindings { total, enabled }) => {
            Row::fail(format!("{total} 张网卡中 {enabled} 张仍开启"))
        }
        Err(e) => Row::fail(e.to_string()),
    }
}

pub struct Plan {
    count: usize,
    zone: Option<String>,
    cfg: Option<Box<Config>>,
}
impl Plan {
    pub fn inspect() -> io::Result<Self> {
        let cfg = Config::load()?;
        let mut plan = Self::new(bindings()?.enabled, &diagnostics::timezone(), &cfg.timezone)?;
        plan.cfg = Some(Box::new(cfg));
        Ok(plan)
    }
    fn new(count: usize, current: &str, target: &str) -> io::Result<Self> {
        // Only a Windows time-zone identifier can enter the administrator command.
        if target.is_empty()
            || target.len() > 90
            || !target
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b" .-+()".contains(&c))
        {
            return Err(Error::other("时区标识无效，未执行修复"));
        }
        Ok(Self {
            count,
            zone: (!current.eq_ignore_ascii_case(target)).then(|| target.into()),
            cfg: None,
        })
    }
    pub fn preview(&self) -> String {
        let mut msg = String::from("一键修复 · Windows 管理员授权\n\n• 清空 DNS 缓存");
        msg += &format!(
            "\n• 授权后重新查询 IPv6（目前 {} 张网卡启用）。若仍有启用项，将关闭默认可见网卡的 IPv6 绑定，包括未连接网卡。可能影响 VPN 或公司内网。",
            self.count
        );
        if let Some(zone) = &self.zone {
            msg += &format!("\n• 将系统时区改为 {zone}");
        }
        if self.cfg.as_ref().is_some_and(|c| c.mode == "clash-verge") {
            msg += "\n• 必要时启动或重启 Clash Verge，备份后修复可识别的置顶规则。重启可能短暂断网，已启用的网络守护可能结束 Claude。";
        }
        msg += "\n• 注册并启动缺少的后台守护任务。登录 Windows 后自动运行，关闭助手窗口后仍会在离线时关闭 Claude。";
        msg += "\n\n修复后自动进行完整环境检测，外部检测服务会看到出口 IP。不修改地区。仅在有权更改本机网络设置时继续。是否执行？";
        msg
    }
    fn script(&self) -> String {
        let mut script = String::from(
            r"$ErrorActionPreference='Stop'; $env:PSModulePath=$PSHOME+'\Modules'; try { ",
        );
        if let Some(zone) = &self.zone {
            script += &format!("Set-TimeZone -Id '{zone}'; ");
        }
        // Clash startup can create an adapter after the preview. Decide based on live bindings.
        script += "if (@(Get-NetAdapterBinding -ComponentID ms_tcpip6 | Where-Object Enabled).Count -gt 0) { Get-NetAdapterBinding -ComponentID ms_tcpip6 | Disable-NetAdapterBinding -Confirm:$false }; ";
        script += "Clear-DnsClientCache; exit 0 } catch { exit 1 }";
        script
    }
    pub fn apply(self) -> io::Result<(Row, String)> {
        let cfg = self
            .cfg
            .as_ref()
            .ok_or_else(|| Error::other("缺少修复配置"))?;
        let prepare = proxy_repair::prepare(cfg);
        let dir = system()?;
        let exe = wide(dir.join(PS));
        let cwd = wide(dir);
        let args = wide(format!(
            "-NoProfile -NonInteractive -Command \"{}\"",
            self.script()
        ));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: w!("runas"),
            lpFile: exe.as_ptr(),
            lpDirectory: cwd.as_ptr(),
            lpParameters: args.as_ptr(),
            nShow: 0,
            ..Default::default()
        };
        let mut code = 1;
        unsafe {
            if ShellExecuteExW(&mut info) == 0 {
                return Err(Error::last_os_error());
            }
            if info.hProcess.is_null() {
                return Err(Error::other("无法追踪授权操作，请复查系统设置"));
            }
            let done = WaitForSingleObject(info.hProcess, 120000) == WAIT_OBJECT_0
                && GetExitCodeProcess(info.hProcess, &mut code) != 0;
            CloseHandle(info.hProcess);
            if !done {
                return Err(Error::other("修复未确认完成，请勿重复操作，请稍后重新检测"));
            }
        }
        let row = binding_row(bindings());
        let zone = diagnostics::timezone();
        let success = code == 0
            && row.status == super::Status::Pass
            && self.zone.is_none_or(|z| z.eq_ignore_ascii_case(&zone));
        let (guard_ok, guard) = match guard_task::ensure() {
            Ok(msg) => (true, msg),
            Err(e) => (false, format!("后台守护未确认启用：{e}")),
        };
        let (proxy_ok, proxy) = if success {
            match proxy_repair::rules(cfg) {
                Ok(msg) => (true, msg),
                Err(e) => (false, format!("代理规则未修复：{e}")),
            }
        } else {
            (false, "系统修复未确认完成，未继续改写代理配置。".into())
        };
        let msg = format!(
            "{}\nIPv6：{}\n当前时区：{zone}\nDNS 缓存：{}\n\n{guard}\n{prepare}\n{proxy}\n\n接下来复查代理、TUN 和出口。",
            if success && proxy_ok && guard_ok {
                "修复步骤已执行"
            } else {
                "部分操作未完成，请复查网络设置"
            },
            row.detail,
            if code == 0 { "已清空" } else { "未确认" }
        );
        Ok((row, msg))
    }
}

#[cfg(test)]
mod tests {
    use super::super::Status;
    use super::*;
    #[test]
    fn binding_scope() {
        let closed = binding_row(parse_bindings(br#"{"total":6,"enabled":0}"#));
        assert_eq!(closed.status, Status::Pass);
        assert_eq!(closed.detail, "6 张网卡全部关闭");
        let open = binding_row(parse_bindings(br#"{"enabled":1,"total":3}"#));
        assert_eq!(open.status, Status::Fail);
        assert_eq!(open.detail, "3 张网卡中 1 张仍开启");
        assert!(parse_bindings(br#"{"total":0,"enabled":0}"#).is_err());
        assert!(parse_bindings(br#"{"total":2,"enabled":3}"#).is_err());
        assert!(parse_bindings(br#"{"total":2}"#).is_err());
        assert_eq!(binding_row(Err(Error::other("error"))).status, Status::Fail);
        assert!(!QUERY.contains("Status"));
        assert!(QUERY.contains("Get-NetAdapterBinding -ComponentID ms_tcpip6"));
    }
    #[test]
    fn plan_only() {
        let unchanged = Plan::new(0, "UTC", "UTC").unwrap().script();
        assert!(!unchanged.contains("Set-TimeZone"));
        assert!(unchanged.contains("Where-Object Enabled).Count -gt 0) { Get-NetAdapterBinding -ComponentID ms_tcpip6 | Disable-NetAdapterBinding"));
        assert!(unchanged.contains("Clear-DnsClientCache"));
        let changed = Plan::new(2, "UTC", "Eastern Standard Time")
            .unwrap()
            .script();
        assert!(changed.contains("Get-NetAdapterBinding -ComponentID ms_tcpip6 | Disable-NetAdapterBinding -Confirm:$false"));
        assert!(changed.contains("Set-TimeZone -Id 'Eastern Standard Time'"));
        assert!(Plan::new(1, "UTC", "x'; exit 0; '").is_err());
    }
}
