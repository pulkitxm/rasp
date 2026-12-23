use std::collections::HashMap;
mod embedded;
mod fixes;
mod makefile;
mod markdown;
#[cfg(feature = "js")]
mod pipelines;
mod text;
#[cfg(feature = "js")]
mod yaml;

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};

use anyhow::{Result, anyhow};
use fixes::SafeFixes;
use rasp_shell::{
    Config, Finding, Formatter, Lang, LintOptions, Options, Severity as Level, Style,
};
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::{FileFailure, Found};
use crate::diagnostic::{Fix, Severity};

const LINTER: &str = "shellcheck";
pub(crate) const SERVE: &str = "RASP_AS_SHELLCHECK";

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

pub(crate) fn parses(path: &Path, text: &str) -> bool {
    Formatter::default().format(path, text, None).is_ok()
}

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
                let mut words = line.split_ascii_whitespace();
                let directive = words.next().unwrap_or_default();
                let named = |name: &str| name.contains(['(', '_']) || name == name.to_uppercase();
                match directive {
                    "#include" => line.contains(['<', '"']),
                    "#define" => words.next().is_some_and(named),
                    "#ifdef" | "#ifndef" => words.next().is_some() && words.next().is_none(),
                    _ => false,
                }
            })
}

static FORMATTER: LazyLock<Formatter> = LazyLock::new(Formatter::default);

impl ShellFormat {
    const fn options(&self) -> Option<Options> {
        let lang = match self.language_dialect {
            None | Some(Dialect::Auto) => None,
            Some(Dialect::Bash) => Some(Lang::Bash),
            Some(Dialect::Posix) => Some(Lang::Posix),
            Some(Dialect::Mksh) => Some(Lang::Mksh),
            Some(Dialect::Bats) => Some(Lang::Bats),
            Some(Dialect::Zsh) => Some(Lang::Zsh),
        };
        let set = self.indent.is_some()
            || self.binary_next_line
            || self.switch_case_indent
            || self.space_redirects
            || self.keep_padding
            || self.func_next_line
            || self.simplify
            || self.minify
            || self.language_dialect.is_some();
        if !set {
            return None;
        }
        Some(Options {
            lang,
            simplify: self.simplify || self.minify,
            style: Style {
                indent: match self.indent {
                    Some(width) => width as usize,
                    None => 0,
                },
                binary_next_line: self.binary_next_line,
                case_indent: self.switch_case_indent,
                space_redirects: self.space_redirects,
                keep_padding: self.keep_padding,
                func_next_line: self.func_next_line,
                block_next_line: false,
                minify: self.minify,
            },
        })
    }
}

pub(crate) fn format(path: &Path, text: &str, options: &ShellFormat) -> Result<String> {
    if is_shader(text) {
        return Ok(text.to_owned());
    }
    FORMATTED.store(true, Ordering::Relaxed);
    let whole = std::path::absolute(path)?;
    FORMATTER
        .ignores(&whole)
        .and_then(|ignored| {
            if ignored {
                return Ok(text.to_owned());
            }
            FORMATTER.format(&whole, text, options.options().as_ref())
        })
        .map_err(|error| anyhow!("{}:{error}", path.display()))
}

pub(super) fn same_language(path: &Path, before: &str, after: &str) -> bool {
    Lang::detect(path, before) == Lang::detect(path, after)
}

struct Script {
    rel: String,
    kind: Option<embedded::Kind>,
    bytes: Vec<u8>,
}

impl Script {
    fn text(&self) -> String {
        rasp_shell::decode(&self.bytes).into_owned()
    }
}

#[derive(Default)]
struct Configs {
    known: HashMap<PathBuf, Option<Arc<Config>>>,
}

impl Configs {
    fn of(&mut self, script: &Path) -> Result<Option<(PathBuf, Arc<Config>)>, String> {
        let home = std::env::home_dir();
        let settings = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
        let settings = settings.or_else(|| Some(home.as_ref()?.join(".config")));
        for path in Config::candidates(script, home.as_deref(), settings.as_deref()) {
            let config = if let Some(known) = self.known.get(&path) {
                known.clone()
            } else {
                let config = read_config(&path)?;
                drop(self.known.insert(path.clone(), config.clone()));
                config
            };
            if let Some(config) = config {
                return Ok(Some((path, config)));
            }
        }
        Ok(None)
    }
}

fn read_config(path: &Path) -> Result<Option<Arc<Config>>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let bytes =
        std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    Ok(Some(Arc::new(Config::read(&rasp_shell::decode(&bytes)))))
}

fn read(path: &Path) -> Option<String> {
    let bytes = path.is_file().then(|| std::fs::read(path).ok()).flatten()?;
    Some(rasp_shell::decode(&bytes).into_owned())
}

fn check(
    root: &Path,
    script: &Script,
    given: &HashMap<&Path, &Script>,
    config: Option<&(PathBuf, Arc<Config>)>,
) -> Result<Vec<Found>, String> {
    let text = script.text();
    if script.kind.is_none() && is_shader(&text) {
        return Ok(Vec::new());
    }
    let settings = config.map(|(_, config)| config.as_ref());
    let external = settings.is_some_and(Config::external_sources);
    let source = |path: &Path| {
        let known = given.get(path).map(|script| script.text());
        known.or_else(|| external.then(|| read(&root.join(path))).flatten())
    };
    let options = LintOptions {
        config: settings,
        source: Some(&source),
        ..LintOptions::default()
    };
    if let Some(kind) = script.kind {
        let config = config.map(|(path, _)| crate::engine::relative(root, path));
        return check_steps(script, &text, kind, (options, config));
    }
    let findings = rasp_shell::lint(Path::new(&script.rel), &text, options)?;
    let source = std::str::from_utf8(&script.bytes).ok();
    let ksh = script.rel.ends_with("ksh") || settings.is_some_and(Config::is_ksh);
    let safe = source.map(|text| SafeFixes::new(text, ksh));
    Ok(findings
        .into_iter()
        .map(|finding| {
            let path = match config {
                Some((path, _)) if finding.in_config => crate::engine::relative(root, path),
                _ => script.rel.clone(),
            };
            let keeps = safe.as_ref().is_some_and(|safe| safe.allows(&finding));
            found(path, finding, keeps)
        })
        .collect())
}

fn check_steps(
    script: &Script,
    text: &str,
    kind: embedded::Kind,
    (options, config): (LintOptions<'_>, Option<String>),
) -> Result<Vec<Found>, String> {
    let lines = Lines::new(text);
    let mut all: Vec<Found> = Vec::new();
    for step in embedded::steps(kind, text)? {
        let findings = rasp_shell::lint(Path::new(&script.rel), &step.text, options)?;
        let unreadable = |finding: &Finding| NOT_READ.contains(&finding.code);
        if step.has_unknown_text() && findings.iter().any(unreadable) {
            continue;
        }
        for mut finding in findings {
            if let Some(config) = config.as_ref().filter(|_| finding.in_config) {
                all.push(found(config.clone(), finding, false));
                continue;
            }
            let place = step.place(&finding).filter(|_| step.is_known(&finding));
            let Some((start, end)) = place else {
                continue;
            };
            (finding.line, finding.column) = lines.position(text, start);
            (finding.end_line, finding.end_column) = lines.position(text, end);
            all.push(found(script.rel.clone(), finding, false));
        }
    }
    all.sort_by(|a, b| {
        (&a.path, a.line, a.column, &a.rule).cmp(&(&b.path, b.line, b.column, &b.rule))
    });
    all.dedup_by(|a, b| {
        (&a.path, a.line, a.column, &a.rule) == (&b.path, b.line, b.column, &b.rule)
    });
    Ok(all)
}

const FEW_FILES: usize = 16;
const FEW_BYTES: usize = 16 << 10;
const NOT_READ: [u16; 4] = [1070, 1072, 1088, 1089];

struct Lines(Vec<usize>);

impl Lines {
    fn new(text: &str) -> Self {
        let starts = text.match_indices('\n').map(|(at, _)| at + 1);
        Self(std::iter::once(0).chain(starts).collect())
    }

    fn position(&self, text: &str, at: usize) -> (usize, usize) {
        let line = self.0.partition_point(|start| *start <= at);
        let start = line.checked_sub(1).and_then(|line| self.0.get(line));
        let before = text.get(start.copied().unwrap_or_default()..at);
        (line, before.unwrap_or_default().chars().count() + 1)
    }
}

pub(super) fn has_scripts(path: &Path) -> bool {
    embedded::kind(path).is_some()
}

fn found(path: String, finding: Finding, keeps: bool) -> Found {
    let edits = finding.fix.iter().filter(|_| keeps);
    let fixes = edits.map(|edit| Fix {
        start: edit.start,
        end: edit.end,
        replacement: edit.text.to_owned(),
    });
    Found {
        rule: format!("{LINTER}/SC{}", finding.code),
        severity: match finding.severity {
            Level::Error | Level::Warning => Severity::Error,
            Level::Info | Level::Style => Severity::Warn,
        },
        path,
        line: finding.line,
        column: finding.column,
        end_line: finding.end_line,
        end_column: finding.end_column,
        message: finding.message,
        fixes: fixes.collect(),
    }
}

fn each<T: Sync, R: Send>(items: &[T], few: bool, work: impl Fn(&T) -> R + Send + Sync) -> Vec<R> {
    if few {
        items.iter().map(work).collect()
    } else {
        items.par_iter().map(work).collect()
    }
}

fn is_too_large(file: &Path) -> bool {
    std::fs::metadata(file).is_ok_and(|meta| crate::skipped::too_large(file, meta.len()))
}

fn read_scripts(file: &Path) -> Option<Result<Vec<u8>, String>> {
    match std::fs::read(file) {
        Ok(bytes) => embedded::may_hold_scripts(file, &bytes).then_some(Ok(bytes)),
        Err(error) => Some(Err(error.to_string())),
    }
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let mut linted = Linted::from(Vec::new());
    let mut configs = Configs::default();
    let mut scripts = Vec::new();
    let files: Vec<&PathBuf> = files.iter().filter(|file| !is_too_large(file)).collect();
    let read = each(&files, files.len() <= FEW_FILES, |file| read_scripts(file));
    for (file, read) in files.into_iter().zip(read) {
        let Some(read) = read else {
            continue;
        };
        let rel = crate::engine::relative(root, file);
        match read.and_then(|bytes| Ok((bytes, configs.of(file)?))) {
            Ok((bytes, config)) => {
                let kind = embedded::kind(file);
                scripts.push((Script { rel, kind, bytes }, config));
            }
            Err(reason) => linted.failed.push(FileFailure {
                tool: LINTER,
                path: rel,
                reason,
            }),
        }
    }
    if scripts.is_empty() {
        return Ok(linted);
    }
    let given = scripts
        .iter()
        .map(|(script, _)| (Path::new(&script.rel), script))
        .collect();
    let size: usize = scripts.iter().map(|(script, _)| script.bytes.len()).sum();
    let few = scripts.len() == 1 || size <= FEW_BYTES;
    let check_all = || {
        each(&scripts, few, |(script, config)| {
            check(root, script, &given, config.as_ref())
        })
    };
    let checked = if few {
        crate::fmt::on_large_stack(check_all)?
    } else {
        crate::fmt::on_large_stacks(check_all)?
    };
    let mut in_configs = std::collections::BTreeSet::new();
    for ((script, _), result) in scripts.iter().zip(checked) {
        match result {
            Ok(found) => linted.found.extend(found.into_iter().filter(|found| {
                found.path == script.rel
                    || in_configs.insert((
                        found.path.clone(),
                        found.line,
                        found.column,
                        found.rule.clone(),
                    ))
            })),
            Err(reason) => linted.failed.push(FileFailure {
                tool: LINTER,
                path: script.rel.clone(),
                reason,
            }),
        }
    }
    Ok(linted)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Comment {
    file: &'static str,
    line: usize,
    end_line: usize,
    column: usize,
    end_column: usize,
    level: &'static str,
    code: u16,
    message: String,
    fix: Option<()>,
}

static FORMATTED: AtomicBool = AtomicBool::new(false);

fn without_effect(name: &str) -> Option<String> {
    std::env::var_os(name).map(|_| {
        format!("{name} has no effect, because rasp formats and lints shell scripts itself")
    })
}

pub(crate) fn formatter_note() -> Option<String> {
    FORMATTED
        .load(Ordering::Relaxed)
        .then(|| without_effect("RASP_SHFMT"))
        .flatten()
}

pub(crate) fn linter_note() -> Option<String> {
    let options = || {
        let set = std::env::var_os("SHELLCHECK_OPTS").is_some_and(|value| !value.is_empty());
        set.then(|| "SHELLCHECK_OPTS has no effect: use a .shellcheckrc file".to_owned())
    };
    without_effect("RASP_SHELLCHECK").or_else(options)
}

pub(crate) fn is_called_by_actionlint() -> bool {
    std::env::var_os(SERVE).is_some()
        && std::env::args().nth(1).as_deref() == Some("--norc")
        && std::env::args().next_back().as_deref() == Some("-")
}

pub(crate) fn serve(args: impl Iterator<Item = String>) -> Result<ExitCode> {
    let args: Vec<String> = args.collect();
    let after = |flag: &str| {
        let at = args.iter().position(|arg| arg == flag)?;
        args.get(at + 1)
    };
    let config = after("-e").map(|codes| Config::read(&format!("disable={codes}\n")));
    let options = LintOptions {
        config: config.as_ref(),
        source: Some(&read),
        shell: after("--shell").map(String::as_str),
    };
    let mut bytes = Vec::new();
    _ = std::io::stdin().lock().read_to_end(&mut bytes)?;
    let text = rasp_shell::decode(&bytes);
    let comments: Vec<Comment> = rasp_shell::lint(Path::new("-"), &text, options)
        .map_err(anyhow::Error::msg)?
        .into_iter()
        .map(|finding| Comment {
            file: "-",
            line: finding.line,
            end_line: finding.end_line,
            column: finding.column,
            end_column: finding.end_column,
            level: match finding.severity {
                Level::Error => "error",
                Level::Warning => "warning",
                Level::Info => "info",
                Level::Style => "style",
            },
            code: finding.code,
            message: finding.message,
            fix: None,
        })
        .collect();
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, &comments)?;
    writeln!(out)?;
    Ok(ExitCode::from(u8::from(!comments.is_empty())))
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
