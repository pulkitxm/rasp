use super::lost_comments::has_comment_inside;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["filter", "select"],
    autocorrect: true,
    make: |_| Box::new(SelectByIsA),
    ..CopDef::new("Sorbet/SelectByIsA")
};

crate::patterns! {
    WITH_ARGUMENT = r"(block (call _ {:select :filter}) (args (arg $_)) (send (lvar $_) {:is_a? :kind_of?} $(const nil? _)))";
    WITHOUT_ARGUMENT = r"({numblock itblock} (call _ {:select :filter}) _ (send (lvar $_) {:is_a? :kind_of?} $(const nil? _)))";
}

const LISTS: &[&str] = &[
    "chars", "collect", "flat_map", "flatten", "keys", "lines", "map", "sort", "sort_by", "split",
    "to_a", "values",
];

struct SelectByIsA;

struct Narrowing<'a> {
    class: Node<'a>,
    is_about_element: bool,
}

fn narrowing<'a>(block: Node<'a>) -> Option<Narrowing<'a>> {
    if let Some(found) = WITH_ARGUMENT.captures(block) {
        return Some(Narrowing {
            class: found[2].node()?,
            is_about_element: found[0].sym() == found[1].sym(),
        });
    }
    let found = WITHOUT_ARGUMENT.captures(block)?;
    Some(Narrowing {
        class: found[1].node()?,
        is_about_element: matches!(found[0].sym(), "_1" | "it"),
    })
}

fn is_list(node: Node<'_>) -> bool {
    let call = if node.is_any_block() {
        node.send_node()
    } else {
        Some(node)
    };
    node.is(Kind::Array)
        || call.is_some_and(|call| call.receiver().is_some() && call.is_method_in(LISTS))
}

impl<'a> Cop<'a> for SelectByIsA {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(block), Some(receiver)) = (node.block_node(), node.receiver()) else {
            return;
        };
        let Some(narrowing) = narrowing(block) else {
            return;
        };
        let message = "Use `grep` instead of `select` when using it only for type narrowing.";
        cx.add(block, message, |fix| {
            let replaced = block.range().with_begin(receiver.end_pos());
            let is_possible = narrowing.is_about_element
                && !node.has_arguments()
                && !has_comment_inside(cx, replaced);
            if is_possible && (is_list(receiver) || !cx.keeps_code()) {
                let dot = if node.is(Kind::Csend) { "&." } else { "." };
                let class = narrowing.class.source();
                fix.replace(block, format!("{}{dot}grep({class})", receiver.source()));
            }
        });
    }
}
