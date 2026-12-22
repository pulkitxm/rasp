use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Module, Kind::Class],
    autocorrect: true,
    make: |_| Box::new(MixinGrouping),
    ..CopDef::new("Style/MixinGrouping")
};

struct MixinGrouping;

fn mixin_call(name: &str, arguments: &str, is_parenthesized: bool) -> String {
    if is_parenthesized {
        format!("{name}({arguments})")
    } else {
        format!("{name} {arguments}")
    }
}

fn message(name: &str, suffix: &str) -> String {
    format!("Put `{name}` mixins in {suffix}.")
}

fn separate<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let (name, arguments) = (node.method_name(), node.arguments());
    if arguments.len() == 1 {
        return;
    }
    let calls: Vec<_> = arguments
        .iter()
        .rev()
        .map(|argument| mixin_call(name, argument.source(), node.is_parenthesized()))
        .collect();
    cx.add(node, message(name, "separate statements"), |fix| {
        let separator = format!("\n{}", spaces(node.column()));
        fix.replace(node, calls.join(&separator));
    });
}

fn group<'a>(cx: &Cx<'a>, node: Node<'a>, macros: &[Node<'a>]) {
    let name = node.method_name();
    let mixins: Vec<_> = macros
        .iter()
        .copied()
        .filter(|mixin| mixin.is_method(name))
        .collect();
    if mixins.len() == 1 {
        return;
    }
    cx.add(node, message(name, "a single statement"), |fix| {
        if let Some(pair) = mixins.windows(2).find(|pair| pair[1] == node)
            && mixins.first() != Some(&node)
        {
            let between = cx.range(pair[0].end_pos(), node.begin_pos());
            let range = if between.source().is_blank() {
                node.range().join(between)
            } else {
                node.range()
            };
            fix.replace(range, "");
            return;
        }
        let names: Vec<_> = mixins
            .iter()
            .rev()
            .flat_map(|mixin| mixin.arguments())
            .map(Node::source)
            .collect();
        let is_parenthesized = mixins.iter().any(|mixin| mixin.is_parenthesized());
        fix.replace(node, mixin_call(name, &names.join(", "), is_parenthesized));
    });
}

impl<'a> Cop<'a> for MixinGrouping {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let body = node
            .child_nodes()
            .find(|child| child.is(Kind::Begin))
            .unwrap_or(node);
        let macros: Vec<_> = body
            .child_nodes()
            .filter(|child| child.is(Kind::Send) && child.is_macro())
            .collect();
        for &mixin in &macros {
            if !mixin.is_method_in(&["extend", "include", "prepend"]) || !mixin.has_arguments() {
                continue;
            }
            if cx.is_style("separated") {
                separate(cx, mixin);
            } else {
                group(cx, mixin, &macros);
            }
        }
    }
}
