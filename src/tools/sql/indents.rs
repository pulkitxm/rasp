use hashbrown::{HashMap, HashSet};
use sqruff_lib::core::rules::LintResult;
use sqruff_lib_core::dialects::syntax::{SyntaxKind, SyntaxSet};
use sqruff_lib_core::lint_fix::LintFix;
use sqruff_lib_core::parser::segments::{ErasedSegment, SegmentBuilder, Tables};

use super::noqa::{changes_lines, newlines};

const MOST_ROUNDS: usize = 8;

pub(super) fn indented_as_if_split(
    file: &ErasedSegment,
    tables: &Tables,
    judge: impl Fn(&ErasedSegment) -> Vec<LintResult>,
) -> Vec<LintResult> {
    let mut results = judge(file);
    let mut breaks = Breaks::of(&results);
    if breaks.places.is_empty() {
        return results;
    }
    let mut added = HashSet::new();
    let mut view = file.clone();
    let mut last = Vec::new();
    let mut later_breaks = Vec::new();
    for _ in 0..MOST_ROUNDS {
        view = breaks.add_to(&view, tables, &mut added);
        last = judge(&view);
        breaks = Breaks::of(&last);
        let (asked, others) = last.into_iter().partition(asks_for_other_lines);
        last = others;
        later_breaks.extend::<Vec<_>>(asked);
        if breaks.places.is_empty() {
            break;
        }
    }
    let is_in_the_file = |result: &LintResult| {
        let anchors = result.fixes.iter().map(LintFix::anchor);
        !anchors
            .chain(&result.anchor)
            .any(|anchor| added.contains(&anchor.id()))
    };
    results.retain(asks_for_other_lines);
    let statements = Statements::of(file);
    let mut first_breaks = HashMap::new();
    for place in results
        .iter()
        .filter_map(|result| statements.place_of(result))
    {
        let first = first_breaks.entry(place.statement).or_insert(place.line);
        *first = place.line.min(*first);
    }
    results.extend(last.into_iter().filter(is_in_the_file));
    let mut reported: HashSet<_> = results
        .iter()
        .filter_map(|result| Some(statements.place_of(result)?.line))
        .collect();
    let later = later_breaks.into_iter().filter(|result| {
        is_in_the_file(result)
            && statements.place_of(result).is_some_and(|place| {
                first_breaks
                    .get(&place.statement)
                    .is_some_and(|first| place.line > *first)
                    && reported.insert(place.line)
            })
    });
    results.extend(later.map(|mut result| {
        result.fixes.clear();
        result
    }));
    results
}

struct Place {
    statement: usize,
    line: usize,
}

struct Statements {
    ends: Vec<usize>,
}

impl Statements {
    fn of(file: &ErasedSegment) -> Self {
        let kinds = const { &SyntaxSet::new(&[SyntaxKind::StatementTerminator]) };
        let mut ends: Vec<_> = file
            .recursive_crawl(kinds, true, &SyntaxSet::EMPTY, false)
            .iter()
            .filter_map(|end| Some(end.get_position_marker()?.source_slice.start))
            .collect();
        ends.sort_unstable();
        Self { ends }
    }

    fn place_of(&self, result: &LintResult) -> Option<Place> {
        let marker = result.anchor.as_ref()?.get_position_marker()?;
        let start = marker.source_slice.start;
        Some(Place {
            statement: self.ends.partition_point(|end| *end < start),
            line: marker.source_position().0,
        })
    }
}

fn asks_for_other_lines(result: &LintResult) -> bool {
    result.fixes.iter().any(changes_lines)
}

struct Breaks {
    places: HashMap<u32, LintFix>,
}

impl Breaks {
    fn of(results: &[LintResult]) -> Self {
        let fixes = results.iter().flat_map(|result| &result.fixes);
        let places = fixes
            .filter(|fix| match fix {
                LintFix::Delete { .. } => false,
                LintFix::Replace { anchor, edit, .. } => {
                    newlines(edit) > newlines(std::slice::from_ref(anchor))
                }
                LintFix::CreateBefore { edit, .. } | LintFix::CreateAfter { edit, .. } => {
                    newlines(edit) > 0
                }
            })
            .map(|fix| (fix.anchor().id(), fix.clone()))
            .collect();
        Self { places }
    }

    fn add_to(
        &self,
        node: &ErasedSegment,
        tables: &Tables,
        added: &mut HashSet<u32>,
    ) -> ErasedSegment {
        if node.segments().is_empty() {
            return node.clone();
        }
        let mut parts = Vec::with_capacity(node.segments().len());
        for part in node.segments() {
            let Some(fix) = self.places.get(&part.id()) else {
                parts.push(self.add_to(part, tables, added));
                continue;
            };
            let (LintFix::Replace { edit, .. }
            | LintFix::CreateBefore { edit, .. }
            | LintFix::CreateAfter { edit, .. }) = fix
            else {
                parts.push(part.clone());
                continue;
            };
            let blanks = edit.iter().map(|blank| {
                let id = tables.next_id();
                added.extend([id]);
                let blank = SegmentBuilder::token(id, blank.raw(), blank.get_type());
                match part.get_position_marker() {
                    Some(place) => blank.with_position(place.clone()).finish(),
                    None => blank.finish(),
                }
            });
            if matches!(fix, LintFix::CreateAfter { .. }) {
                parts.push(part.clone());
            }
            parts.extend(blanks);
            if matches!(fix, LintFix::CreateBefore { .. }) {
                parts.push(part.clone());
            }
        }
        node.new(parts)
    }
}

pub(super) fn after_a_gap(file: &ErasedSegment, tables: &Tables) -> Option<(ErasedSegment, u32)> {
    let first = file.segments().first()?;
    if first.is_whitespace() || first.is_meta() {
        return None;
    }
    let id = tables.next_id();
    let gap = SegmentBuilder::token(id, "", SyntaxKind::Whitespace)
        .with_position(first.get_position_marker()?.clone())
        .finish();
    let parts = std::iter::once(&gap).chain(file.segments());
    Some((file.new(parts.cloned().collect()), id))
}
