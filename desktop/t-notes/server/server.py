"""T Notes ciphertext sync service; Python standard library only."""
import argparse
import base64
import hashlib
import hmac
import http.client
import json
import math
import os
import re
import secrets
import shutil
import sqlite3
import ssl
import sys
import threading
import time
import uuid
from collections import defaultdict, deque
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

MAX_BODY = 262144
MAX_VAULT_BYTES = 16 * 1024 * 1024
# Blobs: larger encrypted items (compressed AI conversation archives) kept apart from the notes records.
MAX_BLOB_BYTES = 32 * 1024 * 1024
MAX_BLOBS = 4000
LIMITS = {"records": (MAX_VAULT_BYTES, 2000), "blobs": (MAX_BLOB_BYTES, MAX_BLOBS)}
# Shared files, see Files. Their content lies beside the database, up to the limit ("files_limit" in the config, in
# bytes) and never on the last of the disk.
FILES_LIMIT = 20 * 1024 ** 3
FILES_SPARE = 2 * 1024 ** 3
MAX_PART = 4 * 1024 * 1024 + 4096
MAX_PARTS = 16384
MAX_ENTRIES = 20000
PAGE = 400
KEEP_GONE = 180 * 86400
# How long a request may wait for news, and how many may at once: each holds one of the server's slots.
MAX_WAIT = 25
MAX_WAITING = 8
# Requests a minute from one address, which all computers of an office share. Every small file takes one from the
# computer that has it and one from each that gets it.
RATES = {"auth": 15, "api": 180, "files": 6000}
# Records asked for by id: how many one request may name, and about how much one answer carries. A page asks again for
# those that did not fit, so a slow line never has to bring everything within one time limit.
MAX_ASKED = 100
ANSWER = 400000
NAME = re.compile(r"^[a-zA-Z0-9_-]{3,40}$")
ID = re.compile(r"[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}")
# The phone page: plain files in one folder, served only on the phone listener ("mobile" in the config). Only names
# of this shape and these types are served, so nothing else on the server can be reached through it.
PAGE_TYPES = {".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8",
              ".svg": "image/svg+xml", ".webmanifest": "application/manifest+json"}
PAGE_NAME = re.compile(r"^[a-z0-9][a-z0-9-]*\.[a-z]+$")
PAGE_POLICY = ("default-src 'self'; img-src 'self' data: blob: https://webquoteklinepic.eastmoney.com/GetPic.aspx; "
               "style-src 'self'; script-src 'self'; connect-src 'self'; "
               "base-uri 'none'; form-action 'none'; frame-ancestors 'none'; manifest-src 'self'")


class ApiError(Exception):
    def __init__(self, status, message):
        self.status, self.message = status, message


def envelope(value):
    if not isinstance(value, dict) or set(value) != {"iv", "data"}:
        raise ApiError(400, "Invalid encrypted envelope")
    try:
        if len(base64.b64decode(value["iv"], validate=True)) != 12:
            raise ValueError()
        if not 16 <= len(base64.b64decode(value["data"], validate=True)) <= 160000:
            raise ValueError()
    except (ValueError, TypeError):
        raise ApiError(400, "Invalid encrypted envelope")
    return json.dumps(value, separators=(",", ":"), sort_keys=True)


def identifier(value):
    try:
        return str(uuid.UUID(value))
    except (ValueError, TypeError, AttributeError):
        raise ApiError(400, "Invalid record id")


def _market_json(path, limit):
    conn = http.client.HTTPConnection("127.0.0.1", 9000, timeout=2)
    try:
        conn.request("GET", path)
        response = conn.getresponse()
        if response.status == 400:
            raise ApiError(400, "Invalid market date")
        if response.status == 404:
            raise ApiError(404, "No market snapshot")
        raw = response.read(limit + 1)
        if response.status != 200 or len(raw) > limit:
            raise ValueError()
        data = json.loads(raw)
        if not isinstance(data, dict) or data.get("success") is not True:
            raise ValueError()
        return data
    except (ValueError, OSError, http.client.HTTPException):
        raise ApiError(503, "Market snapshot unavailable") from None
    finally:
        conn.close()


def _five_pull_yin_yang(day):
    # Page 13 already applies the five-pull rule. Match its third column, not the Excel picks.
    data = _market_json("/api/pz1/focus?page=13&date=" + day, 2 * 1024 * 1024)
    groups = data.get("groups")
    rows = groups.get("five_pull_center_10d") if isinstance(groups, dict) else None
    if (data.get("page") != 13 or str(data.get("date")).replace("-", "") != day
            or not isinstance(rows, list)):
        raise ApiError(503, "Invalid five-pull snapshot")
    metric = "body_center_ma5_avg_pct_10d"
    stocks = []
    for row in rows:
        if not isinstance(row, dict) or str(row.get("yi_yin_yi_yang_10d")).strip().lower() not in ("1", "true", "yes", "y"):
            continue
        code, gain, distance = row.get("code"), row.get("today_change"), row.get(metric)
        if (not isinstance(code, str) or not re.fullmatch(r"[0-9]{6}", code)
                or type(gain) not in (int, float) or not math.isfinite(gain)):
            continue
        if type(distance) not in (int, float) or not math.isfinite(distance):
            distance = None
        stocks.append({"code": code, "name": str(row.get("name") or code)[:80],
                       "nearly_bare_yin_yang_10d": row.get("nearly_bare_yin_yang_10d") is True,
                       "today_change": gain, metric: distance})
    # Stable sort retains page 13's gain/code order on ties. Missing is not zero.
    stocks.sort(key=lambda s: s[metric] if s[metric] is not None else -math.inf, reverse=True)
    return {"stocks": stocks, "updated_at": str(data.get("updated_at") or "")}


def read_intraday(day=""):
    # Forward only a validated date, never the original query, token or cookies.
    if day and not re.fullmatch(r"[0-9]{8}", day):
        raise ApiError(400, "Invalid market date")
    data = _market_json("/api/pz/intraday" + ("?date=" + day if day else ""), 512 * 1024)
    date = data.get("date")
    if (not isinstance(date, str) or not re.fullmatch(r"[0-9]{8}", date)
            or (day and date != day) or not isinstance(data.get("stocks"), list)):
        raise ApiError(503, "Market snapshot unavailable")
    # Use the actual session returned on weekends and before the first scan.
    try:
        data["five_pull_yin_yang"] = _five_pull_yin_yang(date)
    except ApiError as error:
        data["five_pull_yin_yang"] = {"unavailable": error.status}
    return data


def page_file(folder, path):
    """The phone page's file for a request path, as (bytes, content type); "/" is index.html."""
    name = "index.html" if path in ("", "/") else path[1:]
    suffix = Path(name).suffix
    if not PAGE_NAME.fullmatch(name) or suffix not in PAGE_TYPES:
        raise ApiError(404, "Not found")
    base = Path(folder).resolve()
    target = (base / name).resolve()
    if target.parent != base or not target.is_file():
        raise ApiError(404, "Not found")
    return target.read_bytes(), PAGE_TYPES[suffix]


class Store:
    def __init__(self, db_path, enrollment_digest=""):
        self.path = str(db_path)
        self.enrollment_digest = enrollment_digest
        self.market_guard = threading.Lock()
        self.market = {}
        with self.connect() as db:
            db.executescript("""
                PRAGMA journal_mode=WAL;
                CREATE TABLE IF NOT EXISTS users (
                    id TEXT PRIMARY KEY, name TEXT UNIQUE NOT NULL,
                    salt TEXT NOT NULL, check_blob TEXT NOT NULL, auth_hash TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS records (
                    owner TEXT NOT NULL REFERENCES users(id), id TEXT NOT NULL,
                    rev INTEGER NOT NULL, envelope TEXT NOT NULL, updated INTEGER NOT NULL,
                    PRIMARY KEY(owner,id)
                );
                CREATE TABLE IF NOT EXISTS blobs (
                    owner TEXT NOT NULL REFERENCES users(id), id TEXT NOT NULL,
                    rev INTEGER NOT NULL, envelope TEXT NOT NULL, updated INTEGER NOT NULL,
                    PRIMARY KEY(owner,id)
                );
            """)

    @contextmanager
    def connect(self):
        db = sqlite3.connect(self.path, timeout=15)
        db.row_factory = sqlite3.Row
        db.execute("PRAGMA foreign_keys=ON")
        try:
            with db:
                yield db
        finally:
            db.close()

    def profile(self, name):
        with self.connect() as db:
            row = db.execute("SELECT * FROM users WHERE name=?", (name,)).fetchone()
        if row is None:
            raise ApiError(404, "Vault not found")
        return {"id": row["id"], "name": row["name"], "salt": row["salt"],
                "check": json.loads(row["check_blob"]), "kdf": "pbkdf2-sha256-hkdf-v1"}

    def register(self, data, invitation):
        if not self.enrollment_digest or not hmac.compare_digest(
                hashlib.sha256(invitation.encode()).hexdigest(), self.enrollment_digest):
            raise ApiError(403, "Enrollment not authorized")
        name, user_id = data.get("name", ""), identifier(data.get("id"))
        if not isinstance(name, str) or not NAME.fullmatch(name):
            raise ApiError(400, "Use 3-40 letters, numbers, hyphens or underscores")
        try:
            if len(base64.b64decode(data["salt"], validate=True)) != 16:
                raise ValueError()
        except (KeyError, ValueError, TypeError):
            raise ApiError(400, "Invalid KDF salt")
        auth = data.get("auth", "")
        if not isinstance(auth, str) or not re.fullmatch(r"[0-9a-f]{64}", auth):
            raise ApiError(400, "Invalid authentication proof")
        check = envelope(data.get("check"))
        try:
            with self.connect() as db:
                db.execute("BEGIN IMMEDIATE")
                # This private deployment permits one owner; enrollment is single-use.
                if db.execute("SELECT COUNT(*) FROM users").fetchone()[0]:
                    raise ApiError(409, "Owner already enrolled; use the existing vault")
                db.execute("INSERT INTO users VALUES(?,?,?,?,?)", (
                    user_id, name, data["salt"], check, hashlib.sha256(auth.encode()).hexdigest()))
        except sqlite3.IntegrityError:
            raise ApiError(409, "Vault already exists")
        return self.profile(name)

    def login(self, name, auth):
        with self.connect() as db:
            row = db.execute("SELECT id,auth_hash FROM users WHERE name=?", (name,)).fetchone()
        digest = hashlib.sha256(str(auth).encode()).hexdigest()
        if row is None or not hmac.compare_digest(row["auth_hash"], digest):
            raise ApiError(401, "Invalid credentials")
        return row["id"]

    def list_records(self, owner):
        with self.connect() as db:
            rows = db.execute("SELECT id,rev,envelope,updated FROM records WHERE owner=? ORDER BY updated,id", (owner,)).fetchall()
        return [{"id": row["id"], "rev": row["rev"], "envelope": json.loads(row["envelope"]),
                 "updated": row["updated"]} for row in rows]

    def compare_records(self, owner, known):
        """Tells a page what has changed. `known` stands for the records it has: the SHA-256 of a line "id rev iv" for
        each, in the order of the ids. If there is a difference each record is listed that way, without its content:
        every version is encrypted with a nonce (iv) of its own, so two with the same one are the same."""
        with self.connect() as db:
            listed = [(row["id"], row["rev"], json.loads(row["envelope"])["iv"]) for row in
                      db.execute("SELECT id,rev,envelope FROM records WHERE owner=? ORDER BY id", (owner,))]
        lines = "\n".join("%s %d %s" % record for record in listed)
        return {"same": True} if hashlib.sha256(lines.encode()).hexdigest() == known else {"list": listed}

    def some_records(self, owner, ids):
        items, room = [], ANSWER
        with self.connect() as db:
            for record_id in ids[:MAX_ASKED]:
                row = db.execute("SELECT id,rev,envelope,updated FROM records WHERE owner=? AND id=?", (owner, identifier(record_id))).fetchone()
                if row is None:
                    continue
                room -= len(row["envelope"])
                if items and room < 0:
                    break
                items.append({"id": row["id"], "rev": row["rev"], "envelope": json.loads(row["envelope"]), "updated": row["updated"]})
        return items

    def intraday(self, day):
        with self.market_guard:
            now = time.monotonic()
            self.market = {d: entry for d, entry in self.market.items() if entry[0] > now}
            if day not in self.market:
                result = read_intraday(day)
                self.market[day] = (time.monotonic() + 1, result)
            return self.market[day][1]

    # The blob listing carries sizes only; each blob is fetched by id when it has changed.
    def list_blobs(self, owner):
        with self.connect() as db:
            rows = db.execute("SELECT id,rev,LENGTH(envelope) AS size,updated FROM blobs WHERE owner=? ORDER BY updated,id", (owner,)).fetchall()
        return {"items": [{"id": row["id"], "rev": row["rev"], "size": row["size"], "updated": row["updated"]} for row in rows],
                "used": sum(row["size"] for row in rows), "limit": MAX_BLOB_BYTES}

    def get_blob(self, owner, value):
        blob_id = identifier(value)
        with self.connect() as db:
            row = db.execute("SELECT id,rev,envelope,updated FROM blobs WHERE owner=? AND id=?", (owner, blob_id)).fetchone()
        if row is None:
            raise ApiError(404, "Blob not found")
        return {"id": row["id"], "rev": row["rev"], "envelope": json.loads(row["envelope"]), "updated": row["updated"]}

    def put(self, owner, data, table="records"):
        max_bytes, max_items = LIMITS[table]
        record_id, encoded = identifier(data.get("id")), envelope(data.get("envelope"))
        base = data.get("base")
        if type(base) is not int or base < 0:
            raise ApiError(400, "Invalid revision")
        with self.connect() as db:
            db.execute("BEGIN IMMEDIATE")
            row = db.execute(f"SELECT * FROM {table} WHERE owner=? AND id=?", (owner, record_id)).fetchone()
            # Retrying a write after a lost response is idempotent.
            if row is not None and row["envelope"] == encoded:
                return {"id": record_id, "rev": row["rev"]}
            if (row is None and base != 0) or (row is not None and row["rev"] != base):
                raise ApiError(409, "Revision conflict")
            used = db.execute(f"SELECT COALESCE(SUM(LENGTH(envelope)),0),COUNT(*) FROM {table} WHERE owner=?", (owner,)).fetchone()
            if used[0] - (len(row["envelope"]) if row else 0) + len(encoded) > max_bytes or (row is None and used[1] >= max_items):
                raise ApiError(413, "Vault quota exceeded")
            rev = (row["rev"] if row else 0) + 1
            db.execute(f"INSERT INTO {table} VALUES(?,?,?,?,?) ON CONFLICT(owner,id) DO UPDATE SET rev=excluded.rev,envelope=excluded.envelope,updated=excluded.updated",
                       (owner, record_id, rev, encoded, int(time.time() * 1000)))
        return {"id": record_id, "rev": rev}


class Files:
    """The files the computers share, as two kinds of things. An entry is a small encrypted envelope: a folder, a file's
    name and size, a computer. An object is one file's content, in numbered encrypted parts that lie as plain files
    beside the database. All the server knows is which entry uses which object, so that content nobody uses can go.
    Every change gives an entry the next number, and computers ask for what came after the last number they saw."""

    def __init__(self, store, folder=None, limit=FILES_LIMIT, spare=FILES_SPARE):
        self.store, self.limit, self.spare = store, limit, spare
        self.folder = Path(folder) if folder else Path(store.path).with_name("files")
        self.folder.mkdir(mode=0o700, parents=True, exist_ok=True)
        # Held while the list of objects and the folders on the disk change together.
        self.moving = threading.Lock()
        self.changed = threading.Condition()
        self.news = self.waiting = 0
        with store.connect() as db:
            db.executescript("""
                CREATE TABLE IF NOT EXISTS entries (
                    owner TEXT NOT NULL REFERENCES users(id), id TEXT NOT NULL,
                    rev INTEGER NOT NULL, seq INTEGER NOT NULL, envelope TEXT NOT NULL,
                    object TEXT, gone INTEGER NOT NULL, updated INTEGER NOT NULL,
                    PRIMARY KEY(owner,id)
                );
                CREATE INDEX IF NOT EXISTS entries_seq ON entries(owner,seq);
                CREATE INDEX IF NOT EXISTS entries_object ON entries(owner,object);
                CREATE TABLE IF NOT EXISTS objects (
                    owner TEXT NOT NULL REFERENCES users(id), id TEXT NOT NULL,
                    parts INTEGER NOT NULL, size INTEGER NOT NULL, have INTEGER NOT NULL, stored INTEGER NOT NULL,
                    PRIMARY KEY(owner,id)
                );
                CREATE TABLE IF NOT EXISTS counters (
                    owner TEXT PRIMARY KEY REFERENCES users(id), seq INTEGER NOT NULL, floor INTEGER NOT NULL
                );
            """)
        self.repair()

    def repair(self):
        """After a crash or a restored database: content without an entry goes, and the counts match the disk again."""
        with self.store.connect() as db:
            db.execute("BEGIN IMMEDIATE")
            known = {(row["owner"], row["id"]): row for row in db.execute("SELECT * FROM objects").fetchall()}
            for (owner, object_id), row in list(known.items()):
                if db.execute("SELECT 1 FROM entries WHERE owner=? AND object=?", (owner, object_id)).fetchone() is None:
                    db.execute("DELETE FROM objects WHERE owner=? AND id=?", (owner, object_id))
                    del known[(owner, object_id)]
                    continue
                have, stored = self.measure(owner, object_id)
                if (have, stored) != (row["have"], row["stored"]):
                    db.execute("UPDATE objects SET have=?,stored=? WHERE owner=? AND id=?", (have, stored, owner, object_id))
                    self.touch(db, owner, object_id)
        for leftover in self.folder.iterdir():
            if leftover.suffix == ".new":
                leftover.unlink(missing_ok=True)
            elif leftover.suffix == ".old":
                shutil.rmtree(leftover, ignore_errors=True)
            elif ID.fullmatch(leftover.name):
                for content in leftover.iterdir():
                    if ID.fullmatch(content.name) and (leftover.name, content.name) not in known:
                        shutil.rmtree(content, ignore_errors=True)

    def place(self, owner, object_id):
        # Both are ids the server itself has checked, so the path never leaves the folder.
        return self.folder / owner / object_id

    def measure(self, owner, object_id):
        try:
            with os.scandir(self.place(owner, object_id)) as found:
                sizes = [part.stat().st_size for part in found if part.name.isdigit()]
        except FileNotFoundError:
            sizes = []
        return len(sizes), sum(sizes)

    def numbers(self, db, owner):
        row = db.execute("SELECT seq,floor FROM counters WHERE owner=?", (owner,)).fetchone()
        return (row["seq"], row["floor"]) if row else (0, 0)

    def number(self, db, owner):
        db.execute("INSERT INTO counters VALUES(?,1,0) ON CONFLICT(owner) DO UPDATE SET seq=seq+1", (owner,))
        return self.numbers(db, owner)[0]

    def touch(self, db, owner, object_id):
        for row in db.execute("SELECT id FROM entries WHERE owner=? AND object=?", (owner, object_id)).fetchall():
            db.execute("UPDATE entries SET seq=? WHERE owner=? AND id=?", (self.number(db, owner), owner, row["id"]))

    def space(self, db, owner):
        """Bytes in use and the most there may be. Content still on its way counts in full from the start."""
        used, stored = db.execute("""SELECT COALESCE(SUM(CASE WHEN have=parts THEN stored ELSE MAX(size,stored) END),0),
            COALESCE(SUM(stored),0) FROM objects WHERE owner=?""", (owner,)).fetchone()
        return used, max(0, min(self.limit, stored + shutil.disk_usage(self.folder).free - self.spare))

    def tell(self):
        with self.changed:
            self.news += 1
            self.changed.notify_all()

    def sleep(self, news, end):
        """Waits for a change after `news`. False when the time is up, or when enough requests wait already."""
        with self.changed:
            if self.news == news and self.waiting >= MAX_WAITING:
                return False
            self.waiting += 1
            try:
                return self.changed.wait_for(lambda: self.news != news, max(0, end - time.monotonic()))
            finally:
                self.waiting -= 1

    def listing(self, owner, since, wait):
        """What changed after number `since`, the oldest change first; waits for the first when nothing did."""
        end = time.monotonic() + wait
        while True:
            news = self.news
            answer = self.page(owner, since)
            if answer["items"] or "reset" in answer or not self.sleep(news, end):
                return answer

    def page(self, owner, since):
        with self.store.connect() as db:
            db.execute("BEGIN")
            last, floor = self.numbers(db, owner)
            used, limit = self.space(db, owner)
            answer = {"items": [], "seq": last, "more": False, "used": used, "limit": limit}
            # A number from the future means that an older database was put back; one from before the last clearing
            # out, that entries went without a trace. Either way that computer reads the whole list again.
            if since > last or 0 < since < floor:
                return {**answer, "seq": 0, "more": True, "reset": "restored" if since > last else "cleared"}
            rows = db.execute("""SELECT e.*,o.parts,o.have,o.size FROM entries e
                LEFT JOIN objects o ON o.owner=e.owner AND o.id=e.object
                WHERE e.owner=? AND e.seq>? ORDER BY e.seq LIMIT ?""", (owner, since, PAGE + 1)).fetchall()
        if len(rows) > PAGE:
            rows = rows[:PAGE]
            answer.update(seq=rows[-1]["seq"], more=True)
        answer["items"] = [{
            "id": row["id"], "rev": row["rev"], "seq": row["seq"], "gone": bool(row["gone"]), "updated": row["updated"],
            "envelope": json.loads(row["envelope"]),
            "object": {"id": row["object"], "parts": row["parts"], "have": row["have"], "size": row["size"]} if row["object"] else None,
        } for row in rows]
        return answer

    @staticmethod
    def checked(item):
        """An entry as sent, or an error for the whole request."""
        if not isinstance(item, dict):
            raise ApiError(400, "Invalid entry")
        base, gone, content = item.get("base"), item.get("gone", False), item.get("object")
        if type(base) is not int or base < 0 or type(gone) is not bool or (gone and content is not None):
            raise ApiError(400, "Invalid entry")
        if content is not None:
            if not isinstance(content, dict) or type(content.get("parts")) is not int or type(content.get("size")) is not int:
                raise ApiError(400, "Invalid object")
            if not 1 <= content["parts"] <= MAX_PARTS or not 1 <= content["size"] <= content["parts"] * MAX_PART:
                raise ApiError(400, "Invalid object")
            content = (identifier(content.get("id")), content["parts"], content["size"])
        return identifier(item.get("id")), base, envelope(item.get("envelope")), content, gone

    def put(self, owner, data):
        """Writes entries in the order given. Each has its own answer: its new revision, or why it was not written."""
        items = data.get("items")
        if not isinstance(items, list) or not 1 <= len(items) <= 100:
            raise ApiError(400, "Invalid entries")
        items = [self.checked(item) for item in items]
        answers, left, unused = [], set(), []
        now = int(time.time() * 1000)
        with self.moving:
            with self.store.connect() as db:
                db.execute("BEGIN IMMEDIATE")
                for entry_id, base, sealed, content, gone in items:
                    row = db.execute("SELECT * FROM entries WHERE owner=? AND id=?", (owner, entry_id)).fetchone()
                    object_id = content[0] if content else None
                    # Retrying a write after a lost response is idempotent.
                    if row is not None and row["envelope"] == sealed and row["object"] == object_id:
                        answers.append({"id": entry_id, "rev": row["rev"], "seq": row["seq"]})
                        continue
                    rev = row["rev"] if row else 0
                    refused = {"error": 409} if rev != base else self.room(db, owner, row is None, content)
                    if refused:
                        answers.append({"id": entry_id, "rev": rev, **refused})
                        continue
                    seq = self.number(db, owner)
                    db.execute("INSERT OR REPLACE INTO entries VALUES(?,?,?,?,?,?,?,?)",
                               (owner, entry_id, rev + 1, seq, sealed, object_id, int(gone), now))
                    answers.append({"id": entry_id, "rev": rev + 1, "seq": seq})
                    if row is not None and row["object"]:
                        left.add(row["object"])
                # Looked at last: a renamed file is one entry less and one more with the same content.
                for object_id in left:
                    if db.execute("SELECT 1 FROM entries WHERE owner=? AND object=?", (owner, object_id)).fetchone() is None:
                        db.execute("DELETE FROM objects WHERE owner=? AND id=?", (owner, object_id))
                        unused.append(object_id)
                # Deleted files leave a small mark for computers that were away; after half a year it goes too.
                self.clear(db, owner, "updated<?", now - KEEP_GONE * 1000)
            # Out of the way at once, as the same content may be sent again; deleting it all may take a while.
            unused = [self.set_aside(self.place(owner, object_id)) for object_id in unused]
        for folder in unused:
            shutil.rmtree(folder, ignore_errors=True)
        self.tell()
        return {"items": answers}

    def set_aside(self, folder):
        away = self.folder / f"{secrets.token_hex(8)}.old"
        try:
            os.rename(folder, away)
        except FileNotFoundError:
            pass
        return away

    def clear(self, db, owner, which, value):
        """Drops marks of deleted files. A computer that has not seen them yet then reads the whole list again."""
        last = db.execute(f"SELECT MAX(seq) FROM entries WHERE owner=? AND gone=1 AND {which}", (owner, value)).fetchone()[0]
        if last is None:
            return False
        db.execute("DELETE FROM entries WHERE owner=? AND gone=1 AND seq<=?", (owner, last))
        db.execute("UPDATE counters SET floor=MAX(floor,?) WHERE owner=?", (last, owner))
        return True

    def room(self, db, owner, added, content):
        """Notes new content down so that its parts may come. Answers with the reason when it cannot be."""
        if added and db.execute("SELECT COUNT(*) FROM entries WHERE owner=?", (owner,)).fetchone()[0] >= MAX_ENTRIES:
            # The older half of the marks of deleted files makes room first.
            middle = db.execute("SELECT AVG(seq) FROM entries WHERE owner=? AND gone=1", (owner,)).fetchone()[0]
            if middle is None or not self.clear(db, owner, "seq<=?", middle):
                return {"error": 413, "full": "entries"}
        if content is None:
            return None
        object_id, parts, size = content
        known = db.execute("SELECT parts FROM objects WHERE owner=? AND id=?", (owner, object_id)).fetchone()
        if known is not None:
            return None if known["parts"] == parts else {"error": 400}
        used, limit = self.space(db, owner)
        if used + size > limit:
            return {"error": 413, "full": "space"}
        db.execute("INSERT INTO objects VALUES(?,?,?,?,0,0)", (owner, object_id, parts, size))
        return None

    def object(self, owner, value):
        object_id = identifier(value)
        with self.store.connect() as db:
            row = db.execute("SELECT * FROM objects WHERE owner=? AND id=?", (owner, object_id)).fetchone()
        if row is None:
            raise ApiError(404, "Object not found")
        return row

    def missing(self, owner, value):
        """The parts still to come, for an upload that goes on after an interruption."""
        row = self.object(owner, value)
        folder = self.place(owner, row["id"])
        present = {name for name in os.listdir(folder)} if folder.is_dir() else set()
        return {"id": row["id"], "parts": row["parts"], "missing": [n for n in range(row["parts"]) if str(n) not in present]}

    def put_part(self, owner, value, number, length, source):
        """Stores a part while it comes in, under its name only once it is whole."""
        row = self.object(owner, value)
        if not 0 <= number < row["parts"] or not 1 <= length <= MAX_PART:
            raise ApiError(400, "Invalid part")
        target = self.place(owner, row["id"]) / str(number)
        temporary = self.folder / f"{secrets.token_hex(8)}.new"
        try:
            with open(temporary, "wb") as part:
                left = length
                while left:
                    piece = source.read(min(left, 65536))
                    if not piece:
                        raise ConnectionResetError()
                    part.write(piece)
                    left -= len(piece)
                part.flush()
                os.fsync(part.fileno())
            with self.moving, self.store.connect() as db:
                db.execute("BEGIN IMMEDIATE")
                # Its last entry may have gone while the part was coming in.
                row = db.execute("SELECT * FROM objects WHERE owner=? AND id=?", (owner, row["id"])).fetchone()
                if row is None:
                    raise ApiError(404, "Object not found")
                before = target.stat().st_size if target.exists() else None
                target.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
                os.replace(temporary, target)
                have, stored = row["have"] + (before is None), row["stored"] + length - (before or 0)
                db.execute("UPDATE objects SET have=?,stored=? WHERE owner=? AND id=?", (have, stored, owner, row["id"]))
                # Computers hear of it when the content is complete; its entry stays as it is.
                complete = have == row["parts"] != row["have"]
                if complete:
                    self.touch(db, owner, row["id"])
        finally:
            temporary.unlink(missing_ok=True)
        if complete:
            self.tell()
        return {"have": have, "parts": row["parts"]}

    def open_part(self, owner, value, number):
        row = self.object(owner, value)
        if not 0 <= number < row["parts"]:
            raise ApiError(400, "Invalid part")
        try:
            return open(self.place(owner, row["id"]) / str(number), "rb")
        except FileNotFoundError:
            # The other computer may still be sending it.
            raise ApiError(425, "Not there yet")


class SyncServer(ThreadingHTTPServer):
    daemon_threads = True
    request_queue_size = 16

    def __init__(self, address, store, page_folder=None, files=None):
        super().__init__(address, Handler)
        self.store = store
        self.page_folder = page_folder
        self.files = files
        self.sessions = {}
        self.rates = defaultdict(deque)
        self.guard = threading.Lock()
        self.slots = threading.BoundedSemaphore(24)

    def process_request(self, request, client_address):
        if not self.slots.acquire(blocking=False):
            request.close()
            return
        try:
            super().process_request(request, client_address)
        except Exception:
            self.slots.release()
            raise

    def process_request_thread(self, request, client_address):
        try:
            super().process_request_thread(request, client_address)
        finally:
            self.slots.release()


class Handler(BaseHTTPRequestHandler):
    server_version = "TNotes/1"
    disable_nagle_algorithm = True
    # Bytes of the request's body that have not been read yet.
    unread = 0

    def setup(self):
        self.request.settimeout(15)
        if isinstance(self.request, ssl.SSLSocket):
            self.request.do_handshake()
        super().setup()

    def handle(self):
        try:
            super().handle()
        except (ConnectionError, TimeoutError, ssl.SSLError):
            pass

    def parse_request(self):
        # On a line with a long way to the server opening a connection takes longer than most requests, so the files
        # keep theirs. Everything else stays at one request per connection, as browsers would hold many open.
        self.protocol_version = "HTTP/1.0"
        if not super().parse_request():
            return False
        if (self.request_version == "HTTP/1.1" and urlsplit(self.path).path.startswith("/v1/files")
                and self.headers.get("Connection", "").lower() != "close"):
            self.protocol_version, self.close_connection = "HTTP/1.1", False
        return True

    def log_message(self, *_):
        pass

    def response(self, code, data):
        raw = json.dumps(data, ensure_ascii=False).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(raw)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.end_headers()
        self.wfile.write(raw)

    def page(self, raw, content_type):
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(raw)))
        # Always asked again, so a phone picks up a new version of the page at once.
        self.send_header("Cache-Control", "no-cache")
        self.send_header("Content-Security-Policy", PAGE_POLICY)
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("X-Frame-Options", "DENY")
        self.send_header("Referrer-Policy", "no-referrer")
        self.end_headers()
        self.wfile.write(raw)

    def limit(self, group):
        now = time.monotonic()
        with self.server.guard:
            # Bound rate-limit memory independently of attacker-controlled IP count.
            if len(self.server.rates) > 4096:
                self.server.rates = defaultdict(deque, {k:v for k,v in self.server.rates.items() if v and v[-1] > now-60})
                if len(self.server.rates) > 4096:
                    raise ApiError(503, "Busy")
            queue = self.server.rates[(self.client_address[0], group)]
            while queue and queue[0] < now - 60:
                queue.popleft()
            if len(queue) >= RATES[group]:
                raise ApiError(429, "Please wait before retrying")
            queue.append(now)

    def owner(self):
        key = self.headers.get("Authorization", "").removeprefix("Bearer ")
        with self.server.guard:
            session = self.server.sessions.get(key)
        if session is None or session[1] < time.time():
            raise ApiError(401, "Session expired")
        return session[0]

    def handle_api(self):
        route = urlsplit(self.path)
        self.limit("auth" if route.path in ("/v1/profile", "/v1/login", "/v1/register") else "api")
        if self.command == "GET":
            if route.path == "/health":
                return {"ok": True, "schema": 1}
            if route.path == "/v1/profile":
                return self.server.store.profile(parse_qs(route.query).get("name", [""])[0])
            if route.path == "/v1/stocks/intraday":
                self.owner()
                if route.query and not re.fullmatch(r"date=[0-9]{8}", route.query):
                    raise ApiError(400, "Invalid market date")
                return self.server.store.intraday(route.query[5:])
            if route.path == "/v1/records":
                owner, asked = self.owner(), parse_qs(route.query)
                if "known" in asked:
                    return self.server.store.compare_records(owner, asked["known"][0])
                if "id" in asked:
                    return {"items": self.server.store.some_records(owner, asked["id"])}
                # All of them at once: for pages of the time before the two above.
                return {"items": self.server.store.list_records(owner)}
            if route.path == "/v1/blobs":
                wanted = parse_qs(route.query).get("id")
                if wanted:
                    return self.server.store.get_blob(self.owner(), wanted[0])
                return self.server.store.list_blobs(self.owner())
            raise ApiError(404, "Not found")
        try:
            length = int(self.headers.get("Content-Length", "0"))
            if not 1 <= length <= MAX_BODY:
                raise ApiError(413, "Invalid body size")
            data = json.loads(self.rfile.read(length))
            if not isinstance(data, dict):
                raise ValueError()
        except (ValueError, UnicodeError):
            raise ApiError(400, "Invalid JSON")
        if self.command == "POST" and route.path == "/v1/register":
            return self.server.store.register(data, self.headers.get("X-Enrollment", ""))
        if self.command == "POST" and route.path == "/v1/login":
            owner = self.server.store.login(data.get("name", ""), data.get("auth", ""))
            session = secrets.token_urlsafe(32)
            with self.server.guard:
                self.server.sessions = {k:v for k,v in self.server.sessions.items() if v[1] > time.time()}
                if len(self.server.sessions) >= 128:
                    self.server.sessions.pop(next(iter(self.server.sessions)))
                self.server.sessions[session] = (owner, time.time() + 3600)
            return {"token": session}
        if self.command == "PUT" and route.path == "/v1/records":
            return self.server.store.put(self.owner(), data)
        if self.command == "PUT" and route.path == "/v1/blobs":
            return self.server.store.put(self.owner(), data, "blobs")
        raise ApiError(404, "Not found")

    def files_api(self, route):
        files, query = self.server.files, {name: values[0] for name, values in parse_qs(route.query).items()}
        try:
            self.unread = int(self.headers.get("Content-Length", "0"))
            since, number, wait = (int(query.get(name, "0")) for name in ("since", "n", "wait"))
            if min(self.unread, since) < 0:
                raise ValueError()
        except ValueError:
            self.close_connection = True
            raise ApiError(400, "Invalid number")
        if files is None:
            raise ApiError(404, "Not found")
        self.limit("files")
        # Before anything of the body is read or kept.
        owner = self.owner()
        # A computer that has signed in may leave its connection open for a while between requests.
        self.request.settimeout(40)
        action = (self.command, route.path)
        if action == ("GET", "/v1/files"):
            return files.listing(owner, since, min(max(wait, 0), MAX_WAIT))
        if action == ("GET", "/v1/files/object"):
            return files.missing(owner, query.get("id"))
        if action == ("GET", "/v1/files/part"):
            with files.open_part(owner, query.get("object"), number) as part:
                self.send_response(200)
                self.send_header("Content-Type", "application/octet-stream")
                self.send_header("Content-Length", str(os.fstat(part.fileno()).st_size))
                self.send_header("Cache-Control", "no-store")
                self.end_headers()
                shutil.copyfileobj(part, self.wfile, 65536)
            return None
        if action == ("PUT", "/v1/files/part"):
            length = self.unread
            return files.put_part(owner, query.get("object"), number, length, self)
        if action == ("PUT", "/v1/files"):
            if not 1 <= self.unread <= MAX_BODY:
                raise ApiError(413, "Invalid body size")
            try:
                data = json.loads(self.read(self.unread))
                if not isinstance(data, dict):
                    raise ValueError()
            except (ValueError, UnicodeError):
                raise ApiError(400, "Invalid JSON")
            return files.put(owner, data)
        raise ApiError(404, "Not found")

    def read(self, size):
        piece = self.rfile.read(size)
        self.unread -= len(piece)
        return piece

    def drain(self):
        """A refused body is still on its way: it is read, or the answer would be lost and the connection with it."""
        if self.unread > MAX_PART:
            self.close_connection = True
            return
        while self.unread > 0 and self.read(min(self.unread, 65536)):
            pass

    def dispatch(self):
        try:
            route = urlsplit(self.path).path
            if route.startswith("/v1/files"):
                self.unread = 0
                try:
                    answer = self.files_api(urlsplit(self.path))
                except ApiError:
                    self.drain()
                    raise
                if answer is not None:
                    self.response(200, answer)
                return
            if (self.command == "GET" and self.server.page_folder and route != "/health"
                    and not route.startswith("/v1/")):
                self.limit("api")
                self.page(*page_file(self.server.page_folder, route))
                return
            self.response(200, self.handle_api())
        except ApiError as exc:
            self.response(exc.status, {"error": exc.message})
        except (BrokenPipeError, ConnectionResetError, TimeoutError):
            self.close_connection = True
        except Exception:
            self.close_connection = True
            self.response(500, {"error": "Internal server error"})

    do_GET = do_POST = do_PUT = dispatch


def listener(config, store, port, cert, key, page_folder=None, files=None):
    host = config.get("host", "127.0.0.1")
    server = SyncServer((host, port), store, page_folder, files)
    # TLS is mandatory for any non-loopback listener.
    if cert and key:
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.minimum_version = ssl.TLSVersion.TLSv1_2
        context.load_cert_chain(cert, key)
        server.socket = context.wrap_socket(server.socket, server_side=True, do_handshake_on_connect=False)
    elif host not in ("127.0.0.1", "::1"):
        raise RuntimeError("TLS required")
    return server


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--config", required=True)
    args = parser.parse_args()
    config = json.loads(Path(args.config).read_text())
    store = Store(config["database"], config.get("enrollment_digest", ""))
    try:
        files = Files(store, config.get("files"), config.get("files_limit", FILES_LIMIT))
    except (OSError, sqlite3.Error) as error:
        # The notes go on syncing; computers are told that this server shares no files.
        print("Shared files are off:", error, file=sys.stderr)
        files = None
    server = listener(config, store, config.get("port", 18443), config.get("cert"), config.get("key"), files=files)
    # Phones: the page and the same API on a port of their own, with a certificate phones accept (setup_mobile.py),
    # so the desktops keep the certificate they already trust on the main port.
    mobile = config.get("mobile")
    if mobile:
        phone = listener(config, store, mobile["port"], mobile.get("cert"), mobile.get("key"), mobile["root"], files=files)
        threading.Thread(target=phone.serve_forever, daemon=True).start()
    server.serve_forever()


if __name__ == "__main__":
    main()
