use std::ops::Range;

use hashbrown::{HashMap, HashSet};
use sqruff_lib::core::rules::LintResult;
use sqruff_lib_core::dialects::syntax::SyntaxKind;
use sqruff_lib_core::lint_fix::LintFix;
use sqruff_lib_core::parser::segments::{ErasedSegment, SegmentBuilder, Tables};

use super::noqa::changes_lines;

#[derive(Default)]
struct Line {
    newline: Option<usize>,
    blank: Option<usize>,
    first: Option<usize>,
    result: Option<usize>,
    current: String,
    wanted: String,
}

struct Layout {
    tokens: Vec<ErasedSegment>,
    numbers: Vec<usize>,
    lines: Vec<Line>,
    split: HashSet<usize>,
}

pub(super) fn align_siblings(results: &mut Vec<LintResult>, root: &ErasedSegment, tables: &Tables) {
    let splits = |result: &LintResult| result.fixes.iter().any(changes_lines);
    if !results.iter().any(splits) {
        return;
    }
    let mut layout = Layout::of(root);
    let places: HashMap<u32, usize> = (0..)
        .zip(&layout.tokens)
        .map(|(at, token)| (token.id(), at))
        .collect();
    for (number, result) in results.iter().enumerate() {
        let anchor = result.anchor.as_ref();
        let Some(at) = anchor.and_then(|anchor| places.get(&anchor.id())) else {
            continue;
        };
        let number_of_line = layout.line_of(*at);
        if splits(result) {
            layout.split.extend([number_of_line]);
        } else if let [fix] = result.fixes.as_slice()
            && let Some(line) = layout.lines.get_mut(number_of_line)
        {
            line.result = Some(number);
            line.wanted = indent_after(fix);
        }
    }
    let before: Vec<_> = layout
        .lines
        .iter()
        .map(|line| line.wanted.clone())
        .collect();
    let _ = layout.align(root, 0);

    let mut replaced = HashSet::new();
    let mut corrected = Vec::new();
    for (line, before) in layout.lines.iter().zip(&before) {
        if line.wanted == *before {
            continue;
        }
        replaced.extend(line.result);
        if line.wanted != line.current {
            corrected.extend(layout.indent(line, tables));
        }
    }
    let mut number = 0..;
    results.retain(|_| {
        number
            .next()
            .is_none_or(|number| !replaced.contains(&number))
    });
    results.extend(corrected);
}

fn indent_after(fix: &LintFix) -> String {
    match fix {
        LintFix::Replace { edit, .. } => edit
            .iter()
            .filter(|part| part.is_type(SyntaxKind::Whitespace))
            .map(|part| part.raw().as_str())
            .collect(),
        _ => String::new(),
    }
}

impl Layout {
    fn of(root: &ErasedSegment) -> Self {
        let tokens = root.get_raw_segments();
        let mut lines = vec![Line::default()];
        let mut numbers = Vec::with_capacity(tokens.len());
        for (at, token) in tokens.iter().enumerate() {
            numbers.push(lines.len() - 1);
            if token.is_type(SyntaxKind::Newline) {
                lines.push(Line {
                    newline: Some(at),
                    ..Line::default()
                });
                continue;
            }
            let Some(line) = lines.last_mut().filter(|line| line.first.is_none()) else {
                continue;
            };
            if token.is_type(SyntaxKind::Whitespace) {
                line.blank = Some(at);
                line.current += token.raw();
                line.wanted.clone_from(&line.current);
            } else if !token.is_meta() {
                line.first = Some(at);
            }
        }
        Self {
            tokens,
            numbers,
            lines,
            split: HashSet::new(),
        }
    }

    fn align(&mut self, node: &ErasedSegment, start: usize) -> usize {
        if node.segments().is_empty() {
            return start + 1;
        }
        let first = (start..self.tokens.len())
            .find(|at| self.is_code(*at))
            .map(|at| self.line_of(at))
            .filter(|line| self.split.contains(line));
        let mut depth = 0;
        let mut siblings: HashMap<i32, String> = HashMap::new();
        let mut last_line = self.line_of(start);
        let mut at = start;
        for part in node.segments() {
            let end = self.align(part, at);
            depth += i32::from(part.indent_val());
            let place = at..end;
            at = end;
            let Some((first, line)) = first.zip(self.line_begun_by(&place)) else {
                continue;
            };
            let wanted = self.wanted(line).to_owned();
            let last = self.line_of(end - 1);
            if let Some(sibling) = siblings.get(&depth) {
                if let Some(missing) = sibling.strip_prefix(wanted.as_str()) {
                    let missing = missing.to_owned();
                    self.move_right(last_line + 1..last + 1, &missing);
                }
            } else if wanted.len() > self.wanted(first).len() {
                siblings.extend([(depth, wanted)]);
            }
            last_line = last;
        }
        at
    }

    fn line_of(&self, at: usize) -> usize {
        self.numbers.get(at).copied().unwrap_or_default()
    }

    fn wanted(&self, line: usize) -> &str {
        self.lines.get(line).map_or("", |line| &line.wanted)
    }

    fn is_code(&self, at: usize) -> bool {
        self.tokens.get(at).is_some_and(ErasedSegment::is_code)
    }

    fn line_begun_by(&self, place: &Range<usize>) -> Option<usize> {
        let tokens = self.tokens.get(place.clone())?;
        let skipped = tokens
            .iter()
            .position(|token| !token.is_meta() && !token.is_whitespace())?;
        let first = place.start + skipped;
        let line = self.line_of(first);
        let begins = self.lines.get(line)?.first == Some(first);
        (begins && self.is_code(first)).then_some(line)
    }

    fn move_right(&mut self, lines: Range<usize>, missing: &str) {
        let tokens = &self.tokens;
        let begins_with_code = |line: &Line| {
            line.first
                .and_then(|first| tokens.get(first))
                .is_some_and(ErasedSegment::is_code)
        };
        for line in self.lines.get_mut(lines).unwrap_or_default() {
            if begins_with_code(line) || line.result.is_some() {
                line.wanted += missing;
            }
        }
    }

    fn indent(&self, line: &Line, tables: &Tables) -> Option<LintResult> {
        let indent = SegmentBuilder::whitespace(tables.next_id(), &line.wanted);
        let (anchor, fix) = if let Some(blank) = line.blank {
            let blank = self.tokens.get(blank)?;
            if *blank.raw() != line.current {
                return None;
            }
            (
                blank.clone(),
                LintFix::replace(blank.clone(), vec![indent], None),
            )
        } else {
            let line_break = self.tokens.get(line.newline?)?;
            let edit = vec![line_break.clone(), indent];
            (
                self.tokens.get(line.first?)?.clone(),
                LintFix::replace(line_break.clone(), edit, None),
            )
        };
        let unit = if line.wanted.contains('\t') {
            "tabs"
        } else {
            "spaces"
        };
        let description = format!("Expected indent of {} {unit}.", line.wanted.len());
        Some(LintResult::new(
            Some(anchor),
            vec![fix],
            Some(description),
            None,
        ))
    }
}
