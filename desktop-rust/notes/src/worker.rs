use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{sleep, timeout};

use crate::env_path;

type Request = oneshot::Sender<io::Result<Value>>;

pub struct Worker {
    requests: mpsc::Sender<Request>,
}

struct Config {
    node: PathBuf,
    client: PathBuf,
    data: PathBuf,
    config: PathBuf,
    init: Vec<u8>,
}

impl Worker {
    pub fn start(
        client: &Path,
        data: &Path,
        config: &Path,
        origin: &str,
        csrf: &str,
        remote: Option<&str>,
    ) -> Self {
        let bundled = client.parent().unwrap().join("runtime/node.exe");
        let installed = env_path("ProgramFiles").map(|dir| dir.join("nodejs/node.exe"));
        let node = env_path("TNOTES_NODE")
            .or_else(|| bundled.is_file().then_some(bundled))
            .or_else(|| installed.filter(|p| p.is_file()))
            .unwrap_or_else(|| "node".into());
        let mut init =
            serde_json::to_vec(&json!({ "origin": origin, "csrf": csrf, "remote":remote }))
                .unwrap();
        init.push(b'\n');
        let config = Config {
            node,
            client: client.into(),
            data: data.into(),
            config: config.into(),
            init,
        };
        let (requests, mut reader) = mpsc::channel(8);
        tokio::spawn(async move {
            while !reader.is_closed() {
                // The separate conversation worker can restart without interrupting the vault.
                let _ = config.run(&mut reader).await;
                sleep(Duration::from_secs(10)).await;
            }
        });
        Self { requests }
    }

    pub async fn lessons(&self) -> io::Result<Value> {
        let (send, reply) = oneshot::channel();
        self.requests
            .try_send(send)
            .map_err(|_| io::Error::other("Worker busy"))?;
        timeout(Duration::from_secs(20), reply)
            .await
            .map_err(|_| io::Error::other("Worker timeout"))?
            .map_err(|_| io::Error::other("Worker stopped"))?
    }
}

impl Config {
    async fn run(&self, requests: &mut mpsc::Receiver<Request>) -> io::Result<()> {
        let mut cmd = Command::new(&self.node);
        cmd.arg("-e")
            .arg(include_str!("ai-worker.cjs"))
            .arg(&self.client)
            .env("TNOTES_DATA", &self.data)
            .env("TNOTES_CONFIG", &self.config)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        let mut child = cmd.spawn()?;
        let mut input = child.stdin.take().unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
        // The local CSRF token is sent only through an inherited pipe.
        input.write_all(&self.init).await?;
        loop {
            let tx = tokio::select! {
                result = child.wait() => { result?; break; }
                request = requests.recv() => match request { Some(tx) => tx, None => break }
            };
            if tx.is_closed() {
                continue;
            }
            input.write_all(b"lessons\n").await?;
            let line = timeout(Duration::from_secs(15), output.next_line())
                .await
                .map_err(|_| io::Error::other("AI worker timeout"))??
                .ok_or_else(|| io::Error::other("AI worker exited"))?;
            let data: Value = serde_json::from_str(&line)?;
            let result = if data["lessons"].is_array() {
                Ok(data)
            } else {
                Err(io::Error::other("AI archive unavailable"))
            };
            let _ = tx.send(result);
        }
        Ok(())
    }
}
