use crate::file::{Comment, SourceFile};
use crate::ruby_regex::Regexp;
use crate::source::{Range, Source};

const MODES: &str = "disable-next|enable-next|todo-next|disable|enable|todo|push|next|pop";

crate::regexes! {
    MARKER = r"\A#\s*rubocop\s*:\s*";
    DIRECTIVE = r"#\s*rubocop\s*:\s*((?:disable-next|enable-next|todo-next|disable|enable|todo|push|next|pop))\b(?:\s+(all|(?:([A-Za-z]\w+/)*(?:[A-Za-z]\w+)\s*,\s*)*([A-Za-z]\w+/)*(?:[A-Za-z]\w+))|\s+([+\-](?:[A-Za-z]\w+/)*[A-Za-z]\w+(?:\s+[+\-](?:[A-Za-z]\w+/)*[A-Za-z]\w+)*))?";
    STANDARD_DIRECTIVE = r"#\s*(?:standard|rubocop)\s*:\s*((?:disable|enable|todo))\b(?:\s+(all|(?:([A-Za-z]\w+/)*(?:[A-Za-z]\w+)\s*,\s*)*([A-Za-z]\w+/)*(?:[A-Za-z]\w+))|\s+([+\-](?:[A-Za-z]\w+/)*[A-Za-z]\w+(?:\s+[+\-](?:[A-Za-z]\w+/)*[A-Za-z]\w+)*))?";
    WITHOUT_NAME = r"\A#\s*rubocop\s*:\s*((?:disable-next|enable-next|todo-next|disable|enable|todo|push|next|pop))\b\s*\z";
    ONLY_HASH = r"\A#\s*\z";
}

pub trait Registry {
    fn names(&self) -> &[&'static str];

    fn is_department(&self, name: &str) -> bool {
        self.names()
            .iter()
            .any(|cop| cop.rsplit_once('/').is_some_and(|(dept, _)| dept == name))
    }

    fn names_for_department(&self, name: &str) -> Vec<&'static str> {
        self.names()
            .iter()
            .copied()
            .filter(|cop| cop.rsplit_once('/').is_some_and(|(dept, _)| dept == name))
            .collect()
    }

    fn qualified_cop_name(&self, name: &str) -> String {
        let name = name.trim();
        if name.contains('/') || self.names().contains(&name) {
            return name.to_owned();
        }
        let mut found = self
            .names()
            .iter()
            .filter(|cop| cop.rsplit_once('/').is_some_and(|(_, base)| base == name));
        match (found.next(), found.next()) {
            (Some(cop), None) => (*cop).to_owned(),
            _ => name.to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Disable,
    Enable,
    Todo,
    Push,
    Pop,
    DisableNext,
    TodoNext,
    EnableNext,
    Next,
}

impl Mode {
    fn parse(name: &str) -> Option<Self> {
        debug_assert!(MODES.contains(name));
        Some(match name {
            "disable" => Self::Disable,
            "enable" => Self::Enable,
            "todo" => Self::Todo,
            "push" => Self::Push,
            "pop" => Self::Pop,
            "disable-next" => Self::DisableNext,
            "todo-next" => Self::TodoNext,
            "enable-next" => Self::EnableNext,
            "next" => Self::Next,
            _ => return None,
        })
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Disable => "disable",
            Self::Enable => "enable",
            Self::Todo => "todo",
            Self::Push => "push",
            Self::Pop => "pop",
            Self::DisableNext => "disable-next",
            Self::TodoNext => "todo-next",
            Self::EnableNext => "enable-next",
            Self::Next => "next",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Directive<'a> {
    pub comment: Comment<'a>,
    pub mode: Option<Mode>,
    pub cops: Option<&'a str>,
    begin: usize,
    end: usize,
    found: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Occurrence<'a> {
    pub mode: &'a str,
    pub cops: &'a str,
    pub begin: usize,
    pub end: usize,
}

const LINT_EXCLUDED: [&str; 2] = ["Lint/RedundantCopDisableDirective", "Lint/Syntax"];

fn pattern(src: &Source) -> &'static Regexp {
    if src.has_standard_directives {
        &STANDARD_DIRECTIVE
    } else {
        &DIRECTIVE
    }
}

pub(crate) fn may_have_directives(text: &str, has_standard: bool) -> bool {
    text.contains("rubocop") || (has_standard && text.contains("standard"))
}

impl<'a> Directive<'a> {
    #[must_use]
    pub fn new(comment: Comment<'a>) -> Self {
        let text = comment.text();
        let found = pattern(comment.range.src).captures(text);
        let whole = found.as_ref().and_then(|c| c.get(0));
        let (begin, end) = whole.map_or((0, 0), |m| {
            (
                text[..m.start()].chars().count(),
                text[..m.end()].chars().count(),
            )
        });
        let valid = whole.is_some_and(|m| !ONLY_HASH.is_match(&text[..m.start()]));
        let captures = found.as_ref().filter(|_| valid);
        Self {
            comment,
            mode: captures
                .and_then(|c| c.get(1))
                .and_then(|m| Mode::parse(m.as_str())),
            cops: captures
                .and_then(|c| c.get(2).or_else(|| c.get(5)))
                .map(|m| m.as_str()),
            begin,
            end,
            found: whole.is_some(),
        }
    }

    fn tail(&self) -> &'a str {
        let text = self.comment.text();
        text.char_indices()
            .nth(self.end)
            .map_or("", |(at, _)| text[at..].trim_start())
    }

    #[must_use]
    pub fn after_marker(&self) -> &'a str {
        let text = self.comment.text();
        MARKER
            .find(text)
            .map_or(text, |marker| &text[marker.end()..])
    }

    #[must_use]
    pub fn reason(&self) -> Option<&'a str> {
        self.mode?;
        let reason = self.tail().strip_prefix("--")?.trim();
        (!reason.is_empty()).then_some(reason)
    }

    #[must_use]
    pub fn occurrences(&self) -> Vec<Occurrence<'a>> {
        let text = self.comment.text();
        let mut all: Vec<_> = pattern(self.comment.range.src)
            .captures_iter(text)
            .filter_map(|captures| {
                let whole = captures.get(0)?;
                Some(Occurrence {
                    mode: captures.get(1)?.as_str(),
                    cops: captures.get(2).map_or("", |cops| cops.as_str()),
                    begin: whole.start(),
                    end: whole.end(),
                })
            })
            .collect();
        if self.reason().is_some() {
            let first = all.first().map(|occurrence| occurrence.begin);
            all.retain(|occurrence| {
                Some(occurrence.begin) == first || text[occurrence.end..].trim().is_empty()
            });
        }
        all
    }

    #[must_use]
    pub fn starts_with_marker(&self) -> bool {
        MARKER.is_match(self.comment.text())
    }

    #[must_use]
    pub fn is_missing_cop_name(&self) -> bool {
        !self.is_push() && !self.is_pop() && WITHOUT_NAME.is_match(self.comment.text())
    }

    #[must_use]
    pub fn is_malformed(&self) -> bool {
        if !self.starts_with_marker() || self.mode.is_none() {
            return true;
        }
        if self.is_missing_cop_name() || self.has_invalid_signed_args() {
            return true;
        }
        let tail = self.tail();
        !(tail.is_empty() || tail.starts_with("--"))
    }

    #[must_use]
    pub fn has_invalid_signed_args(&self) -> bool {
        match (self.mode, self.cops) {
            (Some(Mode::Pop), Some(cops)) => !cops.is_empty(),
            (Some(Mode::Push | Mode::Next), Some(cops)) => cops
                .split_whitespace()
                .any(|name| !name.starts_with(['+', '-'])),
            _ => false,
        }
    }

    #[must_use]
    pub fn is_single_line(&self) -> bool {
        !self.found || self.begin != 0
    }

    #[must_use]
    pub fn range(&self) -> Range<'a> {
        let range = self.comment.range;
        range
            .src
            .range(range.begin_pos() + self.begin, range.begin_pos() + self.end)
    }

    #[must_use]
    pub fn range_with_reason(&self) -> Range<'a> {
        if self.tail().starts_with("--") {
            self.range().with_end(self.comment.range.end_pos())
        } else {
            self.range()
        }
    }

    #[must_use]
    pub fn is_disabled(&self) -> bool {
        matches!(self.mode, Some(Mode::Disable | Mode::Todo)) || self.is_disable_next()
    }
    #[must_use]
    pub fn is_disable_next(&self) -> bool {
        matches!(self.mode, Some(Mode::DisableNext | Mode::TodoNext))
    }
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        matches!(self.mode, Some(Mode::Enable | Mode::EnableNext))
    }
    #[must_use]
    pub fn is_enable_next(&self) -> bool {
        self.mode == Some(Mode::EnableNext)
    }
    #[must_use]
    pub fn is_push(&self) -> bool {
        self.mode == Some(Mode::Push)
    }
    #[must_use]
    pub fn is_pop(&self) -> bool {
        self.mode == Some(Mode::Pop)
    }
    #[must_use]
    pub fn is_next(&self) -> bool {
        self.mode == Some(Mode::Next)
    }
    #[must_use]
    pub fn is_all_cops(&self) -> bool {
        self.cops == Some("all")
    }
    #[must_use]
    pub fn is_enabled_all(&self) -> bool {
        !self.is_disabled() && self.is_all_cops()
    }
    #[must_use]
    pub fn is_disabled_all(&self) -> bool {
        self.is_disabled() && self.is_all_cops()
    }

    #[must_use]
    pub fn raw_cop_names(&self) -> Vec<&'a str> {
        self.cops
            .into_iter()
            .flat_map(|cops| cops.split(','))
            .map(str::trim_start)
            .collect()
    }

    #[must_use]
    pub fn department_names(&self, registry: &dyn Registry) -> Vec<&'a str> {
        self.raw_cop_names()
            .into_iter()
            .filter(|name| registry.is_department(name))
            .collect()
    }

    #[must_use]
    pub fn is_in_department(&self, cop: &str, registry: &dyn Registry) -> bool {
        self.department_names(registry)
            .iter()
            .any(|department| cop.starts_with(department))
            && !self.raw_cop_names().contains(&cop)
    }

    #[must_use]
    pub fn is_same_list(&self, cops: &[&str], registry: &dyn Registry) -> bool {
        let sorted = |mut names: Vec<String>| {
            names.sort_unstable();
            names.dedup();
            names
        };
        let own = if self.is_all_cops() {
            vec!["all".to_owned()]
        } else {
            self.cop_names(registry)
        };
        sorted(own) == sorted(cops.iter().map(|&cop| cop.to_owned()).collect())
    }

    #[must_use]
    pub fn position_of(&self, name: &str) -> Option<usize> {
        let text = self.comment.text();
        text.match_indices(name)
            .find(|(at, _)| {
                !text[at + name.len()..]
                    .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            })
            .map(|(at, _)| text[..at].chars().count())
    }

    #[must_use]
    pub fn cop_names(&self, registry: &dyn Registry) -> Vec<String> {
        let expand = |names: Vec<&'static str>| {
            names
                .into_iter()
                .filter(|name| !LINT_EXCLUDED.contains(name))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        if self.is_all_cops() {
            return expand(registry.names().to_vec());
        }
        self.raw_cop_names()
            .into_iter()
            .flat_map(|name| {
                if registry.is_department(name) {
                    expand(registry.names_for_department(name))
                } else {
                    vec![name.to_owned()]
                }
            })
            .filter(|name| name != "Lint/Syntax")
            .collect()
    }

    #[must_use]
    pub fn signed_args(&self) -> Vec<(char, &'a str)> {
        if !self.is_push() && !self.is_next() {
            return Vec::new();
        }
        self.cops
            .into_iter()
            .flat_map(str::split_whitespace)
            .filter_map(|spec| {
                let sign = spec.chars().next()?;
                matches!(sign, '+' | '-').then(|| (sign, &spec[1..]))
            })
            .collect()
    }

    #[must_use]
    pub fn directive_count(&self) -> usize {
        if self.is_push() || self.is_next() {
            self.signed_args().len()
        } else {
            self.raw_cop_names().len()
        }
    }

    #[must_use]
    pub fn line(&self) -> usize {
        self.comment.line()
    }
}

#[must_use]
pub fn directives<'a>(file: &SourceFile<'a>) -> Vec<Directive<'a>> {
    if !may_have_directives(&file.src.raw, file.src.has_standard_directives) {
        return Vec::new();
    }
    file.comments
        .iter()
        .map(|&comment| Directive::new(comment))
        .collect()
}

#[must_use]
pub fn before_directive<'a>(src: &Source, line: &'a str) -> &'a str {
    pattern(src)
        .find(line)
        .map_or(line, |found| &line[..found.start()])
}
