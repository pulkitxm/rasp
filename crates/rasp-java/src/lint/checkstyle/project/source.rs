use super::super::tree::{Kind, Ref, Tree};
use crate::lint::{File, Finding};

pub struct Source<'f, 's> {
    pub file: &'f File<'s>,
    pub tree: Tree,
}

pub struct Found<'f> {
    file: &'f File<'f>,
    findings: Vec<Finding>,
}

impl<'f, 's> Source<'f, 's> {
    pub fn new(file: &'f File<'s>) -> Self {
        Self {
            file,
            tree: Tree::new(file),
        }
    }

    pub fn kind(&self, at: Ref) -> Kind {
        self.tree.kind(at)
    }

    pub fn text(&self, at: Ref) -> &'s str {
        self.tree.text(self.file, at)
    }

    pub fn start(&self, at: Ref) -> u32 {
        self.tree[at].start
    }

    pub fn end(&self, at: Ref) -> u32 {
        self.tree[at].end
    }

    pub fn line(&self, at: Ref) -> u32 {
        self.file.line(self.start(at))
    }

    pub fn first(&self, at: Ref) -> Option<Ref> {
        self.tree[at].first
    }

    pub fn last(&self, at: Ref) -> Option<Ref> {
        self.tree[at].last
    }

    pub fn deep_last(&self, at: Ref) -> Ref {
        std::iter::successors(Some(at), |at| self.last(*at))
            .last()
            .unwrap_or(at)
    }

    pub fn next(&self, at: Ref) -> Option<Ref> {
        self.tree[at].next
    }

    pub fn previous(&self, at: Ref) -> Option<Ref> {
        self.tree[at].previous
    }

    pub fn char_before(&self, at: u32) -> Option<char> {
        let before = self.file.text(0, at).chars().next_back();
        before.filter(|c| !matches!(c, '\n' | '\r'))
    }

    pub fn char_after(&self, end: u32) -> Option<char> {
        let after = self.file.source.get(end as usize..)?.chars().next();
        after.filter(|c| !matches!(c, '\n' | '\r'))
    }

    pub fn is_spaced_before(&self, at: u32) -> bool {
        self.char_before(at).is_some_and(is_space)
    }

    pub fn is_spaced_after(&self, end: u32) -> bool {
        self.char_after(end).is_some_and(is_space)
    }

    pub fn starts_line(&self, at: u32) -> bool {
        let before = self.file.text(0, at).chars().rev();
        Self::ends_with_line(before)
    }

    pub fn ends_line(&self, end: u32) -> bool {
        let after = self.file.source.get(end as usize..).unwrap_or_default();
        Self::ends_with_line(after.chars())
    }

    fn ends_with_line(mut chars: impl Iterator<Item = char>) -> bool {
        chars
            .find(|c| matches!(c, '\n' | '\r') || !is_space(*c))
            .is_none_or(|c| matches!(c, '\n' | '\r'))
    }

    pub fn parent(&self, at: Ref) -> Option<Ref> {
        self.tree[at].parent
    }

    pub fn parent_kind(&self, at: Ref) -> Option<Kind> {
        self.parent(at).map(|parent| self.kind(parent))
    }

    pub fn is(&self, at: Option<Ref>, kind: Kind) -> bool {
        at.is_some_and(|at| self.kind(at) == kind)
    }

    pub fn child(&self, at: Ref, kind: Kind) -> Option<Ref> {
        self.tree.child(at, kind)
    }

    pub fn has(&self, at: Ref, kind: Kind) -> bool {
        self.child(at, kind).is_some()
    }

    pub fn has_modifier(&self, declaration: Ref, modifier: Kind) -> bool {
        self.child(declaration, Kind::Modifiers)
            .is_some_and(|modifiers| self.has(modifiers, modifier))
    }

    pub fn name(&self, declaration: Ref) -> &'s str {
        self.child(declaration, Kind::Ident)
            .map_or("", |name| self.text(name))
    }
}

impl<'f> Found<'f> {
    pub fn new(file: &'f File<'f>) -> Self {
        Self {
            file,
            findings: Vec::new(),
        }
    }

    pub fn node(&mut self, source: &Source<'_, '_>, at: Ref, message: impl Into<String>) {
        self.token(source.start(at), message);
    }

    pub fn token(&mut self, at: u32, message: impl Into<String>) {
        self.findings
            .push(self.file.token_finding("", at, message.into()));
    }

    pub fn text(&mut self, at: u32, message: impl Into<String>) {
        self.findings
            .push(self.file.finding("", at, message.into()));
    }

    pub fn line(&mut self, line: u32, message: impl Into<String>) {
        self.findings.push(Finding {
            line,
            column: None,
            rule: "",
            message: message.into(),
        });
    }

    pub fn run(&mut self, rule: fn(&File<'_>, &mut Vec<Finding>)) {
        rule(self.file, &mut self.findings);
    }

    pub fn into_findings(self) -> Vec<Finding> {
        self.findings
    }
}

pub fn is_space(c: char) -> bool {
    matches!(c, '\u{1c}'..='\u{1f}')
        || (c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}'))
}
