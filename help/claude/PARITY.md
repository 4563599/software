# Windows 1.10.0 功能对照

基准：YOURSJEYO/claude-switcher 的 v1.10.0 标签，不是 main。仅静态清点及模拟测试，未运行原版命令。本程序为独立 GUI，不提供原版 PowerShell 命令协议。表中“部分”表示有对应功能，但行为或接口仍有区别。

## 核心入口（22 个）

| claude-switch.ps1 行号 | 命令 | 状态 | Rust 对应位置与差异 |
|---|---|---|---|
|3094|`checkdetail`|部分|audit.rs：18 项明细及状态；非原始文本协议。历史检测记录仅保存在本机。|
|3106|`check`|部分|Report::ready 判定，非命令行退出码。原版只看保镖是否注册，新版还检查运行状态。|
|3107|`status`|部分|profiles.rs：A–D 和当前状态，独立目录，不统计原版各账号体积。|
|3108|`fix`|部分|audit/repair.rs：IPv6、时区、清 DNS；下方逐项列差异。|
|3113|`switch`|部分|检测通过才解锁 A–D，点击后重新完整检测。当前账号直接唤起 Claude，其他账号在切换成功后打开。随后刷新，不合并工作区、不共用原版槽位。|
|3114|`set-region`|部分|确认联网后识别原版 12 个地区，二次确认才保存 Rust 目标；保留 IP 绑定。未知区域停止，不替用户修改 Windows 区域格式。|
|3115|`set-client`|部分|维护工具的代理客户端菜单：8 个模式，写本程序 client.json，不改原脚本或守护任务。|
|3116|`get-client`|部分|首页显示选择结果，不提供原版命令行输出。|
|3117|`get-flclash-controller`|部分|audit/local.rs 读取本地配置和回环端点，未复刻自动发现端口及显示端口输入框。|
|3118|`set-flclash-controller`|部分|可用 ClaudeHelp 下 flclash-controller.txt 指定本机端口，无图形编辑；地址改变时不转发旧密钥。|
|3119|`fingerprint`|部分|设备体检：显示设备、分辨率、屏幕数量、地区、时区。无字体等完整报告。|
|3120|`cli-info`|部分|CLI 体检：查 PATH 和安装方式，不运行 Claude、npm 或读取登录信息。|
|3121|`open-safe`|未启用|遵守不打开浏览器的要求，无链接启动。|
|3122|`snapshot-export`|部分|本机 Windows DPAPI 加密检查设置，不导出登录资料。诊断包不是账号备份。|
|3123|`snapshot-import`|部分|只还原本用户的 Rust 检查设置，不能导入原版账号快照。|
|3124|`diagnose-proxy`|部分|维护工具独立查看内核、TUN 及回环规则状态，不接受原版命令行参数。|
|3128|`check-update`|部分|手动确认查询上游 GitHub 版本，检查资源地址，24 小时本地缓存提醒；无自动下载或启动联网。|
|3129|`update-now`|缺失|不自动下载覆盖或执行原版安装脚本。|
|3130|`rules-status`|部分|audit/local.rs 检测规则状态，非原版独立报告；不改代理。|
|3131|`get-check-config`|部分|audit/config.rs 读取开关及配置，不提供相同的 JSON 命令行接口。|
|3146|`set-check-config`|部分|10 项可选开关、降级、最近状态记录及默认设置。独立存储，不写原版配置。未提供信誉源编辑器。|
|3150|`export-diagnostics`|部分|维护工具导出 ZIP，含 environment.json、recent-status.json、checks.json，不带原始日志、凭据或 IP。|

## 修复分支

| Invoke-Fix | Rust |
|---|---|
| 代理未启动时拉起 Clash Verge、等待内核和 TUN | 从唯一的标准安装目录启动并等待；找不到时提示手动处理 |
| UAC 设置时区 | 目标不同才设置，执行前列出时区 |
| IPv6 | 默认可见网卡 Get-NetAdapterBinding -ComponentID ms_tcpip6；任一 Enabled 即失败。确认且预检有启用项才对同范围执行 Disable-NetAdapterBinding。读失败不算通过，执行后重查。未真实禁用测试。 |
| 清 DNS | 用户确认并通过 UAC 后执行；前序失败即停止，可能部分生效 |
| 缺少 ClaudeBodyguard 时注册启动 | 缺少本版任务时，注册并启动当前用户的 ClaudeHelp.NetworkGuard 登录任务。任务直接调用新版后台模式，普通权限，不改原版任务。 |
| 全局或直连模式历史规则清理、规则模式变更、重启 Clash、失败回滚 | 支持可识别的旧规则清理、默认及受管脚本置顶；必要时重启验证，失败时尝试回滚。无法确认内核模式或自定义脚本不会覆盖。 |
| 最终出口复查 | 确认修复前提示联网，修复结束自动完整复查；不写 last-fix.txt |

## 界面与后台

- BtnRefresh、BtnFix、BtnA–D：首屏与首页刷新自动联网检测；警告和允许跳过的可选项不阻止启动。点击后复查，失败取消本次请求。Rust 版额外核对网络守护、目录和目标账号，按资料类型选择商店版或传统版；未实测启动 Claude。修复在首页右上角。
- ProxyClient、FlClashPort：客户端菜单移到维护工具，端口为文件配置。
- BtnTools、BtnCloseTools、BtnSettings、BtnSaveSettings、BtnDefaults：使用页面导航代替弹窗。BtnDiagnostics 与 BtnExportInSettings 合并到工具页。
- BtnFingerprint、BtnCliInfo 对应设备与 CLI 体检。BtnOpenSafe、BtnCancelSafe、BtnConfirmSafe 未实现。BtnRegion 见识别地区。
- BtnSnapshotExport、BtnSnapshotImport 对应检查设置备份和还原；BtnSnapshotBrowse、BtnSnapshotSubmit 原版账号归档流程未移植。
- BtnCheckUpdate 对应手动检查更新；BtnLater、BtnUpdate 及启动更新计时器未实现。
- claude-bodyguard.ps1：原版每 10 秒检查；新版每 3 秒检查代理和 TUN，另支持绑定出口 IP。全局 TUN 下从 Clash Verge 读取当前候选节点，用户确认后才保存。实测公网出口不匹配时，处理当前登录会话内的 Claude 及可识别的专用辅助进程。未查到 IP 不等同于不匹配。一键修复注册本版任务后，关闭窗口仍运行，随当前用户登录自动启动。
- install.ps1：不执行原版安装、开机注册或环境初始化。原版已装任务仍独立运行。

## 原版源码索引

下面按标签源文件自动提取函数声明及起始行，用于追查子功能。索引不是实现或测试通过的证明。

### claude-switch.ps1（118）

```text
15 Find-ClaudeMsixDataPath
27 Find-ClaudeDataPath
49 Log
52 Get-AppVersion
71 Test-IpReputationNumber
76 ConvertTo-CheckConfig
150 Get-CheckConfig
159 Set-CheckConfigFromJson
194 Test-CheckDisabled
198 Format-OptionalResult
206 Get-CheckItemNames
213 Write-ClientLog
242 Export-Diagnostics
278 ConvertTo-VersionParts
285 Compare-Version
311 Test-GitHubDownloadUrl
320 Get-ScriptConfigValue
326 Set-ScriptConfigValue
333 Get-ProxyName
348 Test-ProxyAlive
365 Get-Client
370 Set-ClientMode
408 Get-TunStatus
416 Test-TunUp
424 Test-ProxyPathAlive
445 Invoke-ProbeText
477 Invoke-ProbeCode
492 Get-Egress
553 Get-CountryDefaultTimeZone
559 Get-CountryLocale
566 ConvertTo-WindowsTimeZone
591 Get-GeoInfo
672 Invoke-SetRegion
747 Get-StunPublicIP
777 Test-WebRTC
791 Find-ClashVerge
816 Get-YamlScalar
831 Get-FlClashControllerFile
835 Get-FlClashControllerOverride
841 Get-FlClashConfigPath
852 ConvertTo-LoopbackClashEndpoint
874 Test-ClashVersionEndpoint
884 Get-FlClashListenCandidates
901 Test-FlClashClientSelected
908 Get-FlClashApi
935 Get-FlClashControllerSetting
943 Set-FlClashControllerSetting
966 Get-ClashApi
988 Get-ClashApiError
1006 Invoke-ClashApi
1019 Get-ClashApiHint
1037 Get-ClashMode
1071 Get-ClashRules
1078 Test-PinnedRules
1099 Write-ClashScriptRules
1180 Remove-LegacyMergeRules
1290 Restart-ClashVerge
1299 Wait-Tun
1307 Wait-ClashRules
1318 Restore-ClashScriptChange
1328 Test-ClashScriptManaged
1334 Get-RulesStatus
1348 Add-IpHistory
1390 Get-IpReputationConfig
1402 Get-IpReputationCache
1406 Read-IpReputationCache
1431 Write-IpReputationCache
1451 ConvertFrom-IpReputationPayload
1513 Invoke-IpReputationLookup
1535 Get-IpReputation
1566 Invoke-CheckDetail
1776 Invoke-Check
1799 Invoke-Fix
1928 Format-AccountSize
1936 Invoke-Status
1958 Set-SwitchError
1964 Invoke-Robocopy
1978 Stop-ClaudeApp
1996 Get-SwitchStagePath
2003 Get-SwitchPreviousPath
2010 Write-AtomicCurrent
2023 Register-OwnedSwitchCleanup
2033 Resolve-OwnedSwitchCleanup
2064 Switch-DataDir
2104 Save-Account
2141 Load-Account
2160 New-AccountData
2173 Test-AccountSlot
2176 Find-ClaudeAumid
2192 Start-ClaudeApp
2205 Test-KeepPathSafe
2224 Stage-KeepPaths
2272 Restore-KeepPaths
2288 Write-SwitchFailure
2293 Invoke-Switch
2354 Get-Fingerprint
2387 Invoke-ExternalCapture
2405 Get-CliInfo
2437 Quote-WindowsArgument
2459 ConvertTo-WindowsCommandLine
2463 Open-SafeUrl
2523 Invoke-ProxyDiagnostics
2624 Read-SnapshotPassword
2632 Get-SnapshotKeys
2650 Get-SnapshotMac
2674 Protect-SnapshotFile
2700 Test-SnapshotAuthentication
2726 Unprotect-SnapshotFile
2747 Test-SnapshotArchive
2774 Expand-SnapshotArchive
2781 New-SnapshotArchive
2805 Export-EncryptedSnapshot
2842 Import-EncryptedSnapshot
2878 Get-ReleaseInfo
2905 Write-ReleaseInfo
2927 Invoke-CheckUpdate
2931 Invoke-UpdateNow
3050 Invoke-RulesStatus
```

### SwitcherUI.ps1（30）

```text
396 Set-Status
414 Set-Banner
419 Set-Busy
427 Invoke-Core
435 Quote-UiArgument
449 Start-UiOperation
473 Start-CommandOperation
509 Apply-ClientOutput
519 Apply-FlClashPort
531 Apply-StatusOutput
559 Apply-CheckOutput
594 Refresh-Checks
614 Switch-To
620 Complete-UiOperation
667 Show-TextTool
672 Show-ToolsWindow
704 Show-OpenSafeDialog
724 Show-SnapshotDialog
766 Show-CheckSettings
811 Export-DiagnosticLog
820 Get-UiVersion
825 ConvertFrom-UpdateOutput
826 Write-UpdateCache
827 Read-UpdateCache
828 Test-UpdateCacheFresh
829 Set-UpdateText
830 Show-UpdateAvailable
831 Show-UpdateNote
832 Show-UpdateChecking
833 Start-UpdateCheck
```

### claude-bodyguard.ps1（2）

```text
16 Get-TunStatus
26 Test-ClientAlive
```

### install.ps1（2）

```text
83 Get-GeoInfo
225 ConvertTo-WindowsTimeZone
```
