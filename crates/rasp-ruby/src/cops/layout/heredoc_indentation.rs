use std::collections::BTreeMap;

use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::heredoc::{counts_blank_lines, indent_level, joins_a_literal, reindent};
use crate::cops::shared::reparse::is_correction;
use crate::kind::Kind;
use crate::meaning::fingerprint;
use crate::rewriter::Corrector;
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str, Kind::Dstr, Kind::Xstr],
    min_ruby: 23,
    autocorrect: true,
    make: |_| Box::new(HeredocIndentation::default()),
    ..CopDef::new("Layout/HeredocIndentation")
};

#[derive(Default)]
struct HeredocIndentation {
    offending: BTreeMap<usize, usize>,
}

impl HeredocIndentation {
    fn is_inside_offending(&self, node: Node<'_>) -> bool {
        let mut earlier = self.offending.range(..=node.begin_pos());
        earlier
            .next_back()
            .is_some_and(|(_, end)| node.end_pos() <= *end)
    }
}

fn is_squished(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let is_enabled = cx
        .all
        .for_cop("AllCops")
        .truthy("ActiveSupportExtensionsEnabled");
    is_enabled
        && node.parent().is_some_and(|parent| {
            parent.is(Kind::Send)
                && parent.child_count() == 2
                && parent.is_method_in(&["squish", "squish!"])
        })
}

fn is_line_too_long(cx: &Cx<'_>, body: &str, actual: usize, expected: usize) -> bool {
    let Some(max) = cx.max_line_length() else {
        return false;
    };
    let longest = body.lines().map(RubyStr::char_len).max().unwrap_or(0);
    !cx.all.for_cop("Layout/LineLength").truthy("AllowHeredoc")
        && longest + expected >= max + actual
}

fn without_new_spaces(before: &str, after: &str) -> String {
    let lines = before
        .split_inclusive('\n')
        .zip(after.split_inclusive('\n'));
    lines
        .map(|(before, after)| {
            let is_empty = before.trim_end_matches(['\r', '\n']).is_empty();
            if is_empty { before } else { after }
        })
        .collect()
}

impl<'a> Cop<'a> for HeredocIndentation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(body), Some(end)) = (node.loc(LocKey::HeredocBody), node.loc(LocKey::HeredocEnd))
        else {
            return;
        };
        let text = body.source();
        let opening = node.source();
        let is_squiggly = opening.starts_with("<<~");
        let actual = indent_level(text);
        let base = cx.line_indentation(node.first_line());
        let width = cx.indentation_width();
        let expected = base + width;
        let is_squished = is_squished(cx, node);
        let is_correct = if is_squiggly {
            actual == expected
        } else {
            actual > 0 && !is_squished
        };
        if text.strip_ws().is_empty()
            || is_correct
            || is_line_too_long(cx, text, actual, expected)
            || self.is_inside_offending(node)
        {
            return;
        }
        self.offending.insert(body.begin_pos(), body.end_pos());
        let mut message = format!("Use {width} spaces for indentation in a heredoc");
        if !is_squiggly {
            let kind = if opening.starts_with("<<-") {
                "<<-"
            } else {
                "<<"
            };
            message.push_str(&format!(" by using `<<~` instead of `{kind}`"));
        }
        message.push('.');
        let correct = |fix: &mut Corrector<'a>| {
            if is_squiggly || is_squished {
                let moved = reindent(text, actual, expected);
                let moved = if cx.keeps_code() {
                    without_new_spaces(text, &moved)
                } else {
                    moved
                };
                fix.replace(body, moved);
                let marker = end.source();
                let level = marker.indentation();
                if level < base {
                    fix.replace(end, reindent(marker, level, base));
                } else {
                    fix.replace(end, marker);
                }
            }
            if !is_squiggly {
                let name = opening.trim_start_matches("<<").trim_start_matches('-');
                fix.replace(node, format!("<<~{name}"));
            }
        };
        let has_tabs = text
            .lines()
            .any(|line| line.trim_start_matches(' ').starts_with('\t'));
        let has_two_readings = cx.keeps_code() && counts_blank_lines(node);
        let is_kept = !(cx.keeps_code() && joins_a_literal(node))
            && (!(has_tabs || has_two_readings)
                || is_correction(cx, correct, |corrected, original, _| {
                    fingerprint(Some(corrected)) == fingerprint(Some(original))
                }));
        cx.add(body, message, |fix| {
            if is_kept {
                correct(fix);
            }
        });
    }
}
