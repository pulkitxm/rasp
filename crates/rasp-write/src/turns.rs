use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::Hasher as _;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, PoisonError};

use crate::platform::Identity;

pub(crate) const CLASH: &str =
    "another fix of rasp changed the same lines first, so this one was not saved; run rasp again";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Key {
    Name(PathBuf),
    File(Identity),
}

#[derive(Default)]
struct Turns {
    busy: HashSet<Key>,
    saved: HashMap<Key, Saved>,
}

struct Saved {
    path: PathBuf,
    from: Vec<u64>,
    now: u64,
}

static TURNS: LazyLock<Mutex<Turns>> = LazyLock::new(Mutex::default);
static ENDED: Condvar = Condvar::new();

fn turns() -> MutexGuard<'static, Turns> {
    TURNS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn updated_files() -> BTreeSet<PathBuf> {
    let turns = turns();
    turns
        .saved
        .values()
        .map(|saved| saved.path.clone())
        .collect()
}

pub(crate) fn mark(text: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write(text);
    hasher.finish()
}

pub(crate) struct Turn {
    key: Key,
    path: PathBuf,
}

impl Turn {
    pub(crate) fn take(path: PathBuf) -> Self {
        Self::wait(Key::Name(path.clone()), path)
    }

    pub(crate) fn of_all_names(&self, file: Identity) -> Self {
        Self::wait(Key::File(file), self.path.clone())
    }

    fn wait(key: Key, path: PathBuf) -> Self {
        let mut turns = turns();
        while !turns.busy.insert(key.clone()) {
            turns = ENDED.wait(turns).unwrap_or_else(PoisonError::into_inner);
        }
        drop(turns);
        Self { key, path }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn join(
        &self,
        read: &[u8],
        now: &[u8],
        contents: &[u8],
        merges: bool,
    ) -> Option<io::Result<Vec<u8>>> {
        let ours = turns()
            .saved
            .get(&self.key)
            .is_some_and(|saved| saved.now == mark(now) && saved.from.contains(&mark(read)));
        ours.then(|| {
            let merged = merges.then(|| merge(read, now, contents)).flatten();
            merged.ok_or_else(|| io::Error::other(CLASH))
        })
    }

    pub(crate) fn saved(&self, read: &[u8], replaced: &[u8], contents: &[u8]) {
        let read = mark(read);
        let replaced = mark(replaced);
        let mut turns = turns();
        let saved = turns
            .saved
            .entry(self.key.clone())
            .or_insert_with(|| Saved {
                path: self.path.clone(),
                from: Vec::new(),
                now: replaced,
            });
        if saved.now != replaced {
            saved.from.clear();
        }
        if !saved.from.contains(&read) {
            saved.from.push(read);
        }
        saved.now = mark(contents);
        drop(turns);
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        _ = turns().busy.remove(&self.key);
        ENDED.notify_all();
    }
}

fn merge(read: &[u8], now: &[u8], contents: &[u8]) -> Option<Vec<u8>> {
    let text = |bytes| std::str::from_utf8(bytes).ok();
    let merge = similar::TextMerge::from_lines(text(read)?, text(now)?, text(contents)?);
    if merge.is_conflicted() {
        return None;
    }
    let mut merged = Vec::with_capacity(now.len());
    merge.to_writer(&mut merged).ok()?;
    Some(merged)
}

#[cfg(test)]
mod tests {
    use super::merge;

    #[test]
    fn fixes_of_other_lines_are_joined_and_line_endings_stay() {
        for end in ["\n", "\r\n"] {
            let lines = |lines: [&str; 5]| lines.join(end);
            let read = lines(["a", "b", "ä", "d", "e"]);
            let one = lines(["A", "b", "ä", "d", "e"]);
            let other = lines(["a", "b", "ä", "d", "E"]);
            let merged = merge(read.as_bytes(), one.as_bytes(), other.as_bytes());
            assert_eq!(merged.unwrap(), lines(["A", "b", "ä", "d", "E"]).as_bytes());
        }
    }

    #[test]
    fn fixes_of_the_same_line_or_of_neighbours_are_not_joined() {
        assert_eq!(merge(b"a\nb\nc\n", b"A\nb\nc\n", b"x\nb\nc\n"), None);
        assert_eq!(merge(b"a\nb\nc\n", b"A\nb\nc\n", b"a\nB\nc\n"), None);
        assert_eq!(
            merge(b"\xff\nb\nc\n", b"\xff\nb\nC\n", b"\xfe\nb\nc\n"),
            None
        );
    }
}
