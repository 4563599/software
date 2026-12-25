//! The notes server as the file sync uses it.

use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::Method;
use serde_json::{json, Value};
use tokio::runtime::Handle;

use crate::relay::Relay;
use crate::store::Store;
use crate::sync::Credentials;

/// The way to the server. The tests have a server of their own at the other end.
pub trait Line: Send + Sync {
    /// The remembered login, or why there is none.
    fn credentials(&self) -> Result<Credentials, String>;
    /// Fails only when the server cannot be reached.
    fn exchange(
        &self,
        method: Method,
        path: &str,
        body: Option<Vec<u8>>,
        token: Option<&str>,
        patience: Duration,
    ) -> io::Result<(u16, Vec<u8>)>;
}

pub struct Wire {
    pub store: Arc<Mutex<Store>>,
    pub relay: Option<Arc<Relay>>,
    pub runtime: Handle,
}

impl Line for Wire {
    fn credentials(&self) -> Result<Credentials, String> {
        if self.relay.is_none() {
            return Err("这台电脑还没有配置同步服务器，暂时不能同步文件".into());
        }
        let store = self.store.lock().unwrap_or_else(|lock| lock.into_inner());
        store.credentials().map_err(str::to_owned)
    }

    fn exchange(
        &self,
        method: Method,
        path: &str,
        body: Option<Vec<u8>>,
        token: Option<&str>,
        patience: Duration,
    ) -> io::Result<(u16, Vec<u8>)> {
        let relay = self.relay.as_ref().ok_or(io::ErrorKind::NotConnected)?;
        let request = relay.exchange(method, path, body, token, patience);
        self.runtime.block_on(request)
    }
}

/// Why nothing can be exchanged at the moment.
#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /// There is no login here.
    Off(String),
    Offline,
    /// The server shares no files yet.
    Old,
    Busy,
    Login,
    Refused(u16),
}

impl Trouble {
    pub fn text(&self) -> String {
        match self {
            Self::Off(reason) => reason.clone(),
            Self::Offline => "连不上服务器，连上后会自动继续".into(),
            Self::Old => "服务器还没有升级，暂时不能同步文件".into(),
            Self::Busy => "服务器忙，稍后自动继续".into(),
            Self::Login => "服务器不认这个登录，请重新登录随手记".into(),
            Self::Refused(status) => format!("服务器出错了（{status}），稍后自动重试"),
        }
    }
}

pub struct Server {
    line: Box<dyn Line>,
    token: Mutex<Option<String>>,
}

impl Server {
    pub fn new(line: Box<dyn Line>) -> Self {
        Self {
            line,
            token: Mutex::new(None),
        }
    }

    pub fn credentials(&self) -> Result<Credentials, Trouble> {
        self.line.credentials().map_err(Trouble::Off)
    }

    /// For another login.
    pub fn sign_out(&self) {
        *self.token.lock().unwrap() = None;
    }

    /// One login for all threads: whoever needs it first signs in while the others wait.
    fn token(&self, login: &Credentials, spent: Option<&str>) -> Result<String, Trouble> {
        let mut token = self.token.lock().unwrap();
        if let Some(token) = token.as_ref().filter(|token| Some(token.as_str()) != spent) {
            return Ok(token.clone());
        }
        let body = json!({"name": login.name, "auth": login.auth}).to_string();
        let patience = Duration::from_secs(30);
        let answer =
            self.line
                .exchange(Method::POST, "/v1/login", Some(body.into()), None, patience);
        let (status, data) = answer.map_err(|_| Trouble::Offline)?;
        match status {
            200 => {}
            401 => return Err(Trouble::Login),
            429 => return Err(Trouble::Busy),
            _ => return Err(Trouble::Refused(status)),
        }
        let data: Value = serde_json::from_slice(&data).unwrap_or_default();
        let new = data["token"].as_str().ok_or(Trouble::Refused(status))?;
        *token = Some(new.to_owned());
        Ok(new.to_owned())
    }

    /// Any answer that is not one of the troubles is for the caller to look at.
    pub fn ask(
        &self,
        login: &Credentials,
        method: Method,
        path: &str,
        body: Option<Vec<u8>>,
        patience: Duration,
    ) -> Result<(u16, Vec<u8>), Trouble> {
        let mut spent = None;
        loop {
            let token = self.token(login, spent.as_deref())?;
            let (method, body) = (method.clone(), body.clone());
            let answer = self
                .line
                .exchange(method, path, body, Some(&token), patience);
            let (status, data) = answer.map_err(|_| Trouble::Offline)?;
            match status {
                401 if spent.is_none() => spent = Some(token),
                401 => return Err(Trouble::Login),
                429 => return Err(Trouble::Busy),
                500.. => return Err(Trouble::Refused(status)),
                _ => return Ok((status, data)),
            }
        }
    }
}
