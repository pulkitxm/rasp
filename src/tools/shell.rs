use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use serde::Deserialize;

use super::batches::{self, Formatted, Results, Source};
use super::lint_cache::Linted;
use super::managed::{Archive, Asset, Tool};
use super::mirror::{Mirror, Probe};
use super::shell_groups::Scripts;
use super::{Crashed, Found, run_tool};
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

const MOST_SCRIPTS: usize = 64;

pub(crate) fn format_all(files: &[Source<'_>], options: &ShellFormat) -> Results<Formatted> {
    batches::format(
        files,
        batches::share(files.len(), MOST_SCRIPTS),
        &|files| format_together(files, options),
        &|path, text| format(path, text, options).map(Formatted::from),
    )
}

fn format_together(
    files: &[Source<'_>],
    options: &ShellFormat,
) -> Result<Option<Results<Formatted>>> {
    let scripts: Vec<Source<'_>> = files
        .iter()
        .copied()
        .filter(|(_, text)| !is_shader(text))
        .collect();
    if scripts.is_empty() {
        return Ok(Some(
            files
                .iter()
                .map(|(_, text)| Ok((*text).to_owned().into()))
                .collect(),
        ));
    }
    if scripts.iter().any(|(path, _)| path.to_str().is_none()) {
        return Ok(None);
    }
    let mirror = Mirror::new(&scripts)?;
    mirror.editorconfigs(&scripts)?;
    let names: Vec<String> = mirror
        .relative
        .iter()
        .map(|name| Path::new(".").join(name).to_string_lossy().into_owned())
        .collect();
    let mut args = shfmt_args(options);
    args.extend([
        "--apply-ignore".to_owned(),
        "-l".to_owned(),
        "-w".to_owned(),
    ]);
    args.extend(names.iter().cloned().cycle().take(names.len() * 2));
    let probe = Probe::new(
        mirror.root(),
        "rasp-probe.sh",
        "if  true\nthen echo a\nfi\n",
    )?;
    args.push(probe.path.display().to_string());
    let limits = crate::child::Limits::per_batch(scripts.len());
    let output = run_tool(&SHFMT, &args, None, Some(&mirror.cwd()), limits)?;
    if !probe.was_formatted() {
        return Ok(None);
    }
    let failed = failures(&String::from_utf8_lossy(&output.stderr), &names);
    let Some(mut failed) = failed.filter(|failed| output.status.success() == failed.is_empty())
    else {
        return Ok(None);
    };
    let listing = String::from_utf8_lossy(&output.stdout);
    let known: HashSet<&str> = names.iter().map(String::as_str).collect();
    let mut listed: HashMap<&str, usize> = HashMap::new();
    for name in listing.lines().filter(|name| known.contains(name)) {
        *listed.entry(name).or_default() += 1;
    }
    if failed.keys().any(|name| listed.contains_key(name.as_str())) {
        return Ok(None);
    }
    let mut formatted =
        scripts
            .iter()
            .zip(&names)
            .zip(&mirror.targets)
            .map(|(((path, text), name), target)| {
                failed.remove(name).map_or_else(
                    || {
                        let changes = listed.get(name.as_str()).copied().unwrap_or(0);
                        let formatted = mirror.read(target)?;
                        let is_same = formatted == *text;
                        if is_same && changes > 0 {
                            return format(path, text, options).map(Formatted::from);
                        }
                        Ok(Formatted {
                            settled: changes == usize::from(!is_same)
                                && text.ends_with('\n') == formatted.ends_with('\n'),
                            passes: changes.max(1),
                            text: formatted,
                        })
                    },
                    |place| {
                        let told = format!("{}:{place}", path.display());
                        Err(anyhow!("{}", super::message::message(&told)))
                    },
                )
            });
    Ok(files
        .iter()
        .map(|(_, text)| {
            if is_shader(text) {
                Some(Ok((*text).to_owned().into()))
            } else {
                formatted.next()
            }
        })
        .collect())
}

fn failures(stderr: &str, names: &[String]) -> Option<HashMap<String, String>> {
    let names: HashSet<&str> = names.iter().map(String::as_str).collect();
    let mut failed: HashMap<String, String> = HashMap::new();
    for line in stderr.lines().filter(|line| !line.trim().is_empty()) {
        let mut known = line
            .match_indices(':')
            .map(|(at, _)| line.split_at(at))
            .filter(|(name, _)| names.contains(name));
        let (name, place) = known.next().filter(|_| known.next().is_none())?;
        let place = place.strip_prefix(':')?;
        if !place.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        let told = failed.entry(name.to_owned()).or_default();
        if !told.lines().any(|line| line == place) {
            told.push_str(place);
            told.push('\n');
        }
    }
    Some(failed)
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
    let names: Vec<String> = files
        .iter()
        .filter(|file| {
            !std::fs::read(file).is_ok_and(|text| is_shader(&String::from_utf8_lossy(&text)))
        })
        .map(|file| crate::engine::relative(root, file))
        .collect();
    let known: HashSet<String> = names.iter().cloned().collect();
    let mut scripts = Scripts::read(root, names);
    let cores = super::cores();
    let groups = scripts.groups(cores);
    let mut linted = super::lint_chunks(SHELLCHECK.name, cores, groups, |rels| {
        check_with_sourced(root, &scripts, rels)
    })?;
    let mut elsewhere = HashSet::new();
    linted.found.retain(|found| {
        known.contains(&found.path)
            || elsewhere.insert((
                found.path.clone(),
                found.rule.clone(),
                found.line,
                found.column,
                found.message.clone(),
            ))
    });
    Ok(linted)
}

fn check_with_sourced(root: &Path, scripts: &Scripts, rels: &[String]) -> Result<Vec<Found>> {
    let mut sourced: BTreeSet<String> = scripts.sourced_by(rels).into_iter().collect();
    let mut found = loop {
        let all: Vec<String> = rels.iter().chain(&sourced).cloned().collect();
        let found = match check(root, &all) {
            Err(_) if rels.len() == 1 && !sourced.is_empty() => check(root, rels)?,
            checked => checked?,
        };
        let missed: BTreeSet<String> = found
            .iter()
            .filter_map(|found| scripts.named(not_followed(&found.message)?))
            .filter(|name| !sourced.contains(*name) && !rels.contains(name))
            .cloned()
            .collect();
        let bytes: usize = all.iter().chain(&missed).map(|name| name.len() + 1).sum();
        if missed.is_empty() {
            break found;
        }
        if bytes > batches::ARGS_BYTES {
            if rels.len() == 1 {
                break found;
            }
            let (first, last) = rels.split_at(rels.len().div_ceil(2));
            let mut found = check_with_sourced(root, scripts, first)?;
            found.extend(check_with_sourced(root, scripts, last)?);
            return Ok(found);
        }
        sourced.extend(missed);
    };
    found.retain(|found| !sourced.contains(&found.path));
    Ok(found)
}

fn not_followed(message: &str) -> Option<&str> {
    let (path, _) = message
        .strip_prefix("Not following: ")?
        .split_once(" was not specified as input")?;
    Some(path)
}

fn check(root: &Path, rels: &[String]) -> Result<Vec<Found>> {
    let mut args = vec!["--format=json1".to_owned(), "--".to_owned()];
    args.extend_from_slice(rels);
    let output = run_tool(
        &SHELLCHECK,
        &args,
        None,
        Some(root),
        crate::child::Limits::per_file(rels.len()),
    )?;
    if output.status.code().is_none() {
        return Err(Crashed(super::reason(&output)).into());
    }
    if output.status.code().is_some_and(|code| code > 1) {
        bail!("shellcheck failed: {}", super::reason(&output));
    }
    let report: Report =
        serde_json::from_slice(&output.stdout).context("shellcheck printed invalid JSON")?;
    let mut found = Vec::new();
    for comment in report.comments {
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
