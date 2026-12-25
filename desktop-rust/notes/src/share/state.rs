//! What the engine knows: the part it keeps in a file and the part that lasts as long as the program.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::disk::{self, Stamp};
use super::model::{self, last, same, Content, File, Folder, Mark, Record, Remote, Step};
use super::net::Trouble;
use crate::sync::Credentials;

pub const FULL: &str = "服务器空间满了，删掉一些不用的文件后会自动继续";
const TOO_MANY: &str = "服务器上的文件太多了，删掉一些不用的文件后会自动继续";

/// files-state.json
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub vault: String,
    /// This computer, a random id.
    pub machine: String,
    /// Where the folders lie. None until the window has been opened on this computer: before that nothing is put on
    /// its disk.
    pub root: Option<PathBuf>,
    /// The number of the last change heard of, and whether the whole list has been read once.
    pub seq: u64,
    pub listed: bool,
    pub entries: BTreeMap<String, Entry>,
    /// The content of each file when this computer and the server last agreed.
    pub base: BTreeMap<String, String>,
    pub disk: BTreeMap<String, Local>,
    pub dirs: BTreeMap<String, Dir>,
    /// Files somebody clicked on to have them here.
    pub wanted: BTreeSet<String>,
    pub partial: BTreeMap<String, Partial>,
    /// The folder that was used last.
    pub last: String,
}

/// Something on the server, as last heard.
#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    pub rev: u64,
    pub gone: bool,
    pub record: Record,
    pub object: Option<Object>,
    /// Counts the changes made here that the server has not got yet.
    #[serde(default)]
    pub dirty: u32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Object {
    pub id: String,
    pub parts: u32,
    pub have: u32,
}

impl Object {
    pub fn complete(&self) -> bool {
        self.have >= self.parts
    }
}

/// A file on the disk here. Without a hash as long as it has not been read.
#[derive(Clone, Serialize, Deserialize)]
pub struct Local {
    pub folder: String,
    pub path: String,
    pub stamp: Stamp,
    pub hash: Option<String>,
    #[serde(default)]
    pub locked: bool,
}

/// Where a shared folder lies below the root.
#[derive(Clone, Serialize, Deserialize)]
pub struct Dir {
    pub name: String,
    /// The folder's name that led to this one: they differ when two folders have the same name.
    pub of: String,
    pub number: Option<[u64; 2]>,
}

/// The parts of a download that are on the disk.
#[derive(Clone, Serialize, Deserialize)]
pub struct Partial {
    pub hash: String,
    pub done: BTreeSet<u32>,
}

/// The content of one file on its way.
pub struct Job {
    pub serial: u64,
    pub up: bool,
    /// The file's entry.
    pub id: String,
    pub file: File,
    pub content: Option<Content>,
    pub parts: u32,
    /// Parts nobody has taken on yet, those being carried, and for downloads those that are there.
    pub todo: BTreeSet<u32>,
    pub flying: BTreeSet<u32>,
    pub done: BTreeSet<u32>,
    /// Parts the server does not have yet: the other computer is still sending them.
    pub absent: BTreeSet<u32>,
    /// When to ask the server which parts it has.
    pub ask: Option<Instant>,
    pub again: Instant,
    pub tries: u32,
    pub problem: Option<String>,
}

impl Job {
    pub fn left(&self) -> u64 {
        let parts = self.todo.len() + self.flying.len();
        parts as u64 * u64::from(self.file.part)
    }

    /// Puts the job off for a while, longer each time. When the line breaks, all parts on their way fail at once: that
    /// counts as one time.
    pub fn put_off(&mut self, problem: Option<String>) {
        self.problem = problem;
        if self.again > Instant::now() {
            return;
        }
        self.tries += 1;
        self.again = Instant::now() + Duration::from_secs(5 * u64::from(self.tries.min(12)));
    }
}

/// A file being copied into a folder.
pub struct Copy {
    pub folder: String,
    pub path: String,
    pub size: u64,
    pub done: u64,
}

pub struct Other {
    pub id: String,
    pub name: String,
    pub seen: i64,
    pub has: HashSet<Mark>,
}

/// Something that failed on the disk: when to try again, and what to say until then.
pub struct Later {
    pub at: Instant,
    pub text: String,
}

/// One answer of the server about what changed.
#[derive(Deserialize)]
pub struct Listing {
    pub items: Vec<Item>,
    pub seq: u64,
    pub more: bool,
    pub used: u64,
    pub limit: u64,
    /// The numbers this computer knows do not fit any more, so it has to read the whole list again.
    pub reset: Option<String>,
}

#[derive(Deserialize)]
pub struct Item {
    pub id: String,
    pub rev: u64,
    pub gone: bool,
    pub envelope: Value,
    pub object: Option<Object>,
}

/// One entry as it is sent to the server.
pub struct Letter {
    pub id: String,
    pub base: u64,
    /// The change it tells of, or the content of the new version of a file.
    pub dirty: u32,
    pub hash: Option<String>,
    pub json: Value,
}

#[derive(Deserialize)]
pub struct Replies {
    pub items: Vec<Reply>,
}

#[derive(Deserialize)]
pub struct Reply {
    pub rev: u64,
    pub error: Option<u16>,
    pub full: Option<String>,
}

#[derive(Deserialize)]
pub struct Missing {
    pub missing: BTreeSet<u32>,
}

#[derive(Default)]
pub struct State {
    pub saved: Saved,
    pub login: Option<Arc<Credentials>>,
    pub trouble: Option<Trouble>,
    /// Why the root cannot be used.
    pub broken: Option<String>,
    /// The number the next listing starts from; while the whole list is read again, the ids seen in it so far.
    pub cursor: u64,
    pub relist: Option<HashSet<String>>,
    pub used: u64,
    pub limit: u64,
    /// Whether the disk has been looked at since the program started, how long it took, and when to look again.
    pub looked: bool,
    pub effort: Duration,
    pub rescan: Option<Instant>,
    /// Whether the plan has to be made anew, and the note for the others about what is here.
    pub replan: bool,
    pub restock: bool,
    pub stocked: Option<Instant>,
    /// Until when the server is left alone after it could not be reached or was asked too much.
    pub quiet: Option<Instant>,
    /// Moves with every change this program makes on the disk, so that a look taken meanwhile is not trusted.
    pub epoch: u64,
    pub loose: usize,
    /// Files still to be read, each from a certain time on.
    pub unread: BTreeMap<String, Instant>,
    pub reading: usize,
    /// New versions of files that the server is to be told of.
    pub out: BTreeMap<String, File>,
    /// Entries the server has in a newer version than the one known here; its next listing brings them.
    pub awaited: HashMap<String, u64>,
    pub later: HashMap<String, Later>,
    /// Files that could not be moved or replaced here the last time.
    pub stuck: HashSet<String>,
    pub vanished: HashMap<String, Instant>,
    /// Uploads by object, downloads by file.
    pub jobs: BTreeMap<String, Job>,
    /// Content the server lacks although another computer sent it: since when.
    pub lacking: HashMap<String, Instant>,
    pub copies: BTreeMap<u64, Copy>,
    pub traffic: VecDeque<(Instant, bool, u64)>,
    pub others: Vec<Other>,
    /// Files put in here that are not all on the server yet, and those that are since there were none.
    pub announce: BTreeSet<String>,
    pub announced: Vec<String>,
    /// Copies this program has made itself, which are not worth a word.
    pub hushed: HashSet<String>,
    pub serial: u64,
    /// The last thing to tell the user, with a number that tells a new one.
    pub note: (u64, String),
    /// Somebody is looking: what waits for a better time is tried at once.
    pub hurry: bool,
    pub unsaved: bool,
    pub save_at: Option<Instant>,
    pub version: u64,
}

impl Entry {
    pub fn file(&self) -> Option<&File> {
        match &self.record {
            Record::File(file) => Some(file),
            _ => None,
        }
    }

    pub fn folder(&self) -> Option<&Folder> {
        match &self.record {
            Record::Folder(folder) => Some(folder),
            _ => None,
        }
    }
}

impl Saved {
    /// A folder that has not been deleted.
    pub fn folder(&self, id: &str) -> Option<&Folder> {
        self.entries.get(id).filter(|entry| !entry.gone)?.folder()
    }

    pub fn folders(&self) -> Vec<(&String, &Folder)> {
        let alive = self.entries.iter().filter(|(_, entry)| !entry.gone);
        let folders = alive.filter_map(|(id, entry)| Some((id, entry.folder()?)));
        let mut folders: Vec<_> = folders.collect();
        folders.sort_by_key(|(_, folder)| (folder.order, folder.name.clone()));
        folders
    }

    /// A file that has not been deleted, in a folder that has not been deleted.
    pub fn file(&self, id: &str) -> Option<(&File, Option<&Object>)> {
        let entry = self.entries.get(id).filter(|entry| !entry.gone)?;
        let file = entry.file()?;
        self.folder(&file.folder)?;
        Some((file, entry.object.as_ref()))
    }

    pub fn files(&self) -> impl Iterator<Item = (&String, &File, Option<&Object>)> {
        let files = self.entries.keys();
        files.filter_map(|id| self.file(id).map(|(file, object)| (id, file, object)))
    }

    /// Where a file of a folder lies on this computer.
    pub fn place(&self, folder: &str, path: &str) -> Option<PathBuf> {
        let mut place = self.root.as_ref()?.join(&self.dirs.get(folder)?.name);
        place.extend(path.split('/'));
        Some(place)
    }

    pub fn place_of(&self, id: &str) -> Option<PathBuf> {
        let local = self.disk.get(id)?;
        self.place(&local.folder, &local.path)
    }

    pub fn hash_here(&self, id: &str) -> Option<&str> {
        self.disk.get(id)?.hash.as_deref()
    }

    /// Changes an entry, which the server is then told of.
    pub fn change(&mut self, id: &str, change: impl FnOnce(&mut Entry)) {
        if let Some(entry) = self.entries.get_mut(id) {
            change(entry);
            entry.dirty += 1;
        }
    }

    /// Writes an entry of this computer's own, new or over the one there is.
    pub fn write(&mut self, id: &str, record: Record) {
        let new = Entry {
            rev: 0,
            gone: false,
            record: Record::Unknown,
            object: None,
            dirty: 0,
        };
        self.entries.entry(id.to_owned()).or_insert(new);
        self.change(id, |entry| {
            (entry.record, entry.gone) = (record, false);
        });
    }

    pub fn add_folder(&mut self, login: &Credentials, name: &str, auto: bool) -> String {
        let usable = |id: &String| match self.entries.get(id) {
            None => true,
            Some(entry) if entry.gone => true,
            // The other computer has just made it, too.
            Some(entry) => {
                let folder = entry.folder();
                folder.is_some_and(|it| same(&it.name, name)) && !self.dirs.contains_key(id)
            }
        };
        let mut ids = (0..).map(|n| model::folder_id(&login.key, name, n));
        let id = ids.find(usable).unwrap();
        let orders = self.folders().into_iter();
        let order = orders.map(|(_, folder)| folder.order + 1).max();
        let folder = Folder {
            name: name.to_owned(),
            auto,
            order: order.unwrap_or(0),
        };
        self.write(&id, Record::Folder(folder));
        id
    }

    pub fn has_dir(&self, name: &str) -> bool {
        self.dirs.values().any(|dir| same(&dir.name, name))
    }

    /// A download that is over, or not wanted any more.
    pub fn forget(&mut self, id: &str) {
        self.wanted.remove(id);
        self.partial.remove(id);
    }

    /// A version from elsewhere is on the disk now.
    pub fn settle(&mut self, id: &str, file: &File, stamp: Stamp, locked: bool) {
        let local = Local {
            folder: file.folder.clone(),
            path: file.path.clone(),
            stamp,
            hash: Some(file.hash.clone()),
            locked,
        };
        self.disk.insert(id.to_owned(), local);
        self.base.insert(id.to_owned(), file.hash.clone());
        self.forget(id);
    }

    /// Where a file lies, if it is still the one that was seen there last.
    pub fn unchanged(&self, id: &str) -> io::Result<(PathBuf, Local)> {
        let place = self.place_of(id).ok_or(io::ErrorKind::NotFound)?;
        let local = self.disk[id].clone();
        if Stamp::at(&place) != Some(local.stamp) {
            return Err(io::ErrorKind::ResourceBusy.into());
        }
        Ok((place, local))
    }

    /// Where a version from elsewhere goes, if nothing is there but the version both sides had before.
    pub fn free_place(&self, id: &str, file: &File) -> io::Result<PathBuf> {
        let place = self.place(&file.folder, &file.path);
        let place = place.ok_or(io::ErrorKind::NotFound)?;
        let known = self.disk.get(id);
        let agreed = known
            .is_none_or(|local| local.hash.is_some() && local.hash.as_ref() == self.base.get(id));
        if !agreed || Stamp::at(&place) != known.map(|local| local.stamp) {
            return Err(io::ErrorKind::ResourceBusy.into());
        }
        Ok(place)
    }

    /// Whether there is a file of that name here or elsewhere.
    pub fn has(&self, id: &str, folder: &str, path: &str) -> bool {
        let place = self.place(folder, path);
        self.disk.contains_key(id)
            || self.file(id).is_some()
            || place.is_some_and(|place| place.exists())
    }

    /// A name for a second version of a file, with its id.
    pub fn free_copy(&self, login: &Credentials, folder: &str, path: &str) -> (String, String) {
        let mut names = (1..).map(|n| {
            let path = model::copy_name(path, n);
            (model::file_id(&login.key, folder, &path), path)
        });
        let free = |(id, path): &(String, String)| !self.has(id, folder, path);
        names.find(free).unwrap()
    }

    /// Folders within a shared folder go with the last file in them.
    pub fn clear_above(&self, place: &Path, folder: &str) {
        let Some(top) = self.place(folder, "") else {
            return;
        };
        let above = place.ancestors().skip(1);
        for folder in above.take_while(|above| above.starts_with(&top) && *above != top) {
            if fs::remove_dir(folder).is_err() {
                break;
            }
        }
    }
}

impl State {
    /// Whether everything is known that decisions need, and the login to act with.
    pub fn ready(&self) -> Option<Arc<Credentials>> {
        let ready = self.saved.root.is_some()
            && self.saved.listed
            && self.relist.is_none()
            && self.looked
            && self.broken.is_none();
        self.login.clone().filter(|_| ready)
    }

    /// Something in a folder is done with. One that was deleted elsewhere can go when that was the last of it.
    pub fn leave(&mut self, folder: &str) {
        if self.saved.folder(folder).is_none() {
            self.rescan = Some(Instant::now());
        }
    }

    pub fn say(&mut self, text: String) {
        self.note = (self.note.0 + 1, text);
    }

    pub fn put_off(&mut self, id: &str, seconds: u64, text: String) {
        let at = Instant::now() + Duration::from_secs(seconds);
        self.later.insert(id.to_owned(), Later { at, text });
    }

    /// Has the whole list read again.
    pub fn start_over(&mut self) {
        self.cursor = 0;
        self.relist = Some(HashSet::new());
    }

    /// What the server made of an entry it was sent.
    pub fn answered(&mut self, letter: Letter, reply: Reply) {
        let Letter { id, base, .. } = letter;
        let known = self.saved.entries.get_mut(&id);
        match (reply.error, letter.hash) {
            (None, Some(hash)) => {
                self.out
                    .retain(|other, file| *other != id || file.hash != hash);
                self.saved.base.insert(id.clone(), hash);
                // The list brings it back, with what the server has of its content.
                if known.is_none_or(|entry| entry.rev < reply.rev) {
                    self.awaited.insert(id, reply.rev);
                }
            }
            (None, None) => {
                if let Some(entry) = known {
                    entry.rev = entry.rev.max(reply.rev);
                    // It may have been changed again meanwhile.
                    if entry.dirty == letter.dirty {
                        entry.dirty = 0;
                    }
                    if entry.gone {
                        entry.object = None;
                        self.later.retain(|_, later| later.text != FULL);
                    }
                }
            }
            // Somebody else has written it since: the list brings that version, and the plan is made anew.
            (Some(409), _) if reply.rev > base => {
                self.out.remove(&id);
                if known.is_none_or(|entry| entry.rev < reply.rev) {
                    self.awaited.insert(id, reply.rev);
                }
            }
            // The server knows less than before, as after an older copy of its data was put back.
            (Some(409), _) => self.start_over(),
            (Some(413), _) if reply.full.as_deref() == Some("entries") => {
                self.put_off(&id, 300, TOO_MANY.into());
            }
            (Some(413), _) => self.put_off(&id, 300, FULL.into()),
            (Some(error), _) => {
                self.put_off(&id, 300, format!("服务器不收这个文件（{error}）"));
            }
        }
    }

    /// A file that vanished while the same content turned up under another name was renamed or moved.
    pub fn follow_renames(&mut self) {
        let saved = &self.saved;
        let new = saved.disk.iter().filter(|(id, local)| {
            local.hash.is_some()
                && local.stamp.size > 0
                && saved.file(id).is_none()
                && saved.folder(&local.folder).is_some()
        });
        let new: Vec<(String, Local)> = match self.vanished.is_empty() {
            true => return,
            false => new.map(|(id, local)| (id.clone(), local.clone())).collect(),
        };
        for (id, local) in new {
            let hash = local.hash.as_ref();
            let mut old = self.vanished.keys().filter(|old| {
                let file = self.saved.file(old).map(|(file, _)| file);
                let place = file.and_then(|file| self.saved.place(&file.folder, &file.path));
                file.is_some_and(|file| Some(&file.hash) == hash)
                    && self.saved.base.get(*old) == hash
                    && !self.saved.disk.contains_key(*old)
                    && !self.awaited.contains_key(*old)
                    && place.is_some_and(|place| !place.exists())
            });
            let Some(old) = old.next().cloned() else {
                continue;
            };
            let file = File {
                folder: local.folder,
                path: local.path,
                by: self.saved.machine.clone(),
                ..self.saved.file(&old).unwrap().0.clone()
            };
            self.out.insert(id, file);
            self.saved.change(&old, |entry| entry.gone = true);
            self.saved.base.remove(&old);
            self.vanished.remove(&old);
        }
    }

    /// Gets a new version of a file ready for the server.
    pub fn prepare(&mut self, id: &str) {
        let local = &self.saved.disk[id];
        let hash = local.hash.clone().unwrap();
        let out = self.out.get(id);
        if out.is_some_and(|file| file.hash == hash && file.path == local.path) {
            return;
        }
        let Some(part) = model::part_size(local.stamp.size) else {
            self.put_off(id, 3600, "文件太大了，不能超过 64 GB".into());
            return;
        };
        let file = File {
            folder: local.folder.clone(),
            path: local.path.clone(),
            size: local.stamp.size,
            time: local.stamp.millis(),
            added: now(),
            hash,
            part,
            by: self.saved.machine.clone(),
            locked: local.locked,
        };
        self.out.insert(id.to_owned(), file);
        if !self.hushed.remove(id) {
            self.announce.insert(id.to_owned());
        }
    }

    /// Has content carried up that the server lacks. What another computer sent is left to it for a while.
    pub fn offer_content(&mut self, login: &Credentials) {
        let mut needed: BTreeMap<String, String> = BTreeMap::new();
        let mut lacking = HashMap::new();
        for (id, file, object) in self.saved.files() {
            let Some(object) = object.filter(|object| !object.complete()) else {
                continue;
            };
            if self.saved.hash_here(id) != Some(&file.hash) {
                continue;
            }
            let since = self.lacking.get(&object.id).copied();
            let since = since.unwrap_or_else(Instant::now);
            lacking.insert(object.id.clone(), since);
            if file.by == self.saved.machine || since.elapsed() > Duration::from_secs(900) {
                needed
                    .entry(object.id.clone())
                    .or_insert_with(|| id.clone());
            }
        }
        self.lacking = lacking;
        self.jobs
            .retain(|key, job| !job.up || needed.contains_key(key));
        for id in needed.values() {
            self.start_job(login, id, true);
        }
    }

    /// Says so when everything that was put in here is on the server.
    pub fn announce_ready(&mut self) {
        let saved = &self.saved;
        let (mut left, mut ready) = (BTreeSet::new(), Vec::new());
        for id in std::mem::take(&mut self.announce) {
            match saved.file(&id) {
                Some((file, object)) if saved.hash_here(&id) == Some(&file.hash) => {
                    if object.is_none_or(Object::complete) {
                        ready.push(id);
                    } else {
                        left.insert(id);
                    }
                }
                _ if saved.disk.contains_key(&id) => {
                    left.insert(id);
                }
                _ => {}
            }
        }
        self.announce = left;
        self.announced.extend(ready);
        if !self.announce.is_empty() || !self.copies.is_empty() {
            return;
        }
        let ready = std::mem::take(&mut self.announced);
        let files = ready.iter().filter_map(|id| saved.file(id));
        let files: Vec<&File> = files.map(|(file, _)| file).collect();
        let Some(file) = files.first() else {
            return;
        };
        let what = match files.len() {
            1 => format!("{} 放好了，", last(&file.path)),
            many => format!("{many} 个文件放好了，"),
        };
        let auto = |file: &&File| saved.folder(&file.folder).is_some_and(|folder| folder.auto);
        let how = if self.others.is_empty() {
            "在另一台电脑上打开“文件同步”就能收到。"
        } else if files.iter().all(auto) {
            "另一台电脑会自动收到。"
        } else {
            "另一台电脑点一下就能下载。"
        };
        let locked = if files.iter().any(|file| file.locked) {
            "注意：里面有公司加密过的文件，没装加密软件的电脑打不开。"
        } else {
            ""
        };
        self.say(what + how + locked);
    }

    /// Takes in one item of a listing.
    pub fn hear(&mut self, login: &Credentials, item: Item) {
        let Item {
            id,
            rev,
            gone,
            envelope,
            object,
        } = item;
        let record = model::unseal(&login.key, &login.vault, &id, &envelope);
        let record = record.unwrap_or(Record::Unknown);
        if self.awaited.get(&id).is_some_and(|awaited| rev >= *awaited) {
            self.awaited.remove(&id);
        }
        let Saved { entries, base, .. } = &mut self.saved;
        if let Some(entry) = entries.get_mut(&id) {
            if rev < entry.rev {
                // Old news, unless the server has gone back to an older copy of its data. What is known here is
                // newer then and goes on top of that.
                if self.relist.is_none() {
                    return;
                }
                let agreed = base.get(&id);
                match &entry.record {
                    Record::File(file) if !entry.gone => match &record {
                        _ if agreed != Some(&file.hash) => {}
                        Record::File(old) if !gone => {
                            base.insert(id.clone(), old.hash.clone());
                        }
                        _ => {
                            base.remove(&id);
                        }
                    },
                    Record::File(_) | Record::Folder(_) => {
                        (entry.rev, entry.object) = (rev, None);
                        entry.dirty += 1;
                        return;
                    }
                    _ => {}
                }
            }
            // What was changed here meanwhile goes on top, but a file that has a new version is not deleted for it.
            let stays = match (&entry.record, &record) {
                _ if rev == entry.rev => true,
                (Record::File(mine), Record::File(theirs)) => !gone && mine.hash == theirs.hash,
                (mine, theirs) => mine != theirs || entry.gone != gone,
            };
            if entry.dirty > 0 && stays {
                (entry.rev, entry.object) = (rev, object);
                return;
            }
        }
        match &record {
            // Written by this computer: that was its content then.
            Record::File(file) if !gone && file.by == self.saved.machine => {
                self.saved.base.insert(id.clone(), file.hash.clone());
            }
            // The disk has to follow.
            Record::Folder(_) => self.rescan = Some(Instant::now()),
            _ => {}
        }
        let entry = Entry {
            rev,
            gone,
            record,
            object,
            dirty: 0,
        };
        self.saved.entries.insert(id, entry);
    }

    /// After the whole list was read again: what is not in it is unknown to the server, which is not the same as
    /// deleted. Files that are still here are sent again.
    pub fn drop_unseen(&mut self, seen: &HashSet<String>) {
        let saved = &mut self.saved;
        let known = saved.entries.iter();
        let unseen = known.filter(|(id, entry)| entry.rev > 0 && !seen.contains(*id));
        let unseen: Vec<_> = unseen.map(|(id, _)| id.clone()).collect();
        for id in unseen {
            if saved.folder(&id).is_some() {
                saved.change(&id, |entry| entry.rev = 0);
            } else {
                saved.entries.remove(&id);
                saved.base.remove(&id);
            }
        }
        self.awaited.clear();
    }

    /// The other computers, as far as they have been seen lately.
    pub fn meet_others(&mut self) {
        let recent = now() - 30 * 86_400_000;
        let mine = self.login.as_ref();
        let mine = mine.map(|login| model::machine_id(&login.key, &self.saved.machine));
        let alive = self.saved.entries.iter().filter(|(_, entry)| !entry.gone);
        let machines = alive.filter_map(|(id, entry)| match &entry.record {
            Record::Machine(machine) if Some(id) != mine.as_ref() => Some((id, machine)),
            _ => None,
        });
        let recent = machines.filter(|(_, machine)| machine.seen > recent);
        let others = recent.map(|(id, machine)| Other {
            id: id.clone(),
            name: machine.name.clone(),
            seen: machine.seen,
            has: model::marks(&machine.has),
        });
        self.others = others.collect();
    }

    /// What to do about one file. None when that cannot be said yet.
    pub fn judge(&self, id: &str, now: Instant) -> Option<Step> {
        let waiting = self.later.get(id).is_some_and(|later| later.at > now);
        if waiting || self.awaited.contains_key(id) {
            return None;
        }
        let local = self.saved.disk.get(id);
        if local.is_some_and(|local| local.hash.is_none()) {
            return None;
        }
        let entry = self.saved.entries.get(id);
        let file = match entry {
            Some(entry) => Some(entry.file()?),
            None => None,
        };
        let folder = file.map(|file| &file.folder);
        let folder = folder.or(local.map(|local| &local.folder))?;
        let folder = self.saved.entries.get(folder)?;
        let auto = folder.folder()?.auto;
        let remote = match (entry, file) {
            (Some(entry), Some(file)) if !entry.gone && !folder.gone => Remote::Has(&file.hash),
            (None, _) if !folder.gone => Remote::Unknown,
            _ => Remote::Deleted,
        };
        let base = self.saved.base.get(id).filter(|_| entry.is_some());
        let step = model::step(
            local.and_then(|local| local.hash.as_deref()),
            base.map(String::as_str),
            remote,
            auto,
            self.saved.wanted.contains(id),
        );
        // What the others never had of a deleted folder stays; the folder is then shared anew, see `arrange`.
        (step != Step::Send || !folder.gone).then_some(step)
    }

    /// Starts carrying a file's content, or leaves it be when that is under way.
    pub fn start_job(&mut self, login: &Credentials, id: &str, up: bool) {
        let Some((file, object)) = self.saved.file(id) else {
            return;
        };
        let content = Content::of(&login.key, &login.vault, file);
        let have = object.map_or(0, |object| object.have);
        let key = match &content {
            Some(content) if up => content.id.clone(),
            _ => id.to_owned(),
        };
        let current = self.jobs.get_mut(&key);
        let parts = content.as_ref().map_or(0, |content| content.parts);
        if let Some(job) = current.filter(|job| job.up == up && job.file.hash == file.hash) {
            if !up && have >= parts {
                job.absent.clear();
                job.ask = None;
            }
            return;
        }
        let partial = self.saved.partial.get(id).filter(|_| !up);
        let done = partial.filter(|partial| partial.hash == file.hash);
        let done = done.map_or_else(BTreeSet::new, |partial| partial.done.clone());
        let now = Instant::now();
        // What the server has of an upload it has to be asked: a listing may be older than the last parts, above all
        // after a restart. Of what is in one piece the next listing tells when it is there.
        let coming = !up && have < parts;
        let unsure = parts > 1 && (up || coming);
        self.serial += 1;
        let job = Job {
            serial: self.serial,
            up,
            id: id.to_owned(),
            file: file.clone(),
            content,
            parts,
            todo: (0..parts).filter(|n| !done.contains(n)).collect(),
            flying: BTreeSet::new(),
            done,
            absent: (0..parts).filter(|_| coming && !unsure).collect(),
            ask: unsure.then_some(now),
            again: now,
            tries: 0,
            problem: None,
        };
        self.jobs.insert(key, job);
    }

    /// Stops a download. What has come of it stays for the case that it goes on later.
    pub fn stop_download(&mut self, id: &str) {
        if self.jobs.get(id).is_some_and(|job| !job.up) {
            let job = self.jobs.remove(id).unwrap();
            let (hash, done) = (job.file.hash, job.done);
            self.saved
                .partial
                .insert(id.to_owned(), Partial { hash, done });
        }
    }

    /// Bytes a second lately, up or down.
    pub fn speed(&self, up: bool) -> u64 {
        let window = Duration::from_secs(20);
        let recent = self.traffic.iter().filter(|(at, ..)| at.elapsed() < window);
        let bytes = recent.filter(|item| item.1 == up).map(|item| item.2);
        bytes.sum::<u64>() / window.as_secs()
    }

    pub fn moved(&mut self, up: bool, bytes: u64) {
        self.traffic.push_back((Instant::now(), up, bytes));
        while self.traffic.len() > 400 {
            self.traffic.pop_front();
        }
    }
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// The name of an unfinished download.
pub fn temp_name(id: &str, hash: &str) -> String {
    format!("{id}-{}.part", &hash[..8])
}

pub fn work_place(root: &Path, name: &str) -> PathBuf {
    root.join(disk::WORK).join(name)
}
