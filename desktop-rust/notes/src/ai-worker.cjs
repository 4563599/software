// Keep the existing archive, grammar and encrypted blob formats during migration.
// Only the parent process owns the public T Notes loopback endpoint and DPAPI. It also keeps the
// timers and archives Claude conversations: this process runs only while it has work, on request.
// Input: one JSON line to begin with, then "sync" or "lessons". Each is answered with one JSON line.
const fs = require("node:fs");
const path = require("node:path");
const https = require("node:https");
const readline = require("node:readline");

const client = process.argv[1];
const data = process.env.TNOTES_DATA;
const cache = path.join(data, "encrypted-cache.json");
const { createAiSync, recordsRoot } = require(path.join(client, "ai-sync.cjs"));
const { createGrammar } = require(path.join(client, "grammar.cjs"));
const root = recordsRoot();
const grammar = createGrammar({ root });
let sync;

function profile() {
    if (fs.existsSync(cache)) return JSON.parse(fs.readFileSync(cache, "utf8")).data?.profile;
}

function start({ origin, csrf, remote }) {
    const ca = remote
        ? fs.readFileSync(path.join(path.dirname(process.env.TNOTES_CONFIG), "server-ca.pem"))
        : null;

    function request(method, route, payload, token) {
        return new Promise((resolve, reject) => {
            const target = new URL(route, remote);
            if (target.origin !== remote) throw Error("Unexpected remote host");
            const headers = { "Content-Type": "application/json" };
            if (token) headers.Authorization = "Bearer " + token;
            const bytes = payload && Buffer.from(JSON.stringify(payload));
            if (bytes) headers["Content-Length"] = bytes.length;
            const req = https.request(target, {
                method, headers, ca, rejectUnauthorized: true, timeout: 20000
            }, res => {
                let length = 0;
                const chunks = [];
                res.on("data", chunk => {
                    length += chunk.length;
                    if (length > 8 * 1024 * 1024) res.destroy(Error("Response too large"));
                    else chunks.push(chunk);
                });
                res.on("error", reject);
                res.on("end", () => {
                    let data = {};
                    try { data = JSON.parse(Buffer.concat(chunks).toString("utf8")); } catch {}
                    resolve({ status: res.statusCode, data });
                });
            });
            req.on("timeout", () => req.destroy(Object.assign(Error("Timeout"), {code:"ETIMEDOUT"})));
            req.on("error", reject);
            req.end(bytes || undefined);
        });
    }

    async function credentials() {
        const res = await fetch(origin + "/api/session", {
            headers: { "X-TNotes-CSRF": csrf }, redirect: "error", signal: AbortSignal.timeout(15000)
        });
        if (!res.ok) return null;
        const {session} = await res.json();
        const vault = profile();
        if (!session || !vault || vault.id !== session.vaultId) return null;
        return {
            key: Buffer.from(session.encryptionKey, "base64"),
            auth: session.auth, vault: vault.id, name: vault.name
        };
    }

    function unavailable() {
        if (!remote) return "未配置同步服务器，AI 记录只保存在本机";
        if (!profile()) return "随手记还没有登录过，暂不同步";
        if (!fs.existsSync(path.join(data, "remembered-session.dpapi"))) {
            return "随手记没有记住登录，暂不同步（登录随手记时勾选“记住这台电脑”即可）";
        }
        return null;
    }

    sync = createAiSync({ grammar, root, request, unavailable, credentials });
}

const answer = value => process.stdout.write(JSON.stringify(value) + "\n");
const input = readline.createInterface({input: process.stdin});
input.on("line", async line => {
    if (!sync) {
        start(JSON.parse(line));
    } else if (line === "sync") {
        const status = await sync.sync();
        answer({ synced: true, more: !!status?.more });
    } else if (line === "lessons") {
        let lessons = null;
        try { lessons = grammar.lessons(); } catch {}
        answer({ lessons });
    }
});
input.on("close", () => process.exit(0));
