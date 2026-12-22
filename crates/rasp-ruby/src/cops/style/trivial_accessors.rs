use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::kind::Kind;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    autocorrect: true,
    make: |_| Box::new(TrivialAccessors),
    ..CopDef::new("Style/TrivialAccessors")
};

struct TrivialAccessors;

fn is_in_module_or_instance_eval(node: Node<'_>) -> bool {
    node.ancestors()
        .find_map(|ancestor| match ancestor.kind() {
            Kind::Class | Kind::Sclass => Some(false),
            Kind::Module => Some(true),
            kind if kind.is_any_block() && ancestor.is_method("instance_eval") => Some(true),
            _ => None,
        })
        .unwrap_or(false)
}

fn is_named_like_variable(node: Node<'_>) -> bool {
    let name = node.method_name();
    let name = name.strip_suffix(['=', '?']).unwrap_or(name);
    node.body()
        .and_then(|body| body.sym(0))
        .and_then(|variable| variable.strip_prefix('@'))
        == Some(name)
}

fn is_checked_name(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let name = node.method_name();
    name != "initialize"
        && !is_allowed_method(cx.config, name)
        && (!cx.config.truthy("ExactNameMatch") || is_named_like_variable(node))
}

fn is_trivial_reader(cx: &Cx<'_>, node: Node<'_>) -> bool {
    !node.has_arguments()
        && node.body().is_some_and(|body| body.is(Kind::Ivar))
        && is_checked_name(cx, node)
        && !(cx.config.truthy("AllowPredicates") && node.is_predicate_method())
}

fn is_trivial_writer(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let arguments = node.arguments();
    let is_assigning_variable = node.body().is_some_and(|body| {
        body.is(Kind::Ivasgn) && body.node(1).is_some_and(|value| value.is(Kind::Lvar))
    });
    is_assigning_variable
        && matches!(arguments[..], [argument] if argument.is(Kind::Arg))
        && is_checked_name(cx, node)
        && !(cx.config.truthy("AllowDSLWriters") && !node.is_assignment_method())
}

fn replacement(node: Node<'_>, kind: &str) -> Option<String> {
    let is_accessor = is_named_like_variable(node)
        && !node.is_predicate_method()
        && (kind == "reader" || node.is_assignment_method());
    if !is_accessor || node.parent().is_some_and(|parent| parent.is(Kind::Send)) {
        return None;
    }
    let name = node.method_name();
    let name = name.strip_suffix('=').unwrap_or(name);
    let accessor = format!("attr_{kind} :{name}");
    if node.is(Kind::Def) {
        return Some(accessor);
    }
    let indentation = spaces(node.column());
    node.is_self_receiver()
        .then(|| format!("class << self\n{indentation}  {accessor}\n{indentation}end"))
}

impl<'a> Cop<'a> for TrivialAccessors {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_root()
            || is_in_module_or_instance_eval(node)
            || (cx.config.truthy("IgnoreClassMethods") && node.is(Kind::Defs))
        {
            return;
        }
        let kind = if is_trivial_reader(cx, node) {
            "reader"
        } else if is_trivial_writer(cx, node) {
            "writer"
        } else {
            return;
        };
        if let Some(keyword) = node.loc_keyword() {
            let message = format!("Use `attr_{kind}` to define trivial {kind} methods.");
            cx.add(keyword, message, |fix| {
                if let Some(accessor) = replacement(node, kind) {
                    fix.replace(node, accessor);
                }
            });
        }
    }
}
