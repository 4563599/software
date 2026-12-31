//! “文件同步”: folders the user's computers share. Files put into one of them travel encrypted through the notes
//! server; the other computers get them by themselves or when somebody asks for them there.

mod carry;
mod desk;
mod disk;
mod engine;
mod model;
mod net;
mod state;
#[cfg(test)]
mod tests;

use std::env;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::Method;
use serde_json::{json, Value};
use tokio::runtime::Handle;
use tokio::time::{sleep, timeout_at, Instant};

use crate::env_path;
use crate::files;
use crate::relay::Relay;
use crate::store::Store;
use desk::Taken;
use disk::Bin;
use engine::{Engine, Options};
use net::Wire;

/// Threads that carry parts, for both directions together.
const CARRIERS: usize = 6;

pub struct Share {
    engine: Arc<Engine>,
}

type Answer = Result<Value, String>;

impl Share {
    pub fn start(
        store: Arc<Mutex<Store>>,
        relay: Option<Arc<Relay>>,
        data: &Path,
    ) -> io::Result<Self> {
        let line = Wire {
            store,
            relay,
            runtime: Handle::current(),
        };
        // The tests give their computers names and places of their own.
        let name = env::var("TNOTES_FILES_NAME").or_else(|_| env::var("COMPUTERNAME"));
        let options = Options {
            computer: name.unwrap_or_default(),
            root: env_path("TNOTES_FILES_ROOT").unwrap_or_else(disk::usual_root),
            bin: env_path("TNOTES_FILES_BIN").map_or(Bin::Windows, Bin::Folder),
            settle: Duration::from_secs(2),
            pause: Duration::from_secs(3),
        };
        let engine = Arc::new(Engine::new(Box::new(line), data, options)?);
        let status = data.join("files-status.json");
        let jobs: [fn(&Engine); 3] = [Engine::follow, Engine::keep, Engine::watch];
        let carriers = [Engine::carry_on as fn(&Engine); CARRIERS];
        for job in jobs.into_iter().chain(carriers) {
            let engine = engine.clone();
            std::thread::spawn(move || job(&engine));
        }
        tokio::spawn(show(engine.clone(), status));
        Ok(Self { engine })
    }

    pub async fn view(&self, query: &str) -> io::Result<Value> {
        let value = |name: &str| {
            let mut pairs = query.split('&').filter_map(|pair| pair.split_once('='));
            pairs.find(|(key, _)| *key == name).map(|(_, value)| value)
        };
        let number = |name: &str| value(name).and_then(|value| value.parse::<u64>().ok());
        let mut news = self.engine.listen();
        if let Some(seen) = number("seen") {
            let end = Instant::now() + Duration::from_secs(number("wait").unwrap_or(0).min(30));
            while *news.borrow_and_update() == seen {
                if timeout_at(end, news.changed()).await.is_err() {
                    break;
                }
            }
            // Progress comes in many small steps, and one picture shows several of them.
            sleep(Duration::from_millis(120)).await;
        }
        let folder = value("folder").map(str::to_owned);
        let engine = self.engine.clone();
        let view = tokio::task::spawn_blocking(move || engine.view(folder.as_deref()));
        Ok(view.await?)
    }

    /// Something was done in the window. The error is for the user to read.
    pub async fn act(&self, what: &str, input: Value) -> io::Result<Answer> {
        let engine = self.engine.clone();
        let what = what.to_owned();
        Ok(tokio::task::spawn_blocking(move || act(&engine, &what, &input)).await?)
    }
}

fn act(engine: &Arc<Engine>, what: &str, input: &Value) -> Answer {
    let text = |name: &str| input[name].as_str().unwrap_or("");
    let list = |name: &str| {
        let items = input[name].as_array().into_iter().flatten();
        let items = items.filter_map(Value::as_str).map(str::to_owned);
        items.collect::<Vec<String>>()
    };
    let done = |()| json!({"ok": true});
    let folder = text("folder");
    match what {
        "open" => engine.open().map(done),
        "root" => engine.move_root(Path::new(text("path"))).map(done),
        "add" => {
            let paths: Vec<PathBuf> = list("paths").into_iter().map(PathBuf::from).collect();
            let taken = match text("taken") {
                "replace" => Taken::Replace,
                "both" => Taken::Both,
                _ => Taken::Ask,
            };
            engine.add(folder, &paths, taken)
        }
        "fetch" => {
            engine.fetch(folder, &list("rows"));
            Ok(done(()))
        }
        "delete" => {
            let everywhere = input["everywhere"] == true;
            engine.delete(folder, &list("rows"), everywhere).map(done)
        }
        "save" => {
            let target = Path::new(text("path"));
            engine.save_as(text("row"), target).map(done)
        }
        "folder/new" => {
            let id = engine.make_folder(input["name"].as_str())?;
            Ok(json!({"folder": id}))
        }
        "folder/change" => {
            let (name, auto) = (input["name"].as_str(), input["auto"].as_bool());
            engine.change_folder(folder, name, auto).map(done)
        }
        "folder/delete" => engine.delete_folder(folder).map(done),
        _ => Err("Not found".into()),
    }
}

pub fn acts(method: &Method, path: &str) -> Option<String> {
    let what = path.strip_prefix("/api/files/")?;
    (*method == Method::POST).then(|| what.to_owned())
}

/// Keeps files-status.json, from which the button for the window knows what is new.
async fn show(engine: Arc<Engine>, file: PathBuf) {
    let mut news = engine.listen();
    let mut last = Value::Null;
    loop {
        news.borrow_and_update();
        let (engine, file, before) = (engine.clone(), file.clone(), last.clone());
        let write = move || {
            let status = engine.summary();
            if status != before {
                let _ = files::replace(&file, status.to_string().as_bytes());
            }
            status
        };
        if let Ok(status) = tokio::task::spawn_blocking(write).await {
            last = status;
        }
        sleep(Duration::from_secs(1)).await;
        if news.changed().await.is_err() {
            return;
        }
    }
}
