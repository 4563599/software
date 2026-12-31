use crate::desktop::{
    directory, identity, metadata, rename_directory, small_file, validate_parent,
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Error, Read, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

pub const ROOT: &str = "ClaudeHelp.Profiles";
const INDEX: &str = "profiles-v1.json";
const JOURNAL: &str = "pending.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Slot {
    A,
    B,
    C,
    D,
}

impl Slot {
    pub const fn all() -> [Self; 4] {
        [Self::A, Self::B, Self::C, Self::D]
    }
    pub fn label(self) -> &'static str {
        ["A", "B", "C", "D"][self as usize]
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Index {
    pub name: String,
    ids: [String; 4],
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Journal {
    from: Slot,
    to: Slot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Store {
    pub live: PathBuf,
    pub root: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub current: Option<Slot>,
    pub modified: [Option<SystemTime>; 4],
    pub recovery: bool,
    pub managed: bool,
    ids: [String; 4],
}

impl View {
    pub fn same_slots(&self, other: &Self) -> bool {
        self.current == other.current
            && self.ids == other.ids
            && self.managed == other.managed
            && self.recovery == other.recovery
    }
}

pub fn read_index(root: &Path) -> io::Result<Index> {
    Ok(serde_json::from_reader(
        small_file(&root.join(INDEX))?.take(4097),
    )?)
}

fn write_new(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    file.write_all(&serde_json::to_vec(value)?)?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}

impl Store {
    pub fn new(live: PathBuf) -> Self {
        let root = live.with_file_name(ROOT);
        Self { live, root }
    }

    fn name(&self) -> io::Result<&str> {
        self.live
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| Error::other("目录名称无效"))
    }

    fn parked(&self, slot: Slot) -> PathBuf {
        self.root.join(slot.label())
    }

    fn journal(&self) -> io::Result<Option<Journal>> {
        let path = self.root.join(JOURNAL);
        if metadata(&path)?.is_none() {
            return Ok(None);
        }
        let j: Journal = serde_json::from_reader(small_file(&path)?.take(4097))?;
        if j.from == j.to {
            return Err(Error::other("切换记录无效"));
        }
        Ok(Some(j))
    }

    // The live directory keeps its original file ID when renamed. No "current" pointer
    // can disagree with the data, even if a power loss occurs between the two moves.
    pub fn inspect(&self) -> io::Result<View> {
        validate_parent(
            self.live
                .parent()
                .ok_or_else(|| Error::other("无效的父目录"))?,
        )?;
        let live = if directory(&self.live)? {
            Some(identity(&self.live)?)
        } else {
            None
        };
        if !directory(&self.root)? {
            let mut ids = [const { String::new() }; 4];
            ids[0] = live.ok_or_else(|| Error::other("未找到现有资料"))?;
            return Ok(View {
                current: Some(Slot::A),
                managed: false,
                recovery: false,
                ids,
                modified: [stamp(&self.live)?, None, None, None],
            });
        }
        let index = read_index(&self.root)?;
        if index.name != self.name()?
            || index
                .ids
                .iter()
                .enumerate()
                .any(|(i, id)| id.is_empty() || index.ids[..i].contains(id))
        {
            return Err(Error::other("资料索引与客户端目录不匹配"));
        }
        let current = match live {
            Some(id) => Some(
                Slot::all()
                    .into_iter()
                    .find(|s| id == index.ids[*s as usize])
                    .ok_or_else(|| Error::other("客户端目录已被替换，拒绝覆盖"))?,
            ),
            None => None,
        };
        let pending = self.journal()?;
        if current.is_none() && pending.is_none() {
            return Err(Error::other("当前资料缺失，未找到切换记录"));
        }
        if let (Some(j), Some(c)) = (pending, current)
            && c != j.from
            && c != j.to
        {
            return Err(Error::other("切换记录冲突"));
        }
        let mut modified = [None; 4];
        for s in Slot::all() {
            let path = self.parked(s);
            if current == Some(s) {
                if metadata(&path)?.is_some() {
                    return Err(Error::other("存在重复资料目录"));
                }
                modified[s as usize] = stamp(&self.live)?;
            } else {
                if identity(&path)? != index.ids[s as usize] {
                    return Err(Error::other("资料目录身份不符，已停止操作"));
                }
                modified[s as usize] = stamp(&path)?;
            }
        }
        Ok(View {
            current,
            modified,
            ids: index.ids,
            managed: true,
            recovery: pending.is_some(),
        })
    }

    fn initialize(&self, original: &View) -> io::Result<()> {
        let stage = tempfile::Builder::new()
            .prefix("ClaudeHelp.init-")
            .tempdir_in(self.root.parent().unwrap())?;
        let mut ids = original.ids.clone();
        for slot in [Slot::B, Slot::C, Slot::D] {
            let path = stage.path().join(slot.label());
            fs::create_dir(&path)?;
            ids[slot as usize] = identity(&path)?;
        }
        let index = Index {
            name: self.name()?.to_owned(),
            ids,
        };
        write_new(&stage.path().join(INDEX), &index)?;
        let stage_id = identity(stage.path())?;
        rename_directory(stage.path(), &self.root, &stage_id)?;
        let _ = stage.keep();
        Ok(())
    }

    fn lock(&self) -> io::Result<File> {
        // Use a separate lock file so read-only index checks also work on Windows.
        let lock_path = self.root.join("switch.lock");
        if metadata(&lock_path)?.is_some_and(|m| !m.is_file() || m.len() != 0) {
            return Err(Error::other("切换锁异常"));
        }
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)?;
        lock.try_lock()
            .map_err(|_| Error::other("另一个实例正在切换资料"))?;
        Ok(lock)
    }

    pub fn switch(
        &self,
        expected: &View,
        target: Slot,
        closed: impl Fn() -> io::Result<()>,
    ) -> io::Result<()> {
        let from = expected
            .current
            .ok_or_else(|| Error::other("请先恢复上次切换"))?;
        if expected.recovery {
            return Err(Error::other("请先恢复上次切换"));
        }
        if from == target {
            return Ok(());
        }
        closed()?;
        if self.inspect()? != *expected {
            return Err(Error::other("资料状态已改变，请刷新"));
        }
        if !expected.managed {
            self.initialize(expected)?;
        }
        let _lock = self.lock()?;
        let view = self.inspect()?;
        if view.recovery
            || view.current != Some(from)
            || view.ids[from as usize] != expected.ids[from as usize]
            || (expected.managed && view != *expected)
        {
            return Err(Error::other("资料已变化，切换已取消"));
        }
        closed()?;
        write_new(&self.root.join(JOURNAL), &Journal { from, to: target })?;
        let result = (|| {
            rename_directory(&self.live, &self.parked(from), &view.ids[from as usize])?;
            closed()?;
            rename_directory(&self.parked(target), &self.live, &view.ids[target as usize])
        })();
        if let Err(e) = result {
            if self.finish(&closed).is_err() {
                return Err(Error::other(format!(
                    "切换未完成：{e}。请保持 Claude 关闭并检查恢复。"
                )));
            }
            return Err(Error::other(format!("未切换，已保留原资料：{e}")));
        }
        self.finish(&closed)
    }

    pub fn recover(&self, expected: &View, closed: impl Fn() -> io::Result<()>) -> io::Result<()> {
        closed()?;
        if !expected.recovery || self.inspect()? != *expected {
            return Err(Error::other("恢复状态已变化，请刷新"));
        }
        let _lock = self.lock()?;
        if self.inspect()? != *expected {
            return Err(Error::other("恢复状态已变化"));
        }
        self.finish(&closed)
    }

    // A gap is repaired by returning the source directory. A completed move only
    // needs acknowledgement. A newly created or foreign directory is never deleted.
    fn finish(&self, closed: &impl Fn() -> io::Result<()>) -> io::Result<()> {
        let view = self.inspect()?;
        let j = self
            .journal()?
            .ok_or_else(|| Error::other("缺少切换记录"))?;
        if view.current.is_none() {
            closed()?;
            rename_directory(&self.parked(j.from), &self.live, &view.ids[j.from as usize])?;
            if self.inspect()?.current != Some(j.from) {
                return Err(Error::other("恢复未完成"));
            }
        }
        fs::remove_file(self.root.join(JOURNAL))
    }
}

fn stamp(path: &Path) -> io::Result<Option<SystemTime>> {
    // Only check for existence of an entry. Never open or enumerate its contents.
    if fs::read_dir(path)?.next().transpose()?.is_some() {
        Ok(Some(fs::symlink_metadata(path)?.modified()?))
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests;
