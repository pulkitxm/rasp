use std::ops::Range;
use std::path::Path;

use rasp_shell::Finding;

use super::text::Text;
#[cfg(feature = "js")]
use crate::fmt::{
    depth::{Syntax, nesting},
    on_large_stack,
};

const FROM_OUTSIDE: [u16; 5] = [1090, 1091, 1128, 2153, 2154];
const CHANGE_OF_FOLDER: u16 = 2164;
const WITH_UNKNOWN_TEXT: [u16; 10] = [2034, 2043, 2050, 2078, 2157, 2162, 2170, 2193, 2194, 2195];
#[cfg(feature = "js")]
const SHALLOW: usize = 32;
const IN_SINGLE_QUOTES: u16 = 2016;
const SHELLS: [&str; 5] = ["sh", "bash", "dash", "ash", "ksh"];
const SHELL_FLAGS: &str = "abcefhiklmnoprstuvxBCDEHPT";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    #[cfg(feature = "js")]
    GitLab,
    #[cfg(feature = "js")]
    CircleCi,
    #[cfg(feature = "js")]
    Action,
    #[cfg(feature = "js")]
    Package,
    Make,
    Markdown,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Shell {
    pub(super) name: &'static str,
    pub(super) stops: bool,
}

pub(super) struct Step {
    pub(super) text: String,
    source: Text,
    start: usize,
    filled: Vec<Range<usize>>,
    never: Vec<u16>,
}

pub(super) fn kind(path: &Path) -> Option<Kind> {
    let name = path.file_name()?.to_str()?;
    let end = path.extension().and_then(|end| end.to_str());
    if matches!(name, "Makefile" | "makefile" | "GNUmakefile") || end == Some("mk") {
        return Some(Kind::Make);
    }
    if matches!(end, Some("md" | "markdown")) {
        return Some(Kind::Markdown);
    }
    #[cfg(feature = "js")]
    return pipeline(path, name, end);
    #[cfg(not(feature = "js"))]
    None
}

#[cfg(feature = "js")]
fn pipeline(path: &Path, name: &str, end: Option<&str>) -> Option<Kind> {
    if name == "package.json" {
        return Some(Kind::Package);
    }
    if !matches!(end, Some("yml" | "yaml")) {
        return None;
    }
    let folder = path.parent()?;
    if matches!(name, "action.yml" | "action.yaml") {
        return Some(Kind::Action);
    }
    let names: Vec<_> = folder.iter().collect();
    let included = names
        .iter()
        .any(|name| *name == ".gitlab-ci" || *name == ".gitlab-ci.d")
        || names.windows(2).any(|pair| *pair == [".gitlab", "ci"]);
    if included || name == "gitlab-ci.yml" || name.ends_with(".gitlab-ci.yml") {
        Some(Kind::GitLab)
    } else {
        folder.ends_with(".circleci").then_some(Kind::CircleCi)
    }
}

pub(super) fn may_hold_scripts(path: &Path, bytes: &[u8]) -> bool {
    let sign = match kind(path) {
        Some(Kind::Markdown) => "#!",
        #[cfg(feature = "js")]
        Some(Kind::Package) => "\"scripts\"",
        _ => return true,
    };
    memchr::memmem::find(bytes, sign.as_bytes()).is_some()
}

pub(super) fn steps(kind: Kind, source: &str) -> Result<Vec<Step>, String> {
    match kind {
        Kind::Make => Ok(super::makefile::steps(source)),
        Kind::Markdown => Ok(super::markdown::steps(source)),
        #[cfg(feature = "js")]
        _ if nesting(source, Syntax::Yaml) > SHALLOW => {
            on_large_stack(|| super::pipelines::steps(kind, source))
                .map_err(|error| error.to_string())?
        }
        #[cfg(feature = "js")]
        _ => super::pipelines::steps(kind, source),
    }
}

impl Step {
    pub(super) fn new(
        source: Text,
        filled: Vec<Range<usize>>,
        shell: Option<Shell>,
        never: Vec<u16>,
    ) -> Self {
        let setup = shell.map_or_else(String::new, Shell::first_line);
        Self {
            text: format!("{setup}{}", source.value),
            source,
            start: setup.len(),
            filled,
            never,
        }
    }

    pub(super) const fn has_unknown_text(&self) -> bool {
        !self.filled.is_empty()
    }

    pub(super) fn place(&self, finding: &Finding) -> Option<(usize, usize)> {
        let start = finding.start.checked_sub(self.start)?;
        let end = finding.end.checked_sub(self.start)?;
        let from = self.source.place(start)?;
        if end <= start {
            return Some((from, from));
        }
        let last = self.source.value.get(..end)?.chars().next_back()?;
        Some((
            from,
            self.source.place(end - last.len_utf8())? + last.len_utf8(),
        ))
    }

    fn follows_unknown_text(&self, finding: &Finding) -> bool {
        let before = self.text.get(..finding.start).unwrap_or_default();
        let line = before.rmatch_indices('\n').find_map(|(at, _)| {
            let continues = before.get(..at)?.ends_with('\\');
            (!continues).then_some(at)
        });
        let line = line.unwrap_or_default();
        let known = self
            .filled
            .partition_point(|range| range.start + self.start < finding.start);
        let earlier = self.filled.get(..known).unwrap_or_default().iter().rev();
        earlier
            .map(|range| range.start + self.start)
            .take_while(|at| *at > line)
            .any(|at| before.get(at..).is_some_and(|text| text.starts_with('_')))
    }

    pub(super) fn is_known(&self, finding: &Finding) -> bool {
        let touches = |range: &Range<usize>| {
            range.start + self.start <= finding.end && finding.start <= range.end + self.start
        };
        let code = &finding.code;
        let after = self.text.get(finding.end..).unwrap_or_default();
        let after = after.trim_matches([' ', '\t', '\n', ';', '\\']);
        !(FROM_OUTSIDE.contains(code)
            || self.never.contains(code)
            || *code == CHANGE_OF_FOLDER && after.is_empty()
            || *code == IN_SINGLE_QUOTES
                && self.has_unknown_text()
                && self.follows_unknown_text(finding)
            || self.has_unknown_text() && WITH_UNKNOWN_TEXT.contains(code)
            || self.filled.iter().any(touches))
    }
}

impl Shell {
    pub(super) const fn new(name: &'static str) -> Self {
        Self { name, stops: false }
    }

    pub(super) const fn that_stops(self) -> Self {
        Self {
            stops: true,
            ..self
        }
    }

    pub(super) fn known(command: &str) -> Option<Self> {
        let mut words = command.split_ascii_whitespace();
        let mut program = words.next()?.trim_start_matches(['#', '!']);
        if program.is_empty() || program.ends_with("/env") || program == "env" {
            program = words.find(|word| *word != "-S")?;
        }
        if program.ends_with("busybox") {
            program = words.next()?;
        }
        let name = program.rsplit('/').next()?;
        let name = name.strip_suffix(".exe").unwrap_or(name);
        let name = SHELLS.into_iter().find(|shell| *shell == name)?;
        Some(Self {
            name,
            stops: stops_on_errors(words),
        })
    }

    fn first_line(self) -> String {
        let flag = if self.stops { " -e" } else { "" };
        format!("#!/bin/{}{flag}\n", self.name)
    }
}

pub(super) fn stops_on_errors<'a>(mut flags: impl Iterator<Item = &'a str>) -> bool {
    flags.any(|word| {
        word == "errexit"
            || word.strip_prefix('-').is_some_and(|flags| {
                flags.contains('e') && flags.chars().all(|flag| SHELL_FLAGS.contains(flag))
            })
    })
}

#[cfg(all(test, feature = "js"))]
mod tests {
    use std::path::Path;

    use super::{Kind, kind, may_hold_scripts, steps};

    fn block(depth: usize) -> String {
        (0..depth)
            .map(|at| format!("{}a:\n", " ".repeat(at)))
            .collect()
    }

    fn read_on_a_small_stack(kind: Kind, source: String) -> bool {
        std::thread::Builder::new()
            .stack_size(1 << 20)
            .spawn(move || steps(kind, &source).is_ok())
            .unwrap()
            .join()
            .unwrap()
    }

    #[test]
    fn nested_files_fit_on_a_small_stack() {
        for depth in (1..80).chain([200, 500, 900, 990]) {
            let around = |open: &str, close: &str| open.repeat(depth) + "b" + &close.repeat(depth);
            for source in [
                around("[", "]"),
                around("{a: ", "}"),
                around("{\"a\": [", "]}"),
                around("- ", ""),
                around("- a: [", "]"),
                around("? ", ""),
                around("!a &b [", "]"),
                block(depth),
                format!("a:\n{}", around("- - ", "")),
            ] {
                for kind in [Kind::GitLab, Kind::CircleCi, Kind::Action, Kind::Package] {
                    _ = read_on_a_small_stack(kind, source.clone());
                }
            }
        }
        assert!(read_on_a_small_stack(Kind::GitLab, block(900)));
    }

    #[test]
    fn files_without_scripts_are_passed_over() {
        let holds = |name: &str, text: &str| may_hold_scripts(Path::new(name), text.as_bytes());
        assert!(!holds("a.md", "# A\n") && holds("a.md", "```\n#!/bin/sh\n```\n"));
        assert!(!holds("package.json", "{}") && holds("package.json", "{\"scripts\": 1}"));
        assert!(holds("Makefile", "") && holds("a.sh", ""));
    }

    #[test]
    fn files_are_known_by_their_names() {
        for (path, known) in [
            (".gitlab-ci.yml", Some(Kind::GitLab)),
            ("ci/build.gitlab-ci.yml", Some(Kind::GitLab)),
            ("debian/gitlab-ci.yml", Some(Kind::GitLab)),
            ("foo-gitlab-ci.yml", None),
            (".gitlab/ci/test/all.yaml", Some(Kind::GitLab)),
            (".gitlab-ci/all.yml", Some(Kind::GitLab)),
            (".gitlab-ci.d/all.yml", Some(Kind::GitLab)),
            (".gitlab-ci/all.sh", None),
            (".circleci/config.yml", Some(Kind::CircleCi)),
            ("config.yml", None),
            ("a/action.yml", Some(Kind::Action)),
            ("a/package.json", Some(Kind::Package)),
            ("a/package-lock.json", None),
            ("ci/other.yml", None),
            ("Makefile", Some(Kind::Make)),
            ("a/rules.mk", Some(Kind::Make)),
            ("Makefile.txt", None),
        ] {
            assert_eq!(kind(Path::new(path)), known, "{path}");
        }
    }
}
