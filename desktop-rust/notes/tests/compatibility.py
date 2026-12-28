"""Exercise the original T Notes clients against a disposable Rust backend.

Build tnotes-backend, then run this script with the executable path. Requires
Node 22+, OpenSSL (or Git for Windows), Chrome and the project's Playwright.
The Python server and every browser profile use only temporary test data.
"""
import argparse
import base64
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import uuid
from contextlib import contextmanager

HERE = Path(__file__).resolve().parent
DESKTOP = HERE.parents[2] / "desktop"
NOTES = DESKTOP / "t-notes"
NODE = os.environ.get("TNOTES_NODE") or shutil.which("node")
OPENSSL = shutil.which("openssl") or str(Path(os.environ.get("ProgramFiles", "")) / "Git/usr/bin/openssl.exe")
HIDDEN = getattr(subprocess, "CREATE_NO_WINDOW", 0)


def free_port():
    with socket.socket() as channel:
        channel.bind(("127.0.0.1", 0))
        return channel.getsockname()[1]


def certificate(work):
    conf = work / "certificate.cnf"
    conf.write_text(
        "[req]\ndistinguished_name=dn\nprompt=no\nx509_extensions=test\n"
        "[dn]\nCN=TNotes test only\n[test]\nsubjectAltName=IP:127.0.0.1\n"
        "basicConstraints=critical,CA:true\n",
        encoding="ascii",
    )
    subprocess.run(
        [OPENSSL, "req", "-new", "-x509", "-newkey", "rsa:2048", "-nodes",
         "-days", "1", "-config", conf, "-keyout", work / "key.pem",
         "-out", work / "server-ca.pem"],
        cwd=work, creationflags=HIDDEN, check=True, timeout=30, capture_output=True,
    )


def run_fixture(env, name, *args):
    test = subprocess.run(
        [NODE, "--require", HERE / "use-rust.cjs", NOTES / "tests" / name, *map(str, args)],
        env=env, cwd=env["TNOTES_TEST_ROOT"], creationflags=HIDDEN, capture_output=True, timeout=300,
    )
    print(test.stdout.decode("utf-8", errors="replace"), end="", flush=True)
    if test.stderr:
        print(test.stderr.decode("utf-8", errors="replace"), end="", file=sys.stderr)
    test.check_returncode()


@contextmanager
def service(command, env, port, http=False):
    server = subprocess.Popen(command, cwd=env["TNOTES_TEST_ROOT"], env=env, creationflags=HIDDEN)
    try:
        deadline = time.monotonic() + 12
        while server.poll() is None and time.monotonic() < deadline:
            try:
                if http:
                    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
                    with opener.open(f"http://127.0.0.1:{port}/health", timeout=1) as reply:
                        assert json.load(reply)["app"] == "TNotes"
                else:
                    with socket.create_connection(("127.0.0.1", port), timeout=1):
                        pass
                break
            except OSError:
                time.sleep(0.1)
        else:
            raise RuntimeError(f"Test process on port {port} failed to start")
        yield
    finally:
        if server.poll() is None:
            server.terminate()
        server.wait(timeout=10)


def stale_page(work, env, port, backend):
    """Restart twice while a tab is open. Keep the user's draft through a failed save."""
    def wait_for(name):
        deadline = time.monotonic() + 50
        while not (work / name).is_file():
            if probe.poll() is not None or time.monotonic() > deadline:
                raise RuntimeError(f"Stale page test failed before {name}")
            time.sleep(0.1)

    probe = None
    try:
        with backend(port, "first"):
            probe = subprocess.Popen(
                [NODE, HERE / "recovery.cjs", str(port), work],
                cwd=work, env=env, creationflags=HIDDEN, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            )
            wait_for("page-ready")
        with backend(port, "first"):
            (work / "agent-restarted").touch()
            wait_for("draft-ready")
        (work / "backend-down").touch()
        wait_for("failed-save-confirmed")
        with backend(port, "first"):
            (work / "backend-recovered").touch()
            if probe.wait(timeout=45):
                raise RuntimeError("Failed to recover after restart")
        assert not (work / "first/remembered-session.dpapi").exists()
    finally:
        if probe:
            if probe.poll() is None:
                probe.terminate()
            print(probe.communicate(timeout=10)[0].decode("utf-8", errors="replace"), end="", flush=True)


def archive_roundtrip(work, backend, port):
    """Upload and retrieve a fictional archive via two independent archive directories."""
    original = gzip.compress(json.dumps({
        "Session": "test-only", "Records": [{"Question": "QA archive round trip"}],
    }).encode("utf-8"))
    for direction in ("uploaded", "downloaded"):
        root = work / direction
        root.mkdir()
        session = root / "sessions/test-only.json.gz"
        status = root / "sync-status.json"
        with backend(port, "second", records=root):
            deadline = time.monotonic() + 35
            while not session.parent.exists():
                if time.monotonic() > deadline:
                    raise RuntimeError("AI worker failed to start")
                time.sleep(0.1)
            if direction == "uploaded":
                session.write_bytes(original)
            (root / "sync-request").touch()
            while True:
                if time.monotonic() > deadline:
                    raise RuntimeError("AI worker failed to sync")
                if status.exists():
                    summary = json.loads(status.read_text(encoding="utf-8"))
                    if summary["state"] != "running":
                        break
                time.sleep(0.1)
            assert summary["state"] == "ok" and summary[direction] == 1, summary
            assert session.read_bytes() == original
    print("PASS: encrypted AI archive round trip with no user history", flush=True)


def legacy_import(backend, port):
    """The previous desktop agent owns both writes. The Rust agent must read them unchanged."""
    origin = f"http://127.0.0.1:{port}"
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

    def api(route, payload=None):
        headers = {"Content-Type": "application/json", "X-TNotes-CSRF": csrf}
        body = json.dumps(payload).encode("utf-8") if payload is not None else None
        req = urllib.request.Request(origin + route, body, headers, method="PUT" if body else "GET")
        with opener.open(req, timeout=15) as response:
            return json.load(response)

    data = {"profile": {"id": "fictional-test-id"}, "items": []}
    session = {"version": 1, "vaultId": data["profile"]["id"],
               "encryptionKey": "A" * 43 + "=", "auth": "ab" * 32}
    csrf = ""
    with backend(port, "legacy", legacy=True):
        csrf = api("/api/bootstrap")["csrf"]
        assert api("/api/cache", {"data": data, "version": 0})["version"] == 1
        assert api("/api/session", session)["remembered"]
    with backend(port, "legacy"):
        csrf = api("/api/bootstrap")["csrf"]
        assert api("/api/cache") == {"version": 1, "data": data}
        assert api("/api/session")["session"] == session
    print("PASS: Rust reads the original Node cache and PowerShell-protected Windows session", flush=True)


def sync(work, env):
    server_port, first_port, second_port = free_port(), free_port(), free_port()
    invitation = "test-enrollment-only"
    server_config = work / "service.json"
    server_config.write_text(json.dumps({
        "host": "127.0.0.1", "port": server_port, "database": str(work / "vault.sqlite3"),
        "cert": str(work / "server-ca.pem"), "key": str(work / "key.pem"),
        "enrollment_digest": hashlib.sha256(invitation.encode()).hexdigest(),
    }), encoding="utf-8")
    config = work / "server.json"
    config.write_text(json.dumps({"url": f"https://127.0.0.1:{server_port}/"}), encoding="utf-8")

    def backend(port, name, legacy=False, records=None):
        data = work / name
        data.mkdir(exist_ok=True)
        client_env = {**env, "TNOTES_PORT": str(port), "TNOTES_DATA": str(data), "TNOTES_CONFIG": str(config)}
        if records:
            # All transcript sources must be empty. Only this fixture's synthetic archive is visible.
            client_env.update(TNOTES_AI_RECORDS=str(records), CODEX_HOME=str(work / ".codex"),
                              USERPROFILE=str(work), HOME=str(work), LOCALAPPDATA=str(work / "local"))
            client_env.pop("TNOTES_NO_AI_SYNC", None)
        command = [NODE, NOTES / "client/desktop.cjs"] if legacy else [env["TNOTES_TEST_BIN"]]
        return service(command, client_env, port, http=True)

    first = work / "first"
    first.mkdir()
    (first / "enrollment.once").write_text(invitation, encoding="utf-8")
    legacy_import(backend, first_port)
    with service([sys.executable, NOTES / "server/server.py", "--config", server_config], env, server_port):
        with backend(first_port, "first"), backend(second_port, "second"):
            run_fixture(env, "browser_test.cjs", first_port, second_port, work)
        assert not (first / "enrollment.once").exists()
        # The original backend must be able to read the Rust-generated cache and DPAPI session.
        for legacy in (True, False):
            with backend(second_port, "second", legacy=legacy):
                run_fixture(env, "browser_test.cjs", first_port, second_port, work, "restart")
        archive_roundtrip(work, backend, second_port)
        stale_page(work, env, first_port, backend)

    for file in [first / "encrypted-cache.json", work / "second/encrypted-cache.json",
                 work / "second/remembered-session.dpapi", work / "vault.sqlite3"]:
        content = file.read_bytes()
        for plaintext in (b"Cross-device QA note", b"QA-secret-do-not-store-plaintext", b"QA-passphrase-only-2026"):
            assert plaintext not in content, f"Unexpected plaintext in {file.name}"
    print("PASS: two Rust clients, original server, legacy login and encrypted cache compatibility")


def pictures(work, env):
    """A picture of the notebook goes up through one backend and comes down through another, byte for byte."""
    folder = work / "pictures"
    folder.mkdir()
    port, first, second = free_port(), free_port(), free_port()
    invitation, vault, name = "test-enrollment-only", str(uuid.uuid4()), "qa-pictures"
    (folder / "service.json").write_text(json.dumps({
        "host": "127.0.0.1", "port": port, "database": str(folder / "vault.sqlite3"),
        "cert": str(work / "server-ca.pem"), "key": str(work / "key.pem"),
        "enrollment_digest": hashlib.sha256(invitation.encode()).hexdigest(),
    }), encoding="utf-8")
    # The certificate is looked for beside the client's configuration.
    shutil.copy(work / "server-ca.pem", folder / "server-ca.pem")
    (folder / "server.json").write_text(json.dumps({"url": f"https://127.0.0.1:{port}/"}), encoding="utf-8")
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

    def backend(port, name):
        (folder / name).mkdir()
        return service([env["TNOTES_TEST_BIN"]], {**env, "TNOTES_PORT": str(port), "TNOTES_DATA": str(folder / name),
                                                  "TNOTES_CONFIG": str(folder / "server.json")}, port, http=True)

    def ask(port, method, route, body=None, token=""):
        origin = f"http://127.0.0.1:{port}"
        with opener.open(origin + "/api/bootstrap", timeout=15) as reply:
            headers = {"X-TNotes-CSRF": json.load(reply)["csrf"], "Authorization": "Bearer " + token}
        data = json.dumps(body).encode() if isinstance(body, dict) else body
        if data:
            headers["Content-Type"] = "application/json" if isinstance(body, dict) else "application/octet-stream"
        try:
            with opener.open(urllib.request.Request(origin + route, data, headers, method=method), timeout=30) as reply:
                return reply.status, reply.read()
        except urllib.error.HTTPError as refused:
            return refused.code, refused.read()

    sealed = {"iv": base64.b64encode(b"x" * 12).decode(), "data": base64.b64encode(b"s" * 32).decode()}
    with service([sys.executable, NOTES / "server/server.py", "--config", folder / "service.json"], env, port):
        with backend(first, "one"), backend(second, "two"):
            (folder / "one" / "enrollment.once").write_text(invitation, encoding="utf-8")
            status, answer = ask(first, "POST", "/v1/register", {
                "id": vault, "name": name, "salt": base64.b64encode(b"s" * 16).decode(), "check": sealed, "auth": "a" * 64})
            assert status == 200, answer
            tokens = [json.loads(ask(at, "POST", "/v1/login", {"name": name, "auth": "a" * 64})[1])["token"]
                      for at in (first, second)]
            for size in (300_000, 4 * 1024 * 1024 + 28):
                picture, content = str(uuid.uuid4()), os.urandom(size)
                part = f"/v1/files/part?object={picture}&n=0"
                assert ask(first, "PUT", f"/api/pictures/{picture}", content)[0] == 200
                assert json.loads(ask(first, "GET", "/api/pictures")[1])["waiting"] == [picture]
                entry = {"id": picture, "base": 0, "envelope": sealed, "object": {"id": picture, "parts": 1, "size": size}}
                status, answer = ask(first, "PUT", "/v1/files", {"items": [entry]}, tokens[0])
                assert status == 200 and json.loads(answer)["items"][0]["rev"] == 1, answer
                assert ask(second, "GET", part, token=tokens[1])[0] == 425
                assert ask(first, "PUT", part, content, tokens[0])[0] == 200
                assert ask(first, "POST", f"/api/pictures/{picture}")[0] == 200
                assert json.loads(ask(first, "GET", "/api/pictures")[1])["waiting"] == []
                assert ask(second, "GET", part, token=tokens[1]) == (200, content)
                assert ask(second, "PUT", f"/api/pictures/{picture}?sent=1", content)[0] == 200
                assert ask(second, "GET", f"/api/pictures/{picture}") == (200, content)
                assert ask(second, "GET", part)[0] == 401
    print("PASS: pictures of the notebook between two backends and the original server", flush=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path)
    parser.add_argument("--suite", choices=["all", "relay", "sync", "pictures", "ui"], default="all")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="tnotes-rust-") as directory:
        work = Path(directory)
        env = {**os.environ, "TNOTES_TEST_ROOT": str(work), "TEMP": str(work), "TMP": str(work),
               "TNOTES_NO_AI_SYNC": "1", "DESKTOP_SOURCE_DIR": str(DESKTOP),
               "TNOTES_TEST_BIN": str(args.exe.resolve(strict=True)), "PYTHONDONTWRITEBYTECODE": "1"}
        for name in ("TNOTES_AI_RECORDS", "TNOTES_OPEN_LOG", "TNOTES_UI_SHOTS"):
            env.pop(name, None)
        if args.suite != "ui":
            certificate(work)
        if args.suite in ("all", "relay"):
            run_fixture(env, "relay_retry_test.cjs", work)
        if args.suite in ("all", "sync"):
            sync(work, env)
        if args.suite in ("all", "pictures"):
            pictures(work, env)
        if args.suite in ("all", "ui"):
            run_fixture(env, "ui_features_test.cjs")


if __name__ == "__main__":
    main()
