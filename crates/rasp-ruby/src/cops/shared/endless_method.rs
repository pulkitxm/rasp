use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::RubyStr;
use crate::util::spaces;

pub fn correct_to_multiline<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let (Some(keyword), Some(name), Some(body)) =
        (node.loc_keyword(), node.loc_name(), node.body())
    else {
        cx.abort();
        return;
    };
    let receiver = if node.is(Kind::Defs) {
        keyword.end().with_end(name.begin_pos()).source().lstrip()
    } else {
        ""
    };
    let arguments = node
        .args_node()
        .filter(|_| node.has_arguments())
        .map_or("", Node::source);
    fix.replace(
        node,
        format!(
            "def {receiver}{}{arguments}\n{}{}\n{}end",
            node.method_name(),
            cx.indentation(node),
            body.source(),
            spaces(node.column())
        ),
    );
}
