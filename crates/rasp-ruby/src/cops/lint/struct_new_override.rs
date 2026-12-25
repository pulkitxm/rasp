use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::inspect;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["new"],
    make: |_| Box::new(StructNewOverride),
    ..CopDef::new("Lint/StructNewOverride")
};

const STRUCT_METHODS: &[&str] = &[
    "!",
    "!=",
    "!~",
    "<=>",
    "==",
    "===",
    "[]",
    "[]=",
    "__id__",
    "__send__",
    "all?",
    "any?",
    "chain",
    "chunk",
    "chunk_while",
    "class",
    "clone",
    "collect",
    "collect_concat",
    "compact",
    "count",
    "cycle",
    "deconstruct",
    "deconstruct_keys",
    "define_singleton_method",
    "detect",
    "dig",
    "display",
    "drop",
    "drop_while",
    "dup",
    "each",
    "each_cons",
    "each_entry",
    "each_pair",
    "each_slice",
    "each_with_index",
    "each_with_object",
    "entries",
    "enum_for",
    "eql?",
    "equal?",
    "extend",
    "filter",
    "filter_map",
    "find",
    "find_all",
    "find_index",
    "first",
    "flat_map",
    "freeze",
    "frozen?",
    "grep",
    "grep_v",
    "group_by",
    "hash",
    "include?",
    "inject",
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
    "lazy",
    "length",
    "map",
    "max",
    "max_by",
    "member?",
    "members",
    "method",
    "methods",
    "min",
    "min_by",
    "minmax",
    "minmax_by",
    "nil?",
    "none?",
    "object_id",
    "one?",
    "partition",
    "private_methods",
    "protected_methods",
    "public_method",
    "public_methods",
    "public_send",
    "reduce",
    "reject",
    "remove_instance_variable",
    "respond_to?",
    "reverse_each",
    "select",
    "send",
    "singleton_class",
    "singleton_method",
    "singleton_methods",
    "size",
    "slice_after",
    "slice_before",
    "slice_when",
    "sort",
    "sort_by",
    "sum",
    "take",
    "take_while",
    "tally",
    "tap",
    "then",
    "to_a",
    "to_enum",
    "to_h",
    "to_s",
    "to_set",
    "uniq",
    "values",
    "values_at",
    "yield_self",
    "zip",
];

struct StructNewOverride;

impl<'a> Cop<'a> for StructNewOverride {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.receiver().is_some_and(|n| n.is_global_const("Struct")) {
            return;
        }
        for (index, argument) in node.arguments().into_iter().enumerate() {
            let (name, shown) = match argument.kind() {
                Kind::Sym => (
                    argument.sym(0),
                    argument.sym(0).map(|name| format!(":{name}")),
                ),
                Kind::Str if index > 0 => (argument.str_value(), argument.str_value().map(inspect)),
                _ => continue,
            };
            let Some((name, shown)) = name.zip(shown) else {
                continue;
            };
            if STRUCT_METHODS.contains(&name) {
                let message =
                    format!("`{shown}` member overrides `Struct#{name}` and it may be unexpected.");
                cx.offense(argument, message);
            }
        }
    }
}
