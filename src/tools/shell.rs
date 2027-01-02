pub(crate) mod embedded;
mod fixes;
mod other;
mod shader;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{Result, anyhow};
use rasp_shell::{Formatter, Lang, Options, Refusal, Style};
use rasp_shell_lint::{Finding, Level};
use rayon::prelude::*;

use super::lint_cache::Linted;
use super::shell_check::{Checked, Given, TOO_MANY_PATHS};
use super::shell_settings::{Lookup, Misread, from_options};
use super::{FileFailure, Found, begin};
use crate::diagnostic::{Fix, LineIndex, Severity};
use crate::fmt::{Left, LeftAlone};
use crate::skipped::{OTHER_LANGUAGE, SHADER, Skipped};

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
    pub(super) minify: bool,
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
    const fn lang(self) -> Option<Lang> {
        match self {
            Self::Auto => None,
            Self::Bash => Some(Lang::Bash),
            Self::Posix => Some(Lang::Posix),
            Self::Mksh => Some(Lang::Mksh),
            Self::Bats => Some(Lang::Bats),
            Self::Zsh => Some(Lang::Zsh),
        }
    }
}

pub(crate) fn is_shell(name: &str) -> bool {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    matches!(ext, "sh" | "bash" | "ksh" | "mksh" | "bats")
}

static FORMATTER: LazyLock<Formatter> = LazyLock::new(Formatter::default);

impl ShellFormat {
    fn options(&self) -> Option<Options> {
        let Self {
            indent,
            binary_next_line,
            switch_case_indent,
            space_redirects,
            keep_padding,
            func_next_line,
            simplify,
            minify,
            language_dialect,
        } = *self;
        let options = Options {
            lang: language_dialect.and_then(Dialect::lang),
            simplify: simplify || minify,
            style: Style {
                indent: indent.map_or(0, |width| width as usize),
                binary_next_line,
                case_indent: switch_case_indent,
                space_redirects,
                keep_padding,
                func_next_line,
                block_next_line: false,
                minify,
            },
        };
        let is_set =
            indent.is_some() || language_dialect.is_some() || options != Options::default();
        is_set.then_some(options)
    }
}

fn no_shell_script(text: &str) -> Option<&'static str> {
    if shader::is_shader(text) {
        return Some(SHADER);
    }
    other::is_other_language(text).then_some(OTHER_LANGUAGE)
}

pub(crate) fn format(path: &Path, text: &str, options: &ShellFormat) -> Result<String> {
    if let Some(reason) = no_shell_script(text) {
        return LeftAlone::because(reason);
    }
    let options = options.options();
    let formatted = FORMATTER.ignores(path).and_then(|ignored| {
        if ignored {
            Ok(text.to_owned())
        } else {
            FORMATTER.format(path, text, options.as_ref())
        }
    });
    formatted.map_err(|refusal| match refusal {
        Refusal::Syntax(place) => {
            let error = format!("{}:{place}", path.display());
            let works_in_bash = with_a_first_line_for_bash(text)
                .is_some_and(|bash| FORMATTER.format(path, &bash, options.as_ref()).is_ok());
            if works_in_bash {
                anyhow!("{error}; {BASH_ADVICE}")
            } else {
                anyhow!(error)
            }
        }
        Refusal::Settings(reason) | Refusal::NoThread(reason) => anyhow!(reason),
        Refusal::Unsafe(reason) => Left(reason).into(),
    })
}

const BASH_ADVICE: &str = "the first line asks for a POSIX shell, so start the script with #!/usr/bin/env bash if it needs bash";

fn with_a_first_line_for_bash(text: &str) -> Option<String> {
    let (first, rest) = text.split_once('\n')?;
    let mut words = first.strip_prefix("#!")?.split_whitespace();
    let shell = words
        .next()
        .filter(|word| !word.ends_with("/env"))
        .or_else(|| words.next())?;
    (shell.rsplit('/').next() == Some("sh")).then(|| format!("#!/usr/bin/env bash\n{rest}"))
}

struct Script<'a> {
    rel: &'a str,
    text: &'a str,
    index: LineIndex,
    fixes: Option<fixes::Script>,
}

impl<'a> Script<'a> {
    fn new(file: &'a Path, rel: &'a str, text: &'a str, is_text: bool) -> Self {
        let keeps_fixes = is_text && !other::is_other_language(text);
        Self {
            rel,
            text,
            index: LineIndex::new(text),
            fixes: keeps_fixes.then(|| fixes::Script::new(file, text)),
        }
    }

    fn found(&self, finding: Finding) -> Found {
        let (start, end) = (finding.start, finding.end);
        let is_safe = !finding.fix.is_empty()
            && self.fixes.is_some_and(|script| {
                script.keeps_meaning(finding.code.into(), self.text, start, end)
            });
        let fixes = if is_safe { finding.fix } else { Vec::new() };
        let (line, column) = self.index.position(self.text, start);
        let (end_line, end_column) = self.index.position(self.text, end);
        Found {
            rule: format!("{NAME}/SC{}", finding.code).into(),
            severity: severity(finding.level),
            path: self.rel.into(),
            line,
            column,
            end_line,
            end_column,
            message: finding.message.into(),
            has_fix: false,
            fixes: fixes
                .into_iter()
                .map(|edit| Fix {
                    start: edit.start,
                    end: edit.end,
                    replacement: edit.text,
                })
                .collect(),
        }
    }
}

const fn severity(level: Level) -> Severity {
    match level {
        Level::Error | Level::Warning => Severity::Error,
        Level::Info | Level::Style => Severity::Warn,
    }
}

pub(crate) const NAME: &str = "shellcheck";

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Linted> {
    rasp_write::pause_at("linting scripts");
    let settings = Lookup::new(from_options()?);
    let given = Given::new(root, files);
    let mut linted: Linted = files
        .par_iter()
        .map(|file| lint_file(root, file, &settings, &given))
        .collect::<Vec<Linted>>()
        .into_iter()
        .collect();
    rasp_write::pause_at("linted scripts");
    let mut misread = BTreeSet::new();
    let scripts: BTreeSet<String> = files
        .iter()
        .map(|file| crate::engine::relative(root, file))
        .collect();
    linted.found.retain(|found| {
        scripts.contains(found.path.as_str())
            || misread.insert((
                found.path.clone(),
                (found.line, found.column),
                found.message.clone(),
            ))
    });
    Ok(linted)
}

fn lint_file(root: &Path, file: &Path, settings: &Lookup, given: &Given<'_>) -> Linted {
    let mut linted = Linted::default();
    let _working = match begin(NAME, root, file) {
        Ok(working) => working,
        Err(failure) => {
            linted.failed.push(failure);
            return linted;
        }
    };
    let bytes = rasp_write::own_file(file).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    let rel = crate::engine::relative(root, file);
    if shader::is_shader(&text) {
        linted.skipped.push(Skipped::new(&rel, SHADER));
        return linted;
    }
    let chosen = settings.of(file);
    let Checked { report, sources } = given.check(&rel, &text, &chosen.settings);
    let mut fail = |reason: String| {
        linted.failed.push(FileFailure {
            tool: NAME,
            path: rel.clone(),
            reason,
        });
        _ = linted.lasting.insert(rel.clone());
    };
    match report {
        Ok(report) => {
            if !report.followed_flow {
                fail(TOO_MANY_PATHS.to_owned());
            }
            let is_text = matches!(text, std::borrow::Cow::Borrowed(_));
            let script = Script::new(file, &rel, &text, is_text);
            let findings = report.findings.into_iter();
            linted
                .found
                .extend(findings.map(|finding| script.found(finding)));
        }
        Err(reason) => fail(reason),
    }
    let misread = chosen.problems.into_iter();
    linted
        .found
        .extend(misread.map(|misread| found_in_settings(root, misread)));
    drop(linted.deps.insert(rel, sources));
    linted
}

fn found_in_settings(root: &Path, misread: Misread) -> Found {
    let Misread {
        path,
        text,
        problem,
    } = misread;
    let (line, column) = LineIndex::new(&text).position(&text, problem.start);
    Found {
        rule: format!("{NAME}/SC{}", problem.code).into(),
        severity: severity(problem.level),
        path: crate::engine::relative(root, &path).into(),
        line,
        column,
        end_line: line,
        end_column: column,
        message: problem.message.into(),
        has_fix: false,
        fixes: Vec::new(),
    }
}
