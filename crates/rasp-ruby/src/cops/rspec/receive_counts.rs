use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{has_stub, is_int, only_argument};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["times"],
    autocorrect: true,
    make: |_| Box::new(ReceiveCounts),
    ..CopDef::new("RSpec/ReceiveCounts")
};

struct ReceiveCounts;

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let count = node
        .receiver()
        .filter(|count| !node.has_arguments() && count.is(Kind::Send))?;
    let times = only_argument(count)?;
    let word = match (is_int(times, 1), is_int(times, 2)) {
        (true, _) => "once",
        (_, true) => "twice",
        _ => return None,
    };
    let method = count.method_name();
    if !matches!(method, "exactly" | "at_least" | "at_most") || !has_stub(count.receiver()?) {
        return None;
    }
    let alternative = if method == "exactly" {
        format!(".{word}")
    } else {
        format!(".{method}(:{word})")
    };
    let range = count.loc_dot()?.with_end(node.end_pos());
    let message = format!("Use `{alternative}` instead of `{}`.", range.source());
    cx.add(range, message, |fix| fix.replace(range, alternative));
    Some(())
}

impl<'a> Cop<'a> for ReceiveCounts {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
