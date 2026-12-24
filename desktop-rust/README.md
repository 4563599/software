# 桌面小工具 Rust 版

适用于 Windows 10 / 11 x64，沿用 C、AS、T 和扳手四个按钮。T Notes 仍使用原网页，开发工具继续用原 WinForms 窗口。使用 T Notes 需要安装 Microsoft Edge 或 Chrome，开发工具需要系统自带的 Windows PowerShell 5.1。Android 功能沿用本机 SDK、ADB 和 aapt。不需要安装 Node.js。

## 启动和安装

完整解压后，在解压目录操作。直接启动 `bin\desktop-tools.exe` 可运行悬浮栏，不会写入开机启动项。旧版与 Rust 版共用一个悬浮栏实例，旧版仍在运行时应从其右键菜单选择“退出悬浮按钮”。已有的 T Notes 本地服务正常时会继续使用它。

在解压目录的 PowerShell 中运行以下命令可预览当前用户的安装变更。

```powershell
.\Install.ps1 -WhatIf
```

确认后运行 `.\Install.ps1`。脚本将文件按版本放到 `%LOCALAPPDATA%\DesktopToolsRust\versions`，创建“桌面小工具 (Rust)”快捷方式，备份并切换原启动项，停用识别出的旧版守护和后端计划任务。安装时不会结束当前程序。**装完双击桌面的“桌面小工具 (Rust)”就换成新版**：它会先关掉还在运行的旧版悬浮栏、守护进程和笔记后台，再自己启动，不用注销；不双击则下次登录生效。遇到未识别的启动项或任务，脚本会停止并提示。

更新时从新解压的包运行同一个安装脚本。运行 `.\Restore.ps1` 可回到上一个安装版本，运行 `.\Restore.ps1 -Legacy` 可恢复首次安装前的启动设置。恢复同样是双击快捷方式或下次登录生效（换回的版本如果还没有这个功能，要先手动退出正在运行的版本）。

换版本时，打开着的随手记窗口会一起关掉，有没保存的内容会先询问；收起来的开发工具窗口也会关掉，正在执行任务或没有收起时保留，要自己退出再打开才是新版。只替换同一个 `versions` 目录里的其他版本，直接解压运行的绿色版和 PowerShell 旧版不受影响。
版本切换不删除笔记、配置、备份或旧程序。更新由用户选择本地包执行，没有联网自动升级。

## 数据和界面

- 悬浮栏沿用 248 × 68 的原尺寸，按钮位置、文字、图标、悬停、按下和进度动画在构建时使用原 GDI+ 绘图逻辑生成。拖动后继续保存到 `%LOCALAPPDATA%\TNotes\toolbar.json`。
- T 按钮打开、收起或恢复专用浏览器窗口。点关闭按钮收起窗口，按住 Shift 再点关闭或从右键菜单退出可真正关闭窗口。右键菜单也能退出开发工具或悬浮栏。通过启动项运行时，退出悬浮栏会保留后台笔记服务。
- 笔记沿用 `%LOCALAPPDATA%\TNotes`、本地端口 47321、原有加密格式和 Windows 当前用户的 DPAPI 登录会话。服务配置和 CA 分别从数据目录中的 `server.json` 和 `server-ca.pem` 读取。安装包不包含这些文件，也不包含本机的笔记、AI 记录或浏览器配置。
- 右键菜单的“收起 30 分钟后自动退出”默认关闭。勾选后，T 笔记和开发工具收起满 30 分钟会真正退出，释放内存，下次打开稍慢。T 笔记有未保存内容时会先询问；开发工具正在操作手机，或日志、预览等窗口还开着时不退出。
- Claude 对话存档、Codex 导出、AI 记录同步、语法学习和“加入题库”都由笔记服务完成。Codex 的数据库只读打开，用 Windows 自带的 SQLite 读取。存档、同步状态和服务器上的加密内容与原 Node 组件逐字节兼容，新旧版本和多台电脑可以混用。
- 开发工具“更多工具”里的手机功能由 `desktop-phone.exe` 完成：它直接和 adb 服务通信，不用每次启动 `adb.exe`，界面是只在本机打开的网页窗口（`127.0.0.1`，每次启动换一把钥匙）。窗口关掉几秒后它自己退出，平时不占内存。在手机上不安装任何东西。
- C 和 AS 需要用户确认。强制关闭程序可能造成未保存的工作丢失。AS 按进程创建时间和 PID 复核目标。C 继续使用原版需要管理员授权的清理脚本。

## 五阶段的实现范围

| 阶段 | 已接入的 Rust 功能 | 保留的组件 |
| --- | --- | --- |
| 1 | Win32 悬浮栏、托盘、拖动、启动、守护、窗口管理、AS 进程筛选与关闭 | 原图标与绘制素材、AI 进程清理脚本 |
| 2 | 本地 HTTP 接口、缓存、备份、DPAPI、TLS 同步转发、Claude 对话归档、Codex 导出、AI 记录同步、语法学习 | 原网页加密和编辑器、原有远端服务 |
| 3 | ADB 和 aapt 调用、设备与任务解析、APK 参数和结果、截图拼接计算、Gradle 匹配（默认不启用，见下） | WinForms 窗口及部分操作编排 |
| 4 | 蓝牙帧检查、网络日志解析、综合日志排序、会话解析等原生 DLL 接口 | 原 C# 窗口、协议说明、部分配对及会话整理 |
| 手机助手 | adb 通信、投屏和操控、应用、文件、进程、性能、日志、命令行、布局、网页调试、端口转发、无线连接、模拟器 | 入口在 WinForms 的“更多工具”窗口 |
| 5 | Windows 发布程序、启动和服务自检 | PowerShell 构建、打包、安装和回退脚本 |

每次解析都启动 `desktop-android.exe` 比在窗口内完成慢（实测约 70 毫秒对 2 毫秒），因此开发工具默认使用窗口内的 PowerShell 解析。HTTP 日志块和蓝牙帧默认也在 C# 中解析，省去 JSON 转换。对照测试通过 `DESKTOP_RUST_ANDROID=1` 和 `DESKTOP_RUST_LOGS_ALL=1` 启用对应的 Rust 实现。

## 从源码构建和验证

在仓库的 `desktop-rust` 目录执行。需要稳定版 Rust、rustfmt、Clippy 与 Windows 工具链。GNU 工具链需要 PATH 中有 MinGW-w64 的 `as.exe` 和 `dlltool.exe`，也可放到 `build\mingw64\bin`。没有 MinGW 时，可用 `rustup component add llvm-tools` 安装 LLVM 工具，把其中的 `llvm-ar.exe` 复制为 PATH 中的 `dlltool.exe`，构建脚本会自动改用 `rust-lld` 链接。无需设置全局环境变量。

```powershell
.\Build.ps1
python.exe .\notes\tests\compatibility.py .\target\release\tnotes-backend.exe
python.exe .\tests\release.py
```

`Build.ps1` 执行格式检查、Clippy、Rust 测试、发布构建、隐藏窗口自检、模拟 Android 及日志双路径对照，并生成 `dist\DesktopTools-Rust.zip` 和校验文件。依赖已缓存时可加 `-Offline`。DPAPI 测试需要正常登录的 Windows 用户。兼容测试另需 Python、Node.js、Playwright、Chrome 和 OpenSSL，可使用 Git for Windows 附带的 OpenSSL。测试使用临时资料库、本地随机端口和测试证书。

可使用 `bin\desktop-tools.exe --self-test` 仅测试隐藏窗口和渲染，无需退出旧版。集成测试不执行真实进程清理，不修改实际设备。正式切换前，建议在目标机器上核对显示缩放、托盘、设备操作和开机启动。
