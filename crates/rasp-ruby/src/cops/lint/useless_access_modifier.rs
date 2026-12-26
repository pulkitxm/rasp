use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Module,
        Kind::Sclass,
        Kind::Itblock,
        Kind::Numblock,
        Kind::Begin,
        Kind::Class,
        Kind::Block,
    ],
    autocorrect: true,
    may_change_code: true,
    make: |cx| {
        let methods = |key| {
            let mut names = cx.config.strings(key);
            names.retain(|name| name != "included");
            names
        };
        Box::new(UselessAccessModifier {
            method_creating: methods("MethodCreatingMethods"),
            context_creating: methods("ContextCreatingMethods"),
            is_active_support: cx.all.active_support_extensions_enabled(),
        })
    },
    ..CopDef::new("Lint/UselessAccessModifier")
};

struct UselessAccessModifier {
    method_creating: Vec<String>,
    context_creating: Vec<String>,
    is_active_support: bool,
}

#[derive(Clone, Copy)]
struct State<'a> {
    visibility: Option<&'a str>,
    unused: Option<Node<'a>>,
}

fn report<'a>(cx: &Cx<'a>, node: Node<'a>, current: Option<&str>) {
    let current = current.unwrap_or_default();
    let message = format!("Useless `{current}` access modifier.");
    cx.add(node, message, |fix| {
        fix.remove(by_whole_lines(node, true));
    });
}

fn is_access_modifier(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && (node.is_bare_access_modifier() || node.is_method("private_class_method"))
}

fn after_modifier<'a>(cx: &Cx<'a>, node: Node<'a>, state: State<'a>) -> State<'a> {
    let name = node.method_name();
    if node.is_bare_access_modifier() {
        let mut unused = state.unused;
        if state.visibility == Some(name) {
            report(cx, node, Some(name));
        } else {
            if let Some(unused) = unused {
                report(cx, unused, state.visibility);
            }
            unused = Some(node);
        }
        State {
            visibility: Some(name),
            unused,
        }
    } else if node.has_arguments() {
        State {
            visibility: None,
            unused: None,
        }
    } else {
        report(cx, node, Some(name));
        state
    }
}

impl UselessAccessModifier {
    fn is_method_definition(&self, node: Node<'_>) -> bool {
        let defines_method = |call: Option<Node<'_>>| {
            call.is_some_and(|n| n.is(Kind::Send) && n.is_command("define_method"))
        };
        match node.kind() {
            Kind::Def => true,
            Kind::Send if node.receiver().is_none() => {
                node.is_method_in(&[
                    "attr",
                    "attr_reader",
                    "attr_writer",
                    "attr_accessor",
                    "define_method",
                ]) || self.method_creating.iter().any(|name| node.is_method(name))
            }
            _ => defines_method(node.send_node()),
        }
    }

    fn is_eval_call(&self, node: Node<'_>) -> bool {
        let creates_context = |send: Node<'_>| {
            let is_class_eval = send.is_method_in(&["class_eval", "instance_eval"]);
            (is_class_eval && !send.has_arguments())
                || (send.receiver().is_none_or(|n| n.is(Kind::Const))
                    && self
                        .context_creating
                        .iter()
                        .any(|name| send.is_method(name)))
        };
        node.is_class_constructor()
            || node
                .send_node()
                .is_some_and(|send| send.is(Kind::Send) && creates_context(send))
    }

    fn is_included_block(&self, node: Node<'_>) -> bool {
        self.is_active_support && node.is_method("included")
    }

    fn check_scope<'a>(&self, cx: &Cx<'a>, node: Node<'a>) {
        let state = State {
            visibility: Some("public"),
            unused: None,
        };
        let state = self.check_children(cx, node, state);
        if let Some(unused) = state.unused {
            report(cx, unused, state.visibility);
        }
    }

    fn check_children<'a>(&self, cx: &Cx<'a>, node: Node<'a>, mut state: State<'a>) -> State<'a> {
        let is_included = |child: Node<'_>| child.is(Kind::Block) && self.is_included_block(child);
        for child in node.child_nodes().filter(|child| !is_included(*child)) {
            if is_access_modifier(child) {
                state = after_modifier(cx, child, state);
            } else if self.is_method_definition(child) {
                state.unused = None;
            } else if child.is_any(&[Kind::Module, Kind::Class, Kind::Sclass])
                || self.is_eval_call(child)
            {
                self.check_scope(cx, child);
            } else if !child.is(Kind::Defs) {
                state = self.check_children(cx, child, state);
            }
        }
        state
    }
}

impl<'a> Cop<'a> for UselessAccessModifier {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Begin) {
            if node.is_root() {
                for child in node
                    .child_nodes()
                    .filter(|child| is_access_modifier(*child))
                {
                    let state = State {
                        visibility: Some(child.method_name()),
                        unused: None,
                    };
                    after_modifier(cx, child, state);
                }
            }
            return;
        }
        if node.is_any_block() && !self.is_eval_call(node) && !self.is_included_block(node) {
            return;
        }
        let Some(body) = node.body() else {
            return;
        };
        if body.is(Kind::Begin) {
            self.check_scope(cx, body);
        } else if body.is(Kind::Send) && body.is_bare_access_modifier() {
            report(cx, body, Some(body.method_name()));
        }
    }
}
