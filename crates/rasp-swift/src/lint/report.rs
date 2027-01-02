use std::borrow::Cow;
use std::ops::Range;

use rustc_hash::FxHashMap;

use super::file::{File, Location};
use super::options::Severity;
use super::written::Brace;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Layout {
    Always,
    Kept(Range<usize>),
    KeptBrace(Brace),
    Wrapped(Range<usize>),
}

pub type Accepted = FxHashMap<Location, Layout>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    pub rule: Cow<'static, str>,
    pub severity: Severity,
    pub location: Location,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub location: Location,
    pub start: usize,
    pub end: usize,
    pub text: String,
}

pub struct Report<'r, 'a> {
    file: &'r File<'a>,
    rule: &'static str,
    pub severity: Severity,
    pub violations: Vec<Violation>,
    pub edits: Vec<Edit>,
    pub written_by_formatter: Accepted,
}

impl<'r, 'a> Report<'r, 'a> {
    pub fn new(file: &'r File<'a>, rule: &'static str, severity: Severity) -> Self {
        Self {
            file,
            rule,
            severity,
            violations: Vec::new(),
            edits: Vec::new(),
            written_by_formatter: Accepted::default(),
        }
    }

    pub fn at(&mut self, position: usize, reason: impl Into<String>) {
        self.at_with(position, self.severity, reason);
    }

    pub fn at_with(&mut self, position: usize, severity: Severity, reason: impl Into<String>) {
        self.location(self.file.location(position), severity, reason);
    }

    pub fn line(&mut self, line: usize, reason: impl Into<String>) {
        self.line_with(line, self.severity, reason);
    }

    pub fn line_with(&mut self, line: usize, severity: Severity, reason: impl Into<String>) {
        let location = Location {
            line,
            character: None,
        };
        self.location(location, severity, reason);
    }

    pub fn location(&mut self, location: Location, severity: Severity, reason: impl Into<String>) {
        self.violations.push(Violation {
            rule: self.rule.into(),
            severity,
            location,
            reason: reason.into(),
        });
    }

    pub fn accept_from_formatter(&mut self, violation: usize, layout: Layout) {
        _ = self
            .written_by_formatter
            .insert(self.file.location(violation), layout);
    }

    pub fn edit(&mut self, violation: usize, range: Range<usize>, text: impl Into<String>) {
        self.edits.push(Edit {
            location: self.file.location(violation),
            start: range.start,
            end: range.end,
            text: text.into(),
        });
    }
}
