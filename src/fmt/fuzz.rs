mod gofmt;
mod lexer;
mod meaning;
mod mutate;
mod parsers;
mod styles;
mod tags;
mod yaml_tree;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use self::meaning::Check;
use self::mutate::{Random, case, smallest};
use super::stable::{Left, Passes, Settled};
use super::{Kept, Kind, Options, format_or_leave};
use crate::config::FmtConfig;
use crate::tools::{BATCHED, Formatter};

const LONGEST_SEED: usize = 12_000;
const LONGEST_POOLED: usize = 3000;
const POOL: usize = 4000;
const QUICK_CASES: usize = 400;
const MOST_FINDINGS_OF_A_KIND: usize = 6;
const SHRINK_RUNS: usize = 4000;
const SHRINK_EXTERNAL_RUNS: usize = 250;
const SHRINKS_FOR: Duration = Duration::from_secs(60);
const MOST_SKIPPED_PERCENT: usize = 70;
const HANGS_AFTER: Duration = Duration::from_secs(120);
const SAVED: &str = "tests/fixtures/fuzz";
const SAVED_FOR_TOOLS: &str = "tests/fixtures/fuzz-tools";

pub(super) struct Target {
    name: &'static str,
    file: &'static str,
    comments: &'static [(&'static str, &'static str)],
    nest: (&'static str, &'static str),
    same: Check,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Finding {
    kind: &'static str,
    detail: String,
}

impl Finding {
    fn new(kind: &'static str, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

#[derive(Debug)]
struct Outcome {
    refused: bool,
    compared: bool,
    own_parser_only: bool,
    left: Option<String>,
    passes: usize,
    finding: Option<Finding>,
}

thread_local! {
    static CHECKING: Cell<bool> = const { Cell::new(false) };
    static PANIC: RefCell<Option<String>> = const { RefCell::new(None) };
    static OWN_PARSER_ONLY: Cell<bool> = const { Cell::new(false) };
}

fn caught<T>(work: impl FnOnce() -> T) -> Result<T, String> {
    CHECKING.set(true);
    let result = catch_unwind(AssertUnwindSafe(work));
    CHECKING.set(false);
    result.map_err(|_| {
        PANIC
            .take()
            .unwrap_or_else(|| "a panic without a place".to_owned())
    })
}

fn record_panics() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let usual = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if CHECKING.get() {
                PANIC.set(Some(info.to_string()));
            } else {
                usual(info);
            }
        }));
    });
}

type Formatted = Result<anyhow::Result<String>, String>;

fn format_each(kind: Kind, path: &Path, texts: &[&str]) -> Vec<(Formatted, bool)> {
    if let Kind::External(tool) = kind {
        let names: Vec<PathBuf> = (0..texts.len()).map(|at| numbered(path, at)).collect();
        let files: Vec<(&Path, &str)> = names
            .iter()
            .map(PathBuf::as_path)
            .zip(texts.iter().copied())
            .collect();
        let config = FmtConfig::default();
        let outputs = caught(|| crate::tools::format_all(tool, &files, &config));
        return match outputs {
            Ok(Ok(outputs)) => outputs
                .into_iter()
                .map(|output| (Ok(output.map(|output| output.text)), false))
                .collect(),
            Ok(Err(error)) => {
                let reason = format!("{error:#}");
                let failed = |_: &&str| (Ok(Err(anyhow::anyhow!(reason.clone()))), false);
                texts.iter().map(failed).collect()
            }
            Err(panic) => texts.iter().map(|_| (Err(panic.clone()), false)).collect(),
        };
    }
    let options = Options::default();
    texts
        .iter()
        .map(|text| {
            let kept = Cell::default();
            let output = caught(|| format_or_leave(path, kind, text, &options, &kept));
            (output, kept.get() == Kept::Page)
        })
        .collect()
}

fn numbered(path: &Path, at: usize) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("F{at}{name}"))
}

struct Running<'a> {
    at: usize,
    text: &'a str,
    passes: Passes,
    runs: usize,
}

fn is_external(kind: Option<Kind>) -> bool {
    matches!(kind, Some(Kind::External(tool)) if tool != Formatter::Gofmt)
}

fn check(target: &Target, path: &Path, texts: &[&str]) -> Vec<Outcome> {
    let kind = Kind::detect(target.file).unwrap_or_else(|| panic!("no formatter: {}", target.file));
    let external = is_external(Some(kind));
    let _watch = Watch::start(texts.join("\n=====\n"), target.name);
    let mut outcomes: BTreeMap<usize, Outcome> = BTreeMap::new();
    let mut active: Vec<Running<'_>> = texts
        .iter()
        .enumerate()
        .map(|(at, text)| Running {
            at,
            text,
            passes: Passes::new(text),
            runs: 0,
        })
        .collect();
    while !active.is_empty() {
        let latest: Vec<&str> = active
            .iter()
            .map(|running| running.passes.latest())
            .collect();
        let outputs = format_each(kind, path, &latest);
        assert_eq!(outputs.len(), active.len(), "one result per file");
        let mut next = Vec::new();
        for (mut running, (output, page)) in active.into_iter().zip(outputs) {
            running.runs += 1;
            let at = running.at;
            match step(target, &mut running, output, page, external) {
                Some(outcome) => drop(outcomes.insert(at, outcome)),
                None => next.push(running),
            }
        }
        active = next;
    }
    outcomes.into_values().collect()
}

fn step(
    target: &Target,
    running: &mut Running<'_>,
    output: Formatted,
    page: bool,
    external: bool,
) -> Option<Outcome> {
    let end = |finding: Option<Finding>, refused: bool, passes: usize| {
        Some(Outcome {
            refused,
            compared: true,
            own_parser_only: false,
            left: None,
            passes,
            finding,
        })
    };
    let runs = running.runs;
    let left = |reason: String| {
        Some(Outcome {
            refused: false,
            compared: true,
            own_parser_only: false,
            left: Some(reason),
            passes: runs,
            finding: None,
        })
    };
    let output = match output {
        Err(panic) => return end(Some(Finding::new("panic", panic)), false, runs),
        Ok(Err(error)) if runs == 1 => {
            let reason = format!("{error:#}");
            let crashed = [
                "panicked at",
                "internal error",
                "stack overflow",
                "terminated by",
            ]
            .iter()
            .any(|sign| reason.contains(sign));
            let quoted = running.text.contains("internal error");
            let finding = (crashed && !quoted).then(|| Finding::new("crash", reason));
            return end(finding, true, runs);
        }
        Ok(Err(error)) if error.is::<Left>() => return end(None, true, runs),
        Ok(Err(error)) if external => return left(format!("{error:#}")),
        Ok(Err(error)) => {
            let detail = format!("{error:#}\noutput {:?}", running.passes.latest());
            return end(
                Some(Finding::new("refuses its own output", detail)),
                false,
                runs,
            );
        }
        Ok(Ok(output)) => output,
    };
    if page && output != running.passes.latest() {
        return end(
            Some(Finding::new("changed a page it leaves", output)),
            false,
            runs,
        );
    }
    let written = match running.passes.record(output)? {
        Settled::Never if external => return left("never settles".to_owned()),
        Settled::Never => return end(Some(Finding::new("never settles", "")), false, runs),
        Settled::Clean | Settled::Left(_) | Settled::LeftAlone(_) => {
            return end(None, false, runs);
        }
        Settled::Becomes { text, .. } => text,
    };
    OWN_PARSER_ONLY.set(false);
    match (target.same)(running.text, &written) {
        Ok(compared) => Some(Outcome {
            refused: false,
            compared,
            own_parser_only: OWN_PARSER_ONLY.get(),
            left: None,
            passes: runs,
            finding: None,
        }),
        Err(difference) => {
            let detail = format!("{difference}\noutput {written:?}");
            let finding = Finding::new("changed the meaning", detail);
            end(Some(finding), false, runs)
        }
    }
}

fn collect(directory: &Path, extension: &str, seeds: &mut Vec<String>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect(&path, extension, seeds);
        } else if path.to_string_lossy().ends_with(extension)
            && let Ok(text) = std::fs::read_to_string(&path)
            && text.len() <= LONGEST_SEED
            && !text.trim().is_empty()
        {
            seeds.push(text);
        }
    }
}

fn number(name: &str) -> Option<u64> {
    let value = std::env::var(name).ok()?;
    Some(
        value
            .parse()
            .unwrap_or_else(|error| panic!("{name}={value}: {error}")),
    )
}

struct Tally {
    cases: AtomicUsize,
    refused: AtomicUsize,
    unsettled: AtomicUsize,
    unread: AtomicUsize,
    own_parser_only: AtomicUsize,
    left: Mutex<BTreeMap<String, (usize, String)>>,
    slowest: Mutex<Duration>,
    findings: Mutex<BTreeMap<&'static str, Vec<(String, Finding)>>>,
}

fn held<T>(value: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|error| panic!("{error}"))
}

struct Run<'a> {
    target: &'a Target,
    seeds: &'a [&'a str],
    batch: usize,
    tally: &'a Tally,
}

fn seeds(target: &Target) -> Vec<String> {
    let extension = target.file.trim_start_matches('f');
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut seeds = Vec::new();
    let long = std::env::var_os("RASP_FUZZ_SECONDS").is_some();
    let directories: &[&str] = if long {
        &["tests/fixtures", "site/src", "docs"]
    } else {
        &["tests/fixtures/fuzz-seeds"]
    };
    for directory in directories {
        collect(&root.join(directory), extension, &mut seeds);
    }
    if let Some(more) = std::env::var_os("RASP_FUZZ_SEEDS") {
        collect(Path::new(&more), extension, &mut seeds);
    }
    assert!(!seeds.is_empty(), "no seeds for {}", target.name);
    seeds
}

fn fuzz(target: &Target) {
    record_panics();
    let kind = Kind::detect(target.file);
    let limit = number("RASP_FUZZ_SECONDS").map(Duration::from_secs);
    let external = is_external(kind);
    assert!(kind.is_some(), "no formatter installed for {}", target.name);
    let together = matches!(kind, Some(Kind::External(tool)) if BATCHED.contains(&tool));
    let seeds = seeds(target);
    let seeds: Vec<&str> = seeds.iter().map(String::as_str).collect();
    replay(target);
    let first_seed = number("RASP_FUZZ_SEED").unwrap_or(1);
    let threads = limit.map_or(1, |_| number("RASP_FUZZ_THREADS").unwrap_or(4));
    let batch = match (external, together) {
        (false, _) => 1,
        (true, true) => 160,
        (true, false) => 16,
    };
    let tally = Tally {
        cases: AtomicUsize::new(0),
        refused: AtomicUsize::new(0),
        unsettled: AtomicUsize::new(0),
        unread: AtomicUsize::new(0),
        own_parser_only: AtomicUsize::new(0),
        left: Mutex::new(BTreeMap::new()),
        slowest: Mutex::new(Duration::ZERO),
        findings: Mutex::new(BTreeMap::new()),
    };
    let run = Run {
        target,
        seeds: &seeds,
        batch,
        tally: &tally,
    };
    let start = Instant::now();
    let directory = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    std::thread::scope(|scope| {
        for thread in 0..threads {
            let (tally, run, directory) = (&tally, &run, directory.path());
            let work = move || {
                let folder = directory.join(format!("t{thread}"));
                std::fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("{error}"));
                let mut random = Random::new(first_seed.wrapping_mul(1_000_003) ^ (thread << 48));
                let mut pool = Vec::new();
                while limit.map_or_else(
                    || tally.cases.load(Ordering::Relaxed) < QUICK_CASES,
                    |limit| start.elapsed() < limit,
                ) {
                    round(run, &folder, &mut pool, &mut random);
                }
            };
            drop(
                std::thread::Builder::new()
                    .stack_size(rasp_write::stack::SMALLEST)
                    .spawn_scoped(scope, work)
                    .unwrap_or_else(|error| panic!("{error}")),
            );
        }
    });
    report(target, tally, start.elapsed(), first_seed);
}

fn round(run: &Run<'_>, folder: &Path, pool: &mut Vec<String>, random: &mut Random) {
    let Run {
        target,
        seeds,
        batch,
        tally,
    } = *run;
    let texts: Vec<String> = (0..batch)
        .map(|_| case(target, seeds, pool, batch > 1, random))
        .collect();
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    let path = folder.join(target.file);
    std::fs::write(folder.join("current"), texts.join("\n=====\n"))
        .unwrap_or_else(|error| panic!("{error}"));
    let start = Instant::now();
    let outcomes = check(target, &path, &texts);
    let took = start.elapsed();
    {
        let mut slowest = held(&tally.slowest);
        *slowest = took.max(*slowest);
    }
    _ = tally.cases.fetch_add(texts.len(), Ordering::Relaxed);
    for (text, outcome) in texts.iter().zip(outcomes) {
        if let Some(reason) = &outcome.left {
            let kind: String = reason.chars().take_while(|c| *c != '`').collect();
            held(&tally.left)
                .entry(kind)
                .or_insert_with(|| (0, (*text).to_owned()))
                .0 += 1;
        }
        if outcome.refused {
            _ = tally.refused.fetch_add(1, Ordering::Relaxed);
        }
        if !outcome.refused
            && outcome.left.is_none()
            && outcome.finding.is_none()
            && text.len() < LONGEST_POOLED
        {
            if pool.len() < POOL {
                pool.push((*text).to_owned());
            } else {
                (*text).clone_into(&mut pool[random.below(POOL)]);
            }
        }
        if !outcome.compared {
            _ = tally.unread.fetch_add(1, Ordering::Relaxed);
        }
        if outcome.own_parser_only {
            _ = tally.own_parser_only.fetch_add(1, Ordering::Relaxed);
        }
        if outcome.passes > 2 {
            _ = tally.unsettled.fetch_add(1, Ordering::Relaxed);
        }
        if let Some(finding) = outcome.finding {
            keep(target, &path, text, finding, tally, batch > 1);
        }
    }
}

struct Watch(Option<std::sync::mpsc::Sender<()>>);

impl Watch {
    fn start(texts: String, name: &'static str) -> Self {
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        drop(std::thread::spawn(move || {
            let limit = number("RASP_FUZZ_SECONDS").map_or(HANGS_AFTER * 5, |_| HANGS_AFTER);
            if stopped.recv_timeout(limit) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                let message = format!("{name} hangs on {texts:?}\n");
                drop(std::io::stderr().write_all(message.as_bytes()));
                std::process::abort();
            }
        }));
        Self(Some(stop))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        drop(self.0.take());
    }
}

fn place(finding: &Finding) -> &str {
    finding.detail.lines().next().unwrap_or_default()
}

fn keep(target: &Target, path: &Path, text: &str, finding: Finding, tally: &Tally, external: bool) {
    let known = |finding: &Finding| {
        let findings = held(&tally.findings);
        findings.get(finding.kind).is_some_and(|same| {
            same.len() >= MOST_FINDINGS_OF_A_KIND
                || finding.kind == "panic"
                    && same.iter().any(|(_, other)| place(other) == place(finding))
        })
    };
    if known(&finding) {
        return;
    }
    let start = Instant::now();
    let mut runs = 0;
    let allowed = if external {
        SHRINK_EXTERNAL_RUNS
    } else {
        SHRINK_RUNS
    };
    let same = |found: &Finding| {
        found.kind == finding.kind && (found.kind != "panic" || place(found) == place(&finding))
    };
    let text = smallest(text, |shorter| {
        runs += 1;
        runs <= allowed
            && start.elapsed() < SHRINKS_FOR
            && check(target, path, &[shorter])
                .first()
                .and_then(|outcome| outcome.finding.as_ref())
                .is_some_and(same)
    });
    let finding = check(target, path, &[&text])
        .remove(0)
        .finding
        .unwrap_or(finding);
    if known(&finding) {
        return;
    }
    println!(
        "{}: {}\nsource {text:?}\n{}\n",
        target.name, finding.kind, finding.detail
    );
    let mut findings = held(&tally.findings);
    let same = findings.entry(finding.kind).or_default();
    if !same.iter().any(|(known, _)| *known == text) {
        save(target, finding.kind, same.len(), &text);
        same.push((text, finding));
    }
    drop(findings);
}

fn findings_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp/fuzz")
}

fn saved_name(target: &Target, kind: &str, at: usize) -> String {
    let extension = target.file.trim_start_matches('f');
    format!("{}-{at}{extension}", kind.replace(' ', "-"))
}

fn save(target: &Target, kind: &str, at: usize, text: &str) {
    let folder = findings_folder();
    std::fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(folder.join(saved_name(target, kind, at)), text)
        .unwrap_or_else(|error| panic!("{error}"));
}

fn report(target: &Target, tally: Tally, took: Duration, seed: u64) {
    let cases = tally.cases.load(Ordering::Relaxed);
    println!(
        "{}: {cases} files in {} s, seed {seed}, {} refused, {} needed more than two runs, {} not compared, slowest round {:?}",
        target.name,
        took.as_secs(),
        tally.refused.load(Ordering::Relaxed),
        tally.unsettled.load(Ordering::Relaxed),
        tally.unread.load(Ordering::Relaxed),
        held(&tally.slowest),
    );
    let own = tally.own_parser_only.load(Ordering::Relaxed);
    if own > 0 {
        println!("{}: {own} files read by our own parser only", target.name);
    }
    let left = tally.left.into_inner();
    let mut skipped = tally.refused.load(Ordering::Relaxed) + tally.unread.load(Ordering::Relaxed);
    for (reason, (count, text)) in left.unwrap_or_else(|error| panic!("{error}")) {
        skipped += count;
        println!(
            "{}: left {count} files alone: {reason}\nsuch as {text:?}",
            target.name
        );
    }
    assert!(
        skipped * 100 < cases * MOST_SKIPPED_PERCENT,
        "{} skipped {skipped} of {cases} files",
        target.name
    );
    let findings = tally.findings.into_inner();
    let mut summary = Vec::new();
    for (kind, same) in findings.unwrap_or_else(|error| panic!("{error}")) {
        for (at, (text, finding)) in same.iter().enumerate() {
            let name = saved_name(target, kind, at);
            summary.push(format!(
                "{name}: {kind}\nsource {text:?}\n{}",
                finding.detail
            ));
        }
    }
    assert!(
        summary.is_empty(),
        "{} findings, saved in {}, keep each in {SAVED} once it is fixed\n{}",
        summary.len(),
        findings_folder().display(),
        summary.join("\n\n")
    );
}

fn replay(target: &Target) {
    let external = is_external(Kind::detect(target.file));
    let folder = if external { SAVED_FOR_TOOLS } else { SAVED };
    let mut saved = Vec::new();
    collect(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(folder),
        target.file.trim_start_matches('f'),
        &mut saved,
    );
    let texts: Vec<&str> = saved.iter().map(String::as_str).collect();
    if texts.is_empty() {
        return;
    }
    let directory = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let outcomes = check(target, &directory.path().join(target.file), &texts);
    for (text, outcome) in texts.iter().zip(outcomes) {
        assert_eq!(
            outcome.finding, None,
            "{} on the saved file {text:?}",
            target.name
        );
    }
}

macro_rules! targets {
    ($($(#[cfg($feature:meta)])? $(#[ignore = $why:literal])? $name:ident $target:ident $file:literal [$($open:literal $close:literal),*] ($left:literal $right:literal) $same:ident;)*) => {
        $(
            $(#[cfg($feature)])?
            const $target: Target = Target {
                name: stringify!($name),
                file: $file,
                comments: &[$(($open, $close)),*],
                nest: ($left, $right),
                same: meaning::$same,
            };

            $(#[cfg($feature)])?
            $(#[ignore = $why])?
            #[test]
            fn $name() {
                fuzz(&$target);
            }
        )*
    };
}

targets! {
    #[cfg(feature = "js")] yaml YAML "f.yaml" [" # " "\n"] ("- " "") yaml;
    #[cfg(feature = "js")] toml TOML "f.toml" [" # " "\n"] ("[" "]") toml;
    #[cfg(feature = "js")] json JSON "f.json" ["/* " " */", "// " "\n"] ("[" "]") json;
    #[cfg(feature = "js")] jsonc JSONC "f.jsonc" ["/* " " */", "// " "\n"] ("{\"a\":" "}") json;
    #[cfg(feature = "js")] json5 JSON5 "f.json5" ["/* " " */", "// " "\n"] ("{a:" "}") json;
    #[cfg(feature = "js")] markdown MARKDOWN "f.md" ["<!-- " " -->"] ("> " "") markdown;
    #[cfg(feature = "js")] css CSS "f.css" ["/* " " */"] ("@media print{" "}") css;
    #[cfg(feature = "js")] scss SCSS "f.scss" ["/* " " */", "// " "\n"] ("a{" "}") scss;
    #[cfg(feature = "js")] less LESS "f.less" ["/* " " */", "// " "\n"] ("a{" "}") less;
    #[cfg(feature = "js")] html HTML "f.html" ["<!-- " " -->"] ("<div>" "</div>") html;
    #[cfg(feature = "js")] vue VUE "f.vue" ["<!-- " " -->", "/* " " */"] ("<div>" "</div>") vue;
    #[cfg(feature = "js")] astro ASTRO "f.astro" ["<!-- " " -->", "/* " " */"] ("<div>" "</div>") astro;
    #[cfg(feature = "markup")] svelte SVELTE "f.svelte" ["<!-- " " -->", "/* " " */"] ("<div>" "</div>") svelte;
    #[cfg(feature = "markup")] handlebars HANDLEBARS "f.hbs" ["{{! " " }}", "<!-- " " -->"] ("<div>" "</div>") handlebars;
    #[cfg(feature = "js")] graphql GRAPHQL "f.graphql" ["# " "\n"] ("{a" "}") graphql;
    #[cfg(feature = "python")] python PYTHON "f.py" ["  # " "\n"] ("(" ")") python;
    #[cfg(feature = "sql")] sql SQL "f.sql" ["/* " " */", "-- " "\n"] ("(" ")") sql;
    go GO "f.go" ["/* " " */", "// " "\n"] ("{" "}") go;
    #[ignore = "needs a tool, set RASP_FUZZ_SECONDS"] shell SHELL "f.sh" [" # " "\n"] ("(" ")") shell;
    #[ignore = "needs a tool, set RASP_FUZZ_SECONDS"] terraform TERRAFORM "f.tf" ["/* " " */", "// " "\n", "# " "\n"] ("[" "]") terraform;
    #[ignore = "needs a tool, set RASP_FUZZ_SECONDS"] protobuf PROTOBUF "f.proto" ["/* " " */", "// " "\n"] ("message A {" "}") proto;
    #[ignore = "needs a tool, set RASP_FUZZ_SECONDS"] ruby RUBY "f.rb" [" # " "\n"] ("(" ")") ruby;
    #[ignore = "needs a tool, set RASP_FUZZ_SECONDS"] java JAVA "f.java" ["/* " " */", "// " "\n"] ("{" "}") java;
    #[ignore = "needs a tool, set RASP_FUZZ_SECONDS"] kotlin KOTLIN "f.kt" ["/* " " */", "// " "\n"] ("(" ")") kotlin;
    #[ignore = "needs a tool, set RASP_FUZZ_SECONDS"] rust RUST "f.rs" ["/* " " */", "// " "\n"] ("(" ")") rust;
    #[ignore = "needs a tool, set RASP_FUZZ_SECONDS"] dart DART "f.dart" ["/* " " */", "// " "\n"] ("(" ")") dart;
    #[ignore = "needs a tool, set RASP_FUZZ_SECONDS"] swift SWIFT "f.swift" ["/* " " */", "// " "\n"] ("(" ")") swift;
}
