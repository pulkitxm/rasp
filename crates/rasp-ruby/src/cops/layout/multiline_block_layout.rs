use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};
use crate::util::{Space, spaces, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    incompatible: &[
        "Style/HashEachMethods",
        "Style/ItBlockParameter",
        "Style/Lambda",
    ],
    make: |_| Box::new(MultilineBlockLayout),
    ..CopDef::new("Layout/MultilineBlockLayout")
};

struct MultilineBlockLayout;

fn argument_list(block: Node<'_>, args: Node<'_>) -> String {
    let mut text = args
        .child_nodes()
        .map(|arg| {
            if arg.is(Kind::Mlhs) {
                format!("({})", argument_list(block, arg))
            } else {
                arg.source().to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    if block.argument_list().len() == 1
        && block
            .args_node()
            .is_some_and(|args| args.source().contains(','))
    {
        text.push(',');
    }
    text
}

fn is_line_break_necessary(node: Node<'_>, args: Node<'_>, cx: &Cx<'_>) -> bool {
    cx.max_line_length().is_some_and(|max| {
        let first_line = node.source().split('\n').next().unwrap_or_default();
        let pipes = if first_line.ends_with('|') { 1 } else { 3 };
        let length =
            node.column() + pipes + first_line.char_len() + argument_list(node, args).char_len();
        length > max
    })
}

fn correct<'a>(node: Node<'a>, begin: Range<'a>, args: Option<Node<'a>>, fix: &mut Corrector<'a>) {
    let mut before_body = begin;
    if let Some(args) = args {
        let end = with_surrounding_space(args, Space::RIGHT.no_newlines()).end_pos();
        fix.replace(
            begin.end().with_end(end),
            format!(" |{}|", argument_list(node, args)),
        );
        before_body = args.range().end();
    }
    let Some(body) = node
        .body()
        .filter(|body| body.first_line() == before_body.line())
    else {
        return;
    };
    let first = body
        .node(0)
        .filter(|_| body.is(Kind::Begin) && !body.source().starts_with('('))
        .unwrap_or(body);
    fix.insert_before(first, format!("\n  {}", spaces(node.column())));
}

impl<'a> Cop<'a> for MultilineBlockLayout {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(begin) = node.loc_begin().filter(|_| !node.is_single_line()) else {
            return;
        };
        let args = node
            .args_node()
            .filter(|args| node.has_arguments() && args.last_line() != begin.line());
        if let Some(args) = args
            && !is_line_break_necessary(node, args, cx)
        {
            cx.add(
                args,
                "Block argument expression is not on the same line as the block start.",
                |fix| correct(node, begin, Some(args), fix),
            );
        }
        if let Some(body) = node.body()
            && body.first_line() == begin.line()
        {
            cx.add(
                body,
                "Block body expression is on the same line as the block start.",
                |fix| correct(node, begin, args, fix),
            );
        }
    }
}
