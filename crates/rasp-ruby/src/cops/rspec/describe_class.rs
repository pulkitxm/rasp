use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::scope::top_level_groups;
use crate::kind::Kind;
use crate::util::str_text;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(DescribeClass),
    ..CopDef::new("RSpec/DescribeClass")
};

struct DescribeClass;

crate::regexes! {
    CONSTANT = r"^(?:(?:::)?[A-Z]\w*)+$";
}

fn is_ignored_pair(cx: &Cx<'_>, pair: Node<'_>) -> bool {
    let sides = [pair.key(), pair.value()].map(|side| side.filter(|side| side.is(Kind::Sym)));
    let [Some(key), Some(value)] = sides else {
        return false;
    };
    pair.is(Kind::Pair)
        && cx
            .config
            .get("IgnoredMetadata")
            .and_then(|ignored| ignored.get(key.sym(0)?))
            .is_some_and(|values| {
                let value = value.sym(0).unwrap_or_default();
                values.strings().iter().any(|ignored| ignored == value)
            })
}

fn has_ignored_metadata(cx: &Cx<'_>, call: Node<'_>) -> bool {
    call.last_argument()
        .filter(|last| last.is(Kind::Hash))
        .is_some_and(|hash| hash.child_nodes().any(|pair| is_ignored_pair(cx, pair)))
}

fn check(cx: &Cx<'_>) {
    for group in top_level_groups(cx) {
        let Some(call) = group.send_node().filter(|call| call.is_method("describe")) else {
            continue;
        };
        let Some(described) = call.first_argument() else {
            continue;
        };
        let is_constant = described.is(Kind::Const)
            || (described.is(Kind::Str) && CONSTANT.is_match(&str_text(described)));
        if !is_constant && !has_ignored_metadata(cx, call) {
            let message =
                "The first argument to describe should be the class or module being tested.";
            cx.offense(described, message);
        }
    }
}

impl<'a> Cop<'a> for DescribeClass {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        check(cx);
    }
}
