use rustc_hash::FxHashMap;

use super::lost_comments::has_comment_inside;
use super::rbs_comment::{is_attribute, signatures_before};
use super::short_form::ShortForm;
use super::signature::{is_signature, outermost_call};
use super::signature_comment::comments_for;
use super::suggestion::Placeholders;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::file::Comment;
use crate::kind::Kind;
use crate::util::{by_whole_lines, spaces};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def, Kind::Defs, Kind::Send, Kind::Block],
    methods: &["attr_accessor", "attr_reader", "attr_writer"],
    autocorrect: true,
    make: |cx| {
        Box::new(EnforceSignatures {
            placeholders: Placeholders::new(cx),
            signatures: FxHashMap::default(),
            short_form: ShortForm::default(),
        })
    },
    ..CopDef::new("Sorbet/EnforceSignatures")
};

const SCOPES: &[Kind] = &[Kind::Begin, Kind::Block, Kind::Class, Kind::Module];

struct EnforceSignatures<'a> {
    placeholders: Placeholders,
    signatures: FxHashMap<Option<u32>, Vec<Node<'a>>>,
    short_form: ShortForm,
}

fn is_replaceable_line(node: Node<'_>) -> bool {
    let target = outermost_call(node);
    let is_statement = target
        .parent()
        .is_none_or(|parent| parent.is_any(SCOPES) || parent.is_any(&[Kind::Sclass, Kind::If]));
    is_statement && target.range().begins_its_line()
}

fn is_before_condition(node: Node<'_>) -> bool {
    let target = outermost_call(node);
    let condition = target.parent().filter(|parent| parent.is(Kind::If));
    condition.is_some_and(|condition| condition.begin_pos() == target.begin_pos())
}

fn first_and_last<'a>(signatures: &[Node<'a>]) -> Option<(Node<'a>, Node<'a>)> {
    Some((*signatures.first()?, *signatures.last()?))
}

impl<'a> EnforceSignatures<'a> {
    fn suggest(&mut self, cx: &Cx<'a>, node: Node<'a>, message: &str, is_rbs: bool) {
        cx.add(node, message, |fix| {
            let is_defined = is_rbs || self.short_form.is_defined_for(cx, node);
            let is_misplaced = cx.keeps_code() && is_before_condition(node);
            if !is_replaceable_line(node) || !is_defined || is_misplaced {
                return;
            }
            if let Some(suggestion) = self.placeholders.suggestion(cx, node, is_rbs) {
                let target = outermost_call(node);
                let indent = spaces(target.column());
                fix.insert_before(target, format!("{suggestion}\n{indent}"));
            }
        });
    }

    fn check(&mut self, cx: &Cx<'a>, node: Node<'a>) {
        let scope = node.ancestor_of(SCOPES).map(Node::id);
        let signatures = self.signatures.remove(&scope).unwrap_or_default();
        let mut comments = signatures_before(cx, node);
        if let Some(first) = signatures.first().filter(|_| comments.is_empty()) {
            comments = signatures_before(cx, *first);
        }
        match cx.config.str("Style") {
            Some("rbs") if !signatures.is_empty() => forbid_calls(cx, node, &signatures, &comments),
            Some("rbs") if comments.is_empty() => {
                let message = "Each method is required to have an RBS signature.";
                self.suggest(cx, node, message, true);
            }
            Some("rbs") => {}
            Some("both") if signatures.is_empty() && comments.is_empty() => {
                let is_rbs = cx.config.str("AutocorrectStyle") == Some("rbs");
                let message = "Each method is required to have a signature.";
                self.suggest(cx, node, message, is_rbs);
            }
            Some("both") => {}
            Some("sig") | None if !comments.is_empty() => {
                forbid_comments(cx, &signatures, &comments);
            }
            Some("sig") | None if signatures.is_empty() => {
                let message = "Each method is required to have a sig block signature.";
                self.suggest(cx, node, message, false);
            }
            Some("sig") | None => {}
            Some(_) => cx.abort(),
        }
    }
}

fn forbid_calls<'a>(
    cx: &Cx<'a>,
    node: Node<'a>,
    signatures: &[Node<'a>],
    comments: &[Vec<Comment<'a>>],
) {
    let Some((first, last)) = first_and_last(signatures) else {
        return;
    };
    let message = "Use RBS signature comments rather than sig blocks.";
    cx.add(first, message, |fix| {
        let range = first.range().join(last.range());
        if !range.begins_its_line() || has_comment_inside(cx, range) || !are_adjacent(signatures) {
            return;
        }
        if !comments.is_empty() {
            if range.ends_its_line() {
                fix.remove(by_whole_lines(range, true));
            }
        } else if is_followed_by(last, outermost_call(node))
            && let Some(comments) = comments_for(cx, signatures, node)
        {
            fix.replace(range, comments);
        }
    });
}

fn is_followed_by<'a>(node: Node<'a>, expected: Node<'a>) -> bool {
    let next = node.right_sibling().node();
    next.is_some_and(|next| next.same(expected)) && node.last_line() < expected.first_line()
}

fn are_adjacent(signatures: &[Node<'_>]) -> bool {
    signatures
        .windows(2)
        .all(|pair| is_followed_by(pair[0], pair[1]))
}

fn forbid_comments<'a>(cx: &Cx<'a>, signatures: &[Node<'a>], comments: &[Vec<Comment<'a>>]) {
    let first = comments.first().and_then(|signature| signature.first());
    let last = comments.last().and_then(|signature| signature.last());
    let (Some(first), Some(last)) = (first, last) else {
        return;
    };
    let message = "Use sig block signatures rather than RBS signature comments.";
    cx.add(*first, message, |fix| {
        let count: usize = comments.iter().map(Vec::len).sum();
        let has_only_signatures = count == last.line() + 1 - first.line();
        let has_annotation = first.line() > 1 && is_annotation(cx.line(first.line() - 1));
        if !signatures.is_empty() && has_only_signatures && !has_annotation {
            fix.remove(by_whole_lines(first.range.join(last.range), true));
        }
    });
}

fn is_annotation(line: &str) -> bool {
    line.trim_start().starts_with("# @")
}

impl<'a> Cop<'a> for EnforceSignatures<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Block) {
            if is_signature(node) {
                let scope = node.ancestor_of(SCOPES).map(Node::id);
                self.signatures.entry(scope).or_default().push(node);
            }
        } else if node.is_any_def() || is_attribute(node) {
            self.check(cx, node);
        }
    }
}
