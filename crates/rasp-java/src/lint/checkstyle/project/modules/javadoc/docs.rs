use super::super::super::super::javadoc::{Doc, Docs, is_javadoc};
use super::super::super::super::tree::{Kind, Ref};
use super::super::super::source::Source;
use crate::token::Comment as Raw;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

pub(super) type Parsed<'s> = Result<Doc<'s>, u32>;
pub(crate) type Reader = Arc<dyn Fn(&Source<'_, '_>, Ref) -> bool + Send + Sync>;

pub(crate) struct Comment<'s> {
    pub start: u32,
    pub end: u32,
    pub owner: Ref,
    pub is_repeated: bool,
    pub parsed: Rc<Parsed<'s>>,
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
pub(crate) struct Comments<'s> {
    pub(in crate::lint::checkstyle) docs: Docs,
    pub all: Vec<Comment<'s>>,
    by_index: HashMap<usize, usize>,
}

const fn is_declaration(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::PackageDef
            | Kind::ModuleDef
            | Kind::ClassDef
            | Kind::InterfaceDef
            | Kind::EnumDef
            | Kind::RecordDef
            | Kind::AnnotationDef
            | Kind::MethodDef
            | Kind::CtorDef
            | Kind::CompactCtorDef
            | Kind::AnnotationFieldDef
            | Kind::VariableDef
            | Kind::EnumConstantDef
    )
}

fn targets(source: &Source<'_, '_>, docs: &Docs) -> Vec<(usize, Ref)> {
    let declarations = source.tree.walk();
    let declarations = declarations.filter(|at| is_declaration(source.kind(*at)));
    let documented = declarations.filter_map(|at| Some((docs.before(source.leftmost(at))?, at)));
    let mut all: Vec<(usize, Ref)> = documented
        .filter(|(index, _)| docs.is_valid(*index))
        .collect();
    all.sort_unstable();
    all.dedup_by_key(|(index, _)| *index);
    all
}

impl<'s> Comments<'s> {
    pub(crate) fn new(source: &Source<'_, 's>, readers: &[Reader]) -> Self {
        let file = source.file;
        let docs = Docs::new(file);
        let mut all: Vec<Comment<'s>> = Vec::new();
        let mut by_index = HashMap::new();
        for (index, owner) in targets(source, &docs) {
            let Some(comment) = file.lexed.comments.get(index) else {
                continue;
            };
            if !readers.iter().any(|reads| reads(source, owner)) {
                continue;
            }
            let line = file.line(comment.start);
            let shared = all.last().filter(|last| file.line(last.start) == line);
            let is_repeated = shared.is_some();
            let parsed = shared.map(|first| Rc::clone(&first.parsed));
            let parse = || Doc::parse(file, comment.start + 3, comment.end - 2);
            _ = by_index.insert(index, all.len());
            all.push(Comment {
                start: comment.start,
                end: comment.end,
                owner,
                is_repeated,
                parsed: parsed.unwrap_or_else(|| Rc::new(parse())),
            });
        }
        Self {
            docs,
            all,
            by_index,
        }
    }

    pub(crate) fn misplaced(&self, source: &Source<'_, '_>) -> Vec<u32> {
        let comments = source.file.lexed.comments.iter().enumerate();
        let javadocs = comments.filter(|(_, it)| is_javadoc(source.file.text(it.start, it.end)));
        let wrong = javadocs.filter(|(index, _)| !self.docs.is_valid(*index));
        wrong.map(|(_, comment)| comment.start).collect()
    }

    pub(crate) fn documented(&self, source: &Source<'_, '_>) -> Vec<Raw> {
        let comments = source.file.lexed.comments.iter().enumerate();
        let valid = comments.filter(|(index, _)| self.docs.is_valid(*index));
        valid.map(|(_, comment)| *comment).collect()
    }

    pub(crate) fn of(&self, source: &Source<'_, 's>, declaration: Ref) -> Option<&Comment<'s>> {
        let index = self.docs.before(source.leftmost(declaration))?;
        self.all.get(*self.by_index.get(&index)?)
    }

    pub(crate) fn has(&self, source: &Source<'_, '_>, declaration: Ref) -> bool {
        self.docs.before(source.leftmost(declaration)).is_some()
    }
}
