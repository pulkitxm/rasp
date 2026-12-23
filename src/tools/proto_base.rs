use std::collections::{BTreeSet, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex, PoisonError};

use anyhow::{Context as _, Result, anyhow, bail};
use ignore::Match;
use ignore::gitignore::Gitignore;
use rasp_infra::buf::{Entry, Files, Memory};

use super::infra::note;
use super::proto::is_proto;
use crate::child::Limits;
use crate::hooks::git;

const CONFIGS: [&str; 3] = ["buf.yaml", "buf.work.yaml", "buf.mod"];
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
    pub(super) gone: BTreeSet<String>,
}

type Known = HashMap<(PathBuf, String, Repository), Arc<Result<Base, String>>>;

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

pub(super) fn base(
    root: &Path,
    reference: &str,
    repository: Repository,
) -> Arc<Result<Base, String>> {
    let key = (root.to_path_buf(), reference.to_owned(), repository);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let found = known.get_or_insert_default().entry(key).or_insert_with(|| {
        let base = Base::read(root, reference, repository);
        Arc::new(base.map_err(|error| format!("{error:#}")))
    });
    let found = Arc::clone(found);
    drop(known);
    found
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

fn run(command: &mut Command, input: Option<&str>, files: usize) -> Result<Output> {
    _ = command.env("GIT_TERMINAL_PROMPT", "0");
    crate::child::output(command, input, Limits::per_batch(files)).context("cannot run git")
}

const OWN_NAMES: [&str; 8] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_DIR",
    "GIT_INDEX_FILE",
    "GIT_NAMESPACE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PREFIX",
    "GIT_WORK_TREE",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Repository {
    Own,
    Other,
}

impl Repository {
    pub(super) fn of(home: &Path, project: &Path) -> Self {
        let tree = std::env::var_os("GIT_WORK_TREE").map(PathBuf::from);
        let is_in_tree = tree
            .and_then(|tree| tree.canonicalize().ok())
            .is_some_and(|tree| home.starts_with(tree));
        let has_own = || home.ancestors().any(|dir| dir.join(".git").exists());
        if home == project || (is_in_tree && !has_own()) {
            Self::Own
        } else {
            Self::Other
        }
    }

    fn git(self, dir: &Path) -> Command {
        let mut command = quiet(dir);
        if self == Self::Other {
            for name in OWN_NAMES {
                _ = command.env_remove(name);
            }
        }
        command
    }

    fn top(self, dir: &Path) -> Result<PathBuf> {
        if self == Self::Own {
            return git::toplevel(dir);
        }
        let mut command = self.git(dir);
        _ = command.args(["rev-parse", "--show-toplevel"]);
        let top = answer(command, None, 1)?;
        Ok(git::name(top.strip_suffix(b"\n").unwrap_or(&top)))
    }
}

fn quiet(dir: &Path) -> Command {
    let mut command = git::git(dir);
    _ = command
        .args(["-c", "core.fsmonitor=false"])
        .args(["-c", "safe.bareRepository=explicit"])
        .env("GIT_ALLOW_PROTOCOL", "none")
        .env("GIT_NO_LAZY_FETCH", "1");
    command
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
    let mut command = repository.git(top);
    let name = format!("{reference}^{{commit}}");
    _ = command.args(["rev-parse", "--verify", "--quiet", &name]);
    let output = run(&mut command, None, 1).ok()?;
    let id = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| id.trim().to_owned())
}

fn is_shallow(top: &Path, repository: Repository) -> bool {
    let mut command = repository.git(top);
    _ = command.args(["rev-parse", "--is-shallow-repository"]);
    answer(command, None, 1).is_ok_and(|answer| answer.trim_ascii() == b"true")
}

pub(super) fn commit(root: &Path, reference: &str, repository: Repository) -> Result<String> {
    if reference.is_empty() || reference.starts_with('-') {
        bail!("`{reference}` is not a git revision");
    }
    let top = repository.top(root)?;
    if let Some(found) = resolve(&top, reference, repository) {
        return Ok(found);
    }
    let mut command = repository.git(&top);
    _ = command.args(["rev-parse", "--git-dir"]);
    drop(answer(command, None, 1)?);
    let remote = format!("origin/{reference}");
    let mut message = format!("`{reference}` is not a commit in this repository");
    if resolve(&top, &remote, repository).is_some() {
        message = format!("{message}, but `{remote}` is");
    } else if is_shallow(&top, repository) {
        message = format!("{message}, which has only a part of the history, so fetch it first");
    }
    Err(anyhow!(message))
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
    fn read(root: &Path, reference: &str, repository: Repository) -> Result<Self> {
        let commit = commit(root, reference, repository)?;
        let top = repository.top(root)?;
        let top = top.canonicalize().unwrap_or(top);
        let prefix = match crate::engine::relative(&top, root) {
            prefix if prefix.is_empty() => prefix,
            prefix => format!("{prefix}/"),
        };
        let mut base = Self::default();
        let mut submodules = Vec::new();
        let listing = tree(repository.git(&top), &commit, prefix.trim_end_matches('/'))?;
        let found = objects(&listing, &prefix, "", &mut submodules);
        base.add(repository.git(&top), found)?;
        base.submodules(root, submodules, reference)?;
        base.note_unread(reference);
        base.compare(root, &top, repository)?;
        Ok(base)
    }

    fn add(&mut self, git: Command, objects: Vec<Object>) -> Result<()> {
        let contents = contents(git, &objects)?;
        for (object, content) in objects.into_iter().zip(contents) {
            if is_proto(object.path.rsplit('/').next().unwrap_or_default()) {
                _ = self.protos.insert(object.path.clone());
            }
            if !object.is_link {
                self.files.add(object.path, content);
            } else if content.len() <= MAX_LINK
                && let Ok(target) = String::from_utf8(content)
            {
                self.files.link(object.path, target);
            }
        }
        Ok(())
    }

    fn submodules(
        &mut self,
        root: &Path,
        mut waiting: Vec<Submodule>,
        reference: &str,
    ) -> Result<()> {
        for _ in 0..MAX_SUBMODULES {
            let Some(Submodule { path, commit }) = waiting.pop() else {
                return Ok(());
            };
            let dir = root.join(&path);
            let git = || Repository::Other.git(&dir);
            let above = format!("{path}/");
            let listing = dir
                .join(".git")
                .exists()
                .then(|| tree(git(), &commit, "").ok())
                .flatten();
            if let Some(listing) = listing {
                let found = objects(&listing, "", &above, &mut waiting);
                self.add(git(), found)?;
            } else if dir
                .read_dir()
                .map_or(true, |mut inside| inside.next().is_some())
            {
                note(format!(
                    "the files that the submodule {path} had at `{reference}` are not here, so changes in them are not reported"
                ));
            }
        }
        bail!("there are more than {MAX_SUBMODULES} submodules")
    }

    fn compare(&mut self, root: &Path, top: &Path, repository: Repository) -> Result<()> {
        let absent = self.protos.iter();
        self.absent = absent
            .filter(|path| !is_here(&root.join(path)) && self.can_read(path))
            .cloned()
            .collect();
        self.note_linked(root);
        let ignored = ignored(root, top, &self.absent, repository)?;
        let gone = self.absent.iter().filter(|path| !ignored.contains(*path));
        self.gone = gone.cloned().collect();
        if self.gone.is_empty() {
            return Ok(());
        }
        let left_out = left_out(top, repository)?;
        let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let is_sparse = |path: &String| left_out.contains(&root.join(path));
        let sparse: BTreeSet<String> = self
            .gone
            .iter()
            .filter(|path| is_sparse(path))
            .cloned()
            .collect();
        if let Some(first) = sparse.first() {
            let files = if sparse.len() == 1 {
                "file is"
            } else {
                "files are"
            };
            note(format!(
                "{} {files} left out of this checkout and not compared, the first is {first}",
                sparse.len()
            ));
            self.gone = self.gone.difference(&sparse).cloned().collect();
        }
        Ok(())
    }

    fn can_read(&self, path: &str) -> bool {
        !matches!(self.files.read(path), Ok(None))
    }

    fn note_unread(&self, reference: &str) {
        for path in self.protos.iter().filter(|path| !self.can_read(path)) {
            note(format!(
                "{path} was a link at `{reference}` and led to no .proto file of the project folder, so changes in it are not reported"
            ));
        }
    }

    fn note_linked(&self, root: &Path) {
        let mut links: HashMap<PathBuf, bool> = HashMap::new();
        let mut linked = self.protos.difference(&self.absent).filter(|path| {
            Path::new(path).ancestors().skip(1).any(|dir| {
                if dir.as_os_str().is_empty() {
                    return false;
                }
                let is_link = || root.join(dir).is_symlink();
                *links.entry(dir.to_path_buf()).or_insert_with(is_link)
            })
        });
        if let Some(first) = linked.next() {
            let files = match linked.count() {
                0 => "1 file is".to_owned(),
                more => format!("{} files are", more + 1),
            };
            note(format!(
                "{files} behind a link now and not compared at the old path, the first is {first}"
            ));
        }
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

fn left_out(top: &Path, repository: Repository) -> Result<HashSet<PathBuf>> {
    let mut command = repository.git(top);
    _ = command.args(["ls-files", "-z", "-v"]);
    let listing = answer(command, None, 1)?;
    let entries = listing.split(|byte| *byte == 0);
    let left_out = entries.filter_map(|entry| match entry {
        [b'S' | b's' | b'h', b' ', path @ ..] => Some(top.join(git::name(path))),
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
    match path.symlink_metadata() {
        Ok(found) if found.is_symlink() => path.is_file(),
        Ok(found) if found.is_dir() => false,
        Ok(_) => path.canonicalize().map_or(true, |real| {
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

fn ignored(
    root: &Path,
    top: &Path,
    paths: &BTreeSet<String>,
    repository: Repository,
) -> Result<HashSet<String>> {
    let mut rules: HashMap<PathBuf, Gitignore> = HashMap::new();
    let mut output = HashSet::new();
    let mut asked = String::new();
    for path in paths {
        let file = root.join(path);
        let mut verdict = Match::None;
        for dir in file.ancestors().skip(1) {
            let rules = rules
                .entry(dir.to_path_buf())
                .or_insert_with(|| Gitignore::new(dir.join(".ignore")).0);
            if !rules.is_empty() {
                verdict = rules.matched_path_or_any_parents(&file, false).map(|_| ());
            }
            if !verdict.is_none() {
                break;
            }
        }
        let is_linked = || {
            let folders = file.ancestors().skip(1);
            folders.take_while(|dir| *dir != top).any(Path::is_symlink)
        };
        if verdict.is_ignore() {
            _ = output.insert(path.clone());
        } else if !verdict.is_whitelist() && !is_linked() {
            asked.push_str("./");
            asked.push_str(path);
            asked.push('\0');
        }
    }
    if asked.is_empty() {
        return Ok(output);
    }
    let mut command = repository.git(root);
    _ = command
        .args(["check-ignore", "-z", "--stdin", "--no-index"])
        .env_remove("GIT_LITERAL_PATHSPECS");
    let answer = run(&mut command, Some(&asked), 1)?;
    if !matches!(answer.status.code(), Some(0 | 1)) {
        bail!("git check-ignore stopped: {}", super::reason(&answer));
    }
    let found = answer.stdout.split(|byte| *byte == 0);
    output.extend(
        found
            .filter_map(|path| std::str::from_utf8(path).ok()?.strip_prefix("./"))
            .map(str::to_owned),
    );
    Ok(output)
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
