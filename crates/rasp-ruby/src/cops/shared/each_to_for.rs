use crate::ast::Node;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::is_space;

crate::regexes! {
    TRAILING_COMMA = r",\s*\|\z";
}

fn loop_variable(argument: Node<'_>) -> String {
    if !argument.is(Kind::Mlhs) {
        return argument.source().to_owned();
    }
    let variables = loop_variables(argument);
    let is_lone = argument.child_count() == 1
        && argument
            .node(0)
            .is_some_and(|first| !first.is(Kind::Restarg));
    format!("({variables}{})", if is_lone { "," } else { "" })
}

fn loop_variables(node: Node<'_>) -> String {
    let variables: Vec<_> = node.child_nodes().map(loop_variable).collect();
    variables.join(", ")
}

fn is_padding_needed(node: Node<'_>, position: usize) -> bool {
    node.src().char(position).is_some_and(|c| !is_space(c))
}

pub fn correct_each_to_for<'a>(
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    collection: Node<'a>,
) -> Option<()> {
    let arguments = node.args_node().filter(|_| node.has_arguments());
    let variables = arguments.map_or_else(
        || "_".to_owned(),
        |arguments| {
            let comma = if TRAILING_COMMA.is_match(arguments.source()) {
                ","
            } else {
                ""
            };
            format!("{}{comma}", loop_variables(arguments))
        },
    );
    fix.insert_before(node, format!("for {variables} in "));
    let opening = arguments.map_or(node.loc_begin()?, Node::range);
    let range = collection.range().end().join(opening.end());
    let padding = if is_padding_needed(node, range.end_pos()) {
        " "
    } else {
        ""
    };
    fix.replace(range, format!(" do{padding}"));
    if node.is_braces() {
        let end = node.loc_end()?;
        let padding = if is_padding_needed(node, end.begin_pos() - 1) {
            " "
        } else {
            ""
        };
        fix.replace(end, format!("{padding}end"));
    }
    Some(())
}
