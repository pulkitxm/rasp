use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Optarg],
    autocorrect: true,
    make: |_| Box::new(SpaceAroundEqualsInParameterDefault),
    ..CopDef::new("Layout/SpaceAroundEqualsInParameterDefault")
};

crate::regexes! {
    VALUE = r"=\s*(\S+)";
}

struct SpaceAroundEqualsInParameterDefault;

impl<'a> Cop<'a> for SpaceAroundEqualsInParameterDefault {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let [name, equals, value, ..] = cx.tokens_within(node) else {
            return;
        };
        let spaces = (cx.has_space_after(name), cx.has_space_after(equals));
        let is_spaced = cx.is_style("space");
        if spaces == (is_spaced, is_spaced) {
            return;
        }
        let range = cx.range(name.end as usize, value.begin as usize);
        let (kind, operator) = if is_spaced {
            ("missing", " = ")
        } else {
            ("detected", "=")
        };
        cx.add(
            range,
            format!("Surrounding space {kind} in default value assignment."),
            |fix| {
                let captures = VALUE.captures(range.source());
                let rest = captures.and_then(|c| c.get(1)).map_or("", |m| m.as_str());
                fix.replace(range, format!("{operator}{rest}"));
            },
        );
    }
}
