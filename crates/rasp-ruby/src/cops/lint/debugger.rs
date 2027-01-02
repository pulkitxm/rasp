use crate::ast::Node;
use crate::config::{CopConfig, Value};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use rustc_hash::FxHashSet;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    make: |cx| Box::new(Debugger::new(cx)),
    ..CopDef::new("Lint/Debugger")
};

struct Debugger {
    methods: FxHashSet<String>,
    names: FxHashSet<String>,
    requires: FxHashSet<String>,
}

fn flatten(value: &Value) -> Vec<String> {
    match value {
        Value::Array(items) => items.iter().flat_map(flatten).collect(),
        value => value.as_str().map(str::to_owned).into_iter().collect(),
    }
}

fn configured(config: &CopConfig, key: &str) -> FxHashSet<String> {
    config.get(key).map_or_else(FxHashSet::default, |value| {
        value.as_map().map_or_else(
            || flatten(value).into_iter().collect(),
            |map| map.values().flat_map(flatten).collect(),
        )
    })
}

fn chained_method_name(node: Node<'_>) -> String {
    let mut parts = vec![node.method_name().to_owned()];
    let mut receiver = node.receiver();
    while let Some(current) = receiver {
        parts.push(if current.is(Kind::Send) {
            current.method_name().to_owned()
        } else {
            current.const_name().unwrap_or_default()
        });
        receiver = current.receiver();
    }
    parts.reverse();
    parts.join(".")
}

fn is_assumed_usage(node: Node<'_>) -> bool {
    if node.has_arguments() || !node.ancestors().any(Node::is_call) {
        return false;
    }
    let is_argument = node
        .parent()
        .is_some_and(|parent| parent.is_call() || parent.is_literal() || parent.is(Kind::Pair));
    is_argument
        || !node.ancestors().any(|ancestor| {
            ancestor.is_any_block() || ancestor.is(Kind::Kwbegin) || ancestor.is_lambda_or_proc()
        })
}

impl Debugger {
    fn new(cx: &Cx<'_>) -> Self {
        let methods = configured(cx.config, "DebuggerMethods");
        Self {
            names: methods
                .iter()
                .filter_map(|method| method.trim_end_matches('.').rsplit('.').next())
                .map(str::to_owned)
                .collect(),
            methods,
            requires: configured(cx.config, "DebuggerRequires"),
        }
    }

    fn is_debugger_method(&self, node: Node<'_>) -> bool {
        self.names.contains(node.method_name()) && self.methods.contains(&chained_method_name(node))
    }

    fn is_debugger_require(&self, node: Node<'_>) -> bool {
        node.is_method("require")
            && node.child_count() == 3
            && node
                .first_argument()
                .filter(|argument| argument.is(Kind::Str))
                .and_then(Node::str_value)
                .is_some_and(|library| self.requires.contains(library))
    }
}

impl<'a> Cop<'a> for Debugger {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if (self.is_debugger_method(node) || self.is_debugger_require(node))
            && !is_assumed_usage(node)
        {
            cx.offense(
                node,
                format!("Remove debugger entry point `{}`.", node.source()),
            );
        }
    }
}
