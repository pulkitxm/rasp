use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use serde::Serialize;
use serde_json::{Map, Value};

use super::Excluded;
use super::merge::Effective;
use super::pack::Category;
use super::score::Coverage;
use crate::config::{Config, Tree};
use crate::diagnostic::{Diagnostic, Severity};
use crate::engine::Problem;

const TARGETS: std::ops::RangeInclusive<u32> = 7..=15;
const OLDEST_NODE: &[(&str, u32)] = &[
    ("eslint/no-var", 6),
    ("eslint/prefer-template", 6),
    ("promise/prefer-await-to-then", 8),
    ("unicorn/prefer-string-replace-all", 15),
    ("unicorn/prefer-node-protocol", 16),
    ("unicorn/prefer-at", 17),
    ("unicorn/no-array-reverse", 20),
    ("unicorn/no-array-sort", 20),
];
const UNUSED_NOQA: &str = "RUF100";
const EXPECT_RULE: &str = "vitest/expect-expect";
const EXPECT_RUNNERS: &[&str] = &["vitest", "jest", "@jest/globals", "bun-types", "@types/bun"];

pub(crate) fn ignored(effective: &Effective, project: &Config) -> Vec<String> {
    let mut ignored = effective.ignore_patterns.clone();
    for pattern in &project.files.exclude {
        if !ignored.contains(pattern) {
            ignored.push(pattern.clone());
        }
    }
    ignored
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Status {
    Ran,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct EngineRun {
    pub(crate) name: &'static str,
    pub(crate) version: Option<String>,
    pub(crate) ran: bool,
    pub(crate) status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reason: Option<String>,
}

impl EngineRun {
    const fn ran(name: &'static str, version: Option<String>) -> Self {
        Self {
            name,
            version,
            ran: true,
            status: Status::Ran,
            reason: None,
        }
    }

    fn not_run(name: &'static str, status: Status, reason: impl Into<String>) -> Self {
        Self {
            name,
            version: None,
            ran: false,
            status,
            reason: Some(reason.into()),
        }
    }

    fn skipped(name: &'static str, reason: impl Into<String>) -> Self {
        Self::not_run(name, Status::Skipped, reason)
    }

    pub(crate) fn failed(name: &'static str, error: &anyhow::Error) -> Self {
        Self::not_run(name, Status::Failed, format!("{error:#}"))
    }

    pub(crate) const fn did_not_run(&self) -> bool {
        matches!(self.status, Status::Failed)
    }
}

fn is_python_script(path: &Path) -> bool {
    crate::script::of_file(path) == Some(crate::script::ScriptKind::Python)
}

fn language_of(path: &Path) -> Option<&'static str> {
    crate::lang::Lang::detect(&path.to_string_lossy())
        .is_code()
        .then(|| crate::loc::Lang::from_path(path))
        .flatten()
        .map(crate::loc::Lang::name)
}

#[derive(Debug, Default)]
pub(crate) struct Files {
    pub(crate) all: Vec<PathBuf>,
    pub(crate) python_scripts: Vec<PathBuf>,
    pub(crate) only_text: BTreeMap<&'static str, usize>,
    python: Vec<PathBuf>,
    swift: Vec<PathBuf>,
    swift_is_off: bool,
    scripts: usize,
    ignored: Vec<String>,
}

impl Files {
    pub(crate) fn collect(
        root: &Path,
        paths: &[PathBuf],
        patterns: Vec<String>,
        excluded: &Excluded<'_>,
    ) -> Result<Self> {
        let ignored = crate::config::globset(&patterns)?;
        let mut files = Self {
            ignored: patterns,
            ..Self::default()
        };
        let mut all: Vec<PathBuf> = crate::engine::walk(paths, false)
            .into_iter()
            .filter(|entry| !entry.is_dir)
            .map(|entry| entry.path)
            .filter(|path| !ignored.is_match(crate::engine::relative(root, path)))
            .collect();
        excluded.drop_from(root, &mut all)?;
        all.retain(|path| {
            let large = std::fs::metadata(path)
                .is_ok_and(|meta| crate::skipped::too_large(path, meta.len()));
            if large {
                files
                    .ignored
                    .push(globset::escape(&crate::engine::relative(root, path)));
            }
            !large
        });
        all.sort();
        for path in &all {
            match path.extension().and_then(|ext| ext.to_str()) {
                Some("py" | "pyi") => files.python.push(path.clone()),
                None if is_python_script(path) => {
                    files.python.push(path.clone());
                    files.python_scripts.push(path.clone());
                }
                Some("swift") => files.swift.push(path.clone()),
                _ if crate::oxlint::is_lintable(path) => files.scripts += 1,
                _ => {
                    if let Some(language) = language_of(path) {
                        *files.only_text.entry(language).or_default() += 1;
                    }
                }
            }
        }
        files.all = all;
        Ok(files)
    }

    pub(crate) fn turn_off(&mut self, root: &Path, excluded: &Excluded<'_>) -> Result<()> {
        let mut plans = BTreeMap::new();
        let mut kept = Vec::with_capacity(self.swift.len());
        for file in std::mem::take(&mut self.swift) {
            let seen = excluded.root.join(crate::engine::relative(root, &file));
            let home = excluded.tree.home(seen.parent().unwrap_or(excluded.root))?;
            let plan = match plans.entry(home.key().to_path_buf()) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(new) => new.insert(crate::engine::Plan::new(&home, &[])?),
            };
            let is_off = plan
                .switch(&["swiftlint"])
                .is_some_and(|swiftlint| swiftlint.is_off(&home.rel(&seen)));
            self.swift_is_off |= is_off;
            if !is_off {
                kept.push(file);
            }
        }
        self.swift_is_off &= kept.is_empty();
        self.swift = kept;
        Ok(())
    }
}

#[derive(Debug, Default)]
pub(crate) struct Collected {
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) engines: Vec<EngineRun>,
}

impl Collected {
    fn record_ruff(&mut self, linted: Result<Linted>) {
        match linted {
            Ok(Linted { found, failed }) if !failed.is_empty() => {
                self.diagnostics.extend(found);
                let error = anyhow!("ruff failed: {}", failed.join("; "));
                self.engines.push(EngineRun::failed("ruff", &error));
            }
            linted => self.record("ruff", None, linted.map(|linted| linted.found)),
        }
    }

    fn record(
        &mut self,
        name: &'static str,
        version: Option<String>,
        result: Result<Vec<Diagnostic>>,
    ) {
        match result {
            Ok(found) => {
                self.diagnostics.extend(found);
                self.engines.push(EngineRun::ran(name, version));
            }
            Err(error) => self.engines.push(EngineRun::failed(name, &error)),
        }
    }
}

const ALL_OF_RUFF: &[&str] = &["S", "F", "PERF", "ERA", "D"];

pub(crate) fn coverage(
    effective: &Effective,
    files: &Files,
    engines: &[EngineRun],
) -> BTreeMap<Category, Coverage> {
    let mut found = BTreeMap::new();
    if files.all.is_empty() {
        return found;
    }
    let has_run = |name: &str| engines.iter().any(|one| one.name == name && one.ran);
    let (oxlint, ruff, swiftlint) = (has_run("oxlint"), has_run("ruff"), has_run("swiftlint"));
    let native = if oxlint || ruff || swiftlint {
        Coverage::Code
    } else {
        Coverage::Text
    };
    for (rule, severity) in effective.levels() {
        let covered = match rule.split_once('/') {
            _ if severity == Severity::Off => Coverage::None,
            _ if effective.native.contains_key(&rule) => native,
            _ if effective.custom.iter().any(|custom| custom.id == rule) => Coverage::Code,
            Some(("ruff", _)) => Coverage::code_if(ruff),
            Some(("swiftlint", _)) => Coverage::code_if(swiftlint),
            _ => Coverage::code_if(oxlint),
        };
        let categories = if rule == "ruff/ALL" {
            let codes = ALL_OF_RUFF.iter().map(|code| format!("ruff/{code}"));
            codes.map(|code| effective.category(&code)).collect()
        } else {
            vec![effective.category(&rule)]
        };
        for category in categories {
            let known = found.entry(category).or_insert(Coverage::None);
            *known = covered.max(*known);
        }
    }
    found
}

pub(crate) fn run(
    root: &Path,
    paths: &[PathBuf],
    files: &Files,
    effective: &Effective,
) -> Collected {
    let mut collected = Collected::default();
    collected.record(
        "rasp",
        Some(env!("CARGO_PKG_VERSION").to_owned()),
        native(root, paths, effective, files),
    );
    match &effective.oxlint {
        Some(_) if files.scripts == 0 => collected.engines.push(EngineRun::skipped(
            "oxlint",
            "no JavaScript or TypeScript files",
        )),
        Some(config) => {
            collected.record("oxlint", None, oxlint(root, paths, &files.ignored, config));
        }
        None => {}
    }
    match &effective.ruff {
        Some(_) if files.python.is_empty() => collected
            .engines
            .push(EngineRun::skipped("ruff", "no Python files")),
        Some(_) => collected.record_ruff(ruff(root, &files.python, effective)),
        None => {}
    }
    match &effective.swiftlint {
        Some(_) if files.swift_is_off => collected
            .engines
            .push(EngineRun::skipped("swiftlint", crate::skipped::TURNED_OFF)),
        Some(_) if files.swift.is_empty() => collected
            .engines
            .push(EngineRun::skipped("swiftlint", "no Swift files")),
        Some(config) => collected.record(
            "swiftlint",
            Some(crate::tools::swift::SWIFTLINT_VERSION.to_owned()),
            swiftlint(root, &files.swift, config),
        ),
        None => {}
    }
    collected
}

fn to_toml(value: &Value) -> Result<toml::Value> {
    toml::Value::try_from(value).context("a pack setting cannot be expressed in TOML")
}

fn native(
    root: &Path,
    paths: &[PathBuf],
    effective: &Effective,
    files: &Files,
) -> Result<Vec<Diagnostic>> {
    let mut rules = toml::Table::new();
    for (rule, setting) in &effective.native {
        drop(rules.insert(rule.clone(), to_toml(setting)?));
    }
    let mut custom = Vec::new();
    for rule in &effective.custom {
        let mut table = toml::Table::new();
        drop(table.insert("id".to_owned(), rule.id.clone().into()));
        drop(table.insert("pattern".to_owned(), rule.pattern.clone().into()));
        drop(table.insert("message".to_owned(), rule.message.clone().into()));
        if !rule.files.is_empty() {
            let files = rule.files.iter().cloned().map(Into::into).collect();
            drop(table.insert("files".to_owned(), toml::Value::Array(files)));
        }
        drop(
            table.insert(
                "level".to_owned(),
                match rule.severity() {
                    Severity::Off => "off",
                    Severity::Warn => "warn",
                    Severity::Error => "error",
                }
                .into(),
            ),
        );
        if let Some(replace) = &rule.replace {
            drop(table.insert("replace".to_owned(), replace.clone().into()));
        }
        custom.push(toml::Value::Table(table));
    }
    let exclude = files.ignored.iter().cloned().map(Into::into).collect();
    let mut walk = toml::Table::new();
    drop(walk.insert("exclude".to_owned(), toml::Value::Array(exclude)));
    let mut overrides = Vec::new();
    for entry in &effective.native_overrides {
        let mut rules = toml::Table::new();
        for (rule, setting) in &entry.rules {
            drop(rules.insert(rule.clone(), to_toml(setting)?));
        }
        let mut table = toml::Table::new();
        drop(table.insert(
            "files".to_owned(),
            toml::Value::Array(entry.files.iter().cloned().map(Into::into).collect()),
        ));
        drop(table.insert("rules".to_owned(), toml::Value::Table(rules)));
        overrides.push(toml::Value::Table(table));
    }
    let mut table = toml::Table::new();
    drop(table.insert("preset".to_owned(), "none".into()));
    drop(table.insert("rules".to_owned(), toml::Value::Table(rules)));
    drop(table.insert("custom".to_owned(), toml::Value::Array(custom)));
    drop(table.insert("files".to_owned(), toml::Value::Table(walk)));
    drop(table.insert("overrides".to_owned(), toml::Value::Array(overrides)));
    let config: Config = toml::Value::Table(table)
        .try_into()
        .context("the packs' native rules are not valid rasp rules")?;
    let tree = Tree::single(root, config)?;
    let outcome = crate::engine::run(
        &crate::engine::Request {
            root,
            tree: &tree,
            paths: paths.to_vec(),
            only: Some(files.all.iter().cloned().collect()),
            fix: false,
            rule_filter: Vec::new(),
            walked: None,
        },
        &|_| {},
    )?;
    crate::agents::warn_unchecked(&outcome);
    Ok(outcome
        .diagnostics
        .into_iter()
        .map(|mut diagnostic| {
            if let Some(id) = diagnostic.rule.strip_prefix("custom/")
                && effective.custom.iter().any(|rule| rule.id == id)
            {
                diagnostic.rule = id.into();
            }
            diagnostic.source = Some("rasp".into());
            diagnostic
        })
        .collect())
}

pub(crate) fn rule_id(raw: &str) -> String {
    let rule = raw.strip_prefix("oxlint/").unwrap_or(raw);
    let (plugin, name) = rule.split_once('/').unwrap_or(("eslint", rule));
    let plugin = match plugin {
        "typescript-eslint" => "typescript",
        "next" => "nextjs",
        other => other,
    };
    format!("{plugin}/{name}")
}

fn oxlint(
    root: &Path,
    paths: &[PathBuf],
    ignored: &[String],
    config: &Map<String, Value>,
) -> Result<Vec<Diagnostic>> {
    let dir = crate::crash::folder()?;
    let file = dir.path().join("oxlintrc.json");
    std::fs::write(&file, serde_json::to_vec(config)?)?;
    let mut args: Vec<OsString> = vec![
        "-c".into(),
        file.into_os_string(),
        "--disable-nested-config".into(),
        "--format".into(),
        "json".into(),
    ];
    for pattern in ignored {
        args.push("--ignore-pattern".into());
        args.push(pattern.into());
    }
    for path in paths {
        let relative = crate::engine::relative(root, path);
        args.push(if relative.is_empty() {
            ".".into()
        } else {
            relative.into()
        });
    }
    let stdout = crate::oxlint::capture(root, &args)?;
    let text = String::from_utf8(stdout).context("oxlint printed invalid UTF-8")?;
    let (found, _) = crate::pipeline::parse_lint(&text, root, root)
        .context("oxlint printed output rasp cannot read")?;
    let mut packages = BTreeMap::new();
    Ok(found
        .into_iter()
        .map(|mut diagnostic| {
            diagnostic.rule = rule_id(&diagnostic.rule).into();
            diagnostic.message = diagnostic.message.replacen(".: ", ". ", 1).into();
            diagnostic.source = Some("oxlint".into());
            diagnostic
        })
        .filter(|diagnostic| {
            let path = root.join(&diagnostic.path);
            fits_packages(root, &path, &diagnostic.rule, &mut packages)
        })
        .collect())
}

#[derive(Default)]
struct Package {
    node: Option<u32>,
    has_expect: bool,
}

fn oldest_node(range: &str) -> Option<u32> {
    let oldest_in = |alternative: &str| {
        let spaced = alternative.replace([' ', '='], "");
        let lower = spaced.trim_start_matches(['>', '^', '~', 'v']);
        let digits = lower.trim_start_matches(|c: char| c.is_ascii_digit());
        lower.strip_suffix(digits)?.parse().ok()
    };
    range.split("||").map(oldest_in).min().flatten()
}

fn package_in(dir: &Path) -> Package {
    let read = || {
        let text = crate::engine::read_text(dir.join("package.json")).ok()?;
        serde_json::from_str::<Value>(&text).ok()
    };
    let Some(manifest) = read() else {
        return Package::default();
    };
    Package {
        node: manifest
            .pointer("/engines/node")
            .and_then(Value::as_str)
            .and_then(oldest_node),
        has_expect: ["dependencies", "devDependencies"].iter().any(|key| {
            let listed = manifest.get(key).and_then(Value::as_object);
            listed.is_some_and(|names| EXPECT_RUNNERS.iter().any(|name| names.contains_key(*name)))
        }),
    }
}

fn fits_packages(
    root: &Path,
    file: &Path,
    rule: &str,
    known: &mut BTreeMap<PathBuf, Package>,
) -> bool {
    let needed = OLDEST_NODE.iter().find(|(name, _)| *name == rule);
    if needed.is_none() && rule != EXPECT_RULE {
        return true;
    }
    let dirs = file
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root));
    for dir in dirs {
        let package = known
            .entry(dir.to_path_buf())
            .or_insert_with(|| package_in(dir));
        match (needed, package.node) {
            (Some((_, needed)), Some(oldest)) => return oldest >= *needed,
            (None, _) if package.has_expect => return true,
            _ => {}
        }
    }
    needed.is_some()
}

fn oldest_python(requires: &str) -> Option<u32> {
    let compact: String = requires.chars().filter(|c| !c.is_whitespace()).collect();
    compact
        .split(',')
        .filter(|part| !part.starts_with(['<', '!']))
        .filter_map(|part| {
            let version = part.trim_start_matches(|c: char| !c.is_ascii_digit());
            let minor = version.strip_prefix("3.")?;
            let digits = minor.trim_start_matches(|c: char| c.is_ascii_digit());
            minor.strip_suffix(digits)?.parse().ok()
        })
        .max()
        .map(|minor: u32| minor.max(*TARGETS.start()))
        .filter(|minor| TARGETS.contains(minor))
}

fn target_in(dir: &Path) -> Option<String> {
    let table = |name: &str| {
        let text = crate::engine::read_text(dir.join(name)).ok()?;
        text.parse::<toml::Table>().ok()
    };
    let target = |table: &toml::Table| {
        let named = table.get("target-version")?.as_str()?;
        let minor = named.strip_prefix("py3")?.parse().ok()?;
        TARGETS.contains(&minor).then(|| named.to_owned())
    };
    let named = [".ruff.toml", "ruff.toml"]
        .into_iter()
        .find_map(|name| target(&table(name)?));
    if named.is_some() {
        return named;
    }
    let pyproject = table("pyproject.toml")?;
    let own = pyproject
        .get("tool")
        .and_then(|tool| tool.get("ruff"))
        .and_then(toml::Value::as_table)
        .and_then(target);
    own.or_else(|| {
        let requires = pyproject.get("project")?.get("requires-python")?.as_str()?;
        Some(format!("py3{}", oldest_python(requires)?))
    })
}

fn by_target(root: &Path, files: &[PathBuf]) -> BTreeMap<Option<String>, Vec<PathBuf>> {
    let mut known: BTreeMap<PathBuf, Option<String>> = BTreeMap::new();
    let mut groups: BTreeMap<Option<String>, Vec<PathBuf>> = BTreeMap::new();
    for file in files {
        let target = file
            .ancestors()
            .skip(1)
            .take_while(|dir| dir.starts_with(root))
            .find_map(|dir| {
                known
                    .entry(dir.to_path_buf())
                    .or_insert_with(|| target_in(dir))
                    .clone()
            });
        groups.entry(target).or_default().push(file.clone());
    }
    groups
}

fn ruff_config(effective: &Effective, target: Option<&str>) -> Result<String> {
    let Some(ruff) = &effective.ruff else {
        return Ok(String::new());
    };
    let mut table = match to_toml(&Value::Object(ruff.settings.clone()))? {
        toml::Value::Table(table) => table,
        _ => toml::Table::new(),
    };
    let mut lint = match table.remove("lint") {
        Some(toml::Value::Table(lint)) => lint,
        _ => toml::Table::new(),
    };
    let codes =
        |codes: &[String]| toml::Value::Array(codes.iter().cloned().map(Into::into).collect());
    drop(lint.insert("select".to_owned(), codes(&ruff.select)));
    drop(lint.insert("ignore".to_owned(), codes(&ruff.ignore)));
    drop(table.insert("lint".to_owned(), toml::Value::Table(lint)));
    if let Some(target) = target {
        _ = table
            .entry("target-version")
            .or_insert_with(|| target.into());
    }
    Ok(toml::to_string(&table)?)
}

struct Linted {
    found: Vec<Diagnostic>,
    failed: Vec<String>,
}

fn unused_for_everyone(message: &str) -> Option<String> {
    let (start, codes) = message.split_once('(')?;
    let unused = codes
        .trim_end_matches(')')
        .split("; ")
        .find(|part| part.starts_with("unused: "))?;
    Some(format!("{start}({unused})"))
}

fn ruff(root: &Path, files: &[PathBuf], effective: &Effective) -> Result<Linted> {
    let dir = crate::crash::folder()?;
    let mut runs = Vec::new();
    for (at, (target, files)) in by_target(root, files).into_iter().enumerate() {
        let config = dir.path().join(format!("{at}.toml"));
        std::fs::write(&config, ruff_config(effective, target.as_deref())?)?;
        runs.extend(
            files
                .chunks(256)
                .map(|chunk| (config.clone(), chunk.to_vec())),
        );
    }
    let mut failed = Vec::new();
    let mut found = Vec::new();
    for (config, chunk) in &runs {
        let output = crate::child::rasp()?
            .env(crate::rules::chosen::OF_A_PACK, "1")
            .arg("lint")
            .arg("--config")
            .arg(config)
            .args(["--output-format", "json", "--exit-zero", "--no-cache"])
            .args(
                chunk
                    .iter()
                    .map(|path| Path::new(".").join(path.strip_prefix(root).unwrap_or(path))),
            )
            .current_dir(root)
            .stdin(std::process::Stdio::null())
            .output()?;
        let text = String::from_utf8_lossy(&output.stdout);
        let reason = String::from_utf8_lossy(&output.stderr);
        if !output.status.success() && text.trim().is_empty() {
            bail!("ruff failed: {}", reason.trim());
        }
        let (diagnostics, failures) = crate::pipeline::parse_lint(&text, root, root)
            .context("ruff printed output rasp cannot read")?;
        if let Some(failure) = failures.iter().find(|one| one.problem == Problem::Failed) {
            bail!("ruff failed: {}", failure.message);
        }
        if !output.status.success() {
            write!(rasp_write::stderr().lock(), "{reason}")?;
        }
        failed.extend(failures.into_iter().map(|failure| failure.message));
        found.extend(diagnostics.into_iter().filter_map(|mut diagnostic| {
            let code = diagnostic.rule.trim_start_matches("ruff/");
            if code == UNUSED_NOQA {
                diagnostic.message = unused_for_everyone(&diagnostic.message)?.into();
            }
            diagnostic.severity = effective.ruff_level(code);
            diagnostic.source = Some("ruff".into());
            Some(diagnostic)
        }));
    }
    Ok(Linted { found, failed })
}

fn swiftlint_yaml(config: &Map<String, Value>) -> Result<String> {
    let mut flat = config.clone();
    if let Some(Value::Object(rules)) = flat.remove("rules") {
        flat.extend(rules);
    }
    Ok(serde_yaml_ng::to_string(&flat)?)
}

fn swiftlint(
    root: &Path,
    files: &[PathBuf],
    config: &Map<String, Value>,
) -> Result<Vec<Diagnostic>> {
    let linted = crate::tools::swift::lint_with(root, files, &swiftlint_yaml(config)?)?;
    let unread = linted.failed.into_iter().map(|failure| Diagnostic {
        rule: "swiftlint/syntax_error".into(),
        severity: Severity::Error,
        path: failure.path.into(),
        line: 1,
        column: 1,
        end_line: 1,
        end_column: 1,
        message: format!("this file was not linted: {}", failure.reason).into(),
        source: Some("swiftlint".into()),
        fixable: false,
        unsafe_fix: false,
    });
    Ok(linted
        .found
        .into_iter()
        .map(|found| Diagnostic {
            rule: found.rule,
            severity: found.severity,
            path: found.path,
            line: found.line,
            column: found.column,
            end_line: found.end_line,
            end_column: found.end_column,
            message: found.message,
            source: Some("swiftlint".into()),
            fixable: false,
            unsafe_fix: false,
        })
        .chain(unread)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oxlint_codes_map_to_pack_rule_ids() {
        assert_eq!(
            rule_id("oxlint/typescript-eslint/no-explicit-any"),
            "typescript/no-explicit-any"
        );
        assert_eq!(
            rule_id("oxlint/next/no-img-element"),
            "nextjs/no-img-element"
        );
        assert_eq!(
            rule_id("oxlint/react-hooks/exhaustive-deps"),
            "react-hooks/exhaustive-deps"
        );
        assert_eq!(rule_id("oxlint/eslint/no-debugger"), "eslint/no-debugger");
    }

    #[test]
    fn the_oldest_python_is_read_from_every_kind_of_requirement() {
        for (requires, minor) in [
            (">=3.8", Some(8)),
            (">=3.8,<4", Some(8)),
            (">= 3.10, < 3.13", Some(10)),
            ("<4,>=3.9.1", Some(9)),
            ("~=3.11", Some(11)),
            ("==3.12.*", Some(12)),
            (">=3.6", Some(7)),
            (">=3.9,!=3.9.7", Some(9)),
            ("<3.12", None),
            (">=3", None),
            (">=3.99", None),
            ("", None),
        ] {
            assert_eq!(oldest_python(requires), minor, "{requires}");
        }
    }

    #[test]
    fn the_oldest_node_is_read_from_every_kind_of_range() {
        for (range, major) in [
            (">=10", Some(10)),
            (">= 18.12", Some(18)),
            ("^20.19.0 || >=22.12.0", Some(20)),
            ("v16.x", Some(16)),
            (">=0.8", Some(0)),
            (">=14 <21", Some(14)),
            ("14 || 16", Some(14)),
            ("<21", None),
            ("*", None),
            ("* || >=20", None),
        ] {
            assert_eq!(oldest_node(range), major, "{range}");
        }
    }

    #[test]
    fn a_noqa_counts_as_unused_only_for_rules_that_ran() {
        for (message, kept) in [
            (
                "Unused `noqa` directive (unused: `E402`)",
                Some("Unused `noqa` directive (unused: `E402`)"),
            ),
            (
                "Unused `noqa` directive (unused: `F401`; non-enabled: `D205`)",
                Some("Unused `noqa` directive (unused: `F401`)"),
            ),
            ("Unused `noqa` directive (non-enabled: `D205`)", None),
            ("Unused `noqa` directive (unknown: `WPS110`)", None),
            ("Unused blanket `noqa` directive", None),
        ] {
            assert_eq!(unused_for_everyone(message).as_deref(), kept, "{message}");
        }
    }

    #[test]
    fn swiftlint_rule_settings_move_to_the_top_level() {
        let config: Map<String, Value> = serde_json::from_str(
            r#"{"opt_in_rules":["force_unwrapping"],"rules":{"force_cast":{"severity":"error"}}}"#,
        )
        .unwrap();
        let yaml = swiftlint_yaml(&config).unwrap();
        assert!(yaml.contains("force_cast:\n  severity: error"), "{yaml}");
        assert!(!yaml.contains("rules:\n  force_cast"), "{yaml}");
    }
}
