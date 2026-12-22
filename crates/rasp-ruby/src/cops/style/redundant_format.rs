use crate::ast::Child;
use crate::ast::Node;
use crate::ast::int_text;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::format_string::{FormatSequence, format_sequences};
use crate::cops::shared::sprintf::{Argument, sprintf};
use crate::kind::Kind;
use crate::util::inspect;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["format", "sprintf"],
    autocorrect: true,
    make: |_| Box::new(RedundantFormat),
    ..CopDef::new("Style/RedundantFormat")
};

struct RedundantFormat;

fn is_number_of(node: Node<'_>, kind: Kind, operator: &str) -> bool {
    let node = if node.is(Kind::Begin) && node.child_count() == 1 {
        node.node(0)
    } else {
        Some(node)
    };
    node.is_some_and(|node| {
        node.is(kind)
            || (node.is(Kind::Send)
                && node.child_count() == 3
                && node.is_method(operator)
                && node.node(0).is_some_and(|left| left.is(Kind::Int))
                && node.node(2).is_some_and(|right| right.is(kind)))
    })
}

fn is_numeric(node: Node<'_>) -> bool {
    node.kind().is_numeric()
        || node.is(Kind::Str)
        || is_number_of(node, Kind::Rational, "/")
        || is_number_of(node, Kind::Complex, "+")
}

fn is_acceptable_literal(node: Node<'_>) -> bool {
    let kind = node.kind();
    matches!(kind, Kind::Str | Kind::Dstr | Kind::Nil)
        || kind.is_any_sym()
        || kind.is_numeric()
        || kind.is_boolean()
}

fn hash_value(hash: Node<'_>) -> Option<Argument> {
    let pairs = hash.pairs().into_iter().map(|pair| {
        let key = pair.key()?;
        let name = match key.kind() {
            Kind::Sym => key.sym(0).map(str::to_owned),
            kind if kind.is_any_str() || kind.is_numeric() => None,
            _ => return None,
        };
        Some((name, argument_value(pair.value()?)?))
    });
    pairs.collect::<Option<_>>().map(Argument::Hash)
}

fn argument_value(node: Node<'_>) -> Option<Argument> {
    let node = if node.is(Kind::Begin) {
        node.node(0)?
    } else {
        node
    };
    let source = node.source();
    Some(match (node.kind(), node.child(0)) {
        (Kind::Nil, _) => Argument::Nil,
        (Kind::Hash, _) => hash_value(node)?,
        (Kind::Dsym, Child::Node(first)) => Argument::Str(first.source().to_owned()),
        (Kind::Dstr, _) => Argument::Str(node.dstr_value()?),
        (Kind::Str, value) => Argument::Str(value.str()?.to_owned()),
        (Kind::Sym, name) => Argument::Sym(name.sym()?.to_owned()),
        (Kind::Int, Child::Int(number)) => Argument::Int(int_text(number)),
        (Kind::Float, number) => Argument::Float(number.float()?),
        (Kind::Dsym, _) => return None,
        (Kind::Xstr, _) => Argument::Unprintable,
        _ if is_number_of(node, Kind::Rational, "/") => Argument::rational(source)?,
        _ if is_number_of(node, Kind::Complex, "+") => Argument::complex(source)?,
        _ => Argument::Str(source.to_owned()),
    })
}

fn trailing_number(text: &str) -> Option<usize> {
    let rest = text.trim_end_matches(|c: char| c.is_ascii_digit());
    text[rest.len()..].parse().ok()
}

fn find_argument<'a>(
    sequence: &FormatSequence<'_>,
    arguments: &mut Vec<Node<'a>>,
) -> Option<Node<'a>> {
    let nth =
        |arguments: &[Node<'a>], number: usize| arguments.get(number.checked_sub(1)?).copied();
    let hash = arguments.iter().find(|argument| argument.is(Kind::Hash));
    if let (Some(hash), Some(name)) = (hash, sequence.name) {
        return hash
            .each_node()
            .filter(|pair| pair.is(Kind::Pair))
            .find(|pair| {
                pair.key()
                    .is_some_and(|key| key.is(Kind::Sym) && key.sym(0) == Some(name))
            })?
            .value();
    }
    if let Some(width) = sequence.width.filter(|width| width.starts_with('*')) {
        let number = if width == "*" {
            1
        } else {
            trailing_number(width.trim_end_matches('$'))?
        };
        if !nth(arguments, number).is_some_and(is_numeric) {
            return None;
        }
        arguments.remove(number - 1);
    } else if let Some((before, _)) = sequence.source.rsplit_once('$') {
        return nth(arguments, trailing_number(before)?);
    }
    (!arguments.is_empty()).then(|| arguments.remove(0))
}

fn is_literal_field(sequence: &FormatSequence<'_>, arguments: &mut Vec<Node<'_>>) -> bool {
    if sequence.is_percent() {
        return false;
    }
    let Some(argument) = find_argument(sequence, arguments) else {
        return false;
    };
    let is_template = sequence.name.is_some() && sequence.source.contains('{');
    let is_matching = match sequence.kind {
        _ if is_template => is_acceptable_literal(argument),
        Some("s") => is_acceptable_literal(argument),
        Some("d" | "i" | "u") => {
            is_numeric(argument)
                && argument_value(argument).is_some_and(|value| value.integer().is_some())
        }
        Some("f") => {
            is_numeric(argument)
                && argument_value(argument).is_some_and(|value| value.float().is_some())
        }
        _ => false,
    };
    let is_sized = sequence.width.is_some() || sequence.precision.is_some();
    is_matching && !(is_sized && argument.is(Kind::Dstr))
}

fn escape_control_chars(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_control() {
            out.push_str(inspect(&c.to_string()).trim_matches('"'));
        } else {
            out.push(c);
        }
    }
    out
}

fn quote(text: &str, node: Node<'_>, template: Node<'_>) -> Option<String> {
    let (start, end) = (template.loc_begin()?.source(), template.loc_end()?.source());
    let has_interpolation = node
        .descendants()
        .any(|n| n.is_any(&[Kind::Dstr, Kind::Dsym]));
    let text = escape_control_chars(text);
    Some(match start.strip_prefix("%q") {
        _ if !has_interpolation => format!("{start}{text}{end}"),
        _ if start == "'" => format!("\"{text}\""),
        Some(open) => format!("%Q{open}{text}{end}"),
        None => format!("{start}{text}{end}"),
    })
}

fn has_splat(node: Node<'_>) -> bool {
    node.is(Kind::Splat)
        || (node.is(Kind::Hash) && node.child_nodes().any(|child| child.is(Kind::Kwsplat)))
}

fn formatted_string(node: Node<'_>) -> Option<String> {
    let arguments = node.arguments();
    let (&template, arguments) = arguments.split_first()?;
    if !template.is(Kind::Str) || template.is_heredoc() || arguments.is_empty() {
        return None;
    }
    let text = template.str_value()?;
    let sequences = format_sequences(text);
    if sequences.is_empty() || node.arguments().into_iter().any(has_splat) {
        return None;
    }
    let mut remaining = arguments.to_vec();
    if !sequences
        .iter()
        .all(|sequence| is_literal_field(sequence, &mut remaining))
    {
        return None;
    }
    let values: Vec<_> = arguments
        .iter()
        .map(|&argument| argument_value(argument))
        .collect::<Option<_>>()?;
    quote(&sprintf(text, &values)?, node, template)
}

fn has_format_sequence(node: Node<'_>) -> Option<bool> {
    let text = match node.kind() {
        Kind::Str => node.str_value()?.to_owned(),
        Kind::Dstr => node
            .child_nodes()
            .filter(|child| child.is(Kind::Str))
            .map(Node::str_value)
            .collect::<Option<_>>()?,
        _ => return Some(false),
    };
    Some(!format_sequences(&text).is_empty())
}

fn replacement(node: Node<'_>) -> Option<String> {
    let is_kernel = node
        .receiver()
        .is_none_or(|receiver| receiver.is_global_const("Kernel"));
    match node.arguments()[..] {
        [value] => (is_kernel
            && value.is_any(&[Kind::Str, Kind::Dstr, Kind::Const])
            && !has_format_sequence(value)?)
        .then(|| escape_control_chars(value.source())),
        _ => formatted_string(node),
    }
}

impl<'a> Cop<'a> for RedundantFormat {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(replacement) = replacement(node) else {
            return;
        };
        let message = format!(
            "Use `{replacement}` directly instead of `{}`.",
            node.method_name()
        );
        cx.add(node, message, |fix| fix.replace(node, replacement));
    }
}
