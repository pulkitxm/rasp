use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["format", "sprintf", "%"],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(FormatString::default()),
    ..CopDef::new("Style/FormatString")
};

#[derive(Default)]
struct FormatString<'a> {
    corrected: Vec<Range<'a>>,
}

const CONVERSIONS: &[&str] = &["to_d", "to_f", "to_h", "to_i", "to_r", "to_s", "to_sym"];

fn formatter<'a>(node: Node<'a>) -> Option<&'a str> {
    let is_formatter = match (node.receiver(), node.method_name()) {
        (None, "format" | "sprintf") => node.child_count() >= 4,
        (Some(receiver), "%") => {
            receiver.is_any(&[Kind::Str, Kind::Dstr])
                || (node.child_count() == 3
                    && node
                        .first_argument()
                        .is_some_and(|arg| arg.is_any(&[Kind::Array, Kind::Hash])))
        }
        _ => false,
    };
    is_formatter.then(|| match node.method_name() {
        "%" => "percent",
        name => name,
    })
}

fn is_variable_argument(node: Node<'_>) -> bool {
    node.is_method("%")
        && node.child_count() == 3
        && node
            .receiver()
            .is_some_and(|r| r.is_any(&[Kind::Str, Kind::Dstr]))
        && node.first_argument().is_some_and(|arg| {
            !arg.is_literal() && !(arg.is_call() && arg.is_method_in(CONVERSIONS))
        })
}

fn method_title(style: &str) -> &str {
    if style == "percent" {
        "String#%"
    } else {
        style
    }
}

fn join_sources(nodes: &[Node<'_>]) -> String {
    let sources: Vec<_> = nodes.iter().map(|node| node.source()).collect();
    sources.join(", ")
}

fn is_parentheses_required(node: Node<'_>) -> bool {
    node.is_assignment()
        || node.is_any(&[Kind::If, Kind::And, Kind::Or])
        || node.kind().is_range()
        || (node.is(Kind::Send) && node.is_operator_method() && !node.is_parenthesized())
}

fn single_parameter(node: Node<'_>) -> Option<String> {
    let source = node.source();
    if node.is(Kind::Splat) {
        let inner = node.node(0)?;
        return if inner.is(Kind::Hash) {
            Some(format!("{}.to_a", inner.source()))
        } else {
            single_parameter(inner)
        };
    }
    Some(if node.is(Kind::Hash) && !node.is_braces() {
        format!("{{ {source} }}")
    } else if is_parentheses_required(node) {
        format!("({source})")
    } else {
        source.to_owned()
    })
}

fn to_percent(node: Node<'_>) -> Option<String> {
    let arguments = node.arguments();
    let (format, parameters) = arguments.split_first()?;
    let values = if let [parameter] = parameters {
        single_parameter(*parameter)?
    } else {
        format!("[{}]", join_sources(parameters))
    };
    Some(format!("{} % {values}", format.source()))
}

fn from_percent(node: Node<'_>, style: &str) -> Option<String> {
    let argument = node.first_argument()?;
    let arguments = if argument.is_any(&[Kind::Array, Kind::Hash]) {
        join_sources(&argument.child_nodes().collect::<Vec<_>>())
    } else {
        argument.source().to_owned()
    };
    Some(format!(
        "{style}({}, {arguments})",
        node.receiver()?.source()
    ))
}

impl<'a> Cop<'a> for FormatString<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(detected), Some(selector)) = (formatter(node), node.loc_selector()) else {
            return;
        };
        let style = cx.style();
        if detected == style {
            return;
        }
        let message = format!(
            "Favor `{}` over `{}`.",
            method_title(style),
            method_title(detected)
        );
        cx.add(selector, message, |fix| {
            let range = node.range();
            if is_variable_argument(node) || self.corrected.iter().any(|r| r.contains(range)) {
                return;
            }
            self.corrected.push(range);
            if detected != "percent" && style != "percent" {
                fix.replace(selector, style);
                return;
            }
            let corrected = if detected == "percent" {
                from_percent(node, style)
            } else {
                to_percent(node)
            };
            match corrected {
                Some(text) => fix.replace(node, text),
                None => cx.abort(),
            }
        });
    }
}
