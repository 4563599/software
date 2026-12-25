use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use axum::http::Method;
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::{DateTime, Local, SecondsFormat, Utc};
use serde_json::{json, Value};
use zeroize::Zeroizing;

use crate::blobs::Key;
use crate::sync::Credentials;
use crate::windows::session_bytes;
use crate::{error, reply, ApiResult};

const KEEP: usize = 30;
const FORMAT: &str = "tnotes-encrypted-backup-v1";

pub struct Store {
    data: PathBuf,
    cache: Value,
    settings: Value,
    default_backup: PathBuf,
    backed_up_version: Option<u64>,
    backup_error: Option<String>,
}

fn json_file(path: &Path) -> io::Result<Value> {
    let bytes = fs::read(path)?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub fn save(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // Use a sibling temp file for an atomic replacement on the same volume.
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|failure| failure.error)?;
    Ok(())
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn timestamp(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn backups(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(entries) = dir.read_dir() {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(day) = name
                .strip_prefix("tnotes-backup-")
                .and_then(|s| s.strip_suffix(".json"))
            else {
                continue;
            };
            let matches_name = day.len() == 10
                && day.bytes().enumerate().all(|(index, byte)| {
                    if index == 4 || index == 7 {
                        byte == b'-'
                    } else {
                        byte.is_ascii_digit()
                    }
                });
            if matches_name && entry.file_type().is_ok_and(|kind| kind.is_file()) {
                names.push(name);
            }
        }
    }
    names.sort();
    names
}

impl Store {
    pub fn load(data: PathBuf, default_backup: PathBuf) -> io::Result<Self> {
        let cache = match json_file(&data.join("encrypted-cache.json")) {
            Ok(value) if value["version"].is_u64() => value,
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Invalid cache version",
                ))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                json!({"version": 0, "data": null})
            }
            Err(error) => return Err(error),
        };
        let settings = json_file(&data.join("settings.json"))
            .ok()
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        Ok(Self {
            data,
            cache,
            settings,
            default_backup,
            backed_up_version: None,
            backup_error: None,
        })
    }

    pub fn request(&mut self, path: &str, method: &Method, body: Value) -> ApiResult {
        match path {
            "/api/cache" if *method == Method::GET => Ok(reply(200, &self.cache)),
            "/api/cache" if *method == Method::PUT => self.update_cache(body),
            "/api/session" => self.session(method, body),
            "/api/backup" => self.backup(method, body),
            _ => Ok(error(405, "Method not allowed")),
        }
    }

    fn update_cache(&mut self, mut input: Value) -> ApiResult {
        if input["version"] != self.cache["version"] {
            return Ok(error(
                409,
                "另一窗口已更新资料库，请先重新打开资料库以合并更改",
            ));
        }
        if !input["data"]["items"].is_array() {
            return Ok(error(400, "Invalid cache"));
        }
        let version = self.cache["version"]
            .as_u64()
            .unwrap()
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Invalid cache version"))?;
        let updated = json!({"version":version, "data":input["data"].take()});
        let path = self.data.join("encrypted-cache.json");
        if path.try_exists()? {
            save(
                &self.data.join("encrypted-cache.json.bak"),
                &fs::read(&path)?,
            )?;
        }
        save(&path, &serde_json::to_vec(&updated)?)?;
        self.cache = updated;
        Ok(reply(200, &json!({"version":version})))
    }

    fn valid_session(&self, session: &Value) -> bool {
        let vault = session["vaultId"].as_str();
        session["version"] == 1
            && vault.is_some()
            && vault == self.cache["data"]["profile"]["id"].as_str()
            && session["encryptionKey"].as_str().is_some_and(|s| {
                s.len() == 44
                    && s.ends_with('=')
                    && s.bytes()
                        .take(43)
                        .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
            })
            && session["auth"].as_str().is_some_and(|s| {
                s.len() == 64
                    && s.bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            })
    }

    fn remembered(&self) -> io::Result<Option<Value>> {
        let file = self.data.join("remembered-session.dpapi");
        if !file.try_exists()? {
            return Ok(None);
        }
        let encrypted = STANDARD
            .decode(fs::read_to_string(&file)?.trim())
            .map_err(|_| io::Error::other("Invalid protected session"))?;
        let raw = session_bytes(&encrypted, false)?;
        Ok(Some(serde_json::from_slice(&raw)?))
    }

    /// The remembered login for the AI records sync, or why there is none.
    pub fn credentials(&self) -> Result<Credentials, &'static str> {
        const MISMATCH: &str = "随手记的登录记忆和资料库不一致，请重新登录随手记";
        let profile = &self.cache["data"]["profile"];
        let Some(vault) = profile["id"].as_str() else {
            return Err("随手记还没有登录过，暂不同步");
        };
        let session = self.remembered().map_err(|_| MISMATCH)?;
        let session =
            session.ok_or("随手记没有记住登录，暂不同步（登录随手记时勾选“记住这台电脑”即可）")?;
        if !self.valid_session(&session) {
            return Err(MISMATCH);
        }
        let text = |value: &Value| value.as_str().unwrap_or("").to_owned();
        let mut key = Key::default();
        let size = STANDARD.decode_slice(text(&session["encryptionKey"]), &mut key[..]);
        if size != Ok(key.len()) {
            return Err(MISMATCH);
        }
        Ok(Credentials {
            key,
            auth: text(&session["auth"]),
            vault: vault.to_owned(),
            name: text(&profile["name"]),
        })
    }

    fn session(&self, method: &Method, input: Value) -> ApiResult {
        let file = self.data.join("remembered-session.dpapi");
        match *method {
            Method::GET => {
                let session = self.remembered()?;
                if session.as_ref().is_some_and(|s| !self.valid_session(s)) {
                    return Ok(error(409, "本机登录记忆与资料库不匹配，请重新登录"));
                }
                Ok(reply(200, &json!({"session":session})))
            }
            Method::PUT => {
                if !self.valid_session(&input) {
                    return Ok(error(400, "无效的本机登录记忆"));
                }
                let raw = Zeroizing::new(serde_json::to_vec(&input)?);
                let encrypted = session_bytes(&raw, true)?;
                save(&file, STANDARD.encode(&*encrypted).as_bytes())?;
                Ok(reply(200, &json!({"remembered":true})))
            }
            Method::DELETE => {
                remove_if_present(&file)?;
                remove_if_present(&self.data.join("remembered-session.dpapi.tmp"))?;
                Ok(reply(200, &json!({"remembered":false})))
            }
            _ => Ok(error(405, "Method not allowed")),
        }
    }

    fn backup_dir(&self) -> &Path {
        self.settings["backupDir"]
            .as_str()
            .map(Path::new)
            .filter(|p| p.is_absolute())
            .unwrap_or(&self.default_backup)
    }

    fn backup(&mut self, method: &Method, input: Value) -> ApiResult {
        match *method {
            Method::PUT => {
                let dir = input["dir"].as_str().unwrap_or("").trim();
                let target = Path::new(dir);
                if !target.is_absolute()
                    || dir.encode_utf16().count() > 240
                    || dir.contains('\0')
                    || dir.starts_with(r"\\.\")
                    || dir.starts_with(r"\\?\")
                {
                    return Ok(error(
                        400,
                        r"备份文件夹需要填写完整路径，例如 D:\Backups\TNotes",
                    ));
                }
                if fs::create_dir_all(target)
                    .and_then(|_| tempfile::tempfile_in(target))
                    .is_err()
                {
                    return Ok(error(400, "无法写入这个文件夹，请换一个位置"));
                }
                let mut settings = self.settings.clone();
                settings["backupDir"] = json!(target);
                save(
                    &self.data.join("settings.json"),
                    &serde_json::to_vec(&settings)?,
                )?;
                self.settings = settings;
                self.try_backup(true);
            }
            Method::POST => {
                if self.cache["data"].is_null() {
                    return Ok(error(409, "还没有资料库，创建或登录后才能备份"));
                }
                if !self.try_backup(true) {
                    return Ok(error(500, "备份失败，请检查备份文件夹是否可以写入"));
                }
            }
            Method::GET => {}
            _ => return Ok(error(405, "Method not allowed")),
        }
        let dir = self.backup_dir();
        let files = backups(dir);
        let latest = files.last().and_then(|name| {
            let modified = fs::metadata(dir.join(name)).ok()?.modified().ok()?;
            Some(json!({"name":name,"time":timestamp(modified.into())}))
        });
        Ok(reply(
            200,
            &json!({
                "dir":dir, "count":files.len(), "keep":KEEP, "latest":latest, "error":self.backup_error
            }),
        ))
    }

    fn write_backup(&mut self, force: bool) -> io::Result<()> {
        if self.cache["data"].is_null() {
            return Ok(());
        }
        let now = Local::now();
        let dir = self.backup_dir();
        let file = dir.join(format!("tnotes-backup-{}.json", now.format("%Y-%m-%d")));
        let version = self.cache["version"].as_u64();
        if !force && self.backed_up_version == version && file.try_exists()? {
            return Ok(());
        }
        fs::create_dir_all(dir)?;
        let snapshot =
            json!({"format": FORMAT, "created": timestamp(now.into()), "data": self.cache["data"]});
        save(&file, &serde_json::to_vec(&snapshot)?)?;
        let files = backups(dir);
        for old in files.iter().take(files.len().saturating_sub(KEEP)) {
            remove_if_present(&dir.join(old))?;
        }
        self.backed_up_version = version;
        Ok(())
    }

    pub fn try_backup(&mut self, force: bool) -> bool {
        self.backup_error = self
            .write_backup(force)
            .err()
            .map(|_| "无法写入备份文件夹（WRITE_FAILED）".to_string());
        self.backup_error.is_none()
    }
}
