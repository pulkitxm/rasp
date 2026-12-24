use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context as _, Result, bail};
use etcetera::BaseStrategy as _;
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
        let runs = AtomicUsize::new(0);
        let mut part = super::lint_batches(SHELLCHECK.name, root, batch, |rels| {
            _ = runs.fetch_add(1, Ordering::Relaxed);
            check(root, rels, true)
        })?;
        if runs.into_inner() > 1 || !part.failed.is_empty() {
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
static HIDES_NOT_FOLLOWED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)\bdisable=\S*(?:1091|all|-)").expect("valid directive pattern")
});

fn may_hide_not_followed(root: &Path, script: &str, text: &str) -> bool {
    let home = std::env::home_dir().unwrap_or_default();
    let config = etcetera::choose_base_strategy()
        .map_or_else(|_| home.join(".config"), |base| base.config_dir());
    HIDES_NOT_FOLLOWED.is_match(text)
        || std::env::var_os("SHELLCHECK_OPTS").is_some_and(|options| !options.is_empty())
        || root
            .join(script)
            .ancestors()
            .chain([home.as_path(), config.as_path()])
            .flat_map(|folder| [".shellcheckrc", "shellcheckrc"].map(|name| folder.join(name)))
            .filter_map(|file| std::fs::read(file).ok())
            .any(|rules| HIDES_NOT_FOLLOWED.is_match(&String::from_utf8_lossy(&rules)))
}

fn unquoted(text: &str) -> String {
    text.replace("\\\r\n", "")
        .replace("\\\n", "")
        .replace(['\\', '\'', '"'], "")
}

fn mentions(text: &str, script: &str) -> bool {
    let name = unquoted(script.rsplit('/').next().unwrap_or(script));
    let edge = |c: char| !c.is_alphanumeric() && !matches!(c, '.' | '-' | '_');
    text.match_indices(&name).any(|(at, _)| {
        let (before, rest) = text.split_at(at);
        before.chars().next_back().is_none_or(edge)
            && rest
                .strip_prefix(&name)
                .is_some_and(|after| after.chars().next().is_none_or(edge))
    })
}

struct Batch<'a> {
    root: &'a Path,
    scripts: BTreeMap<PathBuf, String>,
}

impl<'a> Batch<'a> {
    fn new(root: &'a Path, files: &[PathBuf]) -> Self {
        let scripts = files.iter().filter_map(|file| {
            let path = file.canonicalize().ok()?;
            Some((path, crate::engine::relative(root, file)))
        });
        Self {
            root,
            scripts: scripts.collect(),
        }
    }

    fn at(&self, path: &Path) -> Option<&String> {
        self.scripts.get(&self.root.join(path).canonicalize().ok()?)
    }

    fn not_followed(&self, found: &Found) -> Option<&String> {
        let source = found.message.strip_prefix("Not following: ")?;
        let (source, _) = source.rsplit_once(" was not specified as input")?;
        self.at(Path::new(source))
            .filter(|_| code(found) == Some(NOT_FOLLOWED))
    }

    fn may_silently_source(&self, script: &str) -> BTreeSet<String> {
        let text = std::fs::read(self.root.join(script)).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        if !may_hide_not_followed(self.root, script, &text) {
            return BTreeSet::new();
        }
        let text = unquoted(&text);
        let folder = Path::new(script).parent().unwrap_or(self.root);
        let words: BTreeSet<&str> = text
            .split(|c: char| c.is_whitespace() || ";|&()<>=".contains(c))
            .filter(|word| !word.is_empty())
            .collect();
        words
            .into_iter()
            .flat_map(|word| [self.at(Path::new(word)), self.at(&folder.join(word))])
            .flatten()
            .chain(self.scripts.values().filter(|other| mentions(&text, other)))
            .cloned()
            .collect()
    }

    fn sources(&self, alone: &Findings) -> BTreeMap<String, BTreeSet<String>> {
        let mut sources: BTreeMap<String, BTreeSet<String>> = alone
            .iter()
            .map(|(script, found)| {
                let mut sources = self.may_silently_source(script);
                sources.extend(
                    found
                        .iter()
                        .filter_map(|found| self.not_followed(found))
                        .cloned(),
                );
                _ = sources.remove(script);
                (script.clone(), sources)
            })
            .collect();
        loop {
            let further: Vec<(String, BTreeSet<String>)> = sources
                .iter()
                .filter_map(|(script, direct)| {
                    let mut all: BTreeSet<String> = direct
                        .iter()
                        .filter_map(|source| sources.get(source))
                        .flatten()
                        .chain(direct)
                        .cloned()
                        .collect();
                    _ = all.remove(script);
                    (all.len() > direct.len()).then(|| (script.clone(), all))
                })
                .collect();
            if further.is_empty() {
                return sources;
            }
            sources.extend(further);
        }
    }

    fn check_with_sources(
        &self,
        scripts: &[&String],
        sources: &BTreeMap<String, BTreeSet<String>>,
        dataflow: bool,
    ) -> Findings {
        let run = |scripts: &[&String]| -> Option<Findings> {
            let read = scripts
                .iter()
                .filter_map(|script| sources.get(*script))
                .flatten();
            let inputs: BTreeSet<&String> = scripts.iter().copied().chain(read).collect();
            let inputs: Vec<String> = inputs.into_iter().cloned().collect();
            let found = check(self.root, &inputs, dataflow).ok()?;
            Some(by_script(scripts.iter().copied(), found))
        };
        if scripts.is_empty() {
            return Findings::new();
        }
        if let Some(found) = run(scripts) {
            return found;
        }
        if scripts.len() == 1 {
            return Findings::new();
        }
        in_parallel(scripts, |script| run(&[script]))
            .flatten()
            .collect()
    }
}

type Findings = BTreeMap<String, Vec<Found>>;

fn by_script<'a>(scripts: impl Iterator<Item = &'a String>, found: Vec<Found>) -> Findings {
    let mut own: Findings = scripts.map(|script| (script.clone(), Vec::new())).collect();
    for found in found {
        if let Some(own) = own.get_mut(&found.path) {
            own.push(found);
        }
    }
    own
}

fn in_parallel<'a, T: Send>(
    scripts: &[&'a String],
    run: impl Fn(&'a String) -> Option<T> + Sync,
) -> impl Iterator<Item = T> {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    super::run_bounded(scripts.to_vec(), cores.div_ceil(2), run)
        .into_iter()
        .filter_map(|run| run.ok().flatten())
}

fn check_around_stopped(root: &Path, files: &[PathBuf], linted: &mut Linted) {
    let batch = Batch::new(root, files);
    let stopped: Vec<String> = linted.failed.iter().map(|f| f.path.clone()).collect();
    let is_stopped = |script: &String| stopped.contains(script);
    let mut alone = by_script(
        batch.scripts.values().filter(|script| !is_stopped(script)),
        std::mem::take(&mut linted.found),
    );
    alone.extend(in_parallel(&stopped.iter().collect::<Vec<_>>(), |script| {
        let found = check(root, std::slice::from_ref(script), false).ok()?;
        Some((script.clone(), found))
    }));
    let sources = batch.sources(&alone);
    let sources_of = |script: &String| sources.get(script).into_iter().flatten();
    let has_sources = |script: &&String| sources_of(script).next().is_some();
    let whole: Vec<&String> = alone
        .keys()
        .filter(has_sources)
        .filter(|script| !is_stopped(script) && !sources_of(script).any(is_stopped))
        .collect();
    let whole = batch.check_with_sources(&whole, &sources, true);
    let light: Vec<&String> = alone
        .keys()
        .filter(has_sources)
        .filter(|script| !whole.contains_key(*script))
        .filter(|script| sources_of(script).all(|source| alone.contains_key(source)))
        .collect();
    let light = batch.check_with_sources(&light, &sources, false);
    let mut unchecked = BTreeMap::new();
    for (script, found) in alone {
        if !has_sources(&&script) {
            if is_stopped(&script) {
                drop(unchecked.insert(script, dataflow_codes()));
            }
            linted.found.extend(found);
        } else if let Some(found) = whole.get(&script) {
            linted.found.extend(found.iter().cloned());
        } else {
            let mut codes = dataflow_codes();
            if let Some(found) = light.get(&script) {
                linted.found.extend(found.iter().cloned());
            } else {
                codes.extend(UNSURE_WITHOUT_SOURCES);
                linted.found.extend(found.into_iter().filter(|found| {
                    batch.not_followed(found).is_none()
                        && code(found).is_none_or(|code| !codes.contains(&code))
                }));
            }
            drop(unchecked.insert(script, codes));
        }
    }
    for failure in &mut linted.failed {
        if let Some(codes) = unchecked.remove(&failure.path) {
            failure.reason = format!(
                "{} in its dataflow analysis, so {} were not fully checked",
                failure.reason,
                listed(&codes)
            );
        }
    }
    linted
        .failed
        .extend(unchecked.into_iter().map(|(script, codes)| {
            let stopped = if sources_of(&script).any(is_stopped) {
                "a script that it sources was stopped"
            } else {
                "shellcheck was stopped on it together with the scripts that it sources"
            };
            FileFailure {
                tool: SHELLCHECK.name,
                reason: format!("{stopped}, so {} were not fully checked", listed(&codes)),
                path: script,
            }
        }));
}

const NOT_FOLLOWED: u32 = 1091;

const UNSURE_WITHOUT_DATAFLOW: [u32; 3] = [2064, 2086, 2223];

const SILENT_WITHOUT_DATAFLOW: [u32; 9] = [2071, 2218, 2248, 2317, 2318, 2319, 2320, 2324, 2329];

const UNSURE_WITHOUT_SOURCES: [u32; 15] = [
    2004, 2030, 2031, 2034, 2119, 2120, 2128, 2153, 2154, 2164, 2178, 2179, 2310, 2311, 2312,
];

fn dataflow_codes() -> BTreeSet<u32> {
    UNSURE_WITHOUT_DATAFLOW
        .into_iter()
        .chain(SILENT_WITHOUT_DATAFLOW)
        .collect()
}

fn code(found: &Found) -> Option<u32> {
    found.rule.strip_prefix("shellcheck/SC")?.parse().ok()
}

fn listed(codes: &BTreeSet<u32>) -> String {
    let codes: Vec<String> = codes.iter().map(|code| format!("SC{code}")).collect();
    codes.join(", ")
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
    use super::{is_shader, mentions, unquoted};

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
    fn a_script_is_mentioned_however_it_is_quoted() {
        for text in [
            "\\. lib/set.sh",
            ". \\\n  lib/set.sh",
            ". lib/\"set\".sh",
            ". lib/s\\et.sh\r\n",
            "# shellcheck source=lib/set.sh",
        ] {
            assert!(mentions(&unquoted(text), "lib/set.sh"), "{text:?}");
        }
        assert!(mentions(&unquoted(". \"it's set.sh\""), "it's set.sh"));
        for text in ["", ". lib/reset.sh", ". lib/set.sh.bak"] {
            assert!(!mentions(&unquoted(text), "lib/set.sh"), "{text:?}");
        }
    }
}
