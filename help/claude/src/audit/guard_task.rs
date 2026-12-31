use super::{Row, guard::BACKGROUND_ARG};
use crate::desktop;
use std::{
    io::{self, Error},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::VARIANT_BOOL,
        System::{Com::*, TaskScheduler::*, Variant::VARIANT},
    },
    core::{BSTR, Interface, PCWSTR},
};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, LocalFree},
    Security::{
        Authorization::ConvertSidToStringSidW, GetTokenInformation, LookupAccountNameW, PSID,
        TOKEN_QUERY, TOKEN_USER, TokenUser,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

const TASK_PREFIX: &str = "ClaudeHelp.NetworkGuard.";
const DESCRIPTION: &str =
    "claude 助手网络守护：登录后检查代理与 TUN；离线时关闭当前用户的 Claude。";
const NO_TASK: u32 = 0x80070000 | ERROR_FILE_NOT_FOUND;

pub(super) fn current_sid() -> io::Result<String> {
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(Error::last_os_error());
        }
        let token = OwnedHandle::from_raw_handle(token);
        let mut required = 0;
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            null_mut(),
            0,
            &mut required,
        );
        if !(size_of::<TOKEN_USER>() as u32..=4096).contains(&required) {
            return Err(Error::last_os_error());
        }
        let mut data = vec![0u64; (required as usize).div_ceil(8)];
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            data.as_mut_ptr().cast(),
            required,
            &mut required,
        ) == 0
        {
            return Err(Error::last_os_error());
        }
        let user = &*data.as_ptr().cast::<TOKEN_USER>();
        sid_text(user.User.Sid)
    }
}

unsafe fn sid_text(raw: PSID) -> io::Result<String> {
    let mut sid = null_mut();
    unsafe {
        if ConvertSidToStringSidW(raw, &mut sid) == 0 {
            return Err(Error::last_os_error());
        }
        let value = PCWSTR(sid).to_string().map_err(Error::other);
        LocalFree(sid.cast());
        value
    }
}

fn same_account(name: &BSTR, expected_sid: &str) -> bool {
    let name = name.to_string();
    if name.eq_ignore_ascii_case(expected_sid) {
        return true;
    }
    if name.is_empty() || name.contains('\0') {
        return false;
    }
    let account = desktop::wide(name);
    let mut sid_len = 0;
    let mut domain_len = 0;
    let mut kind = 0;
    unsafe {
        LookupAccountNameW(
            null(),
            account.as_ptr(),
            null_mut(),
            &mut sid_len,
            null_mut(),
            &mut domain_len,
            &mut kind,
        );
        if sid_len == 0 || sid_len > 4096 || domain_len > 4096 {
            return false;
        }
        let mut sid = vec![0u64; (sid_len as usize).div_ceil(8)];
        let mut domain = vec![0u16; domain_len as usize];
        LookupAccountNameW(
            null(),
            account.as_ptr(),
            sid.as_mut_ptr().cast(),
            &mut sid_len,
            domain.as_mut_ptr(),
            &mut domain_len,
            &mut kind,
        ) != 0
            && sid_text(sid.as_mut_ptr().cast())
                .is_ok_and(|value| value.eq_ignore_ascii_case(expected_sid))
    }
}

struct Com;
impl Com {
    fn init() -> io::Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .map_err(Error::other)?;
        }
        Ok(Self)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

struct Scheduler {
    service: ITaskService,
    root: ITaskFolder,
    _com: Com,
}
impl Scheduler {
    fn connect() -> io::Result<Self> {
        let _com = Com::init()?;
        let (service, root) = (|| unsafe {
            let service: ITaskService =
                CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            let empty = VARIANT::default();
            service.Connect(&empty, &empty, &empty, &empty)?;
            let root = service.GetFolder(&BSTR::from("\\"))?;
            Ok::<_, windows::core::Error>((service, root))
        })()
        .map_err(Error::other)?;
        Ok(Self {
            service,
            root,
            _com,
        })
    }
    fn find(&self, name: &BSTR) -> io::Result<Option<IRegisteredTask>> {
        match unsafe { self.root.GetTask(name) } {
            Ok(task) => Ok(Some(task)),
            Err(e) if e.code().0 as u32 == NO_TASK => Ok(None),
            Err(e) => Err(Error::other(e)),
        }
    }
}

struct Spec {
    sid: String,
    exe: PathBuf,
}
impl Spec {
    fn current() -> io::Result<Self> {
        let exe = std::env::current_exe()?;
        let dir = exe
            .parent()
            .ok_or_else(|| Error::other("无法定位助手目录"))?;
        desktop::validate_parent(dir)?;
        if !desktop::metadata(&exe)?.is_some_and(|m| m.is_file()) {
            return Err(Error::other("助手程序路径无效"));
        }
        Ok(Self {
            sid: current_sid()?,
            exe,
        })
    }
    fn name(&self) -> BSTR {
        BSTR::from(format!("{TASK_PREFIX}{}", self.sid))
    }
    fn definition(&self, scheduler: &Scheduler) -> io::Result<ITaskDefinition> {
        let exe = self
            .exe
            .to_str()
            .ok_or_else(|| Error::other("助手路径无法用于计划任务"))?;
        let folder = self
            .exe
            .parent()
            .and_then(Path::to_str)
            .ok_or_else(|| Error::other("任务工作目录无效"))?;
        let sid = BSTR::from(self.sid.as_str());
        (|| unsafe {
            let def = scheduler.service.NewTask(0)?;
            def.RegistrationInfo()?
                .SetDescription(&BSTR::from(DESCRIPTION))?;
            let principal = def.Principal()?;
            principal.SetUserId(&sid)?;
            principal.SetLogonType(TASK_LOGON_INTERACTIVE_TOKEN)?;
            principal.SetRunLevel(TASK_RUNLEVEL_LUA)?;
            let trigger: ILogonTrigger = def.Triggers()?.Create(TASK_TRIGGER_LOGON)?.cast()?;
            trigger.SetUserId(&sid)?;
            trigger.SetEnabled(VARIANT_BOOL(-1))?;
            let action: IExecAction = def.Actions()?.Create(TASK_ACTION_EXEC)?.cast()?;
            action.SetPath(&BSTR::from(exe))?;
            action.SetArguments(&BSTR::from(BACKGROUND_ARG))?;
            action.SetWorkingDirectory(&BSTR::from(folder))?;
            let settings = def.Settings()?;
            settings.SetEnabled(VARIANT_BOOL(-1))?;
            settings.SetHidden(VARIANT_BOOL(0))?;
            settings.SetExecutionTimeLimit(&BSTR::from("PT0S"))?;
            settings.SetDisallowStartIfOnBatteries(VARIANT_BOOL(0))?;
            settings.SetStopIfGoingOnBatteries(VARIANT_BOOL(0))?;
            settings.SetMultipleInstances(TASK_INSTANCES_IGNORE_NEW)?;
            settings.SetRestartInterval(&BSTR::from("PT1M"))?;
            settings.SetRestartCount(3)?;
            Ok::<_, windows::core::Error>(def)
        })()
        .map_err(Error::other)
    }
    fn matches(&self, def: &ITaskDefinition) -> io::Result<bool> {
        (|| unsafe {
            let principal = def.Principal()?;
            let mut user = BSTR::new();
            let mut logon = TASK_LOGON_TYPE::default();
            let mut level = TASK_RUNLEVEL_TYPE::default();
            principal.UserId(&mut user)?;
            principal.LogonType(&mut logon)?;
            principal.RunLevel(&mut level)?;
            let triggers = def.Triggers()?;
            let actions = def.Actions()?;
            let mut action_count = 0;
            let mut trigger_count = 0;
            actions.Count(&mut action_count)?;
            triggers.Count(&mut trigger_count)?;
            if action_count != 1
                || trigger_count != 1
                || logon != TASK_LOGON_INTERACTIVE_TOKEN
                || level != TASK_RUNLEVEL_LUA
                || !same_account(&user, &self.sid)
            {
                return Ok::<_, windows::core::Error>(false);
            }
            let trigger: ILogonTrigger = triggers.get_Item(1)?.cast()?;
            let action: IExecAction = actions.get_Item(1)?.cast()?;
            let mut owner = BSTR::new();
            let mut path = BSTR::new();
            let mut args = BSTR::new();
            let mut enabled = VARIANT_BOOL::default();
            trigger.UserId(&mut owner)?;
            trigger.Enabled(&mut enabled)?;
            action.Path(&mut path)?;
            action.Arguments(&mut args)?;
            Ok(same_account(&owner, &self.sid)
                && enabled.0 != 0
                && path
                    .to_string()
                    .eq_ignore_ascii_case(&self.exe.to_string_lossy())
                && args.to_string() == BACKGROUND_ARG)
        })()
        .map_err(Error::other)
    }
}

fn owned(spec: &Spec, task: &IRegisteredTask) -> io::Result<()> {
    let def = unsafe { task.Definition() }.map_err(Error::other)?;
    if spec.matches(&def)? {
        Ok(())
    } else {
        Err(Error::other(
            "已有任务与当前助手路径或登录配置不一致，未覆盖",
        ))
    }
}

pub(super) fn ensure() -> io::Result<String> {
    let spec = Spec::current()?;
    let scheduler = Scheduler::connect()?;
    let name = spec.name();
    let (task, created) = match scheduler.find(&name)? {
        Some(task) => {
            owned(&spec, &task)?;
            (task, false)
        }
        None => {
            let def = spec.definition(&scheduler)?;
            let empty = VARIANT::default();
            let user = VARIANT::from(BSTR::from(spec.sid.as_str()));
            let task = unsafe {
                scheduler.root.RegisterTaskDefinition(
                    &name,
                    &def,
                    TASK_CREATE.0,
                    &user,
                    &empty,
                    TASK_LOGON_INTERACTIVE_TOKEN,
                    &empty,
                )
            }
            .map_err(Error::other)?;
            (task, true)
        }
    };
    let state = || unsafe { task.State() }.map_err(Error::other);
    match state()? {
        TASK_STATE_DISABLED => return Err(Error::other("任务已被禁用，保留你的设置")),
        TASK_STATE_RUNNING => return Ok("后台守护已运行，无需重复启动。".into()),
        TASK_STATE_QUEUED => (),
        _ => {
            unsafe { task.Run(&VARIANT::default()) }
                .map_err(|e| Error::other(format!("任务已注册，但未能启动：{e}")))?;
        }
    }
    for _ in 0..24 {
        if state()? == TASK_STATE_RUNNING {
            return Ok(if created {
                "后台守护已注册并启动，下次登录自动运行。"
            } else {
                "已启动现有后台守护，下次登录自动运行。"
            }
            .into());
        }
        std::thread::sleep(Duration::from_millis(125));
    }
    Err(Error::other(
        "任务已注册，但尚未确认运行，请查看任务计划程序。",
    ))
}

pub(super) fn audit_status() -> Option<Row> {
    let check = || {
        let spec = Spec::current()?;
        let scheduler = Scheduler::connect()?;
        let Some(task) = scheduler.find(&spec.name())? else {
            return Ok(None);
        };
        owned(&spec, &task)?;
        let state = unsafe { task.State() }.map_err(Error::other)?;
        Ok::<_, io::Error>(Some(match state {
            TASK_STATE_RUNNING => Row::pass("claude 助手后台守护任务正在运行"),
            TASK_STATE_DISABLED => Row::fail("claude 助手后台守护任务已禁用"),
            _ => Row::fail("claude 助手后台守护任务未运行"),
        }))
    };
    match check() {
        Ok(row) => row,
        Err(e) => Some(Row::fail(format!("无法确认后台守护任务：{e}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_user_has_a_sid() {
        let sid = current_sid().unwrap();
        assert!(
            sid.starts_with("S-1-") && sid[4..].bytes().all(|b| b.is_ascii_digit() || b == b'-')
        );
    }

    #[test]
    #[ignore = "requires Windows Task Scheduler; builds an in-memory definition only"]
    fn logon_definition_is_visible_and_least_privilege() {
        let spec = Spec::current().unwrap();
        let scheduler = Scheduler::connect().unwrap();
        let def = spec.definition(&scheduler).unwrap();
        assert!(spec.matches(&def).unwrap());
        let mut hidden = VARIANT_BOOL::default();
        let mut limit = BSTR::new();
        unsafe {
            let settings = def.Settings().unwrap();
            settings.Hidden(&mut hidden).unwrap();
            settings.ExecutionTimeLimit(&mut limit).unwrap();
        }
        assert_eq!(hidden.0, 0);
        assert_eq!(limit.to_string(), "PT0S");
    }
}
