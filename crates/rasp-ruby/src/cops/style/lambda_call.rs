use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["call"],
    autocorrect: true,
    make: |_| Box::new(LambdaCall),
    ..CopDef::new("Style/LambdaCall")
};

struct LambdaCall;

fn has_heredoc_argument(node: Node<'_>) -> bool {
    node.arguments()
        .into_iter()
        .any(|argument| argument.each_node().any(Node::is_heredoc))
}

impl<'a> Cop<'a> for LambdaCall {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(receiver), Some(dot)) = (node.receiver(), node.loc_dot()) else {
            return;
        };
        let is_explicit = cx.is_style("call");
        let range = node.range();
        if is_explicit != node.is_implicit_call()
            || cx
                .comments
                .iter()
                .any(|comment| range.contains(comment.range))
            || has_heredoc_argument(node)
        {
            return;
        }
        let arguments: Vec<_> = node.arguments().into_iter().map(Node::source).collect();
        let call = match (is_explicit, arguments.is_empty()) {
            (true, true) => "call".to_owned(),
            (true, false) => format!("call({})", arguments.join(", ")),
            (false, _) => format!("({})", arguments.join(", ")),
        };
        let prefer = format!("{}{}{call}", receiver.source(), dot.source());
        let message = format!("Prefer the use of `{prefer}` over `{}`.", node.source());
        cx.add(node, message, |fix| {
            if !cx.is_part_of_ignored_node(node) {
                fix.replace(node, &prefer);
                cx.ignore_node(node);
            }
        });
    }
}
