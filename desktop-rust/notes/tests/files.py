"""Two computers share files through the real server, on lines that can be slow and can break.

Build tnotes-backend, then run this script with the executable path. Requires OpenSSL (or Git for Windows). Every
computer has a folder, a recycle bin and a login of its own, all of them temporary.
"""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
import uuid
from contextlib import contextmanager

from compatibility import DESKTOP, HIDDEN, NOTES, certificate, free_port

sys.dont_write_bytecode = True
sys.path.insert(0, str(NOTES / "server"))
import server as tnotes  # noqa: E402

OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))
NAME, AUTH, KEY = "test-vault", "ab" * 32, base64.b64encode(b"k" * 32).decode()


class Line:
    """The way from one computer to the server: so many bytes a second each way, and none at all once it is cut."""

    def __init__(self, target, rate=None):
        self.target, self.rate, self.up = target, rate, True
        self.carried, self.free, self.guard = [0, 0], [0.0, 0.0], threading.Lock()
        self.ends = set()
        self.listener = socket.create_server(("127.0.0.1", 0))
        self.port = self.listener.getsockname()[1]
        threading.Thread(target=self.accept, daemon=True).start()

    def accept(self):
        while True:
            client, _ = self.listener.accept()
            try:
                if not self.up:
                    raise OSError()
                server = socket.create_connection(("127.0.0.1", self.target), timeout=5)
                server.settimeout(None)
            except OSError:
                client.close()
                continue
            self.ends |= {client, server}
            for way, ends in enumerate([(client, server), (server, client)]):
                threading.Thread(target=self.carry, args=(way, *ends), daemon=True).start()

    def carry(self, way, source, sink):
        try:
            while data := source.recv(16384):
                if self.rate:
                    with self.guard:
                        self.free[way] = max(time.monotonic(), self.free[way]) + len(data) / self.rate
                        pause = self.free[way] - time.monotonic()
                    time.sleep(max(0, pause))
                sink.sendall(data)
                self.carried[way] += len(data)
        except OSError:
            pass
        self.hang_up({source, sink})

    def hang_up(self, ends):
        for end in ends:
            self.ends.discard(end)
            try:
                end.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            end.close()

    def cut(self):
        self.up = False
        self.hang_up(set(self.ends))

    def mend(self):
        self.up = True


class Computer:
    def __init__(self, work, name, port, exe, rate=None):
        self.name, self.exe, self.home, self.process = name, exe, work / name, None
        self.line = Line(port, rate)
        self.root, self.bin, self.port = self.home / "root", self.home / "bin", free_port()
        self.home.mkdir()
        shutil.copy(work / "server-ca.pem", self.home)
        address = {"url": f"https://127.0.0.1:{self.line.port}/"}
        (self.home / "server.json").write_text(json.dumps(address), encoding="utf-8")

    def start(self, vault=None):
        env = {**os.environ, "TNOTES_PORT": str(self.port), "TNOTES_DATA": str(self.home / "data"),
               "TNOTES_CONFIG": str(self.home / "server.json"), "TNOTES_FILES_ROOT": str(self.root),
               "TNOTES_FILES_BIN": str(self.bin), "TNOTES_FILES_NAME": self.name, "TNOTES_NO_AI_SYNC": "1",
               "DESKTOP_SOURCE_DIR": str(DESKTOP)}
        for name in ("TNOTES_AI_RECORDS", "TNOTES_OPEN_LOG"):
            env.pop(name, None)
        self.process = subprocess.Popen([self.exe], env=env, creationflags=HIDDEN)
        until(lambda: self.alive(), f"{self.name} does not start")
        self.csrf = self.ask("GET", "/api/bootstrap")["csrf"]
        if vault:
            profile = {"id": vault, "name": NAME}
            self.ask("PUT", "/api/cache", {"data": {"profile": profile, "items": []}, "version": 0})
            self.ask("PUT", "/api/session", {"version": 1, "vaultId": vault, "encryptionKey": KEY, "auth": AUTH})
            self.act("open")

    def alive(self):
        try:
            return self.ask("GET", "/health", csrf=False)["app"] == "TNotes"
        except OSError:
            return False

    def kill(self):
        if self.process and self.process.poll() is None:
            self.process.kill()
            self.process.wait(10)

    def ask(self, method, route, body=None, csrf=True):
        headers = {"Content-Type": "application/json", **({"X-TNotes-CSRF": self.csrf} if csrf and body is not None else {})}
        if route.startswith("/api/files"):
            headers["X-TNotes-CSRF"] = self.csrf
        body = json.dumps(body).encode() if body is not None else None
        request = urllib.request.Request(f"http://127.0.0.1:{self.port}{route}", body, headers, method=method)
        with OPENER.open(request, timeout=40) as answer:
            return json.load(answer)

    def act(self, what, **values):
        """What the window does. Answers with the server's words when it is refused."""
        try:
            return self.ask("POST", f"/api/files/{what}", values)
        except urllib.error.HTTPError as error:
            return json.load(error)

    def view(self, folder=""):
        return self.ask("GET", f"/api/files?folder={folder}")

    def folder(self, name):
        return next((folder["id"] for folder in self.view()["folders"] if folder["name"] == name), None)

    def rows(self, folder):
        """How the files of a folder stand here and on the other computer."""
        rows = self.view(self.folder(folder))["rows"]
        return {row["name"]: (row["here"], row["there"]) for row in rows}

    def key(self, folder, name):
        return next(row["key"] for row in self.view(self.folder(folder))["rows"] if row["name"] == name)

    def write(self, path, content):
        place = self.root / path
        place.parent.mkdir(parents=True, exist_ok=True)
        place.write_bytes(content if isinstance(content, bytes) else content.encode())

    def files(self):
        found = (path for path in self.root.rglob("*") if path.is_file())
        found = {path.relative_to(self.root).as_posix(): path for path in found}
        return {name: hashlib.sha256(path.read_bytes()).hexdigest()[:12] for name, path in found.items()
                if not name.startswith(".sync/")}


def until(check, problem, patience=30):
    """Waits for something to come true and says how long that took."""
    start = time.monotonic()
    while True:
        try:
            if check():
                return time.monotonic() - start
        except (OSError, StopIteration, KeyError):
            pass
        if time.monotonic() - start > patience:
            raise AssertionError(problem() if callable(problem) else problem)
        time.sleep(0.05)


def same(a, b, count, patience=30):
    """Waits until both computers have the same files, so many of them."""
    def check():
        files = a.files()
        return len(files) == count and files == b.files()
    return until(check, lambda: f"{len(a.files())} and {len(b.files())} files, not {count}: {a.rows('文档')}", patience)


class Service:
    def __init__(self, work):
        self.work, self.port, self.process = work, free_port(), None
        store = tnotes.Store(work / "vault.sqlite3", hashlib.sha256(b"invitation").hexdigest())
        self.vault = str(uuid.uuid4())
        sealed = {"iv": base64.b64encode(b"x" * 12).decode(), "data": base64.b64encode(b"y" * 32).decode()}
        store.register({"id": self.vault, "name": NAME, "salt": base64.b64encode(b"s" * 16).decode(),
                        "check": sealed, "auth": AUTH}, "invitation")
        config = {"host": "127.0.0.1", "port": self.port, "database": str(work / "vault.sqlite3"),
                  "cert": str(work / "server-ca.pem"), "key": str(work / "key.pem")}
        (work / "service.json").write_text(json.dumps(config), encoding="utf-8")

    def start(self):
        command = [sys.executable, NOTES / "server/server.py", "--config", self.work / "service.json"]
        self.process = subprocess.Popen(command, creationflags=HIDDEN)

        def listens():
            socket.create_connection(("127.0.0.1", self.port), timeout=1).close()
            return True
        until(listens, "The server does not start")

    def kill(self):
        if self.process and self.process.poll() is None:
            self.process.kill()
            self.process.wait(10)

    def stored(self):
        return sum(1 for path in (self.work / "files").rglob("*") if path.is_file())


@contextmanager
def two_computers(exe, rate=None):
    with tempfile.TemporaryDirectory(prefix="tnotes-files-", ignore_cleanup_errors=True) as directory:
        work = Path(directory)
        certificate(work)
        service = Service(work)
        computers = [Computer(work, name, service.port, exe, rate) for name in ("OFFICE", "HOME")]
        try:
            service.start()
            for computer in computers:
                computer.start(service.vault)
            a, b = computers
            until(lambda: a.folder("文档") and a.folder("文档") == b.folder("文档"), "No folders")
            until(lambda: a.view()["others"] and b.view()["others"], "They do not know each other")
            yield service, a, b
        finally:
            for part in (*computers, service):
                part.kill()


def everyday(exe):
    with two_computers(exe) as (service, a, b):
        # Put in by the window; comes by itself.
        package = os.urandom(5_000_000)
        source = a.home / "app-release.apk"
        source.write_bytes(package)
        install, logs = a.folder("安装包"), a.folder("日志")
        assert a.act("add", folder=install, paths=[str(source)]) == {"added": 1}
        took = same(a, b, 1)
        assert (b.root / "安装包/app-release.apk").read_bytes() == package
        until(lambda: a.rows("安装包") == {"app-release.apk": ("have", "have")}, lambda: str(a.rows("安装包")))
        assert a.view()["note"] == "app-release.apk 放好了，另一台电脑会自动收到。"
        assert a.act("add", folder=install, paths=[str(source)]) == {"taken": ["app-release.apk"], "count": 1}

        # Written by some program over a while: it travels once the program is done with it.
        with open(b.root / "日志/net.log", "wb") as log:
            for _ in range(8):
                log.write(b"2026-12-25 10:00:00 connected\n" * 4000)
                log.flush()
                time.sleep(0.4)
            assert b.rows("日志") == {"net.log": ("check", "wait")}
        until(lambda: a.rows("日志") == {"net.log": ("get", "have")}, lambda: str(a.rows("日志")))
        assert a.view()["fresh"] == 1 and not (a.root / "日志/net.log").exists()
        until(lambda: json.loads((a.home / "data/files-status.json").read_text())["fresh"] == 1, "No number for the button")
        # The window hears of what happens while it asks.
        version = a.view()["version"]
        started = time.monotonic()
        a.act("fetch", folder=logs, rows=[a.key("日志", "net.log")])
        assert a.ask("GET", f"/api/files?folder={logs}&seen={version}&wait=20")["version"] > version
        assert time.monotonic() - started < 3
        same(a, b, 2)
        until(lambda: a.view()["note"].startswith("下载好了"), lambda: a.view()["note"])

        # Renamed in the Explorer, changed on both sides, deleted in the window.
        carried = b.line.carried[1]
        os.rename(a.root / "安装包/app-release.apk", a.root / "安装包/app-1.0.apk")
        until(lambda: (b.root / "安装包/app-1.0.apk").exists(), lambda: str(b.files()))
        same(a, b, 2)
        assert b.line.carried[1] - carried < 100_000 and not b.bin.exists()
        a.write("文档/计划.txt", "first")
        same(a, b, 3)
        a.line.cut()
        a.write("文档/计划.txt", "from A")
        b.write("文档/计划.txt", "from B!")
        until(lambda: b.rows("文档")["计划.txt"] == ("have", "none"), lambda: str(b.rows("文档")))
        a.line.mend()
        same(a, b, 4)
        texts = [(b.root / "文档" / name).read_text() for name in ("计划.txt", "计划 的副本.txt")]
        # Whoever got through first has the name, and nothing is lost.
        assert sorted(texts) == ["from A", "from B!"], texts
        a.act("delete", folder=a.folder("文档"), rows=[a.key("文档", "计划 的副本.txt")], everywhere=True)
        until(lambda: not (b.root / "文档/计划 的副本.txt").exists(), "It is still there")
        assert len(list(a.bin.iterdir())) == len(list(b.bin.iterdir())) == 1
        os.remove(b.root / "文档/计划.txt")
        until(lambda: b.rows("文档") == {"计划.txt": ("get", "have")}, lambda: str(b.rows("文档")))
        time.sleep(1)
        assert (a.root / "文档/计划.txt").exists()

        # Folders: made and named in the window, deleted with what is in them.
        new = a.act("folder/new")["folder"]
        a.act("folder/change", folder=new, name="项目资料")
        until(lambda: (b.root / "项目资料").is_dir(), "No new folder")
        b.write("项目资料/会议/记录.txt", "text")
        same_without = lambda: (a.root / "项目资料/会议/记录.txt").exists()
        until(same_without, "The new folder shares nothing")
        a.act("folder/delete", folder=new)
        until(lambda: not (b.root / "项目资料").exists(), "The folder is still there")
        # Three files are left (10, 2 and 1 parts), and nothing the server keeps for others.
        until(lambda: service.stored() == 13, lambda: f"{service.stored()} parts are kept")
        print(f"PASS: everyday use; 5 MB came over in {took:.1f} s")


def breaks(exe):
    rate = 1_500_000
    with two_computers(exe, rate) as (service, a, b):
        package = os.urandom(12_000_000)
        a.write("安装包/large.apk", package)
        start = a.line.carried[0]
        sent = lambda: a.line.carried[0] - start
        until(lambda: sent() > 3_000_000, "Nothing moves")
        # The line, the server and the programs break off, one after the other.
        a.line.cut()
        time.sleep(1)
        a.line.mend()
        until(lambda: sent() > 6_000_000, "It does not go on after the line broke")
        service.kill()
        time.sleep(1)
        service.start()
        b.kill()
        b.start()
        until(lambda: sent() > 11_000_000, "It does not go on after the server ended")
        a.kill()
        there = sum(path.is_file() and path.name.isdigit() for path in (service.work / "files").rglob("*"))
        before = sent()
        a.start()
        same(a, b, 1, 60)
        assert (b.root / "安装包/large.apk").read_bytes() == package
        # The program goes on with the parts the server lacks. Only what was on its way is lost with every break: four
        # parts, and once more when the server no longer knows the login.
        whole, part = 23, 530_000
        assert there > 8 and sent() - before < (whole - there) * part + 200_000, (there, before, sent())
        assert sent() < (whole + 16) * part, sent()
        total = sent()
        # A small file does not wait for a large one.
        a.write("安装包/another.apk", os.urandom(12_000_000))
        until(lambda: a.rows("安装包")["another.apk"][0] == "up", "It does not start")
        a.write("文档/note.txt", "quick")
        quick = until(lambda: (b.root / "文档/note.txt").exists(), "The small file waits")
        assert not (b.root / "安装包/another.apk").exists() and quick < 8, quick
        same(a, b, 3, 60)
        print(f"PASS: goes on after every break ({total / 1e6:.1f} MB sent for 12 MB); a small file overtakes in {quick:.1f} s")


def many(exe):
    with two_computers(exe) as (service, a, b):
        # More than a careless computer could ask the server about in a minute.
        for n in range(400):
            a.write(f"文档/照片/{n % 20}/图片 {n}.txt", f"{n}" * 50)
        took = same(a, b, 400, 60)
        until(lambda: a.rows("文档") == {"照片": ("have", "have")}, lambda: str(a.rows("文档")))
        # Renaming a folder with all of them moves nothing.
        carried = list(b.line.carried)
        os.rename(b.root / "文档/照片", b.root / "文档/相册")
        moved = until(lambda: (a.root / "文档/相册/0").exists() and not (a.root / "文档/照片").exists() and a.files() == b.files(),
                      lambda: f"{len(a.files())} {len(b.files())}", 60)
        assert b.line.carried[0] - carried[0] < 1_500_000, b.line.carried[0] - carried[0]
        a.act("delete", folder=a.folder("文档"), rows=["相册/"], everywhere=True)
        gone = until(lambda: not b.files(), "They are still there", 60)
        until(lambda: service.stored() == 0, "The server keeps some")
        # At rest nobody works.
        time.sleep(2)
        before = [cpu(computer.process) for computer in (a, b)]
        time.sleep(5)
        busy = [after - start for after, start in zip([cpu(computer.process) for computer in (a, b)], before)]
        assert max(busy) < 0.3, busy
        print(f"PASS: 400 files in {took:.1f} s, renamed in {moved:.1f} s, deleted in {gone:.1f} s; "
              f"{max(busy) / 5 * 100:.1f} % of a processor at rest")


def cpu(process):
    """Seconds of processor time a program has used."""
    import ctypes
    times = [ctypes.c_uint64() for _ in range(4)]
    ctypes.windll.kernel32.GetProcessTimes(ctypes.c_void_p(int(process._handle)), *map(ctypes.byref, times))
    return (times[2].value + times[3].value) / 1e7


def main():
    suites = {"everyday": everyday, "breaks": breaks, "many": many}
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path)
    parser.add_argument("--suite", choices=["all", *suites], default="all")
    args = parser.parse_args()
    for name, suite in suites.items():
        if args.suite in ("all", name):
            suite(args.exe.resolve(strict=True))


if __name__ == "__main__":
    main()
