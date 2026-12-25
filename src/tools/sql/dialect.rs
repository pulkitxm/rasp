use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::str::FromStr as _;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use sqruff_lib_core::dialects::init::DialectKind;

use self::project::{Evidence, Rank};
use super::apart::Name;
use crate::config::{Config, Tree};
use crate::tools::SqlConfig;

mod misread;
mod names;
mod project;
mod proof;
mod syntax;
#[cfg(test)]
mod tests;
mod text;

pub(super) use self::misread::misread;

const MOST_NEIGHBOURS: usize = 200;
const LARGEST_NEIGHBOUR: u64 = 64 * 1024;
const MOST_FOLDERS: usize = 64;
const MOST_REASONS: usize = 2;
const MOST_TRIES: usize = 4;
const FOLDERS_WITHOUT_A_PROJECT: usize = 3;
const MANIFESTS: &[&str] = &[
    "rasp.toml",
    ".sqruff",
    ".sqlfluff",
    "package.json",
    "go.mod",
    "Cargo.toml",
    "pyproject.toml",
    "requirements.txt",
    "setup.py",
    "Pipfile",
    "manage.py",
    "composer.json",
    "Gemfile",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "dbt_project.yml",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Sign {
    Proof,
    Driver,
    Syntax,
    Parser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(super) struct Named(pub(super) DialectKind);

impl From<Named> for String {
    fn from(Named(dialect): Named) -> Self {
        dialect.as_ref().to_owned()
    }
}

impl TryFrom<String> for Named {
    type Error = String;

    fn try_from(name: String) -> Result<Self, String> {
        DialectKind::from_str(&name).map_or(Err(name), |dialect| Ok(Self(dialect)))
    }
}

#[derive(Serialize, Deserialize)]
struct Sent {
    dialect: Named,
    sign: Sign,
    why: String,
}

impl From<Choice> for Sent {
    fn from(choice: Choice) -> Self {
        Self {
            dialect: Named(choice.dialect),
            sign: choice.sign,
            why: choice.why,
        }
    }
}

impl From<Sent> for Choice {
    fn from(sent: Sent) -> Self {
        Self {
            dialect: sent.dialect.0,
            sign: sent.sign,
            why: sent.why,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Sent", into = "Sent")]
pub(super) struct Choice {
    pub(super) dialect: DialectKind,
    pub(super) sign: Sign,
    why: String,
}

#[derive(Debug)]
pub(super) struct Signs {
    settled: bool,
    pub(super) choices: Vec<Choice>,
}

impl Signs {
    pub(super) const fn none() -> Self {
        Self {
            settled: true,
            choices: Vec::new(),
        }
    }
}

#[derive(Debug)]
struct Folder {
    evidence: Vec<Evidence>,
    beside: Lazy<Vec<Evidence>>,
    votes: Lazy<BTreeMap<DialectKind, usize>>,
}

type Lazy<T> = LazyLock<T, Box<dyn FnOnce() -> T + Send>>;

type SetDialect = Result<Option<DialectKind>, String>;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Configs {
    #[default]
    OfFolders,
    Only(Option<String>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Told {
    run: u64,
    root: Name,
    configs: Configs,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Learned {
    chosen: Option<Choice>,
    tried: Option<Choice>,
}

#[derive(Default)]
struct Run {
    number: u64,
    root: PathBuf,
    configs: Configs,
    tree: Option<Arc<Tree>>,
    sqlfluff: HashMap<PathBuf, SetDialect>,
    folders: HashMap<PathBuf, Arc<Folder>>,
    chosen: BTreeMap<PathBuf, Choice>,
    tried: BTreeMap<PathBuf, Choice>,
}

static RUN: LazyLock<Mutex<Run>> = LazyLock::new(Mutex::default);

fn run() -> MutexGuard<'static, Run> {
    RUN.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Run {
    fn new(number: u64, root: PathBuf, configs: Configs) -> Self {
        let tree = match &configs {
            Configs::OfFolders => Tree::new(&root, None),
            Configs::Only(dialect) => {
                let mut config = Config::default();
                config.sql.dialect.clone_from(dialect);
                Tree::single(&root, config)
            }
        };
        Self {
            number,
            root,
            configs,
            tree: tree.ok().map(Arc::new),
            ..Self::default()
        }
    }
}

pub(crate) fn configure(root: &Path, only: Option<&SqlConfig>) {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let configs = only.map_or(Configs::OfFolders, |sql| Configs::Only(sql.dialect.clone()));
    let mut run = run();
    *run = Run::new(run.number + 1, root, configs);
}

pub(super) fn told() -> Told {
    let run = run();
    Told {
        run: run.number,
        root: Name::of(&run.root),
        configs: run.configs.clone(),
    }
}

pub(super) fn follow(told: &Told) {
    let mut run = run();
    if run.number != told.run {
        *run = Run::new(told.run, told.root.path(), told.configs.clone());
    }
}

pub(super) fn learned(file: &Path) -> Learned {
    let run = run();
    Learned {
        chosen: run.chosen.get(file).cloned(),
        tried: run.tried.get(file).cloned(),
    }
}

pub(super) fn learn(file: &Path, learned: Learned) {
    forget(file);
    let mut run = run();
    if let Some(choice) = learned.chosen {
        drop(run.chosen.insert(file.to_path_buf(), choice));
    }
    if let Some(choice) = learned.tried {
        drop(run.tried.insert(file.to_path_buf(), choice));
    }
}

pub(super) fn configured(file: &Path) -> Result<Option<DialectKind>> {
    let Some(tree) = run().tree.clone() else {
        return Ok(None);
    };
    let absolute = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
    let home = tree.home(absolute.parent().unwrap_or(&absolute))?;
    let dialect = home.config.sql.dialect.as_deref();
    Ok(dialect.and_then(|name| DialectKind::from_str(name).ok()))
}

const CONFIGS_OF_SQLFLUFF: [&str; 3] = ["pep8.ini", "tox.ini", "setup.cfg"];

pub(crate) fn may_choose(path: &Path) -> bool {
    let is_named = path.file_name().is_some_and(|name| {
        let mut names = MANIFESTS.iter().chain(&CONFIGS_OF_SQLFLUFF);
        names.any(|known| name == *known)
    });
    is_named || project::may_be_read(path)
}

fn dialect_of_sqlfluff(folder: &Path) -> SetDialect {
    let mut paths = CONFIGS_OF_SQLFLUFF.iter().map(|name| folder.join(name));
    let found = paths.find_map(|path| Some((project::dialect_of_sqlfluff(&path)?, path)));
    let Some((name, path)) = found else {
        return Ok(None);
    };
    let known = DialectKind::from_str(&name).map(Some);
    known.map_err(|_| {
        let path = crate::skipped::shown(&path);
        format!("{path} names the unknown dialect {name:?} under [sqlfluff]")
    })
}

pub(super) fn of_sqlfluff(file: &Path) -> Result<Option<DialectKind>> {
    let absolute = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
    let mut unknown = Vec::new();
    let mut found = Ok(None);
    for folder in absolute.ancestors().skip(1) {
        if let Some(known) = run().sqlfluff.get(folder) {
            found.clone_from(known);
            break;
        }
        unknown.push(folder.to_path_buf());
        found = dialect_of_sqlfluff(folder);
        if found != Ok(None) || folder.join(".git").exists() {
            break;
        }
    }
    let mut run = run();
    for folder in unknown {
        drop(run.sqlfluff.insert(folder, found.clone()));
    }
    drop(run);
    found.map_err(|problem| anyhow!(problem))
}

pub(super) fn remember(file: &Path, choice: Choice) {
    drop(run().chosen.insert(file.to_path_buf(), choice));
}

pub(super) fn forget(file: &Path) {
    let mut run = run();
    drop(run.chosen.remove(file));
    drop(run.tried.remove(file));
}

const SYNTAX: &str = "their syntax";
const AROUND: &str = "the syntax of the files around them";

pub(super) fn remember_failure(file: &Path, tried: Option<DialectKind>, first: Option<&Choice>) {
    let dialect = tried.unwrap_or(DialectKind::Ansi);
    let because = |why: &str| Choice {
        dialect,
        sign: Sign::Syntax,
        why: why.to_owned(),
    };
    let choice = match first {
        Some(first) if first.dialect == dialect => first.clone(),
        None if tried.is_none() => because("nothing points to another"),
        _ => because("it reads the most of them"),
    };
    drop(run().tried.insert(file.to_path_buf(), choice));
}

pub(super) fn remembered(file: &Path) -> Option<DialectKind> {
    run().chosen.get(file).map(|choice| choice.dialect)
}

pub(crate) fn take_note() -> Option<String> {
    let (chosen, tried) = {
        let mut run = run();
        (
            std::mem::take(&mut run.chosen),
            std::mem::take(&mut run.tried),
        )
    };
    let them = if tried.len() == 1 { "it" } else { "them" };
    let (chosen, tried) = (counted(chosen), counted(tried));
    let what = match (chosen.is_empty(), tried.is_empty()) {
        (true, true) => return None,
        (false, true) => format!("chose {chosen}"),
        (true, false) => format!("tried {tried} and could not read {them}"),
        (false, false) => format!("chose {chosen}, and tried {tried} and could not read {them}"),
    };
    Some(format!(
        "no SQL dialect is set and ansi cannot read every file, so rasp {what}; to set one, write `dialect` under [sql] in rasp.toml"
    ))
}

fn counted(choices: BTreeMap<PathBuf, Choice>) -> String {
    let mut dialects: BTreeMap<DialectKind, BTreeMap<String, usize>> = BTreeMap::new();
    for Choice { dialect, why, .. } in choices.into_values() {
        *dialects.entry(dialect).or_default().entry(why).or_default() += 1;
    }
    let mut parts: Vec<_> = dialects
        .into_iter()
        .map(|(dialect, reasons)| {
            let files: usize = reasons.values().sum();
            let mut reasons: Vec<_> = reasons.into_iter().collect();
            reasons.sort_by_key(|(_, files)| std::cmp::Reverse(*files));
            let more = reasons.len().saturating_sub(MOST_REASONS);
            let mut because = reasons
                .into_iter()
                .take(MOST_REASONS)
                .map(|(why, _)| why)
                .collect::<Vec<_>>()
                .join(", ");
            if more > 0 {
                _ = write!(because, " and {more} more");
            }
            let plural = if files == 1 { "" } else { "s" };
            let part = format!("{} for {files} file{plural} ({because})", dialect.as_ref());
            (files, part)
        })
        .collect();
    parts.sort_by_key(|(files, _)| std::cmp::Reverse(*files));
    let parts: Vec<_> = parts.into_iter().map(|(_, part)| part).collect();
    parts.join(", ")
}

fn folder(path: &Path) -> Arc<Folder> {
    if let Some(known) = run().folders.get(path) {
        return Arc::clone(known);
    }
    let (below, around) = (path.to_path_buf(), path.to_path_buf());
    let found = Arc::new(Folder {
        evidence: project::evidence(path),
        beside: LazyLock::new(Box::new(move || {
            let folders = sql_files(&below).1;
            let found = folders.iter().filter(|folder| !is_foreign(folder));
            found
                .take(MOST_FOLDERS)
                .flat_map(|folder| project::evidence(folder))
                .collect()
        })),
        votes: LazyLock::new(Box::new(move || votes(&around))),
    });
    let mut run = run();
    Arc::clone(run.folders.entry(path.to_path_buf()).or_insert(found))
}

fn is_foreign(folder: &Path) -> bool {
    let name = folder.file_name().and_then(|name| name.to_str());
    name.is_none_or(|name| {
        name.starts_with('.') || matches!(name, "node_modules" | "vendor" | "target")
    })
}

fn sql_files(folder: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            Some((entry.path(), entry.file_type().ok()?))
        })
        .collect();
    entries.sort_by(|(one, _), (other, _)| one.cmp(other));
    let (folders, files): (Vec<_>, Vec<_>) =
        entries.into_iter().partition(|(_, kind)| kind.is_dir());
    let files = files
        .into_iter()
        .map(|(path, _)| path)
        .filter(|path| super::is_sql(&path.to_string_lossy()));
    (
        files.collect(),
        folders.into_iter().map(|(path, _)| path).collect(),
    )
}

fn votes(folder: &Path) -> BTreeMap<DialectKind, usize> {
    let (mut files, folders) = sql_files(folder);
    let folders = folders.into_iter().filter(|folder| !is_foreign(folder));
    for folder in folders.take(MOST_FOLDERS) {
        if files.len() >= MOST_NEIGHBOURS {
            break;
        }
        files.extend(sql_files(&folder).0);
    }
    let mut votes: BTreeMap<DialectKind, usize> = BTreeMap::new();
    for file in files.iter().take(MOST_NEIGHBOURS) {
        if let Some(text) = project::read(file, LARGEST_NEIGHBOUR)
            && let Some(dialect) = syntax::dialect(&text)
        {
            *votes.entry(dialect).or_default() += 1;
        }
    }
    votes
}

fn neighbours(votes: &BTreeMap<DialectKind, usize>) -> Option<DialectKind> {
    let all: usize = votes.values().sum();
    let (dialect, most) = votes.iter().max_by_key(|(_, files)| **files)?;
    (most * 4 > all * 3).then_some(*dialect)
}

struct Project {
    top: PathBuf,
    is_marked: bool,
    folders: Vec<Arc<Folder>>,
}

impl Project {
    fn of(file: &Path) -> Self {
        let mut around: Vec<&Path> = file.ancestors().skip(1).collect();
        let home = std::env::home_dir();
        let ends = |path: &&Path| path.parent().is_none() || Some(*path) == home.as_deref();
        let own = around.iter().position(ends).unwrap_or(around.len());
        let names_a_project = |path: &&Path| MANIFESTS.iter().any(|name| path.join(name).is_file());
        let marked = around
            .iter()
            .position(|path| path.join(".git").exists())
            .or_else(|| around.iter().take(own).rposition(names_a_project));
        let end =
            marked.unwrap_or_else(|| (FOLDERS_WITHOUT_A_PROJECT - 1).min(own.saturating_sub(1)));
        around.truncate(end + 1);
        Self {
            top: around
                .last()
                .map_or_else(PathBuf::new, |top| top.to_path_buf()),
            is_marked: marked.is_some(),
            folders: around.into_iter().map(folder).collect(),
        }
    }

    fn evidence(&self) -> impl Iterator<Item = &Vec<Evidence>> {
        self.folders.iter().flat_map(move |folder| {
            let folder: &Folder = folder;
            [&folder.evidence, &*folder.beside]
        })
    }

    fn nearest(&self, fits: impl Fn(&Evidence) -> bool) -> Option<&Evidence> {
        let found = self.evidence().find(|found| found.iter().any(&fits))?;
        agreed(found.iter().filter(|known| fits(known)))
    }

    fn because(&self, evidence: &Evidence) -> Choice {
        let source = evidence.source.strip_prefix(&self.top).ok();
        let source = source.filter(|source| !source.as_os_str().is_empty());
        Choice {
            dialect: evidence.dialect,
            sign: Sign::Proof,
            why: on_one_line(&crate::slash::path(source.unwrap_or(&evidence.source))),
        }
    }
}

fn on_one_line(name: &str) -> String {
    name.chars()
        .map(|letter| {
            if letter.is_control() {
                letter.escape_default().to_string()
            } else {
                letter.to_string()
            }
        })
        .collect()
}

fn agreed<'a>(mut evidence: impl Iterator<Item = &'a Evidence>) -> Option<&'a Evidence> {
    let first = evidence.next()?;
    evidence
        .all(|other| other.dialect == first.dialect)
        .then_some(first)
}

const RANKS: [Rank; 7] = [
    Rank::Prisma,
    Rank::Drizzle,
    Rank::Sqlc,
    Rank::Beside,
    Rank::Tool,
    Rank::Extension,
    Rank::Driver,
];

const KIN: &[&[DialectKind]] = &[
    &[DialectKind::Mysql, DialectKind::Mariadb],
    &[
        DialectKind::Hive,
        DialectKind::Sparksql,
        DialectKind::Databricks,
    ],
];

const COMMON: &[DialectKind] = &[
    DialectKind::Postgres,
    DialectKind::Mysql,
    DialectKind::Sqlite,
    DialectKind::Oracle,
    DialectKind::Snowflake,
    DialectKind::Bigquery,
    DialectKind::Mariadb,
    DialectKind::Clickhouse,
    DialectKind::Duckdb,
    DialectKind::Sparksql,
    DialectKind::Hive,
    DialectKind::Trino,
];

pub(super) fn is_postgres_of_sqlc(file: &Path) -> bool {
    let (file, project) = place(file);
    let covers = |known: &Evidence| known.rank == Rank::Sqlc && known.covers(&file);
    let found = project.nearest(covers);
    found.is_some_and(|known| known.dialect == DialectKind::Postgres)
}

fn place(file: &Path) -> (PathBuf, Project) {
    let absolute = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
    let file = project::normal(dunce::simplified(&absolute));
    let project = Project::of(&file);
    (file, project)
}

pub(super) fn others(signs: &Signs) -> impl Iterator<Item = Choice> {
    let is_tried =
        |dialect: &DialectKind| signs.choices.iter().any(|sign| sign.dialect == *dialect);
    let because = |sign| {
        move |dialect| Choice {
            dialect,
            sign,
            why: "the first that can read them".to_owned(),
        }
    };
    let kin = KIN
        .iter()
        .filter(move |kin| kin.iter().any(is_tried))
        .copied()
        .flatten();
    let mut seen = BTreeSet::new();
    let is_known = signs.settled || signs.choices.iter().any(|sign| sign.sign == Sign::Proof);
    let common = COMMON.iter().filter(move |_| !is_known).copied();
    kin.copied()
        .map(because(Sign::Syntax))
        .chain(common.map(because(Sign::Parser)))
        .filter(move |choice| !is_tried(&choice.dialect) && seen.insert(choice.dialect))
}

const NEAR: &[DialectKind] = &[
    DialectKind::Postgres,
    DialectKind::Sparksql,
    DialectKind::Duckdb,
];

fn has_slash_comments(text: &str) -> bool {
    let is_word = |word: &str| word.bytes().all(|byte| byte.is_ascii_alphanumeric());
    text.lines()
        .filter_map(|line| line.split_once("//"))
        .any(|(before, after)| {
            let starts_a_word = after.trim_start().starts_with(char::is_alphabetic);
            !before.ends_with(':') && starts_a_word && after.split_whitespace().all(is_word)
        })
}

pub(super) fn near(file: &Path, text: &str, signs: &Signs) -> Vec<Choice> {
    let mut seen: BTreeSet<_> = signs.choices.iter().map(|choice| choice.dialect).collect();
    if has_slash_comments(text) {
        _ = seen.insert(DialectKind::Duckdb);
    }
    let (_, project) = place(file);
    if project.evidence().any(|found| !found.is_empty()) {
        return Vec::new();
    }
    let reach = if project.is_marked { usize::MAX } else { 1 };
    let near = project.folders.iter().take(reach).flat_map(|folder| {
        let mut votes: Vec<_> = folder.votes.iter().collect();
        votes.sort_by_key(|(_, files)| std::cmp::Reverse(**files));
        votes.into_iter().map(|(dialect, _)| *dialect)
    });
    near.filter(|dialect| NEAR.contains(dialect) && seen.insert(*dialect))
        .map(|dialect| Choice {
            dialect,
            sign: Sign::Syntax,
            why: "the syntax of other files of the project".to_owned(),
        })
        .collect()
}

pub(super) fn choices(file: &Path, text: &str) -> Signs {
    let (file, project) = place(file);
    let of = |dialect, sign, why: &str| Choice {
        dialect,
        sign,
        why: why.to_owned(),
    };
    let covering = RANKS
        .iter()
        .filter_map(|rank| project.nearest(|known| known.rank == *rank && known.covers(&file)));
    let mut choices = Vec::new();
    for evidence in covering {
        let choice = project.because(evidence);
        if evidence.rank.settles() {
            return Signs {
                settled: true,
                choices: vec![choice],
            };
        }
        choices.push(choice);
    }
    let inside = file.strip_prefix(&project.top).unwrap_or(&file);
    choices.extend(names::dialects(inside).into_iter().map(|(dialect, name)| {
        of(
            dialect,
            Sign::Proof,
            &format!("the name `{}`", on_one_line(&name)),
        )
    }));
    let (clear, others) = syntax::dialects(text);
    let syntax = |dialect| of(dialect, Sign::Syntax, SYNTAX);
    choices.extend(clear.map(syntax));
    let mut near = project.folders.iter().take(2);
    let around = near.find_map(|folder| neighbours(&folder.votes));
    choices.extend(around.map(|dialect| of(dialect, Sign::Syntax, AROUND)));
    choices.extend(RANKS.iter().filter_map(|rank| {
        let hint = project.nearest(|known| known.rank == *rank)?;
        Some(Choice {
            sign: Sign::Driver,
            ..project.because(hint)
        })
    }));
    choices.extend(others.into_iter().map(syntax));
    let mut seen = BTreeSet::from([DialectKind::Ansi]);
    choices.retain(|choice| seen.insert(choice.dialect));
    choices.truncate(MOST_TRIES);
    Signs {
        settled: false,
        choices,
    }
}
