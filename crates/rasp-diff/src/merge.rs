use std::ops::Range;

use similar::DiffOp;

use crate::{lines, operations};

struct Edit {
    base: Range<usize>,
    side: Range<usize>,
}

struct Side<'t> {
    lines: Vec<&'t str>,
    edits: std::iter::Peekable<std::vec::IntoIter<Edit>>,
}

impl<'t> Side<'t> {
    fn new(lines: Vec<&'t str>, base: &[u32], side: &[u32]) -> Self {
        Self {
            lines,
            edits: edits(base, side).into_iter().peekable(),
        }
    }

    fn start(&mut self) -> usize {
        self.edits.peek().map_or(usize::MAX, |edit| edit.base.start)
    }

    fn join(&mut self, place: &mut Range<usize>, taken: &mut Option<Edit>) -> bool {
        let Some(edit) = self.edits.next_if(|edit| edit.base.start <= place.end) else {
            return false;
        };
        place.end = place.end.max(edit.base.end);
        match taken {
            Some(taken) => {
                taken.base.end = edit.base.end;
                taken.side.end = edit.side.end;
            }
            None => *taken = Some(edit),
        }
        true
    }

    fn written(&self, place: &Range<usize>, taken: &Edit) -> &[&'t str] {
        let start = taken.side.start - (taken.base.start - place.start);
        let end = taken.side.end + (place.end - taken.base.end);
        &self.lines[start..end]
    }
}

#[must_use]
pub fn merge(base: &str, one: &str, other: &str) -> Option<String> {
    let mut merged = String::with_capacity(one.len().max(other.len()));
    let (base, one, other) = (lines(base), lines(one), lines(other));
    let [in_base, in_one, in_other] = operations::numbered([&base, &one, &other]);
    let mut one = Side::new(one, &in_base, &in_one);
    let mut other = Side::new(other, &in_base, &in_other);
    let mut done = 0;
    loop {
        let start = one.start().min(other.start());
        if start == usize::MAX {
            break;
        }
        let mut place = start..start;
        let (mut of_one, mut of_other) = (None, None);
        while one.join(&mut place, &mut of_one) | other.join(&mut place, &mut of_other) {}
        merged.extend(base[done..start].iter().copied());
        done = place.end;
        let written = match (&of_one, &of_other) {
            (Some(edit), None) => one.written(&place, edit),
            (None, Some(edit)) => other.written(&place, edit),
            (Some(edit), Some(second)) => {
                let written = one.written(&place, edit);
                if written != other.written(&place, second) {
                    return None;
                }
                written
            }
            (None, None) => break,
        };
        merged.extend(written.iter().copied());
    }
    merged.extend(base[done..].iter().copied());
    Some(merged)
}

fn edits(base: &[u32], side: &[u32]) -> Vec<Edit> {
    let mut edits: Vec<Edit> = Vec::new();
    for operation in operations::between(base, side, None) {
        if matches!(operation, DiffOp::Equal { .. }) {
            continue;
        }
        let (base, side) = (operation.old_range(), operation.new_range());
        match edits.last_mut() {
            Some(last) if last.base.end == base.start && last.side.end == side.start => {
                last.base.end = base.end;
                last.side.end = side.end;
            }
            _ => edits.push(Edit { base, side }),
        }
    }
    edits
}
