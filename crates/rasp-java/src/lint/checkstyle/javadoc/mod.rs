mod comments;
pub(super) mod content;
mod method;
mod missing;
mod scan;
pub(super) mod summary;
pub(super) mod tree;

use super::Rule;
use crate::ast::{Class, ClassKind, Data, Id, Method};
use crate::lint::{File, Finding};
use crate::token::{Keyword, TokenKind};
use std::collections::{HashMap, HashSet};

pub(super) use comments::{has_empty_lines, is_javadoc, starless};
pub(super) use content::is_empty;
pub(super) use tree::{Doc, Kind, Node, is_blank, is_space};

pub(super) const RULES: &[Rule] = &[check];

pub(super) struct Docs {
    by_start: HashMap<u32, usize>,
    valid: Vec<bool>,
    lines: HashSet<u32>,
}

impl Docs {
    pub(super) fn new(file: &File<'_>) -> Self {
        let comments = &file.lexed.comments;
        let mut by_start = HashMap::new();
        for (index, comment) in comments.iter().enumerate() {
            if comments::is_javadoc(file.text(comment.start, comment.end))
                && let Some(next) = file.next(comment.end)
            {
                by_start.insert(next.start, index);
            }
        }
        let mut valid = vec![false; comments.len()];
        let mut lines = HashSet::new();
        for (id, node) in file.nodes() {
            if let Some(index) = by_start.get(&start_of(file, id, node.start))
                && is_documented(file, id)
                && !is_detached(file, id, *index)
            {
                valid[*index] = true;
                lines.insert(file.line(start_of(file, id, node.start)));
                lines.extend(comments.get(*index).map(|comment| file.line(comment.start)));
            }
        }
        Self {
            by_start,
            valid,
            lines,
        }
    }

    fn has(&self, start: u32) -> bool {
        self.by_start.contains_key(&start)
    }

    pub(super) fn has_declaration(&self, line: u32) -> bool {
        self.lines.contains(&line)
    }

    pub(super) fn is_valid(&self, index: usize) -> bool {
        self.valid.get(index).copied().unwrap_or_default()
    }

    fn valid(&self) -> impl Iterator<Item = usize> {
        (0..self.valid.len()).filter(|index| self.is_valid(*index))
    }

    pub(super) fn before(&self, start: u32) -> Option<usize> {
        self.by_start.get(&start).copied()
    }

    fn targets(&self, file: &File<'_>) -> Vec<(usize, Id)> {
        let mut targets: Vec<(usize, Id)> = file
            .nodes()
            .filter_map(|(id, node)| Some((self.before(start_of(file, id, node.start))?, id)))
            .filter(|(index, id)| self.is_valid(*index) && is_documented(file, *id))
            .collect();
        targets.sort_unstable();
        targets.dedup_by_key(|(index, _)| *index);
        targets
    }
}

fn start_of(file: &File<'_>, id: Id, start: u32) -> u32 {
    file.previous(start)
        .filter(|open| {
            matches!(file.data(id), Data::Module { .. }) && file.token_text(*open) == "open"
        })
        .map_or(start, |open| open.start)
}

fn is_documented(file: &File<'_>, id: Id) -> bool {
    match file.data(id) {
        Data::Package { .. } | Data::Module { .. } | Data::Method(_) => true,
        Data::Class(class) => class.kind != ClassKind::Implicit && !class.name.is_empty(),
        Data::Variable(variable) if variable.enum_constant => true,
        Data::Variable(_) => {
            file.parent(id).is_some_and(
                |parent| matches!(file.data(parent), Data::Class(class) if is_field(class, id)),
            ) && file
                .previous(file.ast[id].start)
                .is_none_or(|token| token.kind != TokenKind::Comma)
        }
        _ => false,
    }
}

fn is_detached(file: &File<'_>, id: Id, comment: usize) -> bool {
    let start = file.ast[id].start;
    let between = file.lexed.comments.get(comment + 1..).unwrap_or_default();
    matches!(file.data(id), Data::Package { .. })
        && file
            .next(start)
            .is_some_and(|token| token.kind == TokenKind::Keyword(Keyword::Package))
        && between
            .iter()
            .take_while(|other| other.start < start)
            .any(|other| file.text(other.start, other.end).starts_with("/*"))
}

fn is_field(class: &Class<'_>, id: Id) -> bool {
    !class.record_components.contains(&id)
}

fn check(file: &File<'_>, found: &mut Vec<Finding>) {
    if file
        .lexed
        .tokens
        .first()
        .is_none_or(|token| token.kind == TokenKind::Eof)
    {
        return;
    }
    let docs = Docs::new(file);
    missing::check(file, &docs, found);
    comments::location(file, &docs, found);
    comments::position(file, &docs, found);
    comments::plain(file, &docs, found);
    let mut shared: Option<(u32, Result<Doc<'_>, u32>)> = None;
    for (index, id) in docs.targets(file) {
        let Some(comment) = file.lexed.comments.get(index) else {
            continue;
        };
        let line = file.line(comment.start);
        let parse = || Doc::parse(file, comment.start + 3, comment.end - 2);
        match &shared {
            Some((first, doc)) if *first == line => {
                repeated(file, id, doc, parse, found);
            }
            _ => {
                let doc = parse();
                documented(file, id, &doc, found);
                shared = Some((line, doc));
            }
        }
    }
}

fn checked<'f, 's>(file: &'f File<'s>, id: Id) -> Option<&'f Method<'s>> {
    match file.data(id) {
        Data::Method(method) if method::is_checked(file, id, method) => Some(method),
        _ => None,
    }
}

fn repeated<'s>(
    file: &'s File<'_>,
    id: Id,
    shared: &Result<Doc<'s>, u32>,
    parse: impl Fn() -> Result<Doc<'s>, u32>,
    found: &mut Vec<Finding>,
) {
    let mut more = Vec::new();
    match shared {
        Ok(doc) => {
            if let Ok(own) = parse() {
                content::alignment(file, &own, &[], 1, found);
            }
            if let Some(method) = checked(file, id) {
                method::check(file, doc, id, method, &mut more);
            }
        }
        Err(at) if checked(file, id).is_some() => {
            more.push(content::line_finding(
                file,
                "JavadocMethod",
                *at,
                UNREADABLE,
            ));
        }
        Err(_) => {}
    }
    more.retain(|finding| !found.contains(finding));
    found.append(&mut more);
}

fn documented(file: &File<'_>, id: Id, doc: &Result<Doc<'_>, u32>, found: &mut Vec<Finding>) {
    let method = checked(file, id);
    match doc {
        Ok(doc) => {
            summary::check(file, doc, &summary::GOOGLE, found);
            content::paragraphs(file, doc, PARAGRAPHS, found);
            content::spacing(file, doc, false, found);
            content::single(file, doc, &[], false, found);
            content::descriptions(file, doc, &content::DESCRIBED, found);
            if is_ordered(file, id) {
                content::order(file, doc, &ORDER, found);
            }
            content::continuations(file, doc, 4, found);
            content::alignment(file, doc, &doc.nodes, 1, found);
            content::asterisks(file, doc, found);
            if let Some(method) = method {
                method::check(file, doc, id, method, found);
            }
        }
        Err(at) => {
            let method = method.map(|_| "JavadocMethod");
            for rule in PARSED.into_iter().chain(method) {
                found.push(content::line_finding(file, rule, *at, UNREADABLE));
            }
        }
    }
}

const PARAGRAPHS: content::Paragraphs = content::Paragraphs {
    allows_line: false,
    reports_all: false,
};

const ORDER: [&str; 4] = ["param", "return", "throws", "deprecated"];

const UNREADABLE: &str = "The Javadoc comment has a syntax error here";

const PARSED: [&str; 9] = [
    "AtclauseOrder",
    "JavadocLeadingAsteriskAlign",
    "JavadocMissingLeadingAsterisk",
    "JavadocParagraph",
    "JavadocTagContinuationIndentation",
    "NonEmptyAtclauseDescription",
    "RequireEmptyLineBeforeBlockTagGroup",
    "SingleLineJavadoc",
    "SummaryJavadoc",
];

fn has_modifier_before(file: &File<'_>, modifiers: Id, id: Id) -> bool {
    let node = &file.ast[modifiers];
    let open = file
        .previous(file.ast[id].start)
        .map_or(0, |open| open.start);
    !missing::is_plain(file, modifiers) && node.start < open
}

fn is_ordered(file: &File<'_>, id: Id) -> bool {
    let is_qualified = |modifiers: Id, ty: Option<Id>| {
        missing::is_plain(file, modifiers)
            && ty.and_then(|ty| missing::qualifier(file, ty)).is_some()
    };
    match file.data(id) {
        Data::Class(class) => class.kind != ClassKind::Annotation,
        Data::Variable(variable) => {
            !variable.enum_constant && !is_qualified(variable.modifiers, variable.ty)
        }
        Data::Method(method) => {
            let parent = file.parent(id).map(|parent| file.data(parent));
            let starts_generic = method
                .type_params
                .first()
                .is_some_and(|first| !has_modifier_before(file, method.modifiers, *first));
            !starts_generic
                && !is_qualified(method.modifiers, method.return_type)
                && !matches!(parent, Some(Data::Class(class)) if class.kind == ClassKind::Annotation)
        }
        _ => false,
    }
}
