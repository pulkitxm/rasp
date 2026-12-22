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

    pub fn raw_column(&self, at: u32) -> usize {
        let index = self.file.line_index(at);
        let start = self.file.line_start(index);
        if self.file.is_plain(index) {
            return at as usize - start;
        }
        self.file.source[start..at as usize].chars().count()
    }

    pub fn leftmost(&self, at: Ref) -> u32 {
        let mut start = self.start(at);
        let mut left = Some(at);
        while let Some(at) = left {
            start = start.min(self.start(at));
            left = self
                .children(at)
                .find(|child| self.start(*child) < self.end(*child) || self.has_children(*child));
        }
        start
    }

    pub fn deepest(&self, at: Ref) -> Ref {
        let last = std::iter::successors(Some(at), |at| self.last(*at)).last();
        last.unwrap_or(at)
    }

    pub fn has_children(&self, at: Ref) -> bool {
        self.first(at).is_some()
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

    pub fn children(&self, at: Ref) -> impl Iterator<Item = Ref> {
        self.tree.children(at)
    }

    pub fn all(&self, kind: Kind) -> impl Iterator<Item = Ref> {
        self.tree.walk().filter(move |at| self.kind(*at) == kind)
    }

    pub fn count(&self, at: Ref, kind: Kind) -> usize {
        let children = self.children(at);
        children.filter(|child| self.kind(*child) == kind).count()
    }

    pub fn above(&self, at: Ref, kinds: &[Kind]) -> Option<Ref> {
        let mut above = self.tree.ancestors(at);
        above.find(|above| kinds.contains(&self.kind(*above)))
    }

    pub fn dotted(&self, at: Ref) -> String {
        let mut names = Vec::new();
        let mut left = Some(at);
        while let Some(at) = left {
            if self.kind(at) != Kind::Dot {
                names.push(self.text(at));
                break;
            }
            let own = self
                .children(at)
                .filter(|child| self.kind(*child) == Kind::Ident);
            names.extend(own.last().map(|name| self.text(name)));
            if self.has(at, Kind::Annotations) {
                names.push("@");
            }
            left = self.first(at);
        }
        names.reverse();
        names.join(".")
    }

    pub fn doc_before(&self, at: u32) -> Option<&'s str> {
        let start = self.file.previous(at).map_or(0, |token| token.end);
        let comments = &self.file.lexed.comments;
        let first = comments.partition_point(|comment| comment.start < start);
        let last = comments.partition_point(|comment| comment.start < at);
        let comments = comments.get(first..last).unwrap_or_default().iter();
        comments.rev().find_map(|comment| {
            let text = self.file.text(comment.start, comment.end);
            let text = text.strip_prefix("/*")?.strip_suffix("*/")?;
            text.starts_with('*').then_some(text)
        })
    }

    pub fn annotations(&self, declaration: Ref) -> impl Iterator<Item = Ref> {
        let all = self.children(declaration);
        let lists = all.filter(|at| matches!(self.kind(*at), Kind::Modifiers | Kind::Annotations));
        lists
            .flat_map(|list| self.children(list))
            .filter(|at| self.kind(*at) == Kind::Annotation)
    }

    pub fn annotation_name(&self, annotation: Ref) -> String {
        let name = self.first(annotation).and_then(|at| self.next(at));
        name.map_or(String::new(), |name| self.dotted(name))
    }

    pub fn is_annotated(&self, declaration: Ref, names: &[String]) -> bool {
        self.annotations(declaration)
            .any(|at| names.contains(&self.annotation_name(at)))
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

    pub fn append(&mut self, rule: impl FnOnce(&mut Vec<Finding>)) {
        rule(&mut self.findings);
    }

    pub fn into_findings(self) -> Vec<Finding> {
        self.findings
    }
}
