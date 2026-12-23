use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

struct Edit {
    before: Vec<u8>,
    after: Vec<u8>,
}

type Edits = BTreeMap<PathBuf, Edit>;

static EDITS: Mutex<Edits> = Mutex::new(Edits::new());

static CREATED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

fn created() -> MutexGuard<'static, BTreeSet<PathBuf>> {
    CREATED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn remove_on_stop(path: &Path) {
    _ = created().insert(path.to_path_buf());
}

pub(crate) fn keep_on_stop(path: &Path) {
    _ = created().remove(path);
}

fn edits() -> MutexGuard<'static, Edits> {
    EDITS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn add(path: &Path, before: impl AsRef<[u8]>, after: impl AsRef<[u8]>) {
    let edit = Edit {
        before: before.as_ref().to_vec(),
        after: after.as_ref().to_vec(),
    };
    drop(edits().insert(path.to_path_buf(), edit));
}

pub(crate) fn settle(path: &Path) {
    drop(edits().remove(path));
}

fn hunks<'t>(old: &[&[u8]], new: &[&'t [u8]]) -> Vec<(Range<usize>, Vec<&'t [u8]>)> {
    similar::capture_diff_slices(similar::Algorithm::Myers, old, new)
        .iter()
        .filter(|change| change.tag() != similar::DiffTag::Equal)
        .filter_map(|change| Some((change.old_range(), new.get(change.new_range())?.to_vec())))
        .collect()
}

pub(crate) fn taken_out(before: &[u8], after: &[u8], now: &[u8]) -> Option<Vec<u8>> {
    if now == after {
        return Some(before.to_vec());
    }
    let lines = |text| memchr::memchr_iter(b'\n', text).map(|end| end + 1);
    let split = |text| -> Vec<&[u8]> {
        let ends = lines(text).chain([text.len()]);
        let starts = std::iter::once(0).chain(lines(text));
        starts
            .zip(ends)
            .filter_map(|(start, end)| text.get(start..end))
            .filter(|line| !line.is_empty())
            .collect()
    };
    let [before, after, now] = [before, after, now].map(split);
    let (mut undone, saved) = (hunks(&after, &before), hunks(&after, &now));
    undone.retain(|change| !saved.contains(change));
    let meet = |a: &Range<usize>, b: &Range<usize>| {
        a.start == b.start || a.start.max(b.start) < a.end.min(b.end)
    };
    if undone
        .iter()
        .any(|(ours, _)| saved.iter().any(|(theirs, _)| meet(ours, theirs)))
    {
        return None;
    }
    let mut changes: Vec<_> = undone.into_iter().chain(saved).collect();
    changes.sort_by_key(|(range, _)| range.start);
    let mut text: Vec<&[u8]> = Vec::new();
    let mut at = 0;
    for (range, lines) in changes {
        text.extend(after.get(at..range.start)?);
        text.extend(lines);
        at = range.end;
    }
    text.extend(after.get(at..)?);
    let (_, inner) = text.split_last()?;
    let is_whole = inner.iter().all(|line| line.ends_with(b"\n"));
    is_whole.then(|| text.concat())
}

pub(crate) struct Stopped {
    _edits: MutexGuard<'static, Edits>,
    _writes: rasp_write::Blocked,
}

pub(crate) fn stop_and_take_back() -> Stopped {
    let edits = edits();
    let writes = rasp_write::wait_and_block();
    for (path, edit) in edits.iter() {
        let text = std::fs::read(path)
            .ok()
            .and_then(|now| taken_out(&edit.before, &edit.after, &now));
        if let Some(text) = text {
            drop(writes.replace(path, text));
        }
    }
    for path in &*created() {
        drop(std::fs::remove_file(path));
    }
    Stopped {
        _edits: edits,
        _writes: writes,
    }
}

#[cfg(test)]
mod tests {
    use super::{add, keep_on_stop, remove_on_stop, settle, stop_and_take_back, taken_out};

    #[test]
    fn an_edit_is_taken_out_of_a_text_that_was_saved_since() {
        let (before, after) = ("a\nuse b;\nc\nreturn d;\ne", "a\nc\nd\ne");
        for (now, wanted) in [
            (after, Some(before)),
            (
                "a\nc\nd\ne\nmine\n",
                Some("a\nuse b;\nc\nreturn d;\ne\nmine\n"),
            ),
            ("mine\na\nc\nd\ne", Some("mine\na\nuse b;\nc\nreturn d;\ne")),
            ("a\nc\nd + 1\ne", None),
            ("a\nmine\nc\nd\ne", None),
            ("a\nmine\nuse b;\nc\nreturn d;\ne", None),
            ("a\nuse b;\nc\nd\ne", Some(before)),
            (before, Some(before)),
            ("", None),
        ] {
            let found = taken_out(before.as_bytes(), after.as_bytes(), now.as_bytes());
            assert_eq!(found.as_deref(), wanted.map(str::as_bytes), "{now:?}");
        }
        assert_eq!(taken_out(b"a\nb\n", b"a\n", b"a"), None);
        let saved = b"use b;\nc\nreturn d;\ne\nmine\n";
        assert_eq!(
            taken_out(b"use b;\nc\nreturn d;\ne\n", b"c\nd\ne\n", saved).as_deref(),
            Some(saved.as_slice())
        );
    }

    #[test]
    fn only_an_edit_that_is_still_in_place_is_taken_back() {
        let dir = tempfile::tempdir().unwrap();
        let files = [
            ("in place", "after", "before"),
            ("saved since", "mine", "mine"),
            ("not written yet", "before", "before"),
            ("verified", "after", "after"),
        ];
        for (name, now, _) in files {
            let path = dir.path().join(name);
            std::fs::write(&path, now).unwrap();
            add(&path, "before", "after");
        }
        settle(&dir.path().join("verified"));
        let [created, kept] = ["Cargo.lock", "kept.lock"].map(|name| dir.path().join(name));
        for path in [&created, &kept] {
            std::fs::write(path, "").unwrap();
            remove_on_stop(path);
        }
        keep_on_stop(&kept);
        drop(stop_and_take_back());
        assert!(!created.exists());
        assert!(kept.exists());
        keep_on_stop(&created);
        for (name, _, wanted) in files {
            let path = dir.path().join(name);
            assert_eq!(std::fs::read_to_string(&path).unwrap(), wanted, "{name}");
            settle(&path);
        }
    }
}
