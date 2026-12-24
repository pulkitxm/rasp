use std::collections::{BTreeSet, VecDeque};
use std::fs::File;
use std::io::{Seek as _, SeekFrom};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use super::own::Own;

const MOST_KEPT: usize = 256;
const KEPT_FOR: Duration = Duration::from_secs(30);

#[derive(Debug)]
struct Kept {
    path: PathBuf,
    file: File,
    stamp: Option<Stamp>,
    seen: u128,
    since: Instant,
}

#[derive(Debug, Default)]
pub(super) struct Displaced {
    kept: VecDeque<Kept>,
}

type Stamp = (u64, SystemTime);

fn stamp(file: &File) -> Option<Stamp> {
    let meta = file.metadata().ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

fn read(mut file: &File) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    _ = file.seek(SeekFrom::Start(0)).ok()?;
    _ = std::io::copy(&mut file, &mut bytes).ok()?;
    Some(bytes)
}

impl Displaced {
    pub(super) fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }

    pub(super) fn keep(&mut self, files: &BTreeSet<PathBuf>) {
        let mut opened: Vec<(Option<Stamp>, &PathBuf, File)> = files
            .iter()
            .take(MOST_KEPT * 8)
            .filter_map(|path| {
                let file = File::open(path).ok()?;
                let stamp = stamp(&file);
                Some((stamp, path, file))
            })
            .collect();
        opened.sort_by_key(|(stamp, ..)| std::cmp::Reverse(stamp.map(|(_, at)| at)));
        for (stamp, path, file) in opened.into_iter().take(MOST_KEPT) {
            let Some(bytes) = read(&file) else {
                continue;
            };
            self.kept.push_back(Kept {
                path: path.clone(),
                file,
                stamp,
                seen: crate::cache::content(&bytes),
                since: Instant::now(),
            });
        }
        while self.kept.len() > MOST_KEPT {
            drop(self.kept.pop_front());
        }
    }

    pub(super) fn give_back(&mut self, own: &Own) {
        self.kept.retain_mut(|kept| {
            let now = stamp(&kept.file);
            if now != kept.stamp
                && let Some(bytes) = read(&kept.file)
                && kept.is_given_back(&bytes, own)
            {
                kept.stamp = now;
                kept.since = Instant::now();
            }
            kept.since.elapsed() < KEPT_FOR
        });
    }
}

impl Kept {
    fn is_given_back(&mut self, bytes: &[u8], own: &Own) -> bool {
        let content = crate::cache::content(bytes);
        if content == self.seen {
            return true;
        }
        let Ok(shown) = std::fs::read(&self.path) else {
            return false;
        };
        let now = crate::cache::content(&shown);
        let is_back = now == content
            || (own.holds(&self.path, Some(now))
                && crate::write::replace_unchanged(&self.path, &shown, bytes).is_ok());
        if is_back {
            self.seen = content;
        }
        is_back
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::super::job::texts;
    use super::super::own::until_settled;
    use super::*;

    #[test]
    fn what_is_written_to_a_replaced_file_comes_back() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a");
        let mut writer = File::create(&path).unwrap();
        writer.write_all(b"one ").unwrap();
        let mut displaced = Displaced::default();
        displaced.keep(&BTreeSet::from([path.clone()]));
        crate::write::replace(&path, "ONE").unwrap();
        let settle = |own: &mut Own, text: &str| {
            let files = BTreeSet::from([path.clone()]);
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
            let read = |(): &mut (), files: &BTreeSet<PathBuf>| texts(files);
            let settled = until_settled(&mut (), &files, read, |(), _| Some(()));
            own.settle(settled.unwrap());
            assert!(own.take_unsettled().again.is_empty());
        };
        let mut own = Own::default();
        settle(&mut own, "ONE");
        displaced.give_back(&own);
        assert_eq!(std::fs::read(&path).unwrap(), b"ONE");
        writer.write_all(b"two ").unwrap();
        displaced.give_back(&own);
        assert_eq!(std::fs::read(&path).unwrap(), b"one two ");
        crate::write::replace(&path, "ONE TWO").unwrap();
        writer.write_all(b"three").unwrap();
        displaced.give_back(&own);
        assert_eq!(std::fs::read(&path).unwrap(), b"ONE TWO");
        settle(&mut own, "ONE TWO");
        displaced.give_back(&own);
        assert_eq!(std::fs::read(&path).unwrap(), b"one two three");
    }
}
