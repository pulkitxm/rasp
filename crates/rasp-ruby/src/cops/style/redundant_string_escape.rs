use crate::ast::LocKey;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::{Range, RubyStr, Source, is_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str],
    autocorrect: true,
    make: |_| Box::new(RedundantStringEscape),
    ..CopDef::new("Style/RedundantStringEscape")
};

crate::regexes! {
    ALPHANUMERIC = r"[[:alnum:]]";
}

struct RedundantStringEscape;

fn is_literal_part(node: Node<'_>) -> bool {
    node.is(Kind::Str)
        && node.loc_begin().is_none()
        && node.parent().is_some_and(|parent| parent.is(Kind::Dstr))
}

fn literal(mut node: Node<'_>) -> Node<'_> {
    while is_literal_part(node)
        && let Some(parent) = node.parent()
    {
        node = parent;
    }
    node
}

fn is_in_percent_array(node: Node<'_>, prefix: &str) -> bool {
    literal(node)
        .parent()
        .is_some_and(|parent| parent.is(Kind::Array) && parent.source().starts_with(prefix))
}

fn is_in_any_percent_array(node: Node<'_>) -> bool {
    is_in_percent_array(node, "%w") || is_in_percent_array(node, "%W")
}

fn heredoc(node: Node<'_>) -> Option<Node<'_>> {
    if node.is_heredoc() {
        return Some(node);
    }
    node.parent()
        .filter(|parent| parent.is(Kind::Dstr))
        .and_then(heredoc)
}

fn is_delimiter(node: Node<'_>, char: char) -> bool {
    if node.is_heredoc() {
        return false;
    }
    if is_literal_part(node) || is_in_any_percent_array(node) {
        return node
            .parent()
            .is_some_and(|parent| is_delimiter(parent, char));
    }
    let (Some(begin), Some(end)) = (node.loc_begin(), node.loc_end()) else {
        return true;
    };
    begin.source().ends_with(char) || end.source().starts_with(char)
}

fn is_interpolation_disabled(node: Node<'_>) -> bool {
    is_delimiter(node, '\'')
        || is_in_percent_array(node, "%w")
        || literal(node).source().starts_with("%q")
        || heredoc(node).is_some_and(|heredoc| heredoc.source().ends_with('\''))
}

fn contents<'a>(node: Node<'a>) -> Range<'a> {
    node.loc(LocKey::HeredocBody)
        .unwrap_or_else(|| node.range())
}

fn escapes(range: Range<'_>) -> Vec<(usize, char)> {
    let mut out = Vec::new();
    let mut chars = range.source().chars().enumerate();
    while let Some((at, c)) = chars.next() {
        if c != '\\' {
            continue;
        }
        if let Some((_, escaped)) = chars.next().filter(|(_, escaped)| *escaped != '\n') {
            out.push((range.begin_pos() + at, escaped));
        }
    }
    out
}

const INTERPOLATION: [char; 3] = ['{', '$', '@'];

fn is_disabling_interpolation(src: &Source, at: usize, escaped: char) -> bool {
    let next = src.char(at + 2);
    if escaped == '#' {
        return next.is_some_and(|next| INTERPOLATION.contains(&next))
            || src.slice(at + 2, at + 4) == "\\{";
    }
    INTERPOLATION.contains(&escaped)
        && src.char_before(at) == Some('#')
        && at >= 2
        && src.char(at - 2) != Some('\\')
}

fn is_needed(
    node: Node<'_>,
    at: usize,
    escaped: char,
    previous: Option<usize>,
    keeps_code: bool,
) -> bool {
    let src = node.src();
    let is_after_escaped_hash =
        escaped == '{' && previous.is_some_and(|previous| previous + 2 == at);
    let is_starting_interpolation = INTERPOLATION.contains(&escaped)
        && src.char_before(at) == Some('#')
        && !is_after_escaped_hash;
    let is_indentation = || {
        let line = src.line_start(src.line_of(at));
        src.slice(line, at).is_blank()
            && heredoc(node)
                .is_some_and(|heredoc| keeps_code || heredoc.source().starts_with("<<~"))
    };
    is_starting_interpolation
        || (is_space(escaped) && (is_in_any_percent_array(node) || is_indentation()))
}

impl<'a> Cop<'a> for RedundantStringEscape {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_in_other_literal = node
            .parent()
            .is_some_and(|parent| parent.is_any(&[Kind::Regexp, Kind::Xstr]));
        let range = contents(node);
        if is_in_other_literal
            || node.is_character_literal()
            || !range.source().contains('\\')
            || is_interpolation_disabled(node)
        {
            return;
        }
        let is_space_kept = node.is_heredoc() || is_in_any_percent_array(node);
        let mut previous = None;
        for (at, escaped) in escapes(range) {
            let is_allowed = escaped == '\\'
                || ALPHANUMERIC.is_match(escaped.encode_utf8(&mut [0; 4]))
                || (escaped == ' ' && is_space_kept)
                || is_disabling_interpolation(cx.src, at, escaped)
                || is_delimiter(node, escaped);
            if !is_allowed {
                let message = format!("Redundant escape of {escaped} inside string literal.");
                cx.add(cx.range(at, at + 2), message, |fix| {
                    if !is_needed(node, at, escaped, previous, cx.keeps_code()) {
                        fix.remove(cx.range(at, at + 1));
                    }
                });
            }
            previous = Some(at);
        }
    }
}
