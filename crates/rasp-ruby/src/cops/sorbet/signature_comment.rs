use super::rbs_syntax::return_type;
use super::rbs_type::{rbs_type, simplified_rbs_type};
use super::signature::{builders, is_without_runtime};
use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::util::spaces;

const RUNTIME_ONLY: [&str; 3] = ["checked", "on_failure", "soft"];

#[derive(Default)]
struct Signature<'a> {
    type_parameters: Vec<&'a str>,
    parameters: Vec<(&'a str, Node<'a>)>,
    result: Option<String>,
    annotations: Vec<&'static str>,
}

fn named_type(pair: Node<'_>) -> Option<(&str, Node<'_>)> {
    let is_named = pair.is(Kind::Pair) && !pair.is_value_omission();
    let name = pair.key().filter(|key| is_named && key.is(Kind::Sym))?;
    Some((name.sym(0)?, pair.value()?))
}

fn named_types(call: Node<'_>) -> Option<Vec<(&str, Node<'_>)>> {
    let [list] = call.arguments()[..] else {
        return None;
    };
    let pairs = list.is(Kind::Hash).then(|| list.child_nodes())?;
    pairs.map(named_type).collect()
}

fn single_type(call: Node<'_>) -> Option<String> {
    let [kind] = call.arguments()[..] else {
        return None;
    };
    simplified_rbs_type(kind)
}

fn override_annotation(call: Node<'_>) -> Option<&'static str> {
    let Some(options) = call.first_argument() else {
        return Some("# @override");
    };
    match options.source().split_whitespace().collect::<Vec<_>>()[..] {
        ["allow_incompatible:", "true"] => Some("# @override(allow_incompatible: true)"),
        ["allow_incompatible:", ":visibility"] => {
            Some("# @override(allow_incompatible: :visibility)")
        }
        _ => None,
    }
}

impl<'a> Signature<'a> {
    fn read(block: Node<'a>) -> Option<Self> {
        let mut signature = Self::default();
        let calls = builders(block);
        if calls.last()?.receiver().is_some() {
            return None;
        }
        for call in calls {
            signature.apply(call)?;
        }
        if is_without_runtime(block) {
            signature.annotations.push("# @without_runtime");
        }
        if block.send_node()?.has_arguments() {
            signature.annotations.push("# @final");
        }
        Some(signature)
    }

    fn apply(&mut self, call: Node<'a>) -> Option<()> {
        match call.method_name() {
            "params" => self.parameters = named_types(call)?,
            "returns" => self.result = Some(single_type(call)?),
            "void" => self.result = Some("void".to_owned()),
            "type_parameters" => {
                let names = call.arguments().into_iter();
                let names = names.map(|name| name.sym(0).filter(|_| name.is(Kind::Sym)));
                self.type_parameters = names.collect::<Option<_>>()?;
            }
            "abstract" => self.annotations.push("# @abstract"),
            "override" => self.annotations.push(override_annotation(call)?),
            "overridable" => self.annotations.push("# @overridable"),
            name if RUNTIME_ONLY.contains(&name) => {}
            _ => return None,
        }
        Some(())
    }

    fn method_type(&self, method: Node<'a>, is_multiline: bool) -> Option<String> {
        let arguments = method.arguments();
        let is_typed = |argument: &Node<'a>| !argument.is(Kind::Kwnilarg);
        let typed: Vec<_> = arguments.iter().copied().filter(is_typed).collect();
        if typed.len() != self.parameters.len() {
            return None;
        }
        let mut parameters = Vec::new();
        let mut block = String::new();
        for (argument, (name, kind)) in typed.iter().zip(&self.parameters) {
            if argument.sym(0).is_some_and(|expected| expected != *name) {
                return None;
            }
            if argument.is(Kind::Blockarg) {
                block = block_type(*kind)?;
            } else {
                parameters.push(parameter(*argument, &simplified_rbs_type(*kind)?)?);
            }
        }
        if typed.len() < arguments.len() {
            parameters.push("**nil".to_owned());
        }
        let mut text = String::new();
        if !self.type_parameters.is_empty() {
            text += &format!("[{}] ", self.type_parameters.join(", "));
        }
        if !parameters.is_empty() && is_multiline {
            text += &format!("(\n  {}\n) ", parameters.join(",\n  "));
        } else if !parameters.is_empty() {
            text += &format!("({}) ", parameters.join(", "));
        }
        text += &format!("{block}-> {}", self.result.as_deref()?);
        return_type(&text).map(|_| text)
    }

    fn attribute_type(&self, attribute: Node<'a>) -> Option<String> {
        let result = self.result.clone()?;
        let is_written = attribute.is_method("attr_writer") && result == "void";
        let kind = if is_written {
            simplified_rbs_type(self.parameters.first()?.1)?
        } else {
            result
        };
        let is_valid = kind != "void" && return_type(&format!("-> {kind}")).is_some();
        is_valid.then_some(kind)
    }
}

fn parameter(argument: Node<'_>, kind: &str) -> Option<String> {
    let name = argument.sym(0);
    Some(match argument.kind() {
        Kind::Arg => kind.to_owned(),
        Kind::Optarg => format!("?{kind}"),
        Kind::Restarg => format!("*{kind}"),
        Kind::Kwarg => format!("{}: {kind}", name?),
        Kind::Kwoptarg => format!("?{}: {kind}", name?),
        Kind::Kwrestarg => {
            let name = name.map_or_else(String::new, |name| format!(" {name}"));
            format!("**{kind}{name}")
        }
        _ => return None,
    })
}

fn block_type(kind: Node<'_>) -> Option<String> {
    let is_nilable = kind.is(Kind::Send) && kind.is_method("nilable");
    let text = rbs_type(kind)?;
    let inner = if is_nilable {
        kind.first_argument()?
    } else {
        kind
    };
    let mark = if is_nilable { "?" } else { "" };
    let function = rbs_type(inner)?;
    if text == "NilClass" || function == "NilClass" {
        return Some(String::new());
    }
    if function == "untyped" {
        return Some("?{ (?) -> untyped } ".to_owned());
    }
    if inner.is(Kind::Const) && function != "bool" {
        return Some(format!("{mark}{{ (?) -> untyped }} "));
    }
    let function = function.strip_prefix('^')?;
    Some(format!("{mark}{{ {function} }} "))
}

fn comment(text: &str, indent: usize) -> String {
    let separator = format!("\n{}#| ", spaces(indent));
    format!("#: {}", text.replace('\n', &separator))
}

pub(super) fn comments_for<'a>(
    cx: &Cx<'a>,
    blocks: &[Node<'a>],
    definition: Node<'a>,
) -> Option<String> {
    const ORDER: [&str; 5] = [
        "# @without_runtime",
        "# @final",
        "# @abstract",
        "# @override",
        "# @overridable",
    ];
    let signatures: Option<Vec<_>> = blocks.iter().map(|block| Signature::read(*block)).collect();
    let signatures = signatures?;
    let is_method = definition.is_any_def();
    let mut text = String::new();
    for annotation in ORDER {
        let mut all = signatures
            .iter()
            .flat_map(|signature| &signature.annotations);
        let found = all.find(|found| found.split('(').next() == Some(annotation));
        if let Some(found) = found {
            if annotation == "# @abstract" && !is_method {
                return None;
            }
            text += &format!("{found}\n");
        }
    }
    for (index, (block, signature)) in blocks.iter().zip(&signatures).enumerate() {
        let mut indent = 0;
        if index > 0 {
            indent = block.column();
            text += cx
                .range(blocks[index - 1].end_pos(), block.begin_pos())
                .source();
        }
        let kind = if is_method {
            signature.method_type(definition, block.is_multiline())?
        } else {
            signature.attribute_type(definition)?
        };
        text += &comment(&kind, indent);
    }
    Some(text)
}
