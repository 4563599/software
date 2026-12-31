#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod archive;
mod bank;
mod blobs;
mod codex;
mod files;
mod grammar;
mod memos;
mod pictures;
mod relay;
#[cfg(windows)]
mod share;
mod sqlite;
mod stocks;
mod store;
mod sync;
mod windows;
mod worker;

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{to_bytes, Body};
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, Method};
use axum::response::Response;
use axum::Router;
use serde_json::{json, Value};
use tokio::time::{sleep, timeout};

use memos::Memos;
use pictures::Pictures;
use relay::Relay;
#[cfg(windows)]
use share::Share;
use store::Store;
use worker::{Page, Worker};

const LIMIT: usize = 24 * 1024 * 1024;
/// A picture on a slow line.
const PICTURE_PATIENCE: Duration = Duration::from_secs(120);
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data: blob:; object-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
type ApiResult = io::Result<Response>;

struct Backend {
    host: String,
    origin: String,
    csrf: String,
    web: PathBuf,
    open_log: Option<PathBuf>,
    enrollment: PathBuf,
    store: Arc<Mutex<Store>>,
    pictures: Arc<Pictures>,
    memos: Arc<Memos>,
    relay: Option<Arc<Relay>>,
    stock_status: Option<tokio::sync::watch::Receiver<stocks::Upload>>,
    worker: Option<Worker>,
    #[cfg(windows)]
    share: Option<Share>,
}

fn env_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

fn desktop_source() -> io::Result<PathBuf> {
    if let Some(path) = env_path("DESKTOP_SOURCE_DIR") {
        return Ok(path);
    }
    let executable = env::current_exe()?;
    let root = executable
        .ancestors()
        .skip(1)
        .map(|dir| dir.join("desktop"))
        .find(|path| path.join("t-notes/client/web/index.html").is_file());
    root.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "Cannot find desktop/t-notes assets",
        )
    })
}

fn response(status: u16, content_type: &str, bytes: Vec<u8>) -> Response {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::from(bytes))
        .unwrap()
}

fn reply(status: u16, value: &Value) -> Response {
    response(
        status,
        "application/json; charset=utf-8",
        serde_json::to_vec(value).unwrap(),
    )
}

fn error(status: u16, message: &str) -> Response {
    reply(status, &json!({"error":message}))
}

fn text_header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).map(|value| value.to_str().unwrap_or(""))
}

fn asset(path: &str) -> Option<(&str, &'static str)> {
    match path {
        "/" => Some(("index.html", "text/html; charset=utf-8")),
        "/style.css" | "/notebook.css" => Some((&path[1..], "text/css; charset=utf-8")),
        "/icon.svg" => Some(("icon.svg", "image/svg+xml; charset=utf-8")),
        "/app.js" | "/rich.js" | "/crypto.js" | "/grammar.js" | "/bank.js" | "/lucide.js"
        | "/stocks.js" | "/folders.js" | "/notebook.js" | "/notedoc.js" | "/noteedit.js"
        | "/noteicons.js" | "/pictures.js" => {
            Some((&path[1..], "application/javascript; charset=utf-8"))
        }
        _ => None,
    }
}

impl Backend {
    async fn handle(&self, request: Request) -> ApiResult {
        let (parts, body) = request.into_parts();
        let headers = &parts.headers;
        let method = &parts.method;
        let path = parts.uri.path();
        if text_header(headers, "host") != Some(self.host.as_str()) {
            return Ok(error(403, "Invalid host"));
        }
        if path == "/health" {
            return Ok(reply(200, &json!({"app":"TNotes","version":3})));
        }
        if method == Method::GET {
            if let Some((file, mime)) = asset(path) {
                let file_path = self.web.join(file);
                let data = if file == "index.html" {
                    tokio::fs::read_to_string(file_path)
                        .await?
                        .replacen("__CSRF__", &self.csrf, 1)
                        .into_bytes()
                } else {
                    tokio::fs::read(file_path).await?
                };
                let mut res = response(200, mime, data);
                res.headers_mut()
                    .insert(header::CONTENT_SECURITY_POLICY, CSP.parse().unwrap());
                res.headers_mut()
                    .insert(header::REFERRER_POLICY, "no-referrer".parse().unwrap());
                return Ok(res);
            }
        }
        let wrong_origin =
            text_header(headers, "origin").is_some_and(|origin| origin != self.origin);
        if path == "/api/bootstrap" && method == Method::GET {
            let wrong_site = text_header(headers, "sec-fetch-site")
                .is_some_and(|v| !matches!(v, "same-origin" | "none"));
            if wrong_origin || wrong_site {
                return Ok(error(403, "不允许其他网站访问本机登录状态"));
            }
            return Ok(reply(200, &json!({"csrf":self.csrf,"version":3})));
        }
        if wrong_origin {
            return Ok(reply(
                403,
                &json!({"error":"本机页面地址不一致，请从 T 按钮重新打开","code":"LOCAL_ORIGIN_MISMATCH"}),
            ));
        }
        if text_header(headers, "x-tnotes-csrf") != Some(self.csrf.as_str()) {
            // What the request brings is read first. The connection would break off otherwise, and a page with something
            // to save would never see this answer, by which it goes on after a restart.
            let _ = timeout(Duration::from_secs(15), to_bytes(body, LIMIT)).await;
            return Ok(reply(
                403,
                &json!({"error":"本地服务已重启，页面校验已失效，请刷新后重试","code":"LOCAL_SESSION_STALE"}),
            ));
        }
        if path == "/api/config" && method == Method::GET {
            return Ok(reply(
                200,
                &json!({
                    "remote": self.relay.as_ref().map(|r| r.origin.as_str()),
                    "stocks": true,
                    "enrollment": self.enrollment.is_file(), "rememberSupported": cfg!(windows)
                }),
            ));
        }
        if path == "/api/stocks" && method == Method::GET {
            let upload = self
                .stock_status
                .as_ref()
                .map(|s| *s.borrow())
                .unwrap_or_default();
            return stocks::page(parts.uri.query(), upload).await;
        }
        if matches!(path, "/api/stocks/cloud" | "/v1/stocks/intraday") && method == Method::GET {
            let Some(relay) = &self.relay else {
                return Ok(error(503, "服务器尚未配置"));
            };
            let uri = if path == "/api/stocks/cloud" {
                stocks::cloud_path().parse().expect("static stocker path")
            } else {
                parts.uri.clone()
            };
            return relay
                .send(method, &uri, headers.get(header::AUTHORIZATION), None)
                .await;
        }
        let page = match path {
            "/api/grammar" => Some((Page::Lessons, r#"{"lessons":[],"updating":false}"#)),
            "/api/bank" => {
                let fresh = parts.uri.query() == Some("fresh=1");
                Some((Page::Rounds { fresh }, r#"{"rounds":[],"updating":false}"#))
            }
            _ => None,
        };
        if let (Some((page, nothing)), &Method::GET) = (page, method) {
            let page = match &self.worker {
                Some(worker) => worker.page(page).await?,
                None => nothing.to_owned(),
            };
            let json = "application/json; charset=utf-8";
            return Ok(response(200, json, page.into_bytes()));
        }
        #[cfg(windows)]
        if let (Some(share), "/api/files", &Method::GET) = (&self.share, path, method) {
            let view = share.view(parts.uri.query().unwrap_or("")).await?;
            return Ok(reply(200, &view));
        }
        let here = path.starts_with(pictures::ROUTE);
        let sealed = here || matches!(path, "/v1/files" | "/v1/files/part");
        let limit = if sealed { pictures::LARGEST } else { LIMIT };
        let bytes = match timeout(Duration::from_secs(15), to_bytes(body, limit)).await {
            Ok(Ok(bytes)) => bytes,
            Ok(Err(_)) => return Ok(error(413, "Body too large")),
            Err(_) => return Ok(error(408, "Request timeout")),
        };
        if here {
            let (pictures, method) = (self.pictures.clone(), method.clone());
            let uri = parts.uri.clone();
            return tokio::task::spawn_blocking(move || {
                pictures.request(&method, uri.path(), uri.query(), &bytes)
            })
            .await?;
        }
        if sealed {
            return self
                .carry(method, &parts.uri, headers, bytes.to_vec())
                .await;
        }
        let input = if bytes.is_empty() {
            Value::Null
        } else {
            match serde_json::from_slice(&bytes) {
                Ok(data) => data,
                Err(_) => return Ok(error(400, "Invalid JSON")),
            }
        };
        #[cfg(windows)]
        if let (Some(share), Some(what)) = (&self.share, share::acts(method, path)) {
            return Ok(match share.act(&what, input).await? {
                Ok(done) => reply(200, &done),
                Err(problem) => error(409, &problem),
            });
        }
        match path {
            "/api/stocks/cloud" if *method == Method::PUT => {
                let Some(relay) = &self.relay else {
                    return Ok(error(503, "服务器尚未配置"));
                };
                let Some(base) = input["base"].as_u64() else {
                    return Ok(error(400, "无效的报表版本"));
                };
                let body = json!({"id":stocks::BLOB,"base":base,"envelope":input["envelope"]});
                let uri = "/v1/blobs".parse().expect("static blob path");
                relay
                    .send(
                        method,
                        &uri,
                        headers.get(header::AUTHORIZATION),
                        Some(serde_json::to_vec(&body)?),
                    )
                    .await
            }
            "/api/session" | "/api/backup" | "/api/cache" => {
                let store = self.store.clone();
                let method = method.clone();
                let path = path.to_owned();
                tokio::task::spawn_blocking(move || {
                    store
                        .lock()
                        .map_err(|_| io::Error::other("Store unavailable"))?
                        .request(&path, &method, input)
                })
                .await?
            }
            memos::ROUTE => {
                let (memos, method) = (self.memos.clone(), method.clone());
                tokio::task::spawn_blocking(move || memos.request(&method, &input)).await?
            }
            "/api/open-url" => {
                if method != Method::POST {
                    return Ok(error(405, "Method not allowed"));
                }
                let Some(url) = input["url"].as_str().and_then(windows::openable_url) else {
                    return Ok(error(400, "只能用浏览器打开 http 或 https 开头的网页地址"));
                };
                let result = reply(200, &json!({"opened":url.as_str()}));
                let log = self.open_log.clone();
                tokio::task::spawn_blocking(move || windows::open_url(&url, log.as_deref()))
                    .await??;
                Ok(result)
            }
            "/v1/profile" | "/v1/register" | "/v1/login" | "/v1/records" => {
                let Some(relay) = &self.relay else {
                    return Ok(error(503, "服务器尚未配置"));
                };
                if !matches!(*method, Method::GET | Method::PUT | Method::POST) {
                    return Ok(error(405, "Method not allowed"));
                }
                let payload = if *method == Method::GET {
                    None
                } else {
                    Some(serde_json::to_vec(&input)?)
                };
                relay
                    .send(
                        method,
                        &parts.uri,
                        headers.get(header::AUTHORIZATION),
                        payload,
                    )
                    .await
            }
            _ => Ok(error(404, "Not found")),
        }
    }

    /// A picture on its way between the page and the server's file store: bytes, not JSON.
    async fn carry(
        &self,
        method: &Method,
        uri: &axum::http::Uri,
        headers: &HeaderMap,
        body: Vec<u8>,
    ) -> ApiResult {
        let Some(relay) = &self.relay else {
            return Ok(error(503, "服务器尚未配置"));
        };
        let body = match *method {
            Method::GET => None,
            Method::PUT => Some(body),
            _ => return Ok(error(405, "Method not allowed")),
        };
        let path = uri.path_and_query().map_or("", |path| path.as_str());
        let token =
            text_header(headers, "authorization").and_then(|value| value.strip_prefix("Bearer "));
        let answer = relay
            .exchange(method.clone(), path, body, token, PICTURE_PATIENCE)
            .await;
        Ok(match answer {
            Ok((status, bytes)) => response(status, "application/octet-stream", bytes),
            Err(_) => error(502, "同步服务器暂时无法连接，图片会稍后再传"),
        })
    }
}

async fn dispatch(State(backend): State<Arc<Backend>>, request: Request) -> Response {
    backend
        .handle(request)
        .await
        .unwrap_or_else(|_| error(500, "本地操作失败，请检查磁盘空间和文件权限"))
}

fn same_directory(a: &Path, b: &Path) -> bool {
    let normalized = |path: &Path| {
        fs::canonicalize(path)
            .unwrap_or_else(|_| path.to_owned())
            .to_string_lossy()
            .to_lowercase()
    };
    normalized(a) == normalized(b)
}

async fn run() -> io::Result<()> {
    let port: u16 = env::var("TNOTES_PORT")
        .unwrap_or_else(|_| "47321".to_string())
        .parse()
        .map_err(|_| io::Error::other("Invalid TNOTES_PORT"))?;
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await?;
    let host = listener.local_addr()?.to_string();
    let origin = format!("http://{host}");
    let client = desktop_source()?.join("t-notes/client");
    let profile = env_path("USERPROFILE")
        .or_else(|| env_path("HOME"))
        .ok_or_else(|| io::Error::other("No user profile"))?;
    let standard = env_path("LOCALAPPDATA")
        .unwrap_or_else(|| profile.clone())
        .join("TNotes");
    let data = env_path("TNOTES_DATA").unwrap_or_else(|| standard.clone());
    fs::create_dir_all(&data)?;
    let normal = same_directory(&standard, &data);
    let backup = if normal {
        profile.join("Documents/TNotes-Backups")
    } else {
        data.join("backups")
    };
    let config = env_path("TNOTES_CONFIG").unwrap_or_else(|| {
        let private = data.join("server.json");
        if private.exists() {
            private
        } else {
            client.join("server.json")
        }
    });
    let relay = Relay::load(&config, &data)?.map(Arc::new);
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).map_err(|_| io::Error::other("Cannot generate token"))?;
    let csrf = secret
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let store = Arc::new(Mutex::new(Store::load(data.clone(), backup)?));
    let stock_status = relay
        .as_ref()
        .filter(|_| normal || env_path("TNOTES_STOCK_DIR").is_some())
        .map(|relay| stocks::start(store.clone(), relay.clone()));
    let records = normal || env_path("TNOTES_AI_RECORDS").is_some();
    let worker = if records {
        Some(Worker::start(store.clone(), relay.clone()))
    } else {
        None
    };
    #[cfg(windows)]
    let share = if normal || env_path("TNOTES_FILES_ROOT").is_some() {
        Some(Share::start(store.clone(), relay.clone(), &data)?)
    } else {
        None
    };
    let backend = Arc::new(Backend {
        host,
        origin,
        csrf,
        store: store.clone(),
        pictures: Arc::new(Pictures::new(&data)),
        memos: Arc::new(Memos::new(records.then(archive::records_root).flatten())),
        web: client.join("web"),
        open_log: env_path("TNOTES_OPEN_LOG"),
        enrollment: data.join("enrollment.once"),
        stock_status,
        relay,
        worker,
        #[cfg(windows)]
        share,
    });
    tokio::spawn(async move {
        sleep(Duration::from_secs(5)).await;
        loop {
            let next = store.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if let Ok(mut state) = next.lock() {
                    state.try_backup(false);
                }
            })
            .await;
            sleep(Duration::from_secs(600)).await;
        }
    });
    let router = Router::new().fallback(dispatch).with_state(backend);
    axum::serve(listener, router).await
}

// One local page and a few timers: a single thread is enough, disk work goes to helper threads.
#[tokio::main(flavor = "current_thread")]
async fn main() {
    // The AI records window has Codex's conversations exported before it loads.
    let mut arguments = env::args_os().skip(1);
    if arguments.next().is_some_and(|name| name == "export-codex") {
        let sessions = arguments.next().map(PathBuf::from);
        let exported = match sessions.filter(|path| path.is_absolute()) {
            Some(sessions) => codex::export(&sessions),
            None => Err(io::Error::other("Expected the sessions folder")),
        };
        match exported {
            Ok(written) => println!("{written}"),
            Err(error) => {
                eprintln!("Codex export failed: {error}");
                std::process::exit(1);
            }
        }
        return;
    }
    if let Err(error) = run().await {
        eprintln!("TNotes startup failed ({:?})", error.kind());
        std::process::exit(1);
    }
}
