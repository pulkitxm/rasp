use super::rbs_type::rbs_type;
use super::replacement::replaced;
use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::util::spaces;
use crate::variables::RESERVED_WORDS;

crate::regexes! {
    SPACES = r"[[:space:]]+";
    PLAIN_NAME = r"\A[a-z_][A-Za-z0-9_]*\z";
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Style {
    Sig,
    Rbs,
}

enum Fallback<'a> {
    Default(Node<'a>),
    Factory(Node<'a>),
}

pub(super) struct Property<'a> {
    pub(super) node: Node<'a>,
    pub(super) name: &'a str,
    kind: String,
    is_nilable: bool,
    fallback: Option<Fallback<'a>>,
    style: Style,
    keeps_code: bool,
}

fn fallback(options: Node<'_>) -> Option<Fallback<'_>> {
    let mut pairs = options.child_nodes();
    let pair = pairs.next().filter(|pair| pair.is(Kind::Pair))?;
    if pairs.next().is_some() || pair.is_value_omission() {
        return None;
    }
    match pair.key()?.source() {
        "default" => Some(Fallback::Default(pair.value()?)),
        "factory" => Some(Fallback::Factory(pair.value()?)),
        _ => None,
    }
}

impl<'a> Property<'a> {
    pub(super) fn new(node: Node<'a>, style: Style, keeps_code: bool) -> Option<Self> {
        let arguments = node.arguments();
        let (name, kind, options) = match arguments[..] {
            [name, kind] => (name, kind, None),
            [name, kind, options] if options.is(Kind::Hash) => (name, kind, Some(options)),
            _ => return None,
        };
        let symbol = name.sym(0).filter(|_| name.is(Kind::Sym))?;
        let is_name = PLAIN_NAME.is_match(symbol) && !RESERVED_WORDS.contains(&symbol);
        let has_text = kind.each_node().any(Node::is_any_str);
        if !is_name || has_text || kind.is_any(&[Kind::Hash, Kind::Splat]) {
            return None;
        }
        let fallback = match options {
            Some(options) => Some(fallback(options)?),
            None => None,
        };
        let source = if keeps_code {
            replaced(kind.source(), &SPACES, " ")
        } else {
            replaced(kind.source(), &SPACES, "").replace(',', ", ")
        };
        let is_nilable = |source: &str| source.starts_with("T.nilable(");
        Some(Self {
            node,
            name: symbol,
            is_nilable: is_nilable(&source)
                || (keeps_code && source.strip_prefix("::").is_some_and(is_nilable)),
            kind: match style {
                Style::Sig => source,
                Style::Rbs => rbs_type(kind).unwrap_or_else(|| "untyped".to_owned()),
            },
            fallback,
            style,
            keeps_code,
        })
    }

    pub(super) fn is_optional(&self) -> bool {
        self.fallback.is_some() || self.is_nilable
    }

    pub(super) fn fallback_value(&self) -> Option<Node<'a>> {
        match self.fallback {
            Some(Fallback::Default(value) | Fallback::Factory(value)) => Some(value),
            None => None,
        }
    }

    pub(super) fn is_computed_elsewhere(&self) -> bool {
        let is_default = matches!(self.fallback, Some(Fallback::Default(_)));
        let mut nodes = self.fallback_value().into_iter().flat_map(Node::each_node);
        nodes.any(|node| {
            let has_receiver = node.receiver().is_some();
            let is_known = if has_receiver {
                !is_default || node.is_method_in(&["new", "freeze", "[]"])
            } else {
                node.is_method_in(&["lambda", "proc"])
            };
            node.is(Kind::Self_) || (node.is_call() && !is_known)
        })
    }

    pub(super) fn attribute(&self, indent: &str) -> String {
        let method = if self.node.is_method("const") {
            "attr_reader"
        } else {
            "attr_accessor"
        };
        let signature = match self.style {
            Style::Sig => format!("sig {{ returns({}) }}", self.kind),
            Style::Rbs => format!("#: {}", self.kind),
        };
        format!("{indent}{signature}\n{indent}{method} :{}", self.name)
    }

    fn signature_parameter(&self) -> String {
        let is_marked = self.style == Style::Rbs && self.is_optional();
        let mark = if is_marked { "?" } else { "" };
        format!("{mark}{}: {}", self.name, self.kind)
    }

    fn parameter(&self) -> String {
        let name = self.name;
        match self.fallback {
            Some(Fallback::Factory(value)) if self.keeps_code => {
                format!("{name}: ({}).call", value.source())
            }
            Some(Fallback::Default(value) | Fallback::Factory(value)) => {
                format!("{name}: {}", value.source())
            }
            None if self.is_nilable => format!("{name}: nil"),
            None => format!("{name}:"),
        }
    }

    fn assignment(&self) -> String {
        let call = match self.fallback {
            Some(Fallback::Factory(_)) if !self.keeps_code => ".call",
            _ => "",
        };
        format!("@{0} = {0}{call}", self.name)
    }
}

fn join<'a>(
    properties: &[&Property<'a>],
    separator: &str,
    part: impl Fn(&Property<'a>) -> String,
) -> String {
    let parts: Vec<_> = properties.iter().map(|property| part(property)).collect();
    parts.join(separator)
}

pub(super) fn initializer(cx: &Cx<'_>, properties: &[Property<'_>], style: Style) -> String {
    let mut sorted: Vec<_> = properties.iter().collect();
    sorted.sort_by_key(|property| property.is_optional());
    let indent = properties
        .last()
        .map_or(0, |property| property.node.column());
    let indent = spaces(indent);
    let fits = |line: &str| {
        let max = cx.max_line_length();
        max.is_none_or(|max| line.chars().count() < max)
    };
    let parameters = join(&sorted, ", ", Property::signature_parameter);
    let mut text = "\n".to_owned();
    let line = format!("{indent}sig {{ params({parameters}).void }}");
    if style == Style::Rbs {
        text += &format!("{indent}#: ({parameters}) -> void\n");
    } else if fits(&line) {
        text += &format!("{line}\n");
    } else {
        let separator = format!(",\n{indent}    ");
        let parameters = join(&sorted, &separator, Property::signature_parameter);
        text += &format!(
            "{indent}sig do\n{indent}  params(\n{indent}    {parameters}\n{indent}  \
             ).void\n{indent}end\n"
        );
    }
    let line = format!(
        "{indent}def initialize({})",
        join(&sorted, ", ", Property::parameter)
    );
    if fits(&line) {
        text += &format!("{line}\n");
    } else {
        let separator = format!(",\n{indent}  ");
        let parameters = join(&sorted, &separator, Property::parameter);
        text += &format!("{indent}def initialize(\n{indent}  {parameters}\n{indent})\n");
    }
    for property in properties {
        text += &format!("{indent}  {}\n", property.assignment());
    }
    text + &format!("{indent}end\n")
}
