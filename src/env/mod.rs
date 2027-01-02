pub(crate) mod dotenv;
pub(crate) mod spec;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::LazyLock;
use std::time::Instant;

use anyhow::{Context as _, Result};
use clap::{Args, Subcommand};
use globset::Glob;
use regex::Regex;
use schemars::JsonSchema;
use serde::Deserialize;

use self::dotenv::Entry;
pub(crate) use self::spec::VarSpec;
use crate::diagnostic::{Diagnostic, Severity};
use crate::engine::Outcome;
use crate::output::{self, Format};

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EnvConfig {
    #[serde(default)]
    pub(crate) files: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) example: Option<String>,
    #[serde(default)]
    pub(crate) schema: Option<String>,
    #[serde(default)]
    pub(crate) allow_extra: bool,
    #[serde(default)]
    pub(crate) vars: BTreeMap<String, VarSpec>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum EnvCommand {
    #[command(
        about = "Check .env files against the schema in rasp.toml or .env.schema and keep .env.example in sync, never printing values"
    )]
    Check(CheckArgs),
}

#[derive(Debug, Args)]
pub(crate) struct CheckArgs {
    #[arg(
        help = "Env files to check, defaults to [env].files or .env and .env.* in the project root"
    )]
    files: Vec<PathBuf>,
    #[arg(
        long,
        value_enum,
        help = "Output format, defaults to pretty, or github inside GitHub Actions"
    )]
    format: Option<Format>,
    #[arg(
        long,
        help = "Also check the current process environment against the schema"
    )]
    process: bool,
    #[arg(long, help = "Exit non-zero when warnings are found")]
    deny_warnings: bool,
    #[arg(long, help = "Path to a rasp.toml")]
    config: Option<PathBuf>,
    #[arg(
        long,
        short,
        help = "Print only the problem count; machine formats print in full"
    )]
    quiet: bool,
}

pub(crate) fn command(command: EnvCommand) -> Result<ExitCode> {
    match command {
        EnvCommand::Check(args) => check(&args),
    }
}

const SKIPPED_SUFFIXES: &[&str] = &[
    ".example",
    ".sample",
    ".template",
    ".schema",
    ".dist",
    ".defaults",
];

fn is_env_name(name: &str) -> bool {
    (name == ".env" || name.starts_with(".env."))
        && !SKIPPED_SUFFIXES.iter().any(|s| name.ends_with(s))
}

fn is_there(path: &Path) -> bool {
    path.is_file() || path.is_symlink() && !path.is_dir()
}

fn before_the_glob(pattern: &str) -> &str {
    let pattern = pattern.trim_start_matches("./");
    let end = pattern.find(['*', '?', '[', '{']).unwrap_or(pattern.len());
    pattern.get(..end).unwrap_or(pattern)
}

fn name_if_it_may_hide_one(error: &ignore::Error, root: &Path, patterns: &[String]) {
    let may_hold_one = match error {
        ignore::Error::WithPath { path, .. } => {
            let mut folder = crate::engine::relative(root, path);
            if !folder.is_empty() {
                folder.push('/');
            }
            patterns.iter().any(|pattern| {
                let start = before_the_glob(pattern);
                start.starts_with(&folder) || folder.starts_with(start)
            })
        }
        ignore::Error::WithDepth { err, .. } => {
            return name_if_it_may_hide_one(err, root, patterns);
        }
        ignore::Error::Loop { .. } => false,
        _ => true,
    };
    if may_hold_one {
        crate::skipped::walk_error(error);
    }
}

fn discover(root: &Path, config: &EnvConfig, warnings: &mut Vec<String>) -> Result<Vec<PathBuf>> {
    let Some(patterns) = &config.files else {
        let mut found: Vec<PathBuf> = std::fs::read_dir(root)?
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|t| !t.is_dir()))
            .filter(|entry| is_env_name(&entry.file_name().to_string_lossy()))
            .map(|entry| entry.path())
            .collect();
        found.sort();
        return Ok(found);
    };
    let mut builder = globset::GlobSetBuilder::new();
    let (globs, names): (Vec<String>, Vec<String>) = patterns
        .iter()
        .cloned()
        .partition(|pattern| pattern.contains(['*', '?', '[', '{']));
    for pattern in &globs {
        _ = builder.add(
            Glob::new(pattern.trim_start_matches("./"))
                .with_context(|| format!("bad glob `{pattern}` in [env].files"))?,
        );
    }
    let set = builder.build()?;
    let mut walk = rasp_grep::ignore::WalkBuilder::new(root);
    _ = walk
        .hidden(false)
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .ignore(false)
        .filter_entry(|entry| {
            let name = entry.file_name();
            !(entry.depth() > 0
                && entry.file_type().is_some_and(|t| t.is_dir())
                && (name == ".git"
                    || name == "node_modules"
                    || name == ".rasp"
                    || name == "target"))
        });
    let (entries, errors) = walk.found();
    for error in errors {
        name_if_it_may_hide_one(&crate::skipped::of_our_walk(error), root, &globs);
    }
    let matched: Vec<PathBuf> = entries
        .into_iter()
        .filter(|entry| entry.file_type().is_some_and(|t| !t.is_dir()))
        .map(rasp_grep::ignore::DirEntry::into_path)
        .filter(|path| {
            path.strip_prefix(root)
                .is_ok_and(|relative| set.is_match(relative.to_string_lossy().replace('\\', "/")))
        })
        .collect();
    for pattern in &globs {
        let glob = Glob::new(pattern.trim_start_matches("./"))?.compile_matcher();
        if !matched
            .iter()
            .any(|path| glob.is_match(crate::engine::relative(root, path)))
        {
            warnings.push(format!("[env].files has {pattern}, which matches no file"));
        }
    }
    let mut found: Vec<PathBuf> = matched
        .into_iter()
        .filter(|path| {
            path.file_name().is_some_and(|name| {
                !SKIPPED_SUFFIXES
                    .iter()
                    .any(|s| name.to_string_lossy().ends_with(s))
            })
        })
        .collect();
    for name in names {
        let path = root.join(name.trim_start_matches("./"));
        if SKIPPED_SUFFIXES.iter().any(|end| name.ends_with(end)) {
            continue;
        }
        if is_there(&path) {
            found.push(path);
        } else {
            warnings.push(format!(
                "[env].files names {name}, which is not there, so it was not checked"
            ));
        }
    }
    found.sort();
    found.dedup();
    Ok(found)
}

#[derive(Debug)]
struct Reporter<'a> {
    root: &'a Path,
    diagnostics: Vec<Diagnostic>,
}

impl Reporter<'_> {
    #[expect(
        clippy::too_many_arguments,
        reason = "each finding names its file, line, key, level, rule and message"
    )]
    fn push(
        &mut self,
        path: &Path,
        line: usize,
        key: &str,
        severity: Severity,
        rule: &str,
        message: String,
    ) {
        let display = if path.as_os_str().is_empty() {
            "(process environment)".to_owned()
        } else {
            crate::engine::relative(self.root, path)
        };
        self.diagnostics.push(Diagnostic {
            rule: rule.into(),
            severity,
            path: display.into(),
            line: line.max(1),
            column: 1,
            end_line: line.max(1),
            end_column: key.chars().count() + 1,
            message: message.into(),
            source: None,
            fixable: false,
            unsafe_fix: false,
        });
    }
}

#[derive(Debug)]
struct Parsed {
    path: PathBuf,
    entries: Vec<Entry>,
}

impl Parsed {
    fn keys(&self) -> BTreeMap<&str, &Entry> {
        let mut keys = BTreeMap::new();
        for entry in &self.entries {
            _ = keys.insert(entry.key.as_str(), entry);
        }
        keys
    }
}

fn load_file(path: &Path, reporter: &mut Reporter<'_>) -> Result<Parsed> {
    let text = rasp_write::read_to_string(path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    let (entries, errors) = dotenv::parse(&text);
    for error in errors {
        reporter.push(
            path,
            error.line,
            "",
            Severity::Error,
            "env-syntax",
            error.message,
        );
    }
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for entry in &entries {
        if let Some(first) = seen.insert(entry.key.clone(), entry.line) {
            reporter.push(
                path,
                entry.line,
                &entry.key,
                Severity::Warn,
                "env-duplicate",
                format!(
                    "{} is set again here; line {first} is overridden",
                    entry.key
                ),
            );
        }
    }
    Ok(Parsed {
        path: path.to_path_buf(),
        entries,
    })
}

fn check_values(
    source: &Path,
    values: &BTreeMap<String, (String, usize)>,
    vars: &BTreeMap<String, VarSpec>,
    allow_extra: bool,
    reporter: &mut Reporter<'_>,
    own: &BTreeSet<String>,
) {
    for (key, (value, line)) in values {
        if !own.contains(key) {
            continue;
        }
        match vars.get(key) {
            Some(spec) => {
                if let Err(problem) = spec.validate(value) {
                    reporter.push(
                        source,
                        *line,
                        key,
                        Severity::Error,
                        "env-type",
                        format!("{key} {problem}"),
                    );
                }
            }
            None if !vars.is_empty() && !allow_extra => reporter.push(
                source,
                *line,
                key,
                Severity::Warn,
                "env-unknown",
                format!("{key} is not declared in the env schema"),
            ),
            None => {}
        }
    }
    for (key, spec) in vars {
        if spec.is_required() && !values.contains_key(key) {
            reporter.push(
                source,
                1,
                "",
                Severity::Error,
                "env-missing",
                format!("{key} is required but not set"),
            );
        }
    }
}

static REFERENCE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\$(?:\{([A-Za-z_][A-Za-z0-9_]*)(?::?-([^{}]*))?\}|([A-Za-z_][A-Za-z0-9_]*))").ok()
});

const MOST_REPLACED: usize = 1 << 20;
const DEEPEST: usize = 64;

struct Expansion<'a> {
    entries: &'a BTreeMap<&'a str, &'a Entry>,
    known: BTreeMap<&'a str, String>,
    above: Vec<&'a str>,
    left: usize,
}

impl<'a> Expansion<'a> {
    fn of(&mut self, entry: &'a Entry) -> String {
        if let Some(known) = self.known.get(entry.key.as_str()) {
            return known.clone();
        }
        let value = if entry.is_literal {
            entry.value.clone()
        } else {
            self.above.push(&entry.key);
            let value = self.filled(&entry.value, &entry.plain_dollars);
            _ = self.above.pop();
            value
        };
        drop(self.known.insert(&entry.key, value.clone()));
        value
    }

    fn filled(&mut self, text: &str, plain_dollars: &[usize]) -> String {
        let Some(reference) = REFERENCE.as_ref().filter(|_| text.contains('$')) else {
            return text.to_owned();
        };
        reference
            .replace_all(text, |found: &regex::Captures<'_>| {
                let whole = found.get(0).map_or("", |whole| whole.as_str());
                let at = found.get(0).map_or(0, |whole| whole.start());
                let name = found.get(1).or_else(|| found.get(3));
                let name = name.map_or("", |name| name.as_str());
                let default = found.get(2).map(|text| text.as_str());
                let set = plain_dollars
                    .binary_search(&at)
                    .is_err()
                    .then(|| self.value_of(name, default))
                    .flatten();
                let left = set
                    .as_ref()
                    .and_then(|set| self.left.checked_sub(set.len()));
                let (Some(set), Some(left)) = (set, left) else {
                    return whole.to_owned();
                };
                self.left = left;
                set
            })
            .into_owned()
    }

    fn value_of(&mut self, name: &str, default: Option<&str>) -> Option<String> {
        if self.above.len() > DEEPEST {
            return None;
        }
        let counts = |value: &String| default.is_none() || !value.is_empty();
        let is_above = self.above.contains(&name);
        let entry = self.entries.get(name).copied().filter(|_| !is_above);
        entry
            .map(|entry| self.of(entry))
            .filter(counts)
            .or_else(|| std::env::var(name).ok().filter(counts))
            .or_else(|| default.map(|text| self.filled(text, &[])))
    }
}

fn values_of(parsed: &[&Parsed]) -> BTreeMap<String, (String, usize)> {
    let every = || parsed.iter().flat_map(|file| &file.entries);
    if !every().any(|entry| !entry.is_literal && entry.value.contains('$')) {
        let plain = |entry: &Entry| (entry.key.clone(), (entry.value.clone(), entry.line));
        return every().map(plain).collect();
    }
    let mut entries = BTreeMap::new();
    for file in parsed {
        entries.extend(file.keys());
    }
    let mut expansion = Expansion {
        entries: &entries,
        known: BTreeMap::new(),
        above: Vec::new(),
        left: MOST_REPLACED,
    };
    entries
        .iter()
        .map(|(key, entry)| ((*key).to_owned(), (expansion.of(entry), entry.line)))
        .collect()
}

pub(crate) fn read(files: &[(PathBuf, String)]) -> Result<BTreeMap<String, String>> {
    let mut parsed = Vec::new();
    for (path, shown) in files {
        let text = rasp_write::read_to_string(path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::InvalidData {
                anyhow::anyhow!("cannot read {shown}: it is not UTF-8 text; save it as UTF-8")
            } else {
                anyhow::Error::new(error).context(format!("cannot read {shown}"))
            }
        })?;
        let (entries, errors) = dotenv::parse(&text);
        if let Some(error) = errors.first() {
            anyhow::bail!("{shown}:{}: {}", error.line, error.message);
        }
        if let Some(entry) = entries.iter().find(|entry| entry.value.contains('\0')) {
            anyhow::bail!(
                "{shown}:{}: {} holds a null byte, which no variable can",
                entry.line,
                entry.key
            );
        }
        parsed.push(Parsed {
            path: path.clone(),
            entries,
        });
    }
    let values = values_of(&parsed.iter().collect::<Vec<_>>());
    Ok(values
        .into_iter()
        .map(|(name, (value, _))| (name, value))
        .collect())
}

fn without_values(vars: &BTreeMap<String, VarSpec>, has_example: bool) -> Option<String> {
    if vars.is_empty() && !has_example {
        return None;
    }
    let required: Vec<&str> = vars
        .iter()
        .filter(|(_, spec)| spec.is_required())
        .map(|(name, _)| name.as_str())
        .collect();
    let unknown = if required.is_empty() {
        String::new()
    } else {
        format!(
            ", also not whether {} set: {}",
            if required.len() == 1 {
                "the required variable is"
            } else {
                "the required variables are"
            },
            required.join(", ")
        )
    };
    Some(format!(
        "found no .env file, so no value was checked{unknown}"
    ))
}

#[expect(
    clippy::too_many_lines,
    reason = "the checks run in one pass over the parsed files"
)]
pub(crate) fn check(args: &CheckArgs) -> Result<ExitCode> {
    let started = Instant::now();
    let cwd = crate::canonical::working_folder()?;
    let loaded = crate::config::load(&cwd, args.config.as_deref())?;
    let root = loaded.root.canonicalize().unwrap_or(loaded.root);
    let config = &loaded.config.env;
    let mut reporter = Reporter {
        root: &root,
        diagnostics: Vec::new(),
    };
    let schema_path = config
        .schema
        .as_ref()
        .map_or_else(|| root.join(".env.schema"), |s| root.join(s));
    let mut vars = BTreeMap::new();
    let mut files_checked = 0;
    if is_there(&schema_path) {
        files_checked += 1;
        let text = rasp_write::read_to_string(&schema_path)
            .with_context(|| format!("cannot read {}", schema_path.display()))?;
        let (parsed, errors) = spec::parse_schema(&text);
        for error in errors {
            reporter.push(
                &schema_path,
                error.line,
                "",
                Severity::Error,
                "env-schema",
                error.message,
            );
        }
        vars.extend(parsed);
    } else if config.schema.is_some() {
        anyhow::bail!("env schema {} does not exist", schema_path.display());
    }
    for (key, spec) in &config.vars {
        if key.is_empty() || key.contains(|c: char| c.is_whitespace() || matches!(c, '=' | '#')) {
            anyhow::bail!(
                "`{key}` under [env.vars] is not the name of a variable; a name has no blank, `=` or `#`"
            );
        }
        if let Err(problem) = spec.check_definition() {
            anyhow::bail!("[env.vars.{key}] {problem}");
        }
        drop(vars.insert(key.clone(), spec.clone()));
    }
    let mut warnings = Vec::new();
    let files = if args.files.is_empty() {
        let found = discover(&root, config, &mut warnings)?;
        if let Some(patterns) = config.files.as_ref().filter(|_| found.is_empty()) {
            warnings = vec![format!(
                "no file matches `files` in [env]: {}",
                patterns.join(", ")
            )];
        } else if found.is_empty() && !args.process {
            warnings.extend(without_values(&vars, is_there(&root.join(".env.example"))));
        }
        found
    } else {
        args.files
            .iter()
            .map(|f| {
                cwd.join(f)
                    .canonicalize()
                    .with_context(|| format!("no such file {}", f.display()))
            })
            .collect::<Result<Vec<_>>>()?
    };
    if !args.process {
        for warning in warnings {
            let warning = crate::style::visible(&warning);
            writeln!(rasp_write::stderr().lock(), "warning: {warning}")?;
        }
    }
    let mut parsed = Vec::new();
    for file in &files {
        files_checked += 1;
        parsed.push(load_file(file, &mut reporter)?);
    }
    let base_path = root.join(".env");
    let base = parsed.iter().find(|p| p.path == base_path);
    let unchecked_base = match base {
        None if is_there(&base_path) => Some(load_file(
            &base_path,
            &mut Reporter {
                root: &root,
                diagnostics: Vec::new(),
            },
        )?),
        _ => None,
    };
    for file in &parsed {
        let layered = file
            .path
            .file_name()
            .is_some_and(|name| is_env_name(&name.to_string_lossy()));
        let layers: Vec<&Parsed> =
            match base.or_else(|| unchecked_base.as_ref().filter(|_| layered)) {
                Some(base) if base.path != file.path => vec![base, file],
                _ => vec![file],
            };
        let own: BTreeSet<String> = file.entries.iter().map(|e| e.key.clone()).collect();
        check_values(
            &file.path,
            &values_of(&layers),
            &vars,
            config.allow_extra,
            &mut reporter,
            &own,
        );
    }
    if args.process {
        let values: BTreeMap<String, (String, usize)> = std::env::vars_os()
            .filter_map(|(key, value)| {
                Some((
                    key.into_string().ok()?,
                    value.to_string_lossy().into_owned(),
                ))
            })
            .filter(|(key, _)| vars.contains_key(key))
            .map(|(key, value)| (key, (value, 0)))
            .collect();
        let own: BTreeSet<String> = values.keys().cloned().collect();
        check_values(Path::new(""), &values, &vars, true, &mut reporter, &own);
    }
    let example_path = config
        .example
        .as_ref()
        .map_or_else(|| root.join(".env.example"), |e| root.join(e));
    if let Some(name) = config.example.as_ref().filter(|_| !is_there(&example_path)) {
        if !SKIPPED_SUFFIXES.iter().any(|suffix| name.ends_with(suffix)) {
            anyhow::bail!(
                "[env].example names {name}, which is not a file; fix the name or remove it"
            );
        }
        writeln!(
            rasp_write::stderr().lock(),
            "warning: the file of `example` in [env] does not exist yet: {}",
            crate::style::visible(name)
        )?;
    }
    if is_there(&example_path) {
        files_checked += 1;
        let example = load_file(&example_path, &mut reporter)?;
        let documented = example.keys();
        for file in &parsed {
            for entry in &file.entries {
                if !documented.contains_key(entry.key.as_str()) {
                    reporter.push(
                        &file.path,
                        entry.line,
                        &entry.key,
                        Severity::Warn,
                        "env-example-missing",
                        format!(
                            "{} is set here but missing from {}",
                            entry.key,
                            crate::engine::relative(&root, &example_path)
                        ),
                    );
                }
            }
        }
        if let Some(base) = base {
            let set = base.keys();
            for entry in &example.entries {
                if !set.contains_key(entry.key.as_str())
                    && vars
                        .get(&entry.key)
                        .is_none_or(|spec| spec.default.is_none())
                {
                    reporter.push(
                        &example.path,
                        entry.line,
                        &entry.key,
                        Severity::Warn,
                        "env-example-extra",
                        format!("{} is listed here but not set in .env", entry.key),
                    );
                }
            }
        }
        for key in vars.keys() {
            if !documented.contains_key(key.as_str()) {
                reporter.push(
                    &example.path,
                    1,
                    "",
                    Severity::Warn,
                    "env-example-missing",
                    format!("{key} is declared in the env schema but missing from this file"),
                );
            }
        }
        for entry in &example.entries {
            match vars.get(&entry.key) {
                Some(spec)
                    if spec.secret
                        && !entry.value.trim().is_empty()
                        && !dotenv::is_placeholder(&entry.value) =>
                {
                    reporter.push(
                        &example.path,
                        entry.line,
                        &entry.key,
                        Severity::Warn,
                        "env-example-secret",
                        format!(
                            "{} is secret, so leave its example value empty or a placeholder",
                            entry.key
                        ),
                    );
                }
                None if !vars.is_empty() && !config.allow_extra => reporter.push(
                    &example.path,
                    entry.line,
                    &entry.key,
                    Severity::Warn,
                    "env-unknown",
                    format!("{} is not declared in the env schema", entry.key),
                ),
                _ => {}
            }
        }
    }
    let mut diagnostics = reporter.diagnostics;
    diagnostics.sort();
    let outcome = Outcome {
        diagnostics,
        files_checked,
        failed: crate::skipped::failures("env"),
        duration: started.elapsed(),
        ..Outcome::default()
    };
    for failure in &outcome.failed {
        let message = crate::style::visible_but_colored(&failure.message);
        writeln!(rasp_write::stderr().lock(), "rasp: {message}")?;
    }
    finish(&outcome, &root, args.format, args.quiet, args.deny_warnings)
}

pub(crate) fn finish(
    outcome: &Outcome,
    root: &Path,
    format: Option<Format>,
    quiet: bool,
    deny_warnings: bool,
) -> Result<ExitCode> {
    let format = format.unwrap_or_else(|| {
        if crate::variables::is_on("GITHUB_ACTIONS") {
            Format::Github
        } else {
            Format::Pretty
        }
    });
    let mut out = std::io::stdout().lock();
    if quiet {
        output::render_quiet(&mut out, format, outcome, &root.to_string_lossy())?;
    } else {
        output::render(&mut out, format, outcome, &root.to_string_lossy())?;
    }
    let failed =
        outcome.count(Severity::Error) > 0 || (deny_warnings && outcome.count(Severity::Warn) > 0);
    Ok(if !outcome.failed.is_empty() {
        ExitCode::from(2)
    } else if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}
