//! What the pages ask of the phone: apps, processes, load, layout, web pages, ports, switches.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;

use serde_json::{json, Value};

use crate::adb::{other, quote, Adb, Output};
use crate::apk;
use crate::inspect;

pub fn package(name: &str) -> io::Result<&str> {
    let valid = !name.is_empty()
        && name.len() < 256
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_'));
    if valid {
        Ok(name)
    } else {
        Err(other("应用包名不正确"))
    }
}

/// Lines of `adb devices -l`.
pub fn devices(text: &str) -> Vec<Value> {
    let device = |line: &str| {
        let mut words = line.split_whitespace();
        let serial = words.next()?;
        let state = words.next()?;
        let named = |key: &str| {
            line.split_whitespace()
                .find_map(|word| word.strip_prefix(key))
                .unwrap_or_default()
        };
        Some(
            json!({"serial":serial,"state":state,"model":named("model:").replace('_', " "),
            "emulator":serial.starts_with("emulator-"),
            "wireless":serial.contains(':') || serial.contains("._adb-tls-connect.")}),
        )
    };
    text.lines().filter_map(device).collect()
}

fn sections(text: &str) -> Vec<&str> {
    text.split("~~~\n").collect()
}

// ---- Apps

fn sizes(text: &str) -> HashMap<String, u64> {
    let list = |key: &str| -> Vec<Value> {
        text.lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|list| serde_json::from_str(list.trim()).ok())
            .unwrap_or_default()
    };
    let (names, apps, data) = (
        list("Package Names:"),
        list("App Sizes:"),
        list("App Data Sizes:"),
    );
    names
        .iter()
        .enumerate()
        .filter_map(|(at, name)| {
            let part = |list: &[Value]| list.get(at).and_then(Value::as_u64).unwrap_or(0);
            Some((name.as_str()?.to_owned(), part(&apps) + part(&data)))
        })
        .collect()
}

pub fn app_list(text: &str) -> Vec<Value> {
    let parts = sections(text);
    let part = |at: usize| parts.get(at).copied().unwrap_or_default();
    let names = |at: usize| -> HashSet<&str> {
        part(at)
            .lines()
            .filter_map(|line| line.strip_prefix("package:"))
            .map(str::trim)
            .collect()
    };
    let (system, disabled, sizes) = (names(1), names(2), sizes(part(3)));
    let mut rows: Vec<Value> = part(0)
        .lines()
        .filter_map(|line| {
            let mut words = line.strip_prefix("package:")?.split_whitespace();
            // The folder's name may hold "=" itself.
            let (path, name) = words.next()?.rsplit_once('=')?;
            let mut named = HashMap::new();
            for word in words {
                if let Some((key, value)) = word.split_once(':') {
                    named.insert(key, value);
                }
            }
            Some(json!({"id":name,"path":path,"code":named.get("versionCode"),"uid":named.get("uid"),
                "system":system.contains(name),"disabled":disabled.contains(name),"size":sizes.get(name)}))
        })
        .collect();
    rows.sort_by_key(|row| {
        (
            row["system"] == true,
            row["id"].as_str().unwrap_or_default().to_owned(),
        )
    });
    rows
}

pub async fn apps(adb: &Adb, serial: &str) -> io::Result<Value> {
    let command = "pm list packages -f -U --show-versioncode; echo '~~~'; pm list packages -s; echo '~~~'; \
        pm list packages -d; echo '~~~'; dumpsys diskstats 2>/dev/null | grep -E '^(Package Names|App Sizes|App Data Sizes):'";
    let rows = app_list(&adb.shell(serial, command).await?.text());
    if rows.is_empty() {
        return Err(other("没有读到应用列表"));
    }
    Ok(json!({ "apps": rows }))
}

async fn inside(adb: &Adb, serial: &str, path: &str, name: &str) -> io::Result<Vec<u8>> {
    // In unzip's patterns brackets have a meaning; names with them do not occur in what is asked for here.
    let command = format!("unzip -p {} {}", quote(path), quote(name));
    Ok(adb.shell(serial, &command).await?.out)
}

/// An app's name, version and icon from its APK. Kept on the computer: the resource table of a big app has many MB.
pub async fn app_look(
    adb: &Adb,
    serial: &str,
    id: &str,
    path: &str,
    code: &str,
    cache: &Path,
) -> io::Result<Value> {
    let id = package(id)?;
    if !path.starts_with('/') || !path.ends_with(".apk") {
        return Err(other("没有找到安装包"));
    }
    let stamp = format!("{path}|{code}")
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
        });
    let file = cache.join(format!("{id}-{stamp:016x}.json"));
    if let Some(kept) = tokio::fs::read(&file)
        .await
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok())
    {
        return Ok(kept);
    }
    let manifest = inside(adb, serial, path, "AndroidManifest.xml").await?;
    let Some((name, title, icons, version)) = apk::xml(&manifest).map(|manifest| {
        let (name, title, icons) = apk::labels(&manifest);
        (name, title, icons, apk::version(&manifest))
    }) else {
        return Err(other("读不到这个应用的安装包"));
    };
    let table = if title.is_some() || !icons.is_empty() {
        inside(adb, serial, path, "resources.arsc").await?
    } else {
        Vec::new()
    };
    let mut files = HashMap::new();
    let mut icon = None;
    'icons: for id in icons {
        loop {
            // The table is read anew for each file: it borrows from `table` and must not live across the wait.
            let step = match apk::Resources::new(&table) {
                Some(resources) => apk::icon(&resources, id, &files),
                None => apk::Step::Nothing,
            };
            match step {
                apk::Step::Need(name) => {
                    let data = inside(adb, serial, path, &name).await?;
                    files.insert(name, data);
                }
                apk::Step::Done(svg) => {
                    icon = Some(svg);
                    break 'icons;
                }
                apk::Step::Nothing => break,
            }
        }
    }
    let name = name.or_else(|| apk::Resources::new(&table)?.text(title?));
    let look = json!({"name":name,"icon":icon,"version":version});
    if tokio::fs::create_dir_all(cache).await.is_ok() {
        let _ = tokio::fs::write(&file, look.to_string()).await;
    }
    Ok(look)
}

pub fn app_details(text: &str) -> Value {
    // The first package block; later ones describe the copy a system app came with.
    let text = text
        .split("\nHidden system packages:")
        .next()
        .unwrap_or_default();
    let field = |key: &str| {
        text.lines()
            .flat_map(|line| {
                line.trim()
                    .split(if key.ends_with("Time=") { "\t" } else { " " })
            })
            .find_map(|word| word.strip_prefix(key))
            .filter(|value| *value != "null")
            .unwrap_or_default()
            .to_owned()
    };
    let mut permissions = Vec::new();
    let mut seen = HashSet::new();
    let mut requested = false;
    for line in text.lines().map(str::trim) {
        if line.ends_with(':') {
            requested = line == "requested permissions:";
        } else if let Some((name, rest)) = line.split_once(": granted=") {
            permissions.retain(|row: &Value| row["name"] != name);
            permissions.push(json!({"name":name,"granted":rest.starts_with("true")}));
            seen.insert(name.to_owned());
        } else if requested && line.contains('.') {
            let name = line.split(':').next().unwrap_or(line);
            if seen.insert(name.to_owned()) {
                permissions.push(json!({"name":name}));
            }
        }
    }
    permissions.sort_by_key(|row| row["name"].as_str().unwrap_or_default().to_owned());
    json!({"version":field("versionName="),"code":field("versionCode="),"min":field("minSdk="),"target":field("targetSdk="),
        "installed":field("firstInstallTime="),"updated":field("lastUpdateTime="),"installer":field("installerPackageName="),
        "abi":field("primaryCpuAbi="),"folder":field("codePath="),"data":field("dataDir="),
        "debug":text.lines().any(|line| line.trim_start().starts_with("flags=[") && line.contains(" DEBUGGABLE ")),
        "permissions":permissions})
}

pub async fn app_info(adb: &Adb, serial: &str, id: &str) -> io::Result<Value> {
    let id = package(id)?;
    let text = adb.text(serial, &format!("dumpsys package {id}")).await?;
    if !text.contains(&format!("Package [{id}]")) {
        return Err(other("手机上没有这个应用了"));
    }
    Ok(app_details(&text))
}

fn finished(output: Output, said: &str) -> io::Result<Value> {
    let text = output.text();
    let bad = ["Failure", "Failed", "Error", "Exception"]
        .iter()
        .any(|word| {
            text.contains(word)
                || output
                    .err
                    .windows(word.len())
                    .any(|part| part == word.as_bytes())
        });
    if output.code == 0 && !bad {
        return Ok(json!({ "message": said }));
    }
    let reason = output.reason();
    let reason = if reason.contains("DELETE_FAILED_INTERNAL_ERROR")
        || reason.contains("DELETE_FAILED_USER_RESTRICTED")
    {
        "手机不允许卸载这个应用".to_owned()
    } else if reason.contains("DELETE_FAILED_DEVICE_POLICY_MANAGER") {
        "这个应用是设备管理器，请先在手机设置里停用".into()
    } else if reason.contains("SecurityException") || reason.contains("Permission") {
        format!(
            "手机不允许这个操作。小米手机请打开“USB 调试（安全设置）”再试（{}）",
            first_line(&reason)
        )
    } else {
        first_line(&reason)
    };
    Err(other(reason))
}

fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .to_owned()
}

pub async fn app_action(adb: &Adb, serial: &str, id: &str, action: &str) -> io::Result<Value> {
    let id = package(id)?;
    let (command, said) = match action {
        "open" => {
            let command = format!("cmd package resolve-activity --brief -c android.intent.category.LAUNCHER {id} | tail -n 1");
            let activity = adb.shell(serial, &command).await?.text().trim().to_owned();
            if !activity.contains('/') || activity.contains(char::is_whitespace) {
                return Err(other("这个应用没有可以打开的界面"));
            }
            (format!("am start -n {}", quote(&activity)), "已打开")
        }
        "stop" => (format!("am force-stop {id}"), "已强行停止"),
        "clear" => (format!("pm clear {id}"), "已清除数据"),
        "disable" => (format!("pm disable-user --user 0 {id}"), "已停用"),
        "enable" => (format!("pm enable {id}"), "已启用"),
        "uninstall" => (format!("pm uninstall --user 0 {id}"), "已卸载"),
        "settings" => (
            format!("am start -a android.settings.APPLICATION_DETAILS_SETTINGS -d package:{id}"),
            "已在手机上打开应用信息",
        ),
        _ => return Err(other("不认识的操作")),
    };
    finished(adb.shell_for(serial, &command, 90).await?, said)
}

// ---- Processes and load

/// (pid, parent, ticks used, resident pages) of a /proc/<pid>/stat line. The name in brackets may hold anything.
pub fn stat(line: &str) -> Option<(u32, u32, u64, u64)> {
    let pid = line.split_whitespace().next()?.parse().ok()?;
    let rest: Vec<&str> = line.rsplit_once(')')?.1.split_whitespace().collect();
    let number = |at: usize| rest.get(at)?.parse::<u64>().ok();
    Some((
        pid,
        number(1)? as u32,
        number(11)? + number(12)?,
        number(21)?,
    ))
}

/// Busy and all ticks of each "cpu" line; the first is the whole.
pub fn cpu(text: &str) -> Vec<(u64, u64)> {
    text.lines()
        .filter(|line| line.starts_with("cpu"))
        .map(|line| {
            let ticks: Vec<u64> = line
                .split_whitespace()
                .skip(1)
                .filter_map(|word| word.parse().ok())
                .collect();
            // user nice system idle iowait irq softirq steal; guest time is already in user.
            let all: u64 = ticks.iter().take(8).sum();
            let idle = ticks.get(3).copied().unwrap_or(0) + ticks.get(4).copied().unwrap_or(0);
            (all - idle, all)
        })
        .collect()
}

pub async fn processes(adb: &Adb, serial: &str) -> io::Result<Value> {
    let command = "head -n 1 /proc/stat; echo '~~~'; cat /proc/[0-9]*/stat 2>/dev/null; echo '~~~'; ps -A -o PID,USER,NAME; echo '~~~'; getconf PAGESIZE; nproc";
    let text = adb.shell(serial, command).await?.text();
    let parts = sections(&text);
    let part = |at: usize| parts.get(at).copied().unwrap_or_default();
    let mut numbers = part(3)
        .lines()
        .map(|line| line.trim().parse::<u64>().unwrap_or(0));
    let page = numbers.next().filter(|size| *size > 0).unwrap_or(4096);
    let cores = numbers.next().filter(|count| *count > 0).unwrap_or(1);
    let used: HashMap<u32, (u32, u64, u64)> = part(1)
        .lines()
        .filter_map(stat)
        .map(|(pid, parent, ticks, pages)| (pid, (parent, ticks, pages)))
        .collect();
    let rows: Vec<Value> = part(2)
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let pid: u32 = words.next()?.parse().ok()?;
            let user = words.next()?;
            let name = words.collect::<Vec<_>>().join(" ");
            // Threads of the kernel use no memory of their own and cannot be ended.
            let (parent, ticks, pages) = *used.get(&pid)?;
            (pages > 0).then(|| {
                json!({"pid":pid,"parent":parent,"user":user,"name":name,"ticks":ticks,"memory":pages * page,
                    "app":user.starts_with("u0_a") || user.starts_with("u0_i")})
            })
        })
        .collect();
    let total = cpu(part(0)).first().map_or(0, |ticks| ticks.1);
    Ok(json!({"processes":rows,"total":total,"cores":cores}))
}

pub async fn end_process(adb: &Adb, serial: &str, name: &str) -> io::Result<Value> {
    let id = package(name.split(':').next().unwrap_or_default())?;
    finished(
        adb.shell(serial, &format!("am force-stop {id}")).await?,
        "已结束",
    )
}

fn figure(text: &str, key: &str) -> Option<u64> {
    let line = text
        .lines()
        .find(|line| line.trim_start().starts_with(key))?;
    line.trim_start()[key.len()..]
        .split_whitespace()
        .next()?
        .trim_end_matches('%')
        .parse()
        .ok()
}

/// The app in front, from the focused window.
pub fn focused(text: &str) -> Option<&str> {
    text.lines()
        .filter(|line| line.contains("mCurrentFocus="))
        .filter_map(|line| line.split_whitespace().find(|word| word.contains('/')))
        .next_back()
        .map(|word| word.trim_end_matches('}'))
}

pub async fn load(adb: &Adb, serial: &str, app: &str) -> io::Result<Value> {
    let front = "dumpsys window 2>/dev/null | grep mCurrentFocus=";
    let mut focus = String::new();
    let app = if app.is_empty() {
        focus = adb.shell(serial, front).await?.text();
        focused(&focus)
            .and_then(|name| name.split('/').next())
            .unwrap_or_default()
    } else {
        package(app)?
    };
    let app = if app.is_empty() { "-" } else { package(app)? };
    let command = format!(
        "cat /proc/uptime; grep '^cpu' /proc/stat; echo '~~~'; head -n 5 /proc/meminfo; echo '~~~'; dumpsys battery 2>/dev/null; \
         echo '~~~'; dumpsys gfxinfo {app} 2>/dev/null | grep -E '^(Total frames rendered|Janky frames):'; echo '~~~'; \
         for p in $(pidof {app}); do cat /proc/$p/stat; done; echo '~~~'; getconf PAGESIZE; \
         cat /sys/devices/system/cpu/cpu[0-9]*/cpufreq/scaling_cur_freq 2>/dev/null"
    );
    let text = adb.shell(serial, &command).await?.text();
    let parts = sections(&text);
    let part = |at: usize| parts.get(at).copied().unwrap_or_default();
    let (memory, battery) = (part(1), part(2));
    let mut numbers = part(5)
        .lines()
        .filter_map(|line| line.trim().parse::<u64>().ok());
    let page = numbers.next().unwrap_or(4096);
    let mut own = (0, 0);
    for (_, _, ticks, pages) in part(4).lines().filter_map(stat) {
        own = (own.0 + ticks, own.1 + pages * page);
    }
    let mut frames = (None, None);
    for line in part(3).lines() {
        let count = |line: &str| {
            line.split(':')
                .nth(1)?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        };
        let total = if line.starts_with("Total") {
            &mut frames.0
        } else {
            &mut frames.1
        };
        *total = Some(total.unwrap_or(0) + count(line).unwrap_or(0));
    }
    let time: f64 = part(0)
        .split_whitespace()
        .next()
        .and_then(|word| word.parse().ok())
        .unwrap_or(0.0);
    Ok(json!({
        "time":time,"cpu":cpu(part(0)),"clock":numbers.collect::<Vec<_>>(),
        "memory":{"total":figure(memory, "MemTotal:"),"free":figure(memory, "MemAvailable:")},
        "battery":{"level":figure(battery, "level:"),"temperature":figure(battery, "temperature:"),
            "voltage":figure(battery, "voltage:"),"charging":battery.contains("powered: true")},
        "app":if app == "-" { "" } else { app },"activity":focused(&focus),
        "running":!part(4).trim().is_empty(),"ticks":own.0,"resident":own.1,"frames":frames.0,"late":frames.1
    }))
}

pub async fn pids(adb: &Adb, serial: &str, app: &str) -> io::Result<Value> {
    let app = package(app)?;
    // The app's other processes are named "package:part".
    let text = adb.shell(serial, "ps -A -o PID,NAME").await?.text();
    let pids: Vec<u32> = text
        .lines()
        .filter_map(|line| {
            let (pid, name) = line.trim().split_once(char::is_whitespace)?;
            let name = name.trim();
            (name == app
                || name
                    .strip_prefix(app)
                    .is_some_and(|rest| rest.starts_with(':')))
            .then(|| pid.parse().ok())?
        })
        .collect();
    Ok(json!({ "pids": pids }))
}

// ---- Layout

pub async fn layout(adb: &Adb, serial: &str) -> io::Result<Value> {
    let command = "f=/data/local/tmp/phone-window.xml; rm -f $f; uiautomator dump $f 2>&1 | grep -v 'dumped to' 1>&2; cat $f 2>/dev/null; rm -f $f";
    let output = adb.shell_for(serial, command, 40).await?;
    let text = output.text();
    if !text.trim_start().starts_with("<?xml") {
        let reason = output.reason();
        return Err(other(if reason.contains("idle state") {
            "界面一直在动（动画、视频、倒计时），系统没法读取布局，请等它停下来再试".into()
        } else {
            format!("没有读到布局：{}", first_line(&reason))
        }));
    }
    let focus = adb
        .shell(serial, "dumpsys window 2>/dev/null | grep mCurrentFocus=")
        .await?
        .text();
    Ok(json!({"xml":text,"activity":focused(&focus)}))
}

// ---- Web pages in apps

async fn http(adb: &Adb, serial: &str, socket: &str, path: &str) -> io::Result<Value> {
    let mut stream = adb.open(serial, &format!("localabstract:{socket}")).await?;
    inspect::ask(&mut stream, "GET", path).await
}

pub fn sockets(text: &str) -> Vec<String> {
    let mut names: Vec<String> = text
        .lines()
        .filter_map(|line| {
            line.rsplit_once('@')
                .map(|(_, name)| name.trim().to_owned())
        })
        // Stetho's are for looking at an app's database and speak only a part of the protocol.
        .filter(|name| name.ends_with("_devtools_remote") || name.contains("_devtools_remote_"))
        .filter(|name| !name.starts_with("stetho_"))
        .collect();
    names.sort();
    names.dedup();
    names
}

pub async fn webviews(adb: &Adb, serial: &str) -> io::Result<Value> {
    let text = adb
        .shell(serial, "grep -a devtools_remote /proc/net/unix; true")
        .await?
        .text();
    let mut rows = Vec::new();
    for socket in sockets(&text) {
        let version = http(adb, serial, &socket, "/json/version")
            .await
            .unwrap_or_default();
        let pages = http(adb, serial, &socket, "/json/list").await;
        let app = match version["Android-Package"].as_str() {
            Some(app) => app.to_owned(),
            None => {
                let pid = socket.rsplit('_').next().unwrap_or_default();
                match pid.parse::<u32>() {
                    Ok(pid) => adb
                        .shell(serial, &format!("cat /proc/{pid}/cmdline | tr '\\0' ' '"))
                        .await?
                        .text()
                        .trim()
                        .to_owned(),
                    Err(_) => String::new(),
                }
            }
        };
        let error = pages.as_ref().err().map(ToString::to_string);
        let pages: Vec<Value> = pages
            .unwrap_or_default()
            .as_array()
            .into_iter()
            .flatten()
            .map(|page| json!({"id":page["id"],"title":page["title"],"url":page["url"],"kind":page["type"]}))
            .collect();
        rows.push(json!({"socket":socket,"app":app,"browser":version["Browser"],"pages":pages,"error":error}));
    }
    Ok(json!({ "views": rows }))
}

// ---- Ports

/// "tcp:8080", or just the number.
pub fn endpoint(text: &str) -> io::Result<String> {
    let text = text.trim();
    let number = text.strip_prefix("tcp:").unwrap_or(text);
    if let Ok(port) = number.parse::<u16>() {
        if port > 0 {
            return Ok(format!("tcp:{port}"));
        }
    }
    let named = [
        "localabstract:",
        "localreserved:",
        "localfilesystem:",
        "dev:",
        "jdwp:",
    ]
    .iter()
    .any(|kind| text.strip_prefix(kind).is_some_and(|name| !name.is_empty()));
    if named && !text.contains([';', '\n']) {
        return Ok(text.to_owned());
    }
    Err(other(
        "端口请填 1 到 65535 的数字，也可以写 localabstract:名称",
    ))
}

pub async fn forward(adb: &Adb, serial: &str, local: &str, remote: &str) -> io::Result<String> {
    // Of the two answers the second names the port, when the server chose it.
    let mut stream_answer = adb
        .host_twice(&format!("host-serial:{serial}:forward:{local};{remote}"))
        .await?;
    if stream_answer.is_empty() {
        stream_answer = local.trim_start_matches("tcp:").to_owned();
    }
    Ok(stream_answer)
}

pub async fn forwards(adb: &Adb, serial: &str) -> io::Result<Value> {
    let rows = |text: &str, reverse: bool| -> Vec<Value> {
        text.lines()
            .filter_map(|line| {
                let words: Vec<&str> = line.split_whitespace().collect();
                let [name, from, to] = words.as_slice() else {
                    return None;
                };
                (reverse || *name == serial).then(|| json!({"from":from,"to":to,"reverse":reverse}))
            })
            .collect()
    };
    let mut all = rows(&adb.host("host:list-forward").await?, false);
    let back = adb.device_text(serial, "reverse:list-forward").await?;
    all.extend(rows(&back, true));
    Ok(json!({ "forwards": all }))
}

pub async fn change_forward(
    adb: &Adb,
    serial: &str,
    from: &str,
    to: &str,
    reverse: bool,
    remove: bool,
) -> io::Result<Value> {
    let from = endpoint(from)?;
    if remove {
        if reverse {
            adb.device_done(serial, &format!("reverse:killforward:{from}"))
                .await?;
        } else {
            adb.host_twice(&format!("host-serial:{serial}:killforward:{from}"))
                .await?;
        }
        return Ok(json!({"message":"已删除"}));
    }
    let to = endpoint(to)?;
    if reverse {
        adb.device_done(serial, &format!("reverse:forward:{from};{to}"))
            .await?;
    } else {
        forward(adb, serial, &from, &to).await?;
    }
    Ok(json!({"message":"已添加"}))
}

// ---- The phone itself

const SWITCHES: [(&str, &str, &str, &str); 5] = [
    ("awake", "settings get global stay_on_while_plugged_in", "svc power stayon true", "svc power stayon false"),
    ("touches", "settings get system show_touches", "settings put system show_touches 1", "settings put system show_touches 0"),
    ("bounds", "getprop debug.layout", "setprop debug.layout true; service call activity 1599295570 >/dev/null", "setprop debug.layout false; service call activity 1599295570 >/dev/null"),
    ("dark", "cmd uimode night", "cmd uimode night yes", "cmd uimode night no"),
    ("still", "settings get global animator_duration_scale", "for k in window_animation_scale transition_animation_scale animator_duration_scale; do settings put global $k 0; done", "for k in window_animation_scale transition_animation_scale animator_duration_scale; do settings put global $k 1; done"),
];

fn is_on(name: &str, said: &str) -> bool {
    let said = said.trim();
    match name {
        "awake" => said.parse::<u32>().is_ok_and(|value| value > 0),
        "touches" => said == "1",
        "bounds" => said == "true",
        "dark" => said.ends_with("yes"),
        _ => said.parse::<f32>().is_ok_and(|scale| scale == 0.0),
    }
}

pub async fn info(adb: &Adb, serial: &str) -> io::Result<Value> {
    let mut command = String::from(
        "getprop; echo '~~~'; wm size; wm density; echo '~~~'; head -n 3 /proc/meminfo; echo '~~~'; df -k /data | tail -n 1; echo '~~~'; \
         dumpsys battery 2>/dev/null; echo '~~~'; ip -f inet addr show wlan0 2>/dev/null; echo '~~~'; cat /proc/uptime; nproc",
    );
    for (_, read, _, _) in SWITCHES {
        command += &format!("; echo '~~~'; {read}");
    }
    let text = adb.shell(serial, &command).await?.text();
    let parts = sections(&text);
    let part = |at: usize| parts.get(at).copied().unwrap_or_default();
    let property = |name: &str| {
        part(0)
            .lines()
            .find_map(|line| line.strip_prefix(&format!("[{name}]: [")))
            .map(|value| value.trim_end_matches(']').to_owned())
            .unwrap_or_default()
    };
    let named = |text: &str, key: &str| {
        text.lines()
            .filter_map(|line| line.split_once(key))
            .next_back()
            .map(|(_, value)| value.trim().to_owned())
    };
    let (screen, memory, battery) = (part(1), part(2), part(4));
    let disk: Vec<u64> = part(3)
        .split_whitespace()
        .skip(1)
        .filter_map(|word| word.parse().ok())
        .collect();
    let address = part(5)
        .split("inet ")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .unwrap_or_default();
    let mut switches = serde_json::Map::new();
    for (at, (name, ..)) in SWITCHES.iter().enumerate() {
        switches.insert((*name).into(), json!(is_on(name, part(7 + at))));
    }
    let chip = [property("ro.soc.model"), property("ro.board.platform")]
        .into_iter()
        .find(|name| !name.is_empty());
    let title = [
        property("ro.product.marketname"),
        property("ro.product.model"),
    ]
    .into_iter()
    .find(|name| !name.is_empty());
    Ok(json!({
        "title":title,"brand":property("ro.product.brand"),"model":property("ro.product.model"),"code":property("ro.product.device"),
        "android":property("ro.build.version.release"),"sdk":property("ro.build.version.sdk"),"patch":property("ro.build.version.security_patch"),
        "build":property("ro.build.display.id"),"skin":property("ro.miui.ui.version.name"),"abi":property("ro.product.cpu.abilist"),
        "chip":chip,
        "size":named(screen, "size:"),"density":named(screen, "density:"),
        "memory":figure(memory, "MemTotal:"),"free":figure(memory, "MemAvailable:"),
        "disk":disk.first(),"diskFree":disk.get(2),
        "battery":figure(battery, "level:"),"temperature":figure(battery, "temperature:"),"charging":battery.contains("powered: true"),
        "address":address,"uptime":part(6).split_whitespace().next(),"cores":part(6).lines().nth(1),"switches":switches
    }))
}

pub async fn switch(adb: &Adb, serial: &str, name: &str, on: bool) -> io::Result<Value> {
    let (_, read, yes, no) = SWITCHES
        .iter()
        .find(|row| row.0 == name)
        .ok_or_else(|| other("没有这个开关"))?;
    let output = adb.shell(serial, if on { yes } else { no }).await?;
    // Some phones refuse without an exit code, so what is set now counts.
    let now = is_on(name, &adb.shell(serial, read).await?.text());
    if now != on {
        return Err(match finished(output, "") {
            Err(error) => error,
            Ok(_) => other("手机没有接受这个设置"),
        });
    }
    Ok(json!({ "on": now }))
}

pub async fn restart(adb: &Adb, serial: &str, mode: &str) -> io::Result<Value> {
    let mode = match mode {
        "" => "",
        "recovery" => "recovery",
        "bootloader" => "bootloader",
        _ => return Err(other("不认识的操作")),
    };
    adb.open(serial, &format!("reboot:{mode}")).await?;
    Ok(json!({"message":"手机正在重启"}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_with_and_without_details() {
        let rows = devices("a1b2c3d4  device product:umi model:Mi_10 device:umi transport_id:1\n192.168.1.5:5555 offline transport_id:2\n\n");
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0]["model"].as_str(), rows[0]["wireless"].as_bool()),
            (Some("Mi 10"), Some(false))
        );
        assert_eq!(
            (rows[1]["state"].as_str(), rows[1]["wireless"].as_bool()),
            (Some("offline"), Some(true))
        );
    }

    #[test]
    fn apps_with_their_sizes() {
        let text = "package:/data/app/~~a==/com.a.b-c==/base.apk=com.a.b versionCode:12 uid:10234\npackage:/system/app/X.apk=com.x versionCode:1 uid:1000\n~~~\npackage:com.x\n~~~\npackage:com.x\n~~~\nPackage Names: [\"com.a.b\",\"com.x\"]\nApp Sizes: [10,20]\nApp Data Sizes: [5,0]\n";
        let rows = app_list(text);
        assert_eq!(
            rows[0],
            json!({"id":"com.a.b","path":"/data/app/~~a==/com.a.b-c==/base.apk","code":"12","uid":"10234","system":false,"disabled":false,"size":15})
        );
        assert_eq!(
            (rows[1]["system"].as_bool(), rows[1]["disabled"].as_bool()),
            (Some(true), Some(true))
        );
    }

    #[test]
    fn details_of_an_app() {
        let text = "  Package [a.b] (1):\n    versionCode=7 minSdk=26 targetSdk=33\n    versionName=1.2\n    flags=[ DEBUGGABLE HAS_CODE ]\n    lastUpdateTime=2026-12-24 01:46:08\n    requested permissions:\n      android.permission.CAMERA\n      android.permission.INTERNET: restricted=true\n    install permissions:\n      android.permission.INTERNET: granted=true\n      runtime permissions:\n        android.permission.CAMERA: granted=false, flags=[ X]\nHidden system packages:\n    versionName=0.1\n";
        let info = app_details(text);
        assert_eq!(
            (
                info["version"].as_str(),
                info["updated"].as_str(),
                info["debug"].as_bool()
            ),
            (Some("1.2"), Some("2026-12-24 01:46:08"), Some(true))
        );
        assert_eq!(
            info["permissions"],
            json!([{"name":"android.permission.CAMERA","granted":false},{"name":"android.permission.INTERNET","granted":true}])
        );
    }

    #[test]
    fn process_and_cpu_lines() {
        let line =
            "42 (a (b) c) S 7 0 0 0 -1 4194560 1 0 0 0 30 12 0 0 20 0 9 0 100 500000 321 1 1";
        assert_eq!(stat(line), Some((42, 7, 42, 321)));
        assert_eq!(
            cpu("cpu  10 0 10 70 10 0 0 0 5 0\ncpu0 1 0 1 2 0 0 0 0\nintr 5"),
            vec![(20, 100), (2, 4)]
        );
    }

    #[test]
    fn the_window_in_front() {
        let text = "  mCurrentFocus=null\n  mCurrentFocus=Window{c9 u0 com.a/com.a.Main}\n";
        assert_eq!(focused(text), Some("com.a/com.a.Main"));
        assert_eq!(
            focused("mCurrentFocus=Window{c9 u0 NotificationShade}"),
            None
        );
    }

    #[test]
    fn debug_sockets() {
        let text = "0: 1 @webview_devtools_remote_123\n0: 1 @chrome_devtools_remote\n0: 1 @stetho_a_devtools_remote\n0: 1 @webview_devtools_remote_123\n0: 2 @other";
        assert_eq!(
            sockets(text),
            ["chrome_devtools_remote", "webview_devtools_remote_123"]
        );
    }

    #[test]
    fn ports_and_names() {
        assert_eq!(endpoint(" 8080 ").unwrap(), "tcp:8080");
        assert_eq!(endpoint("localabstract:x").unwrap(), "localabstract:x");
        for wrong in [
            "0",
            "70000",
            "tcp:",
            "localabstract:",
            "localabstract:a;tcp:1",
            "x",
        ] {
            assert!(endpoint(wrong).is_err(), "{wrong}");
        }
        assert!(package("com.a.b").is_ok() && package("a;reboot").is_err() && package("").is_err());
    }
}
