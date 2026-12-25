use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::http::{header, HeaderValue, Method, Uri};
use chrono::Utc;
use reqwest::{Certificate, Client, Url};
use serde_json::{json, Value};

use crate::{reply, response, ApiResult, LIMIT};

pub struct Relay {
    pub origin: String,
    client: Client,
    /// Keeps connections open: opening one can take longer than sending a piece of a file.
    #[cfg(windows)]
    files: Client,
    data: PathBuf,
}

#[derive(Debug, Clone, Copy)]
struct Failure {
    code: &'static str,
    retryable: bool,
    certificate: bool,
}

impl Failure {
    fn permanent(code: &'static str) -> Self {
        Self {
            code,
            retryable: false,
            certificate: false,
        }
    }

    fn temporary(code: &'static str) -> Self {
        Self {
            code,
            retryable: true,
            certificate: false,
        }
    }

    fn certificate(code: &'static str) -> Self {
        Self {
            code,
            retryable: false,
            certificate: true,
        }
    }

    fn from_request(err: reqwest::Error) -> Self {
        if err.is_timeout() {
            return Self::temporary("ETIMEDOUT");
        }
        let mut source = err.source();
        let mut cause = String::new();
        while let Some(item) = source {
            if let Some(io_error) = item.downcast_ref::<io::Error>() {
                match io_error.kind() {
                    io::ErrorKind::ConnectionRefused => return Self::temporary("ECONNREFUSED"),
                    io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted => {
                        return Self::temporary("ECONNRESET")
                    }
                    io::ErrorKind::TimedOut => return Self::temporary("ETIMEDOUT"),
                    io::ErrorKind::BrokenPipe => return Self::temporary("EPIPE"),
                    io::ErrorKind::UnexpectedEof => {
                        return Self::temporary("ERR_STREAM_PREMATURE_CLOSE")
                    }
                    io::ErrorKind::HostUnreachable => return Self::temporary("EHOSTUNREACH"),
                    io::ErrorKind::NetworkUnreachable => return Self::temporary("ENETUNREACH"),
                    _ => {}
                }
            }
            cause.push_str(&format!("{item:?} "));
            source = item.source();
        }
        // Windows may localize certificate errors. Log only a bounded, non-sensitive code.
        let details = cause.to_lowercase();
        let contains = |options: &[&str]| options.iter().any(|phrase| details.contains(phrase));
        if contains(&[
            "800b010f",
            "-2146762481",
            "80090322",
            "-2146893022",
            "name mismatch",
            "hostname mismatch",
            "principal name",
            "ip address mismatch",
            "cn_no_match",
        ]) {
            return Self::certificate("ERR_TLS_CERT_ALTNAME_INVALID");
        }
        if contains(&["800b0101", "-2146762495", "certificate has expired"]) {
            return Self::certificate("CERT_HAS_EXPIRED");
        }
        if contains(&[
            "certificate",
            "cert_",
            "800b01",
            "证书",
            "80090325",
            "-2146893019",
        ]) {
            return Self::certificate("UNABLE_TO_VERIFY_LEAF_SIGNATURE");
        }
        if contains(&[
            "incompletemessage",
            "connection closed before message completed",
            "unexpected eof",
            "connection reset",
        ]) {
            return Self::temporary("ERR_STREAM_PREMATURE_CLOSE");
        }
        Self::permanent("CONNECTION_FAILED")
    }
}

impl Relay {
    pub fn load(config: &Path, data: &Path) -> io::Result<Option<Self>> {
        if !config.try_exists()? {
            return Ok(None);
        }
        let document: Value = serde_json::from_slice(&fs::read(config)?)?;
        let Some(value) = document["url"].as_str().filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        let url = Url::parse(value).map_err(io::Error::other)?;
        if url.scheme() != "https"
            || !url.has_host()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(io::Error::other("Only an HTTPS origin is supported"));
        }
        let pem = fs::read(config.with_file_name("server-ca.pem"))?;
        let roots = Certificate::from_pem_bundle(&pem).map_err(io::Error::other)?;
        if roots.is_empty() {
            return Err(io::Error::other("Missing trusted server certificate"));
        }
        let client = |idle: usize| {
            let mut client = Client::builder()
                .no_proxy()
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(10))
                .tls_built_in_root_certs(false)
                .pool_idle_timeout(Duration::from_secs(30))
                .pool_max_idle_per_host(idle);
            for root in &roots {
                client = client.add_root_certificate(root.clone());
            }
            client.build().map_err(io::Error::other)
        };
        Ok(Some(Self {
            client: client(0)?,
            #[cfg(windows)]
            files: client(8)?,
            origin: url.origin().ascii_serialization(),
            data: data.to_owned(),
        }))
    }

    fn record_failure(&self, code: &str, attempts: u8) {
        let file = self.data.join("network-errors.log");
        if fs::metadata(&file).is_ok_and(|meta| meta.len() >= 1024 * 1024) {
            return;
        }
        if let Ok(mut output) = OpenOptions::new().create(true).append(true).open(file) {
            let entry = json!({
                "time":Utc::now().to_rfc3339(), "event":"sync_connection_failed", "code":code, "attempts":attempts
            });
            let _ = writeln!(output, "{entry}");
        }
    }

    async fn once(client: &Client, request: reqwest::Request) -> Result<(u16, Vec<u8>), Failure> {
        let mut result = client
            .execute(request)
            .await
            .map_err(Failure::from_request)?;
        let status = result.status().as_u16();
        let mut body = Vec::new();
        while let Some(chunk) = result.chunk().await.map_err(Failure::from_request)? {
            if body.len() + chunk.len() > LIMIT {
                return Err(Failure::permanent("RESPONSE_TOO_LARGE"));
            }
            body.extend_from_slice(&chunk);
        }
        Ok((status, body))
    }

    /// One request of the AI records sync, which has its own way of trying again. Fails only when the server
    /// cannot be reached. An answer that is no JSON counts as empty.
    pub async fn call(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        token: Option<&str>,
    ) -> io::Result<(u16, Value)> {
        // Up to 200 KB either way, on a line that may be slow.
        let mut request = self
            .client
            .request(method, format!("{}{path}", self.origin))
            .timeout(Duration::from_secs(60))
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        if let Some(body) = body {
            request = request.body(serde_json::to_vec(body)?);
        }
        let request = request.build().map_err(io::Error::other)?;
        let answer = Self::once(&self.client, request).await;
        let (status, body) = answer.map_err(|failure| io::Error::other(failure.code))?;
        Ok((status, serde_json::from_slice(&body).unwrap_or_default()))
    }

    /// One request of the file sync. `patience` covers all of it: a piece of a file takes its time on a slow line,
    /// and the server may wait for news before it answers.
    #[cfg(windows)]
    pub async fn exchange(
        &self,
        method: Method,
        path: &str,
        body: Option<Vec<u8>>,
        token: Option<&str>,
        patience: Duration,
    ) -> io::Result<(u16, Vec<u8>)> {
        let address = format!("{}{path}", self.origin);
        let mut request = self.files.request(method, address).timeout(patience);
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        if let Some(body) = body {
            request = request.body(body);
        }
        let request = request.build().map_err(io::Error::other)?;
        let answer = Self::once(&self.files, request).await;
        answer.map_err(|failure| io::Error::other(failure.code))
    }

    pub async fn send(
        &self,
        method: &Method,
        uri: &Uri,
        auth: Option<&HeaderValue>,
        payload: Option<Vec<u8>>,
    ) -> ApiResult {
        let address = format!("{}{}", self.origin, uri.path_and_query().unwrap());
        let mut request = self
            .client
            .request(method.clone(), address)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(auth) = auth {
            let mut header = auth.clone();
            header.set_sensitive(true);
            request = request.header(header::AUTHORIZATION, header);
        }
        let enrollment = self.data.join("enrollment.once");
        if uri.path() == "/v1/register" && enrollment.try_exists()? {
            let raw = fs::read_to_string(&enrollment)?;
            let mut value = HeaderValue::from_str(raw.trim()).map_err(io::Error::other)?;
            value.set_sensitive(true);
            request = request.header("X-Enrollment", value);
        }
        if let Some(bytes) = payload {
            request = request.body(bytes);
        }
        // The server treats an identical encrypted PUT as idempotent. Registration consumes
        // a one-time enrollment token, so it must never be replayed on transport errors.
        let retry = *method == Method::GET
            || (*method == Method::PUT && uri.path() == "/v1/records")
            || (*method == Method::POST && uri.path() == "/v1/login");
        let request = request.build().map_err(io::Error::other)?;
        let mut attempt = 0;
        loop {
            attempt += 1;
            let current = request
                .try_clone()
                .ok_or_else(|| io::Error::other("Non-repeatable body"))?;
            match Self::once(&self.client, current).await {
                Ok((status, body)) => {
                    if uri.path() == "/v1/register"
                        && status == 200
                        && enrollment.exists()
                        && fs::remove_file(&enrollment).is_err()
                    {
                        self.record_failure("ENROLLMENT_CLEANUP_FAILED", attempt);
                    }
                    return Ok(response(status, "application/json", body));
                }
                Err(failure) if retry && failure.retryable && attempt < 3 => {
                    tokio::time::sleep(Duration::from_millis(u64::from(attempt) * 400)).await;
                }
                Err(failure) => {
                    self.record_failure(failure.code, attempt);
                    let message = if failure.certificate {
                        "同步服务器证书校验失败，已停止连接"
                    } else {
                        "同步服务器暂时无法连接，本机已保存的内容会继续保留"
                    };
                    return Ok(reply(
                        502,
                        &json!({
                            "error": format!("{message} ({})", failure.code), "code":failure.code
                        }),
                    ));
                }
            }
        }
    }
}
