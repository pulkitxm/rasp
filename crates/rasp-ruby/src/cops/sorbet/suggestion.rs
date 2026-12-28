use super::rbs_type::rbs_type;
use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::parse::parse;
use crate::source::Source;

pub(super) struct Placeholders {
    pub(super) parameter: String,
    pub(super) result: String,
}

impl Placeholders {
    pub(super) fn new(cx: &Cx<'_>) -> Self {
        let text = |key: &str| {
            let configured = cx.config.str(key);
            configured.unwrap_or("T.untyped").to_owned()
        };
        Self {
            parameter: text("ParameterTypePlaceholder"),
            result: text("ReturnTypePlaceholder"),
        }
    }

    pub(super) fn suggestion(&self, cx: &Cx<'_>, node: Node<'_>, is_rbs: bool) -> Option<String> {
        if is_rbs {
            let parameter = translated(cx, &self.parameter)?;
            let result = translated(cx, &self.result)?;
            return rbs_suggestion(node, &parameter, &result);
        }
        let names = parameter_names(node)?;
        let names = if !cx.keeps_code() {
            names
        } else if node.is_method("attr_accessor") {
            Vec::new()
        } else {
            Some(names).filter(|names| is_signable(node, names))?
        };
        let result = if returns_nothing(node) {
            "void".to_owned()
        } else {
            format!("returns({})", self.result)
        };
        let parameters: Vec<_> = (names.iter())
            .map(|name| format!("{name}: {}", self.parameter))
            .collect();
        Some(if parameters.is_empty() {
            format!("sig {{ {result} }}")
        } else {
            format!("sig {{ params({}).{result} }}", parameters.join(", "))
        })
    }
}

fn translated(cx: &Cx<'_>, kind: &str) -> Option<String> {
    let source = Source::new(cx.path(), kind.to_owned());
    let parsed = parse(&source, cx.ruby);
    let is_valid = parsed.is_valid();
    parsed.tree.root().filter(|_| is_valid).and_then(rbs_type)
}

fn is_in_singleton(node: Node<'_>) -> bool {
    let scope = node.ancestor_of(&[Kind::Class, Kind::Module, Kind::Sclass]);
    scope.is_some_and(|scope| scope.is(Kind::Sclass))
}

fn returns_nothing(node: Node<'_>) -> bool {
    if node.is(Kind::Send) {
        return node.is_method("attr_writer");
    }
    node.is(Kind::Def) && node.is_method("initialize") && !is_in_singleton(node)
}

fn is_signable(node: Node<'_>, names: &[&str]) -> bool {
    let kinds: Vec<_> = node.arguments().into_iter().map(Node::kind).collect();
    let is_after = |later: Kind, earlier: Kind| {
        let first = kinds.iter().position(|kind| *kind == earlier);
        let last = kinds.iter().rposition(|kind| *kind == later);
        first.zip(last).is_some_and(|(first, last)| first < last)
    };
    let mut repeated = names.iter().enumerate();
    !repeated.any(|(index, name)| names[..index].contains(name))
        && !is_after(Kind::Arg, Kind::Optarg)
        && !is_after(Kind::Kwarg, Kind::Kwoptarg)
        && !node.is_method_in(&["method_added", "singleton_method_added"])
}

fn parameter_names(node: Node<'_>) -> Option<Vec<&str>> {
    if node.is(Kind::Send) {
        if node.is_method("attr_reader") {
            return Some(Vec::new());
        }
        let arguments = node.arguments();
        let [name] = arguments[..] else {
            return None;
        };
        return Some(vec![name.sym(0).filter(|_| name.is(Kind::Sym))?]);
    }
    let named = |parameter: Node<'_>| !parameter.is(Kind::Mlhs);
    let parameters = node.arguments().into_iter();
    parameters
        .map(|parameter| parameter.sym(0).filter(|_| named(parameter)))
        .collect()
}

fn rbs_suggestion(node: Node<'_>, parameter: &str, result: &str) -> Option<String> {
    if node.is(Kind::Send) {
        let is_writer = node.is_method("attr_writer");
        return Some(format!("#: {}", if is_writer { parameter } else { result }));
    }
    let mut parameters = Vec::new();
    let mut block = String::new();
    for argument in node.arguments() {
        let name = argument.sym(0);
        match argument.kind() {
            Kind::Arg => parameters.push(parameter.to_owned()),
            Kind::Optarg => parameters.push(format!("?{parameter}")),
            Kind::Restarg => parameters.push(format!("*{parameter}")),
            Kind::Kwarg => parameters.push(format!("{}: {parameter}", name?)),
            Kind::Kwoptarg => parameters.push(format!("?{}: {parameter}", name?)),
            Kind::Kwrestarg => {
                let name = name.map_or_else(String::new, |name| format!(" {name}"));
                parameters.push(format!("**{parameter}{name}"));
            }
            Kind::Blockarg if parameter == "untyped" => {
                "?{ (?) -> untyped } ".clone_into(&mut block);
            }
            _ => return None,
        }
    }
    let parameters = if parameters.is_empty() {
        String::new()
    } else {
        format!("({}) ", parameters.join(", "))
    };
    let result = if returns_nothing(node) {
        "void"
    } else {
        result
    };
    Some(format!("#: {parameters}{block}-> {result}"))
}
