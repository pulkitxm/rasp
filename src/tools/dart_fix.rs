use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Command};

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Fixed;
use super::dart::{in_scope, runs, targets};
use super::dart_directives::{Directive, directives};
use super::dart_packages::Members;
use crate::child::Limits;
use crate::engine::Unsaved;

const PASSES: usize = 4;

const COMPILE_ERRORS: [&str; 3] = [
    "COMPILE_TIME_ERROR",
    "SYNTACTIC_ERROR",
    "CHECKED_MODE_COMPILE_TIME_ERROR",
];

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    event: Option<String>,
    #[serde(default)]
    params: Params,
    result: Option<Answer>,
    error: Option<Refusal>,
}

#[derive(Default, Deserialize)]
struct Params {
    file: Option<String>,
    #[serde(default)]
    errors: Vec<Problem>,
    analysis: Option<Analysis>,
    message: Option<String>,
}

#[derive(Deserialize)]
struct Analysis {
    #[serde(rename = "isAnalyzing")]
    running: bool,
}

#[derive(Deserialize)]
struct Problem {
    #[serde(rename = "type")]
    kind: String,
    code: Option<String>,
}

#[derive(Default, Deserialize)]
struct Answer {
    #[serde(default)]
    message: String,
    #[serde(default)]
    edits: Vec<FileEdit>,
    #[serde(default)]
    errors: Vec<Problem>,
}

#[derive(Deserialize)]
struct Refusal {
    message: String,
}

#[derive(Deserialize)]
struct FileEdit {
    file: String,
    edits: Vec<Edit>,
}

#[derive(Deserialize)]
struct Edit {
    offset: usize,
    length: usize,
    replacement: String,
}

fn key(file: &str) -> String {
    if cfg!(windows) {
        file.trim_start_matches(r"\\?\").to_ascii_lowercase()
    } else {
        file.to_owned()
    }
}

fn shown(path: &Path) -> String {
    dunce::simplified(path).display().to_string()
}

type CompileErrors = HashMap<String, BTreeMap<String, usize>>;

fn compile_errors(problems: Vec<Problem>) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for problem in problems {
        if COMPILE_ERRORS.contains(&problem.kind.as_str()) {
            *counts.entry(problem.code.unwrap_or_default()).or_default() += 1;
        }
    }
    counts
}

#[derive(Debug)]
struct Crashed;

impl std::fmt::Display for Crashed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the Dart analysis server crashed while it made the fixes")
    }
}

impl std::error::Error for Crashed {}

const NOT_STARTED: &str = "the analysis server of Dart 2.12 or newer did not start";

#[derive(Debug)]
struct Refused(String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

struct Server {
    requests: ChildStdin,
    answers: BufReader<ChildStdout>,
    asked: u64,
    analyzing: bool,
    errors: CompileErrors,
    unanswered: BTreeSet<String>,
    crashed: bool,
    refused: BTreeMap<String, String>,
}

impl Server {
    fn new(requests: ChildStdin, answers: BufReader<ChildStdout>) -> Self {
        Self {
            requests,
            answers,
            asked: 0,
            analyzing: true,
            errors: HashMap::new(),
            unanswered: BTreeSet::new(),
            crashed: false,
            refused: BTreeMap::new(),
        }
    }

    fn connect(&mut self) -> Result<()> {
        while self.next().context(NOT_STARTED)?.event.as_deref() != Some("server.connected") {}
        Ok(())
    }

    fn start(&mut self, texts: &Texts, roots: &[PathBuf]) -> Result<()> {
        drop(self.ask(
            "server.setSubscriptions",
            &json!({"subscriptions": ["STATUS"]}),
        )?);
        let overlays: serde_json::Map<String, Value> = texts
            .values()
            .map(|text| (shown(&text.path), overlay(&text.now)))
            .collect();
        drop(self.ask("analysis.updateContent", &json!({"files": overlays}))?);
        let included: Vec<String> = roots.iter().map(|root| shown(root)).collect();
        drop(self.ask(
            "analysis.setAnalysisRoots",
            &json!({"included": included, "excluded": []}),
        )?);
        Ok(())
    }

    fn next(&mut self) -> Result<Message> {
        let mut line = Vec::new();
        loop {
            line.clear();
            if self.answers.read_until(b'\n', &mut line)? == 0 {
                bail!("the Dart analysis server ended before it answered");
            }
            if !line.starts_with(b"{") {
                continue;
            }
            let mut message: Message = serde_json::from_slice(&line)
                .context("the Dart analysis server sent a message rasp cannot read")?;
            let params = std::mem::take(&mut message.params);
            self.crashed |= message.event.as_deref() == Some("server.error")
                && params
                    .message
                    .is_some_and(|message| message.contains("getting bulk fixes"));
            match (message.event.as_deref(), params.analysis, params.file) {
                (Some("server.status"), Some(analysis), _) => self.analyzing = analysis.running,
                (Some("analysis.errors"), _, Some(file)) => {
                    drop(
                        self.errors
                            .insert(key(&file), compile_errors(params.errors)),
                    );
                }
                _ => {}
            }
            return Ok(message);
        }
    }

    fn ask(&mut self, method: &str, params: &Value) -> Result<Answer> {
        self.asked += 1;
        let id = self.asked.to_string();
        let request = json!({"id": id, "method": method, "params": params});
        let ended = || format!("the Dart analysis server ended before it answered {method}");
        self.requests
            .write_all(format!("{request}\n").as_bytes())
            .and_then(|()| self.requests.flush())
            .with_context(ended)?;
        loop {
            let message = self.next()?;
            if std::mem::take(&mut self.crashed) {
                return Err(Crashed.into());
            }
            if message.id.as_ref() != Some(&id) {
                continue;
            }
            if let Some(refusal) = message.error {
                return Err(Refused(format!("{method}: {}", refusal.message)).into());
            }
            let answer = message.result.unwrap_or_default();
            if !answer.message.is_empty() {
                return Err(Refused(format!("{method}: {}", answer.message)).into());
            }
            return Ok(answer);
        }
    }

    fn fixes(&mut self, groups: &[&Group]) -> Result<Vec<FileEdit>> {
        let included: Vec<&String> = groups.iter().copied().flatten().collect();
        let Some(first) = included.first() else {
            return Ok(Vec::new());
        };
        let asked = self.ask(
            "edit.bulkFixes",
            &json!({"included": included, "updatePubspec": false}),
        );
        let error = match asked {
            Ok(answer) => return Ok(answer.edits),
            Err(error) if error.is::<Crashed>() || error.is::<Refused>() => error,
            Err(error) => return Err(error),
        };
        if groups.len() < 2 {
            drop(self.refused.insert((*first).clone(), error.to_string()));
            return Ok(Vec::new());
        }
        let (first, second) = groups.split_at(groups.len().div_ceil(2));
        let mut edits = self.fixes(first)?;
        edits.extend(self.fixes(second)?);
        Ok(edits)
    }

    fn name_refused(&mut self, root: &Path, fixed: &mut Fixed) {
        let mut reasons: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
        for (file, reason) in std::mem::take(&mut self.refused) {
            reasons.entry(reason).or_default().push(file.into());
        }
        for (reason, files) in reasons {
            let named = super::dart_packages::first_of(root, &files, "file");
            fixed.fail(anyhow::anyhow!("dart fix failed in {named}: {reason}"));
        }
    }

    fn settle(&mut self) -> Result<()> {
        loop {
            while self.analyzing {
                drop(self.next()?);
            }
            let Some(file) = self.unanswered.first().cloned() else {
                drop(self.ask("server.getVersion", &json!({}))?);
                if self.analyzing {
                    continue;
                }
                return Ok(());
            };
            let answer = self.ask("analysis.getErrors", &json!({"file": file}))?;
            _ = self.unanswered.remove(&file);
            drop(
                self.errors
                    .insert(key(&file), compile_errors(answer.errors)),
            );
        }
    }

    fn show(&mut self, contents: &serde_json::Map<String, Value>) -> Result<()> {
        self.unanswered.extend(contents.keys().cloned());
        self.ask("analysis.updateContent", &json!({"files": contents}))
            .map(drop)
    }
}

const BOM: &str = "\u{feff}";

struct Text {
    path: PathBuf,
    before: Vec<u8>,
    now: String,
}

impl Text {
    fn read(path: &Path) -> std::io::Result<Option<Self>> {
        let before = std::fs::read(path)?;
        let Ok(now) = std::str::from_utf8(&before) else {
            return Ok(None);
        };
        let now = now.strip_prefix(BOM).unwrap_or(now).to_owned();
        Ok(Some(Self {
            path: path.to_path_buf(),
            before,
            now,
        }))
    }

    fn after(&self) -> Vec<u8> {
        let mark = self.before.starts_with(BOM.as_bytes());
        let mark = if mark { BOM } else { "" };
        format!("{mark}{}", self.now).into_bytes()
    }

    fn is_part(&self) -> bool {
        directives(&self.now)
            .iter()
            .any(|directive| matches!(directive, Directive::PartOfUri(_) | Directive::PartOf))
    }
}

type Texts = BTreeMap<String, Text>;

fn overlay(content: &str) -> Value {
    json!({"type": "add", "content": content})
}

fn edited(text: &str, edits: &[Edit]) -> Option<String> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let from_the_end = edits.windows(2).all(|pair| match pair {
        [later, earlier] => earlier.offset.saturating_add(earlier.length) <= later.offset,
        _ => true,
    });
    if !from_the_end {
        let mut units = units;
        for edit in edits {
            let end = edit.offset.checked_add(edit.length)?;
            _ = units.get(edit.offset..end)?;
            drop(units.splice(edit.offset..end, edit.replacement.encode_utf16()));
        }
        return String::from_utf16(&units).ok();
    }
    let mut result = Vec::with_capacity(units.len());
    let mut at = 0;
    for edit in edits.iter().rev() {
        result.extend_from_slice(units.get(at..edit.offset)?);
        result.extend(edit.replacement.encode_utf16());
        at = edit.offset.checked_add(edit.length)?;
    }
    result.extend_from_slice(units.get(at..)?);
    String::from_utf16(&result).ok()
}

fn target(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

type Edited = BTreeSet<String>;

fn broken(server: &Server, before: &CompileErrors) -> BTreeSet<String> {
    server
        .errors
        .iter()
        .filter(|(file, now)| {
            let known = before.get(*file);
            now.iter().any(|(code, count)| {
                let known = known.and_then(|known| known.get(code));
                *count > known.copied().unwrap_or(0)
            })
        })
        .map(|(file, _)| file.clone())
        .collect()
}

fn propose(
    server: &mut Server,
    groups: &[Group],
    texts: &mut Texts,
) -> Result<(Edited, CompileErrors)> {
    let mut fixed = Edited::new();
    let mut before = None;
    for _ in 0..PASSES {
        let is_refused = |file: &String| server.refused.contains_key(file);
        let open: Vec<&Group> = groups
            .iter()
            .filter(|group| !group.first().is_some_and(is_refused))
            .collect();
        let mut proposed = server.fixes(&open)?;
        proposed.retain(|change| texts.contains_key(&key(&change.file)));
        if proposed.is_empty() {
            break;
        }
        if before.is_none() {
            server.settle()?;
            before = Some(server.errors.clone());
        }
        let mut contents = serde_json::Map::new();
        for change in proposed {
            let file = key(&change.file);
            let analyzed = before
                .as_ref()
                .is_some_and(|known| known.contains_key(&file));
            let Some(text) = texts.get_mut(&file).filter(|_| analyzed) else {
                continue;
            };
            let now = edited(&text.now, &change.edits).with_context(|| {
                format!("the fixes for {} do not fit the file", text.path.display())
            })?;
            if now != text.now {
                drop(contents.insert(change.file, overlay(&now)));
                text.now = now;
                _ = fixed.insert(file);
            }
        }
        if contents.is_empty() {
            break;
        }
        server.show(&contents)?;
    }
    Ok((fixed, before.unwrap_or_default()))
}

struct LeftOut {
    files: Vec<PathBuf>,
    broken: String,
}

impl LeftOut {
    fn note(&self, root: &Path, groups: &[Group], wanted: &Texts) -> String {
        let has_unasked = |file: &PathBuf| {
            let name = shown(file);
            groups.iter().any(|group| {
                group.contains(&name) && group.iter().any(|file| !wanted.contains_key(&key(file)))
            })
        };
        let named = super::dart_packages::first_of(root, &self.files, "file");
        let them = if self.files.len() == 1 {
            "that file"
        } else {
            "those files"
        };
        let (was, both) = if self.files.len() == 1 {
            ("was", "its library or part")
        } else {
            ("were", "their library or part")
        };
        if self.files.iter().all(has_unasked) {
            return format!(
                "{named} {was} not fixed, because dart would also change {both}, which rasp was not asked to fix; run rasp on both"
            );
        }
        let top = key(&shown(root));
        let broken = crate::engine::relative(Path::new(&top), Path::new(&self.broken));
        format!(
            "{named} {was} not fixed, because that would add a compile error to {broken}; none of the fixes in {them} were applied"
        )
    }
}

fn verify(
    server: &mut Server,
    fixed: &mut Edited,
    texts: &Texts,
    before: &CompileErrors,
) -> Result<Vec<LeftOut>> {
    let mut left_out = Vec::new();
    while !fixed.is_empty() {
        server.settle()?;
        let broken = broken(server, before);
        let Some(shown_in) = broken.first().cloned() else {
            break;
        };
        let blamed = |file: &String| {
            broken.contains(file) || !broken.iter().any(|file| fixed.contains(file))
        };
        let guilty: Vec<String> = fixed.iter().filter(|file| blamed(file)).cloned().collect();
        let mut files = Vec::new();
        let taken_back = guilty
            .iter()
            .filter(|file| fixed.remove(*file))
            .filter_map(|file| texts.get(file))
            .map(|text| {
                files.push(text.path.clone());
                (shown(&text.path), json!({"type": "remove"}))
            })
            .collect();
        server.show(&taken_back)?;
        left_out.push(LeftOut {
            files,
            broken: shown_in,
        });
    }
    Ok(left_out)
}

struct Unwritten {
    file: Option<String>,
    errors: Vec<Unsaved>,
}

fn write(fixed: &Edited, texts: &Texts) -> Result<usize, Unwritten> {
    let (parts, libraries): (Vec<_>, Vec<_>) = fixed
        .iter()
        .filter_map(|name| Some((name, texts.get(name)?)))
        .partition(|(_, text)| text.is_part());
    let mut targets = BTreeSet::new();
    let changed: Vec<(&String, &Text, Vec<u8>)> = libraries
        .into_iter()
        .chain(parts)
        .map(|(name, text)| (name, text, text.after()))
        .filter(|(_, text, after)| *after != text.before && targets.insert(target(&text.path)))
        .collect();
    let mut failed = None;
    let mut written = 0;
    let mut stuck = BTreeSet::new();
    for (name, text, after) in &changed {
        let saved = crate::unverified::add(&text.path, &text.before, after)
            .and_then(|()| crate::write::update(&text.path, &text.before, after));
        if let Err(error) = saved {
            failed = Some(Unwritten {
                file: Some((*name).clone()),
                errors: vec![Unsaved::new(&text.path, error)],
            });
            break;
        }
        written += 1;
    }
    if let Some(failed) = &mut failed {
        for (_, text, after) in changed.iter().take(written) {
            if let Err(error) = crate::write::update(&text.path, after, &text.before) {
                _ = stuck.insert(text.path.as_path());
                failed.file = None;
                failed.errors.push(Unsaved::new(&text.path, error));
            }
        }
    }
    let settled: Vec<&Path> = changed
        .iter()
        .map(|(_, text, _)| text.path.as_path())
        .filter(|path| !stuck.contains(path))
        .collect();
    crate::unverified::settle(settled.iter().copied());
    failed.map_or(Ok(written), Err)
}

struct Libraries(HashMap<PathBuf, HashMap<PathBuf, PathBuf>>);

impl Libraries {
    fn holding(&mut self, part: &Path) -> Option<PathBuf> {
        let text = std::fs::read(part).ok()?;
        _ = memchr::memmem::find(&text, b"part")?;
        let text = std::str::from_utf8(&text).ok()?;
        directives(text)
            .iter()
            .find_map(|directive| match directive {
                Directive::PartOfUri(uri) => {
                    Some(resolved(part, uri).filter(|library| library.is_file()))
                }
                Directive::PartOf => Some(self.naming(part)),
                _ => None,
            })?
    }

    fn naming(&mut self, part: &Path) -> Option<PathBuf> {
        let package = super::dart::package(part).or_else(|| Some(part.parent()?.to_path_buf()))?;
        self.0
            .entry(package.clone())
            .or_insert_with(|| {
                super::dart::sources(&package)
                    .filter_map(|library| Some((std::fs::read_to_string(&library).ok()?, library)))
                    .flat_map(|(text, library)| {
                        directives(&text)
                            .into_iter()
                            .filter_map(|directive| match directive {
                                Directive::Part(uri) => {
                                    Some((resolved(&library, &uri)?, library.clone()))
                                }
                                _ => None,
                            })
                            .collect::<Vec<_>>()
                    })
                    .collect()
            })
            .get(part)
            .cloned()
    }
}

fn resolved(from: &Path, uri: &str) -> Option<PathBuf> {
    let uri = percent_encoding::percent_decode_str(uri)
        .decode_utf8()
        .ok()?;
    let (mut path, inside) = match uri.strip_prefix("package:") {
        Some(rest) => (
            super::dart::package(from)?.join("lib"),
            rest.split_once('/')?.1,
        ),
        None if uri.contains(':') => return None,
        None => (from.parent()?.to_path_buf(), &*uri),
    };
    for part in inside.split('/') {
        match part {
            "" | "." => {}
            ".." => _ = path.pop(),
            part => path.push(part),
        }
    }
    Some(path)
}

type Group = BTreeSet<String>;

fn groups(files: &[PathBuf]) -> Vec<Group> {
    let mut libraries = Libraries(HashMap::new());
    let mut groups: BTreeMap<PathBuf, Group> = BTreeMap::new();
    for file in files {
        let mut group = Group::from([shown(file)]);
        let mut top = file.clone();
        while let Some(library) = libraries.holding(&top) {
            if !group.insert(shown(&library)) {
                break;
            }
            top = library;
        }
        groups.entry(top).or_default().extend(group);
    }
    groups.into_values().collect()
}

struct Outcome {
    started: bool,
    fixed: Fixed,
}

fn converse(
    root: &Path,
    roots: &[PathBuf],
    members: &Members,
    mut texts: Texts,
    outcome: &mut Outcome,
) -> Result<()> {
    let dart = super::dart::sdk()?;
    let mut command = Command::new(dart);
    _ = command
        .args([
            "language-server",
            "--protocol=analyzer",
            "--client-id=rasp",
            "--suppress-analytics",
        ])
        .current_dir(root);
    let files: Vec<PathBuf> = texts.values().map(|text| text.path.clone()).collect();
    let groups = groups(&files);
    let mut analyzed = members.that_use(&files);
    let limits = Limits::per_file(texts.len() + analyzed.len());
    analyzed.extend(roots.iter().cloned());
    analyzed.sort_unstable();
    analyzed.dedup();
    crate::child::converse(&mut command, limits, |requests, answers| {
        let mut server = Server::new(requests, answers);
        server.connect()?;
        outcome.started = true;
        server.start(&texts, &analyzed)?;
        let (mut drafts, before) = propose(&mut server, &groups, &mut texts)?;
        loop {
            for left_out in verify(&mut server, &mut drafts, &texts, &before)? {
                outcome.fixed.note(left_out.note(root, &groups, &texts));
            }
            let failed = match write(&drafts, &texts) {
                Ok(written) => {
                    outcome.fixed.files += written;
                    break;
                }
                Err(failed) => failed,
            };
            for error in failed.errors {
                outcome.fixed.fail(error);
            }
            let Some(name) = failed.file else {
                break;
            };
            if drafts.remove(&name)
                && let Some(text) = texts.get(&name)
            {
                let taken_back = std::iter::once((shown(&text.path), json!({"type": "remove"})));
                server.show(&taken_back.collect())?;
            }
        }
        server.name_refused(root, &mut outcome.fixed);
        drop(server.ask("server.shutdown", &json!({})));
        Ok(())
    })
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Fixed {
    let mut fixed = Fixed::default();
    if !super::dart::available() {
        return fixed;
    }
    let is_source = |file: &PathBuf| file.extension().is_some_and(|ext| ext == "dart");
    let files: Vec<PathBuf> = in_scope(root, files)
        .into_iter()
        .filter(is_source)
        .collect();
    let cached = super::lint_cache::prepare_fix(root, &files);
    if cached.misses.is_empty() {
        return fixed;
    }
    let files = files
        .iter()
        .map(|file| dunce::simplified(file).to_path_buf())
        .filter(|file| file.to_str().is_some())
        .collect();
    let files = super::dart_packages::resolved(root, files, &mut fixed);
    let members = Members::under(root);
    for (roots, files) in runs(targets(root, &files)) {
        fix_together(root, &roots, &members, &files, &mut fixed);
    }
    if fixed.files > 0 {
        members.note_unresolved(root, &files, &mut fixed);
    }
    if fixed.is_empty() {
        cached.finish(root, &super::lint_cache::Linted::default());
    }
    fixed
}

fn fix_together(
    root: &Path,
    roots: &[PathBuf],
    members: &Members,
    files: &[PathBuf],
    fixed: &mut Fixed,
) {
    let mut texts = Texts::new();
    for file in files {
        match Text::read(file) {
            Ok(Some(text)) => drop(texts.insert(key(&shown(file)), text)),
            Ok(None) => {}
            Err(error) => fixed.fail(Unsaved::new(file, error)),
        }
    }
    if texts.is_empty() {
        return;
    }
    let mut outcome = Outcome {
        started: false,
        fixed: Fixed::default(),
    };
    let Err(error) = converse(root, roots, members, texts, &mut outcome) else {
        fixed.extend(outcome.fixed);
        return;
    };
    let stopped = error.downcast_ref::<crate::child::Stopped>();
    let is_hopeless =
        stopped.is_some_and(crate::child::Stopped::ran_out_of_time) || !outcome.started;
    if roots.len() < 2 || is_hopeless {
        let named = super::dart_packages::first_of(root, roots, "package");
        outcome
            .fixed
            .fail(error.context(format!("dart fix failed in {named}")));
        fixed.extend(outcome.fixed);
        return;
    }
    fixed.extend(outcome.fixed);
    let mut first = targets(root, files);
    let middle = roots
        .get(roots.len().div_ceil(2))
        .cloned()
        .unwrap_or_default();
    let second = first.split_off(&middle);
    for half in [first, second] {
        let (roots, files): (Vec<_>, Vec<_>) = half.into_iter().unzip();
        fix_together(root, &roots, members, &files.concat(), fixed);
    }
}

#[cfg(test)]
mod tests {
    use super::{Edit, edited};

    #[test]
    fn edits_count_utf_16_units_and_apply_in_the_order_they_come() {
        let edit = |offset, length, replacement: &str| Edit {
            offset,
            length,
            replacement: replacement.to_owned(),
        };
        let text = "a😀b\r\nc";
        for (edits, expected) in [
            (vec![], Some(text)),
            (vec![edit(3, 1, "B")], Some("a😀B\r\nc")),
            (vec![edit(6, 1, "é"), edit(1, 2, "")], Some("ab\r\né")),
            (vec![edit(1, 0, "x"), edit(1, 0, "y")], Some("ayx😀b\r\nc")),
            (
                vec![edit(0, 1, "long"), edit(4, 2, "!")],
                Some("long!b\r\nc"),
            ),
            (vec![edit(2, 1, "")], None),
            (vec![edit(7, 1, "")], None),
            (vec![edit(usize::MAX, 1, "")], None),
        ] {
            assert_eq!(edited(text, &edits).as_deref(), expected);
        }
    }
}
