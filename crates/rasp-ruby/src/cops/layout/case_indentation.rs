use crate::alignment::{leading_whitespace, line_prefix};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Case, Kind::CaseMatch],
    autocorrect: true,
    make: |_| Box::new(CaseIndentation),
    ..CopDef::new("Layout/CaseIndentation")
};

struct CaseIndentation;

fn is_last_branch_on_end_line(node: Node<'_>, end: Range<'_>) -> bool {
    node.loc_else()
        .or_else(|| node.child_nodes().last()?.loc_begin())
        .is_some_and(|last| last.same_line(end))
}

fn check<'a>(cx: &Cx<'a>, keyword: Range<'a>, base: Range<'a>) {
    let is_one_step = cx.config.truthy("IndentOneStep");
    let width = match (is_one_step, cx.is_using_tabs()) {
        (false, _) => 0,
        (true, true) => 1,
        (true, false) => cx.indentation_width(),
    };
    if keyword.column() == base.column() + width {
        return;
    }
    let depth = if is_one_step {
        "one step more than"
    } else {
        "as deep as"
    };
    let message = format!("Indent `{}` {depth} `{}`.", keyword.source(), cx.style());
    cx.add(keyword, message, |fix| {
        let whitespace = line_prefix(keyword);
        if !whitespace.source().strip_ws().is_empty() {
            return;
        }
        if !cx.is_using_tabs() {
            fix.replace(whitespace, spaces(base.column() + width));
        } else if base.begins_its_line() {
            let indentation = leading_whitespace(base.source_line());
            fix.replace(whitespace, format!("{indentation}{}", "\t".repeat(width)));
        }
    });
}

impl<'a> Cop<'a> for CaseIndentation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(keyword), Some(end)) = (node.loc_keyword(), node.loc_end()) else {
            return;
        };
        let is_end_style = cx.is_style("end");
        if node.is_single_line() || (is_end_style && is_last_branch_on_end_line(node, end)) {
            return;
        }
        let base = if is_end_style { end } else { keyword };
        for branch in node.when_branches() {
            if let Some(keyword) = branch.loc_keyword() {
                check(cx, keyword, base);
            }
        }
    }
}
