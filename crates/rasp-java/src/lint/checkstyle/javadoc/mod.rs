mod comments;
mod content;
mod method;
mod missing;
mod scan;
mod summary;
mod tree;

use super::Rule;
use crate::ast::{Class, ClassKind, Data, Id};
use crate::lint::{File, Finding};
use crate::token::TokenKind;
use std::collections::{HashMap, HashSet};

pub(super) const RULES: &[Rule] = &[check];

struct Docs {
    by_start: HashMap<u32, usize>,
    valid: Vec<bool>,
    lines: HashSet<u32>,
}

impl Docs {
    fn new(file: &File<'_>) -> Self {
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
            if let Some(index) = by_start.get(&node.start)
                && is_documented(file, id)
            {
                valid[*index] = true;
                lines.insert(file.line(node.start));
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

    fn has_declaration(&self, line: u32) -> bool {
        self.lines.contains(&line)
    }

    fn is_valid(&self, index: usize) -> bool {
        self.valid.get(index).copied().unwrap_or_default()
    }

    fn valid(&self) -> impl Iterator<Item = usize> {
        (0..self.valid.len()).filter(|index| self.is_valid(*index))
    }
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

fn is_field(class: &Class<'_>, id: Id) -> bool {
    !class.record_components.contains(&id)
}

fn check(file: &File<'_>, found: &mut Vec<Finding>) {
    let docs = Docs::new(file);
    missing::check(file, &docs, found);
    comments::location(file, &docs, found);
    comments::position(file, &docs, found);
    comments::plain(file, &docs, found);
    let mut done = vec![false; file.lexed.comments.len()];
    for (id, node) in file.nodes() {
        let Some(index) = docs.by_start.get(&node.start).copied() else {
            continue;
        };
        if done[index] || !is_documented(file, id) {
            continue;
        }
        done[index] = true;
        documented(file, id, index, found);
    }
}

fn documented(file: &File<'_>, id: Id, index: usize, found: &mut Vec<Finding>) {
    let Some(comment) = file.lexed.comments.get(index) else {
        return;
    };
    let method = match file.data(id) {
        Data::Method(method) if method::is_checked(file, id, method) => Some(method),
        _ => None,
    };
    match tree::Doc::parse(file, comment.start + 3, comment.end - 2) {
        Ok(doc) => {
            summary::check(file, &doc, found);
            content::paragraphs(file, &doc, found);
            content::blocks(file, &doc, is_ordered(file, id), found);
            content::asterisks(file, &doc, found);
            if let Some(method) = method {
                method::check(file, &doc, id, method, found);
            }
        }
        Err(at) => {
            let method = method.map(|_| "JavadocMethod");
            for rule in PARSED.into_iter().chain(method) {
                let message = "The Javadoc comment has a syntax error here";
                found.push(content::line_finding(file, rule, at, message));
            }
        }
    }
}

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

fn is_ordered(file: &File<'_>, id: Id) -> bool {
    match file.data(id) {
        Data::Class(class) => class.kind != ClassKind::Annotation,
        Data::Variable(variable) => !variable.enum_constant,
        Data::Method(_) => !file.parent(id).is_some_and(|parent| {
            matches!(file.data(parent), Data::Class(class) if class.kind == ClassKind::Annotation)
        }),
        _ => false,
    }
}
