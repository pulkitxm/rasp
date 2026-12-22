use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &[
        "class_variables",
        "instance_methods",
        "private_instance_methods",
        "protected_instance_methods",
        "public_instance_methods",
    ],
    autocorrect: true,
    make: |_| Box::new(ModuleMemberExistenceCheck),
    ..CopDef::new("Style/ModuleMemberExistenceCheck")
};

struct ModuleMemberExistenceCheck;

fn replacement_method(node: Node<'_>) -> Option<&'static str> {
    Some(match node.method_name() {
        "class_variables" => "class_variable_defined?",
        "instance_methods" => "method_defined?",
        "private_instance_methods" => "private_method_defined?",
        "protected_instance_methods" => "protected_method_defined?",
        "public_instance_methods" => "public_method_defined?",
        _ => return None,
    })
}

fn is_member_inclusion(node: Node<'_>) -> bool {
    node.is_call()
        && node.is_method_in(&["include?", "member?"])
        && node.child_count() == 3
        && node.receiver().is_some_and(|members| {
            let most = if members.is_method("class_variables") {
                2
            } else {
                3
            };
            members.is_call()
                && replacement_method(members).is_some()
                && members.child_count() <= most
        })
}

fn has_simple_argument(node: Node<'_>) -> bool {
    !node.has_splat_argument()
        && !node.has_block_argument()
        && !node
            .first_argument()
            .is_some_and(|argument| argument.is(Kind::Hash))
}

impl<'a> Cop<'a> for ModuleMemberExistenceCheck {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(parent) = node.parent().filter(|parent| {
            is_member_inclusion(*parent)
                && has_simple_argument(node)
                && has_simple_argument(*parent)
        }) else {
            return;
        };
        let (Some(method), Some(selector), Some(member)) = (
            replacement_method(node),
            node.loc_selector(),
            parent.first_argument(),
        ) else {
            return;
        };
        let member = member.source();
        let replacement = match node.first_argument() {
            Some(inherit) if !node.is_method("class_variables") && !inherit.is(Kind::True) => {
                format!("{method}({member}, {})", inherit.source())
            }
            _ => format!("{method}({member})"),
        };
        let range = selector.join(parent.range().end());
        cx.add(range, format!("Use `{replacement}` instead."), |fix| {
            fix.replace(range, &replacement);
        });
    }
}
