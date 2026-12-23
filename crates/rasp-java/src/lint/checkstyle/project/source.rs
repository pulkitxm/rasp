use super::super::tree::{Kind, Ref, Tree};
use super::modules::{Comments, Reader};
use super::xpath::Document;
use crate::lint::{File, Finding};
use crate::text::span;
use crate::token::SyntaxError;
use std::cell::OnceCell;

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
pub(crate) struct Source<'f, 's> {
    pub file: &'f File<'s>,
    pub tree: Tree,
    pub is_first: bool,
    has_comments: bool,
    readers: &'f [Reader],
    comments: OnceCell<Comments<'s>>,
    document: OnceCell<Option<Document>>,
}

pub(super) struct Found<'f> {
    file: &'f File<'f>,
    findings: Vec<Finding>,
    unsure: Option<SyntaxError>,
}

impl<'f, 's> Source<'f, 's> {
    pub(crate) fn new(file: &'f File<'s>, readers: &'f [Reader], has_comments: bool) -> Self {
        Self {
            file,
            tree: Tree::new(file),
            is_first: false,
            has_comments,
            readers,
            comments: OnceCell::new(),
            document: OnceCell::new(),
        }
    }

    pub(crate) fn document(&self) -> Option<&Document> {
        let document = self
            .document
            .get_or_init(|| Document::new(self, self.has_comments));
        document.as_ref()
    }

    pub(crate) fn comments(&self) -> &Comments<'s> {
        self.comments
            .get_or_init(|| Comments::new(self, self.readers))
    }

    pub(crate) fn kind(&self, at: Ref) -> Kind {
        self.tree.kind(at)
    }

    pub(crate) fn text(&self, at: Ref) -> &'s str {
        self.tree.text(self.file, at)
    }

    pub(crate) fn start(&self, at: Ref) -> u32 {
        self.tree[at].start
    }

    pub(crate) fn end(&self, at: Ref) -> u32 {
        self.tree[at].end
    }

    pub(crate) fn line(&self, at: Ref) -> u32 {
        self.file.line(self.start(at))
    }

    pub(crate) fn raw_column(&self, at: u32) -> usize {
        let index = self.file.line_index(at);
        let start = self.file.line_start(index);
        if self.file.is_plain(index) {
            return at as usize - start;
        }
        span(self.file.source, start, at as usize).chars().count()
    }

    pub(crate) fn leftmost(&self, at: Ref) -> u32 {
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

    pub(crate) fn deepest(&self, at: Ref) -> Ref {
        let last = std::iter::successors(Some(at), |at| self.last(*at)).last();
        last.unwrap_or(at)
    }

    pub(crate) fn has_children(&self, at: Ref) -> bool {
        self.first(at).is_some()
    }

    pub(crate) fn first(&self, at: Ref) -> Option<Ref> {
        self.tree[at].first
    }

    pub(crate) fn last(&self, at: Ref) -> Option<Ref> {
        self.tree[at].last
    }

    pub(crate) fn deep_last(&self, at: Ref) -> Ref {
        std::iter::successors(Some(at), |at| self.last(*at))
            .last()
            .unwrap_or(at)
    }

    pub(crate) fn next(&self, at: Ref) -> Option<Ref> {
        self.tree[at].next
    }

    pub(crate) fn previous(&self, at: Ref) -> Option<Ref> {
        self.tree[at].previous
    }

    pub(crate) fn char_before(&self, at: u32) -> Option<char> {
        let before = self.file.text(0, at).chars().next_back();
        before.filter(|c| !matches!(c, '\n' | '\r'))
    }

    pub(crate) fn char_after(&self, end: u32) -> Option<char> {
        let after = self.file.source.get(end as usize..)?.chars().next();
        after.filter(|c| !matches!(c, '\n' | '\r'))
    }

    pub(crate) fn is_spaced_before(&self, at: u32) -> bool {
        self.char_before(at).is_some_and(is_space)
    }

    pub(crate) fn starts_line(&self, at: u32) -> bool {
        let before = self.file.text(0, at).chars().rev();
        Self::ends_with_line(before)
    }

    pub(crate) fn ends_line(&self, end: u32) -> bool {
        let after = self.file.source.get(end as usize..).unwrap_or_default();
        Self::ends_with_line(after.chars())
    }

    fn ends_with_line(mut chars: impl Iterator<Item = char>) -> bool {
        chars
            .find(|c| matches!(c, '\n' | '\r') || !is_space(*c))
            .is_none_or(|c| matches!(c, '\n' | '\r'))
    }

    pub(crate) fn parent(&self, at: Ref) -> Option<Ref> {
        self.tree[at].parent
    }

    pub(crate) fn parent_kind(&self, at: Ref) -> Option<Kind> {
        self.parent(at).map(|parent| self.kind(parent))
    }

    pub(crate) fn is(&self, at: Option<Ref>, kind: Kind) -> bool {
        at.is_some_and(|at| self.kind(at) == kind)
    }

    pub(crate) fn child(&self, at: Ref, kind: Kind) -> Option<Ref> {
        self.tree.child(at, kind)
    }

    pub(crate) fn has(&self, at: Ref, kind: Kind) -> bool {
        self.child(at, kind).is_some()
    }

    pub(crate) fn children(&self, at: Ref) -> impl Iterator<Item = Ref> {
        self.tree.children(at)
    }

    pub(crate) fn all(&self, kind: Kind) -> impl Iterator<Item = Ref> {
        self.tree.walk().filter(move |at| self.kind(*at) == kind)
    }

    pub(crate) fn count(&self, at: Ref, kind: Kind) -> usize {
        let children = self.children(at);
        children.filter(|child| self.kind(*child) == kind).count()
    }

    pub(crate) fn above(&self, at: Ref, kinds: &[Kind]) -> Option<Ref> {
        let mut above = self.tree.ancestors(at);
        above.find(|above| kinds.contains(&self.kind(*above)))
    }

    pub(crate) fn dotted(&self, at: Ref) -> String {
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

    pub(crate) fn doc_before(&self, at: u32) -> Option<&'s str> {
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

    pub(crate) fn annotations(&self, declaration: Ref) -> impl Iterator<Item = Ref> {
        let all = self.children(declaration);
        let lists = all.filter(|at| matches!(self.kind(*at), Kind::Modifiers | Kind::Annotations));
        lists
            .flat_map(|list| self.children(list))
            .filter(|at| self.kind(*at) == Kind::Annotation)
    }

    pub(crate) fn annotation_name(&self, annotation: Ref) -> String {
        let name = self.first(annotation).and_then(|at| self.next(at));
        name.map_or(String::new(), |name| self.dotted(name))
    }

    pub(crate) fn is_annotated(&self, declaration: Ref, names: &[String]) -> bool {
        self.annotations(declaration)
            .any(|at| names.contains(&self.annotation_name(at)))
    }

    pub(crate) fn has_modifier(&self, declaration: Ref, modifier: Kind) -> bool {
        self.child(declaration, Kind::Modifiers)
            .is_some_and(|modifiers| self.has(modifiers, modifier))
    }

    pub(crate) fn name(&self, declaration: Ref) -> &'s str {
        self.child(declaration, Kind::Ident)
            .map_or("", |name| self.text(name))
    }

    pub(crate) fn line_count(&self) -> usize {
        let count = self.file.line_count();
        let last = count - 1;
        count - usize::from(self.file.line_start(last) == self.file.source.len())
    }

    pub(crate) fn lines(&self) -> impl Iterator<Item = (u32, &'s str)> {
        (1..).zip((0..self.line_count()).map(|index| self.file.line_text(index)))
    }

    pub(crate) fn full_name(&self, at: Ref) -> Vec<Ref> {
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

    pub(crate) fn join(&self, name: &[Ref]) -> String {
        let parts: Vec<&str> = name.iter().map(|part| self.text(*part)).collect();
        parts.join(".")
    }
}

impl<'f> Found<'f> {
    pub(super) const fn new(file: &'f File<'f>) -> Self {
        Self {
            file,
            findings: Vec::new(),
            unsure: None,
        }
    }

    pub(super) fn node(&mut self, source: &Source<'_, '_>, at: Ref, message: impl Into<String>) {
        self.token(source.start(at), message);
    }

    pub(super) fn token(&mut self, at: u32, message: impl Into<String>) {
        self.findings
            .push(self.file.token_finding("", at, message.into()));
    }

    pub(super) fn text(&mut self, at: u32, message: impl Into<String>) {
        self.findings
            .push(self.file.finding("", at, message.into()));
    }

    pub(super) fn line(&mut self, line: u32, message: impl Into<String>) {
        self.findings.push(Finding {
            line,
            column: None,
            rule: "",
            message: message.into(),
        });
    }

    pub(super) fn add(&mut self, check: impl FnOnce(&File<'_>, &mut Vec<Finding>)) {
        check(self.file, &mut self.findings);
    }

    pub(super) fn run(&mut self, rule: fn(&File<'_>, &mut Vec<Finding>)) {
        rule(self.file, &mut self.findings);
    }

    pub(super) fn append(&mut self, rule: impl FnOnce(&mut Vec<Finding>)) {
        rule(&mut self.findings);
    }

    pub(super) fn give_up(&mut self, offset: u32, message: String) {
        self.unsure = Some(SyntaxError { offset, message });
    }

    pub(super) fn into_findings(self) -> Result<Vec<Finding>, SyntaxError> {
        self.unsure.map_or(Ok(self.findings), Err)
    }
}

pub(super) const fn is_space(c: char) -> bool {
    matches!(c, '\u{1c}'..='\u{1f}')
        || (c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}'))
}
