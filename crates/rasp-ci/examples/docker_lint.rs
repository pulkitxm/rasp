#![expect(
    clippy::disallowed_methods,
    reason = "it starts one program after another"
)]

use rasp_ci::Severity;
use rasp_ci::docker::{Analysis, Config, analyse};
use rasp_ci::shell::{Issue, Script, ShellLinter};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

const BATCH: usize = 200;
const WORKERS: usize = 2;

type Key = (String, u64, u64);

struct ShellCheck {
    program: PathBuf,
    folder: PathBuf,
    calls: AtomicUsize,
    cache: Option<PathBuf>,
    known: Mutex<HashMap<u64, Value>>,
}

fn fingerprint(script: &Script) -> u64 {
    let mut hasher = DefaultHasher::new();
    script.text.hash(&mut hasher);
    hasher.finish()
}

impl ShellCheck {
    fn new() -> Self {
        let cache = std::env::var_os("SHELLCHECK_CACHE").map(PathBuf::from);
        let text = cache
            .as_ref()
            .and_then(|path| fs::read_to_string(path).ok())
            .unwrap_or_default();
        let known = text
            .lines()
            .filter_map(|line| serde_json::from_str::<(u64, Value)>(line).ok())
            .collect();
        Self {
            program: std::env::var_os("SHELLCHECK")
                .map_or_else(|| PathBuf::from("shellcheck"), PathBuf::from),
            folder: std::env::temp_dir().join("docker-lint"),
            calls: AtomicUsize::new(0),
            cache,
            known: Mutex::new(known),
        }
    }

    fn remember(&self, script: &Script, comments: Value) -> Result<(), String> {
        let key = fingerprint(script);
        if let Some(cache) = &self.cache {
            let mut file = fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(cache)
                .map_err(|error| error.to_string())?;
            let line = format!("{}\n", json!([key, comments]));
            file.write_all(line.as_bytes())
                .map_err(|error| error.to_string())?;
        }
        let _ = self
            .known
            .lock()
            .map_err(|error| error.to_string())?
            .insert(key, comments);
        Ok(())
    }
}

impl ShellLinter for ShellCheck {
    fn lint(&self, scripts: &[Script]) -> Result<Vec<Vec<Issue>>, String> {
        let new: Vec<Script> = {
            let known = self.known.lock().map_err(|error| error.to_string())?;
            let new = scripts
                .iter()
                .filter(|script| !known.contains_key(&fingerprint(script)));
            new.cloned().collect()
        };
        for (script, comments) in new.iter().zip(self.run(&new)?) {
            self.remember(script, Value::from(comments))?;
        }
        let known = self.known.lock().map_err(|error| error.to_string())?;
        Ok(scripts
            .iter()
            .map(|script| known.get(&fingerprint(script)))
            .map(|comments| {
                comments
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(issue)
                    .collect()
            })
            .collect())
    }
}

impl ShellCheck {
    fn run(&self, scripts: &[Script]) -> Result<Vec<Vec<Value>>, String> {
        let mut found = vec![Vec::new(); scripts.len()];
        if scripts.is_empty() {
            return Ok(found);
        }
        let call = self.calls.fetch_add(1, Ordering::Relaxed);
        let folder = self.folder.join(format!("{}-{call}", std::process::id()));
        fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        let mut command = Command::new(&self.program);
        let _ = command
            .args(["--norc", "-S", "style", "-f", "json1"])
            .current_dir(&folder);
        for (index, script) in scripts.iter().enumerate() {
            let name = format!("s{index}");
            fs::write(folder.join(&name), script.text.as_bytes())
                .map_err(|error| error.to_string())?;
            let _ = command.arg(name);
        }
        let output = command.output().map_err(|error| error.to_string())?;
        fs::remove_dir_all(&folder).map_err(|error| error.to_string())?;
        let report: Value =
            serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())?;
        let comments = report.get("comments").and_then(Value::as_array);
        for comment in comments.into_iter().flatten() {
            let kept = json!({
                "code": comment["code"], "level": comment["level"], "line": comment["line"],
                "column": comment["column"], "message": "",
            });
            let index = comment["file"]
                .as_str()
                .and_then(|name| name.strip_prefix('s')?.parse::<usize>().ok());
            if let Some(slot) = index.and_then(|index| found.get_mut(index)) {
                slot.push(kept);
            }
        }
        Ok(found)
    }
}

fn issue(comment: &Value) -> Issue {
    let number = |name: &str| usize::try_from(comment[name].as_u64().unwrap_or(0)).unwrap_or(0);
    Issue {
        code: u32::try_from(comment["code"].as_u64().unwrap_or(0)).unwrap_or(0),
        severity: severity(comment["level"].as_str().unwrap_or_default()),
        line: number("line"),
        column: number("column"),
        message: comment["message"].as_str().unwrap_or_default().to_owned(),
    }
}

fn severity(name: &str) -> Severity {
    match name {
        "error" => Severity::Error,
        "warning" => Severity::Warning,
        "info" => Severity::Info,
        _ => Severity::Style,
    }
}

const fn level(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "info",
        Severity::Style => "style",
    }
}

fn config(root: &Path) -> Config {
    Config::find(root, &rasp_ci::docker::Locations::default())
        .and_then(|path| fs::read_to_string(path).ok())
        .and_then(|text| Config::parse(&text).ok())
        .unwrap_or_default()
}

fn check(
    linter: &dyn ShellLinter,
    config: &Config,
    files: &[PathBuf],
) -> Result<Vec<Value>, String> {
    let analyses: Vec<Analysis> = files
        .iter()
        .map(|path| {
            let bytes = fs::read(path).unwrap_or_default();
            analyse(&String::from_utf8_lossy(&bytes), config)
        })
        .collect();
    let scripts: Vec<Script> = analyses
        .iter()
        .flat_map(Analysis::scripts)
        .cloned()
        .collect();
    let mut issues = Vec::new();
    for batch in scripts.chunks(BATCH) {
        issues.extend(linter.lint(batch)?);
    }
    let mut issues = issues.into_iter();
    Ok(analyses
        .into_iter()
        .map(|analysis| {
            let own: Vec<Vec<Issue>> = issues.by_ref().take(analysis.scripts().len()).collect();
            let checked = analysis.finish(&own);
            let findings: Vec<Value> = checked
                .findings
                .into_iter()
                .map(|found| json!([found.rule, found.line, found.column, level(found.severity)]))
                .chain(
                    checked
                        .unchecked
                        .iter()
                        .map(|reason| json!([reason.to_string(), 0, 0, "error"])),
                )
                .collect();
            Value::from(findings)
        })
        .collect())
}

fn keys(findings: &Value) -> Vec<(Key, String)> {
    let mut keys: Vec<(Key, String)> = findings
        .as_array()
        .into_iter()
        .flatten()
        .map(|found| {
            let key = (
                found[0].as_str().unwrap_or_default().to_owned(),
                found[1].as_u64().unwrap_or(0),
                found[2].as_u64().unwrap_or(0),
            );
            (key, found[3].as_str().unwrap_or_default().to_owned())
        })
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

fn compare_repository(
    linter: &dyn ShellLinter,
    root: &Path,
    expected: &BTreeMap<String, Value>,
) -> Result<Vec<(String, Vec<String>)>, String> {
    let names: Vec<&String> = expected.keys().collect();
    let files: Vec<PathBuf> = names.iter().map(|name| root.join(name)).collect();
    let found = check(linter, &config(root), &files)?;
    Ok(names
        .into_iter()
        .zip(found)
        .map(|(name, found)| (name.clone(), differences(&expected[name], &found)))
        .collect())
}

fn differences(expected: &Value, found: &Value) -> Vec<String> {
    if expected.is_object() {
        return vec![String::from("crash")];
    }
    let (expected, found) = (keys(expected), keys(found));
    let label =
        |((rule, line, column), level): &(Key, String)| format!("{rule} {line}:{column} {level}");
    let missing = expected.iter().filter(|key| !found.contains(key));
    let extra = found.iter().filter(|key| !expected.contains(key));
    missing
        .map(|key| format!("missing {}", label(key)))
        .chain(extra.map(|key| format!("extra {}", label(key))))
        .collect()
}

fn compare(
    linter: &ShellCheck,
    corpus: &Path,
    cache: &Path,
    only: Option<&str>,
) -> Result<(), String> {
    let mut repositories: Vec<PathBuf> = fs::read_dir(cache)
        .map_err(|error| error.to_string())?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .filter(|path| only.is_none_or(|only| path.to_string_lossy().contains(only)))
        .collect();
    repositories.sort();
    let next = AtomicUsize::new(0);
    let results = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..WORKERS)
            .map(|_| {
                scope.spawn(|| {
                    let mut results = Vec::new();
                    while let Some(path) = repositories.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let name = path
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        let text = fs::read_to_string(path).unwrap_or_default();
                        let expected: BTreeMap<String, Value> =
                            serde_json::from_str(&text).unwrap_or_default();
                        let outcome = compare_repository(linter, &corpus.join(&name), &expected);
                        results.push((name, outcome));
                    }
                    results
                })
            })
            .collect();
        let mut results: Vec<_> = workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap_or_default())
            .collect();
        results.sort_by(|left, right| left.0.cmp(&right.0));
        results
    });
    let mut out = std::io::stdout().lock();
    let mut causes: HashMap<String, usize> = HashMap::new();
    let (mut identical, mut different) = (0, 0);
    for (repository, outcome) in results {
        for (file, differences) in outcome? {
            if differences.is_empty() {
                identical += 1;
                continue;
            }
            different += 1;
            let mut rules: Vec<String> = differences
                .iter()
                .map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" "))
                .collect();
            rules.sort();
            rules.dedup();
            for rule in rules {
                *causes.entry(rule).or_default() += 1;
            }
            for difference in differences {
                writeln!(out, "{repository}/{file}\t{difference}")
                    .map_err(|error| error.to_string())?;
            }
        }
    }
    let mut causes: Vec<(String, usize)> = causes.into_iter().collect();
    causes.sort_by_key(|(name, count)| (std::cmp::Reverse(*count), name.clone()));
    for (cause, count) in causes {
        writeln!(out, "# {count} {cause}").map_err(|error| error.to_string())?;
    }
    writeln!(out, "# identical {identical} different {different}")
        .map_err(|error| error.to_string())
}

fn measure(corpus: &Path, cache: &Path) -> Result<(), String> {
    let mut texts = Vec::new();
    for entry in fs::read_dir(cache).map_err(|error| error.to_string())? {
        let path = entry.map_err(|error| error.to_string())?.path();
        let known = fs::read_to_string(&path).unwrap_or_default();
        let known: BTreeMap<String, Value> = serde_json::from_str(&known).unwrap_or_default();
        let root = corpus.join(path.file_stem().unwrap_or_default());
        for name in known.keys() {
            let bytes = fs::read(root.join(name)).unwrap_or_default();
            texts.push(String::from_utf8_lossy(&bytes).into_owned());
        }
    }
    let start = Instant::now();
    let config = Config::default();
    let scripts: usize = texts
        .iter()
        .map(|text| analyse(text, &config).scripts().len())
        .sum();
    writeln!(
        std::io::stdout(),
        "{} files, {scripts} scripts, {:?}",
        texts.len(),
        start.elapsed()
    )
    .map_err(|error| error.to_string())
}

fn main() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let linter = ShellCheck::new();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["compare", corpus, cache] => compare(&linter, Path::new(corpus), Path::new(cache), None),
        ["compare", corpus, cache, only] => {
            compare(&linter, Path::new(corpus), Path::new(cache), Some(only))
        }
        ["measure", corpus, cache] => measure(Path::new(corpus), Path::new(cache)),
        ["check", files @ ..] => {
            let root = std::env::current_dir().map_err(|error| error.to_string())?;
            let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
            let found = check(&linter, &config(&root), &files)?;
            writeln!(std::io::stdout(), "{}", Value::from(found)).map_err(|error| error.to_string())
        }
        _ => Err(String::from(
            "usage: docker_lint compare CORPUS CACHE [NAME] | measure CORPUS CACHE | check FILE...",
        )),
    }
}
