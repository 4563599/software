# 界面验证：检查手机、读控件位置、量图片。只读取，不点手机。
#   python -I ui_check.py check   仓库目录 [包名]
#   python -I ui_check.py dump    输出目录 名字 [倍率]
#   python -I ui_check.py measure 图片.png x0 y0 x1 y1 [再写几组 x0 y0 x1 y1] [倍率]
#   python -I ui_check.py bands   图片.png x y0 y1 [倍率]    沿一条竖线量每张卡片的高度和间距
#   python -I ui_check.py png     图片.webp 输出.png
# 连着多台设备时，自动用正在显示 App 的那台；也可以用环境变量 ANDROID_SERIAL 指定。
import datetime
import os
import re
import shutil
import struct
import subprocess
import sys
import zlib

sys.stdout.reconfigure(encoding="utf-8")
SCALE = 1.44  # 750 宽设计图 → 1080 宽手机
PKG = "cn.enplus.chargein"


def adb(*args):
    exe = shutil.which("adb") or os.path.expandvars(r"%LOCALAPPDATA%\Android\Sdk\platform-tools\adb.exe")
    return subprocess.run([exe, *args], capture_output=True).stdout


def text(*args):
    return adb(*args).decode("utf-8", "replace")


def pick(pkg=PKG):
    devices = re.findall(r"^(\S+)\s+(device|unauthorized|offline)\b", text("devices"), re.M)
    serial = os.environ.get("ANDROID_SERIAL")
    ready = [d for d, state in devices if state == "device" and serial in (None, "", d)]
    if len(ready) > 1:
        ready = [d for d in ready if re.search(r"mCurrentFocus=.* " + re.escape(pkg) + "/",
                                               text("-s", d, "shell", "dumpsys", "window"))]
    if len(ready) != 1:
        sys.exit(f"手机：{devices or '没有连接'}，没找到唯一一台正在显示 {pkg} 的，请打开页面或设置 ANDROID_SERIAL")
    os.environ["ANDROID_SERIAL"] = ready[0]
    return ready[0]


def check(repo, pkg=PKG):
    print("手机：", pick(pkg))
    print("屏幕：", text("shell", "wm", "size").split()[-1], "（宽不是 1080 时倍率按 宽/750 算）")
    window = text("shell", "dumpsys", "window")
    print("锁屏：", "是" if "isKeyguardShowing=true" in window else "否")
    focus = re.search(r"mCurrentFocus=.*?(\S+)}", window)
    print("当前页面：", focus.group(1) if focus else "未知")
    found = re.search(r"lastUpdateTime=(.+)", text("shell", "dumpsys", "package", pkg))
    if not found:
        print("App：没有安装", pkg)
        return
    installed = datetime.datetime.strptime(found.group(1).strip(), "%Y-%m-%d %H:%M:%S")
    names = subprocess.run(["git", "-C", repo, "status", "--porcelain", "-uall", "-z", "--", "app/src/main"],
                           capture_output=True).stdout.decode("utf-8", "replace").split("\0")
    newer = []
    for name in names:
        path = os.path.join(repo, name[3:])
        if name[3:] and os.path.isfile(path):
            changed = datetime.datetime.fromtimestamp(os.path.getmtime(path))
            if changed > installed:
                newer.append(name[3:])
    print("App 安装时间：", installed)
    print("安装后又改过的文件：", newer or "没有（只看未提交的文件）")


def dump(out, name, scale=SCALE):
    pick()
    os.makedirs(out, exist_ok=True)
    png = os.path.join(out, name + ".png")
    with open(png, "wb") as f:
        f.write(adb("exec-out", "screencap", "-p"))
    xml = text("exec-out", "uiautomator", "dump", "/dev/tty")
    if "<node" not in xml:
        sys.exit("读不到控件，页面可能一直在动，等停下来再试：" + xml[:200])
    print("截图：", png)
    print("id | 文字 | 左 上 右 下 | 手机宽x高 | 换算成设计图宽x高")
    for node in re.findall(r"<node [^>]*>", xml):
        def get(key):
            m = re.search(r'\s' + key + r'="([^"]*)"', node)
            return m.group(1) if m else ""
        x0, y0, x1, y1 = map(int, re.findall(r"-?\d+", get("bounds")))
        label = get("resource-id").split("/")[-1]
        if x1 > x0 and y1 > y0 and (label or get("text")):
            w, h = x1 - x0, y1 - y0
            print(f"{label} | {get('text')[:40]} | {x0} {y0} {x1} {y1} | {w}x{h} | {w / scale:.0f}x{h / scale:.0f}")


def load(path):
    data = open(path, "rb").read()
    if data[:4] != b"\x89PNG":
        sys.exit("只能量 PNG 图片，先用 png 命令转换")
    pos, body = 8, b""
    while pos < len(data):
        size, kind = struct.unpack(">I4s", data[pos:pos + 8])
        chunk = data[pos + 8:pos + 8 + size]
        pos += 12 + size
        if kind == b"IHDR":
            w, h, depth, color, _, _, lace = struct.unpack(">IIBBBBB", chunk)
        elif kind == b"IDAT":
            body += chunk
    if depth != 8 or lace or color not in (2, 6):
        sys.exit("不支持这种 PNG，先另存成普通的 24 或 32 位 PNG")
    bpp = 3 if color == 2 else 4
    raw, step = zlib.decompress(body), w * bpp
    rows, prev = [], bytearray(step)
    for y in range(h):
        mode = raw[y * (step + 1)]
        line = bytearray(raw[y * (step + 1) + 1:(y + 1) * (step + 1)])
        for x in range(step) if mode else ():
            a = line[x - bpp] if x >= bpp else 0
            b = prev[x]
            if mode == 1:
                add = a
            elif mode == 2:
                add = b
            elif mode == 3:
                add = (a + b) >> 1
            else:
                c = prev[x - bpp] if x >= bpp else 0
                pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                add = a if pa <= pb and pa <= pc else b if pb <= pc else c
            line[x] = (line[x] + add) & 255
        rows.append(line)
        prev = line
    return w, h, lambda x, y: tuple(rows[y][x * bpp:x * bpp + 3])


def to_png(src, dst):
    code = ("$ErrorActionPreference='Stop'; Add-Type -AssemblyName PresentationCore; $s=[IO.File]::OpenRead($env:UI_SRC);"
            "$d=[Windows.Media.Imaging.BitmapDecoder]::Create($s,'PreservePixelFormat','OnLoad');"
            "$f=New-Object Windows.Media.Imaging.FormatConvertedBitmap $d.Frames[0],([Windows.Media.PixelFormats]::Bgr24),$null,0;"
            "$e=New-Object Windows.Media.Imaging.PngBitmapEncoder; $e.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($f));"
            "$w=[IO.File]::Create($env:UI_DST); $e.Save($w); $w.Close(); $s.Close(); \"$($f.PixelWidth)x$($f.PixelHeight)\"")
    env = dict(os.environ, UI_SRC=os.path.abspath(src), UI_DST=os.path.abspath(dst))
    done = subprocess.run(["powershell", "-NoProfile", "-Command", code], env=env, capture_output=True)
    if done.returncode:
        sys.exit("转换失败：" + done.stderr.decode("gbk", "replace")[:300])
    size = done.stdout.decode().strip()
    print("已转成 PNG：", dst, size, f"倍率 {1080 / int(size.split('x')[0]):.3f}（整张图就是屏幕宽时）")


def bands(path, x, y0, y1, scale=SCALE):
    w, h, px = load(path)
    y1 = min(y1, h)

    def near(a, b):  # 压缩过的设计图有杂点，差 4 以内算同一种颜色
        return max(abs(a[i] - b[i]) for i in range(3)) <= 4

    parts = []  # [颜色, 上, 下]
    for y in range(y0, y1):
        row = [px(min(max(x + d, 0), w - 1), y) for d in range(-2, 3)]
        c = tuple(sorted(p[i] for p in row)[2] for i in range(3))
        if parts and near(parts[-1][0], c):
            parts[-1][2] = y + 1
        else:
            parts.append([c, y, y + 1])
    merged = []
    for part in parts:  # 边缘过渡和杂点不到 3 行，去掉后把同色的连起来
        if part[2] - part[1] < 3:
            continue
        if merged and near(merged[-1][0], part[0]):
            merged[-1][2] = part[2]
        else:
            merged.append(part)
    print("颜色 | 上 下 | 高 | 换算成手机的高")
    for c, top, bottom in merged:
        print(f"#{'%02X%02X%02X' % c} | {top} {bottom} | {bottom - top} | {(bottom - top) * scale:.0f}")


def measure(image, x0, y0, x1, y1, scale=SCALE):
    w, h, px = image
    x1, y1 = min(x1, w), min(y1, h)
    bg = px(x0, y0)
    blocks, ink = [], bg
    for y in range(y0, y1):
        hit = []
        for x in range(x0, x1):
            c = px(x, y)
            far = max(abs(c[i] - bg[i]) for i in range(3))
            if far > 24:
                hit.append(x)
                if far > max(abs(ink[i] - bg[i]) for i in range(3)):
                    ink = c
        if not hit:
            continue
        if blocks and y - blocks[-1][3] <= 3:
            last = blocks[-1]
            last[0], last[2], last[3] = min(last[0], hit[0]), max(last[2], hit[-1] + 1), y + 1
        else:
            blocks.append([hit[0], y, hit[-1] + 1, y + 1])
    print(f"区域 {x0} {y0} {x1} {y1}，图片 {w}x{h}，背景 #{'%02X%02X%02X' % bg}，内容颜色 #{'%02X%02X%02X' % ink}")
    for b in blocks:
        print("左 上 右 下", *b, f"宽高 {b[2] - b[0]}x{b[3] - b[1]}", f"× {scale} =", *(round(v * scale) for v in b))


if __name__ == "__main__":
    cmd, rest = (sys.argv[1] if len(sys.argv) > 1 else ""), sys.argv[2:]
    if cmd == "check" and rest:
        check(*rest[:2])
    elif cmd == "dump" and len(rest) >= 2:
        dump(rest[0], rest[1], *map(float, rest[2:3]))
    elif cmd == "measure" and len(rest) >= 5:
        nums = rest[1:]
        rate = float(nums.pop()) if len(nums) % 4 == 1 else SCALE
        if len(nums) % 4:
            sys.exit("每组要 4 个数：x0 y0 x1 y1")
        image = load(rest[0])
        for i in range(0, len(nums), 4):
            measure(image, *map(int, nums[i:i + 4]), rate)
    elif cmd == "bands" and len(rest) >= 4:
        bands(rest[0], *map(int, rest[1:4]), *map(float, rest[4:5]))
    elif cmd == "png" and len(rest) == 2:
        to_png(*rest)
    else:
        sys.exit("用法见文件开头")
