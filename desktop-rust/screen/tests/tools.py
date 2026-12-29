"""Use desktop-screen.exe as its buttons do, on a desktop of its own that nobody sees.

Build desktop-screen, then run this script with the executable path. The program
gets a folder for the test: it takes the picture of the screen from there and puts
there what it would copy, so the screen and the clipboard of whoever runs this are
left alone. The hosts file is a copy. Nothing asks for administrator rights.
"""
import argparse
import ctypes as c
import ctypes.wintypes as w
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import threading
import time

user = c.WinDLL("user32", use_last_error=True)
gdi = c.WinDLL("gdi32")
kernel = c.WinDLL("kernel32", use_last_error=True)
NUMBER, HANDLE, TEXT, POINTER = c.c_int, w.HANDLE, w.LPCWSTR, c.c_void_p
for library, name, result, takes in [
    (user, "CreateDesktopW", HANDLE, [TEXT, TEXT, POINTER, w.DWORD, w.DWORD, POINTER]),
    (user, "SetThreadDesktop", w.BOOL, [HANDLE]),
    (user, "FindWindowW", HANDLE, [TEXT, TEXT]),
    (user, "FindWindowExW", HANDLE, [HANDLE, HANDLE, TEXT, TEXT]),
    (user, "PostMessageW", w.BOOL, [HANDLE, w.UINT, c.c_size_t, c.c_ssize_t]),
    (user, "SendMessageW", c.c_ssize_t, [HANDLE, w.UINT, c.c_size_t, POINTER]),
    (user, "CreateWindowExW", HANDLE, [w.DWORD, TEXT, TEXT, w.DWORD] + [NUMBER] * 4 + [HANDLE] * 3 + [POINTER]),
    (user, "SetWindowPos", w.BOOL, [HANDLE, HANDLE] + [NUMBER] * 4 + [w.UINT]),
    (user, "GetWindowRect", w.BOOL, [HANDLE, POINTER]),
    (user, "GetWindowLongW", c.c_long, [HANDLE, NUMBER]),
    (user, "GetWindow", HANDLE, [HANDLE, w.UINT]),
    (user, "GetWindowThreadProcessId", w.DWORD, [HANDLE, POINTER]),
    (user, "GetGUIThreadInfo", w.BOOL, [w.DWORD, POINTER]),
    (user, "ShowWindow", w.BOOL, [HANDLE, NUMBER]),
    (user, "IsWindowVisible", w.BOOL, [HANDLE]),
    (user, "IsIconic", w.BOOL, [HANDLE]),
    (user, "GetDpiForWindow", w.UINT, [HANDLE]),
    (user, "SetProcessDpiAwarenessContext", w.BOOL, [POINTER]),
    (user, "FillRect", NUMBER, [HANDLE, POINTER, HANDLE]),
    (gdi, "CreateCompatibleDC", HANDLE, [HANDLE]),
    (gdi, "CreateDIBSection", HANDLE, [HANDLE, POINTER, w.UINT, POINTER, HANDLE, w.DWORD]),
    (gdi, "CreateFontW", HANDLE, [NUMBER] * 13 + [TEXT]),
    (gdi, "CreateSolidBrush", HANDLE, [w.DWORD]),
    (gdi, "SelectObject", HANDLE, [HANDLE, HANDLE]),
    (gdi, "TextOutW", w.BOOL, [HANDLE, NUMBER, NUMBER, TEXT, NUMBER]),
    (gdi, "SetBkMode", NUMBER, [HANDLE, NUMBER]),
    (kernel, "WaitForSingleObject", w.DWORD, [HANDLE, w.DWORD]),
    (kernel, "GetExitCodeProcess", w.BOOL, [HANDLE, POINTER]),
    (kernel, "TerminateProcess", w.BOOL, [HANDLE, w.UINT]),
]:
    function = getattr(library, name)
    function.restype, function.argtypes = result, takes

OVERLAY, CARD, HOSTS = "DesktopTools.Overlay", "DesktopTools.Card", "DesktopTools.Hosts"
MENU, HOST, FRAME, QUESTION = "#32768", "DesktopTools.Host", "DesktopTools.Frame", "#32770"
MOVE, DOWN, UP, RIGHT_DOWN, RIGHT_UP = 0x200, 0x201, 0x202, 0x204, 0x205
KEY, CHAR, CLOSE, COMMAND, SET_TEXT, GET_TEXT = 0x100, 0x102, 0x10, 0x111, 0x0C, 0x0D
ESC, ENTER, ARROW_DOWN = 0x1B, 0x0D, 0x28
SHOW, MINIMIZE, RESTORE = 5, 6, 9
CANCEL, NO = 2, 7


def until(ready, what, seconds=10):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        value = ready()
        if value:
            return value
        time.sleep(0.01)
    raise AssertionError(f"Not in {seconds} s: {what}")


def rect(window):
    place = w.RECT()
    user.GetWindowRect(window, c.byref(place))
    return place.left, place.top, place.right - place.left, place.bottom - place.top


def window(name):
    """A window of the program, once it has its size and is seen."""
    def ready():
        found = user.FindWindowW(name, None)
        # A menu has this size until it knows its own.
        return found if found and user.IsWindowVisible(found) and rect(found)[2:] not in ((0, 0), (100, 100)) else None
    return until(ready, name)


def gone(name):
    until(lambda: not user.FindWindowW(name, None), f"{name} is gone")


def focused(target):
    """The field of a window that has the keyboard."""
    info = c.create_string_buffer(struct.pack("I", 72), 72)
    user.GetGUIThreadInfo(user.GetWindowThreadProcessId(target, None), info)
    return struct.unpack_from("P", info, 16)[0]


def post(target, message, first=0, x=0, y=0):
    user.PostMessageW(target, message, first, (y & 0xFFFF) << 16 | x & 0xFFFF)


def click(target, x, y):
    for message in MOVE, DOWN, UP:
        post(target, message, 0, x, y)


def drag(target, left, top, right, bottom):
    post(target, DOWN, 1, left, top)
    post(target, MOVE, 1, (left + right) // 2, (top + bottom) // 2)
    post(target, UP, 0, right, bottom)


class Picture:
    """What the program sees in place of the screen."""

    def __init__(self):
        self.wide, self.high = user.GetSystemMetrics(78), user.GetSystemMetrics(79)
        self.head = struct.pack("<IiiHHIIiiII", 40, self.wide, -self.high, 1, 32, 0, 0, 0, 0, 0, 0)
        self.dc, self.points = gdi.CreateCompatibleDC(None), POINTER()
        gdi.SelectObject(self.dc, gdi.CreateDIBSection(self.dc, self.head, 0, c.byref(self.points), None, 0))
        gdi.SetBkMode(self.dc, 1)
        self.fill(0, 0, self.wide, self.high, 0xFFFFFF)

    def fill(self, x, y, wide, high, color):
        brush = gdi.CreateSolidBrush(color >> 16 | color & 0xFF00 | (color & 0xFF) << 16)
        user.FillRect(self.dc, c.byref(w.RECT(x, y, x + wide, y + high)), brush)

    def text(self, x, y, words):
        gdi.SelectObject(self.dc, gdi.CreateFontW(-20, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, "Microsoft YaHei UI"))
        gdi.TextOutW(self.dc, x, y, words, len(words))

    def save(self, path):
        size = self.wide * self.high * 4
        head = b"BM" + struct.pack("<IHHI", 54 + size, 0, 0, 54) + self.head
        path.write_bytes(head + c.string_at(self.points, size))


class Stage:
    """The desktop with the two windows of the dev tools and one of another program."""

    def __init__(self, program, folder):
        self.program, self.folder, self.running = program, folder, []
        self.copied_file = folder / "copied.txt"
        self.name = f"DesktopScreenTest{os.getpid()}"
        self.desktop = user.CreateDesktopW(self.name, None, None, 0, 0x10000000, None)
        assert self.desktop, c.get_last_error()
        ready = threading.Event()
        threading.Thread(target=self.windows, args=[ready], daemon=True).start()
        assert ready.wait(10)
        assert user.SetThreadDesktop(self.desktop), c.get_last_error()

    def windows(self, ready):
        user.SetThreadDesktop(self.desktop)
        self.main, self.more, self.other = [
            user.CreateWindowExW(0, "STATIC", title, 0xCF0000, left, 100, 500, 400, None, None, None, None)
            for title, left in (("Tools", 60), ("More tools", 160), ("R&D & more", 500))
        ]
        for one in self.other, self.main, self.more:
            user.ShowWindow(one, SHOW)
        ready.set()
        message = w.MSG()
        while user.GetMessageW(c.byref(message), None, 0, 0) > 0:
            user.DispatchMessageW(c.byref(message))

    def start(self, job, *words, tools=True):
        line = [str(self.program), job]
        if tools:
            line += ["--tools", f"{self.main},{self.more}", "--near", str(self.more)]
        line += words
        # subprocess has no word for the desktop, so STARTUPINFO is filled by hand: its size and the desktop's name.
        name = c.create_unicode_buffer(self.name)
        start = c.create_string_buffer(struct.pack("I4xPP80x", 104, 0, c.addressof(name)), 104)
        made = c.create_string_buffer(24)
        command = c.create_unicode_buffer(subprocess.list2cmdline(line))
        if not kernel.CreateProcessW(None, command, None, None, False, 0, None, None, start, made):
            raise c.WinError(c.get_last_error())
        process = struct.unpack_from("P", made)[0]
        self.running.append(process)
        return process

    def ended(self, process):
        assert kernel.WaitForSingleObject(process, 10000) == 0, "The program is still running"
        code = w.DWORD()
        kernel.GetExitCodeProcess(process, c.byref(code))
        assert code.value == 0, code.value

    def stop(self):
        for process in self.running:
            if kernel.WaitForSingleObject(process, 0):
                kernel.TerminateProcess(process, 1)

    def copied(self):
        text = until(lambda: self.copied_file.exists() and self.copied_file.read_text("utf-8"), "something is copied")
        self.copied_file.unlink()
        return text

    def tools_seen(self):
        return [bool(user.IsWindowVisible(one) and not user.IsIconic(one)) for one in (self.main, self.more)]

    def tools_away(self):
        until(lambda: self.tools_seen() == [False, False], "the tools are out of the way")

    def tools_back(self):
        until(lambda: self.tools_seen() == [True, True], "the tools are back")
        # The main window is right behind the other one; only what an input method keeps hidden may be between them.
        def behind():
            below = user.GetWindow(self.more, 2)
            while below and not user.IsWindowVisible(below):
                below = user.GetWindow(below, 2)
            return below == self.main
        until(behind, "the tools are in their order")


class Editor:
    """The window in which a hosts file is changed. Places in it are those at 100 %."""

    ADD, SAVE = (720, 94), (724, 564)

    def __init__(self, stage, file):
        self.stage, self.file = stage, file
        self.job = stage.start("hosts", "--file", str(file))
        self.window = window(HOSTS)
        self.fields, last = [], None
        for _ in range(4):
            last = user.FindWindowExW(self.window, last, "EDIT", None)
            self.fields.append(last)

    def press(self, x, y):
        scale = user.GetDpiForWindow(self.window) / 96
        click(self.window, int(x * scale), int(y * scale))

    def row(self, index, x=300):
        self.press(x, 178 + 40 * index)

    def switch(self, index):
        self.row(index, 57)

    def remove(self, index):
        self.row(index, 753)

    def fill(self, *values):
        for field, value in zip(self.fields, values):
            user.SendMessageW(field, SET_TEXT, 0, c.c_wchar_p(value))

    def filled(self, field):
        text = c.create_unicode_buffer(3000)
        user.SendMessageW(self.fields[field], GET_TEXT, 3000, text)
        return text.value

    def holds(self, *values):
        until(lambda: tuple(map(self.filled, range(len(values)))) == values, f"the fields hold {values}")

    def saved(self, content):
        until(lambda: self.file.exists() and self.file.read_bytes() == content.encode(), f"saved: {content!r}")

    def close(self, answer=None):
        post(self.window, CLOSE)
        if answer:
            post(window(QUESTION), COMMAND, answer)
            gone(QUESTION)
        if answer == CANCEL:
            assert user.IsWindowVisible(self.window)
        else:
            self.stage.ended(self.job)


class Bar:
    """The buttons below a part of the screen, whose right end is far enough from the left of the screen."""

    WIDTHS = [34] * 5 + [11] + [24] * 4 + [11] + [34] * 3 + [11, 34, 68]
    BOX, ARROW, PEN, WORDS, SQUARES, READ, SAVE, COPY = 0, 1, 2, 3, 4, 12, 13, 16

    def __init__(self, overlay, right, bottom):
        self.overlay, scale = overlay, user.GetDpiForWindow(overlay) / 96
        widths = [int(width * scale + 0.5) for width in self.WIDTHS]
        left = right - sum(widths) - 2 * int(5 * scale + 0.5)
        assert left > 4 * scale
        self.places = [left + 5 * scale + sum(widths[:index]) + width / 2 for index, width in enumerate(widths)]
        self.top = bottom + int(31 * scale)

    def press(self, button):
        click(self.overlay, int(self.places[button]), self.top)


def capture(stage):
    def kept(name):
        path = stage.folder / name
        content = until(lambda: path.exists() and path.read_bytes(), f"{name} is there")
        path.unlink()
        return content

    def size(png):
        assert png[:8] == b"\x89PNG\r\n\x1a\n" and png[-8:-4] == b"IEND", png[:16]
        return struct.unpack(">II", png[16:24])

    def shown(job):
        post(window(CARD), CLOSE)
        stage.ended(job)

    # The window under the cursor, by a double click. Its invisible edges do not belong to it.
    job = stage.start("capture")
    overlay = window(OVERLAY)
    stage.tools_away()
    for _ in range(2):
        click(overlay, 900, 300)
    wide, high = size(kept("copied.png"))
    assert abs(wide - 500) <= 18 and abs(high - 400) <= 18, (wide, high)
    kept("copied.dib")
    shown(job)
    assert stage.tools_seen() == [False, False]
    user.ShowWindow(stage.main, RESTORE)
    user.ShowWindow(stage.more, SHOW)

    # As its key starts it: the tools stay where they are. Something is typed and drawn on it.
    job = stage.start("capture", tools=False)
    overlay = window(OVERLAY)
    drag(overlay, 290, 390, 899, 509)
    bar = Bar(overlay, 900, 510)
    bar.press(Bar.WORDS)
    click(overlay, 500, 450)
    field = until(lambda: user.FindWindowExW(overlay, None, "EDIT", None), "the field for words")
    until(lambda: focused(overlay) == field, "the field has the keyboard")
    for letter in "看这里 OK":
        post(field, CHAR, ord(letter))
    until(lambda: user.SendMessageW(field, 0x0E, 0, None) == 6, "the words are typed")
    bar.press(Bar.BOX)
    until(lambda: not user.FindWindowExW(overlay, None, "EDIT", None), "the field is gone")
    drag(overlay, 700, 400, 800, 480)
    bar.press(Bar.COPY)
    assert size(kept("copied.png")) == (610, 120)
    points = kept("copied.dib")[40:]
    row = (610 * 3 + 3) // 4 * 4

    def point(x, y):
        """A point of the picture by its place on the screen, as red, green and blue."""
        start = (120 - 1 - (y - 390)) * row + (x - 290) * 3
        return points[start:start + 3][::-1].hex()

    assert point(310, 410) == "2563eb" and point(295, 392) == "ffffff"
    assert point(700, 440) == "e5352b" and point(750, 440) == "ffffff"
    letters = sum(point(x, y) == "e5352b" for x in range(500, 620) for y in range(435, 470))
    assert letters > 100, letters
    shown(job)
    assert stage.tools_seen() == [True, True]

    # Into a file; Esc in the field takes back only what was typed.
    job = stage.start("capture", tools=False)
    overlay = window(OVERLAY)
    drag(overlay, 290, 390, 899, 509)
    bar.overlay = overlay
    bar.press(Bar.WORDS)
    click(overlay, 500, 450)
    field = until(lambda: user.FindWindowExW(overlay, None, "EDIT", None), "the field for words")
    post(field, KEY, ESC)
    until(lambda: not user.FindWindowExW(overlay, None, "EDIT", None), "the field is gone")
    bar.press(Bar.SAVE)
    assert size(kept("saved.png")) == (610, 120)
    shown(job)

    # What is written on it. It goes on when nothing can be read.
    job = stage.start("capture", tools=False)
    overlay = window(OVERLAY)
    drag(overlay, 180, 520, 899, 600)
    bar = Bar(overlay, 900, 601)
    bar.press(Bar.READ)
    window(CARD)
    assert "github.com" in stage.copied()
    shown(job)

    job = stage.start("capture")
    overlay = window(OVERLAY)
    stage.tools_away()
    drag(overlay, 290, 390, 899, 509)
    post(overlay, KEY, ESC)
    stage.ended(job)
    stage.tools_back()


def color(stage):
    job = stage.start("color")
    overlay = window(OVERLAY)
    stage.tools_away()
    # A second click on the button does nothing.
    stage.ended(stage.start("color"))
    click(overlay, 400, 300)
    card = window(CARD)
    assert stage.copied() == "#FF6B35"
    scale = user.GetDpiForWindow(card) / 96
    click(card, int(116 * scale), int(144 * scale))
    assert stage.copied() == "rgb(255, 107, 53)"
    # Once more, by the button on the card.
    click(card, rect(card)[2] - int(78 * scale), int(31 * scale))
    overlay = window(OVERLAY)
    gone(CARD)
    post(overlay, KEY, ESC)
    stage.ended(job)
    stage.tools_back()


def ruler(stage):
    job = stage.start("ruler")
    overlay = window(OVERLAY)
    for way, size in zip("123", ("120 × 48", "120", "48")):
        post(overlay, KEY, ord(way))
        click(overlay, 310, 410)
        assert stage.copied() == size
    post(overlay, KEY, ord("4"))
    drag(overlay, 300, 400, 339, 417)
    assert stage.copied() == "40 × 18"
    post(overlay, RIGHT_DOWN)
    post(overlay, RIGHT_UP)
    stage.ended(job)
    stage.tools_back()


def keys(stage):
    """As their keys start them: the tools stay where they are, also when something is taken once more."""
    job = stage.start("color", tools=False)
    click(window(OVERLAY), 400, 300)
    card = window(CARD)
    assert stage.copied() == "#FF6B35"
    scale = user.GetDpiForWindow(card) / 96
    click(card, rect(card)[2] - int(78 * scale), int(31 * scale))
    overlay = window(OVERLAY)
    gone(CARD)
    click(overlay, 310, 410)
    assert stage.copied() == "#2563EB"
    # Another tool puts the card away, and so ends the one before.
    other = stage.start("ruler", tools=False)
    overlay = window(OVERLAY)
    stage.ended(job)
    # Pressed again, or the key of another tool, while one is open.
    stage.ended(stage.start("ruler", tools=False))
    stage.ended(stage.start("text", tools=False))
    post(overlay, KEY, ord("1"))
    click(overlay, 310, 410)
    assert stage.copied() == "120 × 48"
    post(overlay, KEY, ESC)
    stage.ended(other)

    job = stage.start("text", tools=False)
    drag(window(OVERLAY), 180, 520, 899, 600)
    card = window(CARD)
    assert "github.com" in stage.copied()
    post(card, CLOSE)
    stage.ended(job)
    assert stage.tools_seen() == [True, True]
    stage.tools_back()


def text(stage):
    job = stage.start("text")
    overlay = window(OVERLAY)
    # Nothing to read there: the same overlay goes on, once it has found that out.
    drag(overlay, 600, 560, 800, 620)
    for _ in range(20):
        time.sleep(0.5)
        if user.FindWindowW(CARD, None):
            break
        drag(overlay, 180, 520, 560, 600)
    card = window(CARD)
    assert stage.copied().splitlines() == ["量尺寸和取颜色", "https://github.com"]
    post(card, CLOSE)
    stage.ended(job)
    # With a result the tools stay away; the toolbar brings them back.
    assert stage.tools_seen() == [False, False]
    user.ShowWindow(stage.main, RESTORE)
    user.ShowWindow(stage.more, SHOW)


def pin(stage):
    def choose():
        """The first window of the menu, under its title."""
        job = stage.start("pin")
        window(MENU)
        for key in ARROW_DOWN, ARROW_DOWN, ENTER:
            post(user.FindWindowW(HOST, None), KEY, key)
        post(window(CARD), CLOSE)
        stage.ended(job)

    def pinned():
        return bool(user.GetWindowLongW(stage.other, -20) & 8)

    def framed():
        x, y, wide, high = rect(stage.other)
        left, top, frame_wide, frame_high = rect(frame)
        return x - 9 <= left <= x + 9 and y - 9 <= top <= y + 9 and abs(frame_wide - wide) <= 18 and abs(frame_high - high) <= 18

    choose()
    assert pinned()
    frame = window(FRAME)
    until(framed, "the border is around the window")
    user.SetWindowPos(stage.other, None, 300, 250, 620, 330, 0x14)
    until(framed, "the border follows the window")
    user.ShowWindow(stage.other, MINIMIZE)
    until(lambda: not user.IsWindowVisible(frame), "a minimized window has no border")
    user.ShowWindow(stage.other, RESTORE)
    until(lambda: user.IsWindowVisible(frame) and framed(), "the border is back")
    choose()
    assert not pinned()
    gone(FRAME)


def hosts(stage):
    kept = (
        "# Copyright (c) 1993-2009 Microsoft Corp.\r\n\r\n# TailscaleHostsSectionStart\r\n"
        "100.101.102.103 desktop.tail3.ts.net. desktop\r\n# TailscaleHostsSectionEnd\r\n"
    )
    file = stage.folder / "hosts"
    file.write_bytes(kept.encode())
    editor = Editor(stage, file)
    # A second start only brings the window to the front.
    stage.ended(stage.start("hosts", "--file", str(file)))
    editor.fill("10.0.2.2", "https://api.example.test/v1 web.example.test", "本机")
    editor.press(*editor.ADD)
    editor.holds("", "", "")
    assert file.read_bytes() == kept.encode()
    line = "10.0.2.2        api.example.test web.example.test  # 本机\r\n"
    editor.press(*editor.SAVE)
    editor.saved(kept + line)
    copies = list((stage.folder / "hosts-backup").iterdir())
    assert [copy.read_bytes() for copy in copies] == [kept.encode()]
    # The entry of Tailscale, in the first row, stays on; the other one is switched off.
    editor.switch(0)
    editor.switch(1)
    editor.press(*editor.SAVE)
    editor.saved(kept + "# " + line)
    # Changed, switched on and saved at once: as many names as a line can have, and long ones.
    editor.row(1)
    editor.holds("10.0.2.2", "api.example.test web.example.test", "本机")
    names = " ".join(f"name{number}.{'a' * 60}.{'b' * 60}.test" for number in range(9))
    editor.fill("10.0.2.2", names, "")
    editor.switch(1)
    editor.press(*editor.SAVE)
    editor.saved(f"{kept}10.0.2.2        {names}\r\n")
    # Another program has added a line in the meantime.
    with file.open("ab") as other:
        other.write(b"9.9.9.9 other.program\r\n")
    editor.remove(1)
    editor.press(*editor.SAVE)
    editor.saved(kept + "9.9.9.9 other.program\r\n")
    # Not saved: closing asks, also when it is only typed.
    editor.fill("1.2.3.4", "x.test")
    editor.close(CANCEL)
    editor.press(*editor.ADD)
    editor.holds("", "")
    editor.close(NO)
    assert file.read_bytes().endswith(b"other.program\r\n")


def typing(stage):
    """What was typed is not lost. The file does not exist at first."""
    file = stage.folder / "none" / "hosts"
    file.parent.mkdir()
    editor = Editor(stage, file)
    editor.fill("10.0.0.1", "one.test")
    editor.press(*editor.SAVE)
    editor.saved("10.0.0.1        one.test\r\n")
    editor.holds("", "")
    # What is wrong stays in the fields.
    editor.fill("10.0.0", "two.test")
    post(editor.fields[1], KEY, ENTER)
    until(lambda: focused(editor.window) == editor.fields[0], "the wrong address has the keyboard")
    editor.holds("10.0.0", "two.test")
    editor.fill("10.0.0.2")
    post(editor.fields[1], KEY, ENTER)
    editor.holds("", "")
    # Another entry is clicked before the first one is done.
    editor.row(0)
    editor.holds("10.0.0.1", "one.test")
    editor.fill("10.0.0.1", "changed.test")
    editor.row(1)
    editor.holds("10.0.0.2", "two.test")
    editor.press(*editor.SAVE)
    editor.saved("10.0.0.1        changed.test\r\n10.0.0.2        two.test\r\n")
    # Enter in the field to search in is not meant for an entry.
    editor.holds("", "")
    click(editor.fields[3], 5, 5)
    until(lambda: focused(editor.window) == editor.fields[3], "the field to search in has the keyboard")
    post(editor.fields[3], KEY, ENTER)
    time.sleep(0.2)
    assert focused(editor.window) == editor.fields[3]
    # An entry that is only looked at is no change.
    editor.row(1)
    editor.holds("10.0.0.2", "two.test")
    editor.row(1)
    editor.holds("", "")
    editor.row(0)
    editor.holds("10.0.0.1", "changed.test")
    editor.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("program", type=Path)
    program = parser.parse_args().program.resolve(strict=True)
    # Real points, as the program counts them.
    user.SetProcessDpiAwarenessContext(-4)
    with tempfile.TemporaryDirectory(prefix="desktop-screen-") as temp:
        folder = Path(temp)
        picture = Picture()
        picture.fill(390, 290, 20, 20, 0xFF6B35)
        picture.fill(300, 400, 120, 48, 0x2563EB)
        picture.text(200, 530, "量尺寸和取颜色")
        picture.text(200, 562, "https://github.com")
        picture.save(folder / "screen.bmp")
        os.environ["DESKTOP_SCREEN_TEST"] = str(folder)
        stage = Stage(program, folder)
        try:
            for test in capture, color, ruler, keys, text, pin, hosts, typing:
                began = time.monotonic()
                test(stage)
                print(f"PASS: {test.__name__} ({time.monotonic() - began:.1f} s)")
        finally:
            stage.stop()


if __name__ == "__main__":
    main()
