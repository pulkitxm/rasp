use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Output;

use anyhow::{Result, bail};
use rayon::prelude::*;
use regex::Regex;
use serde::Deserialize;

use super::batches;
use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
use super::{Corrected, Crashed, Fixed, Found, Ran, run_tool};
use crate::diagnostic::Severity;
use crate::fmt::LeftAlone;
use crate::lang::Lang;
use crate::skipped::Skipped;

pub(crate) static MAGO: Tool = Tool {
    name: "mago",
    version: "1.66.3",
    env: "RASP_MAGO",
    assets: &[
        Asset {
            target: "linux-gnu-x86_64",
            url: "https://github.com/carthage-software/mago/releases/download/1.66.3/mago-1.66.3-x86_64-unknown-linux-gnu.tar.gz",
            sha256: "47cb86b2f31a8503580bd0228b409aee09c269378019a0979fab2987225033c8",
            archive: Archive::TarGz,
            member: "mago-1.66.3-x86_64-unknown-linux-gnu/mago",
        },
        Asset {
            target: "linux-gnu-aarch64",
            url: "https://github.com/carthage-software/mago/releases/download/1.66.3/mago-1.66.3-aarch64-unknown-linux-gnu.tar.gz",
            sha256: "94361da0f3e572a487ed59964168b9131d1c3028e6bfaa915b632655c71a0c2f",
            archive: Archive::TarGz,
            member: "mago-1.66.3-aarch64-unknown-linux-gnu/mago",
        },
        Asset {
            target: "linux-musl-x86_64",
            url: "https://github.com/carthage-software/mago/releases/download/1.66.3/mago-1.66.3-x86_64-unknown-linux-musl.tar.gz",
            sha256: "c70669d844e53373ced08bcfac72a029c630c7beaa9a851bb528c943adc75552",
            archive: Archive::TarGz,
            member: "mago-1.66.3-x86_64-unknown-linux-musl/mago",
        },
        Asset {
            target: "linux-musl-aarch64",
            url: "https://github.com/carthage-software/mago/releases/download/1.66.3/mago-1.66.3-aarch64-unknown-linux-musl.tar.gz",
            sha256: "addd585ecb47770f9922485638484752b7fc783cf43d6688b3a781d41b0d13c1",
            archive: Archive::TarGz,
            member: "mago-1.66.3-aarch64-unknown-linux-musl/mago",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://github.com/carthage-software/mago/releases/download/1.66.3/mago-1.66.3-x86_64-apple-darwin.tar.gz",
            sha256: "59580a1267bcbcbeca6e5559d1f3ec93c7b762d39a148f9df9ea252e913c7b02",
            archive: Archive::TarGz,
            member: "mago-1.66.3-x86_64-apple-darwin/mago",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://github.com/carthage-software/mago/releases/download/1.66.3/mago-1.66.3-aarch64-apple-darwin.tar.gz",
            sha256: "df0f2a1c655227de7180c3b4d32d6d76552e39fe168976ca5c8d0b3e0dddb7ce",
            archive: Archive::TarGz,
            member: "mago-1.66.3-aarch64-apple-darwin/mago",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://github.com/carthage-software/mago/releases/download/1.66.3/mago-1.66.3-x86_64-pc-windows-msvc.zip",
            sha256: "1ed2f9ff0eb15a6bf9b35868a9d8a6d45b97c6093e45cafebf57066d3aaf0c02",
            archive: Archive::Zip,
            member: "mago-1.66.3-x86_64-pc-windows-msvc/mago.exe",
        },
    ],
};

pub(crate) fn is_php(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| ext == "php")
}

pub(crate) const CONFIG_NAMES: [&str; 8] = [
    "mago.toml",
    "mago.yaml",
    "mago.yml",
    "mago.json",
    "mago.dist.toml",
    "mago.dist.yaml",
    "mago.dist.yml",
    "mago.dist.json",
];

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
        let (major, minor) = oldest_allowed(manifest.pointer("/require/php")?.as_str()?)?;
        Some(format!("{major}.{minor}"))
    });
    unread.map_or(Ok(version), |path| {
        Err(super::project_formatter::unread_config(&path))
    })
}

pub(super) fn project_version(
    dir: &Path,
    fallback: Option<&str>,
) -> Result<Option<String>, LeftAlone> {
    let configured = std::env::var_os("MAGO_PHP_VERSION").is_some()
        || dir.ancestors().any(|dir| {
            CONFIG_NAMES
                .iter()
                .any(|name| rasp_write::is_there(&dir.join(name)))
        });
    if configured {
        return Ok(None);
    }
    Ok(project_php(dir)?.or_else(|| fallback.map(str::to_owned)))
}

fn version_args(dir: &Path, fallback: Option<&str>) -> Vec<String> {
    let version = project_version(dir, fallback).unwrap_or_else(|_| fallback.map(str::to_owned));
    version.map_or_default(|version| {
        vec![
            format!("--php-version={version}"),
            "--allow-unsupported-php-version".to_owned(),
        ]
    })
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
    nearest(&CONFIG_NAMES)
        .or_else(|| nearest(&["composer.json"]))
        .unwrap_or(root)
        .to_path_buf()
}

pub(crate) fn format_identity(files: &[PathBuf]) -> String {
    super::project_formatter::identity(files, |path| {
        format!("{:?}", super::other_setups::php_by_mago(path))
    })
}

#[cfg(feature = "php")]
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

#[derive(Deserialize)]
struct Report {
    issues: Vec<Issue>,
}

#[derive(Deserialize)]
struct Issue {
    level: String,
    code: String,
    message: String,
    annotations: Vec<Annotation>,
    #[serde(default)]
    edits: Vec<(EditedFile, Vec<Edit>)>,
}

impl Issue {
    fn needs_newer_php(&self) -> bool {
        self.code == "semantics" && self.message.contains("available in PHP")
    }
}

#[derive(Deserialize)]
struct Annotation {
    kind: String,
    span: Span,
}

#[derive(Deserialize)]
struct Span {
    file_id: FileId,
    start: Position,
    end: Position,
}

#[derive(Deserialize)]
struct FileId {
    path: PathBuf,
}

#[derive(Deserialize)]
struct Position {
    line: usize,
    column: usize,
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

#[derive(Deserialize)]
struct Rule {
    code: String,
}

const SAFE_FIXES: [&str; 20] = [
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

fn fixed_rules(dir: &Path, version: &[String]) -> Result<Vec<String>> {
    let mut args = version.to_vec();
    args.extend(["lint", "--list-rules", "--json"].map(str::to_owned));
    let output = run_tool(
        &MAGO,
        &args,
        None,
        Some(dir),
        crate::child::Limits::per_file(1),
    )?;
    let Ok(rules) = serde_json::from_slice::<Vec<Rule>>(&output.stdout) else {
        bail!("mago lint --list-rules failed: {}", super::reason(&output));
    };
    Ok(rules
        .into_iter()
        .map(|rule| rule.code)
        .filter(|code| SAFE_FIXES.contains(&code.as_str()))
        .collect())
}

fn run_mago(
    mut args: Vec<String>,
    settings: &[(&str, &Path)],
    names: &[String],
    dir: &Path,
    limits: crate::child::Limits,
) -> Result<Output> {
    args.extend(names.iter().map(|name| super::argument(name)));
    if dir.to_str().is_some() {
        return super::run_tool_with(&MAGO, &args, settings, None, Some(dir), limits);
    }
    let copy = crate::child::private_temp_folder()?;
    let copied = std::fs::canonicalize(copy.path())?;
    for name in names
        .iter()
        .map(String::as_str)
        .chain(CONFIG_NAMES)
        .chain(["composer.json"])
    {
        let source = dir.join(name);
        if source.is_file() {
            let target = copied.join(name);
            std::fs::create_dir_all(target.parent().unwrap_or(&copied))?;
            _ = rasp_write::once_let_go(&source, || std::fs::copy(&source, &target))?;
        }
    }
    let mut output = super::run_tool_with(&MAGO, &args, settings, None, Some(&copied), limits)?;
    output.stdout = String::from_utf8_lossy(&output.stdout)
        .replace(&format!("{}/", copied.display()), "")
        .into_bytes();
    Ok(output)
}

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
    let version = version_args(&std::path::absolute(dir)?, Some(OLDEST_PHP));
    let rules = fixed_rules(dir, &version)?;
    if rules.is_empty() {
        return Ok(());
    }
    for chunk in files.chunks(256) {
        super::fix_or_split(
            chunk,
            &|file| crate::engine::relative(root, file),
            &|files, fixed| fix_files(dir, &version, &rules, files, fixed),
            fixed,
        );
    }
    Ok(())
}

fn fix_files(
    dir: &Path,
    version: &[String],
    rules: &[String],
    files: &[PathBuf],
    fixed: &mut Fixed,
) -> Result<()> {
    let mut args = version.to_vec();
    args.extend([
        "lint".to_owned(),
        "--reporting-format".to_owned(),
        "json".to_owned(),
        "--only".to_owned(),
        rules.join(","),
    ]);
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
    let limits = crate::child::Limits::per_file(files.len());
    let output = run_mago(args, &[], &names, dir, limits)?;
    if output.status.success() && output.stdout.trim_ascii().is_empty() {
        return Ok(());
    }
    let Ok(offered) = serde_json::from_slice(&output.stdout) else {
        bail!("mago lint failed: {}", super::reason(&output));
    };
    let offers = corrected(dir, offered, texts);
    let broken = unparsed(&offers)?;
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

fn unparsed(offers: &[Corrected]) -> Result<BTreeSet<usize>> {
    if offers.is_empty() {
        return Ok(BTreeSet::new());
    }
    let dir = crate::crash::folder()?;
    for (index, fix) in offers.iter().enumerate() {
        std::fs::write(dir.path().join(format!("{index}.php")), &fix.after)?;
    }
    let args = ["lint", "--semantics", "--reporting-format", "json", "."].map(str::to_owned);
    let limits = crate::child::Limits::per_file(offers.len());
    let output = run_tool(&MAGO, &args, None, Some(dir.path()), limits)?;
    if output.status.success() && output.stdout.trim_ascii().is_empty() {
        return Ok(BTreeSet::new());
    }
    let Ok(report) = serde_json::from_slice::<Report>(&output.stdout) else {
        bail!("mago lint failed: {}", super::reason(&output));
    };
    Ok(report
        .issues
        .iter()
        .filter(|issue| UNREADABLE.contains(&issue.code.as_str()))
        .flat_map(|issue| &issue.annotations)
        .filter_map(|found| found.span.file_id.path.file_stem()?.to_str()?.parse().ok())
        .collect())
}

const UNREADABLE: [&str; 2] = ["parse", "syntax"];

#[derive(Deserialize)]
struct Offered {
    issues: Vec<OfferedFix>,
}

#[derive(Deserialize)]
struct OfferedFix {
    #[serde(default)]
    code: String,
    #[serde(default)]
    annotations: Vec<Annotation>,
    #[serde(default)]
    edits: Vec<(EditedFile, Vec<Edit>)>,
}

#[derive(Deserialize)]
struct EditedFile {
    path: PathBuf,
    size: usize,
}

#[derive(Deserialize)]
struct Edit {
    range: std::ops::Range<usize>,
    new_text: Vec<u8>,
    safety: String,
}

const fn collide(one: &std::ops::Range<usize>, other: &std::ops::Range<usize>) -> bool {
    let overlap = one.start < other.end && other.start < one.end;
    let same_place = one.start == other.start && one.end == one.start && other.end == other.start;
    overlap || same_place
}

fn accept((problems, chosen): &mut (usize, Vec<Edit>), text: &[u8], offered: Vec<Edit>) {
    let free = |(index, edit): (usize, &Edit)| {
        edit.safety == "safe"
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
        _ => true,
    };
    is_sound && (!holds_comment(removed) || holds_comment(&edit.new_text))
}

#[derive(Default)]
struct Oldest(HashMap<PathBuf, Option<(u32, u32)>>);

impl Oldest {
    fn reads(&mut self, rule: &str, folder: &Path) -> bool {
        let version = self.0.entry(folder.to_path_buf()).or_insert_with(|| {
            project_php(folder).map_or(Some((0, 0)), |version| oldest_allowed(&version?))
        });
        version.is_none_or(|version| version >= first_php_that_reads(rule))
    }

    fn allows(
        &mut self,
        rule: &str,
        path: &Path,
        text: &[u8],
        (source, edits): (&EditedFile, &[Edit]),
    ) -> bool {
        let mut edits = edits.iter();
        text.len() == source.size
            && path.parent().is_some_and(|folder| self.reads(rule, folder))
            && edits.all(|edit| keeps_the_rest(rule, path, text, edit))
    }
}

fn unread<'a>(
    dir: &Path,
    issues: impl Iterator<Item = (&'a String, &'a Vec<Annotation>)>,
) -> BTreeSet<PathBuf> {
    issues
        .filter(|(code, _)| UNREADABLE.contains(&code.as_str()))
        .flat_map(|(_, annotations)| annotations)
        .filter_map(|found| std::fs::canonicalize(dir.join(&found.span.file_id.path)).ok())
        .collect()
}

struct Repairs<'a> {
    dir: &'a Path,
    unread: BTreeSet<PathBuf>,
    oldest: Oldest,
    texts: HashMap<PathBuf, Option<(PathBuf, Vec<u8>)>>,
}

impl Repairs<'_> {
    fn take(&mut self, issue: &Issue) -> bool {
        let Self {
            dir,
            unread,
            oldest,
            texts,
        } = self;
        issue.edits.iter().any(|(source, edits)| {
            let known = texts.entry(source.path.clone()).or_insert_with(|| {
                let path = std::fs::canonicalize(dir.join(&source.path)).ok()?;
                let text = rasp_write::own_file(&path)?;
                Some((path, text)).filter(|(path, _)| !unread.contains(path))
            });
            !edits.is_empty()
                && edits.iter().all(|edit| edit.safety == "safe")
                && known.as_ref().is_some_and(|(path, text)| {
                    oldest.allows(&issue.code, path, text, (source, edits))
                })
        })
    }
}

fn corrected(dir: &Path, offered: Offered, texts: Texts) -> Vec<Corrected> {
    let issues = offered.issues.iter();
    let unparsed = unread(dir, issues.map(|issue| (&issue.code, &issue.annotations)));
    let mut chosen: HashMap<PathBuf, (usize, Vec<Edit>)> = HashMap::new();
    let mut oldest = Oldest::default();
    let edits = offered.issues.into_iter().flat_map(|issue| {
        let code = issue.code;
        let named = move |(source, edits)| (code.clone(), source, edits);
        issue.edits.into_iter().map(named)
    });
    for (code, source, edits) in edits {
        let Ok(path) = std::fs::canonicalize(dir.join(&source.path)) else {
            continue;
        };
        if let Some((_, text)) = texts.get(&path).filter(|_| !unparsed.contains(&path))
            && oldest.allows(&code, &path, text, (&source, &edits))
        {
            accept(chosen.entry(path).or_default(), text, edits);
        }
    }
    texts
        .into_iter()
        .filter_map(|(found, (path, before))| {
            let (problems, mut edits) = chosen.remove(&found)?;
            edits.sort_by_key(|edit| std::cmp::Reverse((edit.range.start, edit.range.end)));
            let mut after = before.clone();
            for edit in edits {
                drop(after.splice(edit.range, edit.new_text));
            }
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
    let mut linted = super::gather(MAGO.name, runs)?;
    let stopped: BTreeSet<String> = linted
        .found
        .iter()
        .filter(|found| stops_at_a_nul(root, found))
        .map(|found| found.path.to_string())
        .collect();
    for path in stopped {
        let reason = crate::engine::HAS_A_NUL;
        crate::skipped::unchecked(&root.join(&path), &format!("it {reason}"));
        linted.skipped.push(Skipped::new(&path, reason));
    }
    Ok(linted)
}

fn stops_at_a_nul(root: &Path, found: &Found) -> bool {
    let is_unread = |code| UNREADABLE.contains(&code);
    let byte = |text: Vec<u8>| {
        let line = text
            .split(|byte| *byte == b'\n')
            .nth(found.line.checked_sub(1)?)?;
        line.get(found.column.checked_sub(1)?).copied()
    };
    found.rule.strip_prefix("mago/").is_some_and(is_unread)
        && rasp_write::read(&root.join(&found.path)).is_ok_and(|text| byte(text) == Some(0))
}

fn lint_folder(root: &Path, dir: &Path, files: &[PathBuf]) -> Result<Linted> {
    let names = files
        .iter()
        .map(|file| crate::engine::relative(dir, file))
        .collect();
    let folder = std::path::absolute(dir)?;
    let version = version_args(&folder, None);
    let to_fix = version_args(&folder, Some(OLDEST_PHP));
    let rules = std::sync::OnceLock::new();
    let is_repaired = |rule: &str| {
        let listed = || fixed_rules(dir, &to_fix).unwrap_or_default();
        SAFE_FIXES.contains(&rule)
            && (version == to_fix || rules.get_or_init(listed).iter().any(|known| known == rule))
    };
    let chunks = batches::within_args(names, MOST_LINTED);
    let left_out = std::sync::Mutex::new(Vec::new());
    let mut linted = super::lint_chunks(MAGO.name, 1, chunks, |names| {
        let found = check((root, dir), &version, names, &is_repaired)?;
        if found.is_none()
            && let Ok(mut left_out) = left_out.lock()
        {
            left_out.extend(names.iter().map(|name| {
                let path = crate::engine::relative(root, &dir.join(name));
                Skipped::by_design(&path, "left out by mago.toml")
            }));
        }
        Ok(found.unwrap_or_default())
    })?;
    linted.skipped = left_out.into_inner().unwrap_or_default();
    let paths = linted.failed.iter_mut().map(|failed| &mut failed.path);
    for path in paths.chain(&mut linted.unlinted) {
        *path = crate::engine::relative(root, &dir.join(&*path));
    }
    Ok(linted)
}

const NOTHING_TO_LINT: &str = "No files found to lint";

fn check(
    (root, dir): (&Path, &Path),
    version: &[String],
    names: &[String],
    is_repaired: &dyn Fn(&str) -> bool,
) -> Result<Option<Vec<Found>>> {
    let mut args = version.to_vec();
    args.extend(["lint", "--reporting-format", "json"].map(str::to_owned));
    let limits = crate::child::Limits::per_batch(names.len());
    let settings = [("MAGO_LOG", Path::new("info"))];
    let output = run_mago(args, &settings, names, dir, limits)?;
    if output.status.code().is_none() {
        return Err(Crashed(super::reason(&output)).into());
    }
    let is_silent = output.status.success() && output.stdout.trim_ascii().is_empty();
    if is_silent && String::from_utf8_lossy(&output.stderr).contains(NOTHING_TO_LINT) {
        return Ok(None);
    }
    let report: Report = super::report("mago lint", &output)?;
    let mut found = Vec::new();
    let issues = report.issues.iter();
    let mut repairs = Repairs {
        dir,
        unread: unread(dir, issues.map(|issue| (&issue.code, &issue.annotations))),
        oldest: Oldest::default(),
        texts: HashMap::new(),
    };
    for issue in report.issues {
        if !version.is_empty() && issue.needs_newer_php() {
            continue;
        }
        let Some(annotation) = issue
            .annotations
            .iter()
            .find(|a| a.kind == "Primary")
            .or_else(|| issue.annotations.first())
        else {
            continue;
        };
        let span = &annotation.span;
        let has_fix = !issue.edits.is_empty() && is_repaired(&issue.code) && repairs.take(&issue);
        found.push(Found {
            rule: format!("mago/{}", issue.code).into(),
            severity: if matches!(issue.level.as_str(), "Error" | "Warning") {
                Severity::Error
            } else {
                Severity::Warn
            },
            path: crate::engine::relative(
                root,
                &crate::engine::without_parents(&dir.join(&span.file_id.path))
                    .components()
                    .collect::<PathBuf>(),
            )
            .into(),
            line: span.start.line,
            column: span.start.column,
            end_line: span.end.line,
            end_column: span.end.column,
            has_fix,
            message: issue.message.into(),
            fixes: Vec::new(),
        });
    }
    Ok(Some(found))
}

#[cfg(test)]
mod tests {
    use super::{Edit, accept, oldest_allowed};

    fn fix(start: usize, end: usize) -> Edit {
        Edit {
            range: start..end,
            new_text: b"x".to_vec(),
            safety: "safe".to_owned(),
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
                safety: "potentiallyunsafe".to_owned(),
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
