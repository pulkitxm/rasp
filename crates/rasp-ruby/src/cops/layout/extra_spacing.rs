use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::preceding_following_alignment::{
    AdjacentAlignment, Direction, EqualsAlignment, is_assignment_or_comparison,
};
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::tokens::Token;
use crate::util::{signed, spaces};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    incompatible: &["Layout/RedundantLineBreak", "Style/SelfAssignment"],
    make: |_| Box::<ExtraSpacing>::default(),
    ..CopDef::new("Layout/ExtraSpacing")
};

#[derive(Default)]
struct ExtraSpacing {
    alignment: AdjacentAlignment,
    tokens_by_line: FxHashMap<usize, Vec<Token>>,
    aligned_comments: FxHashSet<usize>,
    ignored: Vec<(usize, usize)>,
    groups: RefCell<FxHashMap<usize, Rc<Group>>>,
}

#[derive(Default)]
struct Group {
    lines: Vec<usize>,
    profile: OnceCell<Profile>,
}

#[derive(Default)]
struct Profile {
    by_column: FxHashMap<usize, Vec<(usize, i64)>>,
    by_kind: FxHashMap<(usize, &'static str), Column>,
}

#[derive(Default)]
struct Column {
    spacings: Vec<(usize, i64)>,
    is_allowed: Cell<Option<bool>>,
}

fn spacing(previous: &Token, token: &Token) -> i64 {
    i64::from(token.begin) - i64::from(previous.end)
}

fn distinct(spacings: impl IntoIterator<Item = i64>) -> FxHashSet<i64> {
    spacings.into_iter().collect()
}

fn starts_with_hash(cx: &Cx<'_>, token: &Token) -> bool {
    let text = token.range(cx.src).source();
    match token.kind {
        "tSTRING" => text.starts_with("'#") || text.starts_with("\"#") || text.starts_with("\"\\#"),
        "tCHARACTER" => text.starts_with("?#") || text.starts_with("?\\#"),
        "tSTRING_DVAR" => false,
        _ => text.starts_with('#'),
    }
}

fn aligned_comments(cx: &Cx<'_>) -> FxHashSet<usize> {
    let columns = cx.comments.windows(2);
    columns
        .filter(|pair| pair[0].range.column() == pair[1].range.column())
        .flat_map(|pair| [pair[0].line(), pair[1].line()])
        .collect()
}

fn ignored_ranges(cx: &Cx<'_>) -> Vec<(usize, usize)> {
    cx.root
        .into_iter()
        .flat_map(Node::each_node)
        .filter(|node| node.is(Kind::Pair) && node.parent().is_some_and(Node::is_multiline))
        .filter_map(|pair| Some((pair.node(0)?.end_pos(), pair.node(1)?.begin_pos())))
        .collect()
}

fn aligned_column(cx: &Cx<'_>, token: &Token) -> usize {
    let line = cx.src.line_start(cx.token_line(token));
    let leading = cx.src.slice(line, token.begin as usize);
    let spaces = leading.len() - leading.trim_end_matches(' ').len();
    token.range(cx.src).last_column() + 1 - spaces
}

fn padding(cx: &Cx<'_>, token: &Token, column: usize) -> i64 {
    signed(column) - signed(token.range(cx.src).last_column())
}

fn line_length(cx: &Cx<'_>, line: &str) -> i64 {
    let code = line.trim_start_matches('\t');
    let tabs = if code.is_empty() {
        0
    } else {
        line.len() - code.len()
    };
    let style = cx.all.for_cop("Layout/IndentationStyle");
    let width = style
        .int("IndentationWidth")
        .unwrap_or_else(|| signed(cx.indentation_width()));
    signed(line.char_len()) + signed(tabs) * (width - 1)
}

fn exceeds_line_length(cx: &Cx<'_>, tokens: &[Token], column: usize) -> bool {
    cx.max_line_length().is_some_and(|max| {
        tokens.iter().any(|token| {
            let padding = padding(cx, token, column);
            let line = token.range(cx.src).source_line();
            padding > 0 && line_length(cx, line) + padding > signed(max)
        })
    })
}

impl Profile {
    fn new(lines: &[usize], tokens_by_line: &FxHashMap<usize, Vec<Token>>, cx: &Cx<'_>) -> Self {
        let mut profile = Self::default();
        for &line in lines {
            let tokens = tokens_by_line.get(&line).map_or(&[][..], Vec::as_slice);
            for pair in tokens.windows(2) {
                let entry = (line, spacing(&pair[0], &pair[1]));
                let column = cx.token_column(&pair[1]);
                profile.by_column.entry(column).or_default().push(entry);
                let by_kind = profile.by_kind.entry((column, pair[1].kind)).or_default();
                by_kind.spacings.push(entry);
            }
        }
        profile
    }

    fn is_aligned_on_other_column(&self, column: usize, spacings: &[(usize, i64)]) -> bool {
        let lines: FxHashSet<_> = spacings.iter().map(|&(line, _)| line).collect();
        self.by_column.iter().any(|(&other, entries)| {
            let shared = entries.iter().filter(|(line, _)| lines.contains(line));
            other != column && distinct(shared.map(|&(_, spacing)| spacing)).len() > 1
        })
    }

    fn is_uniform_alignment_allowed(&self, column: usize, typed: &Column) -> bool {
        if let Some(is_allowed) = typed.is_allowed.get() {
            return is_allowed;
        }
        let entries = self.by_column.get(&column).into_iter().flatten();
        let all = distinct(entries.map(|&(_, spacing)| spacing));
        let is_allowed = distinct(typed.spacings.iter().map(|&(_, spacing)| spacing)).len() > 1
            || all.iter().filter(|&&spacing| spacing > 0).count() > 1
            || self.is_aligned_on_other_column(column, &typed.spacings);
        typed.is_allowed.set(Some(is_allowed));
        is_allowed
    }
}

impl ExtraSpacing {
    fn group(&self, cx: &Cx<'_>, line: usize) -> Rc<Group> {
        if let Some(group) = self.groups.borrow().get(&line) {
            return Rc::clone(group);
        }
        let group = Rc::new(Group {
            lines: self.alignment.code_group(cx, line),
            ..Group::default()
        });
        let entries = group.lines.iter().map(|&line| (line, Rc::clone(&group)));
        self.groups.borrow_mut().extend(entries);
        group
    }

    fn has_varied_spacing(&self, cx: &Cx<'_>, previous: &Token, token: &Token) -> bool {
        let group = self.group(cx, cx.token_line(token));
        let profile = group
            .profile
            .get_or_init(|| Profile::new(&group.lines, &self.tokens_by_line, cx));
        let column = cx.token_column(token);
        let typed = profile.by_kind.get(&(column, token.kind));
        if let Some(typed) = typed.filter(|typed| typed.spacings.len() > 1) {
            return profile.is_uniform_alignment_allowed(column, typed);
        }
        match profile.by_column.get(&column) {
            Some(entries) if entries.len() > 1 => {
                distinct(entries.iter().map(|&(_, spacing)| spacing)).len() > 1
            }
            _ => self.has_varied_neighbor(cx, previous, token),
        }
    }

    fn has_varied_neighbor(&self, cx: &Cx<'_>, previous: &Token, token: &Token) -> bool {
        let (line, column) = (cx.token_line(token), cx.token_column(token));
        let differs = |lines: &mut dyn Iterator<Item = usize>| {
            lines
                .take_while(|line| !self.alignment.boundary_lines(cx).contains(line))
                .filter(|line| !self.alignment.comment_lines(cx).contains(line))
                .find_map(|line| self.spacing_before(cx, line, column))
                .is_some_and(|other| other != spacing(previous, token))
        };
        differs(&mut (1..line).rev()) || differs(&mut (line + 1..=cx.line_count()))
    }

    fn spacing_before(&self, cx: &Cx<'_>, line: usize, column: usize) -> Option<i64> {
        let tokens = self.tokens_by_line.get(&line)?;
        let index = tokens
            .iter()
            .position(|token| cx.token_column(token) == column)?;
        let previous = tokens.get(index.checked_sub(1)?)?;
        Some(spacing(previous, &tokens[index]))
    }

    fn is_aligned(&self, cx: &Cx<'_>, previous: &Token, token: &Token) -> bool {
        if token.is_comment() {
            return self.aligned_comments.contains(&cx.token_line(token));
        }
        self.alignment
            .is_aligned_with_something(cx, token.range(cx.src))
            && (is_assignment_or_comparison(token) || self.has_varied_spacing(cx, previous, token))
    }

    fn extra_space<'a>(&self, cx: &Cx<'a>, previous: &Token, token: &Token) -> Option<Range<'a>> {
        let (begin, end) = (previous.end as usize, token.begin as usize);
        let has_extra_space = end > begin + 1 && cx.token_line(previous) == cx.token_line(token);
        let is_ignored = || {
            self.ignored
                .iter()
                .any(|&(from, to)| (from..to).contains(&begin))
        };
        (has_extra_space
            && !(cx.config.truthy("AllowForAlignment") && self.is_aligned(cx, previous, token))
            && !is_ignored())
        .then(|| cx.range(begin, end - 1))
    }

    fn check_assignment(&self, cx: &Cx<'_>, token: &Token, corrected: &mut FxHashSet<u32>) {
        let range = token.range(cx.src);
        let alignment = self
            .alignment
            .equals_alignment(cx, range, Direction::Preceding);
        if alignment != EqualsAlignment::Unaligned {
            return;
        }
        let group = self.alignment.assignment_group(cx, cx.token_line(token));
        let columns = group.iter().map(|token| aligned_column(cx, token));
        let Some(column) = columns.max() else {
            return;
        };
        if exceeds_line_length(cx, &group, column) {
            return;
        }
        let message = "`=` is not aligned with the preceding assignment.";
        cx.add(range, message, |fix| {
            for token in group.iter().filter(|token| corrected.insert(token.begin)) {
                let padding = padding(cx, token, column);
                let size = usize::try_from(padding.unsigned_abs()).unwrap_or_default();
                if padding > 0 {
                    fix.insert_before(token.range(cx.src), spaces(size));
                } else if padding < 0 {
                    fix.remove_preceding(token.range(cx.src), size);
                }
            }
        });
    }
}

impl<'a> Cop<'a> for ExtraSpacing {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        if cx.root.is_none() {
            return;
        }
        for token in cx.lexed_tokens() {
            let line = self.tokens_by_line.entry(cx.token_line(token)).or_default();
            line.push(*token);
        }
        self.aligned_comments = aligned_comments(cx);
        self.ignored = ignored_ranges(cx);
        let is_forced = cx.config.truthy("ForceEqualSignAlignment");
        let allows_before_comments = cx.config.truthy("AllowBeforeTrailingComments");
        let mut corrected = FxHashSet::default();
        for pair in cx.lexed_tokens().windows(2) {
            let (previous, token) = (&pair[0], &pair[1]);
            if token.is_new_line() {
                continue;
            }
            if is_forced && self.alignment.is_assignment(cx, token) {
                self.check_assignment(cx, token, &mut corrected);
            } else if !(allows_before_comments && starts_with_hash(cx, token))
                && let Some(range) = self.extra_space(cx, previous, token)
            {
                cx.add(range, "Unnecessary spacing detected.", |fix| {
                    fix.remove(range);
                });
            }
        }
    }
}
