use crate::ast::Node;
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::inspect;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["define"],
    make: |_| Box::new(DataDefineOverride),
    ..CopDef::new("Lint/DataDefineOverride")
};

struct DataDefineOverride;

const DATA_METHODS: &[&str] = &[
    "!",
    "!=",
    "!~",
    "<=>",
    "==",
    "===",
    "__id__",
    "__send__",
    "class",
    "clone",
    "deconstruct",
    "deconstruct_keys",
    "define_singleton_method",
    "display",
    "dup",
    "enum_for",
    "eql?",
    "equal?",
    "extend",
    "freeze",
    "frozen?",
    "hash",
    "inspect",
    "instance_eval",
    "instance_exec",
    "instance_of?",
    "instance_variable_defined?",
    "instance_variable_get",
    "instance_variable_set",
    "instance_variables",
    "is_a?",
    "itself",
    "kind_of?",
    "members",
    "method",
    "methods",
    "nil?",
    "object_id",
    "private_methods",
    "protected_methods",
    "public_method",
    "public_methods",
    "public_send",
    "remove_instance_variable",
    "respond_to?",
    "send",
    "singleton_class",
    "singleton_method",
    "singleton_methods",
    "tap",
    "then",
    "to_enum",
    "to_h",
    "to_s",
    "with",
    "yield_self",
];

impl<'a> Cop<'a> for DataDefineOverride {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.receiver().is_some_and(|r| r.is_global_const("Data")) {
            return;
        }
        for member in node.arguments() {
            let (name, shown) = match member.kind() {
                Kind::Sym => {
                    let name = member.sym(0).unwrap_or_default();
                    (name, Value::Sym(name.to_owned()).inspect())
                }
                Kind::Str => {
                    let name = member.str_value().unwrap_or_default();
                    (name, inspect(name))
                }
                _ => continue,
            };
            if DATA_METHODS.contains(&name) {
                let message =
                    format!("`{shown}` member overrides `Data#{name}` and it may be unexpected.");
                cx.offense(member, message);
            }
        }
    }
}
