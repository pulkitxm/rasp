use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Module, Kind::Class],
    make: |_| Box::new(IneffectiveAccessModifier),
    ..CopDef::new("Lint/IneffectiveAccessModifier")
};

struct IneffectiveAccessModifier;

fn private_class_methods<'a>(cx: &Cx<'a>, body: Node<'a>) -> Option<Vec<&'a str>> {
    let mut names = Vec::new();
    for call in body.each_node() {
        if !call.is(Kind::Send) || !call.is_command("private_class_method") {
            continue;
        }
        for argument in call.arguments() {
            match argument.kind() {
                Kind::Sym => names.extend(argument.sym(0)),
                Kind::True | Kind::False | Kind::Nil => {
                    cx.abort();
                    return None;
                }
                _ => {}
            }
        }
    }
    Some(names)
}

fn message(modifier: Node<'_>) -> String {
    let visibility = modifier.method_name();
    let alternative = if visibility == "private" {
        "`private_class_method` or `private` inside a `class << self` block"
    } else {
        "`protected` inside a `class << self` block"
    };
    format!(
        "`{visibility}` (on line {}) does not make singleton methods {visibility}. \
         Use {alternative} instead.",
        modifier.first_line()
    )
}

fn check<'a>(
    cx: &Cx<'a>,
    body: Node<'a>,
    mut ignored: Option<Vec<&'a str>>,
    mut modifier: Option<Node<'a>>,
) {
    for child in body.child_nodes() {
        match child.kind() {
            Kind::Send
                if child.is_bare_access_modifier() && !child.is_method("module_function") =>
            {
                modifier = Some(child);
            }
            Kind::Defs | Kind::Kwbegin => {
                if ignored.is_none() {
                    ignored = private_class_methods(cx, body);
                }
                let Some(names) = &ignored else {
                    return;
                };
                if child.is(Kind::Kwbegin) {
                    check(cx, child, Some(names.clone()), modifier);
                } else if let Some(modifier) = modifier
                    && !modifier.is_method("public")
                    && !names.contains(&child.method_name())
                    && let Some(keyword) = child.loc_keyword()
                {
                    cx.offense(keyword, message(modifier));
                }
            }
            _ => {}
        }
    }
}

impl<'a> Cop<'a> for IneffectiveAccessModifier {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(body) = node.body().filter(|body| body.is(Kind::Begin)) {
            check(cx, body, None, None);
        }
    }
}
