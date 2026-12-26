use super::lost_comments::has_comment_inside;
use super::rbs_comment::signatures_before;
use super::rbs_syntax::return_type;
use super::signature::{builders, is_signature, outermost_call};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::file::Comment;
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def, Kind::Defs],
    autocorrect: true,
    make: |_| Box::new(SetterReturnType),
    ..CopDef::new("Sorbet/SetterReturnType")
};

crate::regexes! {
    MARKER = r"\A#[:|]\s*";
}

const MESSAGE: &str = "Setter methods must declare a `void` return type.";
const COMPARISONS: [&str; 5] = ["==", "===", "!=", "<=", ">="];

struct SetterReturnType;

fn is_setter(method: Node<'_>) -> bool {
    let name = method.method_name();
    name.ends_with('=') && !COMPARISONS.contains(&name)
}

fn signatures_above(target: Node<'_>) -> Vec<Node<'_>> {
    let siblings = target.left_siblings().rev().map(|sibling| sibling.node());
    siblings
        .map_while(|sibling| sibling.filter(|sibling| is_signature(*sibling)))
        .collect()
}

fn declared_return<'a>(cx: &Cx<'a>, signature: Node<'a>) -> Option<Range<'a>> {
    let mut calls = builders(signature).into_iter();
    let returns = calls.find(|call| call.is_method_in(&["returns", "void"]))?;
    let last = returns
        .last_argument()
        .filter(|_| returns.is_method("returns"))?;
    let end = returns
        .loc_end()
        .map_or(last.end_pos(), |end| end.end_pos());
    Some(cx.range(returns.loc_selector()?.begin_pos(), end))
}

struct Part {
    in_text: usize,
    in_file: usize,
}

struct Signature {
    text: String,
    parts: Vec<Part>,
}

impl Signature {
    fn new(comments: &[Comment<'_>]) -> Self {
        let mut signature = Self {
            text: String::new(),
            parts: Vec::new(),
        };
        for comment in comments {
            let text = comment.text().trim_end_matches('\r');
            let marker = MARKER.find(text).map_or(0, |marker| marker.end());
            signature.parts.push(Part {
                in_text: signature.text.len(),
                in_file: comment.range.begin_pos() + marker,
            });
            signature.text += &text[marker..];
            signature.text.push('\n');
        }
        signature
    }

    fn position(&self, at: usize) -> usize {
        let index = self.parts.partition_point(|part| part.in_text <= at);
        let part = &self.parts[index.saturating_sub(1)];
        part.in_file + self.text[part.in_text..at].chars().count()
    }
}

fn check_comments<'a>(cx: &Cx<'a>, method: Node<'a>) {
    for comments in signatures_before(cx, method) {
        let signature = Signature::new(&comments);
        let Some(found) = return_type(&signature.text) else {
            continue;
        };
        let source = &signature.text[found.clone()];
        if source == "void" {
            continue;
        }
        let first = source.split_whitespace().next().unwrap_or_default();
        let begin = signature.position(found.start);
        let shown = cx.range(begin, begin + first.chars().count());
        let whole = cx.range(begin, signature.position(found.end));
        cx.add(shown, MESSAGE, |fix| fix.replace(whole, "void"));
    }
}

impl<'a> Cop<'a> for SetterReturnType {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_setter(node) {
            return;
        }
        let target = outermost_call(node);
        let signatures = signatures_above(target);
        if signatures.is_empty() {
            check_comments(cx, target);
        }
        for signature in signatures {
            if let Some(declared) = declared_return(cx, signature) {
                cx.add(declared, MESSAGE, |fix| {
                    if !has_comment_inside(cx, declared) {
                        fix.replace(declared, "void");
                    }
                });
            }
        }
    }
}
