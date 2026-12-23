mod affix;
mod ancestors_include;
mod array_semi_infinite_range_slice;
mod big_decimal_with_numeric_argument;
mod bind_call;
mod block_given_with_explicit_block;
mod caller;
mod case_when_splat;
mod casecmp;
mod chain_array_allocation;
mod collection_literal_in_loop;
mod compare_with_block;
mod concurrent_monotonic_time;
mod constant_regexp;
mod count;
mod delete_prefix;
mod delete_suffix;
mod detect;
mod double_start_end_with;
mod end_with;
mod fixed_size;
mod flat_map;
mod inefficient_hash_search;
mod io_readlines;
mod last_match;
mod map_compact;
mod map_method_chain;
mod method_object_as_block;
mod open_struct;
mod range_include;
mod redundant_block_call;
mod redundant_equality_comparison_block;
mod redundant_match;
mod redundant_merge;
mod redundant_sort_block;
mod redundant_split_regexp_argument;
mod redundant_string_chars;
mod regexp_match;
mod reverse_each;
mod reverse_first;
mod select_map;
mod size;
mod sort;
mod sort_reverse;
mod squeeze;
mod start_with;
mod string_bytesize;
mod string_identifier_argument;
mod string_include;
mod string_replacement;
mod sum;
mod times_map;
mod unfreeze_string;
mod uri_default_parser;
mod zip_without_block;

use crate::ast::Node;
use crate::cop::CopDef;
use crate::kind::Kind;

const ENUMERABLE_METHODS: &[&str] = &[
    "all?",
    "any?",
    "chain",
    "chunk",
    "chunk_while",
    "collect",
    "collect_concat",
    "compact",
    "count",
    "cycle",
    "detect",
    "drop",
    "drop_while",
    "each",
    "each_cons",
    "each_entry",
    "each_slice",
    "each_with_index",
    "each_with_object",
    "entries",
    "filter",
    "filter_map",
    "find",
    "find_all",
    "find_index",
    "first",
    "flat_map",
    "grep",
    "grep_v",
    "group_by",
    "include?",
    "inject",
    "lazy",
    "map",
    "max",
    "max_by",
    "member?",
    "min",
    "min_by",
    "minmax",
    "minmax_by",
    "none?",
    "one?",
    "partition",
    "reduce",
    "reject",
    "reverse_each",
    "select",
    "slice_after",
    "slice_before",
    "slice_when",
    "sort",
    "sort_by",
    "sum",
    "take",
    "take_while",
    "tally",
    "to_a",
    "to_h",
    "to_set",
    "uniq",
    "zip",
];

pub(super) const LOOPS: &[&str] = &[
    "downto",
    "each",
    "each_char",
    "each_cons",
    "each_entry",
    "each_key",
    "each_line",
    "each_pair",
    "each_slice",
    "each_value",
    "each_with_index",
    "each_with_object",
    "reverse_each",
    "times",
    "upto",
];

fn sources(nodes: &[Node<'_>]) -> String {
    let sources: Vec<_> = nodes.iter().map(|node| node.source()).collect();
    sources.join(", ")
}

fn is_shadowed(name: &str, node: Node<'_>, method: Node<'_>) -> bool {
    node.ancestors()
        .take_while(|ancestor| !ancestor.same(method))
        .any(|ancestor| {
            let is_scope = ancestor.is_any(&[
                Kind::Def,
                Kind::Defs,
                Kind::Class,
                Kind::Module,
                Kind::Sclass,
            ]);
            is_scope
                || ancestor.is_any_block()
                    && ancestor
                        .arguments()
                        .into_iter()
                        .flat_map(Node::each_node)
                        .any(|argument| argument.sym(0) == Some(name))
        })
}

fn is_bound_by_a_match(name: &str, method: Node<'_>) -> bool {
    let groups = [format!("(?<{name}>"), format!("(?'{name}'")];
    method.each_node().any(|node| match node.kind() {
        Kind::MatchVar => node.sym(0) == Some(name),
        Kind::MatchWithLvasgn => groups.iter().any(|group| node.source().contains(group)),
        _ => false,
    })
}

fn is_result_used(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    let is_last = parent
        .last_child()
        .node()
        .is_some_and(|last| last.same(node));
    let is_condition = parent.node(0).is_some_and(|first| first.same(node));
    match parent.kind() {
        Kind::Begin | Kind::Kwbegin => is_last && is_result_used(parent),
        Kind::If | Kind::Case => is_condition || is_result_used(parent),
        Kind::When => !is_last || is_result_used(parent),
        Kind::Rescue | Kind::Resbody | Kind::Ensure => is_result_used(parent),
        Kind::While | Kind::Until | Kind::WhilePost | Kind::UntilPost => is_condition,
        Kind::For => !is_last,
        Kind::Class | Kind::Module | Kind::Sclass => !is_last,
        Kind::Def => !is_last || parent.method_name() != "initialize",
        kind if kind.is_any_block() && is_condition => is_result_used(parent),
        kind if kind.is_any_block() => !parent.is_method_in(LOOPS),
        _ => true,
    }
}

pub static COPS: &[&CopDef] = &[
    &ancestors_include::COP,
    &array_semi_infinite_range_slice::COP,
    &big_decimal_with_numeric_argument::COP,
    &bind_call::COP,
    &block_given_with_explicit_block::COP,
    &caller::COP,
    &case_when_splat::COP,
    &casecmp::COP,
    &chain_array_allocation::COP,
    &collection_literal_in_loop::COP,
    &compare_with_block::COP,
    &concurrent_monotonic_time::COP,
    &constant_regexp::COP,
    &count::COP,
    &delete_prefix::COP,
    &delete_suffix::COP,
    &detect::COP,
    &double_start_end_with::COP,
    &end_with::COP,
    &fixed_size::COP,
    &flat_map::COP,
    &inefficient_hash_search::COP,
    &io_readlines::COP,
    &map_compact::COP,
    &map_method_chain::COP,
    &method_object_as_block::COP,
    &open_struct::COP,
    &range_include::COP,
    &redundant_block_call::COP,
    &redundant_equality_comparison_block::COP,
    &redundant_match::COP,
    &redundant_merge::COP,
    &redundant_sort_block::COP,
    &redundant_split_regexp_argument::COP,
    &redundant_string_chars::COP,
    &regexp_match::COP,
    &reverse_each::COP,
    &reverse_first::COP,
    &select_map::COP,
    &size::COP,
    &sort_reverse::COP,
    &squeeze::COP,
    &start_with::COP,
    &string_bytesize::COP,
    &string_identifier_argument::COP,
    &string_include::COP,
    &string_replacement::COP,
    &sum::COP,
    &times_map::COP,
    &unfreeze_string::COP,
    &uri_default_parser::COP,
    &zip_without_block::COP,
];
