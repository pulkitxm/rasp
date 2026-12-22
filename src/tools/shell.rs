use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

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

pub(crate) fn is_shell(name: &str) -> bool {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    matches!(ext, "sh" | "bash" | "ksh" | "mksh" | "bats")
}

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
    Formatter::default()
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

struct Offsets<'a> {
    text: &'a str,
    lines: Vec<usize>,
}

impl<'a> Offsets<'a> {
    fn new(text: &'a str) -> Self {
        let breaks = text.match_indices('\n').map(|(at, _)| at + 1);
        Self {
            text,
            lines: std::iter::once(0).chain(breaks).collect(),
        }
    }

    fn at(&self, line: usize, column: usize) -> usize {
        let start = self.lines.get(line.saturating_sub(1));
        let start = start.copied().unwrap_or(self.text.len());
        let rest = self.text.get(start..).unwrap_or_default();
        let inside = rest.char_indices().nth(column.saturating_sub(1));
        start + inside.map_or(rest.len(), |(at, _)| at)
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
    let fixable = std::str::from_utf8(&script.bytes).is_ok();
    let offsets = Offsets::new(&text);
    Ok(findings
        .into_iter()
        .map(|finding| {
            let path = match config {
                Some((path, _)) if finding.in_config => crate::engine::relative(root, path),
                _ => script.rel.clone(),
            };
            found(path, finding, fixable.then_some(&offsets))
        })
        .collect())
}

fn found(path: String, finding: Finding, offsets: Option<&Offsets<'_>>) -> Found {
    let fixes = offsets.map_or_else(Vec::new, |offsets| {
        let edits = finding.fix.iter().map(|edit| Fix {
            start: offsets.at(edit.line, edit.column),
            end: offsets.at(edit.end_line, edit.end_column),
            replacement: edit.text.to_owned(),
        });
        edits.collect()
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
        fixes,
    }
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    let mut linted = Linted::from(Vec::new());
    let mut configs = Configs::default();
    let mut scripts = Vec::new();
    for file in files {
        let rel = crate::engine::relative(root, file);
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
            .map(|(script, config)| {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    check(root, script, &given, config.as_ref())
                }))
                .unwrap_or_else(|panic| {
                    let reason = super::panic_message(panic.as_ref());
                    Err(format!("the shell linter panicked: {reason}"))
                })
            })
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
