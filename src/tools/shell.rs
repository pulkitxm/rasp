use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;

use super::lint_cache::{Dependency, Linted};
use super::managed::{Archive, Asset, Tool};
use super::shell_sources::{self, Sources};
use super::step_sources::{Links, may_read_others};
use super::{FileFailure, Found, run_tool};
#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one shfmt flag read from rasp.toml"
)]
pub(crate) struct ShellFormat {
    indent: Option<u32>,
    #[serde(default)]
    binary_next_line: bool,
    #[serde(default)]
    switch_case_indent: bool,
    #[serde(default)]
    space_redirects: bool,
    #[serde(default)]
    keep_padding: bool,
    #[serde(default)]
    func_next_line: bool,
    #[serde(default)]
    simplify: bool,
    #[serde(default)]
    minify: bool,
    language_dialect: Option<Dialect>,
}

#[derive(Debug, Clone, Copy, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Dialect {
    Auto,
    Bash,
    Posix,
    Mksh,
    Bats,
    Zsh,
}

impl Dialect {
    const fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Bash => "bash",
            Self::Posix => "posix",
            Self::Mksh => "mksh",
            Self::Bats => "bats",
            Self::Zsh => "zsh",
        }
    }
}
use crate::diagnostic::{Fix, Severity};

pub(crate) static SHFMT: Tool = Tool {
    name: "shfmt",
    version: "3.15.0",
    env: "RASP_SHFMT",
    assets: &[
        Asset {
            target: "linux-x86_64",
            url: "https://github.com/mvdan/sh/releases/download/v3.15.0/shfmt_v3.15.0_linux_amd64",
            sha256: "f2492d84c0608cccadabf7b1f94f0b669352f17c5d19ecac5f1418b6835f5e41",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "linux-aarch64",
            url: "https://github.com/mvdan/sh/releases/download/v3.15.0/shfmt_v3.15.0_linux_arm64",
            sha256: "80d76b688845a088c186a33842ab92678de473535e8c4a52a8777d0c69bd435a",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://github.com/mvdan/sh/releases/download/v3.15.0/shfmt_v3.15.0_darwin_amd64",
            sha256: "443074cbeda9421d3733e33f2600f918f92a0e3386dfd012379a7c933f06e89d",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://github.com/mvdan/sh/releases/download/v3.15.0/shfmt_v3.15.0_darwin_arm64",
            sha256: "f47c095e05b61181986ae2043ff5025b6b7232ac194a75f519ab3f8e364653a9",
            archive: Archive::Raw,
            member: "",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://github.com/mvdan/sh/releases/download/v3.15.0/shfmt_v3.15.0_windows_amd64.exe",
            sha256: "78a8d36b2e43fb791f47e34a8185f0252da0111dba89f86bc66482d0815859a5",
            archive: Archive::Raw,
            member: "",
        },
    ],
};

pub(crate) static SHELLCHECK: Tool = Tool {
    name: "shellcheck",
    version: "0.12.0",
    env: "RASP_SHELLCHECK",
    assets: &[
        Asset {
            target: "linux-x86_64",
            url: "https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.linux.x86_64.tar.gz",
            sha256: "11b3672390576d2dc9d7172d52d51a90f917100b07e0f840a1a96bcc6bc9294e",
            archive: Archive::TarGz,
            member: "shellcheck-v0.12.0/shellcheck",
        },
        Asset {
            target: "linux-aarch64",
            url: "https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.linux.aarch64.tar.gz",
            sha256: "67c620344c90f87fe229844d537bc45499c9e6bb93efeb136d0ccf05b6f51aed",
            archive: Archive::TarGz,
            member: "shellcheck-v0.12.0/shellcheck",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.darwin.x86_64.tar.gz",
            sha256: "5d7d970bb3b1f4bbc085bb832931732628969873df9e13678cd0204ab540fc65",
            archive: Archive::TarGz,
            member: "shellcheck-v0.12.0/shellcheck",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.darwin.aarch64.tar.gz",
            sha256: "c014f7e5f766d68c9ce6f2cd322f8c2b7e531dc7ad7f008b30ec76b6d606a307",
            archive: Archive::TarGz,
            member: "shellcheck-v0.12.0/shellcheck",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.zip",
            sha256: "42c9b96f4fe8a066c2895af28eb6ddfc95cc90ec17d0b7ddb8ced40237418507",
            archive: Archive::Zip,
            member: "shellcheck.exe",
        },
    ],
};

pub(crate) fn is_shell(name: &str) -> bool {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    matches!(ext, "sh" | "bash" | "ksh" | "mksh" | "bats")
}

fn is_shader(text: &str) -> bool {
    if text.starts_with("#!") {
        return false;
    }
    let start = text.trim_start();
    start.starts_with("//")
        || start.starts_with("/*")
        || text
            .lines()
            .take_while(|line| !line.contains("<<"))
            .any(|line| {
                [
                    "#include <",
                    "#include \"",
                    "#define ",
                    "#ifdef ",
                    "#ifndef ",
                ]
                .iter()
                .any(|directive| line.starts_with(directive))
            })
}

fn shfmt_args(options: &ShellFormat) -> Vec<String> {
    let flags = [
        (options.binary_next_line, "-bn"),
        (options.switch_case_indent, "-ci"),
        (options.space_redirects, "-sr"),
        (options.keep_padding, "-kp"),
        (options.func_next_line, "-fn"),
        (options.simplify, "-s"),
        (options.minify, "-mn"),
    ];
    let mut args: Vec<String> = options
        .indent
        .map(|width| format!("-i={width}"))
        .into_iter()
        .collect();
    args.extend(
        flags
            .into_iter()
            .filter(|(on, _)| *on)
            .map(|(_, flag)| flag.to_owned()),
    );
    if let Some(dialect) = options.language_dialect {
        args.push(format!("-ln={}", dialect.name()));
    }
    args
}

pub(crate) fn format(path: &Path, text: &str, options: &ShellFormat) -> Result<String> {
    if is_shader(text) {
        return Ok(text.to_owned());
    }
    let formatted = run_shfmt(path, text, options, true)?;
    if !formatted.is_empty() || text.trim().is_empty() {
        return Ok(formatted);
    }
    match run_shfmt(path, text, options, false) {
        Ok(again) if again.is_empty() => Ok(formatted),
        Err(error) if !is_syntax_error(path, &error) => Err(error),
        _ => Ok(text.to_owned()),
    }
}

fn is_syntax_error(path: &Path, error: &anyhow::Error) -> bool {
    error
        .to_string()
        .strip_prefix(&format!("{}:", path.display()))
        .is_some_and(|place| place.starts_with(|c: char| c.is_ascii_digit()))
}

fn run_shfmt(path: &Path, text: &str, options: &ShellFormat, apply_ignore: bool) -> Result<String> {
    let mut args = shfmt_args(options);
    if apply_ignore {
        args.push("--apply-ignore".to_owned());
    }
    args.push(format!("--filename={}", path.display()));
    let output = run_tool(
        &SHFMT,
        &args,
        Some(text),
        path.parent(),
        crate::child::Limits::per_file(1),
    )?;
    if !output.status.success() {
        bail!("{}", super::reason(&output));
    }
    Ok(String::from_utf8(output.stdout)?)
}

#[derive(Debug, Deserialize)]
struct Report {
    comments: Vec<Comment>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Comment {
    file: String,
    line: usize,
    end_line: usize,
    column: usize,
    end_column: usize,
    level: String,
    code: u32,
    message: String,
    fix: Option<CommentFix>,
}

#[derive(Debug, Deserialize)]
struct CommentFix {
    replacements: Vec<Replacement>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Replacement {
    line: usize,
    column: usize,
    end_line: usize,
    end_column: usize,
    #[serde(rename = "replacement")]
    text: String,
}

fn offset(text: &str, line: usize, column: usize) -> usize {
    let start = text
        .split_inclusive('\n')
        .take(line.saturating_sub(1))
        .map(str::len)
        .sum::<usize>();
    let rest = text.get(start..).unwrap_or("");
    start
        + rest
            .char_indices()
            .nth(column.saturating_sub(1))
            .map_or(rest.len(), |(at, _)| at)
}

fn keeps_meaning(code: u32, text: &str) -> bool {
    match code {
        2250 => true,
        2006 => !text.starts_with("`(") && !text.contains(['\\', '#']) && !text.contains("case"),
        _ => false,
    }
}

pub(super) fn scripts(files: &[PathBuf]) -> Vec<PathBuf> {
    files
        .iter()
        .filter(|file| {
            !std::fs::read(file).is_ok_and(|text| is_shader(&String::from_utf8_lossy(&text)))
        })
        .cloned()
        .collect()
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let rels: Vec<String> = scripts(files)
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    if !rels.is_empty() {
        drop(SHELLCHECK.binary()?);
    }
    let mut linted = Linted::default();
    let mut crashed = Vec::new();
    let mut ran = false;
    let links = Links::read(root, &rels);
    for (script, through) in links.through() {
        let through = through.map_or_else(
            || vec![Dependency::unknown()],
            |through| through.iter().cloned().map(Dependency::real).collect(),
        );
        drop(linted.deps.insert(script.to_owned(), through));
    }
    for (chunk, beside) in grouped(&links, &rels) {
        match check(root, chunk, &beside, Flow::Followed) {
            Ok(found) => {
                linted.found.extend(found);
                ran = true;
            }
            Err(error) => {
                let failed = lint_apart(root, chunk, &rels, error, &mut linted)?;
                ran |= failed.is_empty();
                crashed.extend(failed);
            }
        }
    }
    if !ran && let Some((_, error)) = crashed.pop() {
        return Err(error);
    }
    for (script, error) in crashed {
        let cause = Cause::from(&error);
        linted.failed.push(FileFailure {
            tool: SHELLCHECK.name,
            path: script.clone(),
            reason: cause.reason,
            stopped: cause.is_limit,
        });
    }
    let scripts: BTreeSet<String> = rels.into_iter().collect();
    let mut elsewhere = BTreeSet::new();
    linted.found.retain(|item| {
        scripts.contains(&item.path)
            || elsewhere.insert((
                item.path.clone(),
                item.rule.clone(),
                (item.line, item.column),
                item.message.clone(),
            ))
    });
    Ok(linted)
}

const TOGETHER: usize = 256;

const FEW: usize = 32;

const LONGEST: usize = if cfg!(windows) { 28_000 } else { 120_000 };

fn grouped<'a>(links: &Links<'_>, rels: &'a [String]) -> Vec<(&'a [String], BTreeSet<String>)> {
    if rels.len() <= TOGETHER {
        return rels
            .chunks(TOGETHER)
            .map(|all| (all, BTreeSet::new()))
            .collect();
    }
    let long = |names: &[String]| names.iter().map(|name| name.len() + 3).sum::<usize>();
    let mut groups = Vec::new();
    let mut queue: VecDeque<&[String]> = rels.chunks(TOGETHER).collect();
    while let Some(chunk) = queue.pop_front() {
        let beside = links.beside(chunk);
        let mut left = LONGEST.saturating_sub(long(chunk));
        if long(&beside) > left && chunk.len() > FEW {
            let (first, rest) = chunk.split_at(chunk.len().div_ceil(2));
            queue.push_front(rest);
            queue.push_front(first);
            continue;
        }
        let fits = |name: &String| {
            let rest = left.checked_sub(name.len() + 3);
            left = rest.unwrap_or(0);
            rest.is_some()
        };
        groups.push((chunk, beside.into_iter().take_while(fits).collect()));
    }
    groups
}

fn named_in(item: &Found) -> Option<String> {
    (item.rule == "shellcheck/SC1091")
        .then(|| shell_sources::not_followed(&item.message))
        .flatten()
}

#[derive(Clone)]
struct Cause {
    reason: String,
    lasting: bool,
    is_limit: bool,
}

impl From<&anyhow::Error> for Cause {
    fn from(error: &anyhow::Error) -> Self {
        let stopped = error.downcast_ref::<crate::child::Stopped>();
        Self {
            reason: stopped.map_or_else(|| format!("{error:#}"), ToString::to_string),
            lasting: stopped.is_some_and(|stopped| !stopped.ran_out_of_time()),
            is_limit: stopped.is_some(),
        }
    }
}

type Runs<'a> = Vec<(&'a String, Result<Vec<Found>>)>;

fn each<'a>(
    root: &Path,
    scripts: Vec<(&'a String, BTreeSet<String>)>,
    flow: Flow,
) -> Result<Runs<'a>> {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    super::run_bounded(scripts, cores.div_ceil(2), |(script, sources)| {
        let run = check(root, std::slice::from_ref(script), &sources, flow);
        (script, run)
    })
    .into_iter()
    .map(|run| run.map_err(|_| anyhow::anyhow!("{} panicked", SHELLCHECK.name)))
    .collect()
}

fn together<'a>(
    root: &Path,
    scripts: Vec<(&'a String, BTreeSet<String>)>,
    flow: Flow,
) -> Result<Runs<'a>> {
    let names: Vec<String> = scripts.iter().map(|(name, _)| (*name).clone()).collect();
    let sources = scripts.iter().flat_map(|(_, sources)| sources.clone());
    let Ok(found) = check(root, &names, &sources.collect(), flow) else {
        return each(root, scripts, flow);
    };
    let mut of: BTreeMap<String, Vec<Found>> = BTreeMap::new();
    for item in found {
        of.entry(item.path.clone()).or_default().push(item);
    }
    let mut runs: Vec<(&String, Vec<Found>)> = scripts
        .into_iter()
        .map(|(script, _)| (script, of.remove(script).unwrap_or_default()))
        .collect();
    if let Some((_, found)) = runs.first_mut() {
        found.extend(of.into_values().flatten());
    }
    Ok(runs
        .into_iter()
        .map(|(script, found)| (script, Ok(found)))
        .collect())
}

fn not_followed(root: &Path, script: &str) -> Result<Vec<String>> {
    let text = std::fs::read(root.join(script))?;
    let text = String::from_utf8_lossy(&text);
    if !may_read_others(&text) {
        return Ok(Vec::new());
    }
    let text = shell_sources::heard(&text);
    let output = super::run_tool_with(
        &SHELLCHECK,
        &[
            "--norc",
            "--include=SC1091",
            "--extended-analysis=false",
            "--format=json1",
            "-",
        ]
        .map(str::to_owned),
        &[("SHELLCHECK_OPTS", Path::new(""))],
        Some(&text),
        Some(root),
        crate::child::Limits::per_file(1),
    )?;
    let report: Report = serde_json::from_slice(&output.stdout)?;
    let notes = report.comments.iter();
    Ok(notes
        .filter_map(|note| shell_sources::not_followed(&note.message))
        .collect())
}

fn lint_apart<'a>(
    root: &Path,
    scripts: &'a [String],
    every: &[String],
    error: anyhow::Error,
    linted: &mut Linted,
) -> Result<Vec<(&'a String, anyhow::Error)>> {
    let alone = if let [script] = scripts {
        vec![(script, Err(error))]
    } else {
        let alone = scripts.iter().map(|script| (script, BTreeSet::new()));
        each(root, alone.collect(), Flow::Followed)?
    };
    if alone.iter().all(|(_, run)| {
        run.as_ref()
            .is_err_and(|error| !error.is::<crate::child::Stopped>())
    }) {
        let crashed = alone.into_iter();
        return Ok(crashed
            .filter_map(|(script, run)| Some((script, run.err()?)))
            .collect());
    }
    let runs = alone.iter().map(|(script, run)| {
        let found = run.as_ref().ok();
        let found = found.map(|found| found.iter().filter_map(named_in).collect());
        ((*script).clone(), found)
    });
    let ask = |script: &str| not_followed(root, script).unwrap_or_default();
    let mut sources = Sources::read(root, every, &runs.collect(), &ask);
    let mut causes: BTreeMap<&String, Cause> = BTreeMap::new();
    let mut settled = Vec::new();
    for (script, run) in alone {
        match run {
            Ok(found) => settled.push((script, sources.of(script), found)),
            Err(error) => drop(causes.insert(script, Cause::from(&error))),
        }
    }
    let heavy = causes.clone();
    let mut reading = Vec::new();
    for (script, reached, found) in settled {
        let blocked = heavy.iter().find(|(heavy, _)| reached.contains(**heavy));
        if let Some((heavy, cause)) = blocked {
            let reason = format!("it reads {heavy}, and {}", cause.reason);
            let cause = Cause {
                reason,
                ..cause.clone()
            };
            drop(causes.insert(script, cause));
        } else if reached.is_empty() {
            linted.found.extend(found);
        } else {
            reading.push((script, reached));
        }
    }
    if !reading.is_empty() {
        for (script, run) in together(root, reading, Flow::Followed)? {
            match run {
                Ok(found) => linted.found.extend(found),
                Err(error) => drop(causes.insert(script, Cause::from(&error))),
            }
        }
    }
    let left = causes.keys().map(|script| (*script, sources.of(script)));
    for (script, run) in together(root, left.collect(), Flow::Ignored)? {
        let Some(mut cause) = causes.remove(script) else {
            continue;
        };
        if let Ok(found) = run {
            linted.found.extend(
                found
                    .into_iter()
                    .filter(|item| !GUESSED.contains(&item.rule.as_str())),
            );
            cause.reason = format!(
                "{} while it followed the data flow, so only the rules that work without it ran; {LEFT_OUT} were left out",
                cause.reason
            );
            if cause.lasting {
                _ = linted.lasting.insert(script.clone());
            }
        }
        linted.failed.push(FileFailure {
            tool: SHELLCHECK.name,
            path: script.clone(),
            reason: cause.reason,
            stopped: cause.is_limit,
        });
    }
    Ok(Vec::new())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Flow {
    Followed,
    Ignored,
}

const GUESSED: [&str; 2] = ["shellcheck/SC2086", "shellcheck/SC2223"];

const LEFT_OUT: &str =
    "SC2071 between variables, SC2086, SC2218, SC2223, SC2248, SC2317 to SC2320, SC2324 and SC2329";

fn check(
    root: &Path,
    rels: &[String],
    sources: &BTreeSet<String>,
    flow: Flow,
) -> Result<Vec<Found>> {
    let mut args = vec!["--format=json1".to_owned()];
    if flow == Flow::Ignored {
        args.push("--extended-analysis=false".to_owned());
    }
    args.push("--".to_owned());
    args.extend_from_slice(rels);
    let beside: Vec<&String> = sources
        .iter()
        .filter(|source| !rels.contains(source))
        .collect();
    args.extend(beside.iter().copied().cloned());
    let output = run_tool(
        &SHELLCHECK,
        &args,
        None,
        Some(root),
        crate::child::Limits::per_file(rels.len() + beside.len()),
    )?;
    if output.status.code().is_none_or(|code| code > 1) {
        bail!("shellcheck failed: {}", super::reason(&output));
    }
    let report: Report =
        serde_json::from_slice(&output.stdout).context("shellcheck printed invalid JSON")?;
    let mut found = Vec::new();
    for comment in report.comments {
        if beside.contains(&&comment.file) {
            continue;
        }
        let severity = match comment.level.as_str() {
            "error" | "warning" => Severity::Error,
            _ => Severity::Warn,
        };
        let source = std::fs::read_to_string(root.join(&comment.file)).unwrap_or_default();
        let start = offset(&source, comment.line, comment.column);
        let end = offset(&source, comment.end_line, comment.end_column);
        let safe = source
            .get(start..end)
            .is_some_and(|text| keeps_meaning(comment.code, text));
        let edits = comment.fix.filter(|_| safe).map_or_else(Vec::new, |fix| {
            fix.replacements
                .into_iter()
                .map(|r| Fix {
                    start: offset(&source, r.line, r.column),
                    end: offset(&source, r.end_line, r.end_column),
                    replacement: r.text,
                })
                .collect()
        });
        found.push(Found {
            rule: format!("shellcheck/SC{}", comment.code),
            severity,
            path: comment.file,
            line: comment.line,
            column: comment.column,
            end_line: comment.end_line,
            end_column: comment.end_column,
            message: comment.message,
            fixes: edits,
        });
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::is_shader;

    #[test]
    fn shader_headers_are_told_from_scripts() {
        for text in [
            "#ifndef COMMON_SH\n#define COMMON_SH\n",
            "#include \"common.sh\"\n",
            "\nuniform vec4 u_params[2];\n#define u_time u_params[0].x\n",
            "/*\n * Shared.\n */\nuniform vec4 u_color;\n",
            "// Noise.\nuniform vec4 u_seed;\n",
        ] {
            assert!(is_shader(text), "{text:?}");
        }
        for text in [
            "",
            "#!/bin/sh\n#define A 1\n",
            "cat >a.c <<EOF\n#include <stdio.h>\nEOF\n",
            "# include the helpers\n. ./helpers.sh\n",
            "#include the helpers\n. ./helpers.sh\n",
            "/usr/bin/true\n",
        ] {
            assert!(!is_shader(text), "{text:?}");
        }
    }
}
