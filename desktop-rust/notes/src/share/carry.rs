//! Carries the content of files to the server and back, part by part, and reads new files before.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::http::Method;

use super::disk::{self, reason, Stamp};
use super::engine::{surprise, Engine};
use super::model::{Content, File};
use super::net::Trouble;
use super::state::*;
use crate::sync::Credentials;

const SECOND: Duration = Duration::from_secs(1);
/// Parts on their way at once, in each direction. One alone does not fill a line with a long way.
const AT_ONCE: usize = 4;
/// How long everything waits when the server could not be reached or was asked too much.
const PAUSE: Duration = Duration::from_secs(5);
/// Room to leave on the disk here.
const SPARE: u64 = 200 * 1024 * 1024;

/// One piece of work.
enum Task {
    Read {
        id: String,
        place: PathBuf,
        stamp: Stamp,
    },
    /// Which parts does the server have?
    Ask {
        content: Content,
    },
    Send {
        part: Part,
        place: PathBuf,
        stamp: Stamp,
    },
    Get {
        part: Part,
        temp: PathBuf,
        total: u64,
    },
    Finish {
        file: File,
        temp: PathBuf,
    },
}

struct Part {
    n: u32,
    content: Content,
    at: u64,
    size: usize,
}

/// Why a part did not get through.
enum Miss {
    Disk(io::Error),
    Net(Trouble),
    /// The server no longer has the object, or does not have the part yet.
    Gone,
    NotYet,
    Damaged,
}

impl From<Trouble> for Miss {
    fn from(trouble: Trouble) -> Self {
        Self::Net(trouble)
    }
}

impl From<io::Error> for Miss {
    fn from(error: io::Error) -> Self {
        Self::Disk(error)
    }
}

impl Miss {
    /// What to say about it. That the line broke is said once for all files.
    fn text(&self) -> Option<String> {
        match self {
            Self::Disk(error) => Some(reason(error)),
            Self::Damaged => Some("收到的内容不对，正在重新下载".into()),
            Self::Net(Trouble::Refused(status)) => Some(format!("服务器出错了（{status}）")),
            Self::Net(_) | Self::Gone | Self::NotYet => None,
        }
    }
}

impl Engine {
    /// Does one piece of work, if there is any.
    #[cfg(test)]
    pub fn carry(&self) -> bool {
        let task = self.next(&mut self.lock());
        let found = task.is_some();
        if let Some(task) = task {
            self.work(task);
        }
        found
    }

    /// Carries for as long as the program runs.
    pub fn carry_on(&self) {
        let mut state = self.lock();
        loop {
            if let Some(task) = self.next(&mut state) {
                drop(state);
                self.work(task);
                state = self.lock();
            } else {
                let calm = state.jobs.is_empty() && state.unread.is_empty();
                let nap = if calm { 60 * SECOND } else { SECOND };
                state = self.wake.wait_timeout(state, nap).unwrap().0;
            }
        }
    }

    fn next(&self, state: &mut State) -> Option<(String, u64, Task)> {
        let now = Instant::now();
        if state.reading < 2 {
            let due = state.unread.iter().find(|(_, at)| **at <= now);
            if let Some(id) = due.map(|(id, _)| id.clone()) {
                state.unread.remove(&id);
                if let Ok((place, local)) = state.saved.unchanged(&id) {
                    state.reading += 1;
                    let (key, stamp) = (id.clone(), local.stamp);
                    return Some((key, 0, Task::Read { id, place, stamp }));
                }
                state.rescan = Some(now);
                self.wake.notify_all();
            }
        }
        state.ready()?;
        let root = state.saved.root.clone()?;
        let flying = |up: bool| {
            let jobs = state.jobs.values().filter(|job| job.up == up);
            jobs.map(|job| job.flying.len()).sum::<usize>()
        };
        let room = [flying(false) < AT_ONCE, flying(true) < AT_ONCE];
        // The one with the least left first, so that a small file does not wait for a large one.
        let due = state.jobs.iter().filter(|(_, job)| job.again <= now);
        let mut order: Vec<_> = due.map(|(key, job)| (job.left(), key.clone())).collect();
        order.sort();
        let quiet = state.quiet.is_some_and(|until| until > now);
        let mut coming = 0;
        for (_, key) in order {
            let job = state.jobs.get_mut(&key).unwrap();
            let serial = job.serial;
            let content = job.content.clone();
            // What is complete here only needs its place.
            if quiet && !(job.todo.is_empty() && job.flying.is_empty()) {
                continue;
            }
            // The other computer is still sending these. Only the next few are followed part by part.
            coming += usize::from(!job.up && job.ask.is_some());
            if !job.up && job.ask.is_some() && coming > AT_ONCE {
                continue;
            }
            // An upload is asked about when its turn has come: a thousand at once would be too much for the server.
            let due = job.ask.is_some_and(|at| at <= now) && (!job.up || room[1]);
            if let Some(content) = content.clone().filter(|_| due) {
                job.ask = Some(now + 60 * SECOND);
                return Some((key, serial, Task::Ask { content }));
            }
            // Until the server has said which parts it has, there is nothing to go by.
            if !room[usize::from(job.up)] || (job.ask.is_some() && job.absent.is_empty()) {
                continue;
            }
            let temp = work_place(&root, &temp_name(&job.id, &job.file.hash));
            let n = job.todo.iter().find(|n| !job.absent.contains(n)).copied();
            let (Some(n), Some(content)) = (n, content) else {
                if job.todo.is_empty() && job.flying.is_empty() && job.up {
                    // The list tells when the server has it all. If it does not, something got lost.
                    job.ask = Some(now + 30 * SECOND);
                } else if job.todo.is_empty() && job.flying.is_empty() {
                    job.again = now + 3600 * SECOND;
                    let file = job.file.clone();
                    return Some((key, serial, Task::Finish { file, temp }));
                }
                continue;
            };
            let at = u64::from(n) * u64::from(job.file.part);
            let size = (job.file.size - at).min(u64::from(job.file.part)) as usize;
            let part = Part {
                n,
                content,
                at,
                size,
            };
            let total = job.file.size;
            let task = if job.up {
                let here = state.saved.unchanged(&job.id).ok();
                let same = |local: &Local| local.hash.as_ref() == Some(&job.file.hash);
                let Some((place, local)) = here.filter(|(_, local)| same(local)) else {
                    // Renamed, changed or removed meanwhile: the plan is made anew.
                    state.jobs.remove(&key);
                    state.rescan = Some(now);
                    self.wake.notify_all();
                    continue;
                };
                let stamp = local.stamp;
                Task::Send { part, place, stamp }
            } else {
                let first = job.done.is_empty() && job.flying.is_empty();
                if first && disk::free_space(&root).is_some_and(|free| free < total + SPARE) {
                    job.put_off(Some("这台电脑的磁盘空间不够".into()));
                    self.shown(state);
                    continue;
                }
                Task::Get { part, temp, total }
            };
            let job = state.jobs.get_mut(&key).unwrap();
            job.todo.remove(&n);
            job.flying.insert(n);
            return Some((key, serial, task));
        }
        None
    }

    fn work(&self, (key, serial, task): (String, u64, Task)) {
        match task {
            Task::Read { id, place, stamp } => {
                let result = disk::hash(&place, stamp);
                self.read(&id, stamp, result);
            }
            Task::Ask { content } => {
                let missing = self.ask_missing(&content);
                self.asked(&key, serial, &content, missing);
            }
            Task::Send { part, place, stamp } => {
                let sent = self.send(&part, &place, stamp);
                self.carried(&key, serial, part.n, sent);
            }
            Task::Get { part, temp, total } => {
                let got = self.get(&part, &temp, total);
                self.carried(&key, serial, part.n, got);
            }
            Task::Finish { file, temp } => self.finish(&key, serial, &file, &temp),
        }
    }

    fn read(&self, id: &str, stamp: Stamp, result: io::Result<(String, bool)>) {
        let mut guard = self.lock();
        let state = &mut *guard;
        state.reading -= 1;
        let local = state.saved.disk.get_mut(id);
        let Some(local) = local.filter(|local| local.stamp == stamp) else {
            return;
        };
        let now = Instant::now();
        match result {
            Ok((hash, locked)) => {
                (local.hash, local.locked) = (Some(hash), locked);
                let folder = local.folder.clone();
                state.leave(&folder);
            }
            Err(error) => {
                // As a rule somebody is still writing to it.
                let denied = error.raw_os_error() == Some(5);
                let pause = if denied { 30 } else { 3 };
                state.unread.insert(id.to_owned(), now + pause * SECOND);
                if denied {
                    state.put_off(id, 30, reason(&error));
                } else if !matches!(error.raw_os_error(), Some(32 | 33)) {
                    state.rescan = Some(now);
                }
            }
        }
        self.changed(state);
    }

    fn login(&self) -> Result<Arc<Credentials>, Trouble> {
        let login = self.lock().login.clone();
        login.ok_or(Trouble::Off(String::new()))
    }

    fn ask_missing(&self, content: &Content) -> Result<BTreeSet<u32>, Miss> {
        let login = self.login()?;
        let path = format!("/v1/files/object?id={}", content.id);
        let patience = 40 * SECOND;
        let answer = self
            .server
            .ask(&login, Method::GET, &path, None, patience)?;
        match answer {
            (200, data) => {
                let answer: Missing = serde_json::from_slice(&data).map_err(|_| Miss::Damaged)?;
                Ok(answer.missing)
            }
            (404, _) => Err(Miss::Gone),
            (status, _) => Err(Trouble::Refused(status).into()),
        }
    }

    fn asked(
        &self,
        key: &str,
        serial: u64,
        content: &Content,
        answer: Result<BTreeSet<u32>, Miss>,
    ) {
        let mut guard = self.lock();
        let state = &mut *guard;
        let job = state.jobs.get_mut(key);
        let Some(job) = job.filter(|job| job.serial == serial) else {
            return;
        };
        let now = Instant::now();
        match answer {
            Ok(missing) if job.up => {
                job.todo = missing.difference(&job.flying).copied().collect();
                job.ask = None;
                if missing.is_empty() {
                    let entries = state.saved.entries.values_mut();
                    let objects = entries.filter_map(|entry| entry.object.as_mut());
                    for object in objects.filter(|object| object.id == content.id) {
                        object.have = object.parts;
                    }
                    self.changed(state);
                }
            }
            Ok(missing) => {
                job.ask = (!missing.is_empty()).then_some(now + 4 * SECOND);
                job.absent = missing;
            }
            Err(miss) => {
                job.ask = Some(now);
                if !matches!(miss, Miss::Net(Trouble::Busy)) {
                    job.put_off(miss.text());
                }
                if matches!(miss, Miss::Net(Trouble::Busy | Trouble::Offline)) {
                    state.quiet = Some(now + PAUSE);
                }
            }
        }
        self.shown(state);
        self.wake.notify_all();
    }

    fn send(&self, part: &Part, place: &Path, stamp: Stamp) -> Result<u64, Miss> {
        let login = self.login()?;
        let data = disk::read_part(place, stamp, part.at, part.size)?;
        let sealed = part.content.seal(part.n, &data)?;
        let sent = sealed.len() as u64;
        let path = format!("/v1/files/part?object={}&n={}", part.content.id, part.n);
        let patience = 300 * SECOND;
        let answer = self
            .server
            .ask(&login, Method::PUT, &path, Some(sealed), patience)?;
        match answer.0 {
            200 => Ok(sent),
            404 => Err(Miss::Gone),
            status => Err(Trouble::Refused(status).into()),
        }
    }

    fn get(&self, part: &Part, temp: &Path, total: u64) -> Result<u64, Miss> {
        let login = self.login()?;
        let path = format!("/v1/files/part?object={}&n={}", part.content.id, part.n);
        let patience = 300 * SECOND;
        let answer = self
            .server
            .ask(&login, Method::GET, &path, None, patience)?;
        let sealed = match answer {
            (200, data) => data,
            (404, _) => return Err(Miss::Gone),
            (425, _) => return Err(Miss::NotYet),
            (status, _) => return Err(Trouble::Refused(status).into()),
        };
        let data = part.content.open(part.n, &sealed);
        let data = data.filter(|data| data.len() == part.size);
        disk::write_part(temp, total, part.at, &data.ok_or(Miss::Damaged)?)?;
        Ok(sealed.len() as u64)
    }

    fn carried(&self, key: &str, serial: u64, n: u32, result: Result<u64, Miss>) {
        let mut guard = self.lock();
        let state = &mut *guard;
        let now = Instant::now();
        let job = state.jobs.get_mut(key);
        let Some(job) = job.filter(|job| job.serial == serial) else {
            return;
        };
        job.flying.remove(&n);
        let up = job.up;
        match result {
            Ok(bytes) => {
                job.done.insert(n);
                (job.tries, job.problem) = (0, None);
                state.unsaved |= !up;
                state.moved(up, bytes);
            }
            Err(Miss::NotYet) => {
                job.todo.insert(n);
                job.absent.insert(n);
                job.ask.get_or_insert(now + 4 * SECOND);
            }
            Err(miss) => {
                job.todo.insert(n);
                if !matches!(miss, Miss::Net(Trouble::Busy)) {
                    job.put_off(miss.text());
                }
                match miss {
                    Miss::Disk(_) => state.rescan = Some(now),
                    Miss::Net(Trouble::Busy | Trouble::Offline) => {
                        state.quiet = Some(now + PAUSE);
                    }
                    _ => {}
                }
            }
        }
        self.shown(state);
        self.wake.notify_all();
    }

    /// All parts are there: the file gets its place if it is what was sent and nothing else has taken the place.
    fn finish(&self, key: &str, serial: u64, file: &File, temp: &Path) {
        let read = || {
            if file.size == 0 {
                fs::File::create(temp)?;
            }
            disk::set_time(temp, file.time)?;
            let stamp = Stamp::at(temp).ok_or(io::ErrorKind::NotFound)?;
            disk::hash(temp, stamp)
        };
        let result = read();
        let mut guard = self.lock();
        let state = &mut *guard;
        let job = state.jobs.get_mut(key);
        let Some(job) = job.filter(|job| job.serial == serial) else {
            return;
        };
        match result {
            Ok((hash, locked)) if hash == file.hash => {
                let target = state.saved.free_place(&job.id, file);
                match target.and_then(|target| disk::place(temp, &target)) {
                    Ok(stamp) => {
                        let id = job.id.clone();
                        state.jobs.remove(key);
                        let asked = state.saved.wanted.contains(&id);
                        state.saved.settle(&id, file, stamp, locked);
                        state.epoch += 1;
                        if asked && state.jobs.values().all(|job| job.up) {
                            state.say("下载好了，点“打开文件夹”就能看到。".into());
                        }
                    }
                    // Something else is there now, which the next look at the disk tells.
                    Err(error) if surprise(&error) => {
                        job.put_off(None);
                        state.rescan = Some(Instant::now());
                    }
                    Err(error) => job.put_off(Some(reason(&error))),
                }
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                job.put_off(Some(reason(&error)));
            }
            _ => {
                let _ = fs::remove_file(temp);
                job.done.clear();
                job.todo = (0..job.parts).collect();
                job.put_off(Miss::Damaged.text());
            }
        }
        self.changed(state);
    }
}
