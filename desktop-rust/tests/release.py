"""Recheck the extracted ZIP, local startup and rollback without live user settings."""
import argparse
import hashlib
import http.client
import json
import os
from pathlib import Path
import socket
import statistics
import subprocess
import tempfile
import time
import zipfile

ROOT = Path(__file__).resolve().parents[1]
HIDDEN = getattr(subprocess, "CREATE_NO_WINDOW", 0)


def sha(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def extract(archive, destination):
    expected = archive.with_suffix(".zip.sha256").read_text(encoding="ascii").split()[0]
    assert sha(archive) == expected, "Zip checksum mismatch"
    with zipfile.ZipFile(archive) as package:
        names = package.namelist()
        assert len(set(names)) == len(names)
        for name in names:
            target = (destination / name).resolve()
            assert target.is_relative_to(destination) and ":" not in name and "\\" not in name
            if name == "package.txt":
                assert package.read(name).strip()
            assert target.suffix.lower() not in {".pem", ".key", ".dpapi", ".log", ".sqlite3", ".db"}
            if name.endswith(".json"):
                assert name == "desktop/dev-tools/text.json", name
            if name.startswith("desktop/"):
                original = ROOT.parent / name
                assert package.read(name) == original.read_bytes(), name
        package.extractall(destination)
    for name in ("desktop-tools.exe", "desktop-android.exe", "desktop-phone.exe", "desktop-screen.exe", "desktop_logs.dll", "tnotes-backend.exe"):
        assert sha(destination / "bin" / name) == sha(ROOT / "target" / "release" / name)
    print(f"Verified {len(names)} files, original UI resources and release binary hashes")


def run(command, env):
    subprocess.run(command, env=env, timeout=25, check=True, creationflags=HIDDEN,
                   stdout=subprocess.DEVNULL, stdin=subprocess.DEVNULL)


def health(port, path):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=1)
    try:
        conn.request("GET", path)
        response = conn.getresponse()
        assert response.status == 200, response.status
        return response.read()
    finally:
        conn.close()


def timed_sample(root, profile, env):
    with socket.socket() as channel:
        channel.bind(("127.0.0.1", 0))
        port = channel.getsockname()[1]
    env = dict(env, TNOTES_DATA=str(profile), TNOTES_PORT=str(port),
               TNOTES_CONFIG=str(profile / "server.json"), TNOTES_NO_AI_SYNC="1")
    toolbar = root / "bin/desktop-tools.exe"
    start = time.perf_counter()
    run([toolbar, "--self-test"], env)
    toolbar_ms = (time.perf_counter() - start) * 1000
    assert not profile.exists()
    start = time.perf_counter()
    with subprocess.Popen([root / "bin/tnotes-backend.exe"], cwd=root, env=env,
                          creationflags=HIDDEN, stdin=subprocess.DEVNULL) as process:
        try:
            while True:
                if process.poll() is not None or time.perf_counter() - start > 8:
                    raise RuntimeError("Failed to start backend")
                try:
                    data = json.loads(health(port, "/health"))
                    assert data["app"] == "TNotes"
                    break
                except OSError:
                    time.sleep(0.01)
            ms = (time.perf_counter() - start) * 1000
            assert profile.is_dir()
            run([toolbar, "--backend-only"], env)
            assert process.poll() is None
            assert b"T Notes" in health(port, "/?v=4")
            for resource in ("/style.css", "/app.js", "/crypto.js", "/rich.js", "/grammar.js", "/bank.js", "/folders.js", "/notebook.js", "/notedoc.js", "/noteedit.js", "/noteicons.js", "/pictures.js", "/notebook.css", "/lucide.js", "/icon.svg"):
                assert health(port, resource) == (root / "desktop/t-notes/client/web" / resource[1:]).read_bytes()
        finally:
            if process.poll() is None:
                process.terminate()
    return toolbar_ms, ms


def test_install(root, state, env):
    def invoke(script, *options):
        run(["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned",
             "-File", root / script, "-TestRoot", state, *options], env)

    invoke("Install.ps1", "-WhatIf")
    assert not state.exists()
    invoke("Install.ps1")
    invoke("Install.ps1")
    settings = json.loads((state / "startup.json").read_text(encoding="utf-8-sig"))
    assert settings["Run"].endswith('" --watchdog')
    assert Path(settings["Shortcut"]).is_relative_to(state)
    update = json.loads((state / "update.json").read_text(encoding="utf-8-sig"))
    assert Path(update["Source"]) == root
    assert update["Package"] == (root / "package.txt").read_text(encoding="ascii").strip()
    run([settings["Shortcut"], "--self-test"], env)
    invoke("Restore.ps1", "-Legacy")
    assert json.loads((state / "startup.json").read_text(encoding="utf-8-sig"))["Run"] is None
    print("Isolated install, repeat install, installed self-test and rollback passed")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--samples", type=int, default=5)
    args = parser.parse_args()
    assert 1 <= args.samples <= 50
    env = {k: v for k, v in os.environ.items() if not k.startswith(("TNOTES_", "DESKTOP_SOURCE_DIR", "DESKTOP_RUST_BIN"))}
    with tempfile.TemporaryDirectory(prefix="rust-release-") as work:
        folder = Path(work).resolve()
        root = folder / "Desktop Tools 测试"
        extract(ROOT / "dist/DesktopTools-Rust.zip", root)
        test_install(root, folder / "test-install", env)
        samples = [timed_sample(root, folder / f"profile-{i}", env) for i in range(args.samples)]
        a, b = map(statistics.median, zip(*samples))
        print(f"Median of {len(samples)} runs: hidden toolbar test {a:.1f} ms, empty backend to health {b:.1f} ms")


if __name__ == "__main__":
    main()
