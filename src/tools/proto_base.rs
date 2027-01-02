use std::collections::{BTreeSet, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use anyhow::{Context as _, Result, anyhow, bail};
use rasp_grep::ignore::WalkBuilder;
use rasp_infra::buf::{Entry, Files, Memory};
use sha2::{Digest as _, Sha256};

use super::infra::note;
use super::proto::is_proto;
use crate::child::Limits;
use crate::engine::relative;
use crate::hooks::git;

const CONFIGS: [&str; 4] = ["buf.yaml", "buf.work.yaml", "buf.work", "buf.mod"];
const MAX_SUBMODULES: usize = 1000;
const MAX_LINK: usize = 4096;
const LINK: &str = "120000";
const SUBMODULE: &str = "160000";
const FETCH: &str = "`git fetch --refetch --no-filter` gets all old files";

#[derive(Default)]
pub(super) struct Base {
    files: Memory,
    protos: BTreeSet<String>,
    absent: BTreeSet<String>,
    gone: BTreeSet<String>,
}

struct Object {
    path: String,
    id: String,
    is_link: bool,
}

struct Submodule {
    path: String,
    commit: String,
}

pub(crate) fn names_a_folder(against: &str) -> bool {
    let first = against.split(['/', std::path::MAIN_SEPARATOR]).next();
    matches!(first, Some("." | "..")) || Path::new(against).is_absolute()
}

fn run(command: &mut Command, input: Option<&str>, files: usize) -> Result<Output> {
    _ = command.env("GIT_TERMINAL_PROMPT", "0");
    crate::child::output(command, input, Limits::per_batch(files)).context("cannot run git")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Repository {
    Own,
    Other,
}

impl Repository {
    pub(super) fn of(place: &Path, root: &Path) -> Self {
        if place.starts_with(root) || root.starts_with(place) {
            Self::Own
        } else {
            Self::Other
        }
    }

    fn git(self, dir: &Path) -> Result<Command> {
        let mut command = git::git(dir);
        _ = command
            .args(git::runs_nothing(dir)?)
            .args(["-c", "core.fsmonitor=false"])
            .args(["-c", "safe.bareRepository=explicit"])
            .env("GIT_ALLOW_PROTOCOL", "none")
            .env("GIT_NO_LAZY_FETCH", "1");
        if self == Self::Other {
            for name in git::LOCAL_VARIABLES {
                _ = command.env_remove(name);
            }
        }
        Ok(command)
    }

    fn top(self, dir: &Path) -> Result<PathBuf> {
        if self == Self::Own {
            return git::toplevel(dir);
        }
        let mut command = self.git(dir)?;
        _ = command.args(["rev-parse", "--show-toplevel"]);
        let top = answer(command, None, 1)?;
        Ok(git::name(top.strip_suffix(b"\n").unwrap_or(&top)))
    }
}

fn answer(mut command: Command, input: Option<&str>, files: usize) -> Result<Vec<u8>> {
    let output = run(&mut command, input, files)?;
    if !output.status.success() {
        if String::from_utf8_lossy(&output.stderr).contains("promisor remote") {
            bail!("this clone leaves out old files, and rasp does not fetch them. {FETCH}");
        }
        bail!("git stopped: {}", super::reason(&output));
    }
    Ok(output.stdout)
}

fn resolve(top: &Path, reference: &str, repository: Repository) -> Option<String> {
    let mut command = repository.git(top).ok()?;
    let name = format!("{reference}^{{commit}}");
    _ = command.args(["rev-parse", "--verify", "--quiet", &name]);
    let output = run(&mut command, None, 1).ok()?;
    let id = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| id.trim().to_owned())
}

fn is_shallow(top: &Path, repository: Repository) -> bool {
    let Ok(mut command) = repository.git(top) else {
        return false;
    };
    _ = command.args(["rev-parse", "--is-shallow-repository"]);
    answer(command, None, 1).is_ok_and(|answer| answer.trim_ascii() == b"true")
}

fn commit(top: &Path, reference: &str, repository: Repository) -> Result<String> {
    if reference.is_empty() || reference.starts_with('-') {
        bail!("`{reference}` is not a git revision");
    }
    drop(repository.git(top)?);
    if let Some(found) = resolve(top, reference, repository) {
        return Ok(found);
    }
    let remote = format!("origin/{reference}");
    let mut message = format!("`{reference}` is not a commit in this repository");
    if resolve(top, &remote, repository).is_some() {
        message = format!("{message}, but `{remote}` is");
    } else if is_shallow(top, repository) {
        message = format!("{message}, which has only a part of the history, so fetch it first");
    }
    Err(anyhow!(message))
}

pub(super) fn state(place: &Path, against: &str, repository: Repository) -> Result<String> {
    if !names_a_folder(against) {
        let top = repository.top(place)?;
        let mut state = commit(&top, against, repository)?;
        let left_out = left_out(&top, "", repository)?;
        let protos: BTreeSet<&String> = left_out.iter().filter(|path| is_proto(path)).collect();
        for path in protos {
            state.push('\n');
            state.push_str(path);
        }
        return Ok(state);
    }
    let mut hasher = Sha256::new();
    for (path, file) in wanted_files(&place.join(against))? {
        hasher.update(path.as_bytes());
        hasher.update([0]);
        hasher.update(Sha256::digest(content(&file)?));
    }
    Ok(crate::output::hex(&hasher.finalize()))
}

fn content(file: &Path) -> Result<Vec<u8>> {
    rasp_write::read(file).with_context(|| format!("cannot read {}", file.display()))
}

pub(super) fn wanted_files(folder: &Path) -> Result<Vec<(String, PathBuf)>> {
    if !folder.is_dir() {
        bail!("there is no such folder");
    }
    let mut files = Vec::new();
    let mut walk = WalkBuilder::new(folder);
    _ = walk
        .standard_filters(false)
        .follow_links(true)
        .filter_entry(|entry| entry.file_name() != ".git");
    let mut failed = None;
    let entries = crate::skipped::walked_with(&walk, |error| {
        if failed.is_none() && !leads_nowhere(&error) {
            failed = Some(error);
        }
    });
    if let Some(error) = failed {
        return Err(error.into());
    }
    for entry in entries {
        let path = relative(folder, entry.path());
        if is_wanted(&path) && rasp_write::is_file(entry.path()) {
            files.push((path, entry.into_path()));
        }
    }
    files.sort();
    Ok(files)
}

fn leads_nowhere(error: &ignore::Error) -> bool {
    match error {
        ignore::Error::Loop { .. } => true,
        ignore::Error::WithDepth { err, .. } => leads_nowhere(err),
        ignore::Error::WithPath { path, err } => {
            path.is_symlink()
                && err.io_error().is_some_and(|error| {
                    error.kind() != io::ErrorKind::PermissionDenied
                        && rasp_write::refusal(error).is_none()
                })
        }
        _ => false,
    }
}

fn is_wanted(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    is_proto(name) || CONFIGS.contains(&name)
}

fn objects(
    listing: &[u8],
    prefix: &str,
    above: &str,
    submodules: &mut Vec<Submodule>,
) -> Vec<Object> {
    let mut output = Vec::new();
    for line in listing.split(|byte| *byte == 0) {
        let Ok(line) = std::str::from_utf8(line) else {
            let shown = String::from_utf8_lossy(line);
            let shown = shown.split_once('\t').map_or("", |(_, path)| path);
            if is_wanted(shown) {
                note(format!(
                    "the name of {above}{shown} is not UTF-8, so changes in it are not reported"
                ));
            }
            continue;
        };
        let Some((head, path)) = line.split_once('\t') else {
            continue;
        };
        let mut parts = head.split(' ');
        let (Some(mode), Some(_), Some(id)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let Some(path) = path.strip_prefix(prefix) else {
            continue;
        };
        let path = format!("{above}{path}");
        if mode == SUBMODULE {
            submodules.push(Submodule {
                path,
                commit: id.to_owned(),
            });
        } else if mode == LINK || is_wanted(&path) {
            output.push(Object {
                path,
                id: id.to_owned(),
                is_link: mode == LINK,
            });
        }
    }
    output
}

fn contents(mut git: Command, objects: &[Object]) -> Result<Vec<Vec<u8>>> {
    if objects.is_empty() {
        return Ok(Vec::new());
    }
    let ids: String = objects
        .iter()
        .flat_map(|object| [object.id.as_str(), "\n"])
        .collect();
    _ = git.args(["cat-file", "--batch"]);
    let answer = answer(git, Some(&ids), objects.len())?;
    let mut rest = answer.as_slice();
    let mut output = Vec::with_capacity(objects.len());
    for object in objects {
        let broken = || anyhow!("git cannot read {}", object.path);
        let end = rest
            .iter()
            .position(|byte| *byte == b'\n')
            .ok_or_else(broken)?;
        let (head, body) = rest.split_at_checked(end + 1).ok_or_else(broken)?;
        if head.ends_with(b" missing\n") {
            bail!("{} is not in this clone. {FETCH}", object.path);
        }
        let size = std::str::from_utf8(head)
            .ok()
            .and_then(|head| head.trim_end().rsplit_once(' '))
            .filter(|(head, _)| head.ends_with(" blob"))
            .and_then(|(_, size)| size.parse().ok())
            .ok_or_else(broken)?;
        let (content, after) = body.split_at_checked(size).ok_or_else(broken)?;
        output.push(content.to_vec());
        rest = after.strip_prefix(b"\n").ok_or_else(broken)?;
    }
    Ok(output)
}

impl Base {
    pub(super) fn read(place: &Path, against: &str, repository: Repository) -> Result<Self> {
        let mut base = Self::default();
        if names_a_folder(against) {
            let folder = place.join(against);
            if let Ok(folder) = folder.canonicalize()
                && place.canonicalize().is_ok_and(|place| place == folder)
            {
                bail!("it is the folder itself. Name a commit or a folder with the older files");
            }
            for (path, file) in wanted_files(&folder)? {
                base.add(path, content(&file)?);
            }
            base.compare(place, &HashSet::new());
            return Ok(base);
        }
        let top = repository.top(place)?;
        let commit = commit(&top, against, repository)?;
        let top = top.canonicalize().unwrap_or(top);
        let real = place.canonicalize().unwrap_or_else(|_| place.to_path_buf());
        let prefix = match relative(&top, &real) {
            prefix if prefix.is_empty() => prefix,
            prefix => format!("{prefix}/"),
        };
        let mut submodules = Vec::new();
        let listing = tree(repository.git(&top)?, &commit, prefix.trim_end_matches('/'))?;
        let found = objects(&listing, &prefix, "", &mut submodules);
        base.add_objects(repository.git(&top)?, found)?;
        base.submodules(place, submodules, against)?;
        base.note_unread(against);
        let left_out = left_out(&top, &prefix, repository)?;
        base.compare(place, &left_out);
        Ok(base)
    }

    fn add(&mut self, path: String, content: Vec<u8>) {
        if is_proto(&path) {
            _ = self.protos.insert(path.clone());
        }
        self.files.add(path, content);
    }

    fn add_objects(&mut self, git: Command, objects: Vec<Object>) -> Result<()> {
        let contents = contents(git, &objects)?;
        for (object, content) in objects.into_iter().zip(contents) {
            if !object.is_link {
                self.add(object.path, content);
                continue;
            }
            if is_proto(&object.path) {
                _ = self.protos.insert(object.path.clone());
            }
            if content.len() <= MAX_LINK
                && let Ok(target) = String::from_utf8(content)
            {
                self.files.link(object.path, target);
            }
        }
        Ok(())
    }

    fn submodules(
        &mut self,
        place: &Path,
        mut waiting: Vec<Submodule>,
        against: &str,
    ) -> Result<()> {
        for _ in 0..MAX_SUBMODULES {
            let Some(Submodule { path, commit }) = waiting.pop() else {
                return Ok(());
            };
            let dir = place.join(&path);
            let git = || Repository::Other.git(&dir);
            let above = format!("{path}/");
            let listing = dir
                .join(".git")
                .exists()
                .then(|| tree(git().ok()?, &commit, "").ok())
                .flatten();
            if let Some(listing) = listing {
                let found = objects(&listing, "", &above, &mut waiting);
                self.add_objects(git()?, found)?;
            } else if dir
                .read_dir()
                .map_or(true, |mut inside| inside.next().is_some())
            {
                note(format!(
                    "the files that the submodule {path} had at `{against}` are not here, so changes in them are not reported"
                ));
            }
        }
        bail!("there are more than {MAX_SUBMODULES} submodules")
    }

    fn compare(&mut self, place: &Path, left_out: &HashSet<String>) {
        let protos = self.protos.iter();
        self.absent = protos
            .filter(|path| !is_here(&place.join(path)) && self.can_read(path))
            .cloned()
            .collect();
        self.note_linked(place);
        let (sparse, gone): (BTreeSet<String>, BTreeSet<String>) = self
            .absent
            .iter()
            .cloned()
            .partition(|path| left_out.contains(path));
        if let Some(first) = sparse.first() {
            note(format!(
                "{} left out of this checkout and not compared, the first is {first}",
                files_are(sparse.len())
            ));
        }
        self.gone = gone;
    }

    fn note_linked(&self, place: &Path) {
        let mut links: HashMap<PathBuf, bool> = HashMap::new();
        let mut is_link = |dir: &Path| {
            let known = links.entry(dir.to_path_buf());
            *known.or_insert_with(|| place.join(dir).is_symlink())
        };
        let mut linked = self.protos.difference(&self.absent).filter(|path| {
            let folders = Path::new(path).ancestors().skip(1);
            let mut folders = folders.filter(|dir| !dir.as_os_str().is_empty());
            folders.any(&mut is_link)
        });
        if let Some(first) = linked.next() {
            note(format!(
                "{} behind a link now and not compared at the old path, the first is {first}",
                files_are(linked.count() + 1)
            ));
        }
    }

    fn can_read(&self, path: &str) -> bool {
        !matches!(self.files.read(path), Ok(None))
    }

    fn note_unread(&self, against: &str) {
        for path in self.protos.iter().filter(|path| !self.can_read(path)) {
            note(format!(
                "{path} was a link at `{against}` and led to no .proto file of the project folder, so changes in it are not reported"
            ));
        }
    }

    pub(super) const fn gone(&self) -> &BTreeSet<String> {
        &self.gone
    }

    pub(super) fn keep_gone(&mut self, is_kept: impl Fn(&str) -> bool) {
        self.gone.retain(|path| is_kept(path));
    }

    pub(super) fn has_protos(&self) -> bool {
        !self.protos.is_empty()
    }

    pub(super) const fn files<'b>(&'b self, shown: &'b HashSet<String>) -> Old<'b> {
        Old { base: self, shown }
    }

    pub(super) const fn all(&self) -> &Memory {
        &self.files
    }

    pub(super) fn has(&self, path: &str) -> bool {
        self.protos.contains(path)
    }

    pub(super) fn text(&self, path: &str) -> String {
        let bytes = self.files.read(path).ok().flatten().unwrap_or_default();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

fn files_are(count: usize) -> String {
    let are = if count == 1 { "is" } else { "are" };
    format!("{} {are}", crate::style::plural(count, "file"))
}

fn left_out(top: &Path, prefix: &str, repository: Repository) -> Result<HashSet<String>> {
    let mut command = repository.git(top)?;
    _ = command.args(["ls-files", "-z", "-v"]);
    let listing = answer(command, None, 1)?;
    let entries = listing.split(|byte| *byte == 0);
    let left_out = entries.filter_map(|entry| match entry {
        [b'S' | b's' | b'h', b' ', path @ ..] => {
            let path = std::str::from_utf8(path).ok()?;
            Some(path.strip_prefix(prefix)?.to_owned())
        }
        _ => None,
    });
    Ok(left_out.collect())
}

fn tree(mut git: Command, commit: &str, prefix: &str) -> Result<Vec<u8>> {
    _ = git.args([
        "--literal-pathspecs",
        "ls-tree",
        "-r",
        "-z",
        "--full-tree",
        commit,
    ]);
    if !prefix.is_empty() {
        _ = git.arg("--").arg(prefix);
    }
    answer(git, None, 1)
}

fn is_here(path: &Path) -> bool {
    match rasp_write::symlink_metadata(path) {
        Ok(found) if found.is_symlink() => rasp_write::is_file(path),
        Ok(found) if found.is_dir() => false,
        Ok(_) => rasp_write::canonicalize(path).map_or(true, |real| {
            let name = |path: &Path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            };
            let (real, own) = (name(&real), name(path));
            real == own
                || !real
                    .zip(own)
                    .is_some_and(|(real, own)| real.eq_ignore_ascii_case(&own))
        }),
        Err(error) => !matches!(
            error.kind(),
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
        ),
    }
}

pub(super) struct Old<'b> {
    base: &'b Base,
    shown: &'b HashSet<String>,
}

impl Files for Old<'_> {
    fn read(&self, path: &str) -> io::Result<Option<Vec<u8>>> {
        self.base.files.read(path)
    }

    fn list(&self, dir: &str) -> io::Result<Vec<Entry>> {
        self.base.files.list(dir)
    }

    fn real(&self, path: &str) -> io::Result<String> {
        self.base.files.real(path)
    }

    fn is_visible(&self, path: &str, is_dir: bool) -> bool {
        let base = self.base;
        is_dir
            || base.gone.contains(path)
            || (base.protos.contains(path)
                && !base.absent.contains(path)
                && self.shown.contains(path))
    }
}
