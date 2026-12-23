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
    let count = |text: &[&[u8]], line: &[u8]| {
        let same = |other: &&&[u8]| other.trim_ascii() == line.trim_ascii();
        text.iter().filter(same).count()
    };
    let is_doubtful = undone.iter().any(|(range, lines)| {
        saved
            .iter()
            .any(|(other, _)| range.start <= other.end && other.start <= range.end)
            || lines
                .iter()
                .any(|line| count(&now, line) > count(&after, line))
    });
    if is_doubtful {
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
        let (before, after) = ("a\nuse b;\nc\nreturn d;\ne\nf\n", "a\nc\nd\ne\nf\n");
        for (now, wanted) in [
            (after, Some(before)),
            (before, Some(before)),
            (
                "a\nc\nd\ne\nf\nmine\n",
                Some("a\nuse b;\nc\nreturn d;\ne\nf\nmine\n"),
            ),
            (
                "mine\na\nc\nd\ne\nf\n",
                Some("mine\na\nuse b;\nc\nreturn d;\ne\nf\n"),
            ),
            (
                "a\nuse b;\nc\nreturn d;\ne\nf\nmine\n",
                Some("a\nuse b;\nc\nreturn d;\ne\nf\nmine\n"),
            ),
            ("a\nc\nd + 1\ne\nf\n", None),
            ("a\nmine\nc\nd\ne\nf\n", None),
            ("a // mine\nuse b;\nc\nd\ne\nf\n", None),
            ("a\nc\nd\ne\nuse b;\n", None),
            ("", None),
        ] {
            let found = taken_out(before.as_bytes(), after.as_bytes(), now.as_bytes());
            assert_eq!(found.as_deref(), wanted.map(str::as_bytes), "{now:?}");
        }
        assert_eq!(taken_out(b"a\nb\n", b"a\n", b"a"), None);
        assert_eq!(
            taken_out(
                b"mod a;\nmod b;\nuse c;\n\nfn d() {}\n",
                b"mod a;\nmod b;\n\nfn d() {}\n",
                b"mod a;\nmod b; // mine\nuse c;\n\nfn d() {}\n",
            ),
            None
        );
    }

    #[test]
    fn a_save_of_the_text_before_the_edit_is_never_changed() {
        let mut state = 7_u32;
        let mut random = |limit: u32| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            ((state >> 16) % limit) as usize
        };
        let words = ["use a;", "use b;", "}", "", "return c;", "fn d() {"];
        let text = |lines: &[&str]| lines.concat().into_bytes();
        let mut merged = 0;
        for _ in 0..20_000 {
            let line = |word: usize| [words[word], "\n"];
            let before: Vec<[&str; 2]> = (0..8).map(|_| line(random(6))).collect();
            let (mut after, mut buffer) = (before.clone(), before.clone());
            for _ in 0..=random(2) {
                _ = after.remove(random(6));
            }
            buffer[random(8)] = ["// mine", "\n"];
            let mut appended = after.clone();
            appended.push(["// mine", "\n"]);
            let [before, after, buffer, appended] =
                [before, after, buffer, appended].map(|lines| text(&lines.concat()));
            if let Some(found) = taken_out(&before, &after, &buffer) {
                assert_eq!(found, buffer, "{before:?} {after:?}");
            }
            if let Some(found) = taken_out(&before, &after, &appended) {
                merged += 1;
                assert_eq!(found, [before.as_slice(), b"// mine\n"].concat());
            }
        }
        assert!(merged > 5_000, "{merged}");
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
