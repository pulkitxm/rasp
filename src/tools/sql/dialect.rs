use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::str::FromStr as _;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use anyhow::{Result, anyhow};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sqruff_lib_core::dialects::init::DialectKind;

use self::project::{Evidence, Rank};
use self::syntax::Scores;
use super::apart::Name;
use super::config;
use crate::config::{Config, Tree};
use crate::tools::SqlConfig;

mod hash;
mod misread;
mod names;
mod project;
mod proof;
mod syntax;
#[cfg(test)]
mod tests;
mod text;

pub(super) use self::hash::hides_an_operator;
pub(super) use self::misread::{Guess, Hash, misread};

const MOST_NEIGHBOURS: usize = 200;
const LARGEST_NEIGHBOUR: u64 = 64 * 1024;
const MOST_FOLDERS: usize = 64;
const MOST_FOLDERS_BESIDE: usize = 1000;
const FILES_AGAINST_A_NAME: usize = 5;
const FOLDERS_AROUND: usize = 2;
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
    names_a_database: bool,
    is_of_a_project: bool,
    pub(super) shows_mysql: bool,
    drivers: Vec<DialectKind>,
    pub(super) shown: Option<DialectKind>,
    pub(super) choices: Vec<Choice>,
}

impl Signs {
    pub(super) const fn none() -> Self {
        Self {
            names_a_database: false,
            is_of_a_project: true,
            shows_mysql: false,
            drivers: Vec::new(),
            shown: None,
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

type SetDialect = Result<Option<Written>, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Written {
    pub(super) dialect: DialectKind,
    pub(super) is_in_a_file_of_sqruff: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Place {
    root: Name,
    only: Option<SqlConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Told {
    run: u64,
    place: Option<Place>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Learned {
    chosen: Option<Choice>,
    tried: Option<Choice>,
    #[serde(default)]
    pub(super) unread: Vec<(Name, String)>,
    #[serde(default)]
    asked: bool,
}

#[derive(Default)]
struct Run {
    number: u64,
    place: Option<Place>,
    tree: Option<Arc<Tree>>,
    sqlfluff: HashMap<PathBuf, SetDialect>,
    folders: HashMap<PathBuf, Arc<Folder>>,
    chosen: BTreeMap<PathBuf, Choice>,
    tried: BTreeMap<PathBuf, Choice>,
    asked: HashSet<PathBuf>,
}

static RUN: LazyLock<Mutex<Run>> = LazyLock::new(Mutex::default);

fn run() -> MutexGuard<'static, Run> {
    RUN.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Place {
    fn tree(&self) -> Option<Arc<Tree>> {
        let root = self.root.path();
        let tree = self.only.as_ref().map_or_else(
            || Tree::new(&root, None),
            |sql| {
                let mut config = Config::default();
                config.sql.clone_from(sql);
                Tree::single(&root, config)
            },
        );
        tree.ok().map(Arc::new)
    }
}

pub(crate) fn configure(root: &Path, only: Option<&SqlConfig>) {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let place = Place {
        root: Name::of(&root),
        only: only.cloned(),
    };
    let tree = place.tree();
    let mut run = run();
    *run = Run {
        number: run.number + 1,
        place: Some(place),
        tree,
        ..Run::default()
    };
}

pub(crate) fn forget_all() {
    let mut run = run();
    *run = Run {
        number: run.number + 1,
        ..Run::default()
    };
}

pub(crate) fn configure_below(root: &Path) {
    let known = run().place.as_ref().map(|place| place.root.path());
    let real = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    if known != Some(real) {
        configure(root, None);
    }
}

pub(super) fn told() -> Told {
    let run = run();
    Told {
        run: run.number,
        place: run.place.clone(),
    }
}

pub(super) fn follow(told: &Told) {
    let mut run = run();
    if run.number != told.run {
        *run = Run {
            number: told.run,
            tree: told.place.as_ref().and_then(Place::tree),
            place: told.place.clone(),
            ..Run::default()
        };
    }
}

pub(super) fn learned(file: &Path) -> Learned {
    let run = run();
    Learned {
        chosen: run.chosen.get(file).cloned(),
        tried: run.tried.get(file).cloned(),
        unread: crate::skipped::take_needed()
            .into_iter()
            .map(|(path, reason)| (Name::of(&path), reason))
            .collect(),
        asked: run.asked.contains(file),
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
    if learned.asked {
        _ = run.asked.insert(file.to_path_buf());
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

const CONFIGS_OF_SQLFLUFF: [&str; 5] = [".sqruff", ".sqlfluff", "pep8.ini", "tox.ini", "setup.cfg"];

pub(crate) fn may_choose(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| {
        let mut names = MANIFESTS.iter().chain(&CONFIGS_OF_SQLFLUFF);
        names.any(|known| name == *known) || project::may_be_read(path, name)
    })
}

fn dialect_of_sqlfluff(folder: &Path) -> SetDialect {
    let mut paths = CONFIGS_OF_SQLFLUFF.iter().map(|name| folder.join(name));
    let found = paths.find_map(|path| Some((project::dialect_of_sqlfluff(&path)?, path)));
    let Some((name, path)) = found else {
        return Ok(None);
    };
    let is_in_a_file_of_sqruff = project::is_a_file_of_sqruff(&path);
    let known = DialectKind::from_str(&name).map(|dialect| {
        Some(Written {
            dialect,
            is_in_a_file_of_sqruff,
        })
    });
    known.map_err(|_| {
        let path = crate::skipped::shown(&path);
        format!("{path} names the unknown dialect {name:?}")
    })
}

pub(super) fn of_sqlfluff(file: &Path) -> Result<Option<Written>> {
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

pub(super) fn ask_the_project(file: &Path) {
    _ = run().asked.insert(file.to_path_buf());
}

pub(crate) fn asked_the_project(file: &Path) -> bool {
    run().asked.contains(file)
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

pub(super) fn remembered(file: &Path) -> Option<Choice> {
    run().chosen.get(file).cloned()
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
                .take(MOST_FOLDERS_BESIDE)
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
    let mut entries: Vec<_> = rasp_write::folder_if_allowed(folder)
        .iter()
        .filter_map(|entry| Some((entry.path(), entry.file_type().ok()?)))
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

fn neighbours(
    votes: &BTreeMap<DialectKind, usize>,
    own: Option<DialectKind>,
) -> Option<(DialectKind, usize)> {
    let of_others = votes.iter().map(|(dialect, files)| {
        let own = usize::from(own == Some(*dialect));
        (*dialect, files.saturating_sub(own))
    });
    let of_others: Vec<_> = of_others.filter(|(_, files)| *files > 0).collect();
    let all: usize = of_others.iter().map(|(_, files)| files).sum();
    let (dialect, most) = of_others.into_iter().max_by_key(|(_, files)| *files)?;
    (most * 4 > all * 3).then_some((dialect, most))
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
        let names_a_project = |path: &&Path| {
            MANIFESTS
                .iter()
                .any(|name| rasp_write::is_there(&path.join(name)))
        };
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

    fn drivers(&self) -> Vec<DialectKind> {
        let is_a_driver = |known: &&Evidence| known.rank == Rank::Driver;
        let mut found = self.evidence();
        let found = found.find(|found| found.iter().any(|known| is_a_driver(&known)));
        let found = found.into_iter().flatten().filter(is_a_driver);
        found.map(|known| known.dialect).collect()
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
    DialectKind::Sparksql,
    DialectKind::Clickhouse,
    DialectKind::Duckdb,
    DialectKind::Hive,
    DialectKind::Trino,
];

fn are_kin(one: DialectKind, other: DialectKind) -> bool {
    let mut kin = KIN.iter();
    one == other || kin.any(|kin| kin.contains(&one) && kin.contains(&other))
}

pub(super) fn is_postgres_of_sqlc(file: &Path) -> bool {
    let (file, project) = place(file);
    is_postgres_of_sqlc_in(&project, &file)
}

fn is_postgres_of_sqlc_in(project: &Project, file: &Path) -> bool {
    let covers = |known: &Evidence| known.rank == Rank::Sqlc && known.covers(file);
    let found = project.nearest(covers);
    found.is_some_and(|known| known.dialect == DialectKind::Postgres)
}

fn placed(file: &Path) -> PathBuf {
    let absolute = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
    project::normal(dunce::simplified(&absolute))
}

fn place(file: &Path) -> (PathBuf, Project) {
    let file = placed(file);
    let project = Project::of(&file);
    (file, project)
}

const IGNORE_FILES: [&str; 2] = [".sqruffignore", ".sqlfluffignore"];

pub(crate) fn signs_of(given: &Path, files: &[String]) -> Option<String> {
    let files = files.iter().filter(|file| super::is_sql(file));
    let folder = given.canonicalize();
    let folder = &folder.unwrap_or_else(|_| given.to_path_buf());
    let files: Vec<_> = files.map(|name| (name, folder.join(name))).collect();
    if files.is_empty() {
        return None;
    }
    let (_, project) = place(&folder.join("a.sql"));
    let top = project.top.to_string_lossy().escape_debug().to_string();
    let folders: BTreeSet<_> = files
        .iter()
        .flat_map(|(_, file)| dunce::simplified(file).ancestors().skip(1))
        .filter(|folder| folder.starts_with(&project.top))
        .collect();
    let ignored: Vec<_> = folders
        .into_iter()
        .flat_map(|folder| IGNORE_FILES.map(|name| project::config(&folder.join(name))))
        .collect();
    let parents = files.iter().map(|(_, file)| (file.parent(), file));
    let parents: BTreeMap<_, _> = parents.collect();
    let has_workers = rasp_write::has_workers();
    let known =
        |(parent, file): (_, &PathBuf)| (parent, (config::settings(file).ok(), place(file).1));
    let parents: BTreeMap<_, _> = if has_workers {
        parents.into_par_iter().map(known).collect()
    } else {
        parents.into_iter().map(known).collect()
    };
    let signs = |(name, file): &(&String, PathBuf)| {
        let Some((settings, project)) = parents.get(&file.parent()) else {
            return String::new();
        };
        let file = placed(file);
        let is_set = settings.as_ref().is_none_or(config::sets_dialect);
        let signs = (!is_set).then(|| choices_in(project, &file, ""));
        let near = signs.as_ref().map(|signs| near_in(project, "", signs));
        let around = project.folders.iter().take(FOLDERS_AROUND);
        let votes = around.filter(|_| !is_set).map(|folder| &*folder.votes);
        let votes: Vec<_> = votes.collect();
        let is_of_sqlc = is_postgres_of_sqlc_in(project, &file);
        format!("{name} {is_of_sqlc} {signs:?} {near:?} {votes:?}\n")
    };
    let signs: String = if has_workers {
        files.par_iter().map(signs).collect()
    } else {
        files.iter().map(signs).collect()
    };
    let mut seen = BTreeSet::new();
    let evidence: Vec<_> = parents
        .values()
        .filter(|(settings, _)| !settings.as_ref().is_none_or(config::sets_dialect))
        .flat_map(|(_, project)| &project.folders)
        .filter(|folder| seen.insert(Arc::as_ptr(folder)))
        .map(|folder| (&folder.evidence, &*folder.beside))
        .collect();
    let evidence = format!("{evidence:?}").replace(&top, "");
    let settings: Vec<_> = parents
        .values()
        .map(|(settings, _)| settings.as_ref().map(config::sorted))
        .collect();
    Some(format!("{ignored:?}\n{settings:?}\n{evidence}\n{signs}"))
}

pub(super) fn has_no_comments_with_a_hash(signs: &Signs) -> bool {
    let shown = signs
        .shown
        .filter(|_| signs.names_a_database && !signs.shows_mysql);
    shown.is_some_and(|shown| !hash::WITH_COMMENTS.contains(&shown))
}

pub(super) fn may_be_postgres(signs: &Signs) -> bool {
    let first = signs.choices.first();
    first.is_some_and(|first| first.dialect == DialectKind::Postgres)
}

pub(super) fn may_be_clickhouse(signs: &Signs) -> bool {
    let mut choices = signs.choices.iter();
    choices.any(|choice| choice.dialect == DialectKind::Clickhouse)
}

pub(super) fn others(signs: &Signs) -> impl Iterator<Item = Choice> {
    let is_tried =
        |dialect: &DialectKind| signs.choices.iter().any(|sign| sign.dialect == *dialect);
    let is_shown = |dialect: &DialectKind| {
        let mut choices = signs.choices.iter();
        choices.any(|choice| choice.dialect == *dialect && choice.sign != Sign::Parser)
    };
    let because = |sign| {
        move |dialect| Choice {
            dialect,
            sign,
            why: "the first that can read them".to_owned(),
        }
    };
    let kin = KIN
        .iter()
        .filter(move |kin| kin.iter().any(is_shown))
        .copied()
        .flatten();
    let mut seen = BTreeSet::new();
    let may_be = |dialect: &DialectKind| {
        let mut drivers = signs.drivers.iter();
        signs.drivers.is_empty() || drivers.any(|driver| are_kin(*driver, *dialect))
    };
    let common = COMMON
        .iter()
        .filter(move |dialect| !signs.is_of_a_project && may_be(dialect))
        .copied();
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
    near_in(&place(file).1, text, signs)
}

fn near_in(project: &Project, text: &str, signs: &Signs) -> Vec<Choice> {
    let mut seen: BTreeSet<_> = signs.choices.iter().map(|choice| choice.dialect).collect();
    if has_slash_comments(text) {
        _ = seen.insert(DialectKind::Duckdb);
    }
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
    choices_in(&project, &file, text)
}

fn choices_in(project: &Project, file: &Path, text: &str) -> Signs {
    let of = |dialect, sign, why: &str| Choice {
        dialect,
        sign,
        why: why.to_owned(),
    };
    let covering = RANKS
        .iter()
        .filter_map(|rank| project.nearest(|known| known.rank == *rank && known.covers(file)));
    let mut choices = Vec::new();
    for evidence in covering {
        let choice = project.because(evidence);
        if evidence.rank.settles() {
            return Signs {
                names_a_database: true,
                is_of_a_project: true,
                shows_mysql: false,
                drivers: Vec::new(),
                shown: Some(choice.dialect),
                choices: vec![choice],
            };
        }
        choices.push(choice);
    }
    let is_covered = !choices.is_empty();
    let inside = file.strip_prefix(&project.top).unwrap_or(file);
    choices.extend(names::dialects(inside).into_iter().map(|(dialect, name)| {
        of(
            dialect,
            Sign::Proof,
            &format!("the name `{}`", on_one_line(&name)),
        )
    }));
    let names_a_database = !choices.is_empty();
    let nearest = RANKS.iter().filter_map(|rank| {
        let nearest = project.nearest(|known| known.rank == *rank)?;
        Some(Choice {
            sign: Sign::Driver,
            ..project.because(nearest)
        })
    });
    let nearest: Vec<_> = nearest.collect();
    let named = choices.first().map(|choice| choice.dialect);
    let Scores { clear, all } = syntax::dialects(text);
    let mut near = project.folders.iter().take(FOLDERS_AROUND);
    let around = near.find_map(|folder| neighbours(&folder.votes, clear));
    let speaks_against_the_name = |dialect| named.is_some_and(|named| !are_kin(named, dialect));
    let (against, around): (Vec<_>, Vec<_>) = around
        .into_iter()
        .partition(|(dialect, _)| speaks_against_the_name(*dialect));
    let around = around.first().map(|(dialect, _)| *dialect);
    let of_the_project = nearest.first().map(|choice| choice.dialect);
    let known = named.or(of_the_project);
    let sure = clear.filter(|clear| {
        let is_sure = |score: &syntax::Score| score.dialect == *clear && score.is_sure();
        all.iter().any(is_sure)
    });
    let shown = named.or(around).or(of_the_project).or(sure);
    let drivers = project.drivers();
    let speaks_for = |dialect: DialectKind| {
        let is_known = known.is_some_and(|known| are_kin(known, dialect));
        let is_open = known.is_none() && drivers.is_empty();
        is_known || is_open || drivers.iter().any(|driver| are_kin(*driver, dialect))
    };
    let syntax = |dialect| {
        let is_unsure = |score: &syntax::Score| score.dialect == dialect && !score.is_sure();
        let is_that_of_many = |(against, files): &(DialectKind, usize)| {
            *against == dialect && !is_covered && *files >= FILES_AGAINST_A_NAME
        };
        let is_around = around == Some(dialect) || against.iter().any(is_that_of_many);
        let needs_proof = !speaks_for(dialect) && !is_around && all.iter().any(is_unsure);
        let sign = if needs_proof {
            Sign::Parser
        } else {
            Sign::Syntax
        };
        of(dialect, sign, SYNTAX)
    };
    choices.extend(clear.map(syntax));
    choices.extend(around.map(|dialect| of(dialect, Sign::Syntax, AROUND)));
    choices.extend(
        against
            .iter()
            .filter(|_| !is_covered)
            .map(|(dialect, files)| {
                let sign = if *files < FILES_AGAINST_A_NAME {
                    Sign::Parser
                } else {
                    Sign::Syntax
                };
                of(*dialect, sign, AROUND)
            }),
    );
    choices.extend(nearest);
    let of_known = all
        .iter()
        .filter(|score| known.is_some_and(|known| are_kin(known, score.dialect)));
    let least = of_known.map(|score| score.points).max().unwrap_or(0);
    let others = all.iter().filter(|score| score.points > least);
    choices.extend(others.map(|score| syntax(score.dialect)));
    let is_mysql = |dialect: &DialectKind| are_kin(DialectKind::Mysql, *dialect);
    let mut of_mysql = all.iter().filter(|score| is_mysql(&score.dialect));
    let is_clearly_mysql =
        clear.as_ref().is_some_and(is_mysql) && of_mysql.all(syntax::Score::is_sure);
    let shows_mysql = is_clearly_mysql || (!drivers.is_empty() && drivers.iter().all(is_mysql));
    let mut seen = BTreeSet::from([DialectKind::Ansi]);
    choices.retain(|choice| seen.insert(choice.dialect));
    choices.truncate(MOST_TRIES);
    Signs {
        names_a_database,
        is_of_a_project: known.is_some(),
        shows_mysql,
        drivers,
        shown,
        choices,
    }
}
