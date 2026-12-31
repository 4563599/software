#!/usr/bin/env bash
# 打包“开发案例”App，在自己的临时模拟器上打开一个案例，打印屏幕上的文字并截图。不碰用户的手机。
# 用法：try-app.sh 编号 临时文件夹 [--keep]      --keep：留着模拟器，自己接着点
set -u
export MSYS_NO_PATHCONV=1
id=${1:?用法：try-app.sh 编号 临时文件夹 [--keep]}
out=$(cygpath -u "${2:?用法：try-app.sh 编号 临时文件夹 [--keep]}")
keep=${3:-}
home=$(cygpath -u "${INTERVIEW_HOME:-$(dirname "$(readlink -f "$0")")/../../../interview}")      # 案例项目和这个技能在同一个仓库里
sdk=$(cygpath -u "${ANDROID_HOME:-D:/tools/android/sdk}")
adb="$sdk/platform-tools/adb.exe"
assets="$home/app/src/main/assets"
apk="$home/app/build/outputs/apk/debug/app-debug.apk"
mkdir -p "$out"
cd "$home" || exit 1

# ---------- 登记有没有漏 ----------
bad=0
wrong() { echo "× $1"; bad=1; }
cmp -s tools/cases.txt "$assets/cases.txt" || wrong "tools/cases.txt 和 assets/cases.txt 不一样"
line=$(grep "^$id"$'\t' tools/cases.txt) || wrong "cases.txt 里没有 $id"
[ "$(awk -F'\t' '{print NF}' <<< "$line")" = 5 ] || wrong "cases.txt 里 $id 那一行不是 5 列"
grep -q "^$id"$'\t' tools/questions.txt || wrong "questions.txt 里没有 $id"
grep -q "^| $id |" README.md || wrong "README.md 的清单里没有 $id"
total=$(grep -c . tools/cases.txt)
grep -q "^$total 个" README.md || wrong "README.md 开头的总数不是 $total"
group=$(cut -f2 <<< "$line")
count=$(cut -f2 tools/cases.txt | grep -cxF "$group")
grep -qxF "### $group（$count 个）" README.md || wrong "README.md 里“$group”的个数不是 $count"
grep -qE '面试|题目|题库|答案' "$assets/cases.txt" && wrong "App 的清单里有“面试、题目、题库、答案”这类词"
[ $bad = 0 ] || exit 1
echo "√ 登记齐全：$(cut -f1,4 <<< "$line")"

# ---------- 打包，同时启动模拟器 ----------
java=$(ls -d /d/tools/java/java17 2>/dev/null || cygpath -u "$JAVA_HOME")
( JAVA_HOME=$(cygpath -w "$java") ./gradlew.bat :app:assembleDebug --console=plain > "$out/gradle.log" 2>&1 ) & build=$!

port=5590
while netstat -ano | grep -qE "127\.0\.0\.1:($port|$((port + 1))) .*LISTENING"; do port=$((port + 2)); done
serial=emulator-$port
avd="$out/avd"
image=$(cd "$sdk" && ls -d system-images/*/*/x86_64 2>/dev/null | tail -1)
[ -n "$image" ] || { echo "× 没有模拟器镜像"; wait $build; exit 1; }
mkdir -p "$avd/case.avd"
printf 'path=%s\ntarget=%s\n' "$(cygpath -w "$avd/case.avd")" "$(cut -d/ -f2 <<< "$image")" > "$avd/case.ini"
cat > "$avd/case.avd/config.ini" <<EOF
AvdId=case
abi.type=x86_64
hw.cpu.arch=x86_64
hw.cpu.ncore=2
hw.ramSize=2048
hw.lcd.width=1080
hw.lcd.height=2340
hw.lcd.density=440
hw.gpu.enabled=yes
hw.gpu.mode=swiftshader_indirect
disk.dataPartition.size=2G
image.sysdir.1=$image/
tag.id=$(cut -d/ -f3 <<< "$image")
EOF
ANDROID_AVD_HOME=$(cygpath -w "$avd") "$sdk/emulator/emulator.exe" -avd case -port $port -no-window -no-audio -no-boot-anim -no-snapshot -gpu swiftshader_indirect > "$out/emulator.log" 2>&1 & emulator=$!

phone() { timeout 20 "$adb" -s $serial "$@"; }
close() {
    phone emu kill > /dev/null 2>&1
    for _ in $(seq 1 15); do kill -0 $emulator 2>/dev/null || break; sleep 1; done
    kill $emulator 2>/dev/null
    sleep 1
    rm -rf "${avd:?}"
}
[ "$keep" = --keep ] || trap close EXIT

wait $build || { echo "× 打包失败"; grep -E "error:|^e: |FAILED|went wrong" -A3 "$out/gradle.log" | head -20; trap close EXIT; exit 1; }
source=$(cut -f3 <<< "$line")
case $id in A*) source="com/demo/cases/$source.kt" ;; *) source=${source#*java/}; source=${source#kotlin/} ;; esac
unzip -p "$apk" "assets/$source" > "$out/source.txt"
head -c 12 "$out/source.txt" | grep -qa '^%TSD' && echo "× 包里的源码是加密的，App 里“看代码”会是乱码"
[ -s "$out/source.txt" ] || echo "× 包里没有源码 $source"
grep -nE '面试题|题目|题库|答案' "$out/source.txt" && echo "× 上面这几行有不能出现在 App 里的词"
echo "√ 打包好了：$(cygpath -w "$apk")"

# ---------- 打开案例 ----------
shows() { phone shell dumpsys window 2>/dev/null | grep mCurrentFocus | grep -q "$1"; }
open() { phone shell am start -W -n com.demo.cases/com.demo.MainActivity --activity-clear-top -e id "$id" | grep -E "Error|Status"; }
screen() { phone shell uiautomator dump /sdcard/u.xml > /dev/null 2>&1; phone shell cat /sdcard/u.xml 2>/dev/null | grep -oE ' text="[^"]+"' | sed -e 's/^ text="//' -e 's/"$//' -e 's/&#10;/\n/g' -e 's/&lt;/</g' -e 's/&gt;/>/g' -e 's/&quot;/"/g' -e 's/&amp;/\&/g'; }
for _ in $(seq 1 80); do [ "$(timeout 5 "$adb" -s $serial shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ] && break; sleep 3; done
phone shell settings put global hide_error_dialogs 1        # 模拟器刚启动很卡，不让“系统界面没有响应”挡住页面
timeout 90 "$adb" -s $serial install -r "$(cygpath -w "$apk")" | tail -1
# 说“开机完成”时画面可能还没出来，这时截图是黑的：等到有窗口显示再打开案例
for _ in $(seq 1 30); do
    phone shell "input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard" > /dev/null 2>&1
    shows '/' && break
    sleep 3
done
open
for _ in $(seq 1 20); do shows com.demo.cases && break; sleep 2; done
shows com.demo.cases || echo "× 案例的页面没有显示出来"
sleep 3
for _ in $(seq 1 20); do
    text=$(screen)
    case $id in A*) [ -n "$text" ] && break ;; esac
    grep -q "^$id"$'\t' "$assets/computer.txt" && [ -n "$text" ] && break
    grep -q "运行完了" <<< "$text" && break
    sleep 2
done
phone exec-out screencap -p > "$out/$id.png"
echo "---------- 屏幕上的文字 ----------"
echo "$text"
echo "----------------------------------"
crash=$(phone logcat -d -b crash | grep -c "com.demo")
[ "$crash" = 0 ] && echo "√ 没有闪退" || echo "× App 闪退了，看 adb -s $serial logcat -b crash"
echo "截图：$(cygpath -w "$out/$id.png")"
[ "$keep" = --keep ] && echo "模拟器还开着：$serial。用完运行 adb -s $serial emu kill，再删掉 $(cygpath -w "$avd")"
exit 0
