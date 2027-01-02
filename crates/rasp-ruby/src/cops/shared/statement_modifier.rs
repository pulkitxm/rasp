use crate::ast::Node;
use crate::config::{CopConfig, Value};
use crate::cop::Cx;
use crate::cops::shared::line_length::{excessive_range, last_uri, line_length};
use crate::directive::{Directive, before_directive};
use crate::kind::Kind;
use crate::ruby_regex::Regexp;
use crate::source::RubyStr;
use crate::util::signed;

const MAX_LINES: usize = 3;

#[must_use]
pub fn is_single_line_as_modifier<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    !is_non_eligible_node(cx, node)
        && node.body().is_some_and(|body| {
            !body.source().is_empty() && !body.is(Kind::Begin) && !cx.contains_comment(body)
        })
        && !node
            .condition()
            .is_some_and(|condition| condition.each_node().any(|child| child.is(Kind::Lvasgn)))
        && is_fitting_as_modifier(cx, node)
}

fn is_non_eligible_node<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    node.is_modifier_form()
        || node.nonempty_line_count() > MAX_LINES
        || cx.is_line_with_comment(node.last_line())
        || (first_line_comment(cx, node).is_some() && !code_after(node).is_empty())
}

fn is_fitting_as_modifier<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let (Some(max), Some(keyword)) = (cx.max_line_length(), node.loc_keyword()) else {
        return true;
    };
    let before: String = keyword
        .source_line()
        .chars()
        .take(keyword.column())
        .collect();
    let line = format!("{before}{}{}", to_modifier_form(cx, node), code_after(node));
    let parentheses = if needs_parentheses(node) && is_space_inside_parentheses(cx) {
        2
    } else {
        0
    };
    line_length(cx, &line) + parentheses <= signed(max)
}

#[must_use]
pub fn is_space_inside_parentheses(cx: &Cx<'_>) -> bool {
    let cop = "Layout/SpaceInsideParens";
    cx.all.cop_enabled(cop)
        && matches!(
            cx.all.for_cop(cop).str("EnforcedStyle"),
            Some("space" | "compact")
        )
}

fn is_allowed_line(cx: &Cx<'_>, config: &CopConfig, line: &str) -> bool {
    ["AllowedPatterns", "IgnoredPatterns"]
        .into_iter()
        .find(|key| config.truthy(key))
        .map_or_else(Vec::new, |key| config.strings(key))
        .iter()
        .any(|pattern| {
            Regexp::compile(pattern, "").map_or_else(
                |_| {
                    cx.abort();
                    true
                },
                |regexp| regexp.is_match(line),
            )
        })
}

#[must_use]
pub fn is_acceptable_line(cx: &Cx<'_>, number: usize) -> bool {
    let Some(max) = cx.max_line_length().map(signed) else {
        return true;
    };
    let cop = "Layout/LineLength";
    let (config, line) = (cx.all.for_cop(cop), cx.line(number));
    if line_length(cx, line) <= max
        || !cx.comment_config.is_enabled_at(cop, number, number)
        || is_allowed_line(cx, config, line)
    {
        return true;
    }
    let is_directives_allowed = config
        .get("IgnoreCopDirectives")
        .filter(|value| **value != Value::Nil)
        .or_else(|| config.get("AllowCopDirectives"))
        .is_some_and(Value::truthy);
    if is_directives_allowed
        && cx
            .comment_at_line(number)
            .is_some_and(|comment| Directive::new(comment).mode.is_some())
    {
        return signed(before_directive(cx.src, line).rstrip().char_len()) <= max;
    }
    is_allowed_by_uri(cx, config, line, max)
}

fn is_allowed_by_uri(cx: &Cx<'_>, config: &CopConfig, line: &str, max: i64) -> bool {
    let schemes = config
        .get("URISchemes")
        .filter(|schemes| schemes.truthy())
        .map(Value::strings);
    config.truthy("AllowURI")
        && last_uri(cx, line, schemes.as_deref())
            .and_then(|uri| excessive_range(cx, line, uri, max))
            .is_some_and(|range| range.start < max && range.end == line_length(cx, line))
}

#[must_use]
pub fn to_modifier_form<'a>(cx: &Cx<'a>, node: Node<'a>) -> String {
    let expression = format!(
        "{} {} {}",
        node.body().map_or_else(String::new, body_source),
        node.keyword(),
        node.condition().map_or("", Node::source)
    );
    let mut form = if needs_parentheses(node) {
        format!("({expression})")
    } else {
        expression
    };
    if let Some(comment) = first_line_comment(cx, node) {
        form.push(' ');
        form.push_str(comment);
    }
    form
}

fn body_source(body: Node<'_>) -> String {
    if is_unparenthesized_call_with_omitted_value(body) {
        let end = if body.is_implicit_call() {
            body.loc_dot().map(|dot| dot.end())
        } else {
            body.loc_selector()
        };
        let method = end.map_or("", |end| body.range().begin().join(end).source());
        let arguments: Vec<_> = body.arguments().into_iter().map(Node::source).collect();
        return format!("{method}({})", arguments.join(", "));
    }
    let Some(value) = wrapped_value(body) else {
        return body.source().to_owned();
    };
    let prefix = body.range().with_end(value.begin_pos()).source();
    let suffix = body.range().with_begin(value.end_pos()).source();
    format!("{prefix}{}{suffix}", body_source(value))
}

fn is_unparenthesized_call_with_omitted_value(body: Node<'_>) -> bool {
    body.is_call()
        && !body.is_method("[]=")
        && !body.is_parenthesized()
        && body.last_argument().is_some_and(|last| {
            last.is(Kind::Hash)
                && last
                    .pairs()
                    .last()
                    .is_some_and(|pair| pair.is_value_omission())
        })
}

fn wrapped_value(body: Node<'_>) -> Option<Node<'_>> {
    match body.kind() {
        Kind::Return | Kind::Next | Kind::Break => {
            let arguments = body.arguments();
            arguments.first().copied().filter(|_| arguments.len() == 1)
        }
        Kind::Lvasgn | Kind::Ivasgn | Kind::Cvasgn | Kind::Gvasgn | Kind::Casgn => {
            body.expression()
        }
        _ => None,
    }
}

fn first_line_comment<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<&'a str> {
    let comment = cx.comment_at_line(node.first_line())?.text();
    let pattern = format!(
        r"#\s*rubocop\s*:\s*(disable|todo)\s*([^,],)*\s*(all|{})",
        cx.def.name
    );
    (!Regexp::shared(&pattern, "").is_match(comment)).then_some(comment)
}

fn code_after(node: Node<'_>) -> &str {
    node.loc_end().map_or("", |end| {
        let line_end = end.src.line_end(end.last_line());
        end.src.slice(end.end_pos(), line_end)
    })
}

#[must_use]
pub fn needs_parentheses(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        parent.is_assignment()
            || match parent.kind() {
                Kind::If => parent.is_ternary(),
                Kind::Def | Kind::Defs => parent.is_endless(),
                kind => matches!(
                    kind,
                    Kind::And
                        | Kind::Or
                        | Kind::Array
                        | Kind::Pair
                        | Kind::Send
                        | Kind::Csend
                        | Kind::Yield
                        | Kind::Super
                ),
            }
    })
}
