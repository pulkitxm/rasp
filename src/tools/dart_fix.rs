use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Command};

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;

use super::dart::{Included, dart, fix_syntax, in_scope, is_dart, package, runs};
use super::dart_packages::{Members, first_of, missing};
use super::{Corrected, Fixed};

const MOST_PASSES: usize = 4;

const COMPILE_ERRORS: [&str; 3] = [
    "COMPILE_TIME_ERROR",
    "SYNTACTIC_ERROR",
    "CHECKED_MODE_COMPILE_TIME_ERROR",
];

const CRASH: &str = "getting bulk fixes";

const NO_LIBRARY: &str = "uri_does_not_exist";

const BYTE_ORDER_MARK: char = '\u{feff}';

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    event: Option<String>,
    #[serde(default)]
    params: Params,
    error: Option<Refusal>,
    result: Option<Answer>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Params {
    file: PathBuf,
    errors: Vec<Problem>,
    analysis: Option<Analysis>,
    message: String,
}

#[derive(Deserialize)]
struct Analysis {
    #[serde(rename = "isAnalyzing")]
    is_running: bool,
}

#[derive(Deserialize)]
struct Problem {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    code: String,
}

#[derive(Debug, Deserialize)]
struct Refusal {
    message: String,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Refusal {}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Answer {
    message: String,
    edits: Vec<FileEdit>,
    details: Vec<Details>,
    errors: Vec<Problem>,
}

#[derive(Deserialize)]
struct Details {
    path: PathBuf,
    fixes: Vec<Applied>,
}

#[derive(Deserialize)]
struct Applied {
    occurrences: usize,
}

#[derive(Deserialize)]
struct FileEdit {
    file: PathBuf,
    edits: Vec<Edit>,
    #[serde(skip)]
    problems: usize,
}

#[derive(Deserialize)]
struct Edit {
    offset: usize,
    length: usize,
    replacement: String,
}

fn edited(text: &str, edits: &[Edit]) -> Result<String> {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    for edit in edits {
        let range = edit.offset..edit.offset.saturating_add(edit.length);
        if units.get(range.clone()).is_none() {
            bail!("the Dart analysis server sent an edit outside of the file");
        }
        drop(units.splice(range, edit.replacement.encode_utf16()));
    }
    String::from_utf16(&units).context("the Dart analysis server sent an edit inside a character")
}

type CompileErrors = BTreeMap<PathBuf, BTreeMap<String, usize>>;

fn compile_errors(problems: Vec<Problem>) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for problem in problems {
        if COMPILE_ERRORS.contains(&problem.kind.as_str()) {
            *counts.entry(problem.code).or_default() += 1;
        }
    }
    counts
}

struct Server {
    requests: ChildStdin,
    answers: BufReader<ChildStdout>,
    asked: usize,
    is_analyzing: bool,
    errors: CompileErrors,
}

impl Server {
    fn hear(&mut self, method: &str) -> Result<Message> {
        let mut line = Vec::new();
        loop {
            line.clear();
            if self.answers.read_until(b'\n', &mut line)? == 0 {
                bail!("the Dart analysis server ended before it answered {method}");
            }
            let Ok(mut message) = serde_json::from_slice::<Message>(&line) else {
                continue;
            };
            let params = std::mem::take(&mut message.params);
            match message.event.as_deref() {
                Some("server.status") => {
                    self.is_analyzing = params
                        .analysis
                        .map_or(self.is_analyzing, |analysis| analysis.is_running);
                }
                Some("analysis.errors") => {
                    let errors = compile_errors(params.errors);
                    drop(self.errors.insert(params.file, errors));
                }
                Some("server.error") if params.message.contains(CRASH) => {
                    message.error = Some(Refusal {
                        message: "the Dart analysis server crashed while it looked for fixes"
                            .to_owned(),
                    });
                }
                _ => {}
            }
            return Ok(message);
        }
    }

    fn ask(&mut self, method: &str, params: &serde_json::Value) -> Result<Answer> {
        self.asked += 1;
        let id = self.asked.to_string();
        let request = serde_json::json!({ "id": id, "method": method, "params": params });
        let ended = || format!("the Dart analysis server ended before it answered {method}");
        self.requests
            .write_all(format!("{request}\n").as_bytes())
            .with_context(ended)?;
        self.requests.flush().with_context(ended)?;
        loop {
            let message = self.hear(method)?;
            let is_crash = message.event.is_some() && message.error.is_some();
            if !is_crash && message.id.as_ref() != Some(&id) {
                continue;
            }
            if let Some(refusal) = message.error {
                return Err(refusal.into());
            }
            let answer = message.result.unwrap_or_default();
            if !answer.message.is_empty() {
                return Err(Refusal {
                    message: answer.message,
                }
                .into());
            }
            return Ok(answer);
        }
    }

    fn fixes<'a>(&mut self, included: impl Iterator<Item = &'a PathBuf>) -> Result<Vec<FileEdit>> {
        let included = serde_json::json!({ "included": included.collect::<Vec<_>>() });
        let Answer {
            mut edits, details, ..
        } = self.ask("edit.bulkFixes", &included)?;
        for edit in &mut edits {
            let own = details.iter().filter(|details| details.path == edit.file);
            let fixes = own.flat_map(|details| &details.fixes);
            edit.problems = fixes.map(|fix| fix.occurrences).sum();
        }
        Ok(edits)
    }

    fn analyze<'a>(&mut self, roots: impl Iterator<Item = &'a PathBuf>) -> Result<()> {
        let roots = serde_json::json!({ "included": roots.collect::<Vec<_>>(), "excluded": [] });
        self.ask("analysis.setAnalysisRoots", &roots).map(drop)
    }

    fn settle<'a>(&mut self, shown: impl Iterator<Item = &'a PathBuf>) -> Result<()> {
        for file in shown {
            let asked = self.ask("analysis.getErrors", &serde_json::json!({ "file": file }));
            match asked {
                Ok(answer) => {
                    let errors = compile_errors(answer.errors);
                    drop(self.errors.insert(file.clone(), errors));
                }
                Err(error) if error.is::<Refusal>() => {}
                Err(error) => return Err(error),
            }
        }
        loop {
            while self.is_analyzing {
                drop(self.hear("analysis.getErrors")?);
            }
            drop(self.ask("server.getVersion", &serde_json::json!({}))?);
            if !self.is_analyzing {
                return Ok(());
            }
        }
    }

    fn show<'a>(&mut self, texts: impl Iterator<Item = (&'a PathBuf, &'a Text)>) -> Result<()> {
        let overlays: serde_json::Map<_, _> = texts
            .map(|(file, text)| {
                let overlay = serde_json::json!({ "type": "add", "content": text.now });
                (file.display().to_string(), overlay)
            })
            .collect();
        let overlays = serde_json::json!({ "files": overlays });
        self.ask("analysis.updateContent", &overlays).map(drop)
    }
}

struct Text {
    before: String,
    now: String,
    problems: usize,
}

impl Text {
    fn new(before: String) -> Self {
        let now = before
            .strip_prefix(BYTE_ORDER_MARK)
            .unwrap_or(&before)
            .to_owned();
        Self {
            before,
            now,
            problems: 0,
        }
    }

    fn has_parts(&self) -> bool {
        part_lines(&self.now).next().is_some()
    }

    fn after(&self) -> String {
        let mark = self.before.starts_with(BYTE_ORDER_MARK);
        let mark = mark.then_some(BYTE_ORDER_MARK);
        mark.into_iter().chain(self.now.chars()).collect()
    }
}

type Texts = BTreeMap<PathBuf, Text>;

fn has_part(library: &str, file: &Path) -> bool {
    let name = file.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| part_lines(library).any(|line| line.contains(name)))
}

fn part_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter(|line| line.split_whitespace().next() == Some("part"))
}

fn whole(edits: Vec<FileEdit>, texts: &Texts, split: &mut BTreeSet<PathBuf>) -> Vec<FileEdit> {
    let (mut kept, unasked): (Vec<_>, Vec<_>) = edits
        .into_iter()
        .partition(|edit| texts.contains_key(&edit.file));
    let mut left: Vec<(PathBuf, String)> = unasked
        .into_iter()
        .map(|edit| {
            let text = rasp_write::own_text(&edit.file).unwrap_or_default();
            (edit.file, text)
        })
        .collect();
    while let Some((file, text)) = left.pop() {
        kept.retain(|edit| {
            let own = texts.get(&edit.file).map_or("", |text| text.now.as_str());
            let together = has_part(&text, &edit.file) || has_part(own, &file);
            if together {
                _ = split.insert(edit.file.clone());
                left.push((edit.file.clone(), own.to_owned()));
            }
            !together
        });
    }
    kept
}

type Group = Vec<PathBuf>;

fn grouped(texts: &Texts) -> Vec<Group> {
    let mut groups: BTreeMap<PathBuf, Group> = BTreeMap::new();
    for (file, text) in texts {
        let library = library_of(file, &text.now, texts).unwrap_or_else(|| file.clone());
        groups.entry(library).or_default().push(file.clone());
    }
    let whole = |(library, mut files): (PathBuf, Group)| {
        if !files.contains(&library) {
            files.push(library);
        }
        files
    };
    groups.into_iter().map(whole).collect()
}

fn library_of(part: &Path, text: &str, texts: &Texts) -> Option<PathBuf> {
    let is_owned = |line: &&str| {
        let mut words = line.split_whitespace().skip(1);
        words.next().is_some_and(|word| word.starts_with("of"))
    };
    let line = part_lines(text).find(is_owned)?;
    if let Some(uri) = line.split(['\'', '"']).nth(1) {
        let library = super::rust_scope::normal(&part.parent()?.join(uri));
        return rasp_write::is_file(&library).then_some(library);
    }
    texts
        .iter()
        .find(|(file, text)| *file != part && has_part(&text.now, part))
        .map(|(library, _)| library.clone())
}

#[derive(Default)]
struct Proposals {
    whole: Vec<PathBuf>,
    groups: Option<Vec<Group>>,
    refused: BTreeMap<String, Vec<PathBuf>>,
}

impl Proposals {
    fn next(&mut self, server: &mut Server, texts: &Texts) -> Result<Vec<FileEdit>> {
        let groups = if let Some(groups) = self.groups.take() {
            groups
        } else {
            match server.fixes(self.whole.iter()) {
                Err(error) if error.is::<Refusal>() => grouped(texts),
                edits => return edits,
            }
        };
        self.groups = Some(Vec::new());
        let mut edits = self.of(server, &groups)?;
        let mut seen = BTreeSet::new();
        edits.retain(|edit| seen.insert(edit.file.clone()));
        Ok(edits)
    }

    fn of(&mut self, server: &mut Server, groups: &[Group]) -> Result<Vec<FileEdit>> {
        if groups.is_empty() {
            return Ok(Vec::new());
        }
        match server.fixes(groups.iter().flatten()) {
            Err(error) if error.is::<Refusal>() && groups.len() > 1 => {
                let (first, second) = groups.split_at(groups.len().div_ceil(2));
                let mut edits = self.of(server, first)?;
                edits.extend(self.of(server, second)?);
                Ok(edits)
            }
            Err(error) if error.is::<Refusal>() => {
                let refused = self.refused.entry(error.to_string()).or_default();
                refused.extend(groups.iter().flatten().cloned());
                Ok(Vec::new())
            }
            Err(error) => Err(error),
            Ok(edits) => {
                let answered = self.groups.get_or_insert_default();
                answered.extend_from_slice(groups);
                Ok(edits)
            }
        }
    }
}

struct Breaking {
    file: PathBuf,
    broken: PathBuf,
}

struct Corrections {
    texts: Texts,
    split: BTreeSet<PathBuf>,
    refused: BTreeMap<String, Vec<PathBuf>>,
    breaking: Vec<Breaking>,
    changed: BTreeSet<PathBuf>,
}

struct Job<'a> {
    root: &'a Path,
    dart: &'a Path,
    members: &'a Members,
    files: &'a BTreeMap<PathBuf, Vec<PathBuf>>,
}

impl Job<'_> {
    fn corrected(
        &self,
        server: &mut Server,
        packages: &[PathBuf],
        users: &BTreeSet<PathBuf>,
        mut texts: Texts,
    ) -> Result<Corrections> {
        let status = serde_json::json!({ "subscriptions": ["STATUS"] });
        drop(server.ask("server.setSubscriptions", &status)?);
        server.show(texts.iter())?;
        server.analyze(packages.iter())?;
        let mut split = BTreeSet::new();
        let mut changed = BTreeSet::new();
        let mut known = None;
        let mut proposals = Proposals {
            whole: if texts.values().any(Text::has_parts) {
                packages.to_vec()
            } else {
                texts.keys().cloned().collect()
            },
            ..Proposals::default()
        };
        for _ in 0..MOST_PASSES {
            let edits = whole(proposals.next(server, &texts)?, &texts, &mut split);
            if edits.is_empty() {
                break;
            }
            if known.is_none() {
                if !users.is_empty() {
                    server.is_analyzing = true;
                    server.analyze(packages.iter().chain(users))?;
                }
                server.settle(std::iter::empty())?;
                known = Some(server.errors.clone());
            }
            let mut shown = BTreeSet::new();
            for FileEdit {
                file,
                edits,
                problems,
            } in edits
            {
                if let Some(text) = texts.get_mut(&file) {
                    text.now = edited(&text.now, &edits)
                        .with_context(|| format!("cannot fix {}", file.display()))?;
                    text.problems += problems;
                    _ = shown.insert(file);
                }
            }
            server.show(texts.iter().filter(|(file, _)| shown.contains(*file)))?;
            changed.extend(shown);
        }
        let breaking = self.take_back(server, &mut texts, &mut changed, &known.unwrap_or_default());
        let breaking = breaking?;
        drop(server.ask("server.shutdown", &serde_json::json!({}))?);
        Ok(Corrections {
            texts,
            split,
            refused: proposals.refused,
            breaking,
            changed,
        })
    }

    fn take_back(
        &self,
        server: &mut Server,
        texts: &mut Texts,
        changed: &mut BTreeSet<PathBuf>,
        known: &CompileErrors,
    ) -> Result<Vec<Breaking>> {
        let mut breaking = Vec::new();
        let mut shown = changed.clone();
        while !changed.is_empty() {
            server.settle(shown.iter())?;
            let broken = more_errors(&server.errors, known, |_| true);
            let Some(first) = broken.first() else {
                break;
            };
            let missing = more_errors(&server.errors, known, |code| code == NO_LIBRARY);
            shown = self.guilty(
                changed,
                if missing.is_disjoint(changed) {
                    &broken
                } else {
                    &missing
                },
            );
            for file in &shown {
                _ = changed.remove(file);
                if let Some(text) = texts.get_mut(file) {
                    *text = Text::new(std::mem::take(&mut text.before));
                }
                breaking.push(Breaking {
                    file: file.clone(),
                    broken: broken.get(file).unwrap_or(first).clone(),
                });
            }
            server.show(texts.iter().filter(|(file, _)| shown.contains(*file)))?;
        }
        Ok(breaking)
    }

    fn guilty(&self, changed: &BTreeSet<PathBuf>, broken: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
        let by_file: BTreeSet<PathBuf> = changed.intersection(broken).cloned().collect();
        if !by_file.is_empty() {
            return by_file;
        }
        let broken: BTreeSet<PathBuf> = broken.iter().filter_map(|file| package(file)).collect();
        let mut is_used: BTreeMap<PathBuf, bool> = BTreeMap::new();
        let mut touches = |package: PathBuf| {
            *is_used.entry(package).or_insert_with_key(|package| {
                broken.contains(package) || !self.members.that_use([package]).is_disjoint(&broken)
            })
        };
        let by_package: BTreeSet<PathBuf> = changed
            .iter()
            .filter(|file| package(file).is_some_and(&mut touches))
            .cloned()
            .collect();
        if by_package.is_empty() {
            return changed.clone();
        }
        by_package
    }

    fn converse(&self, packages: &[PathBuf], texts: Texts) -> Result<Corrections> {
        let mut command = Command::new(self.dart);
        _ = command.args([
            "language-server",
            "--protocol=analyzer",
            "--suppress-analytics",
        ]);
        let mut folders = packages.iter().flat_map(|package| package.ancestors());
        if let Some(folder) = folders.find(|folder| folder.is_dir()) {
            _ = command.current_dir(folder);
        }
        let mut users = self.members.that_use(packages);
        users.retain(|user| {
            !packages.iter().any(|package| user.starts_with(package)) && missing(user).is_none()
        });
        let limits = crate::child::Limits::per_file(texts.len() + users.len());
        crate::child::converse(&mut command, limits, |requests, answers| {
            let mut server = Server {
                requests,
                answers,
                asked: 0,
                is_analyzing: false,
                errors: CompileErrors::new(),
            };
            self.corrected(&mut server, packages, &users, texts)
        })
    }

    fn fix(&self, packages: &[PathBuf], fixed: &mut Fixed) {
        let texts: Texts = packages
            .iter()
            .filter_map(|package| self.files.get(package))
            .flatten()
            .filter_map(|file| Some((file.clone(), Text::new(rasp_write::own_utf8(file)?))))
            .collect();
        if texts.is_empty() {
            return;
        }
        match self.converse(packages, texts) {
            Ok(corrections) => self.save(corrections, fixed),
            Err(error) => {
                let stopped = error.downcast_ref::<crate::child::Stopped>();
                let hangs = stopped.is_some_and(crate::child::Stopped::ran_out_of_time);
                if hangs || packages.len() == 1 {
                    let named = first_of(self.root, packages, "package");
                    fixed.fail(error.context(format!("dart fix failed in {named}")));
                    return;
                }
                let (first, second) = packages.split_at(packages.len().div_ceil(2));
                self.fix(first, fixed);
                self.fix(second, fixed);
            }
        }
    }

    fn save(&self, corrections: Corrections, fixed: &mut Fixed) {
        let shown = |file: &Path| crate::engine::relative(self.root, file);
        for file in &corrections.split {
            fixed.note(format!(
                "{} was not fixed, because dart would also change its library or part, which rasp was not asked to fix; run rasp on both",
                shown(file)
            ));
        }
        for Breaking { file, broken } in &corrections.breaking {
            fixed.note(format!(
                "{} was not fixed, because that would add a compile error to {}; none of the fixes in that file were applied",
                shown(file),
                shown(broken)
            ));
        }
        for (reason, mut files) in corrections.refused {
            files.retain(|file| corrections.texts.contains_key(file));
            let named = first_of(self.root, &files, "file");
            fixed.fail(anyhow::anyhow!("dart fix failed in {named}: {reason}"));
        }
        let packages: BTreeSet<PathBuf> = corrections
            .changed
            .iter()
            .filter_map(|file| package(file))
            .collect();
        let mut unchecked: BTreeMap<&str, Vec<PathBuf>> = BTreeMap::new();
        for user in self.members.that_use(&packages) {
            if let Some(command) = missing(&user) {
                unchecked.entry(command).or_default().push(user);
            }
        }
        for (command, users) in unchecked {
            fixed.note(format!(
                "the fixes were not checked against {}: run `{command}` there first",
                first_of(self.root, &users, "package")
            ));
        }
        fixed.save(corrections.texts.into_iter().map(|(path, text)| Corrected {
            path,
            problems: text.problems,
            after: text.after().into_bytes(),
            before: text.before.into_bytes(),
        }));
    }
}

fn more_errors(
    now: &CompileErrors,
    known: &CompileErrors,
    is_counted: impl Fn(&str) -> bool,
) -> BTreeSet<PathBuf> {
    now.iter()
        .filter(|(file, counts)| {
            let known = known.get(*file);
            counts.iter().any(|(code, count)| {
                let known = known.and_then(|known| known.get(code));
                is_counted(code) && *count > known.copied().unwrap_or(0)
            })
        })
        .map(|(file, _)| file.clone())
        .collect()
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Fixed {
    let Some(dart) = dart() else {
        return fix_syntax(root, files);
    };
    let mut fixed = Fixed::default();
    let mut included = Included::default();
    let mut packages: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for file in in_scope(root, files) {
        let file = dunce::simplified(&file).to_path_buf();
        let is_code = file.to_str().is_some_and(is_dart);
        let package = package(&file).unwrap_or_else(|| file.clone());
        if is_code && !included.leaves_out(&package, &file) {
            packages.entry(package).or_default().push(file);
        }
    }
    let mut unresolved: BTreeMap<&str, Vec<PathBuf>> = BTreeMap::new();
    packages.retain(|package, _| {
        let command = missing(package);
        if let Some(command) = command {
            unresolved.entry(command).or_default().push(package.clone());
        }
        command.is_none()
    });
    for (command, packages) in unresolved {
        fixed.fail(anyhow::anyhow!(
            "run `{command}` first in {}: without its packages dart does not know the types that a fix depends on",
            first_of(root, &packages, "package")
        ));
    }
    if packages.is_empty() {
        return fixed;
    }
    let sizes = packages
        .iter()
        .map(|(package, files)| (package.clone(), files.len()))
        .collect();
    let job = Job {
        root,
        dart,
        members: &Members::under(root),
        files: &packages,
    };
    for run in runs(sizes) {
        job.fix(&run, &mut fixed);
    }
    fixed
}

#[cfg(test)]
mod tests {
    use super::{Edit, Text, edited};

    fn edit(offset: usize, length: usize, replacement: &str) -> Edit {
        Edit {
            offset,
            length,
            replacement: replacement.to_owned(),
        }
    }

    #[test]
    fn offsets_count_utf16_units() {
        let text = "// \u{1f600}\u{e9}\r\nvar a = \"\u{1f600}\";\r\n";
        let edits = [edit(19, 1, "'"), edit(16, 1, "'")];
        assert_eq!(
            edited(text, &edits).unwrap(),
            "// \u{1f600}\u{e9}\r\nvar a = '\u{1f600}';\r\n"
        );
    }

    #[test]
    fn an_edit_that_does_not_fit_is_refused() {
        for (text, offset, length) in [("ab", 1, 5), ("ab", usize::MAX, 2), ("\u{1f600}", 1, 1)] {
            drop(edited(text, &[edit(offset, length, "")]).unwrap_err());
        }
    }

    #[test]
    fn the_byte_order_mark_is_kept() {
        for before in ["", "\u{feff}", "\u{feff}\u{feff}a\r\n", "a\n"] {
            assert_eq!(Text::new(before.to_owned()).after(), before);
        }
    }
}
