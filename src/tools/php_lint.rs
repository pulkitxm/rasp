use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::io::Write as _;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow, bail};
use mago_allocator::LocalArena;
use mago_database::file::{File, FileId};
use mago_database::{DatabaseReader as _, ReadDatabase};
use mago_extension::{WorkerCommand, WorkerPool, WorkerPoolOptions};
use mago_linter::Linter;
use mago_linter::external::ExternalLinter;
use mago_linter::integration::{Integration, IntegrationSet};
use mago_linter::registry::RuleRegistry;
use mago_linter::settings::{RulesSettings, Settings as LinterSettings};
use mago_names::resolver::NameResolver;
use mago_reporting::baseline::{Baseline, BaselineVariant, LooseBaseline, StrictBaseline};
use mago_reporting::{Issue as Reported, IssueCollection, Level};
use mago_semantics::SemanticsChecker;
use mago_syntax::parser::parse_file_borrowed_with_settings;
use mago_text_edit::Safety;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Crashed;
use super::php::{Edit, Issue, Position, SAFE_FIXES};
use super::php_format::{Given, Refusal, STACK, Settings};
use crate::child::{Limits, Stopped};

pub(crate) const CHILD: &str = "--serve-php-lint";
const NAME: &str = "mago's linter";

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Task {
    Report,
    Fix,
    Parse,
}

#[derive(Serialize)]
struct Asking<'a> {
    task: Task,
    dir: OsString,
    given: &'a Given,
    names: &'a [String],
}

#[derive(Deserialize)]
struct Asked {
    task: Task,
    dir: OsString,
    given: Given,
    names: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Answer {
    pub(super) issues: Vec<Issue>,
    pub(super) left_out: Vec<String>,
    pub(super) unread_baseline: Option<(String, String)>,
}

pub(super) fn ask(
    task: Task,
    dir: &Path,
    given: &Given,
    names: &[String],
    limits: Limits,
) -> Result<Answer> {
    let asking = Asking {
        task,
        dir: dir.into(),
        given,
        names,
    };
    let output = crate::child::output(
        crate::child::rasp()?.arg(CHILD),
        Some(&serde_json::to_string(&asking)?),
        limits,
    )
    .map_err(|error| match error.downcast::<Stopped>() {
        Ok(stopped) => stopped.of(NAME).into(),
        Err(error) => error,
    })?;
    if let Ok(answer) = serde_json::from_slice::<Result<Answer, Refusal>>(&output.stdout) {
        return answer.map_err(Refusal::error);
    }
    let reason = super::reason(&output);
    Err(Crashed(if reason.contains("overflowed its stack") {
        format!("{NAME} ran out of stack")
    } else {
        format!("{NAME} crashed: {reason}")
    })
    .into())
}

pub(crate) fn serve() -> Result<()> {
    let asked: Asked = serde_json::from_reader(std::io::stdin().lock())?;
    let answer = asked.answer().map_err(|error| Refusal::new(&error));
    let mut stdout = std::io::stdout().lock();
    stdout.write_all(&serde_json::to_vec(&answer)?)?;
    Ok(stdout.flush()?)
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
struct Section {
    excludes: Vec<String>,
    integrations: Vec<Integration>,
    rules: RulesSettings,
    baseline: Option<PathBuf>,
    #[serde(rename = "baseline-variant")]
    _baseline_variant: Option<BaselineVariant>,
    #[serde(rename = "minimum-fail-level")]
    minimum_fail_level: Option<Level>,
}

#[derive(Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
struct Host {
    enabled: bool,
    command: Vec<String>,
    workers: usize,
    working_directory: PathBuf,
    environment: BTreeMap<String, String>,
    inherit_environment: bool,
    maximum_payload_size: u32,
    request_timeout_ms: u64,
    shutdown_timeout_ms: u64,
    stderr_tail_size: usize,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            enabled: true,
            command: Vec::new(),
            workers: 0,
            working_directory: PathBuf::new(),
            environment: BTreeMap::new(),
            inherit_environment: true,
            maximum_payload_size: 64 * 1024 * 1024,
            request_timeout_ms: 30_000,
            shutdown_timeout_ms: 250,
            stderr_tail_size: 64 * 1024,
        }
    }
}

impl Host {
    fn start(&self, name: &str, base: &Path, threads: usize) -> Result<Arc<WorkerPool>> {
        let Some((program, arguments)) = self
            .command
            .split_first()
            .filter(|(program, _)| !program.is_empty())
        else {
            bail!("extension host `{name}` must define a non-empty command");
        };
        let is_a_path = Path::new(program).components().count() > 1;
        let program = if is_a_path {
            base.join(program).into_os_string()
        } else {
            program.into()
        };
        let mut command = WorkerCommand::new(program)
            .with_arguments(arguments)
            .with_current_directory(base.join(&self.working_directory))
            .with_clear_environment(!self.inherit_environment);
        for (key, value) in &self.environment {
            command = command.with_environment(key, value);
        }
        let options = WorkerPoolOptions {
            maximum_payload_size: usize::try_from(self.maximum_payload_size)?,
            request_timeout: Duration::from_millis(self.request_timeout_ms),
            shutdown_timeout: Duration::from_millis(self.shutdown_timeout_ms),
            stderr_tail_size: self.stderr_tail_size,
        };
        let pool = if let Some(workers) = NonZeroUsize::new(self.workers) {
            WorkerPool::spawn(command, workers, options)
        } else {
            let most = NonZeroUsize::new(threads).unwrap_or(NonZeroUsize::MIN);
            WorkerPool::spawn_adaptive(command, most, options)
        };
        pool.map(Arc::new)
            .map_err(|error| anyhow!("extension host `{name}`: {error}"))
    }
}

fn section<T: Default + for<'de> Deserialize<'de>>(
    given: &Given,
    name: &str,
    value: Option<Value>,
) -> Result<T> {
    value.map_or_else(
        || Ok(T::default()),
        |value| {
            serde_json::from_value(value)
                .map_err(|error| given.refuse(&format!("invalid `{name}`: {error}")))
        },
    )
}

impl Asked {
    fn answer(&self) -> Result<Answer> {
        let mut settings = Settings::of(&self.given)?;
        let linter: Section = section(&self.given, "linter", settings.linter.take())?;
        let hosts: BTreeMap<String, Host> = section(
            &self.given,
            "extension-hosts",
            settings.extension_hosts.take(),
        )?;
        let is_alone = self.names.len() == 1;
        let threads = rayon::ThreadPoolBuilder::new()
            .num_threads(settings.threads.min(self.names.len()))
            .stack_size(if is_alone {
                STACK
            } else {
                settings.stack_size.min(STACK)
            })
            .build()?;
        threads.install(|| self.lint(&settings, linter, &hosts))
    }

    fn lint(
        &self,
        settings: &Settings,
        linter: Section,
        hosts: &BTreeMap<String, Host>,
    ) -> Result<Answer> {
        let (database, names, left_out) = self.load(settings, &linter.excludes)?;
        let baseline = linter
            .baseline
            .map(|path| settings.source.workspace.join(path));
        let fails_at = linter.minimum_fail_level.unwrap_or(Level::Warning);
        let glob = settings.source.glob.settings();
        let wanted = LinterSettings {
            php_version: settings.php_version,
            integrations: IntegrationSet::from_slice(&linter.integrations),
            rules: linter.rules,
            glob,
        };
        let mut external = None;
        let registry = match self.task {
            Task::Parse => None,
            Task::Fix => {
                let safe: Vec<String> = RuleRegistry::build(&wanted, None, false)
                    .rules()
                    .iter()
                    .map(|rule| rule.code().to_owned())
                    .filter(|code| SAFE_FIXES.contains(&code.as_str()))
                    .collect();
                if safe.is_empty() {
                    return Ok(Answer::default());
                }
                Some(RuleRegistry::build(&wanted, Some(&safe), false))
            }
            Task::Report => {
                if !database.is_empty() {
                    external = self.start(hosts, settings, &wanted)?;
                }
                Some(RuleRegistry::build(&wanted, None, false))
            }
        };
        let run = Run {
            settings,
            registry: registry.map(Arc::new),
            external,
        };
        let mut found = run.all(&database)?;
        let mut unread_baseline = None;
        if let Some(path) = baseline {
            match read_baseline(&path) {
                Ok(baseline) => found = baseline.filter_issues(found, &database),
                Err(reason) => {
                    unread_baseline = Some((path.display().to_string(), format!("{reason:#}")));
                }
            }
        }
        Ok(Answer {
            issues: found
                .iter()
                .filter_map(|issue| told(issue, &database, &names, fails_at))
                .collect(),
            left_out,
            unread_baseline,
        })
    }

    fn load(&self, settings: &Settings, excludes: &[String]) -> Result<Loaded> {
        let dir = Path::new(&self.dir);
        let dir = dir
            .canonicalize()
            .with_context(|| format!("cannot open {}", dir.display()))?;
        let workspace = &settings.source.workspace;
        let paths: Vec<PathBuf> = self
            .names
            .iter()
            .map(|name| settled(dir.join(name), workspace))
            .collect();
        let database = settings.load(
            paths
                .iter()
                .map(|path| path.strip_prefix(workspace).unwrap_or(path)),
            excludes,
        )?;
        let loaded: HashMap<PathBuf, FileId> = database
            .files()
            .filter_map(|file| Some((file.path.clone()?, file.id)))
            .collect();
        let mut names = HashMap::new();
        let mut left_out = Vec::new();
        for (path, name) in paths.iter().zip(&self.names) {
            if let Some(id) = loaded.get(path) {
                drop(names.insert(*id, name.clone()));
            } else {
                left_out.push(name.clone());
            }
        }
        Ok((database, names, left_out))
    }

    fn start(
        &self,
        hosts: &BTreeMap<String, Host>,
        settings: &Settings,
        wanted: &LinterSettings,
    ) -> Result<Option<ExternalLinter>> {
        let base = self
            .given
            .config()
            .and_then(Path::parent)
            .unwrap_or(&settings.source.workspace);
        let pools = hosts
            .iter()
            .filter(|(_, host)| host.enabled)
            .map(|(name, host)| host.start(name, base, settings.threads))
            .collect::<Result<Vec<_>>>()?;
        if pools.is_empty() {
            return Ok(None);
        }
        let mut external = ExternalLinter::initialize(pools, settings.php_version)?;
        external.configure(&wanted.rules.extensions, wanted.glob)?;
        Ok(Some(external))
    }
}

type Loaded = (ReadDatabase, HashMap<FileId, String>, Vec<String>);

fn settled(path: PathBuf, workspace: &Path) -> PathBuf {
    if path.starts_with(workspace) {
        return path;
    }
    path.parent()
        .and_then(|dir| dir.canonicalize().ok())
        .zip(path.file_name())
        .map(|(dir, name)| dir.join(name))
        .unwrap_or(path)
}

struct Run<'a> {
    settings: &'a Settings,
    registry: Option<Arc<RuleRegistry>>,
    external: Option<ExternalLinter>,
}

impl Run<'_> {
    fn all(&self, database: &ReadDatabase) -> Result<IssueCollection> {
        let files: Vec<Arc<File>> = database.files().collect();
        let found = files
            .par_iter()
            .map_init(LocalArena::new, |arena, file| {
                let found = self.one(arena, file);
                arena.reset();
                found
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(found.into_iter().flatten().collect())
    }

    fn one(&self, arena: &LocalArena, file: &File) -> Result<IssueCollection> {
        let version = self.settings.php_version;
        let program = parse_file_borrowed_with_settings(arena, file, self.settings.parser());
        let mut found: IssueCollection = program.errors.iter().map(Reported::from).collect();
        let Some(registry) = &self.registry else {
            return Ok(found);
        };
        let names = NameResolver::new(arena).resolve(program);
        found.extend(SemanticsChecker::new(version).check(file, program, &names));
        let linter = Linter::from_registry(arena, Arc::clone(registry), version);
        found.extend(match &self.external {
            Some(external) => linter.lint_with_external(file, program, &names, external)?,
            None => linter.lint(file, program, &names),
        });
        Ok(found)
    }
}

fn read_baseline(path: &Path) -> Result<Baseline> {
    #[derive(Deserialize)]
    struct Header {
        #[serde(default)]
        variant: Option<BaselineVariant>,
    }
    let text = std::fs::read_to_string(path)?;
    Ok(match toml::from_str::<Header>(&text)?.variant {
        Some(BaselineVariant::Loose) => Baseline::Loose(toml::from_str::<LooseBaseline>(&text)?),
        _ => Baseline::Strict(toml::from_str::<StrictBaseline>(&text)?),
    })
}

fn code_follows(after: &[u8]) -> bool {
    let mut line = after
        .split(|byte| *byte == b'\n')
        .next()
        .unwrap_or_default();
    loop {
        line = line.trim_ascii();
        if line.is_empty() || line.starts_with(b"#") || line.starts_with(b"//") {
            return false;
        }
        let comment = line.strip_prefix(b"/*");
        let Some((inside, end)) =
            comment.and_then(|inside| Some((inside, memchr::memmem::find(inside, b"*/")?)))
        else {
            return true;
        };
        line = inside.get(end + 2..).unwrap_or_default();
    }
}

fn told(
    issue: &Reported,
    database: &ReadDatabase,
    names: &HashMap<FileId, String>,
    fails_at: Level,
) -> Option<Issue> {
    let place = issue
        .annotations
        .iter()
        .find(|annotation| annotation.is_primary())
        .or_else(|| issue.annotations.first())?
        .span;
    let file = database.get_ref(&place.file_id).ok()?;
    let position = |offset| {
        let line = file.line_number(offset);
        let start = *file.lines.get(usize::try_from(line).ok()?)?;
        let end = usize::try_from(offset).ok()?.min(file.contents.len());
        let before = file.contents.get(usize::try_from(start).ok()?..end);
        let before = before.unwrap_or_default();
        Some(Position {
            line: usize::try_from(line).ok()? + 1,
            column: String::from_utf8_lossy(before).chars().count() + 1,
        })
    };
    let edits = issue.edits.get(&place.file_id).into_iter().flatten();
    Some(Issue {
        name: names.get(&place.file_id)?.clone(),
        size: file.contents.len(),
        is_error: issue.level >= fails_at,
        code: issue.code.clone().unwrap_or_default(),
        message: issue.message.to_string(),
        start: position(place.start.offset)?,
        end: position(place.end.offset)?,
        code_follows: usize::try_from(place.end.offset)
            .ok()
            .and_then(|end| file.contents.get(end..))
            .is_some_and(code_follows),
        edits: edits
            .map(|edit| {
                Some(Edit {
                    range: usize::try_from(edit.range.start).ok()?
                        ..usize::try_from(edit.range.end).ok()?,
                    new_text: edit.new_text.clone(),
                    is_safe: edit.safety == Safety::Safe,
                })
            })
            .collect::<Option<_>>()?,
    })
}
