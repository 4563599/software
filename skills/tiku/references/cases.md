# 写案例并加进“开发案例”App

项目就在本仓库的 `interview` 文件夹，和这个技能在一起，例如 `D:\tools\codex\software\interview`。改完直接用 Git 提交，用户说了才提交、上传；仓库是公开的，不写密码和公司的内容。电脑上用 `run.bat 编号` 运行，手机 App 叫“开发案例”（包名 `com.demo.cases`），两边是同一份代码。

## 1. 先看有没有现成的

在 `tools/cases.txt` 里搜关键字。有同一个例子的就用它，不新写，直接到第 6 步。

## 2. 写案例

编号接着同一个字母往后排。文件名是 `编号_英文名`。

| 字母 | 分组（cases.txt 第二列） | 代码放在 | cases.txt 第三列 |
| --- | --- | --- | --- |
| J | Java 基础、集合 | `cases/src/main/java/com/demo/basics`、`collections` | `java/com/demo/basics/J20_名字.java` |
| T | 多线程 | `cases/src/main/java/com/demo/threads` | `java/com/demo/threads/T12_名字.java` |
| V | 虚拟机 | `cases/src/main/java/com/demo/jvm` | 同上的写法 |
| S | 算法与数据结构 | `cases/src/main/java/com/demo/algorithms` | 同上的写法 |
| D | 设计模式 | `cases/src/main/java/com/demo/patterns` | 同上的写法 |
| N | 网络 | `cases/src/main/java/com/demo/network` | 同上的写法 |
| K | Kotlin | `cases/src/main/kotlin`，包名 `com.demo.k23`（编号小写），`main` 写在最外层 | `kotlin/K23_名字.kt` |
| A | 四大组件与基础、消息机制与异步、界面与动画、性能优化、系统与进程通信、框架原理与架构 | `app/src/main/java/com/demo/cases`，继承 `CasePage` | `A57_名字`（只写类名） |

- 照着同类里相近的案例写，例如 `T11_SyncScenes.java`、`K22_Loops.kt`、`A54_Mvx.kt`。A 类先看 `CasePage.kt` 有哪些现成的方法。
- 开头的注释写三行：编号和标题、“场景：……”、“看什么：……”。最重要的几行，写上 `// 关键：……`，App 的“看代码”会标黄。
- 分段标题打印成 `== 标题 ==`，错误写法那行以 `×` 开头，正确写法以 `√` 开头，App 会着色。
- J 到 K 类只用标准库（K 类还可以用协程库），整个案例几秒内跑完。停不下来的线程设成守护线程，不然页面一直显示“正在运行”。
- App 里不能出现“面试题、题目、题库、答案”这些词，代码和注释也会显示在 App 里。
- 新开了文件夹（包名），或者 K 排到 30 以后，在 `app/proguard-rules.pro` 的“按名字找 main 方法”那一行补上。
- 用写文件的工具保存。`.java` 运行过一次就会被公司软件加密，直接读是乱码，用 `git diff --no-index /dev/null 文件` 看，要改就整个重写。

## 3. 登记

| 文件 | 加什么 |
| --- | --- |
| `tools/cases.txt` | 一行，用 Tab 隔开：编号、分组、文件、标题、看什么。插在同一个字母的最后 |
| `app/src/main/assets/cases.txt` | 和上面完全一样 |
| `tools/questions.txt` | `编号`、Tab、题库里的题目；几道题用“；”隔开 |
| `README.md` | 清单表格加一行，改分组标题里的“（n 个）”和第三行的总数 |
| `app/src/main/assets/computer.txt` | 只有手机上跑不了的才加：编号、Tab、原因。README 的“只能在电脑上运行”也加一行 |

## 4. 在电脑上运行

`run.bat 编号`，跑三次，看结果是不是每次都说明同一个道理。A 类不能在电脑上运行，也不要用 `run.bat` 测：它会直接打开用户的手机。

## 5. 打包，在临时模拟器上试

```bash
bash D:/tools/codex/software/skills/tiku/scripts/try-app.sh T12 <临时文件夹>
```

脚本检查登记有没有漏、打包、启动一个自己的临时模拟器、打开这个案例，打印屏幕上的文字，截图存成 `<临时文件夹>/T12.png`，最后关掉并删除模拟器。大约三四分钟（大半是模拟器开机），放到后台运行，同时去写讲解。它不碰用户的手机。

手机上的结果可能和电脑不同（更慢，或者没加 `volatile` 也停了），讲解里要写明。A 类有按钮的，脚本只打开页面；加 `--keep` 会留着模拟器，自己点完按钮再照它最后一行说的关掉。

## 6. 写讲解

照 SKILL.md 的“讲解和案例要一致”写题目文件。写完核对：讲解里的每一行 Java、Kotlin 代码在案例文件里都找得到；运行结果和真实输出一样。

## 7. 装到手机

先看手机的状态，只读不点：

```bash
adb devices
adb -s 手机编号 shell dumpsys window policy | grep -m1 showing=
```

- 连着，并且 `showing=false`（已解锁）：告诉用户手机上要点“继续安装”，然后 `adb -s 手机编号 install -r app/build/outputs/apk/debug/app-debug.apk`。
- 没连，或者锁着：不要装，会失败。请用户插上数据线、解锁，再运行 `D:\tools\codex\software\interview\run.bat install`。
- 不要在用户的手机上点按钮、打开页面。
