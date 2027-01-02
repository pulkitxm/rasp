#![forbid(unsafe_code)]

pub(crate) mod blanks;
pub mod commands;
pub(crate) mod defined;
pub mod dialect;
pub mod directive;
pub mod events;
pub mod flow;
pub mod found;
pub mod options;
pub mod rules;
pub mod script;
pub mod settings;
pub mod sources;
#[cfg(test)]
pub(crate) mod testing;
pub mod tree;
pub mod words;

use std::cell::OnceCell;

use rasp_shell::ast::File;
use rasp_shell::{Reading, Slip, Stop};

pub use dialect::Dialect;
pub use directive::Setting;
pub use found::{Edit, Finding, Level};
pub use options::SettingsFile;
pub use settings::{Problem, Settings};
pub use sources::{Files, NoFiles, Unread};

use dialect::Shebang;
use directive::{Applies, Directive};
use found::Found;
use rules::{Run, Unreadable};
use script::Script;
use sources::{Loaded, Loader, Target};
use tree::Tree;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub findings: Vec<Finding>,
    pub sources: Vec<String>,
    pub followed_flow: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unchecked {
    TooDeep(String),
    NoThread(String),
}

impl std::fmt::Display for Unchecked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::TooDeep(reason) | Self::NoThread(reason)) = self;
        f.write_str(reason)
    }
}

impl std::error::Error for Unchecked {}

#[derive(Debug)]
pub struct Source<'a> {
    pub name: &'a str,
    pub text: &'a str,
    pub dialect: Dialect,
    pub stated: bool,
    pub shebang: Shebang<'a>,
    pub directives: &'a [Directive],
    pub slips: &'a [(Slip, (usize, usize))],
    pub stop: Option<&'a Stop>,
    pub blanks: &'a [(usize, usize)],
}

impl Source<'_> {
    #[must_use]
    pub fn is_unsupported(&self) -> bool {
        !self.stated && self.shebang.is_unsupported()
    }

    #[must_use]
    pub fn is_broken(&self) -> bool {
        self.stop.is_some() || self.is_unsupported()
    }
}

#[derive(Clone, Copy)]
struct Given<'a> {
    name: &'a str,
    text: &'a str,
    blanks: &'a [(usize, usize)],
    settings: &'a Settings,
    files: &'a dyn Files,
}

pub fn check(
    name: &str,
    text: &str,
    settings: &Settings,
    files: &dyn Files,
) -> Result<Report, Unchecked> {
    let plain = blanks::plain(text);
    let (text, blanks) = plain
        .as_ref()
        .map_or((text, &[][..]), |plain| (&plain.text, &plain.blanks));
    let given = Given {
        name,
        text,
        blanks,
        settings,
        files,
    };
    rasp_shell::read(text, rasp_shell::Lang::Bats, |parsed| {
        let parsed = match parsed {
            Err(error) if !error.is_too_deep() => {
                rasp_shell::parse(text, rasp_shell::Lang::Mksh).map_err(|_| error)
            }
            parsed => parsed,
        };
        match parsed {
            Err(error) if error.is_too_deep() => Err(Unchecked::TooDeep(error.to_string())),
            Err(_) => Ok(check_loosely(given)),
            Ok(file) => Ok(check_file(given, file, None)),
        }
    })
    .unwrap_or_else(|error| Err(Unchecked::NoThread(error.to_string())))
}

fn check_loosely(given: Given<'_>) -> Report {
    let reading = rasp_shell::read_loosely(given.text, rasp_shell::Lang::Bats);
    if let Some(stop) = &reading.stop {
        return check_broken(given, &reading, stop);
    }
    let slips = Some(reading.slips.as_slice());
    check_file(given, reading.file, slips)
}

struct Chosen {
    settings: Settings,
    dialect: Dialect,
    stated: bool,
}

fn choose(name: &str, text: &str, settings: &Settings, directives: &[Directive]) -> Chosen {
    let mut settings = settings.clone();
    let stated = settings.dialect.is_some();
    let everywhere = directives
        .iter()
        .filter(|directive| directive.applies == Applies::Everywhere)
        .flat_map(|directive| &directive.settings);
    let mut chosen = settings.dialect.or(settings.usual_dialect);
    for (_, setting) in everywhere {
        match setting {
            Setting::Shell(shell) if !stated => chosen = Dialect::from_name(shell).or(chosen),
            Setting::ExtendedAnalysis(on) => settings.extended_analysis = *on,
            Setting::Enable(names) => settings.enabled.extend_from_slice(names),
            _ => {}
        }
    }
    Chosen {
        settings,
        dialect: chosen
            .or_else(|| dialect::shebang(text).dialect)
            .or_else(|| Dialect::of_file(name))
            .unwrap_or(Dialect::Bash),
        stated: chosen.is_some(),
    }
}

fn check_broken(given: Given<'_>, reading: &Reading, stop: &Stop) -> Report {
    let Given {
        name,
        text,
        blanks,
        settings,
        ..
    } = given;
    let mut directives = Vec::new();
    let mut start = 0;
    let mut in_front = true;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        in_front &= trimmed.is_empty() || trimmed.starts_with('#');
        if let Some(mut directive) = in_front
            .then(|| directive::parse(trimmed, start + line.len() - line.trim_start().len()))
            .flatten()
        {
            directive.applies = Applies::Everywhere;
            directives.push(directive);
        }
        start += line.len();
    }
    let chosen = choose(name, text, settings, &directives);
    let source = Source {
        name,
        text,
        dialect: chosen.dialect,
        stated: chosen.stated,
        shebang: dialect::shebang(text),
        directives: &directives,
        slips: &reading.slips,
        stop: Some(stop),
        blanks,
    };
    let mut drafts = run_source(&source);
    if !source.is_unsupported() {
        let tree = Tree::new([&reading.file]);
        let calls = sources::calls(&tree);
        let read = run_script(
            &Script {
                text,
                name,
                dialect: chosen.dialect,
                settings: &chosen.settings,
                tree,
                calls,
                directives: &directives,
                sourced: &[],
                known_events: OnceCell::new(),
                known_flow: OnceCell::new(),
                known_outline: OnceCell::new(),
            },
            false,
        );
        drafts.extend(read.into_iter().filter(|finding| finding.start < stop.at));
    }
    Report {
        findings: kept(drafts, &chosen.settings, &directives),
        sources: Vec::new(),
        followed_flow: true,
    }
}

fn check_file(given: Given<'_>, file: File, slips: Option<&[(Slip, (usize, usize))]>) -> Report {
    let Given {
        name,
        text,
        blanks,
        settings,
        files,
    } = given;
    let mut directives = sources::comments(&file, text);
    {
        let tree = Tree::new([&file]);
        if slips.is_none() && rules::reads_differently(&tree, text) {
            return check_loosely(given);
        }
        directive::place(&mut directives, &tree, text);
    }
    let chosen = choose(name, text, settings, &directives);
    let settings = &chosen.settings;
    let source = Source {
        name,
        text,
        dialect: chosen.dialect,
        stated: chosen.stated,
        shebang: dialect::shebang(text),
        directives: &directives,
        slips: slips.unwrap_or_default(),
        stop: None,
        blanks,
    };
    let mut drafts = run_source(&source);
    if source.is_broken() {
        return Report {
            findings: kept(drafts, settings, &directives),
            sources: Vec::new(),
            followed_flow: true,
        };
    }
    let mut loader = Loader {
        files,
        settings,
        loaded: vec![Loaded {
            name: name.to_owned(),
            file,
        }],
        sourced: Vec::new(),
        open: Vec::new(),
        folders: Vec::new(),
    };
    loader.follow(0, &directives);
    let Loader {
        loaded, sourced, ..
    } = loader;
    let tree = Tree::new(loaded.iter().map(|loaded| &loaded.file));
    let calls = sources::calls(&tree);
    let script = Script {
        text,
        name,
        dialect: chosen.dialect,
        settings,
        tree,
        calls,
        directives: &directives,
        sourced: &sourced,
        known_events: OnceCell::new(),
        known_flow: OnceCell::new(),
        known_outline: OnceCell::new(),
    };
    if let Some(Unreadable { until, stop, slips }) = rules::unreadable(&script) {
        let earlier = source.slips.iter().copied();
        let slips: Vec<_> = earlier
            .filter(|(_, (start, _))| *start < until)
            .chain(slips)
            .collect();
        let broken = Source {
            slips: &slips,
            stop: stop.as_ref(),
            ..source
        };
        let mut drafts = run_source(&broken);
        let read = run_script(&script, stop.is_none());
        drafts.extend(read.into_iter().filter(|finding| finding.start < until));
        return Report {
            findings: kept(drafts, settings, &directives),
            sources: Vec::new(),
            followed_flow: true,
        };
    }
    drafts.extend(run_script(&script, true));
    let tried = sourced.iter().filter_map(|sourced| match &sourced.target {
        Target::Unread { path, .. } | Target::Broken { path, .. } => Some(path.clone()),
        _ => None,
    });
    let followed_flow = !settings.extended_analysis || script.flow().is_some();
    let sources = loaded
        .iter()
        .skip(1)
        .map(|loaded| loaded.name.clone())
        .chain(tried)
        .collect();
    Report {
        findings: kept(drafts, settings, &directives),
        sources,
        followed_flow,
    }
}

fn run_script(script: &Script<'_>, is_whole: bool) -> Vec<Finding> {
    let mut findings = Vec::new();
    for check in rules::checks() {
        let run = match check.run {
            Run::Reading(run) => run,
            Run::Script(run) if is_whole => run,
            _ => continue,
        };
        let wanted = check.rules.iter().any(|rule| {
            script.settings.reports(rule.code)
                && (script.settings.enables(rule)
                    || script
                        .directives
                        .iter()
                        .any(|directive| directive.enables(rule)))
        });
        if wanted {
            let mut found = Found::new(check.rules);
            run(script, &mut found);
            findings.extend(found.into_findings());
        }
    }
    findings
}

fn run_source(source: &Source<'_>) -> Vec<Finding> {
    let mut findings = Vec::new();
    for check in rules::checks() {
        if let Run::Source(run) = check.run {
            let mut found = Found::new(check.rules);
            run(source, &mut found);
            findings.extend(found.into_findings());
        }
    }
    findings
}

fn kept(mut found: Vec<Finding>, settings: &Settings, directives: &[Directive]) -> Vec<Finding> {
    found.retain(|finding| {
        let enabled = rules::rule(finding.code).is_none_or(|rule| {
            settings.enables(rule)
                || directives
                    .iter()
                    .any(|directive| directive.enables(rule) && directive.covers(finding.start))
        });
        enabled
            && settings.reports(finding.code)
            && finding.level <= settings.severity
            && !directives.iter().any(|directive| {
                directive.disables(finding.code) && directive.covers(finding.start)
            })
    });
    found.sort_by_key(|finding| (finding.start, finding.level, finding.code, finding.end));
    found.dedup();
    found
}

#[derive(Debug)]
pub struct Lines<'t> {
    text: &'t str,
    starts: Vec<usize>,
}

impl<'t> Lines<'t> {
    #[must_use]
    pub fn new(text: &'t str) -> Self {
        let after = text.match_indices('\n').map(|(at, _)| at + 1);
        Self {
            text,
            starts: std::iter::once(0).chain(after).collect(),
        }
    }

    #[must_use]
    pub fn place(&self, offset: usize) -> (usize, usize) {
        let line = self.starts.partition_point(|start| *start <= offset);
        let start = self
            .starts
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or_default();
        let before = self.text.get(start..offset).unwrap_or_default();
        (line, before.chars().count() + 1)
    }
}
