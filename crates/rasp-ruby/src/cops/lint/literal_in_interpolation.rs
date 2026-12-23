use crate::ast::{Child, Node, int_text};
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;
use crate::util::inspect_bytes;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Dstr, Kind::Dsym, Kind::Xstr, Kind::Regexp],
    autocorrect: true,
    incompatible: &["Style/PercentLiteralDelimiters", "Style/RegexpLiteral"],
    make: |_| Box::new(LiteralInInterpolation),
    ..CopDef::new("Lint/LiteralInInterpolation")
};

struct LiteralInInterpolation;

crate::regexes! {
    ESCAPED = r#"[\\"]|#(?=[@{$])"#;
    SPACE = r"\s";
    SLASH = r"(\\*)/";
}

fn is_slash_regexp(node: Node<'_>) -> bool {
    node.is(Kind::Regexp) && node.is_slash_literal()
}

fn prints_as_self(node: Node<'_>) -> bool {
    if node.is_basic_literal() {
        return true;
    }
    if !node.is_any(&[
        Kind::Array,
        Kind::Hash,
        Kind::Pair,
        Kind::Irange,
        Kind::Erange,
    ]) {
        return false;
    }
    if node.children().any(Child::is_none) {
        return node
            .child_nodes()
            .all(|child| child.is_any(&[Kind::Int, Kind::Float]));
    }
    node.child_nodes().all(prints_as_self)
}

fn ends_heredoc_line(cx: &Cx<'_>, interpolation: Node<'_>, node: Node<'_>) -> bool {
    interpolation
        .parent()
        .is_some_and(|parent| parent.is(Kind::Dstr) && parent.is_heredoc())
        && cx.line(node.last_line()).char_len() == interpolation.range().last_column()
}

fn offending<'a>(cx: &Cx<'a>, interpolation: Node<'a>) -> Option<Node<'a>> {
    let node = interpolation.last_child().node()?;
    let is_keyword =
        (node.is(Kind::Str) && node.loc_begin().is_none()) || node.source() == "__LINE__";
    let is_space = || node.is(Kind::Str) && node.str_value().is_some_and(|s| s.trim().is_empty());
    let is_array_in_regexp = || {
        node.is(Kind::Array)
            && interpolation
                .parent()
                .is_some_and(|parent| parent.is(Kind::Regexp))
    };
    (!is_keyword
        && prints_as_self(node)
        && !(is_space() && ends_heredoc_line(cx, interpolation, node))
        && !is_array_in_regexp())
    .then_some(node)
}

fn escape(text: &str) -> String {
    ESCAPED.replace_all(text, |found| format!("\\{}", &found[0]))
}

fn escape_quotes(text: &str) -> String {
    text.replace('"', "\\\"")
}

fn unquoted(source: &str) -> &str {
    let source = source.strip_prefix('"').unwrap_or(source);
    source.strip_suffix('"').unwrap_or(source)
}

fn number_text(node: Node<'_>) -> Option<String> {
    match node.child(0) {
        Child::Int(text) => Some(int_text(text)),
        child @ Child::Float(_) => Some(Value::Float(child.float()?).to_string()),
        _ => None,
    }
}

fn array_text(node: Node<'_>) -> String {
    if !node.is_percent_literal() {
        return escape(node.source());
    }
    let values: Vec<_> = node
        .child_nodes()
        .map(|value| match value.child(0) {
            Child::Str(bytes) => inspect_bytes(bytes),
            child => Value::Sym(child.sym().unwrap_or_default().to_owned()).inspect(),
        })
        .collect();
    escape(&format!("[{}]", values.join(", ")))
}

fn hash_text(node: Node<'_>) -> String {
    let pairs: Vec<_> = node
        .child_nodes()
        .map(|pair| {
            let [key, value] =
                [pair.key(), pair.value()].map(|part| part.map_or_else(String::new, element_text));
            format!("{key}=>{value}")
        })
        .collect();
    format!("{{{}}}", pairs.join(", "))
}

fn element_text(node: Node<'_>) -> String {
    let text = match (node.kind(), node.child(0)) {
        (Kind::Int | Kind::Float, _) => number_text(node),
        (Kind::Str, Child::Str(bytes)) => Some(escape(&inspect_bytes(bytes))),
        (Kind::Sym, Child::Sym(name)) => Some(escape(&Value::Sym(name.to_owned()).inspect())),
        (Kind::Array, _) => Some(array_text(node)),
        (Kind::Hash, _) => Some(hash_text(node)),
        _ => None,
    };
    text.unwrap_or_else(|| escape_quotes(node.source()))
}

fn inspected(node: Node<'_>) -> Option<String> {
    match (node.kind(), node.child(0)) {
        (Kind::Int | Kind::Float, _) => number_text(node),
        (Kind::Nil | Kind::True | Kind::False, _) => Some(node.source().to_owned()),
        (Kind::Str, Child::Str(bytes)) => Some(escape(&inspect_bytes(bytes))),
        (Kind::Sym, Child::Sym(name)) => Some(escape(&Value::Sym(name.to_owned()).inspect())),
        (Kind::Array, _) => {
            let values: Option<Vec<_>> = node.child_nodes().map(inspected).collect();
            Some(format!("[{}]", values?.join(", ")))
        }
        (Kind::Irange | Kind::Erange, _) => {
            let end = |index| node.node(index).filter(|end| end.is(Kind::Int));
            let operator = node.loc_operator()?.source();
            let (first, last) = (number_text(end(0)?)?, number_text(end(1)?)?);
            Some(format!("{first}{operator}{last}"))
        }
        (Kind::Hash, Child::None) => Some("{}".to_owned()),
        _ => None,
    }
}

fn prints_exactly(interpolation: Node<'_>, node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Str => !interpolation
            .parent()
            .is_some_and(|parent| parent.is(Kind::Regexp) && node.source().contains('\\')),
        Kind::Sym => !node.source().contains('\\'),
        _ => inspected(node).is_some(),
    }
}

fn literal_text(cx: &Cx<'_>, node: Node<'_>) -> String {
    match node.kind() {
        Kind::Str => node
            .str_value()
            .map_or_else(|| unquoted(node.source()).to_owned(), escape),
        Kind::Sym => {
            let Some(begin) = node.loc_begin() else {
                cx.abort();
                return String::new();
            };
            let end = node
                .loc_end()
                .map_or_else(|| node.end_pos(), |end| end.begin_pos());
            escape_quotes(cx.range(begin.end_pos(), end).source())
        }
        Kind::Nil => String::new(),
        _ if cx.keeps_code() => inspected(node).unwrap_or_default(),
        _ => element_text(node),
    }
}

fn escape_slashes(text: &str) -> String {
    SLASH.replace_all(text, |found| {
        let needed = 2 * ((found[1].len() + 1) / 4) + 1;
        format!("{}/", "\\".repeat(needed))
    })
}

fn is_unescaped_hash_sign(text: &str) -> bool {
    text.strip_suffix('#').is_some_and(|before| {
        let kept = before.trim_end_matches('\\');
        (before.len() - kept.len()).is_multiple_of(2)
    })
}

const fn starts_interpolation(c: char) -> bool {
    matches!(c, '{' | '@' | '$')
}

fn percent_array(interpolation: Node<'_>) -> Option<Node<'_>> {
    let parent = interpolation.parent()?;
    parent
        .is_any(&[Kind::Dstr, Kind::Dsym])
        .then(|| parent.parent())
        .flatten()
        .filter(|array| array.is(Kind::Array) && array.is_percent_literal())
}

fn is_balanced(text: &str, opening: char, closing: char) -> bool {
    let mut depth = 0_usize;
    for c in text.chars() {
        if c == opening {
            depth += 1;
        }
        if c == closing {
            let Some(less) = depth.checked_sub(1) else {
                return false;
            };
            depth = less;
        }
    }
    depth == 0
}

fn breaks_delimiters(interpolation: Node<'_>, text: &str) -> bool {
    let literal = percent_array(interpolation).or_else(|| interpolation.parent());
    let Some((literal, begin, end)) =
        literal.and_then(|literal| Some((literal, literal.loc_begin()?, literal.loc_end()?)))
    else {
        return false;
    };
    let (Some(opening), Some(closing)) = (
        begin.source().chars().next_back(),
        end.source().chars().next(),
    ) else {
        return false;
    };
    if opening != closing {
        return !is_balanced(text, opening, closing);
    }
    let is_escaped = closing == '"' || (closing == '/' && is_slash_regexp(literal));
    !is_escaped && text.contains(closing)
}

fn correctable_text<'a>(cx: &Cx<'a>, interpolation: Node<'a>, node: Node<'a>) -> Option<String> {
    let mut text = literal_text(cx, node);
    if interpolation.parent().is_some_and(is_slash_regexp) {
        text = escape_slashes(&text);
    }
    let following = cx.src.char(interpolation.end_pos());
    if text
        .chars()
        .next()
        .or(following)
        .is_some_and(starts_interpolation)
        && is_unescaped_hash_sign(cx.src.slice(0, interpolation.begin_pos()))
    {
        return None;
    }
    if following.is_some_and(starts_interpolation) && is_unescaped_hash_sign(&text) {
        _ = text.pop();
        text.push_str("\\#");
    }
    let splits_array =
        percent_array(interpolation).is_some() && (text.is_empty() || SPACE.is_match(&text));
    (!splits_array && !breaks_delimiters(interpolation, &text)).then_some(text)
}

fn follows_literal<'a>(cx: &Cx<'a>, interpolation: Node<'a>) -> bool {
    interpolation
        .left_sibling()
        .node()
        .filter(|previous| previous.is(Kind::Begin))
        .and_then(|previous| correctable_text(cx, previous, offending(cx, previous)?))
        .is_some_and(|text| text.is_empty() || text.ends_with('#'))
}

impl<'a> Cop<'a> for LiteralInInterpolation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        for interpolation in node.child_nodes().filter(|n| n.is(Kind::Begin)) {
            let Some(literal) = offending(cx, interpolation) else {
                continue;
            };
            let Some(text) = correctable_text(cx, interpolation, literal) else {
                continue;
            };
            cx.add(literal, "Literal interpolation detected.", |fix| {
                let is_exact = !cx.keeps_code() || prints_exactly(interpolation, literal);
                if !is_exact || follows_literal(cx, interpolation) {
                    return;
                }
                if literal.is(Kind::Str) && literal.str_value().is_none() {
                    fix.replace(interpolation, unquoted(literal.source()));
                } else {
                    fix.replace(interpolation, text);
                }
            });
        }
    }
}
