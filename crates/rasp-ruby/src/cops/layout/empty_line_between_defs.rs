use crate::ast::{LocKey, Node};
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines::is_blank_line;
use crate::kind::Kind;
use crate::source::{Range, RubyStr};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Begin],
    autocorrect: true,
    incompatible: &["Layout/EmptyLines"],
    make: |_| Box::new(EmptyLineBetweenDefs),
    ..CopDef::new("Layout/EmptyLineBetweenDefs")
};

struct EmptyLineBetweenDefs;

fn is_candidate(cx: &Cx<'_>, node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Def | Kind::Defs => cx.config.truthy("EmptyLineBetweenMethodDefs"),
        Kind::Class => cx.config.truthy("EmptyLineBetweenClassDefs"),
        Kind::Module => cx.config.truthy("EmptyLineBetweenModuleDefs"),
        Kind::Send | Kind::Block | Kind::Numblock | Kind::Itblock => {
            let names = cx.config.strings("DefLikeMacros");
            names.iter().any(|name| node.is_method(name))
                && node.send_node().unwrap_or(node).is_macro()
        }
        _ => false,
    }
}

fn end_range(node: Node<'_>) -> Range<'_> {
    let end = node.range().end();
    node.descendants()
        .filter_map(|n| n.loc(LocKey::HeredocEnd))
        .max_by_key(|heredoc| heredoc.end_pos())
        .filter(|heredoc| heredoc.end_pos() > end.end_pos())
        .unwrap_or(end)
}

fn start_range(node: Node<'_>) -> Range<'_> {
    if node.is_any_block() || node.is(Kind::Send) {
        return node.range();
    }
    match (node.loc_keyword(), node.loc_name()) {
        (Some(keyword), Some(name)) => keyword.join(name),
        _ => node.range(),
    }
}

fn check<'a>(cx: &Cx<'a>, first: Node<'a>, second: Node<'a>) {
    let limits = cx.config.get("NumberOfEmptyLines").and_then(|value| {
        let list = value.as_array().unwrap_or(std::slice::from_ref(value));
        let limit = |value: &Value| usize::try_from(value.as_int()?).ok();
        Some((limit(list.first()?)?, limit(list.last()?)?))
    });
    let Some((minimum, maximum)) = limits else {
        return;
    };
    let offense = start_range(second);
    let between: Vec<_> = (end_range(first).line() + 1..offense.line())
        .map(|line| is_blank_line(cx, line))
        .collect();
    let blank = between.iter().filter(|&&is_blank| is_blank).count();
    let is_split = between
        .iter()
        .position(|&is_blank| !is_blank)
        .is_some_and(|code| between[code..].contains(&true));
    if (minimum..=maximum).contains(&blank)
        || is_split
        || (cx.config.truthy("AllowAdjacentOneLineDefs")
            && first.is_single_line()
            && second.is_single_line())
    {
        return;
    }
    let expected = if minimum == maximum {
        let lines = if maximum == 1 { "line" } else { "lines" };
        format!("{maximum} empty {lines}")
    } else {
        format!("{minimum}..{maximum} empty lines")
    };
    let kind = match second.kind() {
        Kind::Def | Kind::Defs => "method",
        kind if kind.is_any_block() => "block",
        kind => kind.name(),
    };
    let message = format!("Expected {expected} between {kind} definitions; found {blank}.");
    cx.add(offense, message, |fix| {
        let end = end_range(first).end_pos();
        let Some(offset) = cx
            .src
            .from(end)
            .split_once('\n')
            .map(|(text, _)| text.char_len())
        else {
            cx.abort();
            return;
        };
        let begin = second.begin_pos();
        let newline = if end + offset > begin {
            begin - 1
        } else {
            end + offset
        };
        if blank > maximum {
            fix.remove(cx.range(newline, newline + blank - maximum));
        } else {
            let lines = "\n".repeat(minimum - blank);
            fix.insert_after(cx.range(newline, newline + 1), lines);
        }
    });
}

impl<'a> Cop<'a> for EmptyLineBetweenDefs {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let children: Vec<_> = node.child_nodes().collect();
        for pair in children.windows(2) {
            if is_candidate(cx, pair[0]) && is_candidate(cx, pair[1]) {
                check(cx, pair[0], pair[1]);
            }
        }
    }
}
