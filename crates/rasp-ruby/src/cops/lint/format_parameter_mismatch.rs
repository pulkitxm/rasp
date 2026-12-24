use fancy_regex::Captures;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["format", "sprintf", "%"],
    make: |_| Box::new(FormatParameterMismatch),
    ..CopDef::new("Lint/FormatParameterMismatch")
};

struct FormatParameterMismatch;

crate::regexes! {
    SEQUENCE = r"%(%)|%((?:[ \#0+\-]|\d+\$)*)(?:(?:(\d+|\*(?:\d+\$)?|\#\{.*?\})?(?:\.((?:\d+|\*(?:\d+\$)?|\#\{.*?\})?))?(?:<(\w+)>)?|(\d+|\*(?:\d+\$)?|\#\{.*?\})?<(\w+)>(?:\.((?:\d+|\*(?:\d+\$)?|\#\{.*?\})?))?|<(\w+)>((?:[ \#0+\-]|\d+\$)*)(\d+|\*(?:\d+\$)?|\#\{.*?\})?(?:\.((?:\d+|\*(?:\d+\$)?|\#\{.*?\})?))?)([bBdiouxXeEfgGaAcps])|(\d+|\*(?:\d+\$)?|\#\{.*?\})?(?:\.((?:\d+|\*(?:\d+\$)?|\#\{.*?\})?))?(?<!\#)\{(\w+)\})";
    DIGIT_DOLLAR = r"(\d+)\$";
}

struct FormatSequence<'t> {
    source: &'t str,
    name: Option<&'t str>,
    is_percent: bool,
}

impl<'t> FormatSequence<'t> {
    fn new(captures: &Captures<'t, str>) -> Option<Self> {
        Some(Self {
            source: captures.get(0)?.as_str(),
            name: [5, 7, 9, 16]
                .into_iter()
                .find_map(|group| captures.get(group))
                .map(|name| name.as_str()),
            is_percent: captures.get(1).is_some(),
        })
    }

    fn arity(&self) -> u128 {
        self.source
            .chars()
            .map(|c| u128::from(c == '*'))
            .sum::<u128>()
            + 1
    }

    fn max_digit_dollar_num(&self) -> Option<u128> {
        DIGIT_DOLLAR
            .captures_iter(self.source)
            .filter_map(|captures| captures.get(1))
            .map(|digits| digits.as_str().parse().unwrap_or(u128::MAX))
            .max()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Numbering {
    Named,
    Numbered,
    Unnumbered,
}

struct FormatString<'t> {
    sequences: Vec<FormatSequence<'t>>,
}

impl<'t> FormatString<'t> {
    fn new(text: &'t str) -> Self {
        Self {
            sequences: SEQUENCE
                .captures_iter(text)
                .filter_map(|captures| FormatSequence::new(&captures))
                .collect(),
        }
    }

    fn fields(&self) -> impl Iterator<Item = &FormatSequence<'t>> {
        self.sequences.iter().filter(|seq| !seq.is_percent)
    }

    fn is_valid(&self) -> bool {
        let mut kinds = self.fields().map(|seq| {
            if seq.name.is_some() {
                Numbering::Named
            } else if seq.max_digit_dollar_num().is_some() {
                Numbering::Numbered
            } else {
                Numbering::Unnumbered
            }
        });
        let first = kinds.next();
        kinds.all(|kind| Some(kind) == first)
    }

    fn is_named_interpolation(&self) -> bool {
        self.sequences.iter().any(|seq| seq.name.is_some())
    }
}

fn is_string(node: Node<'_>) -> bool {
    node.is_any(&[Kind::Str, Kind::Dstr])
}

fn is_heredoc(node: Node<'_>) -> bool {
    node.source().starts_with("<<")
}

fn expected_fields(format: &FormatString<'_>) -> Option<u128> {
    if format.is_named_interpolation() {
        return Some(1);
    }
    let numbers: Vec<_> = format
        .sequences
        .iter()
        .map(|sequence| sequence.max_digit_dollar_num())
        .collect();
    let numbered = numbers.iter().flatten().count();
    if numbered > 0 && numbered < numbers.len() {
        return None;
    }
    match numbers.into_iter().flatten().max() {
        Some(max) if max > 0 => Some(max),
        _ => Some(format.fields().map(|sequence| sequence.arity()).sum()),
    }
}

fn percent_call<'a>(node: Node<'a>) -> Option<(Node<'a>, Option<usize>)> {
    let receiver = node.receiver().filter(|receiver| is_string(*receiver))?;
    let argument = node.first_argument().filter(|arg| !is_heredoc(*arg))?;
    let count = argument
        .is(Kind::Array)
        .then(|| argument.child_nodes().count());
    Some((receiver, count))
}

fn format_call<'a>(node: Node<'a>) -> Option<(Node<'a>, Option<usize>)> {
    let is_kernel = |r: Node<'_>| r.is(Kind::Const) && r.short_name() == "Kernel";
    if !node.receiver().is_none_or(|r| is_kernel(r) || is_string(r)) {
        return None;
    }
    let arguments = node.arguments();
    let (&format, rest) = arguments.split_first()?;
    if rest.is_empty() || !is_string(format) {
        return None;
    }
    let is_uncountable = is_heredoc(format) || rest.iter().any(|arg| arg.is(Kind::Splat));
    Some((format, (!is_uncountable).then_some(rest.len())))
}

impl<'a> Cop<'a> for FormatParameterMismatch {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_percent = node.is_method("%");
        let call = if is_percent {
            percent_call(node)
        } else {
            format_call(node)
        };
        let (Some((string, passed)), Some(selector)) = (call, node.loc_selector()) else {
            return;
        };
        let format = FormatString::new(string.source());
        if !format.is_valid() {
            cx.offense(
                selector,
                "Format string is invalid because formatting sequence types (numbered, named or \
                 unnumbered) are mixed.",
            );
            return;
        }
        let (Some(passed), Some(expected)) = (passed, expected_fields(&format)) else {
            return;
        };
        let is_flexible = node
            .first_argument()
            .is_some_and(|first| first.is_any(&[Kind::Dstr, Kind::Array]));
        if expected == passed as u128 || (expected == 0 && is_flexible) {
            return;
        }
        let method = if is_percent {
            "String#%"
        } else {
            node.method_name()
        };
        cx.offense(
            selector,
            format!(
                "Number of arguments ({passed}) to `{method}` doesn't match the number of fields \
                 ({expected})."
            ),
        );
    }
}
