use crate::ast::Node;
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use indexmap::IndexMap;
use rustc_hash::FxHashMap;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |cx| {
        Box::new(SingleLineBlockParams {
            methods: methods(cx),
        })
    },
    ..CopDef::new("Style/SingleLineBlockParams")
};

struct SingleLineBlockParams {
    methods: FxHashMap<String, Vec<String>>,
}

fn methods(cx: &Cx<'_>) -> FxHashMap<String, Vec<String>> {
    let mut out = FxHashMap::default();
    let methods = cx.config.get("Methods").and_then(Value::as_array);
    for (name, params) in methods
        .into_iter()
        .flatten()
        .filter_map(|method| method.as_map()?.first())
    {
        out.entry(name.clone()).or_insert_with(|| params.strings());
    }
    out
}

fn preferred_names<'a>(arguments: &[Node<'a>], targets: &[String]) -> IndexMap<&'a str, String> {
    arguments
        .iter()
        .zip(targets)
        .map(|(argument, target)| {
            let current = argument.source();
            let prefix = if current.starts_with('_') { "_" } else { "" };
            (current, format!("{prefix}{target}"))
        })
        .collect()
}

fn is_node_kept(node: Node<'_>, names: &IndexMap<&str, String>) -> bool {
    let is_new = |name: &str| names.values().any(|new| new == name);
    let name = node.sym(0).unwrap_or_default();
    match node.kind() {
        Kind::Lvar if names.contains_key(name) => !node
            .parent()
            .is_some_and(|parent| parent.is(Kind::Pair) && parent.is_value_omission()),
        Kind::Lvar => !is_new(name),
        Kind::Send => {
            node.child_count() > 2
                || node.receiver().is_some()
                || node.is_parenthesized()
                || !is_new(node.method_name())
        }
        Kind::Lvasgn | Kind::MatchVar => !names.contains_key(name) && !is_new(name),
        kind if kind.is_argument() => !names.contains_key(name),
        _ => true,
    }
}

impl SingleLineBlockParams {
    fn names<'a>(&self, block: Node<'a>) -> Option<IndexMap<&'a str, String>> {
        if !block.is_single_line() || block.receiver().is_none() {
            return None;
        }
        let targets = self.methods.get(block.method_name())?;
        let arguments = block.arguments();
        let is_eligible = !arguments.is_empty()
            && arguments.len() <= targets.len()
            && arguments.iter().all(|argument| argument.is(Kind::Arg));
        let is_matching = arguments.iter().zip(targets).all(|(argument, target)| {
            argument.sym(0).unwrap_or_default().trim_start_matches('_') == target
        });
        (is_eligible && !is_matching).then(|| preferred_names(&arguments, targets))
    }

    fn is_renaming_safe<'a>(&self, block: Node<'a>, names: &IndexMap<&'a str, String>) -> bool {
        let is_renamed_alike = |node: Node<'a>| {
            node.ancestors()
                .take_while(|ancestor| *ancestor != block)
                .any(|ancestor| {
                    ancestor.is(Kind::Block)
                        && self.names(ancestor).as_ref() == Some(names)
                        && self.is_renaming_safe(ancestor, names)
                })
        };
        let mut call = block.send_node().into_iter().flat_map(Node::each_node);
        let mut body = block.body().into_iter().flat_map(Node::each_node);
        call.all(|node| {
            !node.is(Kind::Lvar) || !names.contains_key(node.source()) || is_renamed_alike(node)
        }) && body.all(|node| is_node_kept(node, names))
    }
}

impl<'a> Cop<'a> for SingleLineBlockParams {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(names), Some(args)) = (self.names(node), node.args_node()) else {
            return;
        };
        let method = node.method_name();
        let joined = names.values().cloned().collect::<Vec<_>>().join(", ");
        let message = format!("Name `{method}` block params `|{joined}|`.");
        cx.add(args, message, |fix| {
            if !self.is_renaming_safe(node, &names) {
                return;
            }
            fix.replace(args, format!("|{joined}|"));
            for variable in node.descendants_of(&[Kind::Lvar]) {
                if let Some(name) = names.get(variable.source()) {
                    fix.replace(variable, name);
                }
            }
        });
    }
}
