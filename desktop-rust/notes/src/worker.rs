//! Keeps the AI records moving: archives new conversations, takes over Codex's, syncs them with the other
//! computers and answers the grammar page and the question bank.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use axum::http::Method;
use serde_json::Value;
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{interval, sleep_until, timeout, Instant};

use crate::archive::{records_root, Archiver};
use crate::bank::Bank;
use crate::grammar::Grammar;
use crate::relay::Relay;
use crate::store::Store;
use crate::sync::{self, Credentials, Host};
use crate::{codex, env_path};

/// What the notes page asks for. `fresh`: conversations that have moved on are archived first.
#[derive(Clone, Copy)]
pub enum Page {
    Lessons,
    Rounds { fresh: bool },
}

type Asked = (Page, oneshot::Sender<String>);

const SECOND: Duration = Duration::from_secs(1);
const SYNC_EVERY: Duration = Duration::from_secs(15 * 60);
const ARCHIVE_EVERY: Duration = Duration::from_secs(30 * 60);

pub struct Worker {
    requests: mpsc::Sender<Asked>,
}

#[derive(Clone)]
struct Backend {
    store: Arc<Mutex<Store>>,
    relay: Option<Arc<Relay>>,
    runtime: Handle,
}

impl Host for Backend {
    fn credentials(&self) -> Result<Credentials, &'static str> {
        if self.relay.is_none() {
            return Err("未配置同步服务器，AI 记录只保存在本机");
        }
        let store = self.store.lock().unwrap_or_else(|lock| lock.into_inner());
        store.credentials()
    }

    fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        token: Option<&str>,
    ) -> io::Result<(u16, Value)> {
        let relay = self.relay.as_ref().ok_or(io::ErrorKind::NotConnected)?;
        self.runtime.block_on(relay.call(method, path, body, token))
    }
}

impl Worker {
    pub fn start(store: Arc<Mutex<Store>>, relay: Option<Arc<Relay>>) -> Self {
        let (requests, reader) = mpsc::channel(8);
        if let Some(root) = records_root() {
            let backend = Backend {
                store,
                relay,
                runtime: Handle::current(),
            };
            tokio::spawn(run(root, backend, reader));
        }
        Self { requests }
    }

    /// The grammar page's lessons or the question bank's rounds, as JSON.
    pub async fn page(&self, page: Page) -> io::Result<String> {
        let (send, reply) = oneshot::channel();
        self.requests
            .try_send((page, send))
            .map_err(|_| io::Error::other("Worker busy"))?;
        timeout(20 * SECOND, reply)
            .await
            .map_err(|_| io::Error::other("Worker timeout"))?
            .map_err(|_| io::Error::other("AI archive unavailable"))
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

// Long reads, packing and encrypting give way to whatever the person is doing.
fn background<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static) -> oneshot::Receiver<T> {
    let (send, done) = oneshot::channel();
    std::thread::spawn(move || {
        crate::windows::background_thread();
        let _ = send.send(job());
    });
    done
}

fn archive(mut archiver: Archiver) -> oneshot::Receiver<(Archiver, usize)> {
    background(move || {
        let written = archiver.run();
        (archiver, written)
    })
}

// Waits for a job to end and clears it away. None if it broke off.
async fn finished<T>(job: &mut Option<oneshot::Receiver<T>>) -> Option<T> {
    let result = match job {
        Some(job) => job.await.ok(),
        None => std::future::pending().await,
    };
    *job = None;
    result
}

async fn run(root: PathBuf, backend: Backend, mut requests: mpsc::Receiver<Asked>) {
    let automatic = env_path("TNOTES_NO_AI_SYNC").is_none();
    let sessions = root.join("sessions");
    if automatic {
        let _ = fs::create_dir_all(&sessions);
    }
    let new_archiver = || {
        let home = env_path("USERPROFILE").or_else(|| env_path("HOME"))?;
        let projects = home.join(".claude").join("projects");
        automatic.then(|| Archiver::new(projects, sessions.clone()))
    };
    let grammar = Arc::new(Grammar::new(root.clone()));
    let bank = Arc::new(Bank::new(root.clone()));
    let mut watch = Watch::new(&root);
    let mut archiver = new_archiver();
    let mut archiving = None;
    let mut syncing = None;
    let start = Instant::now();
    let mut sync_at = start + 20 * SECOND;
    let mut archive_at = start + 60 * SECOND;
    let mut look = interval(5 * SECOND);
    look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            asked = requests.recv() => {
                let Some((page, reply)) = asked else { break };
                let fresh = !matches!(page, Page::Rounds { fresh: false });
                // New conversations are archived first; the page then asks again a little later.
                if fresh && archiver.as_ref().is_some_and(|archiver| !archiver.changed().is_empty()) {
                    archiving = archiver.take().map(archive);
                }
                let updating = archiving.is_some();
                let (grammar, bank) = (grammar.clone(), bank.clone());
                tokio::task::spawn_blocking(move || reply.send(match page {
                    Page::Lessons => grammar.page(updating),
                    Page::Rounds { .. } => bank.page(updating),
                }));
            }
            _ = look.tick(), if automatic => {
                if watch.changed() {
                    sync_at = sync_at.min(Instant::now() + 4 * SECOND);
                }
            }
            _ = sleep_until(sync_at), if automatic && syncing.is_none() => {
                sync_at = Instant::now() + SYNC_EVERY;
                let (root, sessions) = (root.clone(), sessions.clone());
                let (grammar, backend) = (grammar.clone(), backend.clone());
                syncing = Some(background(move || {
                    let exported = codex::export(&sessions).unwrap_or(0);
                    sync::run(&root, &grammar, &backend, exported)
                }));
            }
            more = finished(&mut syncing) => {
                if more == Some(true) {
                    sync_at = sync_at.min(Instant::now() + 65 * SECOND);
                }
            }
            _ = sleep_until(archive_at), if automatic => {
                archive_at = Instant::now() + ARCHIVE_EVERY;
                if let Some(archiver) = archiver.take() {
                    archiving = Some(archive(archiver));
                }
            }
            done = finished(&mut archiving) => {
                archiver = match done {
                    Some((idle, written)) => {
                        if written > 0 {
                            sync_at = sync_at.min(Instant::now() + 4 * SECOND);
                        }
                        Some(idle)
                    }
                    None => new_archiver(),
                };
            }
        }
    }
}
