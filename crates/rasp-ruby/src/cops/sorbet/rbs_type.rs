use crate::ast::Node;
use crate::kind::Kind;
use std::fmt;

crate::regexes! {
    PLAIN_KEY = r"\A[a-zA-Z_]+[a-zA-Z0-9_]*\z";
}

#[derive(Clone, PartialEq)]
enum Type {
    Any(Vec<Self>),
    All(Vec<Self>),
    Nilable(Box<Self>),
    Plain(String),
}

impl fmt::Display for Type {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Any(types) => write!(formatter, "({})", joined(types, " | ")),
            Self::All(types) => write!(formatter, "({})", joined(types, " & ")),
            Self::Plain(name) => write!(formatter, "{name}"),
            Self::Nilable(inner) => match &**inner {
                Self::Plain(name) if name.starts_with('^') => write!(formatter, "({name})?"),
                inner => write!(formatter, "{inner}?"),
            },
        }
    }
}

fn joined(types: &[Type], separator: &str) -> String {
    let types: Vec<_> = types.iter().map(ToString::to_string).collect();
    types.join(separator)
}

fn unique(types: impl Iterator<Item = Type>) -> Vec<Type> {
    let mut found = Vec::new();
    for kind in types {
        if !found.contains(&kind) {
            found.push(kind);
        }
    }
    found
}

impl Type {
    fn plain(name: &str) -> Self {
        Self::Plain(name.to_owned())
    }

    fn is_plain(&self, expected: &str) -> bool {
        matches!(self, Self::Plain(name) if name == expected)
    }

    fn any(mut types: Vec<Self>) -> Self {
        if types.len() == 1 {
            types.remove(0)
        } else {
            Self::Any(types)
        }
    }

    fn all(mut types: Vec<Self>) -> Self {
        if types.len() == 1 {
            types.remove(0)
        } else {
            Self::All(types)
        }
    }

    fn normalized(&self) -> Self {
        match self {
            Self::Plain(name) if name == "bool" => {
                Self::Any(vec![Self::plain("TrueClass"), Self::plain("FalseClass")])
            }
            Self::Plain(_) => self.clone(),
            Self::Nilable(inner) => Self::Any(vec![Self::plain("NilClass"), inner.normalized()]),
            Self::Any(types) => {
                let types = types.iter().map(Self::normalized);
                Self::any(unique(types.flat_map(|kind| match kind {
                    Self::Any(inner) => inner,
                    kind => vec![kind],
                })))
            }
            Self::All(types) => {
                let types = types.iter().map(Self::normalized);
                Self::all(unique(types.flat_map(|kind| match kind {
                    Self::All(inner) => inner,
                    kind => vec![kind],
                })))
            }
        }
    }

    fn simplified(&self) -> Self {
        match self {
            Self::Plain(_) => self.clone(),
            Self::Nilable(inner) => match &**inner {
                Self::Nilable(_) => inner.simplified(),
                inner if inner.is_plain("untyped") => inner.clone(),
                _ => self.clone(),
            },
            Self::Any(_) => match self.normalized() {
                Self::Any(types) => Self::union(types.iter().map(Self::simplified).collect()),
                kind => kind.simplified(),
            },
            Self::All(_) => match self.normalized() {
                Self::All(types) => Self::All(types.iter().map(Self::simplified).collect()),
                kind => kind.simplified(),
            },
        }
    }

    fn union(mut types: Vec<Self>) -> Self {
        let has = |types: &[Self], name| types.iter().any(|kind| kind.is_plain(name));
        if has(&types, "untyped") {
            return Self::plain("untyped");
        }
        if has(&types, "TrueClass") && has(&types, "FalseClass") {
            types.retain(|kind| !kind.is_plain("TrueClass") && !kind.is_plain("FalseClass"));
            types.push(Self::plain("bool"));
        }
        let is_nilable =
            |kind: &Self| kind.is_plain("NilClass") || matches!(kind, Self::Nilable(_));
        let has_nil = types.iter().any(is_nilable);
        types.retain(|kind| !kind.is_plain("NilClass"));
        let types = types.into_iter().map(|kind| match kind {
            Self::Nilable(inner) => *inner,
            kind => kind,
        });
        let kind = Self::any(unique(types));
        if has_nil {
            Self::Nilable(Box::new(kind))
        } else {
            kind
        }
    }
}

pub(super) fn rbs_type(node: Node<'_>) -> Option<String> {
    read(node).map(|kind| kind.to_string())
}

pub(super) fn simplified_rbs_type(node: Node<'_>) -> Option<String> {
    read(node).map(|kind| kind.simplified().to_string())
}

fn read(node: Node<'_>) -> Option<Type> {
    let text = match node.kind() {
        Kind::Const => Some(constant(node)),
        Kind::Send if is_library_call(node) => return library_call(node, &node.arguments()),
        Kind::Send => call(node),
        Kind::Array => tuple(node),
        Kind::Hash if node.loc_begin().is_some() => shape(node),
        Kind::Begin if node.child_count() == 1 => return read(node.node(0)?),
        _ => None,
    };
    text.map(Type::Plain)
}

fn is_library_call(node: Node<'_>) -> bool {
    !node.has_block_argument()
        && !node.is_method("[]")
        && !is_procedure(node)
        && node.receiver().is_some_and(is_library)
}

fn is_library(node: Node<'_>) -> bool {
    node.is(Kind::Const)
        && node.short_name() == "T"
        && node
            .namespace()
            .is_none_or(|namespace| namespace.is(Kind::Cbase))
}

fn is_library_member(node: Node<'_>, name: &str) -> bool {
    node.is(Kind::Const) && node.short_name() == name && node.namespace().is_some_and(is_library)
}

fn constant_name(node: Node<'_>) -> String {
    let name: String = node.source().split_whitespace().collect();
    let translated = match name.as_str() {
        "T::Array"
        | "T::Enumerable"
        | "T::Enumerator"
        | "T::Enumerator::Chain"
        | "T::Enumerator::Lazy"
        | "T::Hash"
        | "T::Set"
        | "T::Range" => name.strip_prefix("T::"),
        _ => None,
    };
    translated.map(ToOwned::to_owned).unwrap_or(name)
}

fn constant(node: Node<'_>) -> String {
    if is_library_member(node, "Boolean") {
        "bool".to_owned()
    } else {
        constant_name(node)
    }
}

pub(super) fn rbs_types(nodes: &[Node<'_>], separator: &str) -> Option<String> {
    let types: Option<Vec<_>> = nodes.iter().map(|node| rbs_type(*node)).collect();
    types.map(|types| types.join(separator))
}

fn tuple(node: Node<'_>) -> Option<String> {
    let elements: Vec<_> = node.child_nodes().collect();
    let is_plain = node.is_square_brackets();
    Some(format!(
        "[{}]",
        rbs_types(&elements, ", ").filter(|_| is_plain)?
    ))
}

fn shape_key(key: Node<'_>) -> Option<String> {
    if key.is(Kind::Sym) {
        let name = key.sym(0)?;
        return Some(if PLAIN_KEY.is_match(name) {
            format!("{name}: ")
        } else {
            format!("\"{name}\": ")
        });
    }
    let text = key
        .str_value()
        .filter(|text| !text.contains(['\\', '"', '\n']))?;
    Some(format!("\"{text}\" => "))
}

fn shape(node: Node<'_>) -> Option<String> {
    let mut entries = Vec::new();
    for pair in node.child_nodes() {
        if !pair.is(Kind::Pair) || pair.is_value_omission() {
            return None;
        }
        entries.push(shape_key(pair.key()?)? + &rbs_type(pair.value()?)?);
    }
    Some(format!("{{{}}}", entries.join(", ")))
}

fn call(node: Node<'_>) -> Option<String> {
    if node.has_block_argument() {
        return None;
    }
    let arguments = node.arguments();
    if node.is_command("void") && arguments.is_empty() {
        return Some("void".to_owned());
    }
    let receiver = node.receiver()?;
    if node.is_method("[]") {
        return generic(receiver, &arguments);
    }
    is_procedure(node).then(|| procedure(node))?
}

fn generic(receiver: Node<'_>, arguments: &[Node<'_>]) -> Option<String> {
    let parameters = rbs_types(arguments, ", ").filter(|_| !arguments.is_empty())?;
    let name = if is_class_of(receiver) {
        singleton(&receiver.arguments())?
    } else if is_library_member(receiver, "Class") || is_library_member(receiver, "Module") {
        (arguments.len() == 1).then(|| receiver.short_name().to_owned())?
    } else {
        receiver.is(Kind::Const).then(|| constant_name(receiver))?
    };
    Some(format!("{name}[{parameters}]"))
}

fn is_class_of(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.is_method("class_of")
        && node.receiver().is_some_and(is_library)
        && !node.has_block_argument()
}

fn singleton(arguments: &[Node<'_>]) -> Option<String> {
    let [class] = arguments else {
        return None;
    };
    let is_simple = class.is(Kind::Const) && !is_library_member(*class, "Boolean");
    is_simple.then(|| format!("singleton({})", constant_name(*class)))
}

fn library_call(node: Node<'_>, arguments: &[Node<'_>]) -> Option<Type> {
    let name = match node.method_name() {
        "anything" => "top",
        "attached_class" => "instance",
        "noreturn" => "bot",
        "self_type" => "self",
        "untyped" => "untyped",
        "nilable" => return nilable(arguments),
        "class_of" => return singleton(arguments).map(Type::Plain),
        "all" => return combination(arguments).map(Type::All),
        "any" => return combination(arguments).map(Type::Any),
        "type_parameter" => return type_parameter(arguments).map(Type::Plain),
        _ => return None,
    };
    arguments.is_empty().then(|| Type::plain(name))
}

fn nilable(arguments: &[Node<'_>]) -> Option<Type> {
    let [kind] = arguments else {
        return None;
    };
    read(*kind).map(|inner| Type::Nilable(Box::new(inner)))
}

fn combination(arguments: &[Node<'_>]) -> Option<Vec<Type>> {
    let types = arguments.iter().map(|argument| read(*argument)).collect();
    if arguments.len() > 1 { types } else { None }
}

fn type_parameter(arguments: &[Node<'_>]) -> Option<String> {
    let [name] = arguments else {
        return None;
    };
    let name = name.sym(0).filter(|_| name.is(Kind::Sym))?;
    PLAIN_KEY.is_match(name).then(|| name.to_owned())
}

fn is_procedure(node: Node<'_>) -> bool {
    let calls = std::iter::successors(Some(node), |call| {
        call.receiver().filter(|receiver| receiver.is(Kind::Send))
    });
    let first = calls.last().filter(|first| first.is_method("proc"));
    first.and_then(Node::receiver).is_some_and(is_library)
}

fn procedure_parameters(call: Node<'_>) -> Option<Vec<String>> {
    let list = call.first_argument()?;
    if !list.is(Kind::Hash) || list.loc_begin().is_some() {
        return None;
    }
    let mut parameters = Vec::new();
    for pair in list.child_nodes() {
        let is_named = pair.is(Kind::Pair) && pair.is_colon() && !pair.is_value_omission();
        let name = pair.key().filter(|_| is_named)?.sym(0)?;
        parameters.push(format!("{} {name}", rbs_type(pair.value()?)?));
    }
    Some(parameters)
}

fn single_type(call: Node<'_>) -> Option<String> {
    let arguments = call.arguments();
    rbs_types(&arguments, "").filter(|_| arguments.len() == 1)
}

fn procedure(node: Node<'_>) -> Option<String> {
    let mut parameters = Vec::new();
    let mut result = "void".to_owned();
    let mut bound = None;
    let mut call = node;
    while !call.is_method("proc") {
        match call.method_name() {
            "params" => parameters = procedure_parameters(call)?,
            "returns" => result = single_type(call)?,
            "void" => "void".clone_into(&mut result),
            "bind" => bound = Some(single_type(call)?),
            _ => return None,
        }
        call = call.receiver()?;
    }
    let mut text = "^".to_owned();
    if !parameters.is_empty() {
        text += &format!("({}) ", parameters.join(", "));
    }
    if let Some(bound) = bound {
        text += &format!("[self: {bound}] ");
    }
    Some(text + "-> " + &result)
}
