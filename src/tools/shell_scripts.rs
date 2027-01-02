use std::path::Path;

use rasp_ci::Severity;
use rasp_ci::shell::{Dialect, Issue, Script};
use rasp_shell_lint::{Finding, Level, Lines, Settings, SettingsFile};
use rayon::prelude::*;

use super::FileFailure;
use super::lint_cache::Dependency;
use super::shell::NAME;
use super::shell_check::{Checked, Given, TOO_MANY_PATHS};
use super::shell_settings::{Lookup, from_options};

pub(super) struct Shellcheck<'a> {
    pub(super) root: &'a Path,
    pub(super) follow_sources: bool,
    pub(super) reads_settings: bool,
}

pub(super) struct Placed {
    pub(super) issue: Issue,
    pub(super) end: (usize, usize),
}

impl Placed {
    pub(super) const fn code(&self) -> u32 {
        self.issue.code
    }
}

pub(super) struct Embedded<'a> {
    pub(super) path: &'a str,
    pub(super) scripts: &'a [Script],
    pub(super) lines: Vec<usize>,
}

struct OfFile {
    issues: Vec<Vec<Placed>>,
    failed: Vec<FileFailure>,
    sources: Vec<Dependency>,
}

pub(super) struct Answer<T = Issue> {
    pub(super) issues: Vec<Vec<Vec<T>>>,
    pub(super) failed: Vec<FileFailure>,
    pub(super) sources: Vec<Vec<Dependency>>,
}

impl Answer<Placed> {
    fn without(files: &[Embedded<'_>], reason: &str) -> Self {
        let of_file = |file: &Embedded<'_>| file.scripts.iter().map(|_| Vec::new()).collect();
        let with_scripts = files.iter().filter(|file| !file.scripts.is_empty());
        Self {
            issues: files.iter().map(of_file).collect(),
            sources: files.iter().map(|_| Vec::new()).collect(),
            failed: with_scripts
                .map(|file| FileFailure {
                    tool: NAME,
                    path: file.path.to_owned(),
                    reason: reason.to_owned(),
                })
                .collect(),
        }
    }
}

impl Shellcheck<'_> {
    pub(super) fn check_files(&self, files: &[Embedded<'_>]) -> Answer {
        let Answer {
            issues,
            failed,
            sources,
        } = self.check_pieces(files);
        let plain = |script: Vec<Placed>| script.into_iter().map(|placed| placed.issue).collect();
        Answer {
            issues: issues
                .into_iter()
                .map(|file| file.into_iter().map(plain).collect())
                .collect(),
            failed,
            sources,
        }
    }

    pub(super) fn check_pieces(&self, files: &[Embedded<'_>]) -> Answer<Placed> {
        rasp_write::pause_at("checking scripts");
        let mut options = Settings::default();
        if self.follow_sources {
            options = match from_options() {
                Ok((options, _)) => options,
                Err(error) => return Answer::without(files, &error.to_string()),
            };
            options.external_sources = true;
        }
        let lookup = Lookup::new((
            options,
            if self.reads_settings {
                SettingsFile::Nearest
            } else {
                SettingsFile::Unused
            },
        ));
        let given = Given::new(self.root, &[]);
        let checked: Vec<OfFile> = files
            .par_iter()
            .map(|file| {
                let settings = lookup.of(&self.root.join(file.path)).settings;
                let answers = file.scripts.par_iter().zip(&file.lines);
                let answers: Vec<_> = answers
                    .map(|(script, line)| (line, check(script, file.path, &settings, &given)))
                    .collect();
                let mut failed = Vec::new();
                let mut sources = Vec::new();
                let issues = answers.into_iter().map(|(line, (found, reason, read))| {
                    sources.extend(read);
                    failed.extend(reason.map(|reason| FileFailure {
                        tool: NAME,
                        path: file.path.to_owned(),
                        reason: format!("the script at line {line}: {reason}"),
                    }));
                    found
                });
                OfFile {
                    issues: issues.collect(),
                    failed,
                    sources,
                }
            })
            .collect();
        let mut answer = Answer {
            issues: Vec::with_capacity(files.len()),
            failed: Vec::new(),
            sources: Vec::with_capacity(files.len()),
        };
        for of_file in checked {
            answer.issues.push(of_file.issues);
            answer.failed.extend(of_file.failed);
            answer.sources.push(of_file.sources);
        }
        answer
    }
}

fn check(
    script: &Script,
    path: &str,
    settings: &Settings,
    given: &Given<'_>,
) -> (Vec<Placed>, Option<String>, Vec<Dependency>) {
    let mut settings = settings.clone();
    settings.dialect = script.dialect.map(dialect).or(settings.dialect);
    let excluded = script.excluded.iter();
    settings
        .disabled
        .extend(excluded.filter_map(|code| u16::try_from(*code).ok().map(|code| (code, code))));
    let Checked { report, sources } = given.check(path, &script.text, &settings);
    match report {
        Ok(report) => {
            let lines = Lines::new(&script.text);
            let found = report.findings.into_iter();
            (
                found.map(|finding| placed(&lines, finding)).collect(),
                (!report.followed_flow).then(|| TOO_MANY_PATHS.to_owned()),
                sources,
            )
        }
        Err(reason) => (Vec::new(), Some(reason), sources),
    }
}

fn placed(lines: &Lines<'_>, finding: Finding) -> Placed {
    let (line, column) = lines.place(finding.start);
    Placed {
        end: lines.place(finding.end),
        issue: Issue {
            code: finding.code.into(),
            severity: severity(finding.level),
            line,
            column,
            message: finding.message,
        },
    }
}

const fn dialect(dialect: Dialect) -> rasp_shell_lint::Dialect {
    match dialect {
        Dialect::Sh => rasp_shell_lint::Dialect::Sh,
        Dialect::Bash => rasp_shell_lint::Dialect::Bash,
        Dialect::Dash => rasp_shell_lint::Dialect::Dash,
        Dialect::Ksh => rasp_shell_lint::Dialect::Ksh,
    }
}

const fn severity(level: Level) -> Severity {
    match level {
        Level::Error => Severity::Error,
        Level::Warning => Severity::Warning,
        Level::Info => Severity::Info,
        Level::Style => Severity::Style,
    }
}
