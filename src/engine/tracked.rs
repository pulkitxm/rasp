use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Cursor, ErrorKind, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use super::{OUTPUT_DIRS, Unseen, relative};

type Paths = Arc<HashSet<Vec<u8>>>;
type Known = (PathBuf, (SystemTime, u64), Paths);

const TIMES_AND_OWNER: usize = 40;
const MODE: usize = 24;
const SUBMODULE: u32 = 0o160_000;
const HASHES: [usize; 2] = [20, 32];
const PIECE: u64 = 64 << 10;

pub(super) fn is_tracked(dir: &Path) -> bool {
    known(dir).is_some_and(|(paths, rel)| paths.contains(rel.as_bytes()))
}

pub(super) fn holds_one_of(dir: &Path, names: &[Vec<u8>]) -> bool {
    !names.is_empty()
        && known(dir).is_some_and(|(paths, rel)| {
            let mut path = format!("{rel}/").into_bytes();
            let start = path.len();
            names.iter().any(|name| {
                path.truncate(start);
                path.extend_from_slice(name);
                paths.contains(&path)
            })
        })
}

pub(super) fn is_source(name: &[u8]) -> bool {
    [".rs", ".swift", ".dart"]
        .iter()
        .any(|end| name.ends_with(end.as_bytes()))
}

fn known(dir: &Path) -> Option<(Paths, String)> {
    let dir = std::path::absolute(dir).ok()?;
    let top = repository_of(&dir)?;
    Some((tracked_paths(&index_file(top)?)?, relative(top, &dir)))
}

fn repository_of(dir: &Path) -> Option<&Path> {
    dir.ancestors()
        .skip(1)
        .find(|ancestor| ancestor.join(".git").exists())
}

pub(crate) fn index_asked_for(dir: &Path) -> Option<PathBuf> {
    repository_of(dir).and_then(index_file)
}

pub(crate) fn index_file(top: &Path) -> Option<PathBuf> {
    let git = top.join(".git");
    if git.is_dir() {
        return Some(git.join("index"));
    }
    let link = rasp_write::own_utf8(&git)?;
    let target = link.strip_prefix("gitdir:")?.trim();
    Some(top.join(target).join("index"))
}

static LAST: Mutex<Option<Known>> = Mutex::new(None);

#[cfg(unix)]
pub(crate) fn forget() {
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

fn tracked_paths(path: &Path) -> Option<Paths> {
    let file = std::fs::metadata(path).ok()?;
    let changed = (file.modified().ok()?, file.len());
    let last = LAST.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some((_, _, paths)) = last.filter(|(known, at, _)| known == path && *at == changed) {
        return Some(paths);
    }
    let bytes = rasp_write::own_file(path)?;
    let mut paths = None;
    for index in output_paths(&bytes) {
        let Some(shared) = index.shared else {
            paths = Some(index.paths);
            break;
        };
        let name: Vec<String> = shared
            .hash
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let file = path.with_file_name(format!("sharedindex.{}", name.concat()));
        let base = rasp_write::own_file(&file)
            .and_then(|bytes| paths_with(&bytes, shared.hash.len(), &shared.deleted));
        if let Some(base) = base {
            paths = Some(index.paths.into_iter().chain(base.paths).collect());
            break;
        }
        paths = paths.or(Some(index.paths));
    }
    let paths = Arc::new(paths?);
    let read = (path.to_path_buf(), changed, Arc::clone(&paths));
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some(read);
    Some(paths)
}

pub(crate) fn behind_ignores(unseen: &[Unseen]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for (top, paths) in by_repository(unseen) {
        let mut names: Vec<(Vec<u8>, &Path)> = paths
            .into_iter()
            .map(|(name, unseen)| (name, unseen.path.as_path()))
            .collect();
        names.sort_unstable();
        let pick = |name: &[u8]| {
            let after = names.partition_point(|(unseen, _)| unseen.as_slice() <= name);
            let (unseen, path) = names.get(after.checked_sub(1)?)?;
            let rest = name.strip_prefix(unseen.as_slice())?;
            if rest.is_empty() {
                return Some(path.to_path_buf());
            }
            unseen
                .ends_with(b"/")
                .then(|| path.join(crate::hooks::git::name(rest)))
        };
        let split = || {
            let listed = crate::hooks::git::look(&top, &["ls-files", "-z", "--cached"]).ok()?;
            Some(
                listed
                    .stdout
                    .split(|byte| *byte == 0)
                    .filter_map(pick)
                    .collect(),
            )
        };
        found.extend(tracked(&top, pick).or_else(split).unwrap_or_default());
    }
    found
}

#[cfg(unix)]
pub(crate) fn indexes_of(unseen: &[Unseen]) -> Vec<PathBuf> {
    by_repository(unseen)
        .keys()
        .filter_map(|top| index_file(top))
        .collect()
}

fn by_repository(unseen: &[Unseen]) -> BTreeMap<PathBuf, Vec<(Vec<u8>, &Unseen)>> {
    let mut tops: HashMap<&Path, Option<PathBuf>> = HashMap::new();
    let mut paths: BTreeMap<PathBuf, Vec<(Vec<u8>, &Unseen)>> = BTreeMap::new();
    for item in unseen {
        let Some(folder) = item.path.parent() else {
            continue;
        };
        let top = tops.entry(folder).or_insert_with(|| {
            let path = std::path::absolute(&item.path).ok()?;
            repository_of(&path).map(Path::to_path_buf)
        });
        let (Some(top), Ok(path)) = (top, std::path::absolute(&item.path)) else {
            continue;
        };
        let mut name = relative(top, &path).into_bytes();
        if item.is_dir {
            name.push(b'/');
        }
        paths.entry(top.clone()).or_default().push((name, item));
    }
    paths
}

pub(crate) fn tracked<T>(top: &Path, pick: impl Fn(&[u8]) -> Option<T>) -> Option<Vec<T>> {
    let path = index_file(top)?;
    if let Ok(file) = rasp_write::once_let_go(&path, || std::fs::File::open(&path)) {
        let mut index = Whole {
            file,
            failed: false,
        };
        let found = picked(&mut index, &pick);
        if !index.failed {
            return found;
        }
    }
    picked(Cursor::new(rasp_write::own_file(&path)?), pick)
}

struct Whole<R> {
    file: R,
    failed: bool,
}

impl<R: Read> Read for Whole<R> {
    fn read(&mut self, piece: &mut [u8]) -> std::io::Result<usize> {
        let read = self.file.read(piece);
        self.failed |= read
            .as_ref()
            .is_err_and(|error| error.kind() != ErrorKind::Interrupted);
        read
    }
}

impl<R: Seek> Seek for Whole<R> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let place = self.file.seek(to);
        self.failed |= place.is_err();
        place
    }
}

fn picked<T>(mut index: impl Read + Seek, pick: impl Fn(&[u8]) -> Option<T>) -> Option<Vec<T>> {
    HASHES.into_iter().find_map(|hash| {
        index.rewind().ok()?;
        let mut index = Pieces::new(&mut index);
        let mut found = Vec::new();
        _ = names(&mut index, hash, |_, _, name| found.extend(pick(name)))?;
        let next = index.next(|index| index.first_chunk::<4>().copied())?;
        (&next != b"link").then_some(found)
    })
}

struct Shared {
    hash: Vec<u8>,
    deleted: HashSet<usize>,
}

struct Index {
    paths: HashSet<Vec<u8>>,
    shared: Option<Shared>,
}

fn output_paths(index: &[u8]) -> impl Iterator<Item = Index> {
    HASHES
        .into_iter()
        .filter_map(|hash| paths_with(index, hash, &HashSet::new()))
}

const ENTRY_LIMIT: usize = 5_000_000;

fn set_bits(bitmap: &[u8]) -> Option<HashSet<usize>> {
    let mut words = bitmap
        .get(8..)?
        .as_chunks::<8>()
        .0
        .iter()
        .map(|word| u64::from_be_bytes(*word));
    let count = u32::from_be_bytes(bitmap.get(4..8)?.try_into().ok()?);
    let mut left = usize::try_from(count).ok()?;
    let limit = usize::try_from(u32::from_be_bytes(bitmap.get(..4)?.try_into().ok()?)).ok()?;
    if limit > ENTRY_LIMIT {
        return None;
    }
    let mut bits = HashSet::new();
    let mut at = 0;
    while left > 0 && at < limit {
        let marker = words.next()?;
        let run = usize::try_from((marker >> 1) & 0xffff_ffff)
            .ok()?
            .checked_mul(64)?;
        let literals = usize::try_from(marker >> 33).ok()?;
        if marker & 1 == 1 {
            bits.extend(at..at.checked_add(run)?.min(limit));
        }
        at = at.checked_add(run)?;
        for _ in 0..literals {
            let word = words.next()?;
            bits.extend(
                (0..64)
                    .filter(|bit| word >> bit & 1 == 1)
                    .map(|bit| at + bit),
            );
            at += 64;
        }
        left = left.checked_sub(literals + 1)?;
    }
    Some(bits)
}

fn paths_with(index: &[u8], hash: usize, deleted: &HashSet<usize>) -> Option<Index> {
    let mut paths = HashSet::new();
    let end = names(
        &mut Pieces::new(index),
        hash,
        |entry, is_submodule, name| {
            if !deleted.contains(&entry) {
                add_paths(name, &mut paths);
                if is_submodule && ends_in_output_dir(name) {
                    _ = paths.insert(name.to_vec());
                }
            }
        },
    )?;
    let shared = shared(index, hash, end);
    Some(Index { paths, shared })
}

struct Pieces<R> {
    source: R,
    bytes: Vec<u8>,
    at: usize,
}

impl<R: Read> Pieces<R> {
    const fn new(source: R) -> Self {
        Self {
            source,
            bytes: Vec::new(),
            at: 0,
        }
    }

    fn ahead(&self) -> &[u8] {
        self.bytes.get(self.at..).unwrap_or_default()
    }

    fn read_more(&mut self) -> Option<()> {
        let done = self.at.min(self.bytes.len());
        drop(self.bytes.drain(..done));
        self.at -= done;
        let mut piece = self.source.by_ref().take(PIECE);
        (piece.read_to_end(&mut self.bytes).ok()? > 0).then_some(())
    }

    fn next<T>(&mut self, look: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
        loop {
            if let Some(found) = look(self.ahead()) {
                return Some(found);
            }
            self.read_more()?;
        }
    }
}

struct Entry {
    bits: u16,
    is_submodule: bool,
    dropped: usize,
    name: Range<usize>,
}

fn entry(index: &[u8], flags: usize, compressed: bool) -> Option<Entry> {
    let bits = u16::from_be_bytes(*index.get(flags..)?.first_chunk()?);
    let mode = u32::from_be_bytes(*index.get(MODE..)?.first_chunk()?);
    let start = flags + if bits & 0x4000 == 0 { 2 } else { 4 };
    let (dropped, read) = if compressed {
        dropped_bytes(index.get(start..)?)?
    } else {
        (0, 0)
    };
    let start = start + read;
    let end = start + memchr::memchr(0, index.get(start..)?)?;
    Some(Entry {
        bits,
        is_submodule: mode == SUBMODULE,
        dropped,
        name: start..end,
    })
}

fn names(
    index: &mut Pieces<impl Read>,
    hash: usize,
    mut each: impl FnMut(usize, bool, &[u8]),
) -> Option<usize> {
    let [_, _, _, _, version @ .., a, b, c, d] =
        index.next(|index| index.first_chunk::<12>().copied())?;
    let compressed = u32::from_be_bytes(version) == 4;
    let mut name: Vec<u8> = Vec::new();
    let mut end = 12;
    index.at = end;
    for at in 0..usize::try_from(u32::from_be_bytes([a, b, c, d])).ok()? {
        let flags = TIMES_AND_OWNER + hash;
        let found = index.next(|index| entry(index, flags, compressed))?;
        name.truncate(if compressed {
            name.len().checked_sub(found.dropped)?
        } else {
            0
        });
        let length = found.name.end + 1;
        name.extend_from_slice(index.ahead().get(found.name)?);
        if usize::from(found.bits & 0x0fff) != name.len().min(0x0fff) {
            return None;
        }
        let length = if compressed {
            length
        } else {
            length.next_multiple_of(8)
        };
        index.at += length;
        end += length;
        each(at, found.is_submodule, &name);
    }
    Some(end)
}

fn shared(index: &[u8], hash: usize, mut at: usize) -> Option<Shared> {
    let number = |at: usize| {
        let bytes = index.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes))
    };
    while index.len().saturating_sub(at) > hash
        && let (Some(name), Some(length)) = (index.get(at..at + 4), number(at + 4))
    {
        let start = at + 8;
        let end = start.checked_add(usize::try_from(length).ok()?)?;
        if name == b"link" {
            let (hash, bitmaps) = index.get(start..end)?.split_at_checked(hash)?;
            return Some(Shared {
                hash: hash.to_vec(),
                deleted: set_bits(bitmaps).unwrap_or_default(),
            });
        }
        at = end;
    }
    None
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

fn add_paths(name: &[u8], paths: &mut HashSet<Vec<u8>>) {
    let mut start = 0;
    for at in memchr::memchr_iter(b'/', name) {
        let part = name.get(start..at).unwrap_or_default();
        start = at + 1;
        let holds_file = name.get(start) != Some(&b'.');
        let folder = name.get(..at).unwrap_or_default();
        if holds_file
            && OUTPUT_DIRS.iter().any(|output| output.as_bytes() == part)
            && !paths.contains(folder)
        {
            _ = paths.insert(folder.to_vec());
        }
    }
    let is_loose = name
        .get(..start)
        .and_then(|folder| folder.strip_suffix(b"/"))
        .is_some_and(ends_in_output_dir);
    if is_loose && is_source(name) {
        _ = paths.insert(name.to_vec());
    }
}

fn ends_in_output_dir(path: &[u8]) -> bool {
    OUTPUT_DIRS.iter().any(|output| {
        path.strip_suffix(output.as_bytes())
            .is_some_and(|parent| parent.is_empty() || parent.ends_with(b"/"))
    })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::HashSet;
    use std::io::{Cursor, Read, Seek, SeekFrom};

    use super::{PIECE, output_paths, picked, set_bits, tracked};

    fn paths(index: &[u8]) -> HashSet<Vec<u8>> {
        output_paths(index)
            .next()
            .map_or_default(|index| index.paths)
    }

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
            "é/dist/.made.rs",
            "é/target/main.rs",
        ];
        for version in [2, 3, 4] {
            for hash in [20, 32] {
                let mut found: Vec<String> = paths(&index(version, hash, &names))
                    .into_iter()
                    .map(|name| String::from_utf8(name).unwrap())
                    .collect();
                found.sort();
                assert_eq!(
                    found,
                    [
                        "a/build",
                        "coverage",
                        "é/dist/.made.rs",
                        "é/target",
                        "é/target/main.rs"
                    ],
                    "{version} {hash}"
                );
            }
        }
    }

    #[test]
    fn a_broken_index_names_no_folder() {
        let whole = index(2, 20, &["a/build/x.js", "b/build/x.js"]);
        for end in 0..whole.len() - 8 {
            let found = paths(&whole[..end]);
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

    struct Watched<'c>(Cursor<Vec<u8>>, &'c Cell<usize>);

    impl Read for Watched<'_> {
        fn read(&mut self, piece: &mut [u8]) -> std::io::Result<usize> {
            self.1.set(self.1.get().max(piece.len()));
            self.0.read(piece)
        }
    }

    impl Seek for Watched<'_> {
        fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
            self.0.seek(to)
        }
    }

    #[test]
    fn a_large_index_is_read_in_pieces() {
        let names: Vec<String> = (0..5000)
            .map(|at| format!("{}/{at}.js", "a".repeat(at % 90)))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        for version in [2, 4] {
            for hash in [20, 32] {
                let mut whole = index(version, hash, &names);
                let piece = usize::try_from(PIECE).unwrap();
                assert!(whole.len() > 4 * piece);
                whole.extend([0; 20]);
                let largest = Cell::new(0);
                let all = |name: &[u8]| Some(String::from_utf8(name.to_vec()).unwrap());
                let found = picked(Watched(Cursor::new(whole), &largest), all);
                assert_eq!(found.unwrap(), names, "{version} {hash}");
                assert!(largest.get() <= piece);
            }
        }
    }

    #[test]
    fn a_compressed_bitmap_names_the_deleted_entries() {
        let mut bitmap = 200_u32.to_be_bytes().to_vec();
        bitmap.extend(3_u32.to_be_bytes());
        for word in [1 << 1 | 1 << 33, 0b101, 1 | 1 << 1] {
            bitmap.extend(u64::to_be_bytes(word));
        }
        bitmap.extend(2_u32.to_be_bytes());
        let mut found: Vec<usize> = set_bits(&bitmap).unwrap().into_iter().collect();
        found.sort_unstable();
        let want: Vec<usize> = [64, 66].into_iter().chain(128..192).collect();
        assert_eq!(found, want);
        for end in 0..bitmap.len() - 4 {
            assert!(set_bits(&bitmap[..end]).is_none(), "{end}");
        }
    }
}
