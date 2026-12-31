#![windows_subsystem = "windows"]
//! 手机助手: a window of the dev tools for the connected phone. This program answers the window's page on 127.0.0.1 and
//! talks to adb; it ends by itself shortly after the window was closed.

mod adb;
mod apk;
mod files;
mod inspect;
mod phone;
mod screen;
mod system;

use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path as Name, RawQuery, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use futures_core::Stream;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{broadcast, mpsc};
use tokio::time::{interval, sleep, timeout};

use adb::{framed, other, packet, quote, Adb};

const PORT: u16 = 47330;

type Fields = HashMap<String, String>;

struct App {
    adb: Arc<Adb>,
    key: String,
    host: String,
    data: PathBuf,
    /// Where what comes from the phone is saved.
    downloads: PathBuf,
    /// What every open page is told: devices, a page to show, a finished recording.
    news: broadcast::Sender<Value>,
    /// Open windows and web pages being inspected: while there are any, this program stays.
    pages: AtomicUsize,
    seen: Mutex<Instant>,
    devices: Mutex<Value>,
    wanted: Mutex<Value>,
    shells: Mutex<HashMap<u64, mpsc::Sender<Vec<u8>>>>,
    acts: Mutex<HashMap<String, mpsc::UnboundedSender<screen::Act>>>,
    recordings: Mutex<HashMap<String, String>>,
    saved: Mutex<Vec<PathBuf>>,
    counter: AtomicU64,
}

const FILES: [(&str, &str, &str); 9] = [
    ("/", "text/html", include_str!("../web/index.html")),
    ("/style.css", "text/css", include_str!("../web/style.css")),
    (
        "/core.js",
        "text/javascript",
        include_str!("../web/core.js"),
    ),
    (
        "/screen.js",
        "text/javascript",
        include_str!("../web/screen.js"),
    ),
    (
        "/apps.js",
        "text/javascript",
        include_str!("../web/apps.js"),
    ),
    (
        "/files.js",
        "text/javascript",
        include_str!("../web/files.js"),
    ),
    (
        "/load.js",
        "text/javascript",
        include_str!("../web/load.js"),
    ),
    (
        "/logs.js",
        "text/javascript",
        include_str!("../web/logs.js"),
    ),
    (
        "/tools.js",
        "text/javascript",
        include_str!("../web/tools.js"),
    ),
];

fn json_answer(status: StatusCode, value: &Value) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        value.to_string(),
    )
        .into_response()
}

fn answer(result: io::Result<Value>) -> Response {
    match result {
        Ok(value) => json_answer(StatusCode::OK, &value),
        Err(error) => {
            let text = error.to_string();
            let text = if error.kind() == io::ErrorKind::ConnectionRefused {
                "adb 没有在运行".into()
            } else {
                text
            };
            json_answer(StatusCode::BAD_REQUEST, &json!({ "error": text }))
        }
    }
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

/// Only this program's own window gets answers: other web pages know neither the address nor the key.
async fn guard(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
    let headers = request.headers();
    let own = header(headers, "host") == Some(app.host.as_str())
        && header(headers, "origin")
            .is_none_or(|origin| origin.strip_prefix("http://") == Some(app.host.as_str()))
        && header(headers, "sec-fetch-site")
            .is_none_or(|site| matches!(site, "same-origin" | "none"));
    let known = !request.uri().path().starts_with("/api/")
        || header(headers, "x-key").is_some_and(|key| same(key.as_bytes(), app.key.as_bytes()));
    if !own || !known {
        return json_answer(
            StatusCode::FORBIDDEN,
            &json!({"error":"请从开发工具里重新打开手机助手"}),
        );
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    for (name, value) in [
        ("cache-control", "no-store"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("content-security-policy", "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob: data:; media-src blob:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"),
    ] {
        headers.insert(name, header::HeaderValue::from_static(value));
    }
    response
}

fn same(one: &[u8], two: &[u8]) -> bool {
    one.len() == two.len() && one.iter().zip(two).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

struct Feed(mpsc::Receiver<Vec<u8>>);

impl Stream for Feed {
    type Item = io::Result<Bytes>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0
            .poll_recv(context)
            .map(|part| part.map(|bytes| Ok(Bytes::from(bytes))))
    }
}

/// An answer that is written while a task runs. The task sees the page leaving by its sender closing.
fn feed<F: Future<Output = ()> + Send + 'static>(
    work: impl FnOnce(mpsc::Sender<Vec<u8>>) -> F,
) -> Response {
    let (sender, receiver) = mpsc::channel(64);
    tokio::spawn(work(sender));
    (
        [(header::CONTENT_TYPE, "application/octet-stream")],
        Body::from_stream(Feed(receiver)),
    )
        .into_response()
}

fn line(value: &Value) -> Vec<u8> {
    let mut text = value.to_string().into_bytes();
    text.push(b'\n');
    text
}

// ---- News for the page

/// While there is one, this program stays.
struct Visit(Arc<App>);

impl Visit {
    fn new(app: &Arc<App>) -> Self {
        app.pages.fetch_add(1, Ordering::SeqCst);
        Self(app.clone())
    }
}

impl Drop for Visit {
    fn drop(&mut self) {
        self.0.pages.fetch_sub(1, Ordering::SeqCst);
        *self.0.seen.lock().unwrap() = Instant::now();
    }
}

async fn events(State(app): State<Arc<App>>) -> Response {
    let mut news = app.news.subscribe();
    let visit = Visit::new(&app);
    let first = [
        app.wanted.lock().unwrap().take(),
        app.devices.lock().unwrap().clone(),
    ];
    feed(move |out| async move {
        let _visit = visit;
        for value in first.iter().filter(|value| !value.is_null()) {
            let _ = out.send(line(value)).await;
        }
        let mut beat = interval(Duration::from_secs(2));
        loop {
            let value = tokio::select! {
                value = news.recv() => match value {
                    Ok(value) => value,
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                },
                // A page that is gone is noticed when something is written.
                _ = beat.tick() => json!({}),
                _ = out.closed() => break,
            };
            if out.send(line(&value)).await.is_err() {
                break;
            }
        }
    })
}

async fn watch_devices(app: Arc<App>) {
    let tell = |value: Value| {
        *app.devices.lock().unwrap() = value.clone();
        let _ = app.news.send(value);
    };
    loop {
        match app.adb.track().await {
            Ok(mut stream) => {
                while let Ok(text) = Adb::tracked(&mut stream).await {
                    tell(json!({"devices":phone::devices(&text)}));
                }
            }
            Err(error) => tell(json!({"devices":[],"problem":error.to_string()})),
        }
        sleep(Duration::from_millis(1200)).await;
    }
}

// ---- Streams

fn split(query: Option<String>) -> Fields {
    form_urlencoded::parse(query.unwrap_or_default().as_bytes())
        .into_owned()
        .collect()
}

fn part<'a>(fields: &'a Fields, name: &str) -> &'a str {
    fields.get(name).map(String::as_str).unwrap_or_default()
}

fn device(serial: &str) -> io::Result<&str> {
    if serial.is_empty() {
        return Err(other("请先连接手机"));
    }
    if serial.bytes().any(|byte| byte <= b' ' || byte == b';') {
        return Err(other("手机序列号不正确"));
    }
    Ok(serial)
}

async fn screen_stream(State(app): State<Arc<App>>, RawQuery(fields): RawQuery) -> Response {
    let fields = split(fields);
    let serial = match device(part(&fields, "serial")) {
        Ok(serial) => serial.to_owned(),
        Err(error) => return answer(Err(error)),
    };
    let limit = part(&fields, "limit")
        .parse()
        .unwrap_or(1280)
        .clamp(480, 2560);
    let adb = app.adb.clone();
    feed(move |out| async move {
        if let Err(error) = screen::mirror(adb, serial, limit, out.clone()).await {
            let note = json!({"error":error.to_string()}).to_string();
            let _ = out
                .send(screen::record(screen::NOTE, note.as_bytes()))
                .await;
        }
    })
}

async fn log_stream(State(app): State<Arc<App>>, RawQuery(fields): RawQuery) -> Response {
    let fields = split(fields);
    let work = async {
        let buffers = match part(&fields, "buffer") {
            "crash" => "crash",
            "all" => "all",
            _ => "main,system,crash",
        };
        let command = format!("shell,v2,raw:exec logcat -v threadtime -b {buffers} -T 2000");
        app.adb
            .open(device(part(&fields, "serial"))?, &command)
            .await
    };
    let mut stream = match work.await {
        Ok(stream) => stream,
        Err(error) => return answer(Err(error)),
    };
    feed(move |out| async move {
        loop {
            tokio::select! {
                next = packet(&mut stream) => match next {
                    Ok(Some((1 | 2, data))) => if out.send(data).await.is_err() { break },
                    _ => break,
                },
                _ = out.closed() => break,
            }
        }
    })
}

/// A terminal on the phone: its output flows here, what is typed comes to `call("type")`.
async fn shell_stream(State(app): State<Arc<App>>, RawQuery(fields): RawQuery) -> Response {
    let fields = split(fields);
    let work = async {
        app.adb
            .open(device(part(&fields, "serial"))?, "shell,v2,TERM=dumb,pty:")
            .await
    };
    let mut stream = match work.await {
        Ok(stream) => stream,
        Err(error) => return answer(Err(error)),
    };
    let id = app.counter.fetch_add(1, Ordering::SeqCst);
    let (typed, mut input) = mpsc::channel::<Vec<u8>>(64);
    app.shells.lock().unwrap().insert(id, typed);
    feed(move |out| async move {
        let _ = out.send(line(&json!({ "id": id }))).await;
        let (mut reader, mut writer) = stream.split();
        let typing = async {
            while let Some(packet) = input.recv().await {
                if writer.write_all(&packet).await.is_err() {
                    break;
                }
            }
            std::future::pending::<()>().await;
        };
        let showing = async {
            while let Ok(Some((id, data))) = packet(&mut reader).await {
                if id == 3 || out.send(data).await.is_err() {
                    break;
                }
            }
        };
        tokio::select! {
            _ = typing => {},
            _ = showing => {},
            _ = out.closed() => {},
        }
        app.shells.lock().unwrap().remove(&id);
    })
}

async fn shot(State(app): State<Arc<App>>, RawQuery(fields): RawQuery) -> Response {
    let fields = split(fields);
    let work = async {
        app.adb
            .shell(device(part(&fields, "serial"))?, "screencap -p")
            .await
    };
    match work.await {
        Ok(output) if output.out.starts_with(b"\x89PNG") => {
            ([(header::CONTENT_TYPE, "image/png")], output.out).into_response()
        }
        Ok(output) => answer(Err(other(format!("没有截到屏幕：{}", output.reason())))),
        Err(error) => answer(Err(error)),
    }
}

/// The start of a file for the preview; `limit` keeps a video from being read whole.
async fn preview(State(app): State<Arc<App>>, RawQuery(fields): RawQuery) -> Response {
    let fields = split(fields);
    let work = async {
        let path = files::clean(part(&fields, "path"))?;
        let limit = part(&fields, "limit")
            .parse()
            .unwrap_or(512 * 1024)
            .min(64 << 20);
        let mut reader = files::read(&app.adb, device(part(&fields, "serial"))?, &path).await?;
        let mut data = Vec::new();
        while data.len() < limit {
            match reader.next().await? {
                Some(part) => data.extend(part),
                None => break,
            }
        }
        data.truncate(limit);
        Ok(data)
    };
    match work.await {
        Ok(data) => ([(header::CONTENT_TYPE, "application/octet-stream")], data).into_response(),
        Err(error) => answer(Err(error)),
    }
}

async fn upload(State(app): State<Arc<App>>, RawQuery(fields): RawQuery, body: Body) -> Response {
    let fields = split(fields);
    let work = async {
        let serial = device(part(&fields, "serial"))?;
        let path = files::clean(part(&fields, "path"))?;
        let time = part(&fields, "time").parse().unwrap_or(0);
        if let Some((folder, _)) = path
            .rsplit_once('/')
            .filter(|(folder, _)| !folder.is_empty())
        {
            let made = app
                .adb
                .shell(
                    serial,
                    &files::command(&path, &format!("mkdir -p {}", quote(folder))),
                )
                .await?;
            if made.code != 0 {
                return Err(other(made.reason()));
            }
        }
        let mut writer = files::write(&app.adb, serial, &path, 0o660).await?;
        let mut body = body.into_data_stream();
        while let Some(data) =
            std::future::poll_fn(|context| Pin::new(&mut body).poll_next(context)).await
        {
            writer
                .send(&data.map_err(|error| other(error.to_string()))?)
                .await?;
        }
        writer.finish(time).await?;
        Ok(json!({ "path": path }))
    };
    answer(work.await)
}

// ---- Everything else: a name and its fields

async fn call(State(app): State<Arc<App>>, Name(name): Name<String>, body: Bytes) -> Response {
    match serde_json::from_slice(&body) {
        Ok(fields) => answer(run(&app, &name, &fields).await),
        Err(error) => answer(Err(error.into())),
    }
}

fn remember(app: &App, path: &Path) {
    app.saved.lock().unwrap().push(path.to_owned());
}

async fn run(app: &Arc<App>, name: &str, fields: &Value) -> io::Result<Value> {
    let adb = &app.adb;
    let text = |key: &str| fields[key].as_str().unwrap_or_default();
    // Those that need no phone.
    match name {
        "show" => {
            let wanted = json!({"show":{"page":text("page"),"serial":text("serial")}});
            // Read by the window that is opening, or told to the one that is open.
            // Only windows listen to the news; a web page being inspected keeps this program too.
            let open = app.news.receiver_count() > 0;
            if open {
                let _ = app.news.send(wanted);
            } else {
                *app.wanted.lock().unwrap() = wanted;
            }
            return Ok(json!({ "open": open }));
        }
        "reveal" => {
            let path = PathBuf::from(text("path"));
            if !app.saved.lock().unwrap().contains(&path) || !path.exists() {
                return Err(other("文件已经不在原来的位置了"));
            }
            system::reveal(&path)?;
            return Ok(json!({}));
        }
        "restart-adb" => {
            let _ = adb.host("host:kill").await;
            sleep(Duration::from_millis(500)).await;
            let started = adb.program(&["start-server"]).await?;
            return if started.code == 0 {
                Ok(json!({"message":"adb 已重启"}))
            } else {
                Err(other(started.reason()))
            };
        }
        "connect" | "disconnect" | "pair" => {
            let address = text("address").trim();
            let valid = address
                .rsplit_once(':')
                .is_some_and(|(host, port)| !host.is_empty() && port.parse::<u16>().is_ok())
                && !address.contains(char::is_whitespace);
            if !valid {
                return Err(other("地址请写成 192.168.1.5:5555 这样"));
            }
            let service = if name == "pair" {
                let code = text("code").trim();
                if code.len() != 6 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Err(other("配对码是 6 位数字"));
                }
                format!("host:pair:{code}:{address}")
            } else {
                format!("host:{name}:{address}")
            };
            let said = adb.host(&service).await?;
            let good = ["connected to", "Successfully paired", "disconnected"]
                .iter()
                .any(|word| said.contains(word));
            if !good || said.starts_with("failed") {
                return Err(other(
                    if said.contains("Wrong password") || said.contains("Unable to start pairing") {
                        "配对没有成功，请核对手机上显示的配对码和端口".to_owned()
                    } else if said.is_empty()
                        || said.contains("cannot connect")
                        || said.contains("failed")
                        || said.contains("timed out")
                    {
                        format!("连不上 {address}，请确认手机和电脑在同一个 Wi-Fi，端口和手机上显示的一致")
                    } else {
                        said
                    },
                ));
            }
            let done = match name {
                "pair" => "配对成功，再填“无线调试”页面上的地址点连接",
                "connect" => "已连接",
                _ => "已断开",
            };
            return Ok(json!({ "message": done }));
        }
        "nearby" => {
            let said = adb.host("host:mdns:services").await?;
            let rows: Vec<Value> = said
                .lines()
                .filter_map(|line| {
                    let words: Vec<&str> = line.split_whitespace().collect();
                    let [name, kind, address] = words.as_slice() else {
                        return None;
                    };
                    Some(json!({"name":name,"pairing":kind.contains("pairing"),"address":address}))
                })
                .collect();
            return Ok(json!({ "nearby": rows }));
        }
        "emulators" => {
            let mut rows = tokio::task::spawn_blocking(system::emulators).await?;
            let running: Vec<String> = app.devices.lock().unwrap()["devices"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|device| device["emulator"] == true)
                .filter_map(|device| device["serial"].as_str().map(str::to_owned))
                .collect();
            for serial in running {
                let said = adb
                    .program(&["-s", &serial, "emu", "avd", "name"])
                    .await
                    .map(|said| said.text())
                    .unwrap_or_default();
                let name = said.lines().next().unwrap_or_default().trim();
                match rows.iter_mut().find(|row| row["name"] == name) {
                    Some(row) => row["serial"] = json!(serial),
                    None => rows.push(json!({"name":name,"serial":serial})),
                }
            }
            return Ok(json!({"emulators":rows,"program":system::find_emulator().is_some()}));
        }
        "start-emulator" => {
            let known = tokio::task::spawn_blocking(system::emulators).await?;
            let name = text("name").to_owned();
            if !known.iter().any(|row| row["name"] == name.as_str()) {
                return Err(other("没有这个模拟器"));
            }
            system::start_emulator(&name, text("mode"))?;
            return Ok(json!({"message":"模拟器正在启动，窗口出来要等一会儿"}));
        }
        _ => {}
    }
    let serial = device(text("serial"))?;
    match name {
        "input" => {
            let acts: Vec<screen::Act> = fields["acts"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(screen::Act::parse)
                .collect();
            if acts
                .iter()
                .any(|act| matches!(act, screen::Act::Text(text) if !screen::typable(text)))
            {
                return Err(other(
                    "系统的输入命令只能打英文、数字和符号，中文请在手机上输入",
                ));
            }
            let mut open = app.acts.lock().unwrap();
            for act in acts {
                let act = match open.get(serial).map(|queue| queue.send(act.clone())) {
                    Some(Ok(())) => continue,
                    _ => act,
                };
                let (queue, waiting) = mpsc::unbounded_channel();
                let _ = queue.send(act);
                open.insert(serial.to_owned(), queue);
                let (adb, news, serial) = (adb.clone(), app.news.clone(), serial.to_owned());
                tokio::spawn(async move {
                    let name = serial.clone();
                    screen::act(adb, serial, waiting, |problem| {
                        let _ = news.send(json!({"input":problem,"serial":name}));
                    })
                    .await;
                });
            }
            Ok(json!({}))
        }
        "record" => {
            if app.recordings.lock().unwrap().contains_key(serial) {
                return Err(other("已经在录屏了"));
            }
            let place = format!(
                "/data/local/tmp/phone-record-{}.mp4",
                app.counter.fetch_add(1, Ordering::SeqCst)
            );
            app.recordings
                .lock()
                .unwrap()
                .insert(serial.to_owned(), place.clone());
            let (app, serial) = (app.clone(), serial.to_owned());
            tokio::spawn(async move {
                let result = record(&app, &serial, &place).await;
                app.recordings.lock().unwrap().remove(&serial);
                let _ = app.news.send(match result {
                    Ok(path) => json!({"recorded":path.display().to_string(),"serial":serial}),
                    Err(error) => {
                        json!({"recorded":null,"problem":error.to_string(),"serial":serial})
                    }
                });
            });
            Ok(json!({}))
        }
        "stop-record" => {
            let place = app
                .recordings
                .lock()
                .unwrap()
                .get(serial)
                .cloned()
                .ok_or_else(|| other("没有在录屏"))?;
            // Interrupted, screenrecord closes the file properly.
            adb.shell(serial, &format!("kill -INT $(cat {place}.pid)"))
                .await?;
            Ok(json!({}))
        }
        "save-shot" => {
            let output = adb.shell(serial, "screencap -p").await?;
            if !output.out.starts_with(b"\x89PNG") {
                return Err(other(format!("没有截到屏幕：{}", output.reason())));
            }
            let path = files::free(
                &app.downloads,
                &format!("手机截图-{}.png", stamp(adb, serial).await),
            );
            tokio::fs::write(&path, output.out).await?;
            remember(app, &path);
            Ok(json!({"path":path}))
        }
        "apps" => phone::apps(adb, serial).await,
        "app-look" => {
            phone::app_look(
                adb,
                serial,
                text("id"),
                text("path"),
                text("code"),
                &app.data.join("phone-apps"),
            )
            .await
        }
        "app-info" => phone::app_info(adb, serial, text("id")).await,
        "app-action" => phone::app_action(adb, serial, text("id"), text("action")).await,
        "app-export" => {
            let id = phone::package(text("id"))?;
            let said = adb.text(serial, &format!("pm path {id}")).await?;
            let paths: Vec<&str> = said
                .lines()
                .filter_map(|line| line.strip_prefix("package:"))
                .map(str::trim)
                .collect();
            let (target, folder) = match paths.as_slice() {
                [] => return Err(other("没有找到安装包")),
                [_] => (files::free(&app.downloads, &format!("{id}.apk")), false),
                _ => (files::free(&app.downloads, id), true),
            };
            if folder {
                tokio::fs::create_dir_all(&target).await?;
            }
            for path in &paths {
                let name = path.rsplit('/').next().unwrap_or("base.apk");
                let place = if folder {
                    target.join(files::local_name(name))
                } else {
                    target.clone()
                };
                files::copy(adb, serial, path, false, &place, |_| {}).await?;
            }
            remember(app, &target);
            Ok(json!({"path":target,"count":paths.len()}))
        }
        "files" => files::list(adb, serial, text("path")).await,
        "file-new" => {
            let path = files::clean(text("path"))?;
            done(adb.shell(serial, &files::command(&path, &format!("[ ! -e {0} ] && mkdir {0} || {{ echo 已经有同名的文件或文件夹 >&2; exit 1; }}", quote(&path)))).await?)
        }
        "file-rename" => {
            let (from, to) = (files::clean(text("path"))?, files::clean(text("to"))?);
            files::changeable(&from)?;
            files::changeable(&to)?;
            // -n alone would say nothing when the name is taken.
            let line = format!("[ ! -e {1} ] && mv {0} {1} || {{ [ -e {1} ] && echo 已经有同名的文件或文件夹 >&2; exit 1; }}", quote(&from), quote(&to));
            done(adb.shell(serial, &files::command(&from, &line)).await?)
        }
        "file-delete" => {
            let mut paths = Vec::new();
            for path in fields["paths"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                let path = files::clean(path)?;
                files::changeable(&path)?;
                paths.push(path);
            }
            for path in paths {
                done(
                    adb.shell_for(
                        serial,
                        &files::command(&path, &format!("rm -rf {}", quote(&path))),
                        120,
                    )
                    .await?,
                )?;
            }
            Ok(json!({}))
        }
        "file-pull" => {
            let folder = app.downloads.clone();
            let (mut count, mut bytes, mut skipped, mut last) = (0, 0, Vec::new(), None);
            let mut told = Instant::now();
            let mut total = 0;
            for item in fields["items"].as_array().into_iter().flatten() {
                let path = files::clean(item["path"].as_str().unwrap_or_default())?;
                let target = files::free(&folder, path.rsplit('/').next().unwrap_or_default());
                let copied = files::copy(
                    adb,
                    serial,
                    &path,
                    item["folder"] == true,
                    &target,
                    |more| {
                        total += more;
                        if told.elapsed() > Duration::from_millis(300) {
                            told = Instant::now();
                            let _ = app.news.send(json!({ "copied": total }));
                        }
                    },
                )
                .await?;
                count += copied.files;
                bytes += copied.bytes;
                skipped.extend(copied.skipped);
                remember(app, &target);
                last = Some(target);
            }
            Ok(json!({"path":last,"files":count,"bytes":bytes,"skipped":skipped}))
        }
        "processes" => phone::processes(adb, serial).await,
        "end-process" => phone::end_process(adb, serial, text("name")).await,
        "load" => phone::load(adb, serial, text("app")).await,
        "pids" => phone::pids(adb, serial, text("app")).await,
        "clear-log" => done(adb.shell(serial, "logcat -b all -c").await?),
        "layout" => phone::layout(adb, serial).await,
        "type" => {
            let id = fields["id"].as_u64().unwrap_or(u64::MAX);
            let shell = app
                .shells
                .lock()
                .unwrap()
                .get(&id)
                .cloned()
                .ok_or_else(|| other("命令行已经断开"))?;
            let packet = match (fields["rows"].as_u64(), fields["columns"].as_u64()) {
                (Some(rows), Some(columns)) => {
                    framed(5, format!("{rows}x{columns},0x0\0").as_bytes())
                }
                _ => framed(0, text("data").as_bytes()),
            };
            shell
                .send(packet)
                .await
                .map_err(|_| other("命令行已经断开"))?;
            Ok(json!({}))
        }
        "webviews" => phone::webviews(adb, serial).await,
        "inspect" => {
            let staying = app.clone();
            let address = inspect::address(
                adb.clone(),
                serial.to_owned(),
                text("socket").to_owned(),
                text("id"),
                move || Visit::new(&staying),
            )
            .await?;
            inspect::open(&app.data, &address).await?;
            Ok(json!({}))
        }
        "forwards" => phone::forwards(adb, serial).await,
        "forward" => {
            phone::change_forward(
                adb,
                serial,
                text("from"),
                text("to"),
                fields["reverse"] == true,
                fields["remove"] == true,
            )
            .await
        }
        "wireless" => {
            // The address has to be read before adbd starts anew.
            let info = phone::info(adb, serial).await?;
            let address = info["address"].as_str().unwrap_or_default().to_owned();
            if address.is_empty() {
                return Err(other("手机没有连 Wi-Fi，请先连到和电脑相同的 Wi-Fi"));
            }
            let mut stream = adb.open(serial, "tcpip:5555").await?;
            let mut said = String::new();
            let _ = timeout(Duration::from_secs(3), stream.read_to_string(&mut said)).await;
            for _ in 0..10 {
                sleep(Duration::from_millis(700)).await;
                if adb
                    .host(&format!("host:connect:{address}:5555"))
                    .await
                    .is_ok_and(|said| said.contains("connected to"))
                {
                    return Ok(
                        json!({"message":format!("已无线连接 {address}:5555，可以拔掉数据线")}),
                    );
                }
            }
            Err(other(format!(
                "手机已打开无线调试，但连不上 {address}:5555，请确认电脑和手机在同一个 Wi-Fi"
            )))
        }
        "stop-emulator" => {
            if !serial.starts_with("emulator-") {
                return Err(other("这不是模拟器"));
            }
            let output = adb.program(&["-s", serial, "emu", "kill"]).await?;
            if output.code == 0 {
                Ok(json!({"message":"模拟器正在关闭"}))
            } else {
                Err(other(output.reason()))
            }
        }
        "info" => phone::info(adb, serial).await,
        "switch" => phone::switch(adb, serial, text("name"), fields["on"] == true).await,
        "restart" => phone::restart(adb, serial, text("mode")).await,
        _ => Err(other("不认识的操作")),
    }
}

fn done(output: adb::Output) -> io::Result<Value> {
    if output.code == 0 {
        return Ok(json!({}));
    }
    let reason = output.reason();
    Err(other(
        if reason.contains("ermission denied") || reason.contains("not permitted") {
            "手机不允许在这个位置操作（Permission denied）".into()
        } else if reason.contains("Read-only") {
            "这个位置是只读的，不能修改".into()
        } else {
            reason
        },
    ))
}

/// The phone's clock, for names.
async fn stamp(adb: &Adb, serial: &str) -> String {
    adb.shell(serial, "date +%Y%m%d-%H%M%S")
        .await
        .map(|said| said.text().trim().to_owned())
        .unwrap_or_default()
}

async fn record(app: &App, serial: &str, place: &str) -> io::Result<PathBuf> {
    let name = format!("手机录屏-{}.mp4", stamp(&app.adb, serial).await);
    let command = format!(
        "echo $$ > {place}.pid; exec screenrecord --bit-rate 8000000 --time-limit 180 {place}"
    );
    let output = app.adb.shell_for(serial, &command, 200).await?;
    let target = files::free(&app.downloads, &name);
    let copied = files::copy(&app.adb, serial, place, false, &target, |_| {}).await;
    let _ = app
        .adb
        .shell(serial, &format!("rm -f {place} {place}.pid"))
        .await;
    match copied {
        Ok(copied) if copied.bytes > 0 => {
            remember(app, &target);
            Ok(target)
        }
        _ => {
            let _ = tokio::fs::remove_file(&target).await;
            Err(other(format!("录屏没有成功：{}", output.reason())))
        }
    }
}

// ---- Start

struct Options {
    adb: Option<PathBuf>,
    data: PathBuf,
    downloads: Option<PathBuf>,
    page: String,
    serial: String,
    window: bool,
}

fn options(mut words: impl Iterator<Item = String>) -> Options {
    let data = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let mut options = Options {
        adb: None,
        data: data.join("TNotes"),
        downloads: None,
        page: String::new(),
        serial: String::new(),
        window: true,
    };
    while let Some(word) = words.next() {
        match word.as_str() {
            "--adb" => {
                options.adb = words
                    .next()
                    .map(PathBuf::from)
                    .filter(|path| path.is_file())
            }
            "--data" => options.data = words.next().map(PathBuf::from).unwrap_or(options.data),
            "--downloads" => options.downloads = words.next().map(PathBuf::from),
            "--page" => options.page = words.next().unwrap_or_default(),
            "--serial" => options.serial = words.next().unwrap_or_default(),
            "--no-window" => options.window = false,
            _ => {}
        }
    }
    options
}

/// Asks the program that already runs to show a page. Its address and key are in a file only this user can read.
async fn show(file: &Path, options: &Options) -> Option<bool> {
    let running: Value = serde_json::from_slice(&tokio::fs::read(file).await.ok()?).ok()?;
    let (host, key) = (running["host"].as_str()?, running["key"].as_str()?);
    let body = json!({"page":options.page,"serial":options.serial}).to_string();
    let request = format!(
        "POST /api/show HTTP/1.1\r\nHost: {host}\r\nX-Key: {key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let work = async {
        let mut stream = tokio::net::TcpStream::connect(host).await.ok()?;
        stream.write_all(request.as_bytes()).await.ok()?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.ok()?;
        answer
            .starts_with("HTTP/1.1 200")
            .then(|| answer.contains("\"open\":true"))
    };
    timeout(Duration::from_secs(2), work).await.ok()?
}

async fn start() -> io::Result<()> {
    let options = options(std::env::args().skip(1));
    tokio::fs::create_dir_all(&options.data).await?;
    let file = options.data.join("phone.json");
    if show(&file, &options).await == Some(true) {
        system::show_window();
        return Ok(());
    }
    // The same port each time: what the page remembers (last page, commands typed) belongs to the address.
    let local = std::net::Ipv4Addr::LOCALHOST;
    let listener = match tokio::net::TcpListener::bind((local, PORT)).await {
        Ok(listener) => listener,
        Err(_) => tokio::net::TcpListener::bind((local, 0)).await?,
    };
    let host = listener.local_addr()?.to_string();
    let mut random = [0u8; 24];
    getrandom::fill(&mut random).map_err(|error| other(error.to_string()))?;
    let key: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    tokio::fs::write(&file, json!({"host":host,"key":key}).to_string()).await?;
    let app = Arc::new(App {
        adb: Arc::new(Adb::new(options.adb.or_else(system::find_adb))),
        key: key.clone(),
        host: host.clone(),
        data: options.data.clone(),
        downloads: options.downloads.clone().unwrap_or_else(system::downloads),
        news: broadcast::channel(256).0,
        pages: AtomicUsize::new(0),
        seen: Mutex::new(Instant::now() + Duration::from_secs(40)),
        devices: Mutex::new(Value::Null),
        wanted: Mutex::new(json!({"show":{"page":options.page,"serial":options.serial}})),
        shells: Mutex::default(),
        acts: Mutex::default(),
        recordings: Mutex::default(),
        saved: Mutex::default(),
        counter: AtomicU64::new(1),
    });
    let mut router = Router::new()
        .route("/api/events", get(events))
        .route("/api/screen", get(screen_stream))
        .route("/api/log", get(log_stream))
        .route("/api/shell", get(shell_stream))
        .route("/api/shot", get(shot))
        .route("/api/file", get(preview))
        .route(
            "/api/upload",
            post(upload).layer(DefaultBodyLimit::disable()),
        )
        .route("/api/{name}", post(call));
    for (path, kind, text) in FILES {
        router = router.route(
            path,
            get(move || async move {
                (
                    [(header::CONTENT_TYPE, format!("{kind}; charset=utf-8"))],
                    text,
                )
            }),
        );
    }
    let router = router
        .layer(middleware::from_fn_with_state(app.clone(), guard))
        .with_state(app.clone());
    tokio::spawn(watch_devices(app.clone()));
    if options.window {
        system::open_window(&options.data, &format!("http://{host}/#{key}"))?;
    }
    // No page for a while: the window was closed. A recording is finished and saved first.
    let idle = async {
        loop {
            sleep(Duration::from_secs(1)).await;
            let quiet =
                app.pages.load(Ordering::SeqCst) == 0 && app.recordings.lock().unwrap().is_empty();
            let last = *app.seen.lock().unwrap();
            if quiet && Instant::now().saturating_duration_since(last) > Duration::from_secs(6) {
                break;
            }
        }
    };
    tokio::select! {
        served = axum::serve(listener, router) => served?,
        _ = idle => {}
    }
    let _ = tokio::fs::remove_file(&file).await;
    Ok(())
}

fn main() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let result = runtime.and_then(|runtime| {
        let result = runtime.block_on(start());
        runtime.shutdown_background();
        result
    });
    if let Err(error) = result {
        let data = options(std::iter::empty()).data;
        let _ = std::fs::write(data.join("phone-error.log"), format!("{error}\n"));
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tile_of_the_tools_has_its_page() {
        let text = include_str!("../../../desktop/dev-tools/text.json");
        let tools: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap();
        let scripts = [
            include_str!("../web/screen.js"),
            include_str!("../web/apps.js"),
            include_str!("../web/files.js"),
            include_str!("../web/load.js"),
            include_str!("../web/logs.js"),
            include_str!("../web/tools.js"),
        ]
        .concat();
        let tiles = tools["PhoneTools"].as_array().unwrap();
        assert_eq!(tiles.len(), scripts.matches("\naddPage(").count());
        for tile in tiles {
            let page = format!(
                "'{}', '{}'",
                tile["Page"].as_str().unwrap(),
                tile["Title"].as_str().unwrap()
            );
            assert!(scripts.contains(&page), "{page}");
        }
    }

    #[test]
    fn keys_are_compared_whole() {
        assert!(same(b"abc", b"abc"));
        assert!(!same(b"abc", b"abd") && !same(b"abc", b"ab") && !same(b"", b"a"));
    }

    #[test]
    fn serials_cannot_carry_another_service() {
        assert!(device("a1b2c3d4").is_ok() && device("192.168.1.5:5555").is_ok());
        assert!(
            device("").is_err()
                && device("a b").is_err()
                && device("a;b").is_err()
                && device("a\n").is_err()
        );
    }

    #[test]
    fn arguments() {
        let words = [
            "--page",
            "apps",
            "--serial",
            "x",
            "--no-window",
            "--data",
            "D:/t",
        ]
        .map(str::to_owned);
        let options = options(words.into_iter());
        assert_eq!(
            (
                options.page.as_str(),
                options.serial.as_str(),
                options.window
            ),
            ("apps", "x", false)
        );
        assert_eq!(options.data, PathBuf::from("D:/t"));
    }
}
