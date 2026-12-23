use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::local_names::can_reorder;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, is_space};
use crate::util::{by_whole_lines, spaces};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::If],
    autocorrect: true,
    make: |_| Box::new(MultilineIfModifier),
    ..CopDef::new("Style/MultilineIfModifier")
};

struct MultilineIfModifier;

fn heredoc_after<'a>(part: Node<'a>, node: Node<'a>) -> Option<Range<'a>> {
    part.each_node()
        .filter_map(|child| {
            let body = child.loc(LocKey::HeredocBody)?;
            Some(body.join(child.loc(LocKey::HeredocEnd)?))
        })
        .filter(|range| range.line() > node.last_line())
        .reduce(|first, second| first.join(second))
        .map(|range| by_whole_lines(range, true))
}

fn verbatim_lines(body: Node<'_>) -> Vec<std::ops::RangeInclusive<usize>> {
    body.each_node()
        .filter(|child| child.is_any_str())
        .filter_map(|string| {
            let heredoc = string.loc(LocKey::HeredocBody);
            if let Some((body, end)) = heredoc.zip(string.loc(LocKey::HeredocEnd)) {
                return (!string.source().starts_with("<<~")).then(|| body.line()..=end.line());
            }
            (string.loc_begin().is_some() && string.loc_end().is_some())
                .then(|| string.first_line() + 1..=string.last_line())
        })
        .collect()
}

fn indented_body<'a>(cx: &Cx<'a>, body: Node<'a>, node: Node<'a>) -> String {
    let column = node.column();
    let indentation = cx.indentation(node);
    let verbatim = verbatim_lines(body);
    let source = format!("{}{}", spaces(column), body.source());
    let mut out = String::new();
    for (line, text) in (body.first_line()..).zip(source.split_inclusive('\n')) {
        let is_indented = text.chars().take(column).filter(|&c| is_space(c)).count() == column;
        if text != "\n" && is_indented && !verbatim.iter().any(|lines| lines.contains(&line)) {
            out.push_str(&indentation);
            out.extend(text.chars().skip(column));
        } else {
            out.push_str(text);
        }
    }
    out
}

fn correct<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    condition: Node<'a>,
    body: Node<'a>,
) {
    let mut lines = vec![format!("{} {}", node.keyword(), condition.source())];
    let heredoc = |fix: &mut Corrector<'a>, part: Node<'a>| {
        heredoc_after(part, node).map(|range| {
            fix.remove(range);
            let source = range.source();
            let text = source.strip_suffix('\n').unwrap_or(source);
            text.strip_suffix('\r').unwrap_or(text).to_owned()
        })
    };
    lines.extend(heredoc(fix, condition));
    lines.push(indented_body(cx, body, node));
    lines.extend(heredoc(fix, body));
    lines.push(format!("{}end", spaces(node.column())));
    fix.replace(node, lines.join("\n"));
}

impl<'a> Cop<'a> for MultilineIfModifier {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(condition), Some(body)) = (node.condition(), node.body()) else {
            return;
        };
        if !node.is_modifier_form() || !body.is_multiline() || cx.is_part_of_ignored_node(node) {
            return;
        }
        let message = format!(
            "Favor a normal {}-statement over a modifier clause in a multiline statement.",
            node.keyword()
        );
        cx.add(node, message, |fix| {
            if !cx.keeps_code() || can_reorder(node, Some(body), Some(condition)) {
                correct(cx, fix, node, condition, body);
            }
        });
        cx.ignore_node(node);
    }
}
