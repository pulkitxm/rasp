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
        let lists = self.tree.children(declaration);
        let lists =
            lists.filter(|at| matches!(self.kind(*at), Kind::Modifiers | Kind::Annotations));
        let all = lists.flat_map(|list| self.tree.children(list));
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

    pub fn add(&mut self, check: impl FnOnce(&File<'_>, &mut Vec<Finding>)) {
        check(self.file, &mut self.findings);
    }

    pub fn run(&mut self, rule: fn(&File<'_>, &mut Vec<Finding>)) {
        rule(self.file, &mut self.findings);
    }

    pub fn into_findings(self) -> Vec<Finding> {
        self.findings
    }
}
