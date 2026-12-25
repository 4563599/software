//! Keeps the shared folders the same on all computers.
//!
//! What the server last said, what both sides last agreed on and what is on the disk are compared file by file
//! (`model::step`); whatever one side lacks is then carried over in parts. Any of it may break off at any time: the
//! next comparison finds what is left to do. Nothing on the disk is replaced or removed without a last look at it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use axum::http::Method;
use serde_json::{json, Value};
use tokio::sync::watch;

use super::disk::{self, reason, Bin, Stamp};
use super::model::{self, last, same, Content, Machine, Record, Step};
use super::net::{Line, Server, Trouble};
use super::state::*;
use crate::blobs::random_id;
use crate::files;
use crate::store;
use crate::sync::Credentials;

const SECOND: Duration = Duration::from_secs(1);
/// The folders a new set starts with, and whether files come to every computer by themselves.
const FIRST_FOLDERS: [(&str, bool); 4] = [
    ("安装包", true),
    ("日志", false),
    ("文档", true),
    ("临时", false),
];

pub struct Options {
    /// The computer's name, for the others.
    pub computer: String,
    /// Where the folders go when the window is opened for the first time.
    pub root: PathBuf,
    pub bin: Bin,
    /// How long a file has to be left alone before it is read, and how long to wait between two notes to the others
    /// about what is here.
    pub settle: Duration,
    pub pause: Duration,
}

pub struct Engine {
    pub(super) options: Options,
    pub(super) server: Server,
    file: PathBuf,
    state: Mutex<State>,
    pub(super) wake: Condvar,
    news: watch::Sender<u64>,
}

/// Something to do on the disk.
#[derive(Debug)]
enum Act {
    Remove {
        id: String,
    },
    Split {
        id: String,
    },
    /// The content is here already under another name.
    Reuse {
        id: String,
        from: String,
        moved: bool,
    },
}

impl Engine {
    pub fn new(line: Box<dyn Line>, data: &Path, options: Options) -> io::Result<Self> {
        let file = data.join("files-state.json");
        let mut saved: Saved = files::json(&file).unwrap_or_default();
        if saved.machine.is_empty() {
            saved.machine = random_id()?;
        }
        let state = State {
            cursor: saved.seq,
            relist: (saved.seq == 0).then(HashSet::new),
            saved,
            ..State::default()
        };
        Ok(Self {
            options,
            server: Server::new(line),
            file,
            state: Mutex::new(state),
            wake: Condvar::new(),
            news: watch::Sender::new(0),
        })
    }

    pub(super) fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|lock| lock.into_inner())
    }

    pub(super) fn listen(&self) -> watch::Receiver<u64> {
        self.news.subscribe()
    }

    /// Something the window shows has moved.
    pub(super) fn shown(&self, state: &mut State) {
        state.version += 1;
        self.news.send_replace(state.version);
    }

    /// Something that decisions are made of has changed.
    pub(super) fn changed(&self, state: &mut State) {
        (state.unsaved, state.replan, state.restock) = (true, true, true);
        self.shown(state);
        self.wake.notify_all();
    }

    // ---- What the server says ----------------------------------------------------------------------------------

    /// Reads the login anew, as somebody may have signed in or out in the notes.
    fn sign_in(&self) -> Result<Arc<Credentials>, Trouble> {
        let login = match self.server.credentials() {
            Ok(login) => login,
            Err(trouble) => {
                self.server.sign_out();
                self.lock().login = None;
                return Err(trouble);
            }
        };
        let mut guard = self.lock();
        let state = &mut *guard;
        let same = |known: &&Arc<Credentials>| {
            known.vault == login.vault && known.auth == login.auth && known.key[..] == login.key[..]
        };
        if let Some(known) = state.login.as_ref().filter(same) {
            return Ok(known.clone());
        }
        self.server.sign_out();
        if state.saved.vault.is_empty() {
            state.saved.vault = login.vault.clone();
        } else if state.saved.vault != login.vault {
            // What is known belongs to another vault. Its folders are not given to this one by themselves: that
            // starts when the window is opened again.
            let saved = Saved {
                vault: login.vault.clone(),
                machine: std::mem::take(&mut state.saved.machine),
                ..Saved::default()
            };
            *state = State {
                saved,
                relist: Some(HashSet::new()),
                serial: state.serial,
                note: std::mem::take(&mut state.note),
                version: state.version,
                ..State::default()
            };
        }
        let login = Arc::new(login);
        state.login = Some(login.clone());
        state.rescan = Some(Instant::now());
        self.changed(state);
        Ok(login)
    }

    /// Whether somebody has signed in or out in the notes since the last time the server was asked.
    pub fn signed_anew(&self) -> bool {
        let login = self.server.credentials().ok();
        let state = self.lock();
        match (login, &state.login) {
            (Some(new), Some(known)) => new.vault != known.vault || new.auth != known.auth,
            (new, known) => new.is_some() != known.is_some(),
        }
    }

    /// Hears what changed on the server, and waits there for up to `wait` seconds when nothing did. Returns whether
    /// there was anything new.
    pub fn pull(&self, wait: u64) -> Result<bool, Trouble> {
        let result = self.hear_all(wait);
        let mut state = self.lock();
        let trouble = result.clone().err();
        if state.trouble != trouble && trouble != Some(Trouble::Busy) {
            state.trouble = trouble;
            self.changed(&mut state);
        }
        result
    }

    fn hear_all(&self, wait: u64) -> Result<bool, Trouble> {
        let login = self.sign_in()?;
        let mut news = false;
        loop {
            // The whole list is news, even when there is nothing in it yet.
            let (since, wait) = {
                let state = self.lock();
                let whole = state.relist.is_some();
                (state.cursor, if whole { 0 } else { wait })
            };
            let path = format!("/v1/files?since={since}&wait={wait}");
            let patience = Duration::from_secs(wait + 40);
            let answer = self
                .server
                .ask(&login, Method::GET, &path, None, patience)?;
            let listing: Listing = match answer {
                (200, data) => serde_json::from_slice(&data).map_err(|_| Trouble::Refused(200))?,
                (404, _) => return Err(Trouble::Old),
                (status, _) => return Err(Trouble::Refused(status)),
            };
            news |= !listing.items.is_empty();
            if !self.take_in(&login, since, listing) {
                return Ok(news);
            }
        }
    }

    /// Returns whether there is more to ask for.
    fn take_in(&self, login: &Arc<Credentials>, since: u64, listing: Listing) -> bool {
        let mut guard = self.lock();
        let state = &mut *guard;
        let current = state.login.as_ref();
        if !current.is_some_and(|current| Arc::ptr_eq(current, login)) {
            return false;
        }
        // Somebody decided meanwhile that the whole list has to be read again.
        if state.cursor != since {
            return true;
        }
        (state.used, state.limit) = (listing.used, listing.limit);
        if listing.reset.is_some() {
            state.cursor = 0;
            state.relist = Some(HashSet::new());
            return true;
        }
        let news = !listing.items.is_empty();
        for item in listing.items {
            if let Some(seen) = &mut state.relist {
                seen.insert(item.id.clone());
            }
            state.hear(login, item);
        }
        state.cursor = listing.seq;
        if listing.more {
            return true;
        }
        let whole = state.relist.take();
        if let Some(seen) = &whole {
            state.drop_unseen(seen);
        }
        if news || whole.is_some() {
            state.saved.seq = state.cursor;
            state.saved.listed = true;
            state.meet_others();
            if !state.looked || whole.is_some() {
                state.rescan = Some(Instant::now());
            }
            self.changed(state);
        }
        false
    }

    // ---- What the disk says ------------------------------------------------------------------------------------

    /// Compares the folders on the disk with what is known of them. When that is not possible yet, whatever makes it
    /// possible asks for it again.
    pub fn scan(&self) {
        let start = Instant::now();
        let (root, login) = {
            let mut state = self.lock();
            state.rescan = None;
            let known = state.saved.listed && state.relist.is_none();
            match (&state.saved.root, &state.login) {
                (Some(root), Some(login)) if known => (root.clone(), login.clone()),
                _ => return,
            }
        };
        let broken = match self.look(&root, &login) {
            Ok(()) => None,
            Err(error) => {
                let mut state = self.lock();
                state.rescan = Some(Instant::now() + 10 * SECOND);
                Some(match error.kind() {
                    io::ErrorKind::NotFound => format!("找不到文件夹 {}", root.display()),
                    io::ErrorKind::FileTooLarge => format!(
                        "{} 里的文件太多了，最多 {} 个，请先把一些打成压缩包",
                        root.display(),
                        disk::MOST
                    ),
                    _ => format!("打不开文件夹 {}", root.display()),
                })
            }
        };
        let mut state = self.lock();
        state.effort = start.elapsed();
        if state.broken != broken {
            state.broken = broken;
            self.changed(&mut state);
        }
    }

    fn look(&self, root: &Path, login: &Credentials) -> io::Result<()> {
        if !root.is_dir() {
            return Err(io::ErrorKind::NotFound.into());
        }
        let work = disk::work_folder(root)?;
        self.arrange(root, login)?;
        let (epoch, dirs, known) = {
            let state = self.lock();
            let saved = &state.saved;
            (state.epoch, saved.dirs.clone(), saved.disk.clone())
        };
        let mut found = BTreeMap::new();
        let mut unreadable = HashSet::new();
        for (folder, dir) in &dirs {
            let place = root.join(&dir.name);
            let files = match disk::walk(&place) {
                Ok(files) => files,
                Err(error) if error.kind() == io::ErrorKind::FileTooLarge => return Err(error),
                Err(_) => {
                    unreadable.insert(folder.as_str());
                    continue;
                }
            };
            for disk::Found { path, stamp } in files {
                let id = model::file_id(&login.key, folder, &path);
                let same = |local: &&Local| local.stamp == stamp;
                if let Some(local) = known.get(&id).filter(same) {
                    found.insert(id, local.clone());
                    continue;
                }
                // The folder's listing may lag behind the file itself.
                let Some(stamp) = Stamp::at(&place.join(&path)) else {
                    continue;
                };
                let current = known.get(&id).filter(|local| local.stamp == stamp);
                let local = current.cloned().unwrap_or(Local {
                    folder: folder.clone(),
                    path,
                    stamp,
                    hash: None,
                    locked: false,
                });
                found.insert(id, local);
            }
            if found.len() > disk::MOST {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
        }

        let mut guard = self.lock();
        let state = &mut *guard;
        let now = Instant::now();
        if state.epoch != epoch {
            state.rescan = Some(now + SECOND / 5);
            return Ok(());
        }
        if !unreadable.is_empty() {
            state.rescan = Some(now + 10 * SECOND);
        }
        let mut moved = !state.looked;
        for (id, local) in known {
            if found.contains_key(&id) {
                continue;
            }
            if unreadable.contains(local.folder.as_str()) {
                found.insert(id, local);
            } else {
                state.vanished.insert(id, now);
                moved = true;
            }
        }
        for (id, local) in &found {
            let before = state.saved.disk.get(id);
            if before.is_none_or(|before| before.stamp != local.stamp) {
                state.later.remove(id);
                moved = true;
            }
            if local.hash.is_none() {
                let fresh = before.is_none_or(|before| before.stamp != local.stamp);
                if fresh || !state.unread.contains_key(id) {
                    let due = now + self.options.settle;
                    state.unread.insert(id.clone(), due);
                }
            }
        }
        state.unread.retain(|id, _| found.contains_key(id));
        // Only when a new file has been read is it known whether it is an old one under another name.
        let reading = !state.unread.is_empty() || state.reading > 0;
        let keep = |at: &Instant| reading || at.elapsed() < 120 * SECOND;
        state.vanished.retain(|_, at| keep(at));
        state.saved.disk = found;
        state.looked = true;
        self.sweep(state, &work);
        if moved {
            self.changed(state);
        }
        Ok(())
    }

    /// Brings the folders on the disk in line with the shared ones, whichever side changed.
    fn arrange(&self, root: &Path, login: &Credentials) -> io::Result<()> {
        let (mut names, loose) = disk::folders(root)?;
        let mut guard = self.lock();
        let state = &mut *guard;
        let saved = &mut state.saved;
        let (mut moved, mut again) = (state.loose != loose, false);
        state.loose = loose;
        if !saved.entries.values().any(|entry| entry.folder().is_some()) {
            for (name, auto) in FIRST_FOLDERS {
                saved.add_folder(login, name, auto);
            }
            moved = true;
        }

        let known: Vec<String> = saved.dirs.keys().cloned().collect();
        for id in known {
            let dir = saved.dirs[&id].clone();
            let place = root.join(&dir.name);
            let Some(folder) = saved.folder(&id) else {
                // Deleted elsewhere. What the others had goes to the recycle bin file by file (`Act::Remove`); when
                // something is left then, it was never shared, and its folder starts anew below.
                let here = saved.disk.iter().filter(|(_, local)| local.folder == id);
                let mut open = here.filter(|(file, local)| {
                    local.hash.is_none() || saved.base.get(*file) == local.hash.as_ref()
                });
                if open.next().is_none() {
                    disk::clear_folders(&place);
                    saved.disk.retain(|_, local| local.folder != id);
                    saved.dirs.remove(&id);
                    names.retain(|name| !same(name, &dir.name) || place.is_dir());
                    moved = true;
                }
                continue;
            };
            let folder = folder.name.clone();
            if !names.iter().any(|name| same(name, &dir.name)) {
                let free = names.iter().filter(|name| !saved.has_dir(name));
                let mut free = free.filter(|_| dir.number.is_some());
                let renamed = free.find(|name| disk::identity(&root.join(name)) == dir.number);
                let dir = if let Some(name) = renamed {
                    // Renamed in the Explorer.
                    saved.change(&id, |entry| {
                        if let Record::Folder(folder) = &mut entry.record {
                            folder.name = name.clone();
                        }
                    });
                    Dir {
                        name: name.clone(),
                        of: name.clone(),
                        ..dir
                    }
                } else {
                    // Deleted in the Explorer: an empty one takes its place, and its files can be fetched again.
                    fs::create_dir_all(&place)?;
                    names.push(dir.name.clone());
                    let number = disk::identity(&place);
                    Dir { number, ..dir }
                };
                saved.dirs.insert(id, dir);
                moved = true;
            } else if dir.of != folder {
                // Renamed on another computer or in the window. Fails while something in it is in use.
                let taken = |name: &str| {
                    let mut others = names.iter().filter(|other| !same(other, &dir.name));
                    others.any(|other| same(other, name))
                };
                let name = free_name(&folder, taken);
                if fs::rename(&place, root.join(&name)).is_ok() {
                    names.retain(|other| !same(other, &dir.name));
                    names.push(name.clone());
                    let of = folder;
                    saved.dirs.insert(id, Dir { name, of, ..dir });
                    moved = true;
                } else {
                    again = true;
                }
            }
        }

        let shared: Vec<(String, String)> = saved
            .folders()
            .into_iter()
            .filter(|(id, _)| !saved.dirs.contains_key(*id))
            .map(|(id, folder)| (id.clone(), folder.name.clone()))
            .collect();
        for (id, of) in shared {
            let free = names
                .iter()
                .find(|name| same(name, &of) && !saved.has_dir(name));
            let name = match free {
                Some(name) => name.clone(),
                None => {
                    let taken = |name: &str| names.iter().any(|other| same(other, name));
                    let name = free_name(&of, taken);
                    fs::create_dir_all(root.join(&name))?;
                    names.push(name.clone());
                    name
                }
            };
            let number = disk::identity(&root.join(&name));
            saved.dirs.insert(id, Dir { name, of, number });
            moved = true;
        }

        for name in names
            .iter()
            .filter(|name| !saved.has_dir(name))
            .cloned()
            .collect::<Vec<_>>()
        {
            let place = root.join(&name);
            let empty = fs::read_dir(&place).is_ok_and(|mut items| items.next().is_none());
            // Just made in the Explorer: its name is probably still being typed.
            if empty && now() - disk::made(&place) < 15_000 {
                again = true;
                continue;
            }
            let id = saved.add_folder(login, &name, true);
            let number = disk::identity(&place);
            let of = name.clone();
            saved.dirs.insert(id, Dir { name, of, number });
            moved = true;
        }
        if again {
            state.rescan = Some(Instant::now() + 5 * SECOND);
        }
        if moved {
            state.epoch += 1;
            self.changed(state);
        }
        Ok(())
    }

    /// Unfinished files nobody will go on with.
    fn sweep(&self, state: &State, work: &Path) {
        let partial = state.saved.partial.iter();
        let mut needed: HashSet<String> = partial
            .filter(|(id, partial)| {
                let file = state.saved.file(id);
                file.is_some_and(|(file, _)| file.hash == partial.hash)
            })
            .map(|(id, partial)| temp_name(id, &partial.hash))
            .collect();
        let downloads = state.jobs.values().filter(|job| !job.up);
        needed.extend(downloads.map(|job| temp_name(&job.id, &job.file.hash)));
        needed.extend(state.copies.keys().map(|n| format!("copy-{n}.part")));
        for item in fs::read_dir(work).into_iter().flatten().flatten() {
            let name = item.file_name();
            let old = name.to_str().filter(|name| name.ends_with(".part"));
            if old.is_some_and(|name| !needed.contains(name)) {
                let _ = fs::remove_file(item.path());
            }
        }
    }

    // ---- What follows from it ----------------------------------------------------------------------------------

    fn plan(&self) -> Vec<Act> {
        let mut guard = self.lock();
        let state = &mut *guard;
        state.replan = false;
        let Some(login) = state.ready() else {
            return Vec::new();
        };
        let now = Instant::now();
        state.follow_renames();
        let entries = state.saved.entries.iter();
        let files = entries.filter(|(_, entry)| entry.file().is_some());
        let ids = files.map(|(id, _)| id).chain(state.saved.disk.keys());
        let ids: BTreeSet<String> = ids.cloned().collect();
        let steps = ids.into_iter().filter_map(|id| {
            let step = state.judge(&id, now)?;
            Some((id, step))
        });
        let steps: Vec<(String, Step)> = steps.collect();

        let (mut acts, mut removes, mut missing) = (Vec::new(), Vec::new(), Vec::new());
        for (id, step) in steps {
            if step != Step::Fetch {
                state.stop_download(&id);
            }
            if step != Step::Send {
                state.out.remove(&id);
            }
            match step {
                Step::Rest => {
                    state.saved.base.remove(&id);
                    state.saved.forget(&id);
                }
                Step::Agree => {
                    let hash = state.saved.disk[&id].hash.clone().unwrap();
                    state.saved.base.insert(id.clone(), hash);
                    state.saved.forget(&id);
                }
                Step::Send => state.prepare(&id),
                Step::Fetch => missing.push((id, true)),
                Step::Offer => missing.push((id, false)),
                Step::Remove => removes.push(id),
                Step::Split => acts.push(Act::Split { id }),
            }
        }
        let disk = &state.saved.disk;
        state.out.retain(|id, _| disk.contains_key(id));

        // What is missing here may be here under another name. When that one goes away at the same time, the file was
        // renamed or moved on the other computer.
        let hashed = disk.iter().filter(|(_, local)| local.stamp.size > 0);
        let here = hashed.filter_map(|(id, local)| Some((local.hash.clone()?, id.clone())));
        let mut here: HashMap<String, String> = here.collect();
        for (id, fetch) in missing {
            let hash = state.saved.file(&id).unwrap().0.hash.clone();
            let twin = |from: &String| state.saved.hash_here(from) == Some(hash.as_str());
            let going = removes.iter().position(twin);
            let staying = here.get(&hash).filter(|from| fetch && **from != id);
            let (from, moved) = match (going, staying) {
                (Some(at), _) if here.contains_key(&hash) => (removes.swap_remove(at), true),
                (_, Some(from)) => (from.clone(), false),
                _ => {
                    if fetch {
                        state.start_job(&login, &id, false);
                    }
                    continue;
                }
            };
            state.stop_download(&id);
            // From then on it is there.
            here.insert(hash, id.clone());
            acts.push(Act::Reuse { id, from, moved });
        }
        acts.extend(removes.into_iter().map(|id| Act::Remove { id }));
        state.offer_content(&login);
        state.announce_ready();
        self.wake.notify_all();
        acts
    }

    fn perform(&self, act: Act) {
        let (id, result) = match act {
            Act::Remove { id } => (id.clone(), self.remove(&id)),
            Act::Split { id } => (id.clone(), self.split(&id)),
            Act::Reuse { id, from, moved } => (id.clone(), self.reuse(&id, &from, moved)),
        };
        let mut state = self.lock();
        match result {
            Ok(()) => {
                state.stuck.remove(&id);
            }
            // Not what it was a moment ago: another look at the disk tells.
            Err(error) if surprise(&error) => {
                state.rescan = Some(Instant::now());
                state.put_off(&id, 1, String::new());
            }
            // Often something only looks into the file for a moment.
            Err(_) if state.stuck.insert(id.clone()) => state.put_off(&id, 2, String::new()),
            Err(error) => state.put_off(&id, 20, reason(&error)),
        }
        state.epoch += 1;
        self.changed(&mut state);
    }

    /// Moves a file into the recycle bin.
    pub(super) fn remove(&self, id: &str) -> io::Result<()> {
        let (place, local) = self.lock().saved.unchanged(id)?;
        // That takes a moment, which nobody else should have to wait for.
        self.options.bin.take(&place)?;
        let mut state = self.lock();
        state.saved.clear_above(&place, &local.folder);
        state.saved.disk.remove(id);
        state.saved.base.remove(id);
        state.leave(&local.folder);
        Ok(())
    }

    fn split(&self, id: &str) -> io::Result<()> {
        let mut guard = self.lock();
        let state = &mut *guard;
        let login = state.login.clone().ok_or(io::ErrorKind::NotConnected)?;
        let (place, local) = state.saved.unchanged(id)?;
        let (new, path) = state.saved.free_copy(&login, &local.folder, &local.path);
        let target = state.saved.place(&local.folder, &path);
        fs::rename(&place, target.ok_or(io::ErrorKind::NotFound)?)?;
        state.say(format!(
            "“{}”在两台电脑上都改过，两份都留着：这台电脑的那份现在叫“{}”。",
            last(&local.path),
            last(&path)
        ));
        state.saved.disk.remove(id);
        state.saved.base.remove(id);
        state.hushed.insert(new.clone());
        state.saved.disk.insert(new, Local { path, ..local });
        Ok(())
    }

    fn reuse(&self, id: &str, from: &str, moved: bool) -> io::Result<()> {
        let missing = || io::Error::from(io::ErrorKind::NotFound);
        let (source, local, file, target, root) = {
            let state = self.lock();
            let saved = &state.saved;
            let (source, local) = saved.unchanged(from)?;
            let file = saved.file(id).ok_or_else(missing)?.0.clone();
            let target = saved.free_place(id, &file)?;
            let root = saved.root.clone().ok_or_else(missing)?;
            (source, local, file, target, root)
        };
        let stamp = if moved {
            disk::place(&source, &target)?
        } else {
            let temp = work_place(&root, "reuse.part");
            let (hash, _) = disk::copy(&source, &temp, |_| Ok(()))?;
            if hash != file.hash {
                return Err(io::ErrorKind::ResourceBusy.into());
            }
            disk::place(&temp, &target)?
        };
        let mut state = self.lock();
        if moved {
            state.saved.clear_above(&source, &local.folder);
            state.saved.disk.remove(from);
            state.saved.base.remove(from);
        }
        state.saved.settle(id, &file, stamp, local.locked);
        Ok(())
    }

    /// Notes down for the others which files this computer has.
    fn stock(&self) {
        let mut guard = self.lock();
        let state = &mut *guard;
        let Some(login) = state.ready() else {
            return;
        };
        let id = model::machine_id(&login.key, &state.saved.machine);
        let known = match state.saved.entries.get(&id).map(|entry| &entry.record) {
            Some(Record::Machine(machine)) => Some(machine),
            _ => None,
        };
        let time = now();
        let stale = known.is_none_or(|machine| time - machine.seen > 3_600_000);
        let recent = state
            .stocked
            .is_some_and(|at| at.elapsed() < self.options.pause);
        if !stale && (!state.restock || recent) {
            return;
        }
        let mut has = Vec::new();
        for (id, file, _) in state.saved.files() {
            if state.saved.hash_here(id) == Some(&file.hash) {
                has.extend(model::mark(id, &file.hash));
            }
        }
        let name = self.options.computer.clone();
        let same = known.is_some_and(|machine| machine.has == has && machine.name == name);
        (state.restock, state.stocked) = (false, Some(Instant::now()));
        if same && !stale {
            return;
        }
        // This computer under an id it had before: its state was lost since.
        let days = 3 * 86_400_000;
        let old = state.others.iter();
        let old = old.filter(|other| other.name == name && time - other.seen > days);
        for id in old.map(|other| other.id.clone()).collect::<Vec<_>>() {
            state.saved.change(&id, |entry| entry.gone = true);
        }
        let seen = time;
        let record = Record::Machine(Machine { name, seen, has });
        state.saved.write(&id, record);
        state.unsaved = true;
    }

    /// Tells the server of what changed here.
    fn push(&self) -> Result<(), Trouble> {
        while let Some((login, letters)) = self.letters() {
            let items: Vec<&Value> = letters.iter().map(|letter| &letter.json).collect();
            let body = json!({ "items": items }).to_string().into_bytes();
            let answer =
                self.server
                    .ask(&login, Method::PUT, "/v1/files", Some(body), 60 * SECOND)?;
            let replies: Replies = match answer {
                (200, data) => serde_json::from_slice(&data).map_err(|_| Trouble::Refused(200))?,
                (404, _) => return Err(Trouble::Old),
                (status, _) => return Err(Trouble::Refused(status)),
            };
            let mut guard = self.lock();
            let state = &mut *guard;
            for (letter, reply) in letters.into_iter().zip(replies.items) {
                state.answered(letter, reply);
            }
            self.changed(state);
        }
        Ok(())
    }

    fn letters(&self) -> Option<(Arc<Credentials>, Vec<Letter>)> {
        let state = self.lock();
        let login = state.ready()?;
        let now = Instant::now();
        if state.quiet.is_some_and(|until| until > now) {
            return None;
        }
        let ready = |id: &String| {
            let later = state.later.get(id).is_some_and(|later| later.at > now);
            !later && !state.awaited.contains_key(id)
        };
        let saved = &state.saved;
        // A folder goes before the files in it, or after them when it is deleted; the new name of a file before the
        // old one goes, so that its content stays on the server.
        let entries = saved.entries.iter().filter(|(_, entry)| entry.dirty > 0);
        let entries = entries.map(|(id, entry)| {
            let turn = match (entry.folder(), entry.gone) {
                (Some(_), false) => 0,
                (Some(_), true) => 3,
                _ => 2,
            };
            (turn, id, entry.record.clone(), entry.gone, entry.dirty)
        });
        let files = state.out.iter();
        let files = files.map(|(id, file)| (1, id, Record::File(file.clone()), false, 0));
        let all = entries.chain(files).filter(|item| ready(item.1));
        let mut all: Vec<_> = all.collect();
        all.sort_by_key(|item| item.0);
        let (mut letters, mut size) = (Vec::new(), 0);
        for (_, id, record, gone, dirty) in all {
            let base = saved.entries.get(id).map_or(0, |entry| entry.rev);
            let envelope = model::seal(&login.key, &login.vault, id, &record).ok()?;
            let (mut hash, mut object) = (None, Value::Null);
            if let (Record::File(file), false) = (&record, gone) {
                hash = (dirty == 0).then(|| file.hash.clone());
                if let Some(content) = Content::of(&login.key, &login.vault, file) {
                    let size = model::sealed_size(file.size, content.parts);
                    object = json!({"id": content.id, "parts": content.parts, "size": size});
                }
            }
            let json = json!({"id": id, "base": base, "envelope": envelope, "object": object,
                "gone": gone});
            size += json.to_string().len();
            if !letters.is_empty() && (size > 200_000 || letters.len() == 50) {
                break;
            }
            let id = id.clone();
            letters.push(Letter {
                id,
                base,
                dirty,
                hash,
                json,
            });
        }
        (!letters.is_empty()).then_some((login, letters))
    }

    /// Keeps what is known, so that nothing starts anew with the program.
    pub(super) fn save(&self) {
        let mut guard = self.lock();
        let state = &mut *guard;
        if !state.unsaved {
            return;
        }
        for job in state.jobs.values().filter(|job| !job.up) {
            let (hash, done) = (job.file.hash.clone(), job.done.clone());
            let partial = Partial { hash, done };
            state.saved.partial.insert(job.id.clone(), partial);
        }
        let Ok(text) = serde_json::to_vec(&state.saved) else {
            return;
        };
        state.unsaved = false;
        // A long list is not written again with every part that comes in.
        let pause = Duration::from_secs(2 + text.len() as u64 / 300_000);
        state.save_at = Some(Instant::now() + pause);
        drop(guard);
        if store::save(&self.file, &text).is_err() {
            self.lock().unsaved = true;
        }
    }

    /// One look at everything but the content of files, which the carriers see to.
    pub fn round(&self) {
        let now = Instant::now();
        let (scan, plan, save) = {
            let mut state = self.lock();
            let known = state.later.len();
            state.later.retain(|_, later| later.at > now);
            state.quiet = state.quiet.filter(|until| *until > now);
            let plan = state.replan || state.later.len() < known;
            let scan = state.rescan.is_some_and(|at| at <= now);
            (scan, plan, state.save_at.is_none_or(|at| at <= now))
        };
        if scan {
            self.scan();
        }
        if scan || plan {
            // What was done may lead to something else to do.
            for _ in 0..10 {
                let acts = self.plan();
                if acts.is_empty() {
                    break;
                }
                acts.into_iter().for_each(|act| self.perform(act));
            }
        }
        self.stock();
        if let Err(trouble) = self.push() {
            let mut state = self.lock();
            state.quiet = Some(Instant::now() + 8 * SECOND);
            if trouble != Trouble::Busy && state.trouble.is_none() {
                state.trouble = Some(trouble);
                self.shown(&mut state);
            }
        }
        if save {
            self.save();
        }
    }

    /// Goes round whenever there is something to see to, for as long as the program runs.
    pub fn keep(&self) {
        let mut looked = Instant::now();
        loop {
            self.round();
            let mut state = self.lock();
            let now = Instant::now();
            // In case a change went unheard.
            if looked.elapsed() > 600 * SECOND {
                (looked, state.rescan) = (now, Some(now));
            }
            if state.replan {
                continue;
            }
            let save = state.unsaved.then(|| state.save_at.unwrap_or(now));
            let stock = state.stocked.filter(|_| state.restock);
            let stock = stock.map(|at| at + self.options.pause);
            let times = [state.rescan, state.quiet, save, stock];
            let later = state.later.values().map(|later| later.at);
            let next = times.into_iter().flatten().chain(later).min();
            let nap = next.map_or(30 * SECOND, |at| at.saturating_duration_since(now));
            let nap = nap.clamp(SECOND / 50, 30 * SECOND);
            drop(self.wake.wait_timeout(state, nap));
        }
    }

    /// Hears of changes on the server for as long as the program runs.
    pub fn follow(&self) {
        let mut tries = 0;
        loop {
            // Before the window was opened here, only a look now and then, for the number on its button.
            let opened = self.lock().saved.root.is_some();
            let rest = match self.pull(if opened { 25 } else { 0 }) {
                Ok(news) => {
                    tries = 0;
                    match (opened, news) {
                        (false, _) => 600 * SECOND,
                        // More follows as a rule, and one listing tells of all of it.
                        (true, true) => SECOND * 3 / 10,
                        (true, false) => Duration::ZERO,
                    }
                }
                Err(Trouble::Off(_) | Trouble::Old) => 600 * SECOND,
                Err(Trouble::Login) => 120 * SECOND,
                Err(_) => {
                    tries = 12.min(tries + 1);
                    5 * SECOND * tries
                }
            };
            let end = Instant::now() + rest;
            while Instant::now() < end && !self.signed_anew() {
                let state = self.lock();
                let nap = end.saturating_duration_since(Instant::now());
                let nap = nap.min(5 * SECOND);
                let calm = |state: &mut State| !state.hurry;
                let (mut state, slept) = self.wake.wait_timeout_while(state, nap, calm).unwrap();
                if !slept.timed_out() {
                    state.hurry = false;
                    break;
                }
            }
        }
    }

    /// Has the disk looked at whenever something changes there, for as long as the program runs.
    pub fn watch(&self) {
        loop {
            let root = self.lock().saved.root.clone();
            let watch = root.as_ref().and_then(|root| disk::Watch::new(root).ok());
            let (Some(root), Some(watch)) = (root, watch) else {
                std::thread::sleep(3 * SECOND);
                continue;
            };
            // For what happened while nobody was watching.
            let mut changed = true;
            loop {
                let mut state = self.lock();
                if state.saved.root.as_ref() != Some(&root) {
                    break;
                }
                if changed {
                    // Changes come in bursts, and one look sees them all. A long look is not taken all the time.
                    let at = Instant::now() + SECOND * 7 / 10 + 5 * state.effort;
                    state.rescan = Some(state.rescan.map_or(at, |known| known.min(at)));
                    self.wake.notify_all();
                    drop(state);
                    std::thread::sleep(SECOND / 2);
                } else if !root.is_dir() {
                    state.rescan = Some(Instant::now());
                    self.wake.notify_all();
                    drop(state);
                    std::thread::sleep(3 * SECOND);
                    break;
                } else {
                    drop(state);
                }
                changed = watch.wait(3 * SECOND);
            }
        }
    }
}

/// A file is not, or no longer, what it was when it was last looked at.
pub(super) fn surprise(error: &io::Error) -> bool {
    use io::ErrorKind::{NotFound, ResourceBusy};
    matches!(error.kind(), NotFound | ResourceBusy)
}

/// A name nobody has yet: "安装包", then "安装包 (2)".
fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let more = (2..).map(|n| format!("{name} ({n})"));
    let mut names = [name.to_owned()].into_iter().chain(more);
    names.find(|name| !taken(name)).unwrap()
}
