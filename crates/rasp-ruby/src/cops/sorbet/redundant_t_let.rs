use std::collections::HashMap;

use super::lost_comments::has_comment_inside;
use super::replacement::replaced;
use super::scope::is_statically_scoped;
use super::signature::is_signature;
use super::unwrapped_let::unwrap;
use super::version::is_sorbet_at_least;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def, Kind::Casgn],
    autocorrect: true,
    make: |cx| {
        Box::new(RedundantTLet {
            infers_constants: is_sorbet_at_least(cx, "0.6.13304"),
        })
    },
    ..CopDef::new("Sorbet/RedundantTLet")
};

crate::patterns! {
    INSTANCE_VARIABLE = r"(ivasgn _ $(send (const {nil? cbase} :T) :let (lvar $_) $_))";
    CONSTANT = r"(casgn _ _ $(send (const {nil? cbase} :T) :let $_ $_))";
    PARAMETERS = r"(send nil? :params (hash $...))";
}

crate::regexes! {
    SPACES = r"\s+";
    TRAILING_COMMA = r",\s*([)\]\}])";
    COMMA = r",\s*";
    OPEN_PARENTHESIS = r"\(\s*";
    CLOSE_PARENTHESIS = r"\s*\)";
    OPEN_BRACKET = r"\[\s*";
    CLOSE_BRACKET = r"\s*\]";
}

const GENERIC_CLASSES: [&str; 7] = [
    "Array",
    "Class",
    "Enumerator",
    "Hash",
    "Module",
    "Range",
    "Set",
];

struct RedundantTLet {
    infers_constants: bool,
}

fn normalized(source: &str) -> String {
    let source = replaced(source, &SPACES, " ");
    let source = replaced(&source, &TRAILING_COMMA, "");
    let source = replaced(&source, &COMMA, ", ");
    let source = replaced(&source, &OPEN_PARENTHESIS, "(");
    let source = replaced(&source, &CLOSE_PARENTHESIS, ")");
    let source = replaced(&source, &OPEN_BRACKET, "[");
    replaced(&source, &CLOSE_BRACKET, "]").trim().to_owned()
}

fn symbol_key(pair: Node<'_>) -> Option<&str> {
    pair.key().filter(|key| key.is(Kind::Sym))?.sym(0)
}

fn signature_types(method: Node<'_>) -> HashMap<&str, Node<'_>> {
    let is_modified = method.parent().is_some_and(|parent| parent.is(Kind::Send));
    let signature = method.left_sibling().node().filter(|_| !is_modified);
    let signature = signature.filter(|signature| is_signature(*signature));
    let mut calls = signature.into_iter().flat_map(Node::each_node);
    let pairs = calls.find_map(|call| PARAMETERS.captures(call).map(|found| found[0].nodes()));
    let pairs = pairs.unwrap_or_default().into_iter();
    pairs
        .filter_map(|pair| Some((symbol_key(pair)?, pair.value()?)))
        .collect()
}

fn parameter_types(method: Node<'_>) -> HashMap<&str, String> {
    let types = signature_types(method);
    let parameters = method.arguments().into_iter();
    let parameter_type = |parameter: Node<'_>| {
        let name = parameter.sym(0)?;
        let kind = normalized(types.get(name)?.source());
        Some(match parameter.kind() {
            Kind::Restarg => format!("T::Array[{kind}]"),
            Kind::Kwrestarg => format!("T::Hash[Symbol, {kind}]"),
            _ => kind,
        })
    };
    parameters
        .filter_map(|parameter| Some((parameter.sym(0)?, parameter_type(parameter)?)))
        .collect()
}

fn assignments(method: Node<'_>) -> Vec<Node<'_>> {
    let Some(body) = method.body() else {
        return Vec::new();
    };
    if body.is(Kind::Begin) {
        body.child_nodes().collect()
    } else {
        vec![body]
    }
}

fn check_constructor<'a>(cx: &Cx<'a>, method: Node<'a>) {
    let types = parameter_types(method);
    if types.is_empty() {
        return;
    }
    for assignment in assignments(method) {
        let Some(found) = INSTANCE_VARIABLE.captures(assignment) else {
            continue;
        };
        let name = found[1].sym();
        let (Some(assertion), Some(kind)) = (found[0].node(), found[2].node()) else {
            continue;
        };
        if types
            .get(name)
            .is_some_and(|expected| normalized(kind.source()) == *expected)
        {
            let message =
                "Unnecessary T.let. The instance variable type is inferred from the signature.";
            cx.add(assertion, message, |fix| {
                if !has_comment_inside(cx, assertion) {
                    fix.replace(assertion, name);
                }
            });
        }
    }
}

fn constructor_call(value: Node<'_>) -> Option<Node<'_>> {
    let is_frozen = value.is(Kind::Send) && value.is_method("freeze");
    let value = if is_frozen { value.receiver()? } else { value };
    let call = if value.is_any_block() {
        value.send_node()?
    } else {
        value
    };
    let is_constructor = call.is(Kind::Send) && call.is_method("new");
    let class = call.receiver().filter(|_| is_constructor)?;
    class.is(Kind::Const).then_some(call)
}

fn absolute(source: &str) -> &str {
    source.strip_prefix("::").unwrap_or(source)
}

fn check_constant<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let Some(found) = CONSTANT
        .captures(node)
        .filter(|_| is_statically_scoped(node))
    else {
        return;
    };
    let nodes = [&found[0], &found[1], &found[2]].map(|found| found.node());
    let [Some(assertion), Some(value), Some(kind)] = nodes else {
        return;
    };
    let class = constructor_call(value).and_then(Node::receiver);
    let is_inferred = class.filter(|_| kind.is(Kind::Const)).is_some_and(|class| {
        let class = absolute(class.source());
        !GENERIC_CLASSES.contains(&class) && class == absolute(kind.source())
    });
    if is_inferred {
        let message = "Unnecessary T.let. The constant type is inferred from the constructor.";
        cx.add(assertion, message, |fix| unwrap(cx, fix, assertion, value));
    }
}

impl<'a> Cop<'a> for RedundantTLet {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Casgn) {
            if self.infers_constants {
                check_constant(cx, node);
            }
        } else if node.is_method("initialize") {
            check_constructor(cx, node);
        }
    }
}
