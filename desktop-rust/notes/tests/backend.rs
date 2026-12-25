use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command};
use std::time::Duration;

use reqwest::{Client, Method, RequestBuilder, StatusCode};
use serde_json::{json, Value};
use tempfile::TempDir;

struct Running(Child);

fn command(dir: &Path, port: u16) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tnotes-backend"));
    command
        .env(
            "DESKTOP_SOURCE_DIR",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desktop"),
        )
        .env("TNOTES_DATA", dir)
        .env("TNOTES_CONFIG", dir.join("server.json"))
        .env("TNOTES_PORT", port.to_string())
        .env("TNOTES_OPEN_LOG", dir.join("opened.txt"))
        .env("TNOTES_NO_AI_SYNC", "1")
        .env_remove("TNOTES_AI_RECORDS");
    command
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Fixture {
    process: Running,
    client: Client,
    base: String,
    csrf: String,
}

impl Fixture {
    async fn launch(dir: &Path) -> Self {
        Self::launch_with(dir, &[]).await
    }

    async fn launch_with(dir: &Path, extra: &[(&str, &Path)]) -> Self {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let base = format!("http://127.0.0.1:{port}");
        let mut process = Running(
            command(dir, port)
                .envs(extra.iter().copied())
                .spawn()
                .unwrap(),
        );
        let client = Client::builder()
            .timeout(Duration::from_secs(3))
            .no_proxy()
            .build()
            .unwrap();
        for _ in 0..100 {
            assert!(
                process.0.try_wait().unwrap().is_none(),
                "Backend exited early"
            );
            if let Ok(response) = client.get(format!("{base}/api/bootstrap")).send().await {
                let json: Value = serde_json::from_slice(&response.bytes().await.unwrap()).unwrap();
                let csrf = json["csrf"].as_str().unwrap().to_owned();
                assert_eq!(csrf.len(), 64);
                return Self {
                    process,
                    client,
                    base,
                    csrf,
                };
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("Backend did not start");
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.client
            .request(method, format!("{}{path}", self.base))
            .header("X-TNotes-CSRF", &self.csrf)
    }

    async fn json(&self, method: Method, path: &str, input: Value, status: u16) -> Value {
        let mut request = self.request(method, path);
        if !input.is_null() {
            request = request
                .header("Content-Type", "application/json")
                .body(serde_json::to_vec(&input).unwrap());
        }
        let response = request.send().await.unwrap();
        assert_eq!(response.status().as_u16(), status, "{path}");
        serde_json::from_slice(&response.bytes().await.unwrap()).unwrap()
    }
}

#[tokio::test]
async fn original_page_and_local_request_guards() {
    let tmp = TempDir::new().unwrap();
    let f = Fixture::launch(tmp.path()).await;
    let response = f
        .client
        .get(format!("{}/?v=4", f.base))
        .send()
        .await
        .unwrap();
    assert!(response.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .contains("frame-ancestors 'none'"));
    let page = response.text().await.unwrap();
    assert!(page.contains(&f.csrf) && !page.contains("__CSRF__"));
    assert!(page.contains("T Notes v4"));
    let status = f
        .client
        .get(format!("{}/api/bootstrap", f.base))
        .header("sec-fetch-site", "cross-site")
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(status, StatusCode::FORBIDDEN);
    for (header, value) in [("Host", "foreign.test"), ("Origin", "https://foreign.test")] {
        let rejected = f
            .request(Method::GET, "/api/session")
            .header(header, value)
            .send()
            .await
            .unwrap();
        assert_eq!(rejected.status(), StatusCode::FORBIDDEN);
    }
    let wrong = f
        .client
        .get(format!("{}/api/cache", f.base))
        .send()
        .await
        .unwrap();
    assert_eq!(wrong.status(), StatusCode::FORBIDDEN);
    assert!(wrong.text().await.unwrap().contains("LOCAL_SESSION_STALE"));
    // A page that saves after a restart gets the same answer, however much it sends.
    let save = f
        .client
        .put(format!("{}/api/cache", f.base))
        .body("x".repeat(4 << 20));
    let wrong = save.send().await.unwrap().text().await.unwrap();
    assert!(wrong.contains("LOCAL_SESSION_STALE"));
    let config = f.json(Method::GET, "/api/config", Value::Null, 200).await;
    assert!(config["remote"].is_null());
    f.json(Method::GET, "/v1/profile?name=test", Value::Null, 503)
        .await;
    f.json(
        Method::POST,
        "/api/open-url",
        json!({"url":"file:///C:/test"}),
        400,
    )
    .await;
    f.json(
        Method::POST,
        "/api/open-url",
        json!({"url":"https://example.org"}),
        200,
    )
    .await;
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("opened.txt")).unwrap(),
        "https://example.org/\n"
    );
    let grammar = f.json(Method::GET, "/api/grammar", Value::Null, 200).await;
    assert_eq!(grammar, json!({"lessons":[],"updating":false}));
}

#[tokio::test]
async fn cache_conflicts_backups_and_remembered_sessions_survive_restart() {
    let tmp = TempDir::new().unwrap();
    let f = Fixture::launch(tmp.path()).await;
    f.json(Method::POST, "/api/backup", Value::Null, 409).await;
    let data = json!({"profile":{"id":"test-id","name":"fictional"},"items":[]});
    let pending = json!({"version":0,"data":data});
    let put = || {
        f.request(Method::PUT, "/api/cache")
            .body(pending.to_string())
            .send()
    };
    let (a, b) = tokio::join!(put(), put());
    let mut statuses = [a.unwrap().status().as_u16(), b.unwrap().status().as_u16()];
    statuses.sort();
    assert_eq!(statuses, [200, 409]);
    let snapshot = f.json(Method::POST, "/api/backup", Value::Null, 200).await;
    assert_eq!(snapshot["count"], 1);
    let latest = tmp
        .path()
        .join("backups")
        .join(snapshot["latest"]["name"].as_str().unwrap());
    let backup: Value = serde_json::from_slice(&std::fs::read(latest).unwrap()).unwrap();
    assert_eq!(backup["format"], "tnotes-encrypted-backup-v1");
    assert_eq!(backup["data"], data);
    let session = json!({"version":1,"vaultId":"test-id","encryptionKey":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
                         "auth":"ab".repeat(32)});
    if cfg!(windows) {
        let mut wrong_vault = session.clone();
        wrong_vault["vaultId"] = json!("other-vault");
        f.json(Method::PUT, "/api/session", wrong_vault, 400).await;
        assert!(!tmp.path().join("remembered-session.dpapi").exists());
        f.json(Method::PUT, "/api/session", session.clone(), 200)
            .await;
        let persisted =
            std::fs::read_to_string(tmp.path().join("remembered-session.dpapi")).unwrap();
        assert!(!persisted.contains("test-id") && !persisted.contains(&"ab".repeat(32)));
    }
    let pid = f.process.0.id();
    let old_csrf = f.csrf.clone();
    drop(f);
    let restarted = Fixture::launch(tmp.path()).await;
    assert_ne!(restarted.process.0.id(), pid);
    assert_ne!(restarted.csrf, old_csrf);
    assert_eq!(
        restarted
            .json(Method::GET, "/api/cache", Value::Null, 200)
            .await,
        json!({"version":1,"data":data})
    );
    if cfg!(windows) {
        let read = restarted
            .json(Method::GET, "/api/session", Value::Null, 200)
            .await;
        assert_eq!(read["session"], session);
        restarted
            .json(Method::DELETE, "/api/session", Value::Null, 200)
            .await;
        assert!(!tmp.path().join("remembered-session.dpapi").exists());
    }
}

#[test]
fn malformed_cache_is_preserved_and_startup_fails_closed() {
    let tmp = TempDir::new().unwrap();
    let cache = tmp.path().join("encrypted-cache.json");
    let broken = b"{\"version\": 4,";
    std::fs::write(&cache, broken).unwrap();
    let mut process = Running(
        command(tmp.path(), 0)
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap(),
    );
    for _ in 0..100 {
        if let Some(status) = process.0.try_wait().unwrap() {
            assert!(!status.success());
            assert_eq!(std::fs::read(cache).unwrap(), broken);
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("Unexpected startup with corrupted cache");
}

#[tokio::test]
async fn grammar_page_shows_lessons_from_new_archives() {
    let tmp = TempDir::new().unwrap();
    let records = tmp.path().join("records");
    std::fs::create_dir_all(records.join("sessions")).unwrap();
    let f = Fixture::launch_with(tmp.path(), &[("TNOTES_AI_RECORDS", records.as_path())]).await;
    let page = f.json(Method::GET, "/api/grammar", Value::Null, 200).await;
    assert_eq!(page, json!({"lessons": [], "updating": false}));

    let answer = "> **功能**：列表页\n\n## 语法学习\n\n#### 1. 枚举类（Kotlin 独有）\n讲解\n";
    let record = json!({"Answer": answer, "QuestionTicks": 639_000_000_000_000_000_i64});
    let archive = json!({"Session": "s1", "Records": [record]}).to_string();
    let file = std::fs::File::create(records.join("sessions/s1.json.gz")).unwrap();
    let mut file = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
    file.write_all(archive.as_bytes()).unwrap();
    file.finish().unwrap();
    let page = f.json(Method::GET, "/api/grammar", Value::Null, 200).await;
    assert_eq!(page["lessons"][0]["feature"], "列表页");
    assert_eq!(page["lessons"][0]["syntax"][0]["name"], "枚举类");
}

#[test]
fn codex_export_without_codex_writes_nothing() {
    let tmp = TempDir::new().unwrap();
    let export = |folder: &Path| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_tnotes-backend"));
        command.env("CODEX_HOME", tmp.path());
        command.arg("export-codex").arg(folder).output().unwrap()
    };
    let output = export(&tmp.path().join("sessions"));
    assert!(output.status.success());
    assert_eq!(output.stdout, b"0\n");
    assert!(!export(Path::new("sessions")).status.success());
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
}
