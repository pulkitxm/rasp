use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};

use anyhow::{Result, anyhow};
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
    FORMATTER
        .format(
            &std::path::absolute(path)?,
            text,
            options.options().as_ref(),
        )
        .map_err(|error| anyhow!("{}:{error}", path.display()))
}

struct Script {
    rel: String,
    bytes: Vec<u8>,
}

impl Script {
    fn text(&self) -> String {
        rasp_shell::decode(&self.bytes).into_owned()
    }
}

#[derive(Default)]
struct Configs {
    known: HashMap<PathBuf, Arc<Config>>,
}

impl Configs {
    fn of(&mut self, script: &Path) -> Option<(PathBuf, Arc<Config>)> {
        let home = std::env::home_dir();
        let settings = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
        let settings = settings.or_else(|| Some(home.as_ref()?.join(".config")));
        let path = Config::candidates(script, home.as_deref(), settings.as_deref())
            .into_iter()
            .find(|path| path.is_file())?;
        if let Some(config) = self.known.get(&path) {
            return Some((path, Arc::clone(config)));
        }
        let bytes = std::fs::read(&path).ok()?;
        let config = Arc::new(Config::read(&rasp_shell::decode(&bytes)));
        drop(self.known.insert(path.clone(), Arc::clone(&config)));
        Some((path, config))
    }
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
    if is_shader(&text) {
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
    let findings = rasp_shell::lint(Path::new(&script.rel), &text, options)?;
    let source = std::str::from_utf8(&script.bytes).ok();
    let early = source.is_some_and(|text| reads_substitutions_early(&script.rel, text));
    Ok(findings
        .into_iter()
        .map(|finding| {
            let path = match config {
                Some((path, _)) if finding.in_config => crate::engine::relative(root, path),
                _ => script.rel.clone(),
            };
            found(path, finding, source, early)
        })
        .collect())
}

fn found(path: String, finding: Finding, source: Option<&str>, early: bool) -> Found {
    let code = finding.code;
    let keeps = !finding.fix.is_empty()
        && source.is_some_and(|text| {
            let fixed = text.get(finding.start..finding.end);
            let after_dollar = ends_with_dollar(text.get(..finding.start).unwrap_or_default());
            fixed.is_some_and(|fixed| match code {
                _ if after_dollar => false,
                2250 => stays_one_variable(fixed, text.get(finding.end..).unwrap_or_default()),
                2006 => !early && moves_out_of_backquotes(fixed),
                _ => false,
            })
        });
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

fn reads_substitutions_early(path: &str, text: &str) -> bool {
    let mut head = text
        .lines()
        .take_while(|line| line.is_empty() || line.starts_with(['#', '\u{feff}']));
    path.ends_with("ksh")
        || head.any(|line| line.contains("ksh"))
        || text.contains("alias")
        || text.lines().any(reads_another_file)
}

fn ends_with_dollar(before: &str) -> bool {
    let mut before = before;
    while let Some(rest) = before
        .strip_suffix("\\\n")
        .or_else(|| before.strip_suffix("\\\r\n"))
    {
        before = rest;
    }
    before.ends_with('$')
}

fn stays_one_variable(variable: &str, after: &str) -> bool {
    let joins = |c: char| c.is_alphanumeric() || c == '_';
    variable.is_ascii()
        && !variable.contains('\\')
        && !after.starts_with(['{', ',', '}'])
        && !after.starts_with("\\\n")
        && !after.starts_with("\\\r")
        && !after
            .strip_prefix('"')
            .is_some_and(|after| after.starts_with(joins))
}

fn reads_another_file(line: &str) -> bool {
    let starts = |c: char| c.is_whitespace() || ";&|()`\"'\\{!".contains(c);
    let sources = |(at, _): (usize, &str)| {
        let before = line.get(..at).unwrap_or_default();
        let after = line.get(at + 1..).unwrap_or_default();
        let file = after.trim_start_matches(['"', '\'']);
        let operand = file.trim_start();
        (before.is_empty() || before.ends_with(starts))
            && !before.trim_end().ends_with("find")
            && (file.starts_with('\\') || operand.len() < file.len() && !operand.is_empty())
            && !operand.starts_with([';', '&', '|', ')'])
    };
    !line.trim_start().starts_with('#')
        && (line.match_indices('.').any(sources) || line.split(starts).any(|word| word == "source"))
}

const ONLY_IN_BACKQUOTES: [&str; 9] = [
    "case", "coproc", "end", "foreach", "function", "in", "repeat", "select", "time",
];

fn moves_out_of_backquotes(text: &str) -> bool {
    let Some(inner) = text
        .strip_prefix('`')
        .and_then(|text| text.strip_suffix('`'))
    else {
        return false;
    };
    let bare = inner.replace("$(", "");
    !bare.contains('(')
        && !inner.contains(['\\', '#', '`'])
        && inner.matches('{').count() == inner.matches('}').count()
        && !inner.contains("|&")
        && !inner.contains("LINENO")
        && !inner.contains("<<")
        && !inner.contains('\n')
        && !inner
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|word| ONLY_IN_BACKQUOTES.contains(&word))
        && rasp_shell::same_script(inner, inner)
        && rasp_shell::same_script(text, &format!("$({inner})"))
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let mut linted = Linted::from(Vec::new());
    let mut configs = Configs::default();
    let mut scripts = Vec::new();
    for file in files {
        let rel = crate::engine::relative(root, file);
        if std::fs::metadata(file).is_ok_and(|meta| crate::skipped::too_large(file, meta.len())) {
            continue;
        }
        match std::fs::read(file) {
            Ok(bytes) => scripts.push((Script { rel, bytes }, configs.of(file))),
            Err(error) => linted.failed.push(FileFailure {
                tool: LINTER,
                path: rel,
                reason: error.to_string(),
            }),
        }
    }
    let given = scripts
        .iter()
        .map(|(script, _)| (Path::new(&script.rel), script))
        .collect();
    let checked: Vec<_> = crate::fmt::on_large_stacks(|| {
        scripts
            .par_iter()
            .map(|(script, config)| check(root, script, &given, config.as_ref()))
            .collect()
    })?;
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
