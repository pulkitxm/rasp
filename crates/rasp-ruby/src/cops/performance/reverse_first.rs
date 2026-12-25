use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["first"],
    autocorrect: true,
    make: |_| Box::new(ReverseFirst),
    ..CopDef::new("Performance/ReverseFirst")
};

crate::patterns! {
    FIRST = r"(call $(call _ :reverse) :first (int _)?)";
}

struct ReverseFirst;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let reverse = FIRST.captures(node)?[0].node()?;
    let better = match node.first_argument() {
        Some(count) => {
            let dot = node.loc_dot()?.source();
            format!("last({}){dot}reverse", count.source())
        }
        None => "last".to_owned(),
    };
    let range = reverse.loc_selector()?.with_end(node.end_pos());
    cx.add(
        range,
        format!("Use `{better}` instead of `{}`.", range.source()),
        |fix| fix.replace(range, &better),
    );
    Some(())
}

impl<'a> Cop<'a> for ReverseFirst {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
