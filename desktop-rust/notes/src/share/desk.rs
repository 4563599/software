//! What the window shows and what can be done in it.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::disk::{self, reason, Stamp};
use super::engine::Engine;
use super::model::{self, last, passing, same, valid_name, File, Record};
use super::state::*;

/// More at once is better sent as one archive: every file costs a request or two.
const MOST_AT_ONCE: usize = 5_000;
const MOST_ROWS: usize = 500;
const FOLDER_GONE: &str = "这个文件夹已经不在了";

/// What to do with a file whose name is taken in the folder.
#[derive(Clone, Copy, PartialEq)]
pub enum Taken {
    Ask,
    Replace,
    Both,
}

/// How a file stands on this computer, the most pressing last: a folder within a folder shows the last of its files.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Here {
    Have,
    Get,
    Newer,
    Check,
    Down,
    Up,
    Copy,
    Fail,
}

impl Here {
    fn name(self) -> &'static str {
        match self {
            Self::Have => "have",
            Self::Get => "get",
            Self::Newer => "newer",
            Self::Check => "check",
            Self::Down => "down",
            Self::Up => "up",
            Self::Copy => "copy",
            Self::Fail => "fail",
        }
    }
}

/// A line of the window's table, for a file or for a folder within the folder.
struct Row {
    /// A file's id, or the folder's name with a '/' at the end.
    key: String,
    name: String,
    files: usize,
    size: u64,
    /// Bytes that are where they should be, while something is on its way.
    ready: u64,
    added: i64,
    here: Here,
    /// Nothing of it has been carried yet.
    waiting: bool,
    text: String,
    there: usize,
    sent: bool,
    fresh: bool,
    locked: bool,
}

impl Row {
    fn join(&mut self, other: Row) {
        self.files += other.files;
        self.size += other.size;
        self.ready += other.ready;
        self.added = self.added.max(other.added);
        self.waiting &= other.waiting;
        if other.here > self.here {
            (self.here, self.text) = (other.here, other.text);
        }
        self.there = self.there.min(other.there);
        self.sent &= other.sent;
        self.fresh |= other.fresh;
        self.locked |= other.locked;
    }

    fn json(&self, others: usize) -> Value {
        let there = match self.there {
            _ if others == 0 => "nobody",
            0 if !self.sent => "wait",
            0 => "none",
            some if some < others => "some",
            _ => "have",
        };
        let moving = matches!(self.here, Here::Up | Here::Down | Here::Copy) && !self.waiting;
        let percent = moving.then(|| self.ready * 100 / self.size.max(1));
        json!({"key": self.key, "name": self.name, "files": self.files, "size": self.size,
            "added": self.added, "here": self.here.name(), "percent": percent, "text": self.text,
            "there": there, "locked": self.locked})
    }
}

impl Engine {
    /// The window was opened on this computer: from now on the folders have a place here.
    pub fn open(&self) -> Result<(), String> {
        let mut state = self.lock();
        state.hurry = true;
        self.wake.notify_all();
        if state.saved.root.is_some() {
            return Ok(());
        }
        let root = self.options.root.clone();
        let made = fs::create_dir_all(&root);
        made.map_err(|error| format!("建不了文件夹 {}：{}", root.display(), reason(&error)))?;
        state.saved.root = Some(root);
        (state.looked, state.rescan) = (false, Some(Instant::now()));
        self.changed(&mut state);
        Ok(())
    }

    /// Moves the folders to another place, or finds them there when somebody has moved them already.
    pub fn move_root(&self, chosen: &Path) -> Result<(), String> {
        let ours = |folder: &Path| folder.join(disk::WORK).is_dir();
        let empty = |folder: &Path| {
            let items = fs::read_dir(folder);
            items.map_or(!folder.exists(), |mut items| items.next().is_none())
        };
        if !chosen.is_absolute() || chosen.to_string_lossy().starts_with(r"\\") {
            return Err("请选择这台电脑硬盘上的文件夹".into());
        }
        // Everything that lies in the root is shared, so a folder with other things in it only gets a new one inside.
        let root = if ours(chosen) || empty(chosen) {
            chosen.to_owned()
        } else {
            chosen.join("文件同步")
        };
        let mut state = self.lock();
        let old = state.saved.root.clone().unwrap_or_default();
        if root == old && root.is_dir() {
            return Ok(());
        }
        if root.starts_with(&old) && old.is_dir() {
            return Err("不能放到同步文件夹自己里面".into());
        }
        if old.is_dir() {
            if !empty(&root) {
                return Err(format!(
                    "{} 里已经有文件了，请选一个空的文件夹",
                    root.display()
                ));
            }
            let above = root.parent().map_or(Ok(()), fs::create_dir_all);
            let _ = fs::remove_dir(&root);
            let moved = above.and_then(|()| {
                // A part may just be read or written.
                let mut tries = 0;
                loop {
                    match fs::rename(&old, &root) {
                        Err(error) if tries < 20 && error.raw_os_error() != Some(17) => tries += 1,
                        result => return result,
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            });
            moved.map_err(|error| match error.raw_os_error() {
                Some(17) => format!(
                    "新位置在另一个盘上。请先在资源管理器里把 {} 整个移过去，再回到这里选它。",
                    old.display()
                ),
                _ => "有文件正在使用，关掉以后再换位置".to_owned(),
            })?;
        } else {
            let made = fs::create_dir_all(&root);
            made.map_err(|error| format!("建不了文件夹 {}：{}", root.display(), reason(&error)))?;
        }
        state.saved.root = Some(root);
        (state.looked, state.rescan) = (false, Some(Instant::now()));
        state.broken = None;
        state.epoch += 1;
        self.changed(&mut state);
        Ok(())
    }

    /// Copies files and whole folders into a shared folder. Answers with the names that are taken there, when it is
    /// to ask first; otherwise the copying goes on by itself.
    pub fn add(
        self: &Arc<Self>,
        folder: &str,
        paths: &[PathBuf],
        taken: Taken,
    ) -> Result<Value, String> {
        let (root, place, login) = {
            let mut state = self.lock();
            if let Some(broken) = &state.broken {
                return Err(broken.clone());
            }
            let known = state.saved.folder(folder).is_some();
            let place = state.saved.place(folder, "").filter(|_| known);
            let place = place.ok_or(FOLDER_GONE)?;
            let root = state.saved.root.clone().ok_or(FOLDER_GONE)?;
            let login = state.login.clone().ok_or("请先登录随手记")?;
            state.saved.last = folder.to_owned();
            (root, place, login)
        };
        let mut files = Vec::new();
        let mut left_out = None;
        for path in paths {
            let name = path.file_name().and_then(|name| name.to_str());
            let name = name.filter(|name| valid_name(name));
            let name = name.ok_or_else(|| format!("“{}”的名字用不了", path.display()))?;
            if root.starts_with(path) {
                return Err("不能把同步文件夹放进它自己里面".into());
            }
            if path.parent().is_some_and(|parent| parent.join("") == place) {
                left_out = Some(format!("“{name}”本来就在这个文件夹里"));
                continue;
            }
            let failed = |error: io::Error| match error.kind() {
                io::ErrorKind::FileTooLarge => too_many(),
                _ => format!("“{name}”打不开：{}", reason(&error)),
            };
            if fs::metadata(path).map_err(failed)?.is_dir() {
                for found in disk::walk(path).map_err(failed)? {
                    let source = path.join(&found.path);
                    files.push((source, format!("{name}/{}", found.path), found.stamp.size));
                }
            } else if passing(name) {
                left_out = Some(format!("“{name}”是临时文件，不会同步"));
            } else {
                let size = Stamp::at(path).map_or(0, |stamp| stamp.size);
                files.push((path.clone(), name.to_owned(), size));
            }
            if files.len() > MOST_AT_ONCE {
                return Err(too_many());
            }
        }
        if files.is_empty() {
            return Err(left_out.unwrap_or("里面没有文件".into()));
        }
        let size: u64 = files.iter().map(|(.., size)| size).sum();
        if disk::free_space(&root).is_some_and(|free| free < size + 100_000_000) {
            return Err("这台电脑的磁盘空间不够".into());
        }

        let mut guard = self.lock();
        let state = &mut *guard;
        if taken == Taken::Ask {
            let saved = &state.saved;
            let known =
                |path: &str| saved.has(&model::file_id(&login.key, folder, path), folder, path);
            let names = files.iter().map(|(_, path, _)| path.as_str());
            let names: Vec<&str> = names.filter(|path| known(path)).collect();
            if !names.is_empty() {
                let some: Vec<&str> = names.iter().take(3).map(|path| last(path)).collect();
                return Ok(json!({"taken": some, "count": names.len()}));
            }
        }
        let count = files.len();
        let items: Vec<(u64, PathBuf, String)> = files
            .into_iter()
            .map(|(source, path, size)| {
                state.serial += 1;
                let copy = Copy {
                    folder: folder.to_owned(),
                    path: path.clone(),
                    size,
                    done: 0,
                };
                state.copies.insert(state.serial, copy);
                (state.serial, source, path)
            })
            .collect();
        self.changed(state);
        drop(guard);
        let (engine, folder) = (self.clone(), folder.to_owned());
        let copying = move || engine.copy_in(&root, &folder, items, taken == Taken::Both);
        std::thread::spawn(copying);
        Ok(json!({"added": count}))
    }

    fn copy_in(&self, root: &Path, folder: &str, items: Vec<(u64, PathBuf, String)>, both: bool) {
        let mut failed = Vec::new();
        for (n, source, path) in items {
            if !self.lock().copies.contains_key(&n) {
                continue;
            }
            let temp = work_place(root, &format!("copy-{n}.part"));
            let copied = disk::copy(&source, &temp, |size| {
                let mut state = self.lock();
                let copy = state.copies.get_mut(&n);
                copy.ok_or(io::ErrorKind::Interrupted)?.done += size;
                self.shown(&mut state);
                Ok(())
            });
            let result = copied.and_then(|(hash, locked)| {
                let put = self.put_in(folder, &path, &temp, hash, locked, both);
                if put.is_err() {
                    let _ = fs::remove_file(&temp);
                }
                put
            });
            let mut state = self.lock();
            // Taken away in the window meanwhile, it is not missed.
            let missed = state.copies.remove(&n).is_some();
            if let Some(error) = result.err().filter(|_| missed) {
                failed.push(format!("“{}”没有放进来：{}", last(&path), reason(&error)));
            }
            self.changed(&mut state);
        }
        if let Some(first) = failed.first() {
            let more = match failed.len() {
                1 => String::new(),
                many => format!("（一共 {many} 个没有放进来）"),
            };
            let mut state = self.lock();
            state.say(format!("{first}{more}"));
            self.changed(&mut state);
        }
    }

    fn put_in(
        &self,
        folder: &str,
        path: &str,
        temp: &Path,
        hash: String,
        locked: bool,
        both: bool,
    ) -> io::Result<()> {
        let mut guard = self.lock();
        let state = &mut *guard;
        let login = state.login.clone().ok_or(io::ErrorKind::NotConnected)?;
        let saved = &mut state.saved;
        let mut path = path.to_owned();
        let mut id = model::file_id(&login.key, folder, &path);
        if both && saved.has(&id, folder, &path) {
            (id, path) = saved.free_copy(&login, folder, &path);
        }
        let target = saved.place(folder, &path).ok_or(io::ErrorKind::NotFound)?;
        let stamp = disk::place(temp, &target)?;
        // The next version of the file the others have, not a second file of the same name.
        if let Some(hash) = saved.file(&id).map(|(file, _)| file.hash.clone()) {
            saved.base.insert(id.clone(), hash);
        }
        let local = Local {
            folder: folder.to_owned(),
            path,
            stamp,
            hash: Some(hash),
            locked,
        };
        saved.disk.insert(id.clone(), local);
        saved.forget(&id);
        state.unread.remove(&id);
        state.later.remove(&id);
        state.announce.insert(id);
        state.epoch += 1;
        Ok(())
    }

    /// The files behind some rows of a folder.
    fn pick(state: &State, folder: &str, keys: &[String]) -> Vec<String> {
        let files = state.saved.files();
        let files = files.map(|(id, file, _)| (id, &file.folder, &file.path));
        let disk = state.saved.disk.iter();
        let disk = disk.map(|(id, local)| (id, &local.folder, &local.path));
        let within = |path: &str| {
            let path = path.to_lowercase();
            let folders = keys.iter().filter(|key| key.ends_with('/'));
            folders
                .map(|key| key.to_lowercase())
                .any(|key| path.starts_with(&key))
        };
        let of_folder = files.chain(disk).filter(|(_, of, _)| *of == folder);
        let picked = of_folder.filter(|(id, _, path)| keys.contains(id) || within(path));
        let picked: HashSet<String> = picked.map(|(id, ..)| id.clone()).collect();
        picked.into_iter().collect()
    }

    /// Has files brought here: those of some rows, or whatever of the folder is not here yet.
    pub fn fetch(&self, folder: &str, keys: &[String]) {
        let mut guard = self.lock();
        let state = &mut *guard;
        let saved = &state.saved;
        let mut ids = Self::pick(state, folder, keys);
        if keys.is_empty() {
            let files = saved.files().filter(|(_, file, _)| file.folder == folder);
            ids = files.map(|(id, ..)| id.clone()).collect();
            // What somebody removed here on purpose is only brought back by itself.
            ids.retain(|id| saved.disk.contains_key(id) || !saved.base.contains_key(id));
        }
        ids.retain(|id| {
            let file = saved.file(id).map(|(file, _)| file.hash.as_str());
            file.is_some() && saved.hash_here(id) != file
        });
        for id in &ids {
            state.later.remove(id);
        }
        state.saved.wanted.extend(ids);
        (state.save_at, state.hurry) = (None, true);
        self.changed(state);
    }

    /// Deletes files here, or on all computers. Whatever is deleted goes to the recycle bins.
    pub fn delete(&self, folder: &str, keys: &[String], everywhere: bool) -> Result<(), String> {
        let mut problem = None;
        for key in keys {
            // Still being copied in: that stops, and nothing of it stays.
            if let Some(n) = key.strip_prefix("copy-").and_then(|n| n.parse().ok()) {
                let mut state = self.lock();
                state.copies.remove(&n);
                self.changed(&mut state);
                continue;
            }
            let (ids, place) = {
                let state = self.lock();
                let ids = Self::pick(&state, folder, std::slice::from_ref(key));
                // A folder goes as a whole.
                let place = match key.strip_suffix('/') {
                    Some(path) if model::valid_path(path) => state.saved.place(folder, path),
                    _ => state.saved.place_of(key),
                };
                (ids, place)
            };
            if let Some(place) = place.filter(|place| place.exists()) {
                if let Err(error) = self.options.bin.take(&place) {
                    let name = place.file_name().unwrap_or_default().to_string_lossy();
                    problem = Some(format!("“{name}”没有删掉：{}", reason(&error)));
                    continue;
                }
            }
            let mut guard = self.lock();
            let state = &mut *guard;
            for id in ids {
                state.remove_here(&id, everywhere);
            }
            state.epoch += 1;
            state.save_at = None;
            self.changed(state);
        }
        problem.map_or(Ok(()), Err)
    }

    pub fn make_folder(&self, name: Option<&str>) -> Result<String, String> {
        let mut guard = self.lock();
        let state = &mut *guard;
        let login = state.login.clone().filter(|_| state.saved.listed);
        let login = login.ok_or("连上服务器以后才能新建文件夹")?;
        let taken = |name: &str| {
            let folders = state.saved.folders();
            let known = folders.iter().any(|(_, folder)| same(&folder.name, name));
            known || state.saved.has_dir(name)
        };
        let name = match name {
            Some(name) => checked(name, taken)?,
            None => {
                let more = (2..).map(|n| format!("新文件夹 {n}"));
                let mut names = ["新文件夹".to_owned()].into_iter().chain(more);
                names.find(|name| !taken(name)).unwrap()
            }
        };
        let id = state.saved.add_folder(&login, &name, true);
        (state.rescan, state.save_at) = (Some(Instant::now()), None);
        self.changed(state);
        Ok(id)
    }

    pub fn change_folder(
        &self,
        id: &str,
        name: Option<&str>,
        auto: Option<bool>,
    ) -> Result<(), String> {
        let mut guard = self.lock();
        let state = &mut *guard;
        let saved = &mut state.saved;
        let mut folder = saved.folder(id).cloned().ok_or(FOLDER_GONE)?;
        if let Some(name) = name {
            let taken = |name: &str| {
                let folders = saved.folders();
                let mut others = folders.iter().filter(|(other, _)| *other != id);
                others.any(|(_, folder)| same(&folder.name, name))
            };
            folder.name = checked(name, taken)?;
            state.rescan = Some(Instant::now());
        }
        if let Some(auto) = auto {
            folder.auto = auto;
            if auto {
                // Everything comes, even what was removed here before.
                let files = saved.files().filter(|(_, file, _)| file.folder == id);
                let missing = files.filter(|(file, ..)| !saved.disk.contains_key(*file));
                let missing: Vec<String> = missing.map(|(file, ..)| file.clone()).collect();
                for file in missing {
                    saved.base.remove(&file);
                }
            }
        }
        if saved.folder(id) != Some(&folder) {
            saved.write(id, Record::Folder(folder));
        }
        state.save_at = None;
        self.changed(state);
        Ok(())
    }

    /// Deletes a folder with everything in it, on all computers.
    pub fn delete_folder(&self, id: &str) -> Result<(), String> {
        let place = {
            let state = self.lock();
            state.saved.folder(id).ok_or(FOLDER_GONE)?;
            state.saved.place(id, "")
        };
        if let Some(place) = place.filter(|place| place.is_dir()) {
            // Without the '/' at the end.
            let place: PathBuf = place.components().collect();
            let taken = self.options.bin.take(&place);
            taken.map_err(|error| format!("没有删掉：{}", reason(&error)))?;
        }
        let mut guard = self.lock();
        let state = &mut *guard;
        let files = state.saved.files().filter(|(_, file, _)| file.folder == id);
        let files: Vec<String> = files.map(|(file, ..)| file.clone()).collect();
        for file in files {
            state.remove_here(&file, true);
        }
        state.saved.disk.retain(|_, local| local.folder != id);
        state.saved.dirs.remove(id);
        state.saved.change(id, |entry| entry.gone = true);
        state.epoch += 1;
        state.save_at = None;
        self.changed(state);
        Ok(())
    }

    /// Copies a file to somewhere else on this computer.
    pub fn save_as(&self, id: &str, target: &Path) -> Result<(), String> {
        let found = self.lock().saved.unchanged(id);
        let (place, _) = found.map_err(|error| reason(&error))?;
        if !target.is_absolute() || place == target {
            return Err("请换一个位置".into());
        }
        let copied = disk::copy(&place, target, |_| Ok(()));
        copied.map(|_| ()).map_err(|error| reason(&error))
    }

    // ---- What there is to see ----------------------------------------------------------------------------------

    /// The folders and the files of one of them.
    pub fn view(&self, folder: Option<&str>) -> Value {
        let state = self.lock();
        let saved = &state.saved;
        let folders = saved.folders();
        let open = folder.filter(|id| saved.folder(id).is_some());
        let first = folders.first().map(|(id, _)| id.as_str());
        let open = open.or(saved.folder(&saved.last).map(|_| saved.last.as_str()));
        let open = open.or(first).unwrap_or("");

        // Files by folder; those the server does not know yet are only on the disk.
        let mut rows: BTreeMap<&str, Vec<(&str, Row)>> = BTreeMap::new();
        for (id, file, object) in saved.files() {
            let row = state.row(id, Some((file, object)), file.folder == open);
            rows.entry(&file.folder)
                .or_default()
                .push((&file.path, row));
        }
        for (id, local) in &saved.disk {
            if saved.file(id).is_none() && !state.going(id) {
                let row = state.row(id, None, local.folder == open);
                rows.entry(&local.folder)
                    .or_default()
                    .push((&local.path, row));
            }
        }
        for (n, copy) in &state.copies {
            let row = Row {
                key: format!("copy-{n}"),
                size: copy.size,
                ready: copy.done,
                here: Here::Copy,
                waiting: copy.done == 0,
                ..Row::new(&copy.path, now())
            };
            rows.entry(&copy.folder)
                .or_default()
                .push((&copy.path, row));
        }
        let list = folders.iter().map(|(id, folder)| {
            let rows = rows.get(id.as_str()).map_or(&[][..], Vec::as_slice);
            let fresh = rows.iter().filter(|(_, row)| row.fresh).count();
            json!({"id": id, "name": folder.name, "auto": folder.auto, "files": rows.len(),
                "fresh": fresh})
        });
        let list: Vec<Value> = list.collect();
        let fresh: usize = rows.values().flatten().filter(|(_, row)| row.fresh).count();
        let table = table(rows.remove(open).unwrap_or_default());
        let others = state.others.len();
        let more = table.len().saturating_sub(MOST_ROWS);
        let table = table.iter().take(MOST_ROWS);
        let table: Vec<Value> = table.map(|row| row.json(others)).collect();
        let (status, text) = match (&state.broken, &state.trouble) {
            (Some(broken), _) => ("broken", broken.clone()),
            (None, Some(trouble)) => ("trouble", trouble.text()),
            _ if !saved.listed => ("loading", "正在连接服务器…".to_owned()),
            _ => ("ok", String::new()),
        };
        let place = saved.place(open, "");
        let place: Option<PathBuf> = place.map(|place| place.components().collect());
        let machines = state.others.iter();
        let machines = machines.map(|other| json!({"name": other.name, "seen": other.seen}));
        let machines: Vec<Value> = machines.collect();
        json!({
            "version": state.version, "opened": saved.root.is_some(), "status": status, "text": text,
            "root": saved.root, "folder": open, "place": place, "folders": list, "rows": table,
            "more": more, "fresh": fresh, "others": machines, "loose": state.loose,
            "used": state.used, "limit": state.limit, "note": state.note.1, "notes": state.note.0,
            "up": state.progress(true), "down": state.progress(false),
        })
    }

    /// The few things the button for the window shows.
    pub fn summary(&self) -> Value {
        let state = self.lock();
        let ids = state.saved.files().map(|(id, file, object)| {
            let row = state.row(id, Some((file, object)), false);
            usize::from(row.fresh)
        });
        json!({"fresh": ids.sum::<usize>(), "up": state.progress(true)["percent"],
            "down": state.progress(false)["percent"], "opened": state.saved.root.is_some()})
    }
}

fn too_many() -> String {
    format!("一次最多放 {MOST_AT_ONCE} 个文件，请先打成一个压缩包再放进来")
}

/// A new name for a folder, or what is wrong with it.
fn checked(name: &str, taken: impl Fn(&str) -> bool) -> Result<String, String> {
    let name = name.trim();
    if !valid_name(name) || same(name, disk::WORK) || name.chars().count() > 60 {
        return Err(r#"这个名字不能用：不能是空的，也不能有 \ / : * ? " < > |"#.into());
    }
    if taken(name) {
        return Err(format!("已经有“{name}”这个文件夹了"));
    }
    Ok(name.to_owned())
}

/// One row for each file, and one for each folder with whatever is in it, the newest first.
fn table(files: Vec<(&str, Row)>) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut folders: BTreeMap<String, Row> = BTreeMap::new();
    for (path, mut row) in files {
        let Some((folder, _)) = path.split_once('/') else {
            rows.push(row);
            continue;
        };
        (row.key, row.name) = (format!("{folder}/"), folder.to_owned());
        match folders.get_mut(&folder.to_lowercase()) {
            Some(known) => known.join(row),
            None => {
                folders.insert(folder.to_lowercase(), row);
            }
        }
    }
    rows.extend(folders.into_values());
    rows.sort_by(|a, b| b.added.cmp(&a.added).then_with(|| a.name.cmp(&b.name)));
    rows
}

impl Row {
    fn new(path: &str, added: i64) -> Self {
        Self {
            key: String::new(),
            name: last(path).to_owned(),
            files: 1,
            size: 0,
            ready: 0,
            added,
            here: Here::Have,
            waiting: true,
            text: String::new(),
            there: 0,
            sent: false,
            fresh: false,
            locked: false,
        }
    }
}

impl State {
    /// Whether a file was deleted on another computer and is about to go here as well. When that does not work, its row
    /// says why.
    fn going(&self, id: &str) -> bool {
        let gone = self.saved.entries.get(id).is_some_and(|entry| entry.gone);
        let base = self.saved.base.get(id).map(String::as_str);
        let told = self.later.get(id).is_some_and(|it| !it.text.is_empty());
        gone && !told && base.is_some() && self.saved.hash_here(id) == base
    }

    /// How a file stands. `whole`: with what the other computers have, which takes some reckoning.
    fn row(&self, id: &str, known: Option<(&File, Option<&Object>)>, whole: bool) -> Row {
        let local = self.saved.disk.get(id);
        let out = self.out.get(id);
        let file = out.or(known.map(|(file, _)| file));
        let path = file
            .map(|file| &file.path)
            .or(local.map(|local| &local.path));
        let path = path.map_or("", String::as_str);
        let mut row = Row {
            key: id.to_owned(),
            size: local.map_or_else(|| file.map_or(0, |file| file.size), |it| it.stamp.size),
            locked: local.map_or_else(|| file.is_some_and(|file| file.locked), |it| it.locked),
            ..Row::new(path, file.map_or_else(now, |file| file.added))
        };
        let hash = local.and_then(|local| local.hash.as_ref());
        let complete = known.is_some_and(|(_, object)| object.is_none_or(Object::complete));
        let mut job = self.jobs.get(id).filter(|job| !job.up);
        match (local, known) {
            (Some(_), _) if hash.is_none() => row.here = Here::Check,
            (Some(_), Some((file, object))) if hash == Some(&file.hash) => {
                row.sent = complete;
                let mine = file.by == self.saved.machine;
                job = object.and_then(|object| self.jobs.get(&object.id));
                if !complete && (mine || job.is_some()) {
                    row.here = Here::Up;
                }
                if whole {
                    let mark = model::mark(id, &file.hash);
                    let others = self.others.iter();
                    row.there = others.filter(|other| other.has.contains(&mark)).count();
                }
            }
            (Some(_), Some((file, _))) if self.saved.base.get(id) == hash => {
                // An older version is here.
                row.here = if job.is_some() {
                    Here::Down
                } else {
                    Here::Newer
                };
                (row.fresh, row.size, row.sent) = (job.is_none(), file.size, true);
                row.there = self.others.len();
            }
            (Some(_), _) => row.here = Here::Up,
            (None, Some((file, _))) => {
                row.here = if job.is_some() { Here::Down } else { Here::Get };
                let mine = file.by == self.saved.machine;
                row.fresh = job.is_none() && !mine && !self.saved.base.contains_key(id);
                row.sent = true;
                if whole {
                    let mark = model::mark(id, &file.hash);
                    let others = self.others.iter();
                    row.there = others.filter(|other| other.has.contains(&mark)).count();
                }
            }
            (None, None) => {}
        }
        if let Some(job) = job {
            row.waiting = job.done.is_empty() && job.flying.is_empty();
            row.ready = row.size - job.left().min(row.size);
            if !job.absent.is_empty() && job.flying.is_empty() {
                row.text = "等对方传完".into();
            }
        }
        let problem = job.and_then(|job| job.problem.clone());
        let later = self.later.get(id).map(|later| later.text.clone());
        if let Some(problem) = problem.or(later).filter(|text| !text.is_empty()) {
            (row.here, row.text) = (Here::Fail, problem);
        }
        row
    }

    /// All that is on its way in one direction.
    fn progress(&self, up: bool) -> Value {
        let jobs = self
            .jobs
            .values()
            .filter(|job| job.up == up && job.left() > 0);
        let (files, size, left) = jobs.fold((0, 0, 0), |(files, size, left), job| {
            (
                files + 1,
                size + job.file.size,
                left + job.left().min(job.file.size),
            )
        });
        let percent = (files > 0).then(|| (size - left) * 100 / size.max(1));
        json!({"files": files, "left": left, "percent": percent, "speed": self.speed(up)})
    }

    /// After a file was deleted from the disk, or would have been if it was there.
    fn remove_here(&mut self, id: &str, everywhere: bool) {
        let local = self.saved.disk.remove(id);
        self.stop_download(id);
        self.saved.forget(id);
        self.out.remove(id);
        self.later.remove(id);
        self.unread.remove(id);
        self.vanished.remove(id);
        self.announce.remove(id);
        let known = self.saved.file(id);
        // The only copy there is would be of no use to anybody.
        let complete = known.is_some_and(|(_, object)| object.is_none_or(Object::complete));
        let hash = known.map(|(file, _)| file.hash.clone());
        if everywhere || (local.is_some() && !complete) {
            self.saved.base.remove(id);
            self.saved.change(id, |entry| entry.gone = true);
        } else if let Some(hash) = hash {
            self.saved.base.insert(id.to_owned(), hash);
        }
    }
}
