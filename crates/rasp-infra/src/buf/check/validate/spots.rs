/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use crate::buf::eval::{Item, Message};
use crate::buf::lines::{Lines, Range};
use crate::buf::link::Program;
use crate::proto::Span;

use super::rules::number_of;

#[derive(Debug)]
pub(super) struct Spot {
    pub(super) route: Vec<i32>,
    pub(super) range: Range,
    pub(super) commented: Option<usize>,
}

#[derive(Debug)]
pub(super) struct Spots {
    list: Vec<Spot>,
}

struct Finder<'f, 'a> {
    program: &'f Program<'a>,
    lines: &'f Lines<'a>,
    route: Vec<i32>,
    list: Vec<Spot>,
}

impl Finder<'_, '_> {
    fn push(&mut self, more: &[i32], span: Span, commented: bool) {
        let mut route = self.route.clone();
        route.extend_from_slice(more);
        self.list.push(Spot {
            route,
            range: self.lines.range(span),
            commented: commented.then_some(span.start),
        });
    }

    fn message(&mut self, message: &Message) {
        for slot in &message.slots {
            let Some(number) = number_of(self.program, slot.member) else {
                continue;
            };
            let repeated = self.program.is_repeated(slot.member);
            if !repeated && let Some(Item::Message(inner)) = slot.items.first() {
                if slot.top
                    && let Some(mark) = slot.marks.first()
                {
                    self.push(&[number], mark.full, false);
                }
                self.route.push(number);
                self.message(inner);
                self.route.pop();
                continue;
            }
            let mut spans: Vec<_> = slot
                .marks
                .iter()
                .map(|mark| (mark.full, mark.full != mark.whole))
                .collect();
            spans.dedup();
            for (index, (span, declared)) in spans.into_iter().enumerate() {
                if repeated {
                    let index = i32::try_from(index).unwrap_or(i32::MAX);
                    self.push(&[number, index], span, declared);
                } else {
                    self.push(&[number], span, declared);
                }
            }
        }
    }
}

impl Spots {
    pub(super) fn new(program: &Program<'_>, lines: &Lines<'_>, options: &Message) -> Self {
        let mut finder = Finder {
            program,
            lines,
            route: Vec::new(),
            list: Vec::new(),
        };
        finder.message(options);
        finder
            .list
            .sort_by(|left, right| left.range.compare(&right.range));
        Self { list: finder.list }
    }

    pub(super) fn find(&self, route: &[i32]) -> Option<&Spot> {
        if let Some(exact) = self.list.iter().find(|spot| spot.route == route) {
            return Some(exact);
        }
        let mut best: Option<&Spot> = None;
        for spot in &self.list {
            let longest = best.map_or(0, |best| best.route.len());
            if route.starts_with(&spot.route) && spot.route.len() > longest {
                best = Some(spot);
            } else if spot.route.starts_with(route) {
                return Some(spot);
            }
        }
        best
    }
}
