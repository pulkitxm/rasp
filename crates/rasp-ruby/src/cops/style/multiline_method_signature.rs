use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr, is_space};
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    autocorrect: true,
    make: |_| Box::new(MultilineMethodSignature),
    ..CopDef::new("Style/MultilineMethodSignature")
};

struct MultilineMethodSignature;

fn collapsed_length(text: &str) -> usize {
    let mut was_space = false;
    text.chars()
        .filter(|&c| {
            let is_repeated = was_space && is_space(c);
            was_space = is_space(c);
            !is_repeated
        })
        .count()
}

fn is_too_long(cx: &Cx<'_>, node: Node<'_>, arguments: Node<'_>) -> bool {
    let signature = node.range().with_end(arguments.end_pos()).source();
    cx.max_line_length()
        .is_some_and(|max| node.column() + collapsed_length(signature) > max)
}

fn move_closing_line<'a>(fix: &mut Corrector<'a>, last: Range<'a>, closing: Range<'a>) {
    let line = closing.src.line_range(closing.line());
    let end = last.end();
    fix.remove(end.join(closing.begin()));
    let between = end.join(line.begin()).source();
    fix.insert_after(line.end(), between.strip_suffix('\n').unwrap_or(between));
}

fn correct<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, begin: Range<'a>) {
    let arguments = node.arguments();
    let (Some(list), Some(first), Some(last), Some(keyword)) = (
        node.args_node(),
        arguments.first(),
        arguments.last(),
        node.loc_keyword(),
    ) else {
        return;
    };
    let sources: Vec<_> = arguments.iter().map(|argument| argument.source()).collect();
    if cx.line(list.last_line()).strip_ws().starts_with(')')
        && let Some(closing) = list.loc_end()
    {
        move_closing_line(fix, last.range(), closing);
    }
    let range = with_surrounding_space(first.range().join(last.range()), Space::LEFT);
    if range.first_line() != node.first_line() {
        let prefix = keyword.end().with_end(begin.begin_pos());
        fix.replace(prefix, format!(" {}", prefix.source().strip_ws()));
    }
    fix.remove(range);
    fix.insert_after(begin, sources.join(", "));
}

impl<'a> Cop<'a> for MultilineMethodSignature {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let arguments = node.arguments();
        let Some(list) = node.args_node().filter(|_| !arguments.is_empty()) else {
            return;
        };
        if node.first_line() == list.last_line()
            || arguments.iter().any(|argument| argument.is_multiline())
            || is_too_long(cx, node, list)
        {
            return;
        }
        if let Some(begin) = list.loc_begin() {
            cx.add(node, "Avoid multi-line method signatures.", |fix| {
                correct(cx, fix, node, begin);
            });
        }
    }
}
