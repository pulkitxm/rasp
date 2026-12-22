use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["to_enum", "enum_for"],
    make: |_| Box::new(ToEnumArguments),
    ..CopDef::new("Lint/ToEnumArguments")
};

struct ToEnumArguments;

fn is_method_name(node: Node<'_>, name: &str) -> bool {
    match node.kind() {
        Kind::Sym => node.sym(0) == Some(name),
        Kind::Send => {
            node.child_count() == 2
                && node.receiver().is_none()
                && node.is_method_in(&["__method__", "__callee__"])
        }
        _ => false,
    }
}

fn keyword_name(pair: Node<'_>) -> Option<&str> {
    let key = pair.key()?;
    key.sym(0).filter(|_| key.is(Kind::Sym))
}

fn has_keyword_splat(node: Node<'_>) -> bool {
    node.child_nodes().any(Node::is_kwsplat_like)
}

fn is_match(argument: Node<'_>, parameter: Node<'_>) -> bool {
    let name = parameter.sym(0).unwrap_or_default();
    let is_keywords = argument.is(Kind::Hash) && !argument.is_braces();
    match parameter.kind() {
        Kind::Arg | Kind::Restarg => argument.source() == parameter.source(),
        Kind::Optarg => argument.source() == name,
        Kind::Kwoptarg | Kind::Kwarg => {
            is_keywords
                && argument.pairs().into_iter().any(|pair| {
                    keyword_name(pair) == Some(name)
                        && pair
                            .value()
                            .is_some_and(|v| v.is(Kind::Lvar) && v.sym(0) == Some(name))
                })
        }
        Kind::Kwrestarg => {
            is_keywords
                && argument
                    .child_nodes()
                    .any(|child| child.is_kwsplat_like() && child.source() == parameter.source())
        }
        Kind::ForwardArg => argument.is(Kind::ForwardedArgs),
        _ => false,
    }
}

fn is_every_parameter_passed(arguments: &[Node<'_>], parameters: &[Node<'_>]) -> bool {
    let mut index = 0;
    parameters
        .iter()
        .filter(|parameter| !parameter.is(Kind::Blockarg))
        .all(|&parameter| {
            let argument = arguments.get(index);
            index += usize::from(parameter.is_any(&[Kind::Arg, Kind::Restarg, Kind::Optarg]));
            argument.is_some_and(|argument| is_match(*argument, parameter))
        })
}

fn has_kind(nodes: &[Node<'_>], kinds: &[Kind]) -> bool {
    nodes.iter().any(|node| node.is_any(kinds))
}

fn has_extra_positional(arguments: &[Node<'_>], parameters: &[Node<'_>]) -> bool {
    let is_positional = |node: &&Node<'_>| {
        !node.is_any(&[
            Kind::Hash,
            Kind::Kwsplat,
            Kind::BlockPass,
            Kind::ForwardedKwrestarg,
        ])
    };
    let accepted = parameters
        .iter()
        .filter(|node| node.is_any(&[Kind::Arg, Kind::Optarg]))
        .count();
    !has_kind(parameters, &[Kind::Restarg, Kind::ForwardArg])
        && !has_kind(
            arguments,
            &[Kind::Splat, Kind::ForwardedArgs, Kind::ForwardedRestarg],
        )
        && arguments.iter().filter(is_positional).count() > accepted
}

fn has_extra_keywords(arguments: &[Node<'_>], parameters: &[Node<'_>]) -> bool {
    let is_expandable = |node: &Node<'_>| node.is(Kind::ForwardedArgs) || has_keyword_splat(*node);
    let is_accepted = |name: &str| {
        parameters
            .iter()
            .any(|node| node.is_any(&[Kind::Kwarg, Kind::Kwoptarg]) && node.sym(0) == Some(name))
    };
    !has_kind(parameters, &[Kind::Kwrestarg, Kind::ForwardArg])
        && !arguments.iter().any(is_expandable)
        && arguments
            .iter()
            .filter(|node| node.is(Kind::Hash))
            .flat_map(|hash| hash.pairs())
            .filter_map(keyword_name)
            .any(|name| !is_accepted(name))
}

impl<'a> Cop<'a> for ToEnumArguments {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(method) = node.ancestors().find(|ancestor| ancestor.is_any_def()) else {
            return;
        };
        let is_own = node.receiver().is_none_or(|r| r.is(Kind::Self_));
        let arguments = node.arguments();
        let Some((name, arguments)) = arguments.split_first().filter(|_| is_own) else {
            return;
        };
        let parameters = method.arguments();
        if is_method_name(*name, method.method_name())
            && (!is_every_parameter_passed(arguments, &parameters)
                || has_extra_positional(arguments, &parameters)
                || has_extra_keywords(arguments, &parameters))
        {
            cx.offense(node, "Ensure you correctly provided all the arguments.");
        }
    }
}
