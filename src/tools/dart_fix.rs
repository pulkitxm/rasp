use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use anyhow::{Context as _, Result};
use serde::Deserialize;
use serde_json::{Value, json};

use super::dart_directives::{Directive, directives};
use crate::child::{Conversation, Limits};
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

#[derive(Debug)]
pub(super) struct NotStarted;

impl std::fmt::Display for NotStarted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the analysis server of Dart 2.12 or newer did not start")
    }
}

#[derive(Debug)]
struct Refused(String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

struct Server {
    talk: Conversation,
    asked: u64,
    analyzing: bool,
    errors: CompileErrors,
    unanswered: BTreeSet<String>,
    crashed: bool,
    refused: BTreeMap<String, String>,
}

impl Server {
    fn start(root: &Path, roots: &[PathBuf], limits: Limits) -> Result<Self> {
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
        let talk = Conversation::open(&mut command, limits)
            .with_context(|| format!("cannot run {}", dart.display()))
            .context(NotStarted)?;
        let mut server = Self {
            talk,
            asked: 0,
            analyzing: true,
            errors: HashMap::new(),
            unanswered: BTreeSet::new(),
            crashed: false,
            refused: BTreeMap::new(),
        };
        while server
            .next()
            .map_err(|error| {
                if error.is::<crate::child::Stopped>() {
                    return error;
                }
                error.context(NotStarted)
            })?
            .event
            .as_deref()
            != Some("server.connected")
        {}
        drop(server.ask(
            "server.setSubscriptions",
            &json!({"subscriptions": ["STATUS"]}),
        )?);
        let included: Vec<String> = roots.iter().map(|root| shown(root)).collect();
        drop(server.ask(
            "analysis.setAnalysisRoots",
            &json!({"included": included, "excluded": []}),
        )?);
        Ok(server)
    }

    fn next(&mut self) -> Result<Message> {
        loop {
            let line = self.talk.hear()?;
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
        self.talk
            .say(json!({"id": id, "method": method, "params": params}).to_string());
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

    fn name_refused(self, root: &Path, fixed: &mut super::Fixed) {
        let mut reasons: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
        for (file, reason) in self.refused {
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

#[derive(Clone, PartialEq, Eq)]
struct Stamp(Option<(SystemTime, u64)>);

impl Stamp {
    fn of(path: &Path) -> Self {
        Self(
            std::fs::metadata(path)
                .and_then(|meta| Ok((meta.modified()?, meta.len())))
                .ok(),
        )
    }
}

struct Wanted {
    path: PathBuf,
    stamp: Stamp,
}

struct Draft {
    path: PathBuf,
    name: String,
    before: Vec<u8>,
    text: String,
}

const BOM: &str = "\u{feff}";

impl Draft {
    fn open(wanted: &Wanted, name: String) -> Result<Option<Self>, Unsaved> {
        let unsaved = |error| Unsaved::new(&wanted.path, error);
        let before = std::fs::read(&wanted.path).map_err(unsaved)?;
        if Stamp::of(&wanted.path) != wanted.stamp {
            return Err(unsaved(std::io::Error::other(
                "the file changed while rasp was running, so it was left alone; run rasp again",
            )));
        }
        let Ok(text) = std::str::from_utf8(&before) else {
            return Ok(None);
        };
        Ok(Some(Self {
            path: wanted.path.clone(),
            name,
            text: text.trim_start_matches(BOM).to_owned(),
            before,
        }))
    }

    fn after(&self) -> Vec<u8> {
        let bom = if self.before.starts_with(BOM.as_bytes()) {
            BOM
        } else {
            ""
        };
        format!("{bom}{}", self.text).into_bytes()
    }

    fn is_part(&self) -> bool {
        directives(&self.text)
            .iter()
            .any(|directive| matches!(directive, Directive::PartOfUri(_) | Directive::PartOf))
    }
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

type Edited = BTreeMap<String, Draft>;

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
    wanted: &HashMap<String, Wanted>,
    outcome: &mut super::Fixed,
) -> Result<(Edited, CompileErrors)> {
    let mut fixed = Edited::new();
    let mut left_alone = BTreeSet::new();
    let mut before = None;
    for _ in 0..PASSES {
        let is_refused = |file: &String| server.refused.contains_key(file);
        let open: Vec<&Group> = groups
            .iter()
            .filter(|group| !group.first().is_some_and(is_refused))
            .collect();
        let mut proposed = server.fixes(&open)?;
        proposed.retain(|change| wanted.contains_key(&key(&change.file)));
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
            let is_open = analyzed && !left_alone.contains(&file);
            let Some(asked) = wanted.get(&file).filter(|_| is_open) else {
                continue;
            };
            if !fixed.contains_key(&file) {
                match Draft::open(asked, change.file.clone()) {
                    Ok(Some(opened)) => drop(fixed.insert(file.clone(), opened)),
                    Ok(None) => _ = left_alone.insert(file.clone()),
                    Err(error) => {
                        _ = left_alone.insert(file.clone());
                        outcome.fail(error);
                    }
                }
            }
            let Some(fixed) = fixed.get_mut(&file) else {
                continue;
            };
            let text = edited(&fixed.text, &change.edits).with_context(|| {
                format!("the fixes for {} do not fit the file", asked.path.display())
            })?;
            if text != fixed.text {
                drop(contents.insert(change.file, json!({"type": "add", "content": text})));
                fixed.text = text;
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
    fn note(&self, root: &Path, groups: &[Group], wanted: &HashMap<String, Wanted>) -> String {
        let has_unasked = |file: &&PathBuf| {
            let name = shown(file);
            groups.iter().any(|group| {
                group.contains(&name) && group.iter().any(|file| !wanted.contains_key(&key(file)))
            })
        };
        if self.files.iter().all(|file| has_unasked(&file)) {
            let (named, was, both) = self.named(root);
            return format!(
                "{named} {was} not fixed, because dart would also change {both}, which rasp was not asked to fix; run rasp on both"
            );
        }
        let (named, was, _) = self.named(root);
        let broken = crate::engine::relative(root, Path::new(&self.broken));
        format!("{named} {was} not fixed, because that would add a compile error to {broken}")
    }

    fn named(&self, root: &Path) -> (String, &'static str, &'static str) {
        let named = super::dart_packages::first_of(root, &self.files, "file");
        if self.files.len() == 1 {
            (named, "was", "its library or part")
        } else {
            (named, "were", "their library or part")
        }
    }
}

fn verify(server: &mut Server, fixed: &mut Edited, before: &CompileErrors) -> Result<Vec<LeftOut>> {
    let mut left_out = Vec::new();
    while !fixed.is_empty() {
        server.settle()?;
        let broken = broken(server, before);
        let Some(shown_in) = broken.first().cloned() else {
            break;
        };
        let blamed = |file: &String| {
            broken.contains(file) || !broken.iter().any(|file| fixed.contains_key(file))
        };
        let guilty: Vec<String> = fixed.keys().filter(|file| blamed(file)).cloned().collect();
        let mut files = Vec::new();
        let taken_back = guilty
            .iter()
            .filter_map(|file| fixed.remove(file))
            .map(|fixed| {
                files.push(fixed.path);
                (fixed.name, json!({"type": "remove"}))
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
    error: Unsaved,
}

fn write(fixed: &Edited) -> Result<usize, Unwritten> {
    let (parts, libraries): (Vec<_>, Vec<_>) = fixed.iter().partition(|(_, file)| file.is_part());
    let mut targets = BTreeSet::new();
    let changed: Vec<(&String, &Draft, Vec<u8>)> = libraries
        .into_iter()
        .chain(parts)
        .map(|(name, file)| (name, file, file.after()))
        .filter(|(_, file, after)| *after != file.before && targets.insert(target(&file.path)))
        .collect();
    let mut failed = None;
    let mut written = 0;
    for (name, file, after) in &changed {
        crate::unverified::add(&file.path, &file.before, after);
        if let Err(error) = crate::engine::overwrite(&file.path, &file.before, after) {
            failed = Some(Unwritten {
                file: Some((*name).clone()),
                error: Unsaved::new(&file.path, error),
            });
            break;
        }
        written += 1;
    }
    if failed.is_some() {
        for (_, file, after) in changed.iter().take(written) {
            if let Err(error) = crate::engine::overwrite(&file.path, after, &file.before) {
                failed = Some(Unwritten {
                    file: None,
                    error: Unsaved::new(&file.path, error),
                });
            }
        }
    }
    for (_, file, _) in &changed {
        crate::unverified::settle(&file.path);
    }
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

pub(super) fn fix(
    root: &Path,
    roots: &[PathBuf],
    files: &[PathBuf],
    limits: Limits,
    fixed: &mut super::Fixed,
) -> Result<()> {
    let wanted: HashMap<String, Wanted> = files
        .iter()
        .map(|path| {
            let wanted = Wanted {
                path: path.clone(),
                stamp: Stamp::of(path),
            };
            (key(&shown(path)), wanted)
        })
        .collect();
    let groups = groups(files);
    let mut server = Server::start(root, roots, limits)?;
    let (mut drafts, before) = propose(&mut server, &groups, &wanted, fixed)?;
    loop {
        for left_out in verify(&mut server, &mut drafts, &before)? {
            fixed.note(left_out.note(root, &groups, &wanted));
        }
        let failed = match write(&drafts) {
            Ok(written) => {
                fixed.files += written;
                server.name_refused(root, fixed);
                return Ok(());
            }
            Err(failed) => failed,
        };
        fixed.fail(failed.error);
        let Some(name) = failed.file else {
            server.name_refused(root, fixed);
            return Ok(());
        };
        if let Some(draft) = drafts.remove(&name) {
            let taken_back = [(draft.name, json!({"type": "remove"}))];
            server.show(&taken_back.into_iter().collect())?;
        }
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
