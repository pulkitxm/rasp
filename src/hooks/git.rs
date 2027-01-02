use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use anyhow::{Context as _, Result, bail};

pub(crate) fn git(dir: &Path) -> Command {
    let mut command = Command::new("git");
    _ = command
        .current_dir(dir)
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null());
    for name in ["GIT_DIR", "GIT_WORK_TREE"] {
        if let Some(path) = std::env::var_os(name).filter(|path| !path.is_empty())
            && let Ok(path) = std::path::absolute(path)
        {
            _ = command.env(name, path);
        }
    }
    command
}

fn own_repository(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let found = git(dir)
        .args(["rev-parse", "--absolute-git-dir", "--show-toplevel"])
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .ok()
        .filter(|found| found.status.success())?;
    let mut lines = found.stdout.split(|byte| *byte == b'\n').map(name);
    Some((lines.next()?.canonicalize().ok()?, lines.next()?))
}

pub(crate) const LOCAL_VARIABLES: [&str; 9] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_PREFIX",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_QUARANTINE_PATH",
    "GIT_INTERNAL_SUPER_PREFIX",
];

pub(crate) fn temporary_index() -> Option<PathBuf> {
    let named = PathBuf::from(std::env::var_os("GIT_INDEX_FILE")?);
    if named.file_name().is_none_or(|name| name == "index") {
        return None;
    }
    std::path::absolute(named).ok()
}

pub(crate) fn index_behind_a_partial_commit() -> Option<PathBuf> {
    let temporary = temporary_index()?;
    let name = temporary.file_name()?.to_str()?;
    let is_partial = name.starts_with("next-index-");
    let index = temporary.with_file_name("index.lock");
    (is_partial && index.is_file()).then_some(index)
}

pub(crate) const LONGEST_COMMAND: usize = if cfg!(windows) { 28_000 } else { 120_000 };

pub(crate) fn batches<S: AsRef<OsStr>>(items: &[S], room: usize) -> impl Iterator<Item = &[S]> {
    let mut left = items;
    std::iter::from_fn(move || {
        let mut used = 0_usize;
        let fitting = left
            .iter()
            .take_while(|item| {
                used += item.as_ref().len() + 1;
                used <= room
            })
            .count();
        let (part, rest) = left.split_at_checked(fitting.max(1))?;
        left = rest;
        Some(part)
    })
}

pub(crate) fn add(top: &Path, index: Option<&Path>, files: &[PathBuf]) -> Result<()> {
    let add = |options: &[&str], part: &[PathBuf]| {
        let mut command = git(top);
        _ = command
            .args(["--literal-pathspecs", "add", "--update"])
            .args(options)
            .arg("--")
            .args(part);
        if let Some(index) = index {
            _ = command.env("GIT_INDEX_FILE", index);
        }
        command.output().context("cannot run git")
    };
    for part in batches(files, LONGEST_COMMAND) {
        let out = add(&[], part)?;
        if !out.status.success() && !add(&["--sparse"], part)?.status.success() {
            bail!(
                "git cannot stage the fixes of the hook: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
    }
    Ok(())
}

pub(crate) fn finds_the_same(dir: &Path) -> bool {
    std::env::var_os("GIT_DIR").is_none_or(|named| {
        let named = Path::new(&named).canonicalize().ok();
        named.is_some() && own_repository(dir).map(|(own, _)| own) == named
    })
}

pub(crate) fn is_elsewhere(top: &Path, entries: &HashMap<PathBuf, Entry>) -> bool {
    let Some(named) = std::env::var_os("GIT_DIR") else {
        return false;
    };
    let own = own_repository(top)
        .map(|(repository, folder)| (repository, folder.canonicalize().unwrap_or(folder)));
    let same = |found: &Path| {
        Path::new(&named)
            .canonicalize()
            .is_ok_and(|named| named == found)
    };
    if own
        .as_ref()
        .is_some_and(|(repository, folder)| same(repository) && folder == top)
    {
        return false;
    }
    let (mut here, mut seen) = (0_usize, 0_usize);
    for (file, _) in entries.iter().filter(|(_, entry)| !entry.absent_on_purpose) {
        seen += 1;
        here += usize::from(file.symlink_metadata().is_ok());
    }
    let owned_by_another =
        own.is_some_and(|(repository, folder)| !same(&repository) && top.starts_with(folder));
    if owned_by_another {
        here < seen
    } else {
        here * 2 < seen
    }
}

const PROGRAMS: &str = r"^(core\.(fsmonitor|sshcommand|askpass|gitproxy|alternaterefscommand)|filter\..*\.(clean|smudge|process|required)|hook\..*\.command|credential\.(.*\.)?helper|remote\..*\.uploadpack|protocol\.(.*\.)?allow)$";

fn without_program(key: &str, value: &str) -> Vec<String> {
    let (whole, name) = key.rsplit_once('.').unwrap_or((key, ""));
    let section = key.split('.').next().unwrap_or_default();
    match (section, name) {
        ("core", "fsmonitor") if matches!(value, "true" | "false" | "1" | "0") => Vec::new(),
        ("core", "sshcommand") => vec![format!("{key}=ssh")],
        ("filter", "required") => vec![format!("{key}=false")],
        ("filter", _) => vec![format!("{key}="), format!("{whole}.required=false")],
        ("hook", _) => vec![format!("{whole}.enabled=false")],
        ("remote", _) => vec![format!("{key}=git-upload-pack")],
        ("protocol", _) => vec!["protocol.ext.allow=never".to_owned()],
        _ => vec![format!("{key}=")],
    }
}

fn programs_of_the_project(dir: &Path) -> Result<Vec<String>> {
    let ask = |scope: &[&str]| {
        git(dir)
            .arg("config")
            .args(scope)
            .args(["-z", "--get-regexp", PROGRAMS])
            .output()
            .context("cannot run git")
    };
    let mut found = ask(&["--show-scope"])?;
    let has_scopes = found.status.code() != Some(129);
    if !has_scopes {
        found = ask(&[])?;
    }
    let text = String::from_utf8_lossy(&found.stdout);
    let mut fields = text.split_terminator('\0');
    let mut settings = Vec::new();
    while let Some(mut field) = fields.next() {
        if has_scopes {
            let is_own = matches!(field, "local" | "worktree");
            field = fields.next().unwrap_or_default();
            if !is_own {
                continue;
            }
        }
        let (key, value) = field.split_once('\n').unwrap_or((field, "true"));
        if key.contains(['=', char::REPLACEMENT_CHARACTER]) {
            bail!("the git settings of this project hold `{key}`, which rasp cannot turn off");
        }
        settings.extend(without_program(key, value));
    }
    Ok(settings)
}

pub(crate) fn runs_nothing(dir: &Path) -> Result<Vec<String>> {
    type Known = Mutex<HashMap<PathBuf, Arc<[String]>>>;
    static KNOWN: OnceLock<Known> = OnceLock::new();
    let mut known = KNOWN
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let settings = if let Some(settings) = known.get(dir) {
        Arc::clone(settings)
    } else {
        let settings: Arc<[String]> = programs_of_the_project(dir)?.into();
        Arc::clone(known.entry(dir.to_path_buf()).or_insert(settings))
    };
    drop(known);
    Ok(std::iter::once("core.hooksPath=/dev/null")
        .chain(settings.iter().map(String::as_str))
        .flat_map(|setting| ["-c".to_owned(), setting.to_owned()])
        .collect())
}

pub(crate) fn look<S: AsRef<OsStr>>(dir: &Path, args: &[S]) -> Result<Output> {
    let mut command = git(dir);
    _ = command.args(runs_nothing(dir)?);
    answered(command, args)
}

pub(crate) fn look_into_submodules<S: AsRef<OsStr>>(dir: &Path, args: &[S]) -> Result<Output> {
    let mut command = git(dir);
    let mut known = HashSet::new();
    let mut open = vec![dir.to_path_buf()];
    while let Some(folder) = open.pop() {
        if !known.insert(real(&folder)) {
            continue;
        }
        _ = command.args(runs_nothing(&folder)?);
        let listed = look(&folder, &["ls-files", "-z", "-s"])?.stdout;
        let links = listed
            .split(|byte| *byte == 0)
            .filter(|line| line.starts_with(b"160000 "))
            .filter_map(|line| line.splitn(2, |byte| *byte == b'\t').nth(1))
            .map(|path| folder.join(name(path)));
        open.extend(links.filter(|link| link.join(".git").symlink_metadata().is_ok()));
    }
    answered(command, args)
}

pub(crate) fn output<S: AsRef<OsStr>>(dir: &Path, args: &[S]) -> Result<Vec<u8>> {
    Ok(answered(git(dir), args)?.stdout)
}

fn answered<S: AsRef<OsStr>>(mut command: Command, args: &[S]) -> Result<Output> {
    let out = command
        .arg("--literal-pathspecs")
        .args(args)
        .output()
        .context("cannot run git")?;
    if !out.status.success() {
        let args: Vec<_> = args
            .iter()
            .map(|arg| arg.as_ref().to_string_lossy())
            .collect();
        bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(out)
}

pub(crate) fn merge(dir: &Path, [ours, base, theirs]: [&Path; 3]) -> Result<Vec<u8>> {
    let sides = [ours, base, theirs].map(Path::as_os_str);
    let out = git(dir)
        .args(["merge-file", "--quiet", "--stdout"])
        .args(sides)
        .output()
        .context("cannot run git")?;
    if !out.status.success() {
        bail!("the edits touch the same lines");
    }
    Ok(out.stdout)
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Entry {
    pub(crate) absent_on_purpose: bool,
    pub(crate) regular: bool,
}

pub(crate) fn index(top: &Path) -> Result<HashMap<PathBuf, Entry>> {
    Ok(look(top, &["ls-files", "-z", "-v", "-s"])?
        .stdout
        .split(|byte| *byte == 0)
        .filter_map(|line| {
            let tab = line.iter().position(|byte| *byte == b'\t')?;
            let (head, path) = line.split_at_checked(tab)?;
            let entry = Entry {
                absent_on_purpose: !head.starts_with(b"H "),
                regular: head.get(2..).is_some_and(|mode| mode.starts_with(b"100")),
            };
            Some((top.join(name(path.get(1..)?)), entry))
        })
        .collect())
}

pub(crate) fn staged(top: &Path, file: &Path) -> Result<Vec<u8>> {
    let mut object = OsString::from(":0:");
    object.push(crate::slash::path_buf(inside(top, file)));
    Ok(look(top, &[OsStr::new("cat-file"), OsStr::new("blob"), &object])?.stdout)
}

pub(crate) fn ignored_or_filtered(top: &Path, file: &Path) -> Result<bool> {
    let file = inside(top, file).as_os_str();
    let ignored = git(top)
        .args(runs_nothing(top)?)
        .args(["check-ignore", "-q", "--no-index", "--"])
        .arg(Path::new(".").join(file))
        .env_remove("GIT_LITERAL_PATHSPECS")
        .stderr(std::process::Stdio::null())
        .status()
        .context("cannot run git")?;
    let named = ["filter", "working-tree-encoding"].map(OsStr::new);
    let attributes = look(
        top,
        &[
            OsStr::new("check-attr"),
            OsStr::new("-z"),
            named[0],
            named[1],
            OsStr::new("--"),
            file,
        ],
    )?
    .stdout;
    Ok(ignored.success()
        || attributes
            .split(|byte| *byte == 0)
            .skip(2)
            .step_by(3)
            .any(|value| !matches!(value, b"unspecified" | b"unset")))
}

pub(crate) fn is_in_lfs(file: &Path) -> bool {
    let (Some(folder), Some(name)) = (file.parent(), file.file_name()) else {
        return false;
    };
    let words = ["check-attr", "-z", "filter", "--"].map(OsStr::new);
    output(folder, &[&words[..], &[name]].concat())
        .is_ok_and(|told| told.split(|byte| *byte == 0).nth(2) == Some(b"lfs"))
}

fn inside<'a>(top: &Path, file: &'a Path) -> &'a Path {
    file.strip_prefix(top).unwrap_or(file)
}

pub(crate) fn work_tree(dir: &Path) -> Result<PathBuf> {
    let plain = || {
        let top = output(dir, &["rev-parse", "--show-toplevel"])?;
        Ok(name(top.strip_suffix(b"\n").unwrap_or(&top)))
    };
    let Some(repository) = std::env::var_os("GIT_DIR") else {
        return plain();
    };
    if std::env::var_os("GIT_WORK_TREE").is_some() {
        return plain();
    }
    match own_repository(dir) {
        Some((own, top))
            if Path::new(&repository)
                .canonicalize()
                .is_ok_and(|named| named == own) =>
        {
            Ok(top)
        }
        _ => plain(),
    }
}

pub(crate) fn text(dir: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8_lossy(&output(dir, args)?)
        .trim()
        .to_owned())
}

pub(crate) fn succeeds(dir: &Path, args: &[&str]) -> bool {
    git(dir)
        .arg("--literal-pathspecs")
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(unix)]
pub(crate) fn name(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt as _;
    PathBuf::from(OsStr::from_bytes(bytes))
}

#[cfg(not(unix))]
pub(crate) fn name(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

pub(crate) fn names<S: AsRef<OsStr>>(dir: &Path, args: &[S]) -> Result<Vec<PathBuf>> {
    Ok(output(dir, args)?
        .split(|byte| *byte == 0)
        .filter(|item| !item.is_empty())
        .map(name)
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    File,
    Link,
    Submodule,
}

#[derive(Debug, Clone)]
pub(crate) struct Staged {
    pub(crate) path: PathBuf,
    pub(crate) kind: Kind,
}

pub(crate) fn staged_entries(top: &Path) -> Result<Vec<Staged>> {
    let args = [
        "diff",
        "--cached",
        "--raw",
        "-z",
        "--no-renames",
        "--diff-filter=d",
    ];
    let found = look(top, &args)?.stdout;
    let items: Vec<&[u8]> = found.split(|byte| *byte == 0).collect();
    Ok(items
        .as_chunks()
        .0
        .iter()
        .filter_map(|[told, path]| {
            let kind = match told.split(|byte| *byte == b' ').nth(1)? {
                b"100644" | b"100755" => Kind::File,
                b"120000" => Kind::Link,
                b"160000" => Kind::Submodule,
                _ => return None,
            };
            let path = name(path);
            Some(Staged { path, kind })
        })
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unlike {
    Edited,
    Unmerged,
}

const MOST_NAMED: usize = 200;

pub(crate) fn unlike_the_index(top: &Path, files: &[PathBuf]) -> Result<Vec<(Unlike, PathBuf)>> {
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let args = [
        "-c",
        "core.fileMode=false",
        "diff",
        "-z",
        "--name-status",
        "--no-renames",
        "--ignore-submodules=all",
        "--",
    ];
    let mut args: Vec<OsString> = args.iter().map(OsString::from).collect();
    if files.len() <= MOST_NAMED {
        args.extend(files.iter().map(|file| inside(top, file).into()));
    }
    let found = look(top, &args)?.stdout;
    let items: Vec<&[u8]> = found.split(|byte| *byte == 0).collect();
    let mut unlike: Vec<(Unlike, PathBuf)> = Vec::new();
    for [status, path] in items.as_chunks().0 {
        let how = match *status {
            b"U" => Unlike::Unmerged,
            b"M" => Unlike::Edited,
            _ => continue,
        };
        let file = top.join(name(path));
        if unlike.last().is_none_or(|(_, last)| *last != file) {
            unlike.push((how, file));
        }
    }
    let files: HashSet<&PathBuf> = files.iter().collect();
    unlike.retain(|(_, file)| files.contains(file));
    Ok(unlike)
}

pub(crate) fn paths(dir: &Path, args: &[&str]) -> Result<Vec<String>> {
    Ok(listed(&output(dir, args)?))
}

pub(crate) fn listed(names: &[u8]) -> Vec<String> {
    names
        .split(|b| *b == 0)
        .filter(|item| !item.is_empty())
        .map(|item| String::from_utf8_lossy(item).into_owned())
        .collect()
}

pub(crate) fn ignored(dir: &Path, files: &[&str]) -> Result<Vec<String>> {
    let mut asked = git(dir)
        .args(["check-ignore", "--stdin", "-z"])
        .env_remove("GIT_LITERAL_PATHSPECS")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .context("cannot run git")?;
    if let Some(mut stdin) = asked.stdin.take() {
        let mut all = files.join("\0");
        all.push('\0');
        let write = move || drop(std::io::Write::write_all(&mut stdin, all.as_bytes()));
        if let Err(error) = std::thread::Builder::new().spawn(write) {
            drop(asked.kill());
            drop(asked.wait());
            return Err(error).context("cannot start a thread that writes to git");
        }
    }
    let out = asked.wait_with_output().context("cannot run git")?;
    if !matches!(out.status.code(), Some(0 | 1)) {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(out
        .stdout
        .split(|byte| *byte == 0)
        .filter(|item| !item.is_empty())
        .map(|item| String::from_utf8_lossy(item).into_owned())
        .collect())
}

pub(crate) fn ignores(dir: &Path, path: &str) -> bool {
    ignored(dir, &[path]).is_ok_and(|ignored| !ignored.is_empty())
}

pub(crate) fn paths_of_a_submodule(dir: &Path, args: &[&str]) -> Result<Vec<String>> {
    let mut command = git(dir);
    for name in LOCAL_VARIABLES {
        _ = command.env_remove(name);
    }
    let out = command.args(args).output().context("cannot run git")?;
    if !out.status.success() {
        bail!("git {} failed in {}", args.join(" "), dir.display());
    }
    Ok(out
        .stdout
        .split(|byte| *byte == 0)
        .filter(|item| !item.is_empty())
        .map(|item| String::from_utf8_lossy(item).into_owned())
        .collect())
}

pub(crate) fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

pub(crate) fn toplevel(dir: &Path) -> Result<PathBuf> {
    work_tree(dir).map_err(|error| {
        if format!("{error:#}").contains("not a git repository") {
            anyhow::anyhow!("not inside a git work tree")
        } else {
            error
        }
    })
}

pub(crate) fn git_path(top: &Path, inside: &str) -> Result<PathBuf> {
    let told = output(top, &["rev-parse", "--git-path", inside])?;
    let path = name(told.strip_suffix(b"\n").unwrap_or(&told));
    Ok(if path.is_absolute() {
        path
    } else {
        top.join(path)
    })
}

pub(crate) fn hooks_dir(top: &Path) -> Result<PathBuf> {
    git_path(top, "hooks")
}

pub(crate) fn config(top: &Path, key: &str) -> Option<String> {
    text(top, &["config", "--get", key])
        .ok()
        .filter(|value| !value.is_empty())
}
