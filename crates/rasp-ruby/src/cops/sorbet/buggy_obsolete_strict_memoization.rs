use super::memoization::memoization;
use super::version::is_sorbet_locked;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Begin],
    autocorrect: true,
    may_change_code: true,
    make: |cx| {
        Box::new(BuggyObsoleteStrictMemoization {
            is_relevant: is_sorbet_locked(cx),
        })
    },
    ..CopDef::new("Sorbet/BuggyObsoleteStrictMemoization")
};

const MESSAGE: &str = "This might be a mistaken variant of the two-stage workaround that used to \
                       be needed for memoization in `#typed: strict` files. See \
                       https://sorbet.org/docs/type-assertions#put-type-assertions-behind-memoization.";

struct BuggyObsoleteStrictMemoization {
    is_relevant: bool,
}

impl<'a> Cop<'a> for BuggyObsoleteStrictMemoization {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let memoization = memoization(node).filter(|_| self.is_relevant);
        if let Some(found) = memoization.filter(|found| found.value.is(Kind::Nil)) {
            cx.add(found.value, MESSAGE, |fix| {
                fix.replace(found.value, found.name)
            });
        }
    }
}
