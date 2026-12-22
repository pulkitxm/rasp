use crate::ast::Node;
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::is_space;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Regexp],
    autocorrect: true,
    make: |_| Box::new(RegexpLiteral),
    ..CopDef::new("Style/RegexpLiteral")
};

struct RegexpLiteral;

fn preferred_delimiters(cx: &Cx<'_>) -> Option<(char, char)> {
    let mut chars = cx
        .all
        .for_cop("Style/PercentLiteralDelimiters")
        .map("PreferredDelimiters")?
        .get("%r")
        .and_then(Value::as_str)?
        .chars();
    chars.next().zip(chars.next())
}

fn body(node: Node<'_>) -> String {
    node.child_nodes()
        .filter(|child| child.is(Kind::Str))
        .map(Node::source)
        .collect()
}

fn is_conflicting(node: Node<'_>, (opening, closing): (char, char)) -> bool {
    if !matches!(
        (opening, closing),
        ('(', ')') | ('[', ']') | ('{', '}') | ('<', '>')
    ) {
        return false;
    }
    let body = body(node);
    let mut chars = body.chars().peekable();
    let mut depth = 0_usize;
    while let Some(c) = chars.next() {
        if c == '\\' {
            chars.next_if(|&next| next != '\n');
        } else if c == opening {
            depth += 1;
        } else if c == closing {
            if depth == 0 {
                return true;
            }
            depth -= 1;
        }
    }
    depth > 0
}

fn is_disallowed_slash_inside(cx: &Cx<'_>, node: Node<'_>) -> bool {
    !cx.config.truthy("AllowInnerSlashes") && body(node).contains('/')
}

fn is_slash_allowed(cx: &Cx<'_>, node: Node<'_>) -> bool {
    (cx.is_style("slashes") || (cx.is_style("mixed") && node.is_single_line()))
        && !is_disallowed_slash_inside(cx, node)
}

fn is_percent_allowed(cx: &Cx<'_>, node: Node<'_>) -> bool {
    cx.is_style("percent_r")
        || (cx.is_style("mixed") && node.is_multiline())
        || is_disallowed_slash_inside(cx, node)
        || is_percent_required_by_call(cx, node)
}

fn is_percent_required_by_call(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let Some(call) = node.parent().filter(|parent| parent.is_call()) else {
        return false;
    };
    let content = node.regexp_content();
    let is_command_argument = call
        .first_argument()
        .is_some_and(|argument| argument.same(node))
        && !call.is_parenthesized()
        && !call.is_operator_method()
        && !call.is_setter_method();
    content.starts_with([' ', '='])
        || (is_command_argument && content.starts_with(is_space))
        || cx
            .all
            .for_cop("Style/MethodCallWithArgsParentheses")
            .str("EnforcedStyle")
            == Some("omit_parentheses")
}

const fn inner_slash(is_slash_delimiter: bool) -> &'static str {
    if is_slash_delimiter { r"\/" } else { "/" }
}

fn correct_inner_slashes<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    before: &str,
    after: &str,
) {
    for part in node.child_nodes().filter(|child| child.is(Kind::Str)) {
        let source = part.source();
        for (byte, _) in source.match_indices(before) {
            let start = part.begin_pos() + source[..byte].chars().count();
            fix.replace(cx.range(start, start + before.len()), after);
        }
    }
}

fn escaped_delimiter(node: Node<'_>, delimiter: char, next: Option<char>) -> String {
    if delimiter != '#' || !matches!(next, Some('{' | '@' | '$')) {
        delimiter.to_string()
    } else if node.has_regexp_option("x") {
        r"#\".to_owned()
    } else {
        r"\#".to_owned()
    }
}

fn correct_escaped_delimiters<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    delimiter: char,
) {
    if "/$*+.?^|()[]{}<>".contains(delimiter) {
        return;
    }
    for part in node.child_nodes().filter(|child| child.is(Kind::Str)) {
        let mut chars = part.source().chars().enumerate().peekable();
        while let Some((index, c)) = chars.next() {
            if c != '\\' {
                continue;
            }
            if chars
                .next()
                .is_some_and(|(_, escaped)| escaped == delimiter)
            {
                let next = chars.peek().map(|&(_, next)| next);
                let start = part.begin_pos() + index;
                let replacement = escaped_delimiter(node, delimiter, next);
                fix.replace(cx.range(start, start + 2), replacement);
            }
        }
    }
}

impl<'a> Cop<'a> for RegexpLiteral {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(begin), Some(end)) = (node.loc_begin(), node.loc_end()) else {
            return;
        };
        if node.is_slash_literal() {
            let Some(preferred) = preferred_delimiters(cx) else {
                cx.abort();
                return;
            };
            if is_conflicting(node, preferred) || is_slash_allowed(cx, node) {
                return;
            }
            cx.add(node, "Use `%r` around regular expression.", |fix| {
                let (opening, closing) = preferred;
                let opening = format!("%r{opening}");
                fix.replace(begin, &opening);
                fix.replace(end, closing.to_string());
                let after = inner_slash(opening == "%r/");
                correct_inner_slashes(cx, fix, node, r"\/", after);
            });
        } else if !is_percent_allowed(cx, node) {
            cx.add(node, "Use `//` around regular expression.", |fix| {
                fix.replace(begin, "/");
                fix.replace(end, "/");
                let before = inner_slash(begin.is("%r/"));
                correct_inner_slashes(cx, fix, node, before, r"\/");
                if let Some(delimiter) = begin.source().chars().next_back() {
                    correct_escaped_delimiters(cx, fix, node, delimiter);
                }
            });
        }
    }
}
