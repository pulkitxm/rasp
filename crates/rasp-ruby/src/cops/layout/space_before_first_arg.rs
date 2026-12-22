use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::preceding_following_alignment::AdjacentAlignment;
use crate::kind::Kind;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    make: |_| Box::<SpaceBeforeFirstArg>::default(),
    ..CopDef::new("Layout/SpaceBeforeFirstArg")
};

#[derive(Default)]
struct SpaceBeforeFirstArg {
    alignment: AdjacentAlignment,
}

impl<'a> Cop<'a> for SpaceBeforeFirstArg {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is_command_call() {
            return;
        }
        let (Some(argument), Some(selector)) = (node.first_argument(), node.loc_selector()) else {
            return;
        };
        let argument = argument.range();
        let begin = with_surrounding_space(argument, Space::LEFT).begin_pos();
        let space = cx.range(begin, argument.begin_pos());
        if space.size() == 1 {
            return;
        }
        let is_accepted = || {
            argument.line() != node.first_line()
                || (cx.config.truthy("AllowForAlignment")
                    && self.alignment.is_aligned_with_something(cx, argument))
        };
        if selector.end_pos() == argument.begin_pos() || !is_accepted() {
            cx.add(
                space,
                "Put one space between the method name and the first argument.",
                |fix| fix.replace(space, " "),
            );
        }
    }
}
