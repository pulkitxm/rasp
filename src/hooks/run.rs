use std::borrow::Cow;
use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
#[cfg(unix)]
use std::fmt::Write as _;
use std::io::{IsTerminal as _, Read, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use globset::GlobSet;
use regex::Regex;

use super::config::{GIT_HOOKS, HookCommand, HookConfig, Skip, SkipWhen};
use super::unstaged::{self, Turn, Unstaged};
use super::{commit_msg, git};
use crate::config;
use crate::process_tree::ProcessTree;
use crate::style::{self, Style};

static INTERRUPTED: LazyLock<Arc<AtomicBool>> = LazyLock::new(Arc::default);

const INDEX_CHANGED: &str = "post-index-change";
const STDIN_HOOKS: &[&str] = &["pre-push", "post-rewrite", "reference-transaction"];
const STAGED_HOOKS: &[&str] = &[
    "pre-commit",
    "pre-merge-commit",
    "prepare-commit-msg",
    "commit-msg",
];

fn is_zero(sha: &str) -> bool {
    sha.bytes().all(|byte| byte == b'0')
}

#[derive(Debug)]
pub(crate) struct Options {
    pub(crate) hook: String,
    pub(crate) args: Vec<String>,
    pub(crate) all_files: bool,
}

#[derive(Debug)]
enum Skipping {
    All,
    Names(BTreeSet<String>),
}

impl Skipping {
    fn from_env() -> Option<Self> {
        let value = std::env::var("RASP_SKIP_HOOKS").ok()?;
        let value = value.trim();
        if value.is_empty() || value == "0" || value.eq_ignore_ascii_case("false") {
            return None;
        }
        if ["1", "true", "all", "*"]
            .iter()
            .any(|all| value.eq_ignore_ascii_case(all))
        {
            return Some(Self::All);
        }
        Some(Self::Names(
            value
                .split(',')
                .map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty())
                .collect(),
        ))
    }

    fn skips(&self, name: &str) -> bool {
        match self {
            Self::All => true,
            Self::Names(names) => names.contains(name),
        }
    }
}

#[derive(Debug, Default)]
struct Lists {
    staged: Option<Vec<git::Staged>>,
    all: Option<Vec<PathBuf>>,
    push: Option<Vec<PathBuf>>,
    natural: Option<Vec<PathBuf>>,
    set_aside: BTreeSet<PathBuf>,
}

#[derive(Debug)]
struct Context<'a> {
    top: &'a Path,
    hook: &'a str,
    args: &'a [String],
    stdin: Option<Vec<u8>>,
    has_no_refs: bool,
    all_files: bool,
}

impl Context<'_> {
    fn existing(&self, files: Vec<PathBuf>) -> Vec<PathBuf> {
        let mut seen = BTreeSet::new();
        files
            .into_iter()
            .filter(|file| self.top.join(file).exists())
            .filter(|file| seen.insert(file.clone()))
            .collect()
    }

    fn entries(&self, lists: &mut Lists) -> Result<Vec<git::Staged>> {
        if lists.staged.is_none() {
            lists.staged = Some(git::staged_entries(self.top)?);
        }
        Ok(lists.staged.clone().unwrap_or_default())
    }

    fn staged(&self, lists: &mut Lists) -> Result<Vec<PathBuf>> {
        let entries = self.entries(lists)?;
        Ok(entries.into_iter().map(|entry| entry.path).collect())
    }

    fn only_files(
        &self,
        lists: &mut Lists,
        chosen: Vec<(PathBuf, PathBuf)>,
    ) -> Result<Vec<(PathBuf, PathBuf)>> {
        let staged: BTreeMap<PathBuf, git::Kind> = if STAGED_HOOKS.contains(&self.hook) {
            let entries = self.entries(lists)?.into_iter();
            entries.map(|entry| (entry.path, entry.kind)).collect()
        } else {
            BTreeMap::new()
        };
        let is_file = |file: &PathBuf| {
            staged.get(file).map_or_else(
                || {
                    let found = self.top.join(file).symlink_metadata();
                    found.is_ok_and(|found| found.is_file())
                },
                |kind| *kind == git::Kind::File,
            )
        };
        Ok(chosen
            .into_iter()
            .filter(|(file, _)| is_file(file))
            .collect())
    }

    fn all(&self, lists: &mut Lists) -> Result<Vec<PathBuf>> {
        if lists.all.is_none() {
            let files = git::names(self.top, &["ls-files", "-z", "--cached"])?;
            lists.all = Some(self.existing(files));
        }
        Ok(lists.all.clone().unwrap_or_default())
    }

    fn push(&self, lists: &mut Lists) -> Result<Vec<PathBuf>> {
        if lists.push.is_none() {
            let files = self.push_files()?;
            lists.push = Some(self.existing(files));
        }
        Ok(lists.push.clone().unwrap_or_default())
    }

    fn push_files(&self) -> Result<Vec<PathBuf>> {
        let refs = self
            .stdin
            .as_deref()
            .map_or_default(String::from_utf8_lossy);
        let mut files = Vec::new();
        let mut any = false;
        for line in refs.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            let [_, local, _, remote] = parts.as_slice() else {
                continue;
            };
            any = true;
            if is_zero(local) {
                continue;
            }
            if !is_zero(remote) && git::succeeds(self.top, &["cat-file", "-e", remote]) {
                files.extend(git::names(
                    self.top,
                    &["diff", "--name-only", "-z", remote, local, "--"],
                )?);
            } else {
                files.extend(new_commit_files(self.top, local)?);
            }
        }
        if !any {
            if git::succeeds(self.top, &["rev-parse", "--verify", "-q", "@{upstream}"]) {
                files.extend(git::names(
                    self.top,
                    &["diff", "--name-only", "-z", "@{upstream}...HEAD", "--"],
                )?);
            } else {
                files.extend(new_commit_files(self.top, "HEAD")?);
            }
        }
        Ok(files)
    }

    fn only_deletes_refs(&self) -> bool {
        let refs = self
            .stdin
            .as_deref()
            .filter(|_| self.hook == "pre-push")
            .map_or_default(String::from_utf8_lossy);
        let mut pushed = refs
            .lines()
            .filter_map(|line| line.split_whitespace().nth(1))
            .peekable();
        pushed.peek().is_some() && pushed.all(is_zero)
    }

    fn amended(&self) -> Option<[String; 2]> {
        let is_amend = self.hook == "post-rewrite"
            && self.args.first().is_some_and(|command| command == "amend");
        let told = String::from_utf8_lossy(self.stdin.as_deref().filter(|_| is_amend)?);
        let mut words = told.split_whitespace().map(str::to_owned);
        Some([words.next()?, words.next()?])
    }

    fn natural(&self, lists: &mut Lists) -> Result<Vec<PathBuf>> {
        if let Some(files) = &lists.natural {
            return Ok(files.clone());
        }
        let files = if self.all_files {
            self.all(lists)?
        } else if STAGED_HOOKS.contains(&self.hook) {
            self.staged(lists)?
        } else if self.hook == "pre-push" {
            self.push(lists)?
        } else if self.hook == "post-checkout" {
            match self.args {
                [previous, next, flag, ..] if flag == "1" && previous != next => {
                    if is_zero(previous) {
                        self.all(lists)?
                    } else {
                        let changed = git::names(
                            self.top,
                            &["diff", "--name-only", "-z", previous, next, "--"],
                        )?;
                        self.existing(changed)
                    }
                }
                _ => Vec::new(),
            }
        } else if let Some([old, new]) = self.amended() {
            let args = ["diff", "--name-only", "-z", &old, &new, "--"];
            self.existing(git::names(self.top, &args)?)
        } else if matches!(self.hook, "post-merge" | "post-rewrite") {
            if git::succeeds(self.top, &["rev-parse", "--verify", "-q", "ORIG_HEAD"]) {
                let changed = git::names(
                    self.top,
                    &["diff", "--name-only", "-z", "ORIG_HEAD", "HEAD", "--"],
                )?;
                self.existing(changed)
            } else {
                Vec::new()
            }
        } else {
            self.all(lists)?
        };
        lists.natural = Some(files.clone());
        Ok(files)
    }
}

fn new_commit_files(top: &Path, tip: &str) -> Result<Vec<PathBuf>> {
    git::names(
        top,
        &[
            "log",
            "-c",
            "--name-only",
            "--format=",
            "-z",
            tip,
            "--not",
            "--remotes",
            "--",
        ],
    )
}

#[derive(Debug)]
struct Filter {
    root: Option<String>,
    glob: Option<GlobSet>,
    shebang: Vec<String>,
    exclude: Option<GlobSet>,
    regex: Option<Regex>,
    exclude_regex: Option<Regex>,
}

impl Filter {
    fn new(command: &HookCommand) -> Result<Self> {
        let root = command
            .root
            .as_ref()
            .map(|root| root.trim_matches('/').trim_start_matches("./").to_owned())
            .filter(|root| !root.is_empty() && root != ".");
        let set = |patterns: &[String]| -> Result<Option<GlobSet>> {
            if patterns.is_empty() {
                Ok(None)
            } else {
                Ok(Some(config::globset(patterns)?))
            }
        };
        let compile = |pattern: &Option<String>| -> Result<Option<Regex>> {
            pattern
                .as_deref()
                .map(|p| Regex::new(p).with_context(|| format!("bad regex `{p}`")))
                .transpose()
        };
        Ok(Self {
            root,
            glob: set(&command.glob)?,
            shebang: command.shebang.clone(),
            exclude: set(&command.exclude)?,
            regex: compile(&command.regex)?,
            exclude_regex: compile(&command.exclude_regex)?,
        })
    }

    const fn active(&self) -> bool {
        self.root.is_some()
            || self.glob.is_some()
            || !self.shebang.is_empty()
            || self.exclude.is_some()
            || self.regex.is_some()
            || self.exclude_regex.is_some()
    }

    fn relative<'f>(&self, file: &'f Path) -> Option<&'f Path> {
        self.root.as_ref().map_or(Some(file), |root| {
            let inside = file.strip_prefix(root).ok()?;
            (!inside.as_os_str().is_empty()).then_some(inside)
        })
    }

    fn selects(&self, script: Script<'_>, relative: &Path) -> Result<bool> {
        if self
            .glob
            .as_ref()
            .is_some_and(|glob| glob.is_match(relative))
        {
            return Ok(true);
        }
        if self.shebang.is_empty() {
            return Ok(self.glob.is_none());
        }
        Ok(script
            .head()?
            .as_deref()
            .and_then(interpreter)
            .is_some_and(|program| runs_one_of(&program, &self.shebang)))
    }

    fn apply(
        &self,
        top: &Path,
        set_aside: &BTreeSet<PathBuf>,
        files: &[PathBuf],
    ) -> Result<Vec<(PathBuf, PathBuf)>> {
        let mut chosen = Vec::new();
        for file in files {
            let Some(relative) = self.relative(file) else {
                continue;
            };
            let script = Script {
                top,
                file,
                staged: set_aside.contains(file),
            };
            let name = file.to_string_lossy();
            let keep = self.exclude.as_ref().is_none_or(|g| !g.is_match(relative))
                && self.regex.as_ref().is_none_or(|r| r.is_match(&name))
                && self
                    .exclude_regex
                    .as_ref()
                    .is_none_or(|r| !r.is_match(&name))
                && self.selects(script, relative)?;
            if keep {
                chosen.push((file.clone(), relative.to_owned()));
            }
        }
        Ok(chosen)
    }
}

#[derive(Clone, Copy)]
struct Script<'a> {
    top: &'a Path,
    file: &'a Path,
    staged: bool,
}

impl Script<'_> {
    fn head(self) -> Result<Option<Vec<u8>>> {
        let path = self.top.join(self.file);
        if path.extension().is_some() {
            return Ok(None);
        }
        if self.staged {
            let args = ["ls-files", "-s", "-z", "--"].map(OsStr::new);
            let entry = git::output(self.top, &[&args[..], &[self.file.as_os_str()]].concat())?;
            let runs = entry.starts_with(if cfg!(unix) { b"100755 " } else { b"100" });
            return runs.then(|| git::staged(self.top, &path)).transpose();
        }
        let unreadable = || format!("cannot read {}", path.display());
        let meta = match std::fs::symlink_metadata(&path) {
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                return Ok(None);
            }
            meta => meta.with_context(unreadable)?,
        };
        if !meta.is_file() || !is_executable(&meta) {
            return Ok(None);
        }
        let mut head = Vec::new();
        let read = rasp_write::once_let_go(&path, || {
            head.clear();
            std::fs::File::open(&path)?.take(512).read_to_end(&mut head)
        });
        _ = read.with_context(unreadable)?;
        Ok(Some(head))
    }
}

#[cfg(unix)]
fn is_executable(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
const fn is_executable(_: &std::fs::Metadata) -> bool {
    true
}

fn interpreter(head: &[u8]) -> Option<String> {
    let line = head.strip_prefix(b"#!")?.split(|b| *b == b'\n').next()?;
    let line = String::from_utf8_lossy(line);
    let mut words = line.split_whitespace().peekable();
    let mut program = words.next()?;
    if program == "/usr/bin/env" {
        _ = words.next_if_eq(&"-S");
        program = words.next()?;
    }
    program.rsplit('/').next().map(str::to_owned)
}

fn runs_one_of(program: &str, wanted: &[String]) -> bool {
    std::iter::successors(Some(program), |name| Some(name.rsplit_once('.')?.0)).any(|name| {
        let unversioned = name.trim_end_matches(|c: char| c.is_ascii_digit());
        wanted
            .iter()
            .map(|wanted| wanted.rsplit('/').next().unwrap_or(wanted))
            .any(|wanted| wanted == name || wanted == unversioned)
    })
}

pub(crate) fn quote(value: &str) -> String {
    if !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./=:@+,%".contains(&b))
    {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', r"'\''"))
    }
}

fn never_an_option(name: &Path) -> Cow<'_, Path> {
    if name.as_os_str().as_encoded_bytes().starts_with(b"-") {
        Path::new(".").join(name).into()
    } else {
        name.into()
    }
}

#[cfg(unix)]
fn quote_name(name: &Path) -> String {
    use std::os::unix::ffi::OsStrExt as _;
    if let Some(name) = name.to_str() {
        return quote(name);
    }
    let mut quoted = String::new();
    for part in name.as_os_str().as_bytes().utf8_chunks() {
        if !part.valid().is_empty() {
            quoted.push_str(&quote(part.valid()));
        }
        for byte in part.invalid() {
            _ = write!(quoted, "\"$(printf '\\{byte:03o}')\"");
        }
    }
    quoted
}

#[cfg(not(unix))]
fn quote_name(name: &Path) -> String {
    quote(&name.to_string_lossy())
}

fn within_the_limit(
    run: &str,
    files: &BTreeMap<&str, Vec<String>>,
    args: &[String],
) -> Vec<String> {
    let whole = filled(run, files, args);
    let length = |files: &[String]| files.iter().map(|file| file.len() + 1).sum::<usize>();
    let longest = files.iter().max_by_key(|(_, files)| length(files));
    let Some((name, names)) = longest.filter(|_| whole.len() > git::LONGEST_COMMAND) else {
        return vec![whole];
    };
    let times = placeholders(run)
        .iter()
        .filter(|(_, other)| other == name)
        .count();
    let others = whole.len().saturating_sub(times * length(names));
    let room = git::LONGEST_COMMAND
        .saturating_sub(others)
        .div_euclid(times.max(1));
    if room == 0 {
        return vec![whole];
    }
    git::batches(names, room)
        .map(|part| {
            let mut parts = files.clone();
            drop(parts.insert(name, part.to_vec()));
            filled(run, &parts, args)
        })
        .collect()
}

#[derive(Debug)]
enum Plan {
    Skip(String),
    Run(Prepared),
}

#[derive(Debug)]
struct Prepared {
    scripts: Vec<String>,
    dir: PathBuf,
    env: Vec<(String, String)>,
    restage: Vec<PathBuf>,
}

const FILE_PLACEHOLDERS: &[&str] = &["staged_files", "push_files", "all_files", "files"];

fn placeholders(script: &str) -> Vec<(std::ops::Range<usize>, &str)> {
    static NAME: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"\{((?:staged_|push_|all_)?files|[0-9])\}").ok());
    NAME.as_ref()
        .into_iter()
        .flat_map(|regex| regex.captures_iter(script))
        .filter_map(|found| Some((found.get(0)?.range(), found.get(1)?.as_str())))
        .filter(|(range, _)| {
            !script
                .get(..range.start)
                .is_some_and(|before| before.ends_with('$'))
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
struct Quotes {
    is_single: bool,
    is_whole: bool,
}

fn quotes_around(
    script: &str,
    lexed: &crate::comments::Lexed,
    range: &std::ops::Range<usize>,
) -> Option<Quotes> {
    let around = |&&(start, end): &&(usize, usize)| start < range.start && range.end <= end;
    let &(start, end) = lexed.strings.iter().find(around)?;
    let text = script.get(start..end)?;
    Some(Quotes {
        is_single: text.starts_with('\''),
        is_whole: start + 1 == range.start
            && range.end + 1 == end
            && (text.ends_with('"') || text.ends_with('\'')),
    })
}

fn inside(quotes: Quotes, word: &str) -> String {
    let bare = word
        .strip_prefix('\'')
        .and_then(|word| word.strip_suffix('\''))
        .filter(|word| quotes.is_whole && !word.contains(r"$(printf '\"))
        .map(|word| word.replace(r"'\''", "'"));
    let word = bare.as_deref().unwrap_or(word);
    if quotes.is_single {
        return word.replace('\'', r"'\''");
    }
    let mut out = String::with_capacity(word.len());
    for char in word.chars() {
        if matches!(char, '\\' | '$' | '`' | '"') {
            out.push('\\');
        }
        out.push(char);
    }
    out
}

fn filled(script: &str, files: &BTreeMap<&str, Vec<String>>, args: &[String]) -> String {
    let lexed = LazyCell::new(|| {
        let lexed = crate::comments::lex(script, crate::lang::Lang::Shell);
        (!lexed.is_doubtful && !script.contains("<<")).then_some(lexed)
    });
    let args: Vec<String> = args.iter().map(|arg| quote(arg)).collect();
    let mut out = String::with_capacity(script.len());
    let mut done = 0;
    for (range, name) in placeholders(script) {
        out.push_str(script.get(done..range.start).unwrap_or_default());
        done = range.end;
        let words = match (files.get(name), name.parse::<usize>()) {
            (Some(files), _) => files.as_slice(),
            (None, Ok(0)) => &args,
            (None, Ok(number)) => args.get(number - 1..number).unwrap_or_default(),
            (None, Err(_)) => &[],
        };
        let is_plain = |word: &String| !word.contains(['\'', '"']);
        let quotes = (!words.iter().all(is_plain))
            .then(|| quotes_around(script, lexed.as_ref()?, &range))
            .flatten();
        let words = quotes.map_or_else(
            || words.join(" "),
            |quotes| {
                let words: Vec<String> = words.iter().map(|word| inside(quotes, word)).collect();
                words.join(" ")
            },
        );
        out.push_str(&words);
    }
    out.push_str(script.get(done..).unwrap_or_default());
    out
}

pub(super) fn has_placeholder(run: &str) -> bool {
    placeholders(run)
        .iter()
        .any(|(_, name)| FILE_PLACEHOLDERS.contains(name))
        || (0..=9).any(|index| run.contains(&format!("{{{index}}}")))
}

fn chooses_like_rasp(run: &str) -> bool {
    let mut words = run.split_whitespace();
    words.next() == Some("rasp")
        && words
            .next()
            .is_some_and(|verb| ["check", "fmt", "lint", "spell"].contains(&verb))
        && !run.contains(['&', '|', ';', '\n'])
}

fn without_left_out(top: &Path, files: &mut Vec<(PathBuf, PathBuf)>) -> Result<()> {
    let tree = config::Tree::new(top, None)?;
    let mut kept = Vec::with_capacity(files.len());
    for (file, name) in files.drain(..) {
        let path = top.join(&file);
        let home = tree.home(path.parent().unwrap_or(top))?;
        let is_left_out = if home.config.files.vendored {
            crate::engine::is_installed
        } else {
            crate::engine::is_not_linted
        };
        let mut folders = path.ancestors().skip(1).take_while(|folder| *folder != top);
        if !folders.any(is_left_out) && !crate::skipped::is_excluded(&path) {
            kept.push((file, name));
        }
    }
    *files = kept;
    Ok(())
}

fn in_progress(top: &Path, when: SkipWhen) -> bool {
    let names: &[&str] = match when {
        SkipWhen::Merge => &["MERGE_HEAD"],
        SkipWhen::Rebase => &["rebase-merge", "rebase-apply"],
    };
    names
        .iter()
        .any(|name| git::git_path(top, name).is_ok_and(|path| path.exists()))
}

fn plan(
    ctx: &Context<'_>,
    lists: &mut Lists,
    command: &HookCommand,
    label: &str,
    stage_fixed: bool,
    skipping: Option<&Skipping>,
) -> Result<Plan> {
    if skipping.is_some_and(|s| s.skips(label)) {
        return Ok(Plan::Skip("skipped by RASP_SKIP_HOOKS".to_owned()));
    }
    match &command.skip {
        Some(Skip::Always(true)) => return Ok(Plan::Skip("skip = true".to_owned())),
        Some(Skip::When(conditions)) => {
            if let Some(when) = conditions.iter().find(|w| in_progress(ctx.top, **w)) {
                let name = match when {
                    SkipWhen::Merge => "merge",
                    SkipWhen::Rebase => "rebase",
                };
                return Ok(Plan::Skip(format!("{name} in progress")));
            }
        }
        _ => {}
    }
    let filter = Filter::new(command)?;
    if command.always_run {
        if ctx.only_deletes_refs() {
            return Ok(Plan::Skip("only deletes remote branches".to_owned()));
        }
        if let Some(root) = &filter.root
            && command.run == crate::ci::PUSH_CHECK
            && crate::ci::hooks::is_gone(ctx.top, root)
        {
            bail!(
                "there is no project in {root} to run `{}` for; {}",
                command.run,
                crate::ci::hooks::ONCE_MOVED
            );
        }
        if let Some(root) = &filter.root
            && !ctx.top.join(root).is_dir()
        {
            return Ok(Plan::Skip(format!("there is no folder {root}")));
        }
    }
    let wanted: BTreeSet<&str> = placeholders(&command.run)
        .into_iter()
        .map(|(_, name)| name)
        .collect();
    let mut lists_of_files: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut chosen: Vec<(PathBuf, PathBuf)> = Vec::new();
    for placeholder in FILE_PLACEHOLDERS {
        if !wanted.contains(placeholder) {
            continue;
        }
        let source = match *placeholder {
            "staged_files" => ctx.staged(lists)?,
            "push_files" => ctx.push(lists)?,
            "all_files" => ctx.all(lists)?,
            _ => ctx.natural(lists)?,
        };
        let files = filter.apply(ctx.top, &lists.set_aside, &source)?;
        let mut files = ctx.only_files(lists, files)?;
        if files.is_empty() && !command.always_run {
            let is_narrower =
                ctx.all_files && matches!(*placeholder, "staged_files" | "push_files");
            return Ok(Plan::Skip(if is_narrower {
                format!(
                    "no matching files; only `{{files}}` follows --all-files, not `{{{placeholder}}}`"
                )
            } else {
                "no matching files".to_owned()
            }));
        }
        if chooses_like_rasp(&command.run) {
            without_left_out(ctx.top, &mut files)?;
            if files.is_empty() && !command.always_run {
                return Ok(Plan::Skip("rasp leaves these files out".to_owned()));
            }
        }
        let names = files
            .iter()
            .map(|(_, name)| quote_name(&never_an_option(name)))
            .collect();
        drop(lists_of_files.insert(placeholder, names));
        chosen.extend(files);
    }
    let used_files = !lists_of_files.is_empty();
    if !used_files && filter.active() {
        let source = ctx.natural(lists)?;
        let files = filter.apply(ctx.top, &lists.set_aside, &source)?;
        if files.is_empty() && !command.always_run {
            return Ok(Plan::Skip("no matching files".to_owned()));
        }
        chosen = files;
    }
    let restage = if command.stage_fixed.unwrap_or(stage_fixed) {
        let staged: BTreeSet<PathBuf> = ctx.staged(lists)?.into_iter().collect();
        let mut candidates: Vec<PathBuf> = chosen
            .into_iter()
            .map(|(file, _)| file)
            .filter(|file| staged.contains(file))
            .collect();
        if candidates.is_empty() && !used_files && !filter.active() {
            candidates = staged.into_iter().collect();
        }
        candidates
    } else {
        Vec::new()
    };
    let dir = filter
        .root
        .as_ref()
        .map_or_else(|| ctx.top.to_path_buf(), |root| ctx.top.join(root));
    let selected = used_files.then(|| (crate::skipped::IGNORE_UNKNOWN.to_owned(), "1".to_owned()));
    let set = command.env.iter().map(|(k, v)| (k.clone(), v.clone()));
    Ok(Plan::Run(Prepared {
        scripts: within_the_limit(&command.run, &lists_of_files, ctx.args),
        dir,
        env: selected.into_iter().chain(set).collect(),
        restage,
    }))
}

pub(crate) fn shell() -> PathBuf {
    if !cfg!(windows) {
        return PathBuf::from("sh");
    }
    let on_path = std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|dir| dir.join("sh.exe"))
            .find(|candidate| candidate.is_file())
    });
    if let Some(found) = on_path {
        return found;
    }
    Command::new("git")
        .arg("--exec-path")
        .output()
        .ok()
        .map(|out| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
        .and_then(|exec| {
            exec.ancestors()
                .take(5)
                .map(|dir| dir.join("bin").join("sh.exe"))
                .find(|candidate| candidate.is_file())
        })
        .unwrap_or_else(|| PathBuf::from("sh"))
}

const CUT_AS_AN_ARGUMENT: std::ops::RangeInclusive<usize> = 4_000..=100_000;

pub(crate) fn give_script(command: &mut Command, script: &str) {
    if cfg!(windows) && CUT_AS_AN_ARGUMENT.contains(&script.len()) {
        _ = command
            .arg(r#"eval "unset RASP_SCRIPT; $RASP_SCRIPT""#)
            .env("RASP_SCRIPT", script);
    } else {
        _ = command.arg(script);
    }
}

fn path_with_tools(top: &Path, folder: &Path) -> Option<std::ffi::OsString> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.to_path_buf();
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let mut entries: Vec<PathBuf> = [folder, top]
        .iter()
        .map(|place| place.join("node_modules").join(".bin"))
        .filter(|tools| tools.is_dir())
        .collect();
    entries.dedup();
    let has_tools = !entries.is_empty();
    entries.extend(std::env::split_paths(&inherited));
    if entries.contains(&dir) {
        if !has_tools {
            return None;
        }
    } else {
        entries.push(dir);
    }
    entries.retain(|entry| std::env::join_paths([entry]).is_ok());
    std::env::join_paths(entries).ok()
}

const LONG_SCRIPT: usize = 30_000;
const TOO_LONG: &str = "the names of the files do not fit on one command line; commit fewer files at once, or let the command find its files itself instead of naming them with a placeholder such as {staged_files}";

fn spawn(
    ctx: &Context<'_>,
    prepared: &Prepared,
    script: &str,
    capture: bool,
) -> Result<ProcessTree> {
    let mut command = Command::new(shell());
    _ = command.arg("-c");
    give_script(&mut command, script);
    _ = command
        .arg(ctx.hook)
        .args(ctx.args)
        .current_dir(&prepared.dir)
        .env("RASP_HOOK", ctx.hook)
        .env_remove(NO_REFS);
    crate::child::let_it_reserve_space(&mut command);
    if ctx.has_no_refs {
        _ = command.env(NO_REFS, "1");
    }
    if ctx.hook == "pre-push"
        && let Some(remote) = ctx.args.first()
    {
        _ = command.env(PUSH_REMOTE, remote);
    }
    if let Some(path) = path_with_tools(ctx.top, &prepared.dir) {
        _ = command.env("PATH", path);
    }
    _ = command.envs(prepared.env.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    if ctx.stdin.is_some() {
        _ = command.stdin(Stdio::piped());
    }
    if capture {
        _ = command.stdout(Stdio::piped()).stderr(Stdio::piped());
    }
    let started = if capture {
        ProcessTree::spawn(&mut command)
    } else {
        ProcessTree::foreground(&mut command)
    };
    let mut child = started.with_context(|| {
        if script.len() > LONG_SCRIPT {
            format!(
                "cannot start {}, perhaps because {TOO_LONG}",
                shell().display()
            )
        } else {
            format!("cannot start {}", shell().display())
        }
    })?;
    crate::process_tree::spare_the_started();
    if let (Some(data), Some(mut pipe)) = (ctx.stdin.clone(), child.take_stdin()) {
        let write = move || drop(pipe.write_all(&data));
        drop(crate::child::beside(&mut child, write)?);
    }
    Ok(child)
}

#[derive(Debug)]
enum Status {
    Passed(Duration),
    Failed(Duration, Option<i32>),
    Skipped(String),
    NotRun,
}

#[derive(Debug)]
struct Outcome {
    label: String,
    status: Status,
    output: Vec<u8>,
}

fn run_sequential(
    ctx: &Context<'_>,
    plans: Vec<(String, Plan)>,
    fail_fast: bool,
    style: Style,
    restage: &mut Vec<PathBuf>,
) -> Result<Vec<Outcome>> {
    let mut outcomes = Vec::new();
    let mut stop = false;
    for (label, plan) in plans {
        let status = match plan {
            _ if stop || is_interrupted() => Status::NotRun,
            Plan::Skip(reason) => Status::Skipped(reason),
            Plan::Run(prepared) => {
                announce(style, &label)?;
                let started = Instant::now();
                let mut failure = None;
                for script in &prepared.scripts {
                    let status = spawn(ctx, &prepared, script, false)?.wait()?;
                    if !status.success() {
                        _ = failure.get_or_insert(status);
                    }
                    if failure.is_some() && fail_fast || is_interrupted() {
                        break;
                    }
                }
                if let Some(status) = failure {
                    stop = fail_fast;
                    Status::Failed(started.elapsed(), status.code())
                } else {
                    restage.extend(prepared.restage);
                    Status::Passed(started.elapsed())
                }
            }
        };
        outcomes.push(Outcome {
            label,
            status,
            output: Vec::new(),
        });
    }
    Ok(outcomes)
}

fn announce(style: Style, label: &str) -> Result<()> {
    let mut err = std::io::stderr().lock();
    writeln!(
        err,
        "{} {}",
        style.cyan(">"),
        style.bold(&style::visible(label))
    )?;
    Ok(())
}

#[derive(Debug)]
struct Running {
    index: usize,
    child: ProcessTree,
    started: Instant,
    readers: [std::thread::JoinHandle<Vec<u8>>; 2],
    prepared: Prepared,
    left: std::vec::IntoIter<String>,
    output: Vec<u8>,
    failure: Option<ExitStatus>,
    ended: Option<Instant>,
}

impl Running {
    fn holds_its_output(&mut self) -> bool {
        _ = self.ended.get_or_insert_with(Instant::now);
        !self
            .readers
            .iter()
            .all(std::thread::JoinHandle::is_finished)
    }

    fn ended_long_ago(&self) -> bool {
        self.ended
            .is_some_and(|ended| ended.elapsed() >= LAST_WORDS)
    }
}

const LAST_WORDS: Duration = Duration::from_millis(500);

fn drain<R: Read + Send + 'static>(
    child: &mut ProcessTree,
    pipe: Option<R>,
) -> std::io::Result<std::thread::JoinHandle<Vec<u8>>> {
    crate::child::beside(child, move || {
        let mut buffer = Vec::new();
        if let Some(mut pipe) = pipe {
            drop(pipe.read_to_end(&mut buffer));
        }
        buffer
    })
}

fn run_parallel(
    ctx: &Context<'_>,
    plans: Vec<(String, Plan)>,
    fail_fast: bool,
    restage: &mut Vec<PathBuf>,
) -> Result<Vec<Outcome>> {
    let mut outcomes: Vec<Outcome> = Vec::new();
    let mut running: Vec<Running> = Vec::new();
    for (index, (label, plan)) in plans.into_iter().enumerate() {
        let status = match plan {
            Plan::Skip(reason) => Status::Skipped(reason),
            Plan::Run(mut prepared) => {
                let mut left = std::mem::take(&mut prepared.scripts).into_iter();
                let script = left.next().unwrap_or_default();
                let (child, readers) = match captured(ctx, &prepared, &script) {
                    Ok(started) => started,
                    Err(error) => {
                        end_all(&mut running);
                        return Err(error);
                    }
                };
                running.push(Running {
                    index,
                    child,
                    started: Instant::now(),
                    readers,
                    prepared,
                    left,
                    output: Vec::new(),
                    failure: None,
                    ended: None,
                });
                Status::NotRun
            }
        };
        outcomes.push(Outcome {
            label,
            status,
            output: Vec::new(),
        });
    }
    let mut failed = false;
    while !running.is_empty() {
        let mut still = Vec::new();
        let mut jobs = running.into_iter();
        while let Some(mut job) = jobs.next() {
            let interrupted = is_interrupted();
            let status = job.child.try_wait()?;
            let is_held = status.is_some() && job.holds_its_output();
            if let Some(status) = status.filter(|status| !status.success()) {
                failed = true;
                _ = job.failure.get_or_insert(status);
            }
            let is_stopped = (failed && fail_fast && job.failure.is_none()) || interrupted;
            match status.filter(|_| !is_held) {
                None if is_stopped && (status.is_none() || job.ended_long_ago()) => {
                    job.child.kill();
                    failed |= interrupted;
                    if let Some(outcome) = outcomes.get_mut(job.index) {
                        outcome.status = Status::NotRun;
                    }
                    drop(job.readers);
                }
                None => still.push(job),
                Some(_) => {
                    let next = job.left.next().filter(|_| !(failed && fail_fast));
                    if let Some(script) = next {
                        let (child, readers) = match captured(ctx, &job.prepared, &script) {
                            Ok(started) => started,
                            Err(error) => {
                                end_all(&mut still);
                                end_all(jobs.as_mut_slice());
                                return Err(error);
                            }
                        };
                        job.child = child;
                        job.ended = None;
                        let before = std::mem::replace(&mut job.readers, readers);
                        job.output.extend(before.into_iter().flat_map(read_whole));
                        still.push(job);
                        continue;
                    }
                    let elapsed = job.started.elapsed();
                    let is_cut_short = job.left.len() > 0;
                    let result = match job.failure {
                        Some(status) => Status::Failed(elapsed, status.code()),
                        None if is_cut_short => Status::NotRun,
                        None => {
                            restage.append(&mut job.prepared.restage);
                            Status::Passed(elapsed)
                        }
                    };
                    finish_job(&mut outcomes, job, result);
                }
            }
        }
        running = still;
        if !running.is_empty() {
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    Ok(outcomes)
}

fn captured(
    ctx: &Context<'_>,
    prepared: &Prepared,
    script: &str,
) -> Result<(ProcessTree, [std::thread::JoinHandle<Vec<u8>>; 2])> {
    let mut child = spawn(ctx, prepared, script, true)?;
    let (stdout, stderr) = (child.take_stdout(), child.take_stderr());
    let readers = [drain(&mut child, stdout)?, drain(&mut child, stderr)?];
    Ok((child, readers))
}

fn end_all(jobs: &mut [Running]) {
    for job in jobs {
        job.child.kill();
    }
}

fn read_whole(reader: std::thread::JoinHandle<Vec<u8>>) -> Vec<u8> {
    reader.join().unwrap_or_default()
}

fn finish_job(outcomes: &mut [Outcome], job: Running, status: Status) {
    if let Some(outcome) = outcomes.get_mut(job.index) {
        outcome.status = status;
        outcome.output = job.output;
        outcome
            .output
            .extend(job.readers.into_iter().flat_map(read_whole));
    }
}

fn partly_staged(top: &Path, staged: &[git::Staged]) -> Result<(Vec<PathBuf>, BTreeSet<PathBuf>)> {
    let unstaged: BTreeSet<PathBuf> = git::names(top, &["diff", "--name-only", "-z"])?
        .into_iter()
        .collect();
    let partial = staged
        .iter()
        .filter(|entry| entry.kind != git::Kind::Submodule && unstaged.contains(&entry.path))
        .map(|entry| entry.path.clone())
        .collect();
    Ok((partial, unstaged))
}

fn is_within_a_hook(ctx: &Context<'_>) -> bool {
    std::env::var_os("RASP_HOOK").is_some() && ctx.hook != "pre-commit"
}

fn refuse_beside_another_run(ctx: &Context<'_>) -> Result<()> {
    let aside = unstaged::dir(ctx.top)?;
    if !is_within_a_hook(ctx) && aside.exists() {
        bail!(unstaged::kept_by_another_run(&aside));
    }
    Ok(())
}

fn edited_beside_the_index(ctx: &Context<'_>) -> Result<BTreeSet<PathBuf>> {
    let look = (!is_within_a_hook(ctx)).then(|| Turn::to_look(ctx.top));
    let _look = look.transpose()?;
    let edited = git::names(ctx.top, &["diff", "--name-only", "-z"])?;
    Ok(edited.into_iter().collect())
}

fn set_aside_unstaged(
    ctx: &Context<'_>,
    staged: &[git::Staged],
) -> Result<(Option<Unstaged>, BTreeSet<PathBuf>)> {
    let top = ctx.top;
    let look = Turn::to_look(top)?;
    let (partial, unstaged) = partly_staged(top, staged)?;
    drop(look);
    if partial.is_empty() {
        return Ok((None, unstaged));
    }
    let turn = Turn::to_set_aside(top)?;
    let (partial, mut unstaged) = partly_staged(top, staged)?;
    let aside = unstaged::set_aside(top, &partial, turn)?;
    unstaged.retain(|file| !partial.contains(file));
    Ok((Some(aside), unstaged))
}

fn restage_files(
    ctx: &Context<'_>,
    candidates: &[PathBuf],
    dirty: &BTreeSet<PathBuf>,
) -> Result<usize> {
    let top = ctx.top;
    let would_start_itself = ctx.hook == INDEX_CHANGED;
    let files: BTreeSet<&PathBuf> = candidates
        .iter()
        .filter(|file| !dirty.contains(*file))
        .collect();
    if files.is_empty() {
        return Ok(0);
    }
    let files: Vec<&OsStr> = files.iter().map(|file| file.as_os_str()).collect();
    let mut changed = Vec::new();
    for part in git::batches(&files, git::LONGEST_COMMAND) {
        let diff = ["diff", "--name-only", "-z", "--"].map(OsStr::new);
        changed.extend(git::names(top, &[&diff[..], part].concat())?);
    }
    git::add(top, None, &changed, !would_start_itself)?;
    if let Some(index) = git::index_behind_a_partial_commit() {
        git::add(top, Some(&index), &changed, !would_start_itself)?;
    }
    Ok(changed.len())
}

const FIRST_BYTE: Duration = Duration::from_secs(30);
pub(crate) const PUSH_REMOTE: &str = "RASP_PUSH_REMOTE";
pub(crate) const NO_REFS: &str = "RASP_PUSH_NO_REFS";
const BY_HAND: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub(crate) enum Piped {
    Terminal,
    Silent,
    Data(Vec<u8>),
}

impl Piped {
    pub(crate) fn data(self) -> Vec<u8> {
        match self {
            Self::Data(data) => data,
            Self::Terminal | Self::Silent => Vec::new(),
        }
    }
}

fn read_stdin(hook: &str, args: &[String]) -> Result<(Option<Vec<u8>>, bool)> {
    if !STDIN_HOOKS.contains(&hook) {
        return Ok((None, false));
    }
    let by_git = !args.is_empty();
    let patience = if by_git { FIRST_BYTE } else { BY_HAND };
    let input = piped(patience)?;
    if matches!(input, Piped::Silent) {
        drop(writeln!(
            std::io::stderr(),
            "warning: nothing arrived on the stdin of the {hook} hook within {}s; going on without the list of refs",
            patience.as_secs_f32()
        ));
    }
    Ok(match input {
        Piped::Terminal => (None, false),
        Piped::Silent => (Some(Vec::new()), false),
        Piped::Data(data) => {
            let has_no_refs = by_git && data.is_empty() && hook == "pre-push";
            (Some(data), has_no_refs)
        }
    })
}

pub(crate) fn piped(patience: Duration) -> Result<Piped> {
    if std::io::stdin().is_terminal() {
        return Ok(Piped::Terminal);
    }
    within(std::io::stdin(), patience)
}

fn within(mut input: impl Read + Send + 'static, patience: Duration) -> Result<Piped> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let read = move || {
        let mut data = Vec::new();
        let mut first = [0];
        let read = input.read(&mut first).unwrap_or(0);
        drop(sender.send(Vec::new()));
        data.extend(first.iter().take(read));
        if read > 0 {
            drop(input.read_to_end(&mut data));
        }
        drop(sender.send(data));
    };
    let started = std::thread::Builder::new().spawn(read);
    drop(started.context("cannot start a thread that reads stdin")?);
    if receiver.recv_timeout(patience).is_err() {
        return Ok(Piped::Silent);
    }
    Ok(receiver.recv().map_or(Piped::Silent, Piped::Data))
}

pub(crate) fn run(options: &Options) -> Result<ExitCode> {
    if !GIT_HOOKS.contains(&options.hook.as_str()) {
        bail!(
            "`{}` is not a git hook; known hooks are {}",
            options.hook,
            GIT_HOOKS.join(", ")
        );
    }
    let style = Style::detect(std::io::stderr().is_terminal());
    let skipping = Skipping::from_env();
    if skipping.as_ref().is_some_and(|s| s.skips(&options.hook)) {
        return Ok(ExitCode::SUCCESS);
    }
    let cwd = crate::canonical::current_folder()?;
    let top = git::toplevel(&cwd)?;
    let loaded = config::load(&top, None)?;
    let Some(hook) = loaded.config.hooks.get(&options.hook) else {
        return Ok(ExitCode::SUCCESS);
    };
    let (stdin, has_no_refs) = read_stdin(&options.hook, &options.args)?;
    let ctx = Context {
        top: &top,
        hook: &options.hook,
        args: &options.args,
        stdin,
        has_no_refs,
        all_files: options.all_files,
    };
    refuse_beside_another_run(&ctx)?;
    let problems = match options.args.first() {
        None if options.hook == "commit-msg" && hook.conventional.is_some() => {
            bail!("`rasp hooks run commit-msg` needs the file with the message, as git passes it");
        }
        Some(file) if options.hook == "commit-msg" => {
            commit_msg::check(&top, &loaded.config, hook, &top.join(file), style)?
        }
        _ => 0,
    };
    if hook.commands.is_empty() {
        return Ok(if problems > 0 {
            ExitCode::from(1)
        } else {
            ExitCode::SUCCESS
        });
    }
    run_commands(&ctx, hook, skipping.as_ref(), problems, style)
}

fn is_interrupted() -> bool {
    INTERRUPTED.load(Ordering::SeqCst)
}

#[cfg(unix)]
fn notice_interrupts() {
    for signal in crate::child::ending() {
        drop(signal_hook::flag::register(
            *signal,
            Arc::clone(&INTERRUPTED),
        ));
    }
}

#[cfg(not(unix))]
fn notice_interrupts() {
    drop(ctrlc::set_handler(|| {
        INTERRUPTED.store(true, Ordering::SeqCst);
    }));
}

fn run_commands(
    ctx: &Context<'_>,
    hook: &HookConfig,
    skipping: Option<&Skipping>,
    problems: usize,
    style: Style,
) -> Result<ExitCode> {
    let pre_commit = ctx.hook == "pre-commit";
    let fail_fast = hook.fail_fast.unwrap_or(true);
    if problems > 0 && fail_fast {
        return Ok(ExitCode::from(1));
    }
    let mut lists = Lists::default();
    let stage_fixed = hook.stage_fixed.unwrap_or(pre_commit) && !ctx.all_files;
    let sets_aside = pre_commit && hook.stash_unstaged.unwrap_or(true);
    if sets_aside && hook.commands.iter().any(|c| !c.shebang.is_empty()) {
        let staged = ctx.entries(&mut lists)?;
        lists.set_aside = partly_staged(ctx.top, &staged)?.0.into_iter().collect();
    }
    let mut plans = Vec::new();
    for (index, command) in hook.commands.iter().enumerate() {
        let label = command.label(index);
        let plan = plan(ctx, &mut lists, command, &label, stage_fixed, skipping)?;
        plans.push((label, plan));
    }
    let any_runs = plans.iter().any(|(_, plan)| matches!(plan, Plan::Run(_)));
    notice_interrupts();
    writeln!(
        std::io::stderr(),
        "{} {}",
        style.dim("rasp hooks"),
        style.bold(ctx.hook)
    )?;
    let (aside, dirty) = if sets_aside && any_runs {
        let staged = ctx.entries(&mut lists)?;
        set_aside_unstaged(ctx, &staged)?
    } else if stage_fixed {
        (None, edited_beside_the_index(ctx)?)
    } else {
        (None, BTreeSet::new())
    };
    let started = Instant::now();
    let mut restage = Vec::new();
    let outcomes = if hook.parallel {
        run_parallel(ctx, plans, fail_fast, &mut restage)
    } else {
        run_sequential(ctx, plans, fail_fast, style, &mut restage)
    };
    let interrupted = is_interrupted();
    let failed = interrupted
        || outcomes.as_ref().map_or(true, |outcomes| {
            outcomes
                .iter()
                .any(|o| matches!(o.status, Status::Failed(..)))
        });
    let restaged = if failed {
        Ok(0)
    } else {
        restage_files(ctx, &restage, &dirty)
    };
    let back = aside.map_or_else(unstaged::Back::default, Unstaged::put_back);
    if let Some(told) = back.others_told() {
        writeln!(
            std::io::stderr(),
            "{} the hooks or you changed lines on or right next to your unstaged edits; {told}",
            if failed {
                style.yellow("warning:")
            } else {
                style.red("error:")
            }
        )?;
    }
    if !failed && !back.apart.is_empty() {
        writeln!(
            std::io::stderr(),
            "{} a hook changed lines on or right next to your unstaged edits; {} is as you left it and only the staged version has the changes of the hook, commit again to use it",
            style.red("error:"),
            back.apart.join(", ")
        )?;
    }
    if let Some(told) = back.failed_told() {
        writeln!(std::io::stderr(), "{} {told}", style.red("error:"))?;
    }
    let is_back = back.apart.is_empty() && back.others.is_empty() && back.failed.is_empty();
    let (outcomes, restaged) = (outcomes?, restaged?);
    report(&outcomes, restaged, started.elapsed(), style)?;
    if interrupted {
        writeln!(
            std::io::stderr(),
            "{} the {} hook was interrupted, so it did not pass",
            style.red("error:"),
            ctx.hook
        )?;
    }
    Ok(if failed || !is_back || problems > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn report(outcomes: &[Outcome], restaged: usize, elapsed: Duration, style: Style) -> Result<()> {
    let mut err = std::io::stderr().lock();
    for outcome in outcomes {
        if !outcome.output.is_empty() {
            let label = style::visible(&outcome.label);
            writeln!(err, "{} {}", style.cyan(">"), style.bold(&label))?;
            err.write_all(&outcome.output)?;
            if !outcome.output.ends_with(b"\n") {
                writeln!(err)?;
            }
        }
    }
    for outcome in outcomes {
        let label = style::visible(&outcome.label);
        let line = match &outcome.status {
            Status::Passed(took) => format!(
                "  {} {} {}",
                style.green("pass"),
                label,
                style.dim(&style::duration(*took))
            ),
            Status::Failed(took, code) => format!(
                "  {} {} {}",
                style.red("fail"),
                label,
                style.dim(&code.map_or_else(
                    || format!("killed, {}", style::duration(*took)),
                    |code| format!("exit {code}, {}", style::duration(*took)),
                ))
            ),
            Status::Skipped(reason) => format!(
                "  {} {} {}",
                style.dim("skip"),
                label,
                style.dim(&format!("({reason})"))
            ),
            Status::NotRun => format!(
                "  {} {} {}",
                style.dim("stop"),
                label,
                style.dim("(not run after a failure)")
            ),
        };
        writeln!(err, "{line}")?;
    }
    if restaged > 0 {
        writeln!(
            err,
            "  {} {}",
            style.yellow("restaged"),
            style::plural(restaged, "fixed file")
        )?;
    }
    let ran = outcomes
        .iter()
        .filter(|outcome| !matches!(outcome.status, Status::Skipped(_) | Status::NotRun))
        .count();
    writeln!(
        err,
        "{}",
        style::timing(
            style,
            &format!("Ran {}", style::plural(ran, "command")),
            elapsed
        )
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::time::Duration;

    use super::{BTreeMap, Piped, git, quote, within, within_the_limit};

    #[test]
    fn stdin_is_read_when_something_arrives_in_time() {
        let (reader, mut writer) = std::io::pipe().unwrap();
        let silent = within(reader, Duration::from_millis(50)).unwrap();
        assert!(matches!(silent, Piped::Silent), "an open pipe says nothing");
        writer.write_all(b"late").unwrap();

        let (reader, mut writer) = std::io::pipe().unwrap();
        writer.write_all(b"refs").unwrap();
        drop(writer);
        let data = within(reader, Duration::from_secs(20)).unwrap().data();
        assert_eq!(data, b"refs", "all of it");

        let closed = within(std::io::empty(), Duration::from_secs(20)).unwrap();
        assert_eq!(closed.data(), b"", "a closed stdin");
    }

    #[cfg(unix)]
    #[test]
    fn a_name_in_quotes_starts_no_program() {
        let names = [
            "$(id).ts",
            "a`id`.ts",
            "a\";id;\".ts",
            "a';id;'.ts",
            "a;id.ts",
            "[a b].ts",
            "a\\b.ts",
        ];
        let files: BTreeMap<&str, Vec<String>> =
            [("files", names.iter().map(|name| quote(name)).collect())].into();
        let shown = |script: &str| {
            let filled = super::filled(
                &script.replace('@', &["{", "files", "}"].concat()),
                &files,
                &[],
            );
            let shell = std::process::Command::new(super::shell())
                .args(["-c", &filled])
                .output()
                .unwrap();
            assert!(shell.status.success(), "{filled}: {shell:?}");
            String::from_utf8_lossy(&shell.stdout).into_owned()
        };
        for script in ["printf %s \"@\"", "printf %s '@'"] {
            assert_eq!(shown(script), names.join(" "), "{script}");
        }
        for script in [
            "printf '%s\\n' @",
            "sh -c \"printf '%s\\\\n' @\"",
            "sh -c 'printf \"%s\\n\" @'",
            "x=\"$(printf '%s\\n' @)\"; printf '%s\\n' \"$x\"",
        ] {
            assert_eq!(shown(script), names.join("\n") + "\n", "{script}");
        }
    }

    #[test]
    fn quotes_only_when_needed() {
        assert_eq!(quote("src/a.ts"), "src/a.ts", "plain");
        assert_eq!(quote("a b.ts"), "'a b.ts'", "space");
        assert_eq!(quote("it's"), r"'it'\''s'", "quote");
        assert_eq!(quote(""), "''", "empty");
    }

    #[test]
    fn a_long_list_is_split_and_what_the_shell_or_a_file_name_says_stays() {
        let names: Vec<String> = (0..12_000)
            .map(|index| format!("'{{1}} {index:07}'"))
            .collect();
        let lists = BTreeMap::from([("staged_files", names.clone())]);
        let args = ["{staged_files}".to_owned()];
        let run = "tool ${files} ${staged_files} {1} {staged_files}";
        let scripts = within_the_limit(run, &lists, &args);
        assert!(scripts.len() > 1, "{}", scripts.len());
        let start = "tool ${files} ${staged_files} '{staged_files}' ";
        let given: Vec<&str> = scripts
            .iter()
            .map(|script| {
                assert!(script.len() <= git::LONGEST_COMMAND, "{}", script.len());
                script.strip_prefix(start).unwrap_or_default()
            })
            .collect();
        assert_eq!(given.join(" "), names.join(" "), "each file once, in order");
    }
}
