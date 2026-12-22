use crate::ast::Node;
use crate::rewriter::Corrector;
use crate::util::spaces;

pub fn correct_to_if_then<'a>(fix: &mut Corrector<'a>, node: Node<'a>, width: usize) {
    fix.replace(node, replacement(node, &spaces(node.column()), width));
}

fn replacement(node: Node<'_>, indentation: &str, width: usize) -> String {
    let body = spaces(width);
    let first = if node.is_elsif() { indentation } else { "" };
    let condition = node.condition().map_or("", Node::source);
    let if_branch = node.if_branch().map_or("nil", Node::source);
    let rest = match node.else_branch() {
        None => "end".to_owned(),
        Some(branch) if branch.is_elsif() => replacement(branch, indentation, width),
        Some(branch) => format!(
            "{indentation}else\n{indentation}{body}{}\n{indentation}end",
            branch.source()
        ),
    };
    format!(
        "{first}{} {condition}\n{indentation}{body}{if_branch}\n{rest}",
        node.keyword()
    )
}
