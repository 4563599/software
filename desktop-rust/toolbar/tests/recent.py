"""Use the small round button of the bar on a desktop of its own that nobody sees.

Build the workspace, then run this script with the path of desktop-tools.exe. The bar
and a copy of the dev tools get names, settings and data of their own, and no phone is
found, so the tools in use and connected phones are left alone.
"""
import argparse
import ctypes as c
import ctypes.wintypes as w
import json
import os
from pathlib import Path
import shutil
import struct
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT.parent / "desktop"
sys.path.insert(0, str(ROOT / "screen/tests"))
from tools import CLOSE, KEY, OVERLAY, Picture, SHOW, Stage, click, gdi, gone, kernel, post, rect, until, user, window

BAR, BUTTON, CONVERTER, TOOLS = "DesktopToolsRust.Bar.Test", "DesktopToolsRust.Recent.Test", "进制转换", "开发工具"
ASSISTANT, PROFILE = "DesktopToolsRust.Assistant.Test", "ClaudeHelp.ProfileWindow.Test"
COPY_DATA, RIGHT_UP, MENU = 0x4A, 0x205, "#32768"
ESC, ENTER, UP = 0x1B, 0x0D, 0x26
# The middle of the green point, as red, green and blue, and where it is on the button.
OPEN, POINT = (22, 163, 74), (36, 7)
FOUND = c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
user.EnumWindows.argtypes = [FOUND, w.LPARAM]
user.GetWindowTextW.argtypes = [w.HWND, w.LPWSTR, c.c_int]
user.PrintWindow.argtypes = [w.HWND, w.HANDLE, w.UINT]
user.SetWindowPos.argtypes = [w.HWND, w.HANDLE] + [c.c_int] * 4 + [w.UINT]
user.IsWindow.argtypes = [w.HWND]
kernel.CreateJobObjectW.restype = w.HANDLE
kernel.AssignProcessToJobObject.argtypes = [w.HANDLE, w.HANDLE]
kernel.TerminateJobObject.argtypes = [w.HANDLE, w.UINT]
gdi.GetPixel.argtypes = [w.HANDLE, c.c_int, c.c_int]
gdi.GetPixel.restype = w.DWORD


def titled(start):
    """The windows that can be seen whose title begins with something, minimized ones too."""
    found, text = [], c.create_unicode_buffer(200)

    def each(one, _):
        user.GetWindowTextW(one, text, 200)
        if user.IsWindowVisible(one) and text.value.startswith(start):
            found.append(one)
        return True
    user.EnumWindows(FOUND(each), 0)
    return found


def opened(start, seconds=30):
    return until(lambda: next((one for one in titled(start) if not user.IsIconic(one)), None), f"{start} is open", seconds)


class Bar:
    # Everything the bar starts belongs to this job and ends with it.
    job = kernel.CreateJobObjectW(None, None)

    def __init__(self, stage, data):
        self.stage, self.data = stage, data
        self.start()

    def start(self):
        self.process = self.stage.start("--bar", tools=False)
        assert kernel.AssignProcessToJobObject(self.job, self.process)
        self.window = window(BAR)
        self.button = until(lambda: user.FindWindowW(BUTTON, None), "the round button is made")

    def restart(self, **settings):
        kernel.TerminateProcess(self.process, 0)
        gone(BAR)
        if settings:
            path = self.data / "toolbar.json"
            path.write_text(json.dumps(json.loads(path.read_text("utf-8")) | settings), "utf-8")
        self.start()

    def shown(self):
        return bool(user.IsWindowVisible(self.button))

    def saved(self):
        """The settings. Not to be asked for while the bar writes them: some file protection then keeps the old ones."""
        time.sleep(0.3)
        return json.loads((self.data / "toolbar.json").read_text("utf-8"))

    def used(self, tool, answer=1):
        """Says that a tool was used, as the dev tools do."""
        text = c.create_unicode_buffer(f"used:{tool}")
        said = struct.pack("PI4xP", 0, 2 * len(text.value), c.addressof(text))
        assert user.SendMessageW(self.window, COPY_DATA, 0, said) == answer
        if answer:
            assert self.saved()["Recent"]["Tool"] == tool

    def press(self):
        # The bar drops what comes while it is at work, so it has to have finished: its card is gone.
        until(lambda: not self.card(), "the bar is ready", 40)
        time.sleep(0.05)
        click(self.button, 22, 22)

    def card(self):
        return any(user.GetWindow(one, 4) == self.window for one in visible("Static"))

    def point(self, target=None):
        """The colour at the place of the green point."""
        dc = gdi.CreateCompatibleDC(None)
        head = struct.pack("<IiiHHIIiiII", 40, 44, -44, 1, 32, 0, 0, 0, 0, 0, 0)
        bits = c.c_void_p()
        gdi.SelectObject(dc, gdi.CreateDIBSection(dc, head, 0, c.byref(bits), None, 0))
        user.PrintWindow(target or self.button, dc, 2)
        color = gdi.GetPixel(dc, *POINT)
        gdi.DeleteDC(w.HANDLE(dc))
        return color & 255, color >> 8 & 255, color >> 16 & 255

    def open(self, wanted=True):
        until(lambda: (self.point() == OPEN) == wanted, f"the green point: {wanted}", 15)


def visible(name):
    found, text = [], c.create_unicode_buffer(60)

    def each(one, _):
        user.GetClassNameW(w.HWND(one), text, 60)
        if user.IsWindowVisible(one) and text.value == name:
            found.append(one)
        return True
    user.EnumWindows(FOUND(each), 0)
    return found


def assistant(bar):
    """The fixed button starts only the fixture and toggles the same window."""
    button = window(ASSISTANT)
    left, top, *_ = rect(bar.window)
    assert rect(button) == (left + 12, top - 38, 44, 44)
    assert not bar.shown() and not visible(PROFILE) and bar.point(button) != OPEN
    click(button, 22, 22)
    click(button, 22, 22)
    one = window(PROFILE)
    until(lambda: not bar.card() and bar.point(button) == OPEN, "assistant open")
    assert not user.IsIconic(one)
    click(button, 22, 22)
    until(lambda: user.IsIconic(one), "assistant minimized")
    assert bar.point(button) == OPEN
    click(button, 22, 22)
    until(lambda: not user.IsIconic(one) and not bar.card(), "assistant restored")
    assert visible(PROFILE) == [one] and not bar.shown()
    post(one, CLOSE)
    gone(PROFILE)
    until(lambda: bar.point(button) != OPEN, "assistant closed")


def again(bar):
    """A tool that ends by itself starts once more with each click."""
    assert not bar.shown(), "Nothing was used yet"
    bar.used("Nonsense", 0)
    assert not bar.shown()
    bar.used("Color")
    until(bar.shown, "the button shows itself")
    (left, top, wide, high), (x, y, *size) = rect(bar.window), rect(bar.button)
    assert size == [44, 44] and (x, y) == (left + 192, top - 38), (left, top, x, y)
    for _ in range(2):
        bar.press()
        overlay = window(OVERLAY)
        post(overlay, KEY, ESC)
        gone(OVERLAY)
    assert bar.point() != OPEN
    # The menu of the bar comes from this button too. The fourth entry from the end takes it away and brings it back.
    for wanted in False, True:
        post(bar.button, RIGHT_UP)
        until(lambda: visible(MENU), "the menu")
        for key in UP, UP, UP, ENTER:
            post(bar.window, KEY, key)
        until(lambda: bar.shown() == wanted, f"the button is shown: {wanted}")
        assert bar.saved()["ShowRecent"] == wanted
        if (bar.stage.folder / "home/claude-help.exe").exists():
            assert user.IsWindowVisible(window(ASSISTANT))


def windows(bar):
    """A window of the dev tools, which are not running yet, opens alone, is put away, comes back and opens again."""
    bar.used("Number")
    bar.press()
    until(bar.card, "the card while it opens")
    converter = opened(CONVERTER)
    [tools] = titled(TOOLS)
    assert user.IsIconic(tools), "The window of the dev tools stays away"
    saved = bar.saved()["Recent"]
    assert saved["Tool"] == "Number" and saved["Window"] == converter, saved
    bar.open()
    bar.press()
    until(lambda: user.IsIconic(converter), "the converter is put away")
    bar.open()
    bar.press()
    until(lambda: not user.IsIconic(converter), "the converter is back")
    # Behind another window it comes to the front instead of going away.
    left, top, wide, high = rect(converter)
    middle = w.POINT(left + wide // 2, top + high // 2)
    # Not a window of the stage: a point on a plain picture counts as one of what is behind it.
    cover = user.CreateWindowExW(8, "EDIT", "Cover", 0x90000000, left - 20, top - 20, wide + 40, high + 40, None, None, None, None)
    user.SetWindowPos(cover, -2, 0, 0, 0, 0, 0x13)
    user.WindowFromPoint.argtypes, user.WindowFromPoint.restype = [w.POINT], w.HWND
    user.GetAncestor.argtypes, user.GetAncestor.restype = [w.HWND, w.UINT], w.HWND
    seen = lambda: user.GetAncestor(user.WindowFromPoint(middle), 2)
    assert seen() == cover, (seen(), cover, converter)
    bar.press()
    until(lambda: seen() == converter, "the converter is in front")
    assert not user.IsIconic(converter)
    user.DestroyWindow(w.HWND(cover))
    # Closed for good, it is opened by the dev tools that run by now.
    post(converter, CLOSE)
    bar.open(False)
    bar.press()
    assert opened(CONVERTER) != converter and user.IsIconic(tools)
    bar.open()


def logs(bar):
    """The other windows of the dev tools stand on their own as well."""
    for tool in "AnalyzeBle", "CombinedLog", "AiRecords", "FileSync", "NetLog":
        bar.used(tool)
        bar.open(False)
        bar.press()
        bar.open()
        one = bar.saved()["Recent"]["Window"]
        for away in True, False:
            bar.press()
            until(lambda: bool(user.IsIconic(one)) == away, f"{tool} is put away: {away}")
    [tools] = titled(TOOLS)
    assert user.IsIconic(tools)
    # The button of the tools: their window leaves room for the round one.
    until(lambda: not bar.card(), "the bar is ready", 40)
    time.sleep(0.05)
    click(bar.window, 214, 34)
    until(lambda: not user.IsIconic(tools), "the dev tools")
    until(lambda: not bar.card(), "the dev tools are placed")
    left, top, wide, high = rect(tools)
    x, y, *_ = rect(bar.button)
    assert top + high <= y or top <= 0, (top, high, y)


def kept(bar):
    """A new bar knows the tool and its window, and at the top of the screen the button is under the bar."""
    bar.restart(Y=0)
    assert bar.shown()
    bar.open()
    (left, top, *_), (x, y, *_) = rect(bar.window), rect(bar.button)
    assert (top, x, y) == (0, left + 192, 62), (top, x, y)
    if (bar.stage.folder / "home/claude-help.exe").exists():
        assert rect(window(ASSISTANT)) == (left + 12, 62, 44, 44)
    [log] = [one for one in titled("网络日志") if not user.IsIconic(one)]
    user.SetWindowPos(log, 0, 0, 0, 0, 0, 0x13)
    bar.press()
    until(lambda: user.IsIconic(log), "the log is put away")


def programs(bar):
    """Windows of programs of their own."""
    for tool, title in ("Hosts", "改 hosts"), ("Phone:files", "手机助手"):
        bar.used(tool)
        bar.open(False)
        bar.press()
        one = opened(title)
        bar.open()
        bar.press()
        until(lambda: user.IsIconic(one), f"{title} is put away")
        bar.press()
        until(lambda: not user.IsIconic(one), f"{title} is back")
        post(one, CLOSE)
        until(lambda: not user.IsWindow(one), f"{title} is closed")
        bar.open(False)


def copy_tools(folder):
    """The dev tools with names of their own. They take no remote computers over from the desktop of the user."""
    target = folder / "desktop"
    for part in "dev-tools", "icons":
        shutil.copytree(SOURCE / part, target / part)
    (target / "t-notes").mkdir()
    for part in "csharp-loader.ps1", "t-notes/window.ps1":
        shutil.copyfile(SOURCE / part, target / part)
    script = target / "dev-tools/DevTools.ps1"
    text = script.read_bytes()
    for old, new in [
        (rb"'Local\CodexDevTools'", rb"'Local\CodexDevTools.Test'"),
        (rb"'Local\CodexDevToolsQuit'", rb"'Local\CodexDevToolsQuit.Test'"),
        (rb"'Local\CodexDevToolsIdle'", rb"'Local\CodexDevToolsIdle.Test'"),
        (b"\n    Import-RemoteShortcuts\r\n", b"\n"),
    ]:
        assert text.count(old) == 1, old
        text = text.replace(old, new)
    script.write_bytes(text)
    return target


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("program", type=Path)
    parser.add_argument("--assistant", action="store_true", help="also test the assistant_stub example")
    parser.add_argument("--without-phone", action="store_true", help="leave out the phone window, which starts Edge")
    options = parser.parse_args()
    program = options.program.resolve(strict=True)
    # The bar counts points as Windows scales them for it, and so does this script.
    with tempfile.TemporaryDirectory(prefix="desktop-recent-", ignore_cleanup_errors=True) as temp:
        folder = Path(temp)
        data = folder / "data"
        data.mkdir()
        if options.assistant:
            (folder / "home").mkdir()
            shutil.copyfile(program.parent / "examples/assistant_stub.exe", folder / "home/claude-help.exe")
        Picture().save(folder / "screen.bmp")
        path = [part for part in os.environ["PATH"].split(os.pathsep) if part and not (Path(part) / "adb.exe").exists()]
        for name in "ANDROID_HOME", "ANDROID_SDK_ROOT":
            os.environ.pop(name, None)
        os.environ |= {
            "PATH": os.pathsep.join(path), "LOCALAPPDATA": str(folder / "local"), "TNOTES_DATA": str(data), "TNOTES_PORT": "9",
            "TNOTES_AI_RECORDS": str(folder / "records"), "DESKTOP_SCREEN_TEST": str(folder), "DESKTOP_RUST_TEST_ROOT": str(folder / "home"),
            "DESKTOP_SOURCE_DIR": str(copy_tools(folder)), "CODEX_CSHARP_LIBRARIES": str(SOURCE / "compiled"),
        }
        stage = Stage(program, folder)
        for one in stage.main, stage.more, stage.other:
            user.ShowWindow(one, 0)
        try:
            bar = Bar(stage, data)
            tests = [again, windows, logs, kept, programs]
            if options.assistant:
                tests.insert(0, assistant)
            if options.without_phone:
                tests.pop()
            for test in tests:
                began = time.monotonic()
                test(bar)
                print(f"PASS: {test.__name__} ({time.monotonic() - began:.1f} s)", flush=True)
        finally:
            stage.stop()
            # The dev tools, and Edge, which stays in the background after its window was closed.
            kernel.TerminateJobObject(Bar.job, 0)
            time.sleep(0.5)


if __name__ == "__main__":
    main()
