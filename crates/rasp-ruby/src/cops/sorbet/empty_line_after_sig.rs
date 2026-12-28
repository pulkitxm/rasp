use super::rbs_comment::is_attribute;
use super::replacement::replaced;
use super::signature::is_signature;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(EmptyLineAfterSig),
    ..CopDef::new("Sorbet/EmptyLineAfterSig")
};

crate::regexes! {
    FIRST_EMPTY_LINES = r"\A\n+";
    EMPTY_LINES = r"\n{2,}";
}

struct EmptyLineAfterSig;

fn lines_between<'a>(cx: &Cx<'a>, signature: Node<'a>, definition: Node<'a>) -> Option<Range<'a>> {
    let between = cx.range(signature.end_pos(), definition.begin_pos());
    if between.line() == between.last_line() {
        return None;
    }
    let first = cx.src.line_start(between.line() + 1);
    let last = cx.src.line_start(between.last_line());
    (first < last).then(|| cx.range(first, last))
}

fn is_directive(line: &str) -> bool {
    line.trim().starts_with("# rubocop:")
}

fn move_comments<'a>(fix: &mut Corrector<'a>, signature: Node<'a>, between: Range<'a>) {
    let lines = between.source().split_inclusive('\n');
    let (directives, others): (Vec<_>, Vec<_>) = lines.partition(|line| is_directive(line));
    if !others.is_empty() {
        let others = others.concat();
        let others = replaced(&others, &FIRST_EMPTY_LINES, "");
        let others = replaced(&others, &EMPTY_LINES, "\n");
        fix.insert_before(by_whole_lines(signature, false), others);
    }
    fix.replace(between, directives.concat());
}

impl<'a> Cop<'a> for EmptyLineAfterSig {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !is_signature(node) {
            return;
        }
        let next = node.right_sibling().node();
        let definition = next.filter(|next| is_signable(*next));
        let between = definition.and_then(|definition| lines_between(cx, node, definition));
        let Some(between) = between else {
            return;
        };
        if between.source().lines().all(is_directive) {
            return;
        }
        let is_in_one_branch = node.parent().is_none_or(|parent| !parent.is(Kind::If));
        cx.add(between, "Extra empty line or comment detected", |fix| {
            if is_in_one_branch && !cx.line(node.last_line()).ends_with('\\') {
                move_comments(fix, node, between);
            }
        });
    }
}

fn is_signable(node: Node<'_>) -> bool {
    let is_old_attribute = node.is(Kind::Send) && node.is_command("attr");
    node.is_any_def() || is_attribute(node) || is_old_attribute || is_signature(node)
}
