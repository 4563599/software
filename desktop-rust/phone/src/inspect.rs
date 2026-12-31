//! The browser's own DevTools for a web page on the phone. The DevTools page talks to a port of this program, which
//! passes everything on to the app through adb. Android refuses connections that name an origin, DevTools always names
//! its own; so that is checked here instead, and left out on the way.

use std::io;
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tokio::io::{copy_bidirectional, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::{sleep, timeout};

use crate::adb::{other, Adb};
use crate::system;

const DEVTOOLS: &str = "devtools://devtools";

/// Asks a debugging interface, on the phone or of the browser here, for a JSON answer.
pub async fn ask(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    method: &str,
    path: &str,
) -> io::Result<Value> {
    let work = async {
        let request =
            format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).await?;
        let mut raw = Vec::new();
        let mut part = vec![0; 16 * 1024];
        loop {
            // The connection may stay open, so the announced length decides.
            let count = stream.read(&mut part).await?;
            raw.extend(&part[..count]);
            if let Some(body) = head_end(&raw) {
                let head = String::from_utf8_lossy(&raw[..body]).to_ascii_lowercase();
                let length = head.lines().find_map(|line| {
                    line.strip_prefix("content-length:")?
                        .trim()
                        .parse::<usize>()
                        .ok()
                });
                if count == 0 || length.is_some_and(|length| raw.len() >= body + length) {
                    return serde_json::from_slice(&raw[body..]).map_err(io::Error::from);
                }
            }
            if count == 0 || raw.len() > 1 << 22 {
                return Err(other("网页调试接口没有回答"));
            }
        }
    };
    timeout(Duration::from_secs(5), work)
        .await
        .map_err(|_| other("网页调试接口没有回答"))?
}

fn head_end(data: &[u8]) -> Option<usize> {
    data.windows(4)
        .position(|bytes| bytes == b"\r\n\r\n")
        .map(|at| at + 4)
}

/// The request as the phone takes it, or None when it is not from DevTools: a web page that found the port, say.
fn cleared(head: &str, page: &str) -> Option<String> {
    let mut lines = head.trim_end().lines();
    let first = lines.next()?;
    if first.split_whitespace().nth(1)? != page {
        return None;
    }
    let mut kept = vec![first.to_owned()];
    let mut known = false;
    for line in lines {
        let (name, value) = line.split_once(':')?;
        match name.trim().to_ascii_lowercase().as_str() {
            "origin" => known = value.trim() == DEVTOOLS,
            "host" => kept.push("Host: localhost".into()),
            _ => kept.push(line.to_owned()),
        }
    }
    known.then(|| kept.join("\r\n") + "\r\n\r\n")
}

async fn pass(
    adb: &Adb,
    serial: &str,
    socket: &str,
    page: &str,
    mut near: TcpStream,
) -> io::Result<()> {
    let mut raw = Vec::new();
    let end = timeout(Duration::from_secs(10), async {
        let mut part = [0u8; 4096];
        loop {
            let count = near.read(&mut part).await?;
            raw.extend(&part[..count]);
            if let Some(end) = head_end(&raw) {
                return Ok(end);
            }
            if count == 0 || raw.len() > 64 * 1024 {
                return Err(other("not a request"));
            }
        }
    })
    .await
    .map_err(|_| other("no request"))??;
    let Some(head) = cleared(&String::from_utf8_lossy(&raw[..end]), page) else {
        return near
            .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
    };
    let mut far = adb.open(serial, &format!("localabstract:{socket}")).await?;
    far.write_all(head.as_bytes()).await?;
    far.write_all(&raw[end..]).await?;
    copy_bidirectional(&mut near, &mut far).await.map(|_| ())
}

/// The address at which DevTools show a page. `visit` is held while they are open, so this program stays.
pub async fn address<V: Send + 'static>(
    adb: Arc<Adb>,
    serial: String,
    socket: String,
    id: &str,
    visit: impl Fn() -> V + Send + 'static,
) -> io::Result<String> {
    let plain = |text: &str| {
        !text.is_empty()
            && text.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b':')
            })
    };
    if !plain(&socket) || !plain(id) {
        return Err(other("这个页面不能调试"));
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let port = listener.local_addr()?.port();
    let page = format!("/devtools/page/{id}");
    let address = format!("{DEVTOOLS}/bundled/inspector.html?ws=127.0.0.1:{port}{page}");
    tokio::spawn(async move {
        while let Ok((near, _)) = listener.accept().await {
            let (adb, serial, socket, page, visit) = (
                adb.clone(),
                serial.clone(),
                socket.clone(),
                page.clone(),
                visit(),
            );
            tokio::spawn(async move {
                let _visit = visit;
                let _ = pass(&adb, &serial, &socket, &page, near).await;
            });
        }
    });
    Ok(address)
}

/// Shows an address of the DevTools. A browser takes these not from its command line but from its debugging interface,
/// so they have an empty profile of their own, apart from the user's browser.
pub async fn open(data: &Path, address: &str) -> io::Result<()> {
    let profile = data.join("browser-inspect");
    let file = profile.join("DevToolsActivePort");
    let running = async || -> Option<TcpStream> {
        let text = tokio::fs::read_to_string(&file).await.ok()?;
        let port: u16 = text.lines().next()?.parse().ok()?;
        TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await.ok()
    };
    if running().await.is_none() {
        let _ = tokio::fs::remove_file(&file).await;
        system::open_inspector(&profile)?;
    }
    for _ in 0..60 {
        if let Some(mut stream) = running().await {
            ask(&mut stream, "PUT", &format!("/json/new?{address}")).await?;
            // The empty page the browser started with.
            if let Some(mut stream) = running().await {
                let pages = ask(&mut stream, "GET", "/json/list")
                    .await
                    .unwrap_or_default();
                for page in pages
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|page| page["url"] == "about:blank")
                {
                    if let (Some(mut stream), Some(id)) = (running().await, page["id"].as_str()) {
                        let _ = ask(&mut stream, "GET", &format!("/json/close/{id}")).await;
                    }
                }
            }
            return Ok(());
        }
        sleep(Duration::from_millis(250)).await;
    }
    Err(other("浏览器没有打开调试窗口，请再试一次"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_devtools_are_let_through_and_without_their_name() {
        let request = |origin: &str| {
            format!("GET /devtools/page/A1 HTTP/1.1\r\nHost: 127.0.0.1:5\r\n{origin}Upgrade: websocket\r\n\r\n")
        };
        assert_eq!(
            cleared(
                &request("Origin: devtools://devtools\r\n"),
                "/devtools/page/A1"
            )
            .as_deref(),
            Some("GET /devtools/page/A1 HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\n\r\n")
        );
        assert_eq!(
            cleared(
                &request("Origin: https://evil.test\r\n"),
                "/devtools/page/A1"
            ),
            None
        );
        assert_eq!(
            cleared(
                &request("Origin: devtools://devtools.evil\r\n"),
                "/devtools/page/A1"
            ),
            None
        );
        assert_eq!(cleared(&request(""), "/devtools/page/A1"), None);
        assert_eq!(
            cleared(
                &request("Origin: devtools://devtools\r\n"),
                "/devtools/page/B2"
            ),
            None
        );
    }

    #[tokio::test]
    async fn answers_end_at_their_length() {
        let (mut here, mut there) = tokio::io::duplex(1024);
        let server = tokio::spawn(async move {
            let mut request = [0u8; 256];
            let count = there.read(&mut request).await.unwrap();
            there
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\n\r\n")
                .await
                .unwrap();
            there.write_all(b"{\"a\":1}").await.unwrap();
            // Stays open, as some phones do.
            sleep(Duration::from_millis(200)).await;
            String::from_utf8_lossy(&request[..count]).into_owned()
        });
        assert_eq!(ask(&mut here, "GET", "/json").await.unwrap()["a"], 1);
        assert!(server.await.unwrap().starts_with("GET /json HTTP/1.1\r\n"));
    }
}
