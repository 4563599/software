//! Keeps the AI records moving: archives new conversations here, and starts the Node worker
//! (sync, Codex export, grammar lessons) only while there is something for it to do.

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime};

use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{interval, sleep_until, timeout, Instant};

use crate::archive::{records_root, Archiver};
use crate::env_path;

type Reply = oneshot::Sender<io::Result<Value>>;

const SECOND: Duration = Duration::from_secs(1);
const SYNC_EVERY: Duration = Duration::from_secs(15 * 60);
const ARCHIVE_EVERY: Duration = Duration::from_secs(30 * 60);
// The grammar page asks again every two minutes while it is on screen.
const KEEP_FOR_PAGE: Duration = Duration::from_secs(150);
const KEEP_AFTER_SYNC: Duration = Duration::from_secs(15);
// A first upload may take minutes. A worker that never answers is stopped.
const LONGEST_SYNC: Duration = Duration::from_secs(30 * 60);

pub struct Worker {
    requests: mpsc::Sender<Reply>,
}

struct Config {
    node: PathBuf,
    client: PathBuf,
    data: PathBuf,
    config: PathBuf,
    init: Vec<u8>,
}

struct Node {
    child: Child,
    input: ChildStdin,
    output: Lines<BufReader<ChildStdout>>,
    lessons: VecDeque<(Reply, bool)>,
    syncing: bool,
    expires: Instant,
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
        let (requests, reader) = mpsc::channel(8);
        tokio::spawn(config.run(reader));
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

/// The records window writes sync-request to ask for a sync. Archives are swapped into the
/// sessions folder by renaming, which moves the folder's own time.
struct Watch([(PathBuf, Option<SystemTime>); 2]);

impl Watch {
    fn new(root: &Path) -> Self {
        Self(["sync-request", "sessions"].map(|name| {
            let path = root.join(name);
            let time = Self::time(&path);
            (path, time)
        }))
    }

    fn time(path: &Path) -> Option<SystemTime> {
        fs::metadata(path).and_then(|meta| meta.modified()).ok()
    }

    fn changed(&mut self) -> bool {
        let mut changed = false;
        for (path, known) in &mut self.0 {
            let time = Self::time(path);
            changed |= time != *known;
            *known = time;
        }
        changed
    }
}

// Reading long transcripts gives way to whatever the person is doing.
fn archive(mut archiver: Archiver) -> oneshot::Receiver<(Archiver, usize)> {
    let (send, done) = oneshot::channel();
    std::thread::spawn(move || {
        crate::windows::background_thread();
        let written = archiver.run();
        let _ = send.send((archiver, written));
    });
    done
}

async fn finished(
    job: &mut Option<oneshot::Receiver<(Archiver, usize)>>,
) -> Option<(Archiver, usize)> {
    match job {
        Some(job) => job.await.ok(),
        None => std::future::pending().await,
    }
}

async fn line(node: &mut Option<Node>) -> Option<Value> {
    match node {
        Some(node) => {
            let line = node.output.next_line().await.ok().flatten()?;
            serde_json::from_str(&line).ok()
        }
        None => std::future::pending().await,
    }
}

impl Config {
    async fn run(self, mut requests: mpsc::Receiver<Reply>) {
        let root = records_root().filter(|_| env_path("TNOTES_NO_AI_SYNC").is_none());
        let sessions = root.as_ref().map(|root| root.join("sessions"));
        if let Some(sessions) = &sessions {
            let _ = fs::create_dir_all(sessions);
        }
        let mut watch = root.as_deref().map(Watch::new);
        let new_archiver = || {
            let home = env_path("USERPROFILE").or_else(|| env_path("HOME"))?;
            let projects = home.join(".claude").join("projects");
            Some(Archiver::new(projects, sessions.clone()?))
        };
        let mut archiver = new_archiver();
        let mut archiving = None;
        let mut node: Option<Node> = None;
        let start = Instant::now();
        let mut sync_at = start + 20 * SECOND;
        let mut archive_at = start + 60 * SECOND;
        let mut look = interval(5 * SECOND);
        look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let automatic = root.is_some();
        loop {
            let expires = node.as_ref().map_or(start, |node| node.expires);
            tokio::select! {
                reply = requests.recv() => {
                    let Some(reply) = reply else { break };
                    // New conversations are archived first; the page then asks again a little later.
                    if archiver.as_ref().is_some_and(|archiver| !archiver.changed().is_empty()) {
                        archiving = archiver.take().map(archive);
                    }
                    let updating = archiving.is_some();
                    if let Some(node) = self.open(&mut node).await {
                        node.expires = node.expires.max(Instant::now() + KEEP_FOR_PAGE);
                        node.lessons.push_back((reply, updating));
                        node.send(b"lessons\n").await;
                    }
                }
                _ = look.tick(), if automatic => {
                    if watch.as_mut().is_some_and(Watch::changed) {
                        sync_at = sync_at.min(Instant::now() + 4 * SECOND);
                    }
                }
                _ = sleep_until(sync_at), if automatic && !node.as_ref().is_some_and(|node| node.syncing) => {
                    sync_at = Instant::now() + SYNC_EVERY;
                    if let Some(node) = self.open(&mut node).await {
                        node.syncing = true;
                        node.expires = Instant::now() + LONGEST_SYNC;
                        node.send(b"sync\n").await;
                    }
                }
                _ = sleep_until(archive_at), if automatic => {
                    archive_at = Instant::now() + ARCHIVE_EVERY;
                    if let Some(archiver) = archiver.take() {
                        archiving = Some(archive(archiver));
                    }
                }
                done = finished(&mut archiving) => {
                    archiving = None;
                    let (idle, written) = done.map_or((new_archiver(), 0), |(idle, written)| (Some(idle), written));
                    archiver = idle;
                    if written > 0 {
                        sync_at = sync_at.min(Instant::now() + 4 * SECOND);
                    }
                }
                message = line(&mut node) => match (message, &mut node) {
                    (Some(message), Some(worker)) => {
                        if message["synced"] == true {
                            worker.syncing = false;
                            let keep = if worker.lessons.is_empty() { KEEP_AFTER_SYNC } else { KEEP_FOR_PAGE };
                            worker.expires = Instant::now() + keep;
                            if message["more"] == true {
                                sync_at = sync_at.min(Instant::now() + 65 * SECOND);
                            }
                        } else if let Some((reply, updating)) = worker.lessons.pop_front() {
                            let _ = reply.send(if message["lessons"].is_array() {
                                Ok(json!({"lessons": message["lessons"], "updating": updating}))
                            } else {
                                Err(io::Error::other("AI archive unavailable"))
                            });
                        }
                    }
                    // It ended by itself; the next request or sync starts another one.
                    _ => node = None,
                },
                _ = sleep_until(expires), if node.is_some() => {
                    if let Some(node) = node.take() {
                        tokio::spawn(node.close());
                    }
                }
            }
        }
    }

    async fn open<'a>(&self, node: &'a mut Option<Node>) -> Option<&'a mut Node> {
        if node.is_none() {
            *node = self.spawn().await.ok();
        }
        node.as_mut()
    }

    async fn spawn(&self) -> io::Result<Node> {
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
        // The local CSRF token is sent only through an inherited pipe.
        input.write_all(&self.init).await?;
        Ok(Node {
            input,
            output: BufReader::new(child.stdout.take().unwrap()).lines(),
            child,
            lessons: VecDeque::new(),
            syncing: false,
            expires: Instant::now(),
        })
    }
}

impl Node {
    // A broken pipe shows up as the end of the worker's output.
    async fn send(&mut self, command: &[u8]) {
        let _ = self.input.write_all(command).await;
    }

    // The worker leaves by itself when its input closes.
    async fn close(mut self) {
        drop(self.input);
        let _ = timeout(2 * SECOND, self.child.wait()).await;
    }
}
