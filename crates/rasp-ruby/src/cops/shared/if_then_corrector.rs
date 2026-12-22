use std::fmt::Write as _;

use crate::ast::Node;
use crate::rewriter::Corrector;
use crate::util::spaces;

pub fn correct_if_then<'a>(fix: &mut Corrector<'a>, node: Node<'a>, body_indentation: usize) {
    let indentation = spaces(node.column());
    let body = format!("{indentation}{}", spaces(body_indentation));
    let mut text = String::new();
    let mut current = node;
    loop {
        if current.is_elsif() {
            text.push_str(&indentation);
        }
        _ = writeln!(
            text,
            "{} {}\n{body}{}",
            current.keyword(),
            current.condition().map_or("", Node::source),
            current.if_branch().map_or("nil", Node::source)
        );
        match current.else_branch() {
            None => text.push_str("end"),
            Some(branch) if branch.is_elsif() => {
                current = branch;
                continue;
            }
            Some(branch) => {
                _ = write!(
                    text,
                    "{indentation}else\n{body}{}\n{indentation}end",
                    branch.source()
                );
            }
        }
        break;
    }
    fix.replace(node, text);
}
