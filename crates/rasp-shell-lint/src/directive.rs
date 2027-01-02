use rasp_shell::ast::Command;

use crate::rules::Rule;
use crate::tree::{Id, Node, Role, Tree};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setting {
    Disable(Vec<(u16, u16)>),
    Enable(Vec<String>),
    Shell(String),
    Source(String),
    SourcePath(String),
    ExternalSources(bool),
    ExtendedAnalysis(bool),
    NoSwitch(String),
    Unknown(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applies {
    Everywhere,
    To { start: usize, end: usize },
    Nowhere,
}

#[derive(Debug, Clone)]
pub struct Directive {
    pub start: usize,
    pub end: usize,
    pub applies: Applies,
    pub settings: Vec<(usize, Setting)>,
    pub wrong: Option<(usize, String)>,
}

impl Directive {
    #[must_use]
    pub const fn covers(&self, at: usize) -> bool {
        match self.applies {
            Applies::Everywhere => true,
            Applies::To { start, end } => start <= at && at < end,
            Applies::Nowhere => false,
        }
    }

    #[must_use]
    pub fn disables(&self, code: u16) -> bool {
        self.settings.iter().any(
            |(_, setting)| matches!(setting, Setting::Disable(ranges) if contains(ranges, code)),
        )
    }

    #[must_use]
    pub fn enables(&self, rule: &Rule) -> bool {
        self.settings.iter().any(|(_, setting)| {
            matches!(setting, Setting::Enable(names) if names.iter().any(|name| rule.is_named(name)))
        })
    }
}

#[must_use]
pub fn contains(ranges: &[(u16, u16)], code: u16) -> bool {
    ranges
        .iter()
        .any(|(first, last)| (*first..=*last).contains(&code))
}

const NAME: &str = "shellcheck";

#[must_use]
pub fn parse(comment: &str, start: usize) -> Option<Directive> {
    let text = comment.strip_prefix('#')?;
    let rest = text.trim_start_matches([' ', '\t']).strip_prefix(NAME)?;
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    let (settings, mut wrong) = settings(rest, start + comment.len() - rest.len());
    if settings.is_empty() && wrong.is_none() {
        let reason = "a directive names at least one setting".to_owned();
        wrong = Some((start + comment.len(), reason));
    }
    Some(Directive {
        start,
        end: start + comment.len(),
        applies: Applies::Nowhere,
        settings,
        wrong,
    })
}

pub(crate) type Wrong = Option<(usize, String)>;

pub(crate) fn settings(text: &str, start: usize) -> (Vec<(usize, Setting)>, Wrong) {
    let mut settings = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() && !rest.starts_with('#') {
        let at = start + text.len() - rest.len();
        match setting(rest) {
            Ok((setting, after)) => {
                settings.push((at, setting));
                rest = after.trim_start();
            }
            Err((skipped, reason)) => return (settings, Some((at + skipped, reason))),
        }
    }
    (settings, None)
}

fn setting(text: &str) -> Result<(Setting, &str), (usize, String)> {
    let key_end = text
        .find(|c: char| !(c.is_ascii_alphabetic() || c == '-'))
        .unwrap_or(text.len());
    let (key, rest) = text.split_at(key_end);
    let Some(rest) = rest.strip_prefix('=') else {
        return Err((
            key_end,
            "a directive is written as name=value, and a remark after it starts with #".to_owned(),
        ));
    };
    let (value, rest) = value(rest).ok_or_else(|| {
        (
            key_end + 1,
            format!("the value of {key} has no closing quote"),
        )
    })?;
    let setting = known(key, value).map_err(|reason| (key_end + 1, reason))?;
    Ok((setting, rest))
}

fn value(text: &str) -> Option<(&str, &str)> {
    for quote in ['"', '\''] {
        if let Some(quoted) = text.strip_prefix(quote) {
            return quoted.split_once(quote);
        }
    }
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    Some(text.split_at(end))
}

impl Setting {
    pub fn new(key: &str, value: &str) -> Result<Self, String> {
        match known(key, value)? {
            Self::NoSwitch(key) => Err(not_a_switch(&key)),
            setting => Ok(setting),
        }
    }
}

pub(crate) fn not_a_switch(key: &str) -> String {
    format!("{key} is either true or false")
}

fn known(key: &str, value: &str) -> Result<Setting, String> {
    Ok(match key {
        "disable" => Setting::Disable(codes(value)?),
        "enable" => Setting::Enable(value.split(',').map(str::to_owned).collect()),
        "shell" => Setting::Shell(value.to_owned()),
        "source" => Setting::Source(value.to_owned()),
        "source-path" => Setting::SourcePath(value.to_owned()),
        "external-sources" | "extended-analysis" => switch(key, value),
        _ => Setting::Unknown(key.to_owned()),
    })
}

fn switch(key: &str, value: &str) -> Setting {
    match (key, value) {
        ("external-sources", "true" | "false") => Setting::ExternalSources(value == "true"),
        (_, "true" | "false") => Setting::ExtendedAnalysis(value == "true"),
        _ => Setting::NoSwitch(key.to_owned()),
    }
}

pub(crate) fn codes(value: &str) -> Result<Vec<(u16, u16)>, String> {
    value
        .split(',')
        .map(|part| {
            let part = part.trim();
            if part == "all" {
                return Some((0, u16::MAX));
            }
            match part.split_once('-') {
                Some((first, last)) => Some((code(first)?, code(last)?)),
                None => code(part).map(|code| (code, code)),
            }
        })
        .collect::<Option<_>>()
        .ok_or_else(|| {
            format!("{value} is not a code such as SC2086, a range such as SC2000-SC2100 or all")
        })
}

fn code(text: &str) -> Option<u16> {
    text.strip_prefix("SC").unwrap_or(text).parse().ok()
}

pub(crate) fn place(directives: &mut [Directive], tree: &Tree<'_>, text: &str) {
    if directives.is_empty() {
        return;
    }
    let mut statements: Vec<(usize, Id)> = tree
        .ids()
        .filter(|id| matches!(tree.role(*id), Role::Stmt(_) | Role::FunctionBody))
        .map(|id| (tree.span(id).0, id))
        .collect();
    let mut assignments: Vec<usize> = tree
        .ids()
        .filter(|id| {
            matches!(tree.node(*id), Some(Node::Command(Command::Call(call))) if call.args.is_empty())
        })
        .map(|id| tree.span(id).1)
        .collect();
    assignments.sort_unstable();
    statements.sort_by_key(|(start, id)| (*start, *id));
    let first = statements.first().map_or(text.len(), |(start, _)| *start);
    for directive in directives {
        let next = next_code(text, directive.end);
        let before = text.get(..directive.start).unwrap_or_default();
        let code_end = before.trim_end_matches([' ', '\t']).len();
        directive.applies = if directive.start < first {
            Applies::Everywhere
        } else if assignments.binary_search(&code_end).is_ok() {
            Applies::Nowhere
        } else {
            let at = statements.partition_point(|(start, _)| *start < next);
            match statements.get(at) {
                Some((start, id)) if *start == next && next < text.len() => Applies::To {
                    start: *start,
                    end: extent(tree, *id),
                },
                _ => Applies::Nowhere,
            }
        };
    }
}

fn extent(tree: &Tree<'_>, id: Id) -> usize {
    std::iter::once(id)
        .chain(tree.inside(id).filter(|id| tree.role(*id) == Role::Heredoc))
        .map(|id| tree.span(id).1)
        .max()
        .unwrap_or_default()
}

pub(crate) fn next_code(text: &str, from: usize) -> usize {
    let mut rest = text.get(from..).unwrap_or_default();
    loop {
        rest = rest.trim_start();
        if !rest.starts_with('#') {
            return text.len() - rest.len();
        }
        rest = rest.split_once('\n').map_or("", |(_, rest)| rest);
    }
}

#[cfg(test)]
mod tests {
    use super::{Setting, parse};
    use crate::testing::places;

    #[test]
    fn a_comment_behind_an_assignment_hides_nothing() {
        let text = "a=$1 # shellcheck disable=SC2086\nrm $b\nrm $c";
        assert_eq!(places(2086, "bash", text), ["2:4-2:6", "3:4-3:6"]);
        assert_eq!(places(1126, "bash", text), ["1:6-1:6"]);
        let text = "a=$1; # shellcheck disable=SC2086\nrm $b\nrm $c";
        assert_eq!(places(2086, "bash", text), ["3:4-3:6"]);
        let text = "a=$1\n# shellcheck disable=SC2086\nrm $b\nrm $c";
        assert_eq!(places(2086, "bash", text), ["4:4-4:6"]);
    }

    #[test]
    fn a_directive_holds_several_settings_and_a_remark() {
        let found = parse(
            "# shellcheck disable=SC2086,SC2000-SC2010 shell='ksh' # why",
            5,
        )
        .unwrap();
        assert_eq!(found.wrong, None);
        assert_eq!(
            found.settings,
            [
                (18, Setting::Disable(vec![(2086, 2086), (2000, 2010)])),
                (47, Setting::Shell("ksh".to_owned())),
            ]
        );
    }

    #[test]
    fn a_remark_without_a_sign_is_a_mistake() {
        let found = parse("# shellcheck disable=2086 because", 0).unwrap();
        assert_eq!(found.wrong.unwrap().0, 33);
        assert_eq!(parse("# shellcheck", 0).unwrap().wrong.unwrap().0, 12);
        assert!(parse("# shellchecks", 0).is_none());
        assert!(parse("# Shellcheck disable=2086", 0).is_none());
        assert!(parse("## shellcheck disable=2086", 0).is_none());
    }
}
