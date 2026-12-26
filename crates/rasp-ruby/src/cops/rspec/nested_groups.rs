use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::scope::top_level_groups;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    make: |_| Box::new(NestedGroups),
    ..CopDef::new("RSpec/NestedGroups")
};

struct NestedGroups;

fn check(cx: &Cx<'_>) {
    let language = Language::of(cx);
    let allowed = cx.config.strings("AllowedGroups");
    let max = cx.config.get("MaxNesting").or_else(|| cx.config.get("Max"));
    let max = max.and_then(|max| max.as_int()).unwrap_or(3);
    let mut pending: Vec<_> = top_level_groups(cx)
        .into_iter()
        .rev()
        .map(|group| (group, 1))
        .collect();
    while let Some((node, nesting)) = pending.pop() {
        let is_group = language.is_example_group(node);
        if is_group
            && nesting > max
            && let Some(call) = node.send_node()
        {
            let message = format!("Maximum example group nesting exceeded [{nesting}/{max}].");
            cx.offense(call, message);
        }
        let is_counted =
            is_group && node.is(Kind::Block) && !allowed.iter().any(|name| node.is_method(name));
        let inner = nesting + i64::from(is_counted);
        pending.extend(
            node.child_nodes()
                .rev()
                .filter(|child| child.is_any(&[Kind::Block, Kind::Begin]))
                .map(|child| (child, inner)),
        );
    }
}

impl<'a> Cop<'a> for NestedGroups {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        check(cx);
    }
}
