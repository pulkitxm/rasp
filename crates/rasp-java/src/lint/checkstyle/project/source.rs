use super::super::tree::{Kind, Ref, Tree};
use super::modules::{Comments, Reader};
use crate::lint::{File, Finding};
use std::cell::OnceCell;

pub struct Source<'f, 's> {
    pub file: &'f File<'s>,
    pub tree: Tree,
    readers: &'f [Reader],
    comments: OnceCell<Comments<'s>>,
}

pub struct Found<'f> {
    file: &'f File<'f>,
    findings: Vec<Finding>,
}

impl<'f, 's> Source<'f, 's> {
    pub fn new(file: &'f File<'s>, readers: &'f [Reader]) -> Self {
        Self {
            file,
            tree: Tree::new(file),
            readers,
            comments: OnceCell::new(),
        }
    }

    pub fn comments(&self) -> &Comments<'s> {
        self.comments
            .get_or_init(|| Comments::new(self, self.readers))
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

    pub fn next(&self, at: Ref) -> Option<Ref> {
        self.tree[at].next
    }

    pub fn previous(&self, at: Ref) -> Option<Ref> {
        self.tree[at].previous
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

    pub fn leading(&self, at: Ref) -> u32 {
        let mut start = self.start(at);
        let mut node = at;
        let is_real =
            |child: &Ref| self.first(*child).is_some() || self.start(*child) < self.end(*child);
        while let Some(child) = self.tree.children(node).find(is_real) {
            start = start.min(self.start(child));
            node = child;
        }
        start
    }

    pub fn annotations(&self, declaration: Ref) -> impl Iterator<Item = String> {
        let modifiers = self.child(declaration, Kind::Modifiers).into_iter();
        let all = modifiers.flat_map(|modifiers| self.tree.children(modifiers));
        let all = all.filter(|at| self.kind(*at) == Kind::Annotation);
        all.filter_map(|at| {
            let name = |at: &Ref| matches!(self.kind(*at), Kind::Ident | Kind::Dot);
            self.tree
                .children(at)
                .find(name)
                .map(|name| self.dotted(name))
        })
    }

    pub fn has_annotation(&self, declaration: Ref, names: &[String]) -> bool {
        !names.is_empty()
            && self
                .annotations(declaration)
                .any(|name| names.contains(&name))
    }

    pub fn has_modifier(&self, declaration: Ref, modifier: Kind) -> bool {
        self.child(declaration, Kind::Modifiers)
            .is_some_and(|modifiers| self.has(modifiers, modifier))
    }

    pub fn dotted(&self, name: Ref) -> String {
        let names = std::iter::successors(Some(name), |at| self.first(*at));
        let names = names.filter_map(|at| match self.kind(at) {
            Kind::Dot => self.last(at).map(|last| self.text(last)),
            _ => Some(self.text(at)),
        });
        let names: Vec<&str> = names.collect();
        names.into_iter().rev().collect::<Vec<_>>().join(".")
    }

    pub fn name(&self, declaration: Ref) -> &'s str {
        self.child(declaration, Kind::Ident)
            .map_or("", |name| self.text(name))
    }

    pub fn line_count(&self) -> usize {
        let count = self.file.line_count();
        let last = count - 1;
        count - usize::from(self.file.line_start(last) == self.file.source.len())
    }

    pub fn lines(&self) -> impl Iterator<Item = (u32, &'s str)> {
        (1..).zip((0..self.line_count()).map(|index| self.file.line_text(index)))
    }

    pub fn full_name(&self, at: Ref) -> Vec<Ref> {
        let mut parts = Vec::new();
        let mut next = self.name_part(at);
        while let Some(part) = next {
            if self.kind(part) == Kind::Dot {
                parts.extend(self.last_part(part));
                next = self.name_part(part);
            } else {
                parts.push(part);
                break;
            }
        }
        parts.reverse();
        parts
    }

    fn name_part(&self, at: Ref) -> Option<Ref> {
        let mut children = self.tree.children(at);
        children.find(|child| matches!(self.kind(*child), Kind::Dot | Kind::Ident))
    }

    fn last_part(&self, dot: Ref) -> Option<Ref> {
        let mut children = self.tree.children(dot).skip(1);
        children.find(|child| matches!(self.kind(*child), Kind::Ident | Kind::Star))
    }

    pub fn join(&self, name: &[Ref]) -> String {
        let parts: Vec<&str> = name.iter().map(|part| self.text(*part)).collect();
        parts.join(".")
    }

    pub fn annotations(&self, declaration: Ref) -> impl Iterator<Item = Ref> {
        let modifiers = self.child(declaration, Kind::Modifiers);
        let all = modifiers.into_iter().flat_map(|at| self.tree.children(at));
        all.filter(|at| self.kind(*at) == Kind::Annotation)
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
