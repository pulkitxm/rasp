use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use super::{OUTPUT_DIRS, relative};

type Folders = Arc<HashSet<Vec<u8>>>;
type Known = (PathBuf, (SystemTime, u64), Folders);

const TIMES_AND_OWNER: usize = 40;
const HASHES: [usize; 2] = [20, 32];

pub(super) fn is_tracked(dir: &Path) -> bool {
    let Ok(dir) = std::path::absolute(dir) else {
        return false;
    };
    dir.ancestors()
        .skip(1)
        .find(|ancestor| ancestor.join(".git").exists())
        .and_then(|top| Some((tracked_folders(&index_file(top)?)?, relative(top, &dir))))
        .is_some_and(|(folders, rel)| folders.contains(rel.as_bytes()))
}

fn index_file(top: &Path) -> Option<PathBuf> {
    let git = top.join(".git");
    if git.is_dir() {
        return Some(git.join("index"));
    }
    let link = std::fs::read_to_string(git).ok()?;
    let target = link.strip_prefix("gitdir:")?.trim();
    Some(top.join(target).join("index"))
}

fn tracked_folders(path: &Path) -> Option<Folders> {
    static LAST: Mutex<Option<Known>> = Mutex::new(None);
    let file = std::fs::metadata(path).ok()?;
    let changed = (file.modified().ok()?, file.len());
    let last = LAST.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some((_, _, folders)) = last.filter(|(known, at, _)| known == path && *at == changed) {
        return Some(folders);
    }
    let folders = Arc::new(output_folders(&std::fs::read(path).ok()?));
    let read = (path.to_path_buf(), changed, Arc::clone(&folders));
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some(read);
    Some(folders)
}

pub(crate) fn tracked<T>(top: &Path, pick: impl Fn(&[u8]) -> Option<T>) -> Option<Vec<T>> {
    let index = std::fs::read(index_file(top)?).ok()?;
    HASHES.into_iter().find_map(|hash| {
        let mut found = Vec::new();
        let end = names(&index, hash, |name| found.extend(pick(name)))?;
        (index.get(end..end + 4)? != b"link").then_some(found)
    })
}

fn output_folders(index: &[u8]) -> HashSet<Vec<u8>> {
    let folders_with = |hash| {
        let mut folders = HashSet::new();
        _ = names(index, hash, |name| add_folders(name, &mut folders))?;
        Some(folders)
    };
    HASHES
        .into_iter()
        .find_map(folders_with)
        .unwrap_or_default()
}

fn names(index: &[u8], hash: usize, mut each: impl FnMut(&[u8])) -> Option<usize> {
    let flags = TIMES_AND_OWNER + hash;
    let number = |at: usize| {
        let bytes = index.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes))
    };
    let compressed = number(4)? == 4;
    let mut name: Vec<u8> = Vec::new();
    let mut at = 12;
    for _ in 0..number(8)? {
        let start = at;
        let bits = u16::from_be_bytes(index.get(at + flags..at + flags + 2)?.try_into().ok()?);
        at += flags + if bits & 0x4000 == 0 { 2 } else { 4 };
        let kept = if compressed {
            let (dropped, read) = dropped_bytes(index.get(at..)?)?;
            at += read;
            name.len().checked_sub(dropped)?
        } else {
            0
        };
        let rest = index.get(at..)?;
        let end = memchr::memchr(0, rest)?;
        name.truncate(kept);
        name.extend_from_slice(rest.get(..end)?);
        if usize::from(bits & 0x0fff) != name.len().min(0x0fff) {
            return None;
        }
        at = if compressed {
            at + end + 1
        } else {
            start + (at + end - start + 1).next_multiple_of(8)
        };
        each(&name);
    }
    Some(at)
}

fn dropped_bytes(bytes: &[u8]) -> Option<(usize, usize)> {
    let mut read = 1;
    let mut byte = *bytes.first()?;
    let mut dropped = usize::from(byte & 0x7f);
    while byte & 0x80 != 0 {
        byte = *bytes.get(read)?;
        dropped = (dropped.wrapping_add(1) << 7) | usize::from(byte & 0x7f);
        read += 1;
    }
    Some((dropped, read))
}

fn add_folders(name: &[u8], folders: &mut HashSet<Vec<u8>>) {
    let mut start = 0;
    for at in memchr::memchr_iter(b'/', name) {
        let part = name.get(start..at).unwrap_or_default();
        start = at + 1;
        let holds_file = name.get(start) != Some(&b'.');
        let folder = name.get(..at).unwrap_or_default();
        if holds_file
            && OUTPUT_DIRS.iter().any(|output| output.as_bytes() == part)
            && !folders.contains(folder)
        {
            _ = folders.insert(folder.to_vec());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{output_folders, tracked};

    fn index(version: u32, hash: usize, names: &[&str]) -> Vec<u8> {
        let mut out = b"DIRC".to_vec();
        out.extend(version.to_be_bytes());
        out.extend(u32::try_from(names.len()).unwrap().to_be_bytes());
        let mut before = "";
        for name in names {
            let start = out.len();
            out.extend(vec![7; 40 + hash]);
            out.extend(u16::try_from(name.len()).unwrap().to_be_bytes());
            if version == 4 {
                let shared = before
                    .bytes()
                    .zip(name.bytes())
                    .take_while(|(a, b)| a == b)
                    .count();
                out.push(u8::try_from(before.len() - shared).unwrap());
                out.extend(name.bytes().skip(shared));
                out.push(0);
            } else {
                out.extend(name.bytes());
                out.push(0);
                while !(out.len() - start).is_multiple_of(8) {
                    out.push(0);
                }
            }
            before = name;
        }
        out
    }

    #[test]
    fn folders_are_found_in_every_index_version_and_hash() {
        let names = [
            "a/build/x/y.js",
            "a/build/z.js",
            "b/build/.gitkeep",
            "builds/a.js",
            "coverage/index.ts",
            "src/build.js",
            "é/target/main.rs",
        ];
        for version in [2, 3, 4] {
            for hash in [20, 32] {
                let mut found: Vec<String> = output_folders(&index(version, hash, &names))
                    .into_iter()
                    .map(|name| String::from_utf8(name).unwrap())
                    .collect();
                found.sort();
                assert_eq!(
                    found,
                    ["a/build", "coverage", "é/target"],
                    "{version} {hash}"
                );
            }
        }
    }

    #[test]
    fn a_broken_index_names_no_folder() {
        let whole = index(2, 20, &["a/build/x.js", "b/build/x.js"]);
        for end in 0..whole.len() - 8 {
            let found = output_folders(&whole[..end]);
            assert!(found.is_empty(), "{end}: {found:?}");
        }
    }

    #[test]
    fn every_tracked_file_is_found_or_none() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        let names = ["a/b.js", "c.js", "\u{e9}/d.js"];
        let all = |name: &[u8]| Some(String::from_utf8(name.to_vec()).unwrap());
        let save = |bytes: &[u8]| std::fs::write(dir.path().join(".git/index"), bytes).unwrap();
        assert_eq!(tracked(dir.path(), all), None);
        for version in [2, 3, 4] {
            for hash in [20, 32] {
                let whole = index(version, hash, &names);
                save(&[&*whole, &[0; 20]].concat());
                assert_eq!(tracked(dir.path(), all).unwrap(), names);
                save(&[&*whole, b"link", &[0; 20]].concat());
                assert_eq!(tracked(dir.path(), all), None);
                save(whole.split_at(whole.len() - 9).0);
                assert_eq!(tracked(dir.path(), all), None);
            }
        }
    }
}
