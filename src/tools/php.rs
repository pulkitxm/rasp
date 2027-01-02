use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use anyhow::Result;
use rayon::prelude::*;
use regex::Regex;
use serde::{Deserialize, Serialize};

use super::batches;
use super::lint_cache::Linted;
use super::other_setups::MAGO_CONFIGS;
use super::php_format::Given;
use super::php_lint::{Task, ask};
use super::{Corrected, Fixed, Found, Ran};
use crate::child::Limits;
use crate::diagnostic::Severity;
use crate::fmt::LeftAlone;
use crate::lang::Lang;
use crate::skipped::Skipped;

pub(super) const MAGO_VERSION: &str = "1.66.3";
const NAME: &str = "mago";

pub(crate) fn is_php(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "php")
}

pub(super) const OLDEST_PHP: &str = "7.4";

fn oldest_allowed(constraint: &str) -> Option<(u32, u32)> {
    let version = Regex::new(r"(<=?|!=)?\s*v?(\d+)(?:\.(\d+))?[\d.*x]*").ok()?;
    constraint
        .split('|')
        .filter(|range| !range.trim().is_empty())
        .map(|range| {
            let found = version
                .captures_iter(range)
                .find(|found| found.get(1).is_none())?;
            let minor = found.get(3).map_or(Ok(0), |minor| minor.as_str().parse());
            Some((found[2].parse().ok()?, minor.ok()?))
        })
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .min()
}

fn project_php(dir: &Path) -> Result<Option<String>, LeftAlone> {
    let mut unread = None;
    let version = dir.ancestors().find_map(|dir| {
        let path = dir.join("composer.json");
        let Some(text) = rasp_write::own_file(&path) else {
            if unread.is_none() && path.is_file() {
                unread = Some(path);
            }
            return None;
        };
        let manifest: serde_json::Value = serde_json::from_slice(&text).ok()?;
        let oldest = oldest_allowed(manifest.pointer("/require/php")?.as_str()?);
        Some(oldest.map(|(major, minor)| format!("{major}.{minor}")))
    });
    let version = version.flatten();
    unread.map_or(Ok(version), |path| {
        Err(super::project_formatter::unread_config(&path))
    })
}

fn names_a_php(dir: &Path) -> bool {
    dir.ancestors().any(|dir| {
        let text = rasp_write::own_file(&dir.join("composer.json")).unwrap_or_default();
        let manifest: Result<serde_json::Value, _> = serde_json::from_slice(&text);
        manifest.is_ok_and(|manifest| manifest.pointer("/require/php").is_some())
    })
}

pub(super) fn project_version(
    dir: &Path,
    workspace: &Path,
    fallback: Option<&str>,
) -> Result<Option<String>, LeftAlone> {
    let configured = std::env::var_os("MAGO_PHP_VERSION").is_some()
        || MAGO_CONFIGS
            .iter()
            .any(|name| rasp_write::is_there(&workspace.join(name)));
    if configured {
        return Ok(None);
    }
    Ok(project_php(dir)?.or_else(|| fallback.map(str::to_owned)))
}

fn given(dir: &Path, fallback: Option<&str>) -> Result<Given> {
    let dir = std::path::absolute(dir)?;
    let version =
        project_version(&dir, &dir, fallback).unwrap_or_else(|_| fallback.map(str::to_owned));
    Given::read(&dir, version)
}

fn workspace(root: &Path, folder: &Path) -> PathBuf {
    let nearest = |names: &[&str]| {
        folder
            .ancestors()
            .take_while(|dir| dir.starts_with(root))
            .find(|dir| {
                names
                    .iter()
                    .any(|name| rasp_write::is_there(&dir.join(name)))
            })
    };
    nearest(&MAGO_CONFIGS)
        .or_else(|| nearest(&["composer.json"]))
        .unwrap_or(root)
        .to_path_buf()
}

pub(crate) fn format_identity(files: &[PathBuf]) -> String {
    super::project_formatter::identity(files, |path| {
        format!("{:?}", super::other_setups::php_by_mago(path))
    })
}

pub(super) fn glued_open_tag(text: &str) -> Option<&str> {
    let is_glued = |tag: &str| {
        let name = tag.get(.."<?php".len());
        let after = tag.as_bytes().get("<?php".len());
        name.is_some_and(|name| name.eq_ignore_ascii_case("<?php"))
            && after.is_some_and(|byte| !matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
    };
    let mut glued = text
        .match_indices("<?")
        .filter_map(|(at, _)| Some((at, text.get(at..)?)))
        .filter(|(_, tag)| is_glued(tag))
        .peekable();
    _ = glued.peek()?;
    let lexed = crate::comments::lex(text, Lang::Php);
    let is_code = |at| !lexed.in_string(at) && lexed.comment_at(at).is_none();
    glued.find(|(at, _)| is_code(*at)).map(|(_, tag)| tag)
}

#[derive(Serialize, Deserialize)]
pub(super) struct Issue {
    pub(super) name: String,
    pub(super) size: usize,
    pub(super) is_error: bool,
    pub(super) code: String,
    pub(super) message: String,
    pub(super) start: Position,
    pub(super) end: Position,
    pub(super) edits: Vec<Edit>,
    pub(super) code_follows: bool,
}

const OF_A_NEWER_PHP: [&str; 5] = [
    "available in PHP",
    "is not available in your configured PHP version",
    "is not available in your current PHP version",
    "Cannot use optional variable in `catch` clause",
    "Cannot use union type hint in `catch` clause",
];

impl Issue {
    fn needs_newer_php(&self) -> bool {
        let is_told = |text: &&str| self.message.contains(text);
        self.code == "semantics" && OF_A_NEWER_PHP.iter().any(is_told)
    }

    fn is_a_comment_to(&self, php: &str) -> bool {
        let is_attribute = ["Attributes ", "Constant attributes "]
            .iter()
            .any(|start| self.message.starts_with(start));
        let is_old = oldest_allowed(php).is_some_and(|php| php < (8, 0));
        is_attribute && is_old && self.start.line == self.end.line && !self.code_follows
    }

    fn of_a_project_with(mut self, php: Option<&str>) -> Option<Self> {
        if let Some(php) = php.filter(|_| self.needs_newer_php()) {
            if self.is_a_comment_to(php) {
                return None;
            }
            self.is_error = false;
            self.message = format!("{} Your composer.json allows PHP {php}.", self.message);
        }
        Some(self)
    }

    fn is_unreadable(&self) -> bool {
        UNREADABLE.contains(&self.code.as_str())
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Position {
    pub(super) line: usize,
    pub(super) column: usize,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Edit {
    pub(super) range: std::ops::Range<usize>,
    pub(super) new_text: Vec<u8>,
    pub(super) is_safe: bool,
}

fn grouped(root: &Path, files: &[PathBuf]) -> BTreeMap<PathBuf, Vec<PathBuf>> {
    let mut groups: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    let mut workspaces: HashMap<&Path, PathBuf> = HashMap::new();
    for file in files {
        let folder = file.parent().unwrap_or(root);
        let dir = workspaces
            .entry(folder)
            .or_insert_with(|| workspace(root, folder));
        groups.entry(dir.clone()).or_default().push(file.clone());
    }
    groups
}

pub(super) const SAFE_FIXES: [&str; 20] = [
    "array-style",
    "braced-string-interpolation",
    "combine-consecutive-issets",
    "deprecated-cast",
    "deprecated-switch-semicolon",
    "explicit-nullable-param",
    "explicit-octal",
    "lowercase-type-hint",
    "no-hash-emoji",
    "no-noop",
    "no-redundant-binary-string-prefix",
    "no-redundant-final",
    "no-redundant-isset",
    "no-redundant-parentheses",
    "no-redundant-readonly",
    "no-redundant-use",
    "no-self-assignment",
    "no-trailing-space",
    "readable-literal",
    "sensitive-parameter",
];

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Fixed {
    let mut fixed = Fixed::default();
    for (dir, files) in grouped(root, files) {
        if let Err(error) = fix_group(root, &dir, &files, &mut fixed) {
            fixed.fail(error);
        }
    }
    fixed
}

type Texts = BTreeMap<PathBuf, (PathBuf, Vec<u8>)>;

fn fix_group(root: &Path, dir: &Path, files: &[PathBuf], fixed: &mut Fixed) -> Result<()> {
    let given = given(dir, Some(OLDEST_PHP))?;
    for chunk in files.chunks(256) {
        super::fix_or_split(
            chunk,
            &|file| crate::engine::relative(root, file),
            &|files, fixed| fix_files(dir, &given, files, fixed),
            fixed,
        );
    }
    Ok(())
}

fn fix_files(dir: &Path, given: &Given, files: &[PathBuf], fixed: &mut Fixed) -> Result<()> {
    let names: Vec<String> = files
        .iter()
        .map(|file| crate::engine::relative(dir, file))
        .collect();
    let texts: Texts = files
        .iter()
        .filter_map(|file| {
            let text = rasp_write::own_file(file)?;
            Some((std::fs::canonicalize(file).ok()?, (file.clone(), text)))
        })
        .collect();
    let limits = Limits::per_batch(files.len());
    let offered = ask(Task::Fix, dir, given, &names, limits)?.issues;
    let offers = corrected(dir, offered, texts);
    let broken = unparsed(given, &offers)?;
    let mut sound = Vec::with_capacity(offers.len());
    for (index, fix) in offers.into_iter().enumerate() {
        if broken.contains(&index) {
            let path = crate::engine::relative(dir, &fix.path);
            fixed.fail(anyhow::anyhow!(
                "the fixes of mago would break {path}, so it was left alone"
            ));
        } else {
            sound.push(fix);
        }
    }
    fixed.save(sound);
    Ok(())
}

fn unparsed(given: &Given, offers: &[Corrected]) -> Result<BTreeSet<usize>> {
    if offers.is_empty() {
        return Ok(BTreeSet::new());
    }
    let folder = crate::crash::folder()?;
    let names: Vec<String> = (0..offers.len())
        .map(|index| format!("{index}.php"))
        .collect();
    for (name, fix) in names.iter().zip(offers) {
        std::fs::write(folder.path().join(name), &fix.after)?;
    }
    let limits = Limits::per_batch(offers.len());
    let given = given.to_parse_in(folder.path());
    let answer = ask(Task::Parse, folder.path(), &given, &names, limits)?;
    Ok(answer
        .issues
        .iter()
        .filter(|issue| issue.is_unreadable())
        .filter_map(|issue| issue.name.strip_suffix(".php")?.parse().ok())
        .collect())
}

const UNREADABLE: [&str; 2] = ["parse", "syntax"];

const fn collide(one: &std::ops::Range<usize>, other: &std::ops::Range<usize>) -> bool {
    let overlap = one.start < other.end && other.start < one.end;
    let same_place = one.start == other.start && one.end == one.start && other.end == other.start;
    overlap || same_place
}

fn accept((problems, chosen): &mut (usize, Vec<Edit>), text: &[u8], offered: Vec<Edit>) {
    let free = |(index, edit): (usize, &Edit)| {
        edit.is_safe
            && text.get(edit.range.clone()).is_some()
            && !chosen
                .iter()
                .chain(offered.iter().take(index))
                .any(|other| collide(&edit.range, &other.range))
    };
    if !offered.is_empty() && offered.iter().enumerate().all(free) {
        *problems += 1;
        chosen.extend(offered);
    }
}

fn holds_comment(code: &[u8]) -> bool {
    let code = format!("<?php {}", String::from_utf8_lossy(code));
    crate::quoting::lex(&code, Lang::Php).is_some_and(|lexed| !lexed.comments.is_empty())
}

fn starts_a_statement(before: &[u8]) -> bool {
    let line = before.rsplit(|byte| *byte == b'\n').next();
    (matches!(before, [.., b';' | b'{' | b'}' | b':']) || before.ends_with(b"<?php"))
        && !line.is_some_and(holds_comment)
}

fn has_visibility(before: &[u8], after: &[u8]) -> bool {
    let is_visibility = |word: Option<&[u8]>| {
        let word = word.unwrap_or_default().to_ascii_lowercase();
        matches!(&*word, b"public" | b"protected" | b"private")
    };
    let ends_word = |byte: &u8| !byte.is_ascii_alphanumeric() && *byte != b'_';
    is_visibility(before.rsplit(ends_word).next()) || is_visibility(after.split(ends_word).next())
}

fn goes_on_with_a_property(after: &[u8]) -> bool {
    let after = after.strip_prefix(b"?").unwrap_or(after);
    after
        .strip_prefix(b"->")
        .and_then(<[u8]>::first)
        .is_some_and(|byte| !byte.is_ascii())
}

fn first_php_that_reads(rule: &str) -> (u32, u32) {
    match rule {
        "array-style" => (5, 4),
        "explicit-nullable-param" => (7, 1),
        "readable-literal" => (7, 4),
        "sensitive-parameter" => (8, 0),
        "explicit-octal" => (8, 1),
        _ => (0, 0),
    }
}

fn keep_the_closing_tag(text: &[u8], edit: &mut Edit) {
    let removed = text.get(edit.range.clone()).unwrap_or_default();
    if edit.new_text.is_empty() && removed.trim_ascii_end().ends_with(b"?>") {
        edit.range.end = edit.range.start + removed.trim_ascii_end().len() - b"?>".len();
    }
}

fn is_around_a_yield(text: &[u8], edits: &[Edit]) -> bool {
    let start = edits.iter().map(|edit| edit.range.end).min();
    let end = edits.iter().map(|edit| edit.range.start).max();
    let inside = start.zip(end).and_then(|(start, end)| text.get(start..end));
    inside.is_some_and(|inside| {
        let words = inside.windows(b"yield".len());
        words
            .into_iter()
            .any(|word| word.eq_ignore_ascii_case(b"yield"))
    })
}

fn first_php_that_reads_all(issue: &Issue, text: &[u8]) -> (u32, u32) {
    if issue.code == "no-redundant-parentheses" && is_around_a_yield(text, &issue.edits) {
        (7, 0)
    } else {
        first_php_that_reads(&issue.code)
    }
}

fn ends_in_a_comma(mut code: &[u8]) -> bool {
    loop {
        code = code.trim_ascii_end();
        let inside = code.strip_suffix(b"*/");
        let Some(start) = inside.and_then(|inside| memchr::memmem::rfind(inside, b"/*")) else {
            break;
        };
        code = code.get(..start).unwrap_or_default();
    }
    let line = code.rsplit(|byte| *byte == b'\n').next();
    code.ends_with(b",") || line.is_some_and(holds_comment)
}

const fn joins(before: u8, after: u8) -> bool {
    const fn is_word(byte: u8) -> bool {
        byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'\\') || !byte.is_ascii()
    }
    is_word(before) && is_word(after)
        || matches!((before, after), (b'+', b'+') | (b'-', b'-'))
        || before == b'.' && after.is_ascii_digit()
        || before.is_ascii_digit() && after == b'.'
}

fn append(all: &mut Vec<u8>, piece: &[u8], was_apart: bool) {
    let ends = all.last().zip(piece.first());
    if was_apart && ends.is_some_and(|(before, after)| joins(*before, *after)) {
        all.push(b' ');
    }
    all.extend(piece);
}

fn with_edits(text: &[u8], mut edits: Vec<Edit>) -> Vec<u8> {
    edits.sort_by_key(|edit| (edit.range.start, edit.range.end));
    let mut all = Vec::with_capacity(text.len());
    let mut past = 0;
    let mut was_apart = false;
    for edit in edits {
        let kept = text.get(past..edit.range.start).unwrap_or_default();
        append(&mut all, kept, was_apart);
        was_apart &= kept.is_empty();
        let removed = text.get(edit.range.clone()).unwrap_or_default();
        was_apart |= matches!(removed.trim_ascii(), b"(" | b")" | b"[" | b"]");
        append(&mut all, &edit.new_text, was_apart);
        past = edit.range.end;
    }
    append(&mut all, text.get(past..).unwrap_or_default(), was_apart);
    all
}

fn keeps_the_rest(rule: &str, path: &Path, text: &[u8], edit: &Edit) -> bool {
    let (Some(before), Some(removed), Some(after)) = (
        text.get(..edit.range.start),
        text.get(edit.range.clone()),
        text.get(edit.range.end..),
    ) else {
        return false;
    };
    let is_sound = match rule {
        "no-self-assignment" => starts_a_statement(before.trim_ascii_end()),
        "no-redundant-readonly" => {
            has_visibility(before.trim_ascii_end(), after.trim_ascii_start())
        }
        "no-redundant-use" => !path.to_string_lossy().ends_with(".blade.php"),
        "braced-string-interpolation" => !goes_on_with_a_property(after),
        "combine-consecutive-issets" => edit.new_text != b"," || !ends_in_a_comma(before),
        _ => true,
    };
    is_sound && (!holds_comment(removed) || holds_comment(&edit.new_text))
}

fn corrected(dir: &Path, offered: Vec<Issue>, texts: Texts) -> Vec<Corrected> {
    let unparsed: BTreeSet<PathBuf> = offered
        .iter()
        .filter(|issue| issue.is_unreadable())
        .filter_map(|issue| std::fs::canonicalize(dir.join(&issue.name)).ok())
        .collect();
    let mut chosen: HashMap<PathBuf, (usize, Vec<Edit>)> = HashMap::new();
    let mut oldest: HashMap<PathBuf, Option<(u32, u32)>> = HashMap::new();
    for mut issue in offered.into_iter().filter(|issue| !issue.edits.is_empty()) {
        let Ok(path) = std::fs::canonicalize(dir.join(&issue.name)) else {
            continue;
        };
        let text = texts.get(&path).filter(|_| !unparsed.contains(&path));
        if let Some((_, text)) = text {
            for edit in &mut issue.edits {
                keep_the_closing_tag(text, edit);
            }
        }
        if let Some((_, text)) = text
            && text.len() == issue.size
            && let Some(folder) = path.parent()
            && oldest
                .entry(folder.to_path_buf())
                .or_insert_with(|| match project_php(folder) {
                    Ok(Some(version)) => oldest_allowed(&version),
                    Ok(None) if !names_a_php(folder) => None,
                    Ok(None) | Err(_) => Some((0, 0)),
                })
                .is_none_or(|version| version >= first_php_that_reads_all(&issue, text))
            && issue
                .edits
                .iter()
                .all(|edit| keeps_the_rest(&issue.code, &path, text, edit))
        {
            accept(chosen.entry(path).or_default(), text, issue.edits);
        }
    }
    texts
        .into_iter()
        .filter_map(|(found, (path, before))| {
            let (problems, edits) = chosen.remove(&found)?;
            let after = with_edits(&before, edits);
            Some(Corrected {
                path,
                before,
                after,
                problems,
            })
        })
        .collect()
}

const fn is_wide(bytes: &[u8]) -> bool {
    matches!(bytes, [0xff, 0xfe, ..] | [0xfe, 0xff, ..])
}

fn starts_wide(path: &Path) -> bool {
    let mut mark = [0; 2];
    rasp_write::once_let_go(path, || std::fs::File::open(path)?.read_exact(&mut mark)).is_ok()
        && is_wide(&mark)
}

const MOST_LINTED: usize = 2048;

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    for file in files.iter().filter(|file| starts_wide(file)) {
        crate::skipped::unchecked(file, &"PHP cannot run UTF-16 text");
    }
    let runs: Vec<Ran> = grouped(root, files)
        .into_par_iter()
        .map(|(dir, files)| Ran {
            name: crate::engine::relative(root, &dir),
            rels: files
                .iter()
                .map(|file| crate::engine::relative(root, file))
                .collect(),
            linted: lint_folder(root, &dir, &files),
        })
        .collect();
    let mut linted = super::gather(NAME, runs)?;
    for path in stopped_at_a_nul(root, &linted.found) {
        let reason = crate::engine::HAS_A_NUL;
        crate::skipped::unchecked(&root.join(&path), &format!("it {reason}"));
        linted.skipped.push(Skipped::new(&path, reason));
    }
    Ok(linted)
}

fn stopped_at_a_nul(root: &Path, found: &[Found]) -> Vec<String> {
    let mut unread: BTreeMap<&str, Vec<&Found>> = BTreeMap::new();
    for one in found {
        let code = one.rule.strip_prefix("mago/");
        if code.is_some_and(|code| UNREADABLE.contains(&code)) {
            unread.entry(&one.path).or_default().push(one);
        }
    }
    unread
        .into_iter()
        .filter(|(path, found)| {
            rasp_write::read(&root.join(path)).is_ok_and(|text| has_a_nul_at(&text, found))
        })
        .map(|(path, _)| path.to_owned())
        .collect()
}

fn has_a_nul_at(text: &[u8], found: &[&Found]) -> bool {
    if !text.contains(&0) {
        return false;
    }
    let lines: Vec<&[u8]> = text.split(|byte| *byte == b'\n').collect();
    let sign = |one: &Found| {
        let line = lines.get(one.line.checked_sub(1)?)?;
        let line = String::from_utf8_lossy(line);
        line.chars().nth(one.column.checked_sub(1)?)
    };
    found.iter().any(|one| sign(one) == Some('\0'))
}

fn lint_folder(root: &Path, dir: &Path, files: &[PathBuf]) -> Result<Linted> {
    let names = files
        .iter()
        .map(|file| crate::engine::relative(dir, file))
        .collect();
    let given = given(dir, None)?;
    let chunks = batches::within_args(names, MOST_LINTED);
    let left_out = std::sync::Mutex::new(Vec::new());
    let mut linted = super::lint_chunks(NAME, 1, chunks, |names| {
        let answer = ask(
            Task::Report,
            dir,
            &given,
            names,
            Limits::per_batch(names.len()),
        )?;
        if let Some((path, reason)) = &answer.unread_baseline {
            crate::skipped::warn(
                Path::new(path),
                &format!(
                    "mago cannot read the baseline {path}, so its problems are shown: {reason}"
                ),
            );
        }
        if let Ok(mut left_out) = left_out.lock() {
            left_out.extend(answer.left_out.iter().map(|name| {
                let path = crate::engine::relative(root, &dir.join(name));
                Skipped::by_design(&path, "left out by mago.toml")
            }));
        }
        Ok(answer
            .issues
            .into_iter()
            .filter_map(|issue| issue.of_a_project_with(given.php()))
            .map(|issue| found(root, dir, issue))
            .collect())
    })?;
    linted.skipped = left_out.into_inner().unwrap_or_default();
    let paths = linted.failed.iter_mut().map(|failed| &mut failed.path);
    for path in paths.chain(&mut linted.unlinted) {
        *path = crate::engine::relative(root, &dir.join(&*path));
    }
    Ok(linted)
}

fn found(root: &Path, dir: &Path, issue: Issue) -> Found {
    Found {
        rule: format!("mago/{}", issue.code).into(),
        severity: if issue.is_error {
            Severity::Error
        } else {
            Severity::Warn
        },
        path: crate::engine::relative(root, &dir.join(&issue.name)).into(),
        line: issue.start.line,
        column: issue.start.column,
        end_line: issue.end.line,
        end_column: issue.end.column,
        has_fix: issue.edits.iter().any(|edit| edit.is_safe),
        message: issue.message.into(),
        fixes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Edit, accept, oldest_allowed};

    fn fix(start: usize, end: usize) -> Edit {
        Edit {
            range: start..end,
            new_text: b"x".to_vec(),
            is_safe: true,
        }
    }

    #[test]
    fn a_fix_is_taken_whole_or_not_at_all() {
        let text = b"a \xe9 texts";
        let mut chosen = (0, Vec::new());
        accept(&mut chosen, text, vec![fix(0, 1), fix(5, 7)]);
        assert_eq!((chosen.0, chosen.1.len()), (1, 2));
        for refused in [
            vec![fix(8, 9), fix(6, 8)],
            vec![Edit {
                is_safe: false,
                ..fix(1, 2)
            }],
            vec![fix(1, 2), fix(8, 90)],
            vec![fix(8, 9), fix(8, 9)],
        ] {
            accept(&mut chosen, text, refused);
            assert_eq!((chosen.0, chosen.1.len()), (1, 2));
        }
        accept(&mut chosen, text, vec![fix(1, 1), fix(7, 8)]);
        assert_eq!((chosen.0, chosen.1.len()), (2, 4));
        accept(&mut chosen, text, vec![fix(1, 1)]);
        assert_eq!((chosen.0, chosen.1.len()), (2, 4));
    }

    #[test]
    fn composer_constraints_give_the_oldest_php() {
        for (constraint, oldest) in [
            ("^8.1", Some((8, 1))),
            (">=7.4", Some((7, 4))),
            (">= 7.2.5", Some((7, 2))),
            ("~8.3.0", Some((8, 3))),
            ("8.*", Some((8, 0))),
            ("8.4.*", Some((8, 4))),
            ("^8", Some((8, 0))),
            ("^8.0 || ^7.4", Some((7, 4))),
            ("^5.6|^7.0", Some((5, 6))),
            ("<8.5.1, >=8.2", Some((8, 2))),
            ("!=8.0.2 >=8.0", Some((8, 0))),
            ("7.3 - 8.4", Some((7, 3))),
            ("<9", None),
            ("*", None),
            ("^8.2 || *", None),
        ] {
            assert_eq!(oldest_allowed(constraint), oldest, "{constraint}");
        }
    }
}
