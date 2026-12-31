# claude 助手（Rust / Windows）

参考 [YOURSJEYO/claude-switcher](https://github.com/YOURSJEYO/claude-switcher/tree/ad0d2da19d1d48043c1c9c0f4f4a27a946d342bd) 的 A–D 槽位交互。本项目是独立的本地资料目录管理器，不是 Claude 官方产品，也不是原版的完整移植。原版源码及 AGPL 许可见上游仓库。

## 源码与运行目录

- 在 `software` 仓库的 `Rust` 分支维护 `help/claude`。本机源码目录为 `D:\tools\codex\software\help\claude`。
- 本机桌面快捷方式、登录守护任务继续使用 `D:\claudehelp\claude-switcher-rust\target\guard-build\release\claude-help.exe`，快捷方式图标仍在原目录的 `assets\claude-assistant.ico`。
- 在源码目录中测试和构建。发布时先备份旧程序，再将验证过的构建结果部署到原路径并核对哈希。不要把安装目录设为 Cargo 输出目录。Git 拉取或推送本身不会更换正在运行的程序。

## 使用前

- 仅用于本人有权使用的设备和账号。公司电脑请先让 IT 审核。当前构建未签名，不能保证不会被拦截。不要停用安全软件或解除原版隔离。
- 使用前先按公司规定备份资料。不要同时使用原版和 Rust 版切换；两者可能改变同一个客户端工作目录。Rust 版不会停止原版可能已注册的任务。
- 打开助手会自动联网检查，不会自动打开 Claude。只有点击账号并通过复查后才会请求 Windows 打开 Claude，不代为登录。本版在代理或 TUN 离线时会强制结束当前登录会话的 Claude 进程，不请求验证，不管理密码。目录本身可能包含登录信息，须像原资料一样保护。**不要上传资料目录、加入代码仓库或发给其他人。**
- 仅支持已有的传统版或商店版用户资料，使用本地固定盘、稳定的文件编号和普通目录。多套资料并存、路径不明确、重解析点或索引不匹配时停止操作。首次使用建议先在隔离的 Windows 测试用户中验证兼容性。

## 操作

1. 在“账号与环境”主屏查看状态。查看状态不会初始化资料。
2. 等待 18 项检测完成。未完成、失败、资料异常或网络守护未就绪时，A–D 均不可点。警告和允许跳过的可选项不阻止启动。点击后会再次完整检测，不再弹出确认框。点击当前账号会在复查通过后直接唤起 Claude，不关闭客户端或移动资料。
3. 切换到其他账号前请先保存工作。复查通过后会关闭 Claude，必要时强制结束；退出失败不会移动资料。首次切换将现有资料归为 A，B–D 从空目录开始，不导入原版存档。确认目标账号已就位且网络仍可用后才会启动 Claude。随后自动刷新检查，不会反复启动。请自行核实登录状态和完成验证。
4. 要回到最初资料，请在确认没有异常后切回 A。切换过程中不要启动 Claude。
5. 切换若中断，请保持客户端关闭，点“刷新状态”，查看“恢复上次切换”。原目录已归档但目标尚未就位时会放回原目录；已完成移动时只清理切换记录。发现目录身份冲突时请保留全部目录，勿自行删除、覆盖或重建索引。

## 数据与边界

| 类型 | 当前目录 | 其他槽位与索引 |
| --- | --- | --- |
| 传统版 | %APPDATA%\Claude | %APPDATA%\ClaudeHelp.Profiles |
| 商店版 | %LOCALAPPDATA%\Claude-Data\Claude_加发布者编号 | %LOCALAPPDATA%\Claude-Data\ClaudeHelp.Profiles |

资料按目录在同一卷内移动，不解析账号文件。当前槽位的内容处于客户端目录中，另外三份在资料库。索引记录文件编号，切换日志仅在操作期间记录起止槽位。工具使用互斥文件锁、操作前状态复核、进程检查和禁止覆盖的目录改名。两次改名不是一次原子操作，无法阻止其他软件在中间启动客户端。不要在切换过程中操作客户端。

## 18 项环境检测

“维护工具”提供离线“本机检查”和“原版记录”。打开助手、点击主页“刷新状态”或选中账号时都会自动完整检测，点各行可看原因。通过侧栏“检查设置”管理可选项。检测结果有时间戳，不代表当前会话或后续网络状态。每次切换都重新检查；如缺项、中断或存在失败项则不移动资料。中断恢复可离线进行。

| 分类 | 检测内容 |
| --- | --- |
| 8 项关键检查 | 代理内核、TUN网卡、出口IP（含目标国家和可选绑定 IP）、时区、地区、IPv6、保镖、规则置顶 |
| 10 项可选检查 | IP一致（48 小时）、DNS、WebRTC（STUN）、客户端语言、ASN属性、生态可达性、IP纯净度、IP代理标记、IP机房属性、IP黑名单 |

“检测设置”只允许关闭指定可选项或把可选项失败降为警告。跳过不等于通过。保镖检查优先读取本版后台守护任务，未安装时回退到原版 ClaudeBodyguard 状态。无法确认守护正在运行时不放行。规则置顶核实 Clash/FlClash 规则模式下前 16 条的 13 个域名和 3 个端口；检查只访问已配置的本机回环控制端，不扫描端口。

完整检测时，代理内核和 TUN 状态均就绪才发出公网探测。出口查询依次使用 Cloudflare、ipinfo.io、ipwho.is、api.ip.sb；ASN 使用 IPinfo 与 PeeringDB。系统 DNS 查询 claude.ai，STUN 与原版一样使用小米、哔哩哔哩、Google、Cloudflare 的公开服务。生态可达性只测试 Claude 官网和 Anthropic API 的无认证 HTTP 响应，401/403 也仅代表连接到达。公网服务可看到请求来源；TUN 和 DNS 特征不能证明实际路由，STUN 也不等于浏览器实测。检测本身不打开客户端或浏览器，不读取 Claude 账号令牌。客户端语言按 config.json 的 locale 字段判定。

### 配置

- 读取 %USERPROFILE%\.claude-switcher\claude-switch.ps1 文件开头的目标常量（不运行脚本）。不存在时使用上游默认值 clash-verge、US、Eastern Standard Time、en-US。可在 %LOCALAPPDATA%\ClaudeHelp\targets.json 用下方结构显式指定检测目标，这不会修改 Windows 设置。
- 检查开关、信誉配置优先读取 %LOCALAPPDATA%\ClaudeHelp\checks.json，否则读取 %USERPROFILE%\.claude-switcher\checks.json。“检测设置”保存的 selection.json 仅覆盖开关，不复制密钥。IP 信誉由配置中的 ipReputation 提供，字段与原版相同：url（HTTPS）、key（可选，仅在 X-API-Key 请求头使用）、threshold（0–100）、cacheDays（1–90，默认 7）。未配置、数据缺失或请求失败均警告。只使用你信任且获准使用的服务。
- Rust 版在 %LOCALAPPDATA%\ClaudeHelp 下保存自己的 egress.json 和 reputation.json，不覆盖原版历史。IP 一致性统计最近 48 小时，信誉缓存按有效期使用，过期记录在后续写入时清理。不要分享这些文件。

~~~json
{"mode":"clash-verge","country":"US","timezone":"Eastern Standard Time","locale":"en-US","boundIp":null}
~~~

### 与原版的区别

## 网络守护

- 启动切换器时立即检查，之后每 3 秒复查。通过“一键修复”注册本版计划任务后，会立即进入后台守护，每次登录当前 Windows 用户时自动启动。关闭窗口不停止后台任务；未安装任务时，只有窗口内守护。窗口与后台通过当前用户的互斥锁协调守护。升级前已运行的旧版后台任务需要重新登录 Windows 才会加载新版。
- 要停用，在 Windows 任务计划程序库中找到名称以 ClaudeHelp.NetworkGuard. 开头的当前用户任务，先禁用再结束。再次修复不会擅自启用被禁用的任务。原版 ClaudeBodyguard 不受此操作影响。
- 选定代理客户端时检查内核与 TUN；auto 和 other 与原版守护一致，只检查 TUN。启动即离线、运行中掉线、离线期间重新启动 Claude 均处理。未绑定具体 IP 时，守护不主动探测公网。
- 在「检查设置 → 出口 IP 守护」核对候选地址，点「确认绑定」并确认。全局 TUN 下从 Clash Verge 的本地控制器读取 GLOBAL 当前选择，按代理组和 relay 追踪末端服务器；dialer-proxy 是上游中转。服务器地址可能与实际公网出口不同，不确定时请手动填入确认过的固定公网 IP。绑定后可直接编辑或「读取代理」，再「确认修改」。切换线路不会自动改绑。「解除绑定」停止出口核对，保留断线守护。绑定操作独立于其他设置，确认立即生效，写入本机 targets.json 的 boundIp，不修改代理。
- 绑定后，窗口守护每 3 秒尝试新建 HTTPS 连接，通过 Cloudflare trace 核对公网出口。关闭窗口后，已启用的新版后台任务在检测到 Claude 运行时核对。仅比较获得的有效公网 IP；不匹配立即执行关停，查询失败时暂停启动、不因此关闭已运行的客户端。检测服务能看到公网 IP，结果只能反映探测请求所走的线路。轮询不是防火墙，不能保证实时拦截所有连接。
- 离线时强制结束当前登录会话中 Claude 桌面版、同名 CLI 和可识别的专用辅助进程，可能丢失未保存内容。普通浏览器、外部 Node、终端、切换器自身不在匹配范围；不会提权。维护工具 → 网络守护查看最近检查和本次运行累计结束数量。

## 一键修复与维护

维护工具的代理诊断只查询本机。识别地区需确认联网，保存前再次确认，只写检测目标。检查更新只查询上游 PowerShell 版 GitHub 发布信息，不能用于安装 Rust 更新。

备份设置将当前检查开关、失败降级选项和日志开关加密保存到 %LOCALAPPDATA%\ClaudeHelp\check-settings.dpapi.json，覆盖上次设置备份。还原设置只适用于当前 Windows 用户，不能迁移登录资料。

首页“一键修复”先查询 Windows IPv6 绑定与时区，确认后请求管理员授权。使用系统 PowerShell 的 NetAdapter 模块，检测所有默认可见网卡，而非只查在线地址。修复可能关闭所有这些网卡的 IPv6、修改 Windows 时区并清 DNS 缓存。可能影响 VPN、域服务或内网，必须先获得设备管理方授权。操作不是事务，失败时可能已修改部分设置。恢复时请依据原有配置在对应网卡属性中重新勾选 Internet 协议版本 6，并在日期和时间设置中还原时区。

维护工具提供客户端选择、设备及 CLI 体检、诊断 ZIP。%LOCALAPPDATA%\ClaudeHelp 下的 client.json 优先于 targets.json 的 mode；flclash-controller.txt 可填写本机端口。检查设置可选择是否记录最近检测状态 recent-status.json，关闭后停止更新，不删除旧记录。导出 ZIP 使用当前窗口的检测结果。

确认修复后，Clash Verge 模式可启动标准安装路径下的代理，处理可识别的旧 Merge 规则和置顶脚本，必要时重启并验证。修改前备份，验证失败时尝试回滚，不覆盖无法识别的自定义脚本。后台守护由本程序以普通权限运行，不运行原版脚本。完成修复后会自动复查。未验证真实系统修改或联网行为，详见 [功能对照](PARITY.md)。

## 构建与验证

Windows x64，Rust 1.89+，使用 Cargo.lock 固定依赖。标准工具链命令：

~~~powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked
~~~

本机 GNU 工具链使用了会话级变量，未修改系统 PATH 或全局 Cargo 设置。已缓存依赖时可在本项目目录下用下面的命令离线重建：

~~~powershell
$env:CARGO_HOME = 'D:\tools\rust\cargo'
$env:RUSTUP_HOME = 'D:\tools\rust\rustup'
$bin = Join-Path $env:RUSTUP_HOME 'toolchains\stable-x86_64-pc-windows-gnu\bin'
$gnu = (Resolve-Path "$bin\..\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained").Path
$env:Path = "D:\tools\rust\binutils;$gnu;$bin;$env:Path"
$env:DLLTOOL = 'D:\tools\rust\binutils\dlltool.exe'
$ld = (Resolve-Path "$gnu\..\gcc-ld\ld.lld.exe").Path
$env:RUSTFLAGS = "-Clinker=$ld -Clinker-flavor=ld"
cargo test --locked --offline
cargo build --release --locked --offline
~~~

输出在 `target\release\claude-help.exe`。单元测试使用临时目录和模拟数据，不运行官方客户端。可在测试前设置 `$env:CLAUDE_SWITCHER_SOURCE` 指向原版源码根目录，额外比对原版检查项；本机路径是 `D:\claudehelp\claude-switcher`。未设置时尝试相邻目录，不存在则跳过这项对照。
