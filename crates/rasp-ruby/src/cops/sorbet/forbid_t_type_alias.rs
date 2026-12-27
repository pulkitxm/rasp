use super::assertion::{is_correcting, is_statement_correctable};
use super::rbs_type::rbs_type;
use super::replacement::replaced;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::file::Comment;
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(ForbidTTypeAlias),
    ..CopDef::new("Sorbet/ForbidTTypeAlias")
};

crate::patterns! {
    ALIAS = r"(block (call (const nil? :T) :type_alias) _ _)";
}

crate::regexes! {
    LAST_CAPITAL = r"(?<=[A-Z])(?=[A-Z][a-z])";
    CAPITAL = r"(?<=[a-z\d])(?=[A-Z])";
    KEPT_COMMENT = r"\A#[:|]|\brubocop\s*:";
}

struct ForbidTTypeAlias;

fn snake_case(name: &str) -> String {
    let name = replaced(name, &LAST_CAPITAL, "_");
    replaced(&name, &CAPITAL, "_").to_lowercase()
}

fn is_standalone(assignment: Node<'_>) -> bool {
    let mut scope = assignment.parent();
    if let Some(statements) = scope.filter(|scope| scope.is(Kind::Begin)) {
        if statements.loc_begin().is_some() {
            return false;
        }
        scope = statements.parent();
    }
    scope.is_none_or(|scope| scope.is_any(&[Kind::Class, Kind::Module]))
}

fn declaration<'a>(cx: &Cx<'a>, node: Node<'a>, assignment: Node<'a>) -> Option<String> {
    let is_plain = is_correcting(cx)
        && assignment.is(Kind::Casgn)
        && assignment.namespace().is_none()
        && is_standalone(assignment)
        && !node.has_arguments()
        && is_statement_correctable(cx, node, assignment);
    let name = snake_case(assignment.sym(1).filter(|_| is_plain)?);
    Some(format!("type {name} = {}", rbs_type(node.body()?)?))
}

fn replace<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, assignment: Node<'a>, declaration: &str) {
    let range = assignment.range();
    let is_kept = |comment: &Comment<'a>| KEPT_COMMENT.is_match(comment.text());
    let mut comments = cx.comments_in_lines(range.line(), range.last_line());
    comments.retain(|comment| comment.range.begin_pos() >= range.begin_pos());
    if comments.iter().any(is_kept) {
        return;
    }
    let end = comments.last().map_or(0, |comment| comment.range.end_pos());
    let mut lines: Vec<_> = comments
        .iter()
        .map(|comment| comment.text().trim_end())
        .collect();
    let declaration = format!("#: {declaration}");
    lines.push(&declaration);
    let line = range.source_line();
    let indentation = &line[..line.len() - line.trim_start().len()];
    let range = range.with_end(range.end_pos().max(end));
    fix.replace(range, lines.join(&format!("\n{indentation}")));
}

impl<'a> Cop<'a> for ForbidTTypeAlias {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !ALIAS.matches(node) {
            return;
        }
        cx.add(node, "Do not use `T.type_alias`.", |fix| {
            if let Some(assignment) = node.parent()
                && let Some(declaration) = declaration(cx, node, assignment)
            {
                replace(cx, fix, assignment, &declaration);
            }
        });
    }
}
