use std::ops::Range;
use std::path::Path;

use rasp_shell::Finding;

use super::text::Text;

const FROM_OUTSIDE: [u16; 5] = [1090, 1091, 1128, 2153, 2154];
const CHANGE_OF_FOLDER: u16 = 2164;
const WITH_UNKNOWN_TEXT: [u16; 7] = [2034, 2043, 2050, 2078, 2157, 2170, 2194];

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

pub(super) struct Step {
    pub(super) text: String,
    pub(super) shell: &'static str,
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
        _ => super::pipelines::steps(kind, source),
    }
}

impl Step {
    pub(super) fn new(
        source: Text,
        filled: Vec<Range<usize>>,
        (shell, setup): (&'static str, &str),
        never: Vec<u16>,
    ) -> Self {
        Self {
            text: format!("{setup}{}", source.value),
            shell,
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

    pub(super) fn is_known(&self, finding: &Finding) -> bool {
        let touches = |range: &Range<usize>| {
            range.start + self.start <= finding.end && finding.start <= range.end + self.start
        };
        let code = &finding.code;
        let after = self.text.get(finding.end..).unwrap_or_default();
        !(FROM_OUTSIDE.contains(code)
            || self.never.contains(code)
            || *code == CHANGE_OF_FOLDER && after.trim().is_empty()
            || self.has_unknown_text() && WITH_UNKNOWN_TEXT.contains(code)
            || self.filled.iter().any(touches))
    }
}

pub(super) fn known(command: &str) -> Option<(&'static str, &'static str)> {
    let mut words = command.split_ascii_whitespace();
    let mut program = words.next()?.trim_start_matches(['#', '!']);
    if program.is_empty() || program.ends_with("/env") || program == "env" {
        program = words.find(|word| *word != "-S")?;
    }
    let shell = match program.rsplit('/').next()? {
        "sh" => "sh",
        "bash" => "bash",
        "dash" => "dash",
        "ksh" => "ksh",
        _ => return None,
    };
    Some((shell, setup(words)))
}

pub(super) fn setup<'a>(mut flags: impl Iterator<Item = &'a str>) -> &'static str {
    let stops = |word: &str| {
        word.strip_prefix('-')
            .is_some_and(|flags| !flags.starts_with('-') && flags.contains('e'))
    };
    if flags.any(stops) {
        "#!/bin/sh -e\n"
    } else {
        ""
    }
}

#[cfg(all(test, feature = "js"))]
mod tests {
    use std::path::Path;

    use super::{Kind, kind, may_hold_scripts};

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
