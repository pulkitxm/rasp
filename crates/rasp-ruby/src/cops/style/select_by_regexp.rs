use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::select_by::{Filter, unwrap_parentheses};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["select", "filter", "find_all", "reject"],
    autocorrect: true,
    make: |_| Box::new(SelectByRegexp),
    ..CopDef::new("Style/SelectByRegexp")
};

struct SelectByRegexp;

impl<'a> Cop<'a> for SelectByRegexp {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if cx.ruby < 26 && node.is_method("filter") {
            return;
        }
        let Some(mut filter) = Filter::of(node) else {
            return;
        };
        let check = unwrap_parentheses(filter.check);
        let Some(regexp) = regexp(&filter, check) else {
            return;
        };
        filter.is_negated ^= check.is_method("!~");
        let method = filter.grep();
        if cx.ruby <= 22 && method == "grep_v" {
            return;
        }
        let message = format!(
            "Prefer `{method}` to `{}` with a regexp match.",
            node.method_name()
        );
        cx.add(filter.block, message, |fix| {
            if !filter.is_using_variable(regexp) && !regexp.is_any(&[Kind::Str, Kind::Dstr]) {
                filter.replace(fix, &format!("{method}({})", regexp.source()));
            }
        });
    }
}

fn regexp<'a>(filter: &Filter<'a>, check: Node<'a>) -> Option<Node<'a>> {
    if check.is(Kind::MatchWithLvasgn) {
        return check
            .node(0)
            .filter(|_| check.node(1).is_some_and(|n| filter.is_variable(n)));
    }
    let is_match = check.is(Kind::Send)
        && check.child_count() == 3
        && (check.is_method_in(&["match?", "=~"]) || (check.is_method("!~") && !filter.is_negated));
    let (receiver, argument) = (
        check.receiver().filter(|_| is_match)?,
        check.first_argument()?,
    );
    let is_first = filter.is_variable(receiver);
    let is_last = filter.is_variable(argument);
    if is_first || (is_last && receiver.is(Kind::Lvar) && !filter.block.is(Kind::Block)) {
        Some(argument)
    } else {
        is_last.then_some(receiver)
    }
}
