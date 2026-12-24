use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Context as _, Result, bail};
use regex::Regex;
use serde::Deserialize;

use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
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

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let scripts: Vec<PathBuf> = files
        .iter()
        .filter(|file| {
            !std::fs::read(file).is_ok_and(|text| is_shader(&String::from_utf8_lossy(&text)))
        })
        .cloned()
        .collect();
    let mut linted = Linted::from(Vec::new());
    for batch in scripts.chunks(256) {
        let mut part =
            super::lint_batches(SHELLCHECK.name, root, batch, |rels| check(root, rels, true))?;
        if !part.failed.is_empty() {
            check_around_stopped(root, batch, &mut part);
        }
        linted.found.extend(part.found);
        linted.failed.extend(part.failed);
    }
    Ok(linted)
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static SOURCES: LazyLock<Regex> = LazyLock::new(|| {
    let after = r"^|[;&|(){}!`]|\b(?:then|do|else|elif|if|while|until|time|builtin|command)\s";
    let pattern = format!(r"(?:{after})\s*(?:\w+=\S*\s+)*(?:\.|source)\s+(.+)");
    Regex::new(&pattern).expect("valid source command pattern")
});

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
static DECLARES_SOURCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*#\s*shellcheck\s.*\bsource=(.+)").expect("valid source directive pattern")
});

fn sourced_lines(text: &str) -> Vec<(usize, String)> {
    let mut declared = String::new();
    let mut found = Vec::new();
    for (line, code) in (1..).zip(text.lines()) {
        let part = |pattern: &Regex| Some(pattern.captures(code)?.get(1)?.as_str().to_owned());
        if let Some(source) = part(&DECLARES_SOURCE) {
            declared = source;
        } else if let Some(source) = part(&SOURCES) {
            found.push((line, format!("{} {source}", std::mem::take(&mut declared))));
        }
    }
    found
}

fn in_name(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '.' | '-' | '_')
}

fn names(source: &str, script: &str) -> bool {
    let (folder, name) = script.rsplit_once('/').unwrap_or(("", script));
    source.match_indices(name).any(|(at, _)| {
        let (before, rest) = source.split_at(at);
        let whole = rest
            .strip_prefix(name)
            .is_some_and(|after| !after.starts_with(in_name));
        whole
            && before.strip_suffix('/').map_or_else(
                || !before.ends_with(in_name),
                |before| may_be_folder(before, folder),
            )
    })
}

fn may_be_folder(source: &str, folder: &str) -> bool {
    let last = source.rsplit(|c| !in_name(c)).next().unwrap_or_default();
    let variable = source
        .strip_suffix(last)
        .is_some_and(|before| before.ends_with('$'));
    matches!(last, "" | "." | "..") || variable || folder.is_empty() || folder.ends_with(last)
}

fn check_around_stopped(root: &Path, batch: &[PathBuf], linted: &mut Linted) {
    let rels: Vec<String> = batch
        .iter()
        .map(|script| crate::engine::relative(root, script))
        .collect();
    let others: Vec<String> = rels
        .iter()
        .filter(|rel| linted.failed.iter().all(|failure| failure.path != **rel))
        .cloned()
        .collect();
    if !others.is_empty()
        && let Ok(found) = check(root, &others, true)
    {
        linted.found = found;
    }
    let mut light = others.clone();
    let mut left_out = Vec::new();
    for failure in &mut linted.failed {
        let Ok(found) = check(root, std::slice::from_ref(&failure.path), false) else {
            left_out.push(failure.path.clone());
            continue;
        };
        light.push(failure.path.clone());
        linted.found.extend(found);
        failure.reason = format!(
            "{} in its dataflow analysis, so {} were not fully checked",
            failure.reason,
            dataflow_rules()
        );
    }
    if !light.is_empty()
        && let Ok(found) = check(root, &light, false)
    {
        check_sources(root, &others, &left_out, found, linted);
    }
}

fn check_sources(
    root: &Path,
    others: &[String],
    left_out: &[String],
    mut followed: Vec<Found>,
    linted: &mut Linted,
) {
    let others: BTreeSet<&str> = others.iter().map(String::as_str).collect();
    let reaches_a_stopped_one = |found: &Found| {
        found.rule == NOT_FOLLOWED && left_out.iter().any(|script| names(&found.message, script))
    };
    followed.retain(|found| !reaches_a_stopped_one(found));
    let places: BTreeSet<_> = followed.iter().map(place).collect();
    let mut apart: BTreeSet<String> = linted
        .found
        .iter()
        .filter(|found| {
            found.rule == NOT_FOLLOWED
                && others.contains(found.path.as_str())
                && !places.contains(&place(found))
        })
        .map(|found| found.path.clone())
        .collect();
    let not_followed: BTreeSet<(&str, usize)> = followed
        .iter()
        .filter(|found| found.rule == NOT_FOLLOWED)
        .map(|found| (found.path.as_str(), found.line))
        .collect();
    let mut stopped: Vec<String> = linted.failed.iter().map(|f| f.path.clone()).collect();
    stopped.extend(apart.iter().cloned());
    let mut open: Vec<(&str, Vec<String>)> = others
        .iter()
        .filter(|script| !apart.contains(**script))
        .map(|script| {
            let text = std::fs::read(root.join(script)).unwrap_or_default();
            let lines = sourced_lines(&String::from_utf8_lossy(&text));
            let followed = lines
                .into_iter()
                .filter(|(line, _)| !not_followed.contains(&(*script, *line)));
            (*script, followed.map(|(_, source)| source).collect())
        })
        .collect();
    while let Some(script) = stopped.pop() {
        open.retain(|(user, sources)| {
            let uses = sources.iter().any(|source| names(source, &script));
            if uses {
                stopped.push((*user).to_owned());
                _ = apart.insert((*user).to_owned());
            }
            !uses
        });
    }
    linted.found.retain(|found| {
        others.contains(found.path.as_str())
            && needs_dataflow(found)
            && !apart.contains(&found.path)
    });
    followed.retain(|found| {
        !needs_dataflow(found)
            || !others.contains(found.path.as_str())
            || apart.contains(&found.path)
    });
    linted.found.append(&mut followed);
    linted
        .failed
        .extend(apart.into_iter().map(|path| FileFailure {
            tool: SHELLCHECK.name,
            path,
            reason: format!(
                "a script that it sources was stopped, so {} were not fully checked",
                dataflow_rules()
            ),
        }));
}

const NOT_FOLLOWED: &str = "shellcheck/SC1091";

const UNSURE_WITHOUT_DATAFLOW: [u32; 3] = [2064, 2086, 2223];

const SILENT_WITHOUT_DATAFLOW: [u32; 9] = [2071, 2218, 2248, 2317, 2318, 2319, 2320, 2324, 2329];

const OTHERWISE_SC2071: [u32; 3] = [2072, 2073, 2122];

fn dataflow_codes() -> BTreeSet<u32> {
    UNSURE_WITHOUT_DATAFLOW
        .into_iter()
        .chain(SILENT_WITHOUT_DATAFLOW)
        .collect()
}

fn needs_dataflow(found: &Found) -> bool {
    let code = found.rule.strip_prefix("shellcheck/SC");
    code.and_then(|code| code.parse().ok())
        .is_some_and(|code| OTHERWISE_SC2071.contains(&code) || dataflow_codes().contains(&code))
}

fn place(found: &Found) -> (&str, &str, usize, usize, &str) {
    (
        &found.path,
        &found.rule,
        found.line,
        found.column,
        &found.message,
    )
}

fn dataflow_rules() -> String {
    dataflow_codes()
        .into_iter()
        .map(|code| format!("SC{code}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn check(root: &Path, rels: &[String], dataflow: bool) -> Result<Vec<Found>> {
    let mut args = vec!["--format=json1".to_owned()];
    if !dataflow {
        args.push("--extended-analysis=false".to_owned());
    }
    args.push("--".to_owned());
    args.extend_from_slice(rels);
    let output = run_tool(
        &SHELLCHECK,
        &args,
        None,
        Some(root),
        crate::child::Limits::per_file(rels.len()),
    )?;
    if output.status.code().is_none_or(|code| code > 1) {
        bail!("shellcheck failed: {}", super::reason(&output));
    }
    let report: Report =
        serde_json::from_slice(&output.stdout).context("shellcheck printed invalid JSON")?;
    let mut found = Vec::new();
    for comment in report.comments {
        if !dataflow && UNSURE_WITHOUT_DATAFLOW.contains(&comment.code) {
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
    use super::{is_shader, names, sourced_lines};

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

    #[test]
    fn only_a_source_command_reaches_another_script() {
        let reaches = |text: &str| {
            sourced_lines(text)
                .iter()
                .any(|(_, source)| names(source, "lib/set.sh"))
        };
        for text in [
            ". lib/set.sh",
            "\tsource \"$(dirname \"$0\")/set.sh\" quiet\r\n",
            "[ -f x ] && . './lib/set.sh'",
            "if . lib/set.sh; then :; fi",
            "case $1 in\n*) . lib/set.sh ;;\nesac",
            "( . lib/set.sh )",
            "QUIET=1 . lib/set.sh",
            "# shellcheck source=lib/set.sh\n\n. \"$1\"",
        ] {
            assert!(reaches(text), "{text:?}");
        }
        for text in [
            ". \"$LIB/set.sh\"",
            ". \"${HOME}/set.sh\"",
            ". ../lib/set.sh",
            ". './my lib/set.sh'",
            ". ./set.sh",
        ] {
            assert!(reaches(text), "{text:?}");
        }
        assert!(names("lib/set.sh", "set.sh"));
        for text in [
            "",
            ". other/set.sh",
            "find . -name set.sh",
            "./lib/set.sh",
            ". lib/reset.sh",
            ". lib/set.sh.bak",
            "# shellcheck source=lib/set.sh\necho x",
            "echo source lib/set.sh",
        ] {
            assert!(!reaches(text), "{text:?}");
        }
    }
}
