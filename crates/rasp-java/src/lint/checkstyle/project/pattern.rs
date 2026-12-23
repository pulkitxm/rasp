mod class;
mod translate;

use std::sync::OnceLock;

use fancy_regex::{Regex, RegexBuilder};
use translate::{Flags, Shape, Translated, translate};

const STEPS: usize = 50_000_000;

#[derive(Debug, Clone, Default)]
pub struct Pattern(Option<Box<Compiled>>);

#[derive(Debug, Clone)]
struct Compiled {
    java: String,
    flags: Flags,
    any: Regex,
    has_boundary: bool,
    line: OnceLock<Option<Fast>>,
    unix: OnceLock<Option<Fast>>,
    whole: OnceLock<Option<Regex>>,
}

#[derive(Debug, Clone)]
struct Fast {
    regex: Regex,
    checks_end: bool,
}

pub(crate) struct Matches<'p, 't> {
    pattern: &'p Pattern,
    text: &'t str,
    from: Option<usize>,
}

impl Iterator for Matches<'_, '_> {
    type Item = (usize, usize);

    fn next(&mut self) -> Option<(usize, usize)> {
        let found = self.pattern.find(self.text, self.from?);
        self.from = found.and_then(|found| after(self.text, found));
        found
    }
}

pub(super) fn after(text: &str, (start, end): (usize, usize)) -> Option<usize> {
    if start < end {
        return Some(end);
    }
    let next = text.get(end..)?.chars().next()?;
    Some(end + next.len_utf8())
}

fn compile(text: &str) -> Option<Regex> {
    RegexBuilder::new(text).backtrack_limit(STEPS).build().ok()
}

impl Fast {
    fn new(translated: Option<Translated>) -> Option<Self> {
        let translated = translated.filter(|new| !new.has_caret || !new.has_lookaround)?;
        Some(Self {
            regex: compile(&translated.text)?,
            checks_end: translated.has_caret,
        })
    }
}

impl Compiled {
    fn regex(&self, text: &str) -> (&Regex, bool) {
        let is_plain = if self.has_boundary {
            text.is_ascii()
        } else {
            !text.contains(['\u{85}', '\u{2028}', '\u{2029}'])
        };
        if text.is_empty() || !is_plain || text.contains('\r') {
            return (&self.any, false);
        }
        let (cell, shape) = if text.contains('\n') {
            (&self.unix, Shape::Unix)
        } else {
            (&self.line, Shape::Line)
        };
        let fast = cell.get_or_init(|| Fast::new(translate(&self.java, self.flags, shape)));
        fast.as_ref()
            .map_or((&self.any, false), |fast| (&fast.regex, fast.checks_end))
    }

    fn find(&self, text: &str, from: usize) -> Option<(usize, usize)> {
        let (regex, checks_end) = self.regex(text);
        let found = regex.find_from_pos(text, from).ok()??;
        if checks_end && found.end() == text.len() {
            let found = self.any.find_from_pos(text, from).ok()??;
            return Some((found.start(), found.end()));
        }
        Some((found.start(), found.end()))
    }
}

impl Pattern {
    #[must_use]
    pub fn new(java: &str) -> Option<Self> {
        Self::with(java, "")
    }

    #[must_use]
    pub fn with(java: &str, flags: &str) -> Option<Self> {
        let flags = Flags::parse(flags)?;
        let translated = translate(java, flags, Shape::Any)?;
        Some(Self(Some(Box::new(Compiled {
            java: java.to_owned(),
            flags,
            any: compile(&translated.text)?,
            has_boundary: translated.has_boundary,
            line: OnceLock::new(),
            unix: OnceLock::new(),
            whole: OnceLock::new(),
        }))))
    }

    #[must_use]
    pub fn finds(&self, text: &str) -> bool {
        self.find(text, 0).is_some()
    }

    #[must_use]
    pub fn find(&self, text: &str, from: usize) -> Option<(usize, usize)> {
        self.0.as_ref()?.find(text, from)
    }

    #[must_use]
    pub(crate) const fn all<'p, 't>(&'p self, text: &'t str) -> Matches<'p, 't> {
        Matches {
            pattern: self,
            text,
            from: Some(0),
        }
    }

    #[must_use]
    pub fn is_match(&self, text: &str) -> bool {
        let Some(compiled) = self.0.as_ref() else {
            return false;
        };
        let whole = compiled.whole.get_or_init(|| {
            let translated = translate(&compiled.java, compiled.flags, Shape::Any)?;
            compile(&format!("\\A(?:{})\\z", translated.text))
        });
        whole
            .as_ref()
            .is_some_and(|whole| whole.is_match(text).unwrap_or(false))
    }

    #[must_use]
    pub fn group_count(&self) -> usize {
        let compiled = self.0.as_ref();
        compiled.map_or(0, |compiled| compiled.any.captures_len() - 1)
    }

    #[must_use]
    pub fn groups<'t>(&self, text: &'t str) -> Option<Vec<Option<&'t str>>> {
        let captures = self.0.as_ref()?.any.captures(text).ok()??;
        let groups = captures.iter().map(|group| Some(group?.as_str()));
        Some(groups.collect())
    }

    #[must_use]
    pub fn group(&self, text: &str, group: usize) -> Option<(usize, usize)> {
        self.group_from(text, 0, group)
    }

    #[must_use]
    pub fn group_from(&self, text: &str, from: usize, group: usize) -> Option<(usize, usize)> {
        let any = &self.0.as_ref()?.any;
        let captures = any.captures_from_pos(text, from).ok()??;
        captures
            .get(group)
            .map(|found| (found.start(), found.end()))
    }
}
