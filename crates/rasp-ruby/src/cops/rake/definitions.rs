use std::collections::HashMap;

use super::task_name;
use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;

#[derive(Default)]
pub(super) struct Definitions {
    lines: HashMap<String, usize>,
}

fn namespaces(node: Node<'_>) -> Option<Vec<&str>> {
    let blocks = node.ancestors().filter(|block| block.is(Kind::Block));
    let mut names: Vec<_> = blocks
        .filter(|block| block.is_method("namespace"))
        .map(|block| task_name(block.send_node()?))
        .collect::<Option<_>>()?;
    names.reverse();
    Some(names)
}

impl Definitions {
    pub(super) fn check<'a>(
        &mut self,
        node: Node<'a>,
        cx: &Cx<'a>,
        kind: &str,
        own_name: Option<&'a str>,
    ) -> Option<()> {
        let mut names = namespaces(node)?;
        names.extend(own_name);
        let name = names.join(":");
        let current = node.first_line();
        if let Some(previous) = self.lines.get(&name) {
            let path = cx.all.smart_path(cx.path());
            let message = format!(
                "{kind} `{name}` is defined at both {path}:{previous} and {path}:{current}."
            );
            cx.offense(node, message);
        } else {
            self.lines.insert(name, current);
        }
        Some(())
    }
}
