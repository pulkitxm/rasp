use std::borrow::Cow;

use crate::ast::{LocKey, Node};
use crate::cop::Cx;
use crate::rewriter::{Corrector, Ranged};
use crate::source::{Range, RubyStr, is_space};
use crate::util::{display_column, is_blank, is_within, signed, spaces};

#[derive(Clone, Copy, Debug)]
pub enum Base {
    First,
    Column(usize),
}

#[derive(Clone, Copy, Debug)]
pub enum Target<'a> {
    Node(Node<'a>),
    Range(Range<'a>),
}

impl<'a> From<Node<'a>> for Target<'a> {
    fn from(node: Node<'a>) -> Self {
        Self::Node(node)
    }
}

impl<'a> From<Range<'a>> for Target<'a> {
    fn from(range: Range<'a>) -> Self {
        Self::Range(range)
    }
}

impl<'a> Cx<'a> {
    #[must_use]
    pub fn indentation_width(&self) -> usize {
        self.config
            .int("IndentationWidth")
            .or_else(|| self.all.for_cop("Layout/IndentationWidth").int("Width"))
            .and_then(|width| usize::try_from(width).ok())
            .unwrap_or(2)
    }

    #[must_use]
    pub fn is_using_tabs(&self) -> bool {
        self.all
            .for_cop("Layout/IndentationStyle")
            .str("EnforcedStyle")
            == Some("tabs")
    }

    #[must_use]
    pub fn is_fixed_indentation(&self, cop: &str) -> bool {
        self.all.for_enabled_cop(cop).str("EnforcedStyle") == Some("with_fixed_indentation")
    }

    #[must_use]
    pub fn indentation(&self, node: Node<'a>) -> String {
        spaces(node.column() + self.indentation_width())
    }

    #[must_use]
    pub fn max_line_length(&self) -> Option<usize> {
        self.all.cop_enabled("Layout/LineLength").then(|| {
            self.all
                .for_cop("Layout/LineLength")
                .int("Max")
                .and_then(|max| usize::try_from(max).ok())
                .unwrap_or(120)
        })
    }
}

#[must_use]
pub fn line_prefix(range: Range<'_>) -> Range<'_> {
    range
        .src
        .range(range.src.line_start(range.line()), range.begin_pos())
}

#[must_use]
pub fn leading_whitespace(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches(is_space).len()]
}

pub fn bad_alignments<'a, T: Ranged<'a> + Copy>(
    items: &[T],
    base: Base,
    mut found: impl FnMut(T, i64),
) {
    let Some(first) = items.first() else {
        return;
    };
    let base = signed(match base {
        Base::First => display_column(first.as_range()),
        Base::Column(column) => column,
    });
    let mut previous = 0;
    for &item in items {
        let range = item.as_range();
        if range.line() > previous && range.begins_its_line() {
            let delta = base - signed(display_column(range));
            if delta != 0 {
                found(item, delta);
            }
        }
        previous = range.line();
    }
}

pub fn check_alignment<'a>(cx: &Cx<'a>, items: &[Node<'a>], base: Base, message: &str) {
    bad_alignments(items, base, |item, delta| {
        if cx.has_offense_containing(item.range()) {
            cx.offense(item, message);
        } else {
            cx.add(item, message, |fix| {
                correct(cx, fix, item, delta);
            });
        }
    });
}

pub(crate) fn string_ranges<'a>(node: Node<'a>) -> Vec<Range<'a>> {
    node.each_node()
        .filter(|n| n.is_any_str())
        .filter_map(|n| {
            if let (Some(body), Some(end)) = (n.loc(LocKey::HeredocBody), n.loc(LocKey::HeredocEnd))
            {
                return Some(body.join(end));
            }
            Some(n.loc_begin()?.end().join(n.loc_end()?.begin()))
        })
        .collect()
}

pub fn correct<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    target: impl Into<Target<'a>>,
    delta: i64,
) {
    correct_with_tabs(cx, fix, target, delta, false);
}

pub fn correct_with_tabs<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    target: impl Into<Target<'a>>,
    delta: i64,
    tab_indentation: bool,
) {
    let (range, taboo) = match target.into() {
        Target::Node(node) => (node.range(), Cow::Owned(string_ranges(node))),
        Target::Range(range) => (range, Cow::Borrowed(cx.string_ranges())),
    };
    if cx
        .comments
        .iter()
        .any(|c| c.is_document() && is_within(c.range, range))
    {
        return;
    }
    if cx.is_using_tabs() && !tab_indentation {
        return;
    }
    let src = range.src;
    let mut begin = range.begin_pos();
    for line in range.source().split_inclusive('\n') {
        if cx.is_using_tabs() {
            correct_tab_line(cx, fix, src.line_range(src.line_of(begin)), delta, &taboo);
        } else {
            correct_line(fix, range, begin, delta, &taboo);
        }
        begin += line.char_len();
    }
}

fn correct_line<'a>(
    fix: &mut Corrector<'a>,
    range: Range<'a>,
    begin: usize,
    delta: i64,
    taboo: &[Range<'a>],
) {
    let src = range.src;
    let size = usize::try_from(delta.unsigned_abs()).unwrap_or(0);
    let line = if delta > 0 {
        src.range(begin, begin)
    } else if src.char(begin) == Some(' ') {
        src.range(begin, begin + size)
    } else {
        src.range(begin.saturating_sub(size), begin)
    };
    if taboo.iter().any(|&t| is_within(line, t)) {
        return;
    }
    if delta > 0 && src.char(begin) != Some('\n') {
        fix.insert_before(line, spaces(size));
    } else if !line.is_empty() && line.source().chars().all(is_blank) {
        fix.remove(line);
    }
}

fn correct_tab_line<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    line: Range<'a>,
    delta: i64,
    taboo: &[Range<'a>],
) {
    let text = line.source();
    let leading = text.chars().take_while(|&c| is_blank(c)).count();
    if leading == text.char_len() {
        return;
    }
    let range = line.resize(leading);
    if taboo.iter().any(|&t| is_within(range, t)) {
        return;
    }
    let width = cx
        .all
        .for_cop("Layout/IndentationWidth")
        .int("Width")
        .unwrap_or(2);
    if width <= 0 {
        return;
    }
    let visual: i64 = range
        .source()
        .chars()
        .map(|c| if c == '\t' { width } else { 1 })
        .sum();
    let count = usize::try_from((visual + delta).max(0) / width).unwrap_or(0);
    let target = "\t".repeat(count);
    if !range.is(&target) {
        fix.replace(range, target);
    }
}

pub fn align_end<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    align_to: Option<Range<'a>>,
) {
    let Some(end) = node.loc_end() else {
        return;
    };
    let whitespace = line_prefix(end);
    let column = align_to.map_or(0, Range::column);
    let indentation = if cx.is_using_tabs() { "\t" } else { " " }.repeat(column);
    if whitespace.source().strip_ws().is_empty() {
        fix.replace(whitespace, indentation);
    } else {
        fix.insert_after(whitespace, format!("\n{indentation}"));
    }
}
