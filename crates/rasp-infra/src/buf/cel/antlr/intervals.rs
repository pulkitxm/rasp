/*!
Derived from the Go runtime of ANTLR, changed and rewritten in Rust.
Copyright (c) 2012-2023 The ANTLR Project.
Licensed under the BSD 3-Clause License, see LICENSE-BSD-3-CLAUSE and NOTICE.
*/

use super::{EOF, EPSILON};

const LITERALS: [&str; 29] = [
    "", "'=='", "'!='", "'in'", "'<'", "'<='", "'>='", "'>'", "'&&'", "'||'", "'['", "']'", "'{'",
    "'}'", "'('", "')'", "'.'", "','", "'-'", "'!'", "'?'", "':'", "'+'", "'*'", "'/'", "'%'",
    "'true'", "'false'", "'null'",
];

const SYMBOLS: [&str; 9] = [
    "WHITESPACE",
    "COMMENT",
    "NUM_FLOAT",
    "NUM_INT",
    "NUM_UINT",
    "STRING",
    "BYTES",
    "IDENTIFIER",
    "ESC_IDENTIFIER",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Interval {
    start: i32,
    stop: i32,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Intervals(Vec<Interval>);

pub(super) fn literal(kind: i32) -> Option<&'static str> {
    let index = usize::try_from(kind).ok().filter(|index| *index > 0)?;
    LITERALS.get(index).copied()
}

fn name(kind: i32) -> &'static str {
    match kind {
        EOF => "<EOF>",
        EPSILON => "<EPSILON>",
        _ => literal(kind).unwrap_or_else(|| {
            let index = usize::try_from(kind)
                .ok()
                .and_then(|at| at.checked_sub(LITERALS.len()));
            index
                .and_then(|index| SYMBOLS.get(index))
                .copied()
                .unwrap_or_default()
        }),
    }
}

impl Intervals {
    pub(super) fn first(&self) -> i32 {
        self.0.first().map_or(0, |interval| interval.start)
    }

    pub(super) fn contains(&self, value: i32) -> bool {
        self.0
            .iter()
            .any(|interval| (interval.start..interval.stop).contains(&value))
    }

    pub(super) fn add_one(&mut self, value: i32) {
        self.add_range(value, value);
    }

    pub(super) fn add_range(&mut self, low: i32, high: i32) {
        self.add(Interval {
            start: low,
            stop: high.saturating_add(1),
        });
    }

    pub(super) fn add_all(&mut self, other: &Self) {
        for interval in &other.0 {
            self.add(*interval);
        }
    }

    fn add(&mut self, mut added: Interval) {
        let from = self
            .0
            .partition_point(|interval| interval.stop < added.start);
        let to = self
            .0
            .partition_point(|interval| interval.start <= added.stop);
        for touched in self.0.drain(from..to.max(from)) {
            added.start = added.start.min(touched.start);
            added.stop = added.stop.max(touched.stop);
        }
        self.0.insert(from, added);
    }

    pub(super) fn remove_one(&mut self, value: i32) {
        let Some(at) = self
            .0
            .iter()
            .position(|interval| (interval.start..interval.stop).contains(&value))
        else {
            return;
        };
        let Interval { start, stop } = self.0.remove(at);
        let after = Interval {
            start: value + 1,
            stop,
        };
        for part in [after, Interval { start, stop: value }] {
            if part.start < part.stop {
                self.0.insert(at, part);
            }
        }
    }

    pub(super) fn describe(&self) -> String {
        let names: Vec<&str> = self
            .0
            .iter()
            .flat_map(|interval| interval.start..interval.stop)
            .map(name)
            .collect();
        match names.as_slice() {
            [only] => (*only).to_owned(),
            names => format!("{{{}}}", names.join(", ")),
        }
    }
}
