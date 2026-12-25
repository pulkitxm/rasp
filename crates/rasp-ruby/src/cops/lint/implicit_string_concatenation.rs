use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::inspect;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Dstr],
    autocorrect: true,
    make: |_| Box::new(ImplicitStringConcatenation),
    ..CopDef::new("Lint/ImplicitStringConcatenation")
};

struct ImplicitStringConcatenation;

fn is_string(node: Node<'_>) -> bool {
    node.is_any(&[Kind::Str, Kind::Dstr])
}

fn is_bad_pair(left: Node<'_>, right: Node<'_>) -> bool {
    let source = left.source();
    is_string(left)
        && is_string(right)
        && left.last_line() == right.first_line()
        && ['\'', '"']
            .iter()
            .any(|quote| source.starts_with(*quote) && source.ends_with(*quote))
}

fn is_empty(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Str => node.child(0).bytes().is_some_and(<[u8]>::is_empty),
        Kind::Dstr => node.child_nodes().all(is_empty),
        _ => node.source().is_empty(),
    }
}

fn content(node: Node<'_>) -> Vec<u8> {
    if node.is(Kind::Str) {
        return node.child(0).bytes().unwrap_or_default().to_vec();
    }
    node.child_nodes().flat_map(content).collect()
}

fn display(node: Node<'_>) -> String {
    if node.source().contains('\n') {
        inspect(&String::from_utf8_lossy(&content(node)))
    } else {
        node.source().to_owned()
    }
}

impl<'a> Cop<'a> for ImplicitStringConcatenation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let intended = match node.parent().map(Node::kind) {
            Some(Kind::Array) => {
                " Or, if they were intended to be separate array elements, separate them with a \
                 comma."
            }
            Some(Kind::Send) => {
                " Or, if they were intended to be separate method arguments, separate them with a \
                 comma."
            }
            _ => "",
        };
        let parts: Vec<_> = node.child_nodes().collect();
        for pair in parts.windows(2) {
            let &[left, right] = pair else {
                continue;
            };
            if !is_bad_pair(left, right) {
                continue;
            }
            let message = format!(
                "Combine {} and {} into a single string literal, rather than using implicit \
                 string concatenation.{intended}",
                display(left),
                display(right)
            );
            cx.add(left.range().join(right.range()), message, |fix| {
                if is_empty(left) {
                    fix.remove(left);
                } else if is_empty(right) {
                    fix.remove(right);
                } else {
                    fix.replace(left.range().end().join(right.range().begin()), " + ");
                }
            });
        }
    }
}
