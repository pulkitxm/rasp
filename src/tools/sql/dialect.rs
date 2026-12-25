use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::str::FromStr as _;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use anyhow::{Result, anyhow};
use rayon::prelude::*;
use sqruff_lib_core::dialects::init::DialectKind;

use self::project::{Evidence, Rank};
use self::syntax::Scores;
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
const ENOUGH_TO_SPEAK_AGAINST_A_NAME: usize = 5;
const LARGEST_NEIGHBOUR: u64 = 64 * 1024;
const MOST_FOLDERS: usize = 64;
const MOST_FOLDERS_BESIDE: usize = 1000;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sign {
    Proof,
    Driver,
    Syntax,
    Parser,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Choice {
    pub(super) dialect: DialectKind,
    pub(super) sign: Sign,
    pub(super) shown: Option<DialectKind>,
    why: String,
}

impl Choice {
    pub(super) const fn plain(dialect: DialectKind, only_the_parser_chose: bool) -> Self {
        Self {
            dialect,
            sign: if only_the_parser_chose {
                Sign::Parser
            } else {
                Sign::Syntax
            },
            shown: None,
            why: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Known {
    Settled,
    Named,
    OfTheProject,
    Nothing,
}

#[derive(Debug)]
pub(super) struct Signs {
    known: Known,
    shows_mysql: bool,
    drivers: Vec<DialectKind>,
    shown: Option<DialectKind>,
    pub(super) choices: Vec<Choice>,
}

impl Signs {
    pub(super) const fn none() -> Self {
        Self {
            known: Known::OfTheProject,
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

type SetDialect = Result<Option<DialectKind>, String>;

#[derive(Default)]
struct Run {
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

pub(crate) fn configure(root: &Path, only: Option<&SqlConfig>) {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let tree = only.map_or_else(
        || Tree::new(&root, None),
        |sql| {
            let mut config = Config::default();
            config.sql.clone_from(sql);
            Tree::single(&root, config)
        },
    );
    *run() = Run {
        tree: tree.ok().map(Arc::new),
        ..Run::default()
    };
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
        shown: None,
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
            shown: Some(evidence.dialect),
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

fn are_kin(one: DialectKind, other: DialectKind) -> bool {
    let mut kin = KIN.iter();
    one == other || kin.any(|kin| kin.contains(&one) && kin.contains(&other))
}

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

const IGNORE_FILES: [&str; 2] = [".sqruffignore", ".sqlfluffignore"];

pub(crate) fn signs_of(folder: &Path, files: &[String]) -> Option<String> {
    let files = files.iter().filter(|file| super::is_sql(file));
    let files: Vec<_> = files.map(|name| (name, folder.join(name))).collect();
    if files.is_empty() {
        return None;
    }
    configure(&crate::config::root_of(folder), None);
    let (_, project) = place(&folder.join("a.sql"));
    let folders: BTreeSet<_> = files
        .iter()
        .flat_map(|(_, file)| dunce::simplified(file).ancestors().skip(1))
        .filter(|folder| folder.starts_with(&project.top))
        .collect();
    let ignored: Vec<_> = folders
        .into_iter()
        .flat_map(|folder| IGNORE_FILES.map(|name| project::config(&folder.join(name))))
        .collect();
    let settings: BTreeMap<_, _> = files
        .iter()
        .map(|(_, file)| (file.parent(), file))
        .collect::<BTreeMap<_, _>>()
        .into_par_iter()
        .map(|(parent, file)| (parent, config::settings(file).ok()))
        .collect();
    let signs = files.par_iter().map(|(name, file)| {
        let settings = settings.get(&file.parent()).and_then(Option::as_ref);
        let is_set = settings.is_none_or(config::sets_dialect);
        let choices = (!is_set).then(|| (choices(file, ""), near_a_file(file)));
        format!("{name} {} {choices:?}\n", is_postgres_of_sqlc(file))
    });
    let signs: String = signs.collect();
    let settings: Vec<_> = settings
        .values()
        .map(|settings| settings.as_ref().map(config::sorted))
        .collect();
    Some(format!("{ignored:?}\n{settings:?}\n{signs}"))
}

pub(super) fn has_no_comments_with_a_hash(signs: &Signs) -> bool {
    let shown = signs
        .shown
        .filter(|_| matches!(signs.known, Known::Settled | Known::Named) && !signs.shows_mysql);
    shown.is_some_and(|shown| !hash::WITH_COMMENTS.contains(&shown))
}

pub(super) const fn is_settled(signs: &Signs) -> bool {
    matches!(signs.known, Known::Settled)
}

pub(super) const fn shows_mysql(signs: &Signs) -> bool {
    signs.shows_mysql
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
        move |dialect: &DialectKind| Choice {
            dialect: *dialect,
            sign,
            shown: signs.shown,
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
        .filter(move |dialect| signs.known == Known::Nothing && may_be(dialect));
    kin.map(because(Sign::Syntax))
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

fn near_a_file(file: &Path) -> Vec<DialectKind> {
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
    let mut seen = BTreeSet::new();
    near.filter(|dialect| seen.insert(*dialect)).collect()
}

pub(super) fn near(file: &Path, text: &str, signs: &Signs) -> Vec<Choice> {
    let mut seen: BTreeSet<_> = signs.choices.iter().map(|choice| choice.dialect).collect();
    if has_slash_comments(text) {
        _ = seen.insert(DialectKind::Duckdb);
    }
    near_a_file(file)
        .into_iter()
        .filter(|dialect| NEAR.contains(dialect) && seen.insert(*dialect))
        .map(|dialect| Choice {
            dialect,
            sign: Sign::Syntax,
            shown: signs.shown,
            why: "the syntax of other files of the project".to_owned(),
        })
        .collect()
}

pub(super) fn choices(file: &Path, text: &str) -> Signs {
    let (file, project) = place(file);
    let of = |dialect, sign, why: &str| Choice {
        dialect,
        sign,
        shown: None,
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
                known: Known::Settled,
                shows_mysql: false,
                drivers: Vec::new(),
                shown: choice.shown,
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
    let mut near = project.folders.iter().take(2);
    let around = near.find_map(|folder| neighbours(&folder.votes, clear));
    let (around, around_a_name) = match (around, named) {
        (Some((around, files)), Some(named)) if !are_kin(named, around) => {
            let sign = if files < ENOUGH_TO_SPEAK_AGAINST_A_NAME {
                Sign::Parser
            } else {
                Sign::Syntax
            };
            (None, Some(of(around, sign, AROUND)))
        }
        _ => (around.map(|(around, _)| around), None),
    };
    let of_the_project = nearest.first().map(|choice| choice.dialect);
    let known = named.or(of_the_project);
    let shown = named.or(around).or(of_the_project);
    let drivers = project.drivers();
    let speaks_for = |dialect: DialectKind| {
        let is_known = known.is_some_and(|known| are_kin(known, dialect));
        let is_open = known.is_none() && drivers.is_empty();
        is_known || is_open || drivers.iter().any(|driver| are_kin(*driver, dialect))
    };
    let syntax = |dialect| {
        let is_unsure = |score: &syntax::Score| score.dialect == dialect && !score.is_sure();
        let needs_proof =
            !speaks_for(dialect) && around != Some(dialect) && all.iter().any(is_unsure);
        let sign = if needs_proof {
            Sign::Parser
        } else {
            Sign::Syntax
        };
        of(dialect, sign, SYNTAX)
    };
    let agrees = |around: &Choice| around.sign == Sign::Syntax && clear == Some(around.dialect);
    choices.extend(around_a_name.clone().filter(agrees));
    choices.extend(clear.map(syntax));
    choices.extend(around.map(|dialect| of(dialect, Sign::Syntax, AROUND)));
    choices.extend(around_a_name);
    choices.extend(nearest);
    let of_known = all
        .iter()
        .filter(|score| known.is_some_and(|known| are_kin(known, score.dialect)));
    let least = of_known.map(|score| score.points).max().unwrap_or(0);
    let others = all.iter().filter(|score| score.points > least);
    choices.extend(others.map(|score| syntax(score.dialect)));
    let is_mysql = |dialect: &DialectKind| are_kin(DialectKind::Mysql, *dialect);
    let shows_mysql = clear.as_ref().is_some_and(is_mysql)
        || (!drivers.is_empty() && drivers.iter().all(is_mysql));
    let mut seen = BTreeSet::from([DialectKind::Ansi]);
    choices.retain(|choice| seen.insert(choice.dialect));
    choices.truncate(MOST_TRIES);
    for choice in &mut choices {
        choice.shown = shown;
    }
    Signs {
        known: if names_a_database {
            Known::Named
        } else if known.is_some() {
            Known::OfTheProject
        } else {
            Known::Nothing
        },
        shows_mysql,
        drivers,
        shown,
        choices,
    }
}
