mod makefile;
mod markdown;
#[cfg(feature = "js")]
mod pipelines;
mod plain;
mod text;
#[cfg(feature = "js")]
mod yaml;

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rasp_ci::Severity as Level;
use rasp_ci::shell::Script;

use self::text::Text;
use crate::diagnostic::{LineIndex, Severity};
use crate::skipped::Skipped;
use crate::tools::lint_cache::Linted;
use crate::tools::shell_scripts::{Embedded, Placed, Shellcheck, settings_above};
use crate::tools::{FileFailure, Found, Linter, Unusable, by_name, missing};

const ENGINE: &str = Linter::Scripts.tool();
const NEVER: &[u32] = &[1090, 1091, 1128, 2153, 2154, 2209];
#[cfg(feature = "js")]
const IN_ANOTHER_JOB: [u32; 3] = [2034, 2317, 2329];
const MAY_BE_MEANT: [u32; 8] = [1035, 1105, 2045, 2066, 2068, 2283, 2284, 3426];
const CHANGE_OF_FOLDER: u32 = 2164;
const WITH_UNKNOWN_TEXT: [u32; 10] = [2034, 2043, 2050, 2078, 2157, 2162, 2170, 2193, 2194, 2195];
const SYNTAX: Range<u32> = 1000..2000;
const STOPPED: [u32; 3] = [1072, 1088, 1089];
const IN_SINGLE_QUOTES: u32 = 2016;
const SHELLS: [&str; 5] = ["sh", "bash", "dash", "ash", "ksh"];
const SHELL_FLAGS: &str = "abcefhiklmnoprstuvxBCDEHPT";
const TEMPLATES: [(&str, &str); 3] = [("{{", "}}"), ("{%", "%}"), ("<%", "%>")];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    #[cfg(feature = "js")]
    GitLab,
    #[cfg(feature = "js")]
    CircleCi,
    #[cfg(feature = "js")]
    Action,
    #[cfg(feature = "js")]
    Package,
    Make,
    Markdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shell {
    name: &'static str,
    stops: bool,
    is_stated: bool,
}

#[derive(Debug, PartialEq, Eq, Hash)]
struct Step {
    text: String,
    source: Text,
    start: usize,
    filled: Vec<Range<usize>>,
    never: Vec<u32>,
    is_quoted: bool,
}

fn kind(path: &Path) -> Option<Kind> {
    kind_of(path, path.file_name()?.to_str()?)
}

fn kind_of(path: &Path, name: &str) -> Option<Kind> {
    let end = name.rsplit_once('.').map(|(_, end)| end);
    match end {
        None if matches!(name, "Makefile" | "makefile" | "GNUmakefile") => Some(Kind::Make),
        Some("mk") => Some(Kind::Make),
        Some("md" | "markdown") => Some(Kind::Markdown),
        #[cfg(feature = "js")]
        Some("json") if name == "package.json" => Some(Kind::Package),
        #[cfg(feature = "js")]
        Some("yml" | "yaml") => pipeline(path, name),
        _ => None,
    }
}

#[cfg(feature = "js")]
fn pipeline(path: &Path, name: &str) -> Option<Kind> {
    let folder = path.parent()?;
    if matches!(name, "action.yml" | "action.yaml") {
        return Some(Kind::Action);
    }
    if !by_name::holds(path, "gitlab") && !by_name::holds(path, ".circleci") {
        return None;
    }
    let names: Vec<_> = folder.iter().collect();
    let included = names
        .iter()
        .any(|name| *name == ".gitlab-ci" || *name == ".gitlab-ci.d")
        || names.windows(2).any(|pair| *pair == [".gitlab", "ci"]);
    if included || name == "gitlab-ci.yml" || name.ends_with(".gitlab-ci.yml") {
        Some(Kind::GitLab)
    } else {
        folder.ends_with(".circleci").then_some(Kind::CircleCi)
    }
}

fn may_hold_scripts(kind: Kind, bytes: &[u8]) -> bool {
    let sign = match kind {
        Kind::Make => {
            return [&b"\t"[..], b";"]
                .iter()
                .any(|sign| memchr::memmem::find(bytes, sign).is_some());
        }
        Kind::Markdown => "#!",
        #[cfg(feature = "js")]
        Kind::Package => "\"scripts\"",
        #[cfg(feature = "js")]
        Kind::GitLab => "script",
        #[cfg(feature = "js")]
        Kind::CircleCi | Kind::Action => "run",
    };
    memchr::memmem::find(bytes, sign.as_bytes()).is_some()
}

pub(crate) fn holds_scripts(path: &Path, name: &str) -> bool {
    kind_of(path, name).is_some_and(|kind| holds(kind, path))
}

pub(crate) fn is_page_with_scripts(path: &Path) -> bool {
    kind(path) == Some(Kind::Markdown) && holds(Kind::Markdown, path)
}

fn holds(kind: Kind, path: &Path) -> bool {
    if !rasp_write::is_there(path) {
        return false;
    }
    let Some(bytes) = rasp_write::own_file(path) else {
        return false;
    };
    if !may_hold_scripts(kind, &bytes) {
        return false;
    }
    #[cfg(feature = "js")]
    if kind == Kind::Package {
        let Some(_working) = rasp_crash::working(ENGINE, path) else {
            return true;
        };
        let steps = steps(kind, path, &String::from_utf8_lossy(&bytes));
        return steps.is_ok_and(|steps| steps.iter().any(|step| !step.is_plain()));
    }
    true
}

fn steps(kind: Kind, path: &Path, source: &str) -> Result<Vec<Step>, String> {
    match kind {
        Kind::Make => Ok(makefile::steps(
            source,
            path.extension().is_some_and(|end| end == "mk"),
        )),
        Kind::Markdown => Ok(markdown::steps(source)),
        #[cfg(feature = "js")]
        Kind::Package => shell_of_packages(path).map_or_else(
            || Ok(Vec::new()),
            |shell| pipelines::steps(kind, source, shell),
        ),
        #[cfg(feature = "js")]
        _ => pipelines::steps(kind, source, Shell::new("sh")),
    }
}

#[cfg(feature = "js")]
fn shell_of_packages(package: &Path) -> Option<Shell> {
    let settings = [
        (".npmrc", "script-shell"),
        ("pnpm-workspace.yaml", "scriptShell"),
    ];
    for folder in package.ancestors().skip(1) {
        for (name, key) in settings {
            let settings = folder.join(name);
            if !rasp_write::is_there(&settings) {
                continue;
            }
            let text = rasp_write::own_text(&settings).unwrap_or_default();
            let shell = text.lines().find_map(|line| {
                let value = line.trim_start().strip_prefix(key)?.trim_start();
                value.strip_prefix(['=', ':'])
            });
            if let Some(shell) = shell {
                return Shell::known(shell.trim().trim_matches(['"', '\'']));
            }
        }
    }
    Some(Shell::new("sh"))
}

struct File {
    rel: String,
    text: String,
    steps: Vec<Step>,
    scripts: Vec<Script>,
    settings: Option<PathBuf>,
}

pub(crate) fn needs_shellcheck(files: &[PathBuf]) -> bool {
    files
        .iter()
        .any(|file| read(file).is_ok_and(|(_, steps)| !steps.is_empty()))
}

fn read(file: &Path) -> Result<(String, Vec<Step>), String> {
    let bytes = rasp_write::read(file).map_err(|error| error.to_string())?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let Some(kind) = kind(file).filter(|kind| may_hold_scripts(*kind, &bytes)) else {
        return Ok((text, Vec::new()));
    };
    let Some(_working) = rasp_crash::working(ENGINE, file) else {
        return Ok((text, Vec::new()));
    };
    let mut steps = steps(kind, file, &text)?;
    steps.retain(|step| !step.is_plain());
    Ok((text, steps))
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Linted {
    let mut linted = Linted::default();
    let mut checked = Vec::new();
    let mut known = BTreeMap::new();
    for file in files {
        let rel = crate::engine::relative(root, file);
        if let Some(left_out) = FileFailure::left_out(ENGINE, file, &rel) {
            linted.unlinted.push(rel);
            linted.failed.push(left_out);
            continue;
        }
        match read(file) {
            Ok((text, steps)) if !steps.is_empty() => {
                let settings = settings_above(&mut known, file).then(|| file.clone());
                checked.push(File {
                    rel,
                    text,
                    scripts: steps.iter().map(Step::script).collect(),
                    steps,
                    settings,
                });
            }
            Ok(_) => {}
            Err(reason) => linted.skipped.push(Skipped::new(&rel, &reason)),
        }
    }
    if checked.is_empty() {
        return linted;
    }
    let shellcheck = Shellcheck {
        root,
        follow_sources: false,
        reads_settings: true,
    };
    let scripts: Vec<Embedded<'_>> = checked
        .iter()
        .map(|file| {
            let index = LineIndex::new(&file.text);
            let line = |step: &Step| index.line_of(step.source.place(0).unwrap_or_default()) + 1;
            Embedded {
                path: &file.rel,
                scripts: &file.scripts,
                lines: file.steps.iter().map(line).collect(),
                settings: file.settings.as_deref(),
            }
        })
        .collect();
    let answer = shellcheck.check_pieces(&scripts);
    linted
        .unusable
        .extend(answer.failed.into_iter().map(|failure| Unusable {
            tool: failure.tool,
            path: failure.path,
            reason: failure.reason,
            fatal: false,
        }));
    if let Some(error) = &answer.unchecked {
        linted.unusable.push(missing::for_pieces(error));
    }
    linted.uncacheable = linted
        .unusable
        .iter()
        .map(|unusable| unusable.path.clone())
        .collect();
    if answer.unchecked.is_some() {
        linted
            .uncacheable
            .extend(checked.iter().map(|file| file.rel.clone()));
    }
    for (file, issues) in checked.iter().zip(&answer.issues) {
        linted.found.extend(found(file, issues));
    }
    linted
}

fn found(file: &File, issues: &[Vec<Placed>]) -> Vec<Found> {
    let index = LineIndex::new(&file.text);
    let mut all = Vec::new();
    for (step, issues) in file.steps.iter().zip(issues) {
        if step.is_unsure() && issues.iter().any(|issue| STOPPED.contains(&issue.code())) {
            continue;
        }
        let may_be_true = |issue: &&Placed| !step.is_unsure() || !SYNTAX.contains(&issue.code());
        let lines = LineIndex::new(&step.text);
        for issue in issues.iter().filter(may_be_true) {
            let Some(finding) = Finding::new(step, &lines, issue) else {
                continue;
            };
            let Some((start, end)) = step.place(&finding).filter(|_| step.is_known(&finding))
            else {
                continue;
            };
            let (line, column) = index.position(&file.text, start);
            let (end_line, end_column) = index.position(&file.text, end);
            all.push(Found {
                rule: format!("shellcheck/SC{}", finding.code).into(),
                severity: if issue.issue.severity == Level::Error
                    && !MAY_BE_MEANT.contains(&finding.code)
                {
                    Severity::Error
                } else {
                    Severity::Warn
                },
                path: file.rel.as_str().into(),
                line,
                column,
                end_line,
                end_column,
                message: issue.issue.message.as_str().into(),
                has_fix: false,
                fixes: Vec::new(),
            });
        }
    }
    all.sort_by(|a, b| (a.line, a.column, &a.rule).cmp(&(b.line, b.column, &b.rule)));
    all.dedup_by(|a, b| (a.line, a.column, &a.rule) == (b.line, b.column, &b.rule));
    all
}

struct Finding {
    code: u32,
    start: usize,
    end: usize,
}

impl Finding {
    fn new(step: &Step, lines: &LineIndex, placed: &Placed) -> Option<Self> {
        let offset = |(line, column): (usize, usize)| {
            let start = lines.start_of(line)?;
            let rest = step.text.get(start..)?;
            let at = rest.char_indices().nth(column.checked_sub(1)?);
            Some(start + at.map_or(rest.len(), |(at, _)| at))
        };
        let start = offset((placed.issue.line, placed.issue.column))?;
        Some(Self {
            code: placed.code(),
            start,
            end: offset(placed.end)?.max(start),
        })
    }
}

impl Step {
    fn new(
        mut source: Text,
        mut filled: Vec<Range<usize>>,
        shell: Option<Shell>,
        never: Vec<u32>,
    ) -> Self {
        for marks in TEMPLATES {
            let ranges;
            (source, ranges) = masked(source, marks, |_| true);
            filled.extend(ranges);
        }
        filled.sort_by_key(|range| range.start);
        let setup = shell.map_or_else(String::new, Shell::first_line);
        Self {
            text: format!("{setup}{}", source.value),
            source,
            start: setup.len(),
            filled,
            never,
            is_quoted: shell.is_none(),
        }
    }

    fn script(&self) -> Script {
        Script {
            text: Arc::from(self.text.as_str()),
            dialect: None,
            excluded: NEVER,
        }
    }

    fn is_plain(&self) -> bool {
        self.start > 0 && plain::is_plain(&self.source.value)
    }

    const fn is_unsure(&self) -> bool {
        self.is_quoted || !self.filled.is_empty()
    }

    fn place(&self, finding: &Finding) -> Option<(usize, usize)> {
        let start = finding.start.checked_sub(self.start)?;
        let end = finding.end.checked_sub(self.start)?;
        let from = self.source.place(start)?;
        if end <= start {
            return Some((from, from));
        }
        let last = self.source.value.get(..end)?.chars().next_back()?;
        let to = self.source.place(end - last.len_utf8())? + last.len_utf8();
        Some((from, to.max(from)))
    }

    fn follows_unknown_text(&self, finding: &Finding) -> bool {
        let before = self.text.get(..finding.start).unwrap_or_default();
        let line = before.rmatch_indices('\n').find_map(|(at, _)| {
            let continues = before.get(..at)?.ends_with('\\');
            (!continues).then_some(at)
        });
        let line = line.unwrap_or_default();
        let known = self
            .filled
            .partition_point(|range| range.start + self.start < finding.start);
        let earlier = self.filled.get(..known).unwrap_or_default().iter().rev();
        earlier
            .map(|range| range.start + self.start)
            .take_while(|at| *at > line)
            .any(|at| before.get(at..).is_some_and(|text| text.starts_with('_')))
    }

    fn is_known(&self, finding: &Finding) -> bool {
        let touches = |range: &Range<usize>| {
            range.start + self.start <= finding.end && finding.start <= range.end + self.start
        };
        let code = finding.code;
        let after = self.text.get(finding.end..).unwrap_or_default();
        let after = after.trim_matches([' ', '\t', '\n', ';', '\\']);
        let has_unknown_text = !self.filled.is_empty();
        !(NEVER.contains(&code)
            || self.never.contains(&code)
            || code == CHANGE_OF_FOLDER && after.is_empty()
            || code == IN_SINGLE_QUOTES && has_unknown_text && self.follows_unknown_text(finding)
            || has_unknown_text && WITH_UNKNOWN_TEXT.contains(&code)
            || self.filled.iter().any(touches))
    }
}

impl Shell {
    const fn new(name: &'static str) -> Self {
        Self {
            name,
            stops: false,
            is_stated: true,
        }
    }

    const fn by_default(self) -> Self {
        Self {
            is_stated: false,
            ..self
        }
    }

    const fn that_stops(self) -> Self {
        Self {
            stops: true,
            ..self
        }
    }

    fn known(command: &str) -> Option<Self> {
        let mut words = command.split_ascii_whitespace();
        let mut program = words.next()?.trim_start_matches(['#', '!']);
        if program.is_empty() {
            program = words.next()?;
        }
        if program.ends_with("/env") || program == "env" {
            program = words.find(|word| *word != "-S")?;
        }
        if program.ends_with("busybox") {
            program = words.next()?;
        }
        let name = program.rsplit('/').next()?;
        let name = name.strip_suffix(".exe").unwrap_or(name);
        let name = SHELLS.into_iter().find(|shell| *shell == name)?;
        Some(Self {
            stops: stops_on_errors(words),
            ..Self::new(name)
        })
    }

    fn first_line(self) -> String {
        let flag = if self.stops { " -e" } else { "" };
        format!("#!/bin/{}{flag}\n", self.name)
    }
}

fn stops_on_errors<'a>(mut flags: impl Iterator<Item = &'a str>) -> bool {
    flags.any(|word| {
        word == "errexit"
            || word.strip_prefix('-').is_some_and(|flags| {
                flags.contains('e') && flags.chars().all(|flag| SHELL_FLAGS.contains(flag))
            })
    })
}

fn masked(
    mut source: Text,
    (open, close): (&str, &str),
    is_value: impl Fn(&str) -> bool,
) -> (Text, Vec<Range<usize>>) {
    let mut ranges = Vec::new();
    let mut closes = source
        .value
        .match_indices(close)
        .map(|(at, _)| at)
        .peekable();
    let mut done = 0;
    for (at, _) in source.value.match_indices(open) {
        let inner = at + open.len();
        while closes.next_if(|end| *end < inner).is_some() {}
        let Some(end) = closes.peek() else {
            break;
        };
        if at >= done && source.value.get(inner..*end).is_some_and(&is_value) {
            done = end + close.len();
            ranges.push(at..done);
        }
    }
    if ranges.is_empty() {
        return (source, ranges);
    }
    let mut out = String::with_capacity(source.value.len());
    for range in &ranges {
        out.push_str(source.value.get(out.len()..range.start).unwrap_or_default());
        out.extend(std::iter::repeat_n('_', range.len()));
    }
    out.push_str(source.value.get(out.len()..).unwrap_or_default());
    source.value = out;
    (source, ranges)
}

fn is_for_windows(script: &str) -> bool {
    let mut words = script.split_ascii_whitespace().map(str::to_ascii_lowercase);
    let first = words.next().unwrap_or_default();
    let mut next = words.skip_while(|word| word == "not");
    let next = next.next().unwrap_or_default();
    let is_batch = match first.as_str() {
        "if" => matches!(next.as_str(), "exist" | "defined" | "errorlevel"),
        "for" => next.starts_with('%') || next.starts_with('/'),
        "set" => next.split_once('=').is_some_and(|(name, _)| {
            !name.is_empty() && !name.starts_with(['-', '+', '"', '\'', '$'])
        }),
        "del" | "copy" | "xcopy" | "robocopy" | "rd" | "rem" | "erase" | "powershell"
        | "powershell.exe" | "pwsh" | "pwsh.exe" => true,
        "rmdir" | "mkdir" | "start" | "call" | "dir" => next.starts_with('/'),
        _ => false,
    };
    is_batch || holds_a_batch_command(script) || reads_a_batch_variable(script)
}

fn holds_a_batch_command(script: &str) -> bool {
    script.split(['\n', '&', '|', ';', '(']).any(|command| {
        let command = command.trim_start().trim_start_matches('@');
        let words = command.split_ascii_whitespace();
        let mut words = words.map(str::to_ascii_lowercase);
        let first = words.next().unwrap_or_default();
        let next = words.next().unwrap_or_default();
        match first.as_str() {
            "if" => {
                let test = if next == "not" { words.next() } else { None };
                let test = test.unwrap_or(next);
                let has_a_name = words.next().is_some();
                has_a_name && matches!(test.as_str(), "exist" | "defined" | "errorlevel")
            }
            "for" => next.starts_with('%') || next.starts_with("/d") || next.starts_with("/f"),
            "exit" => next == "/b",
            "rd" | "rmdir" | "del" => matches!(next.as_str(), "/s" | "/q"),
            _ => false,
        }
    })
}

fn reads_a_batch_variable(script: &str) -> bool {
    let mut marks = script.split('%').skip(1).peekable();
    while let Some(name) = marks.next() {
        let mut chars = name.chars();
        if marks.peek().is_some()
            && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && name.len() > 2
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return true;
        }
    }
    false
}
