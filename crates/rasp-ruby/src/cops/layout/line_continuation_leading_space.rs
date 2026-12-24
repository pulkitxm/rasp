use std::collections::HashSet;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::{Range, RubyStr};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Dstr],
    autocorrect: true,
    incompatible: &["Style/StringLiterals"],
    make: |_| Box::<LineContinuationLeadingSpace<'_>>::default(),
    ..CopDef::new("Layout/LineContinuationLeadingSpace")
};

#[derive(Default)]
struct LineContinuationLeadingSpace<'a> {
    lines: Option<Vec<&'a str>>,
}

crate::regexes! {
    LINE_ENDING = r#"['"]\s*\\\n"#;
    LINE_BEGINNING = r#"\A\s*['"]"#;
    TRAILING_SPACES = r#"(\s+)(['"]\s*\\\n)"#;
    LEADING_SPACES = r#"(\A\s*['"])(\s+)"#;
}

fn lines_inside_parts(node: Node<'_>) -> HashSet<usize> {
    node.child_nodes()
        .flat_map(|child| child.first_line()..child.last_line())
        .collect()
}

fn moved_spaces<'a>(
    cx: &Cx<'a>,
    first: &str,
    second: &str,
    line_end: usize,
) -> Option<(Range<'a>, Option<usize>, String)> {
    if cx.is_style("leading") {
        let found = TRAILING_SPACES.captures(first)?;
        let end = line_end - found[2].len();
        let target = LINE_BEGINNING.find(second).map(|m| line_end + m.end());
        let range = cx.range(end - found[1].len(), end);
        Some((range, target, found[1].to_owned()))
    } else {
        let found = LEADING_SPACES.captures(second)?;
        let begin = line_end + found[1].len();
        let target = LINE_ENDING.find(first).map(|m| line_end - m.as_str().len());
        let range = cx.range(begin, begin + found[2].len());
        Some((range, target, found[2].to_owned()))
    }
}

impl<'a> Cop<'a> for LineContinuationLeadingSpace<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (first, last) = (node.first_line(), node.last_line());
        if first == last || !node.source().contains('\\') {
            return;
        }
        let lines = self
            .lines
            .get_or_insert_with(|| cx.src.raw.split_inclusive('\n').collect());
        let lines = &lines[first - 1..last.min(lines.len())];
        let inside = lines_inside_parts(node);
        let message = if cx.is_style("leading") {
            "Move trailing spaces to the start of the next line."
        } else {
            "Move leading spaces to the end of the previous line."
        };
        let mut line_end = cx.src.line_start(first);
        for (line, pair) in (first..).zip(lines.windows(2)) {
            line_end += pair[0].char_len();
            if !pair[0].ends_with("\\\n") || inside.contains(&line) {
                continue;
            }
            let Some((range, target, spaces)) = moved_spaces(cx, pair[0], pair[1], line_end) else {
                continue;
            };
            cx.add(range, message, |fix| {
                let Some(target) = target else {
                    cx.abort();
                    return;
                };
                fix.remove(range);
                fix.replace(cx.range(target, target), spaces);
            });
        }
    }
}
