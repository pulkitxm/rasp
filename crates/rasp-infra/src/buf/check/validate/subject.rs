/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::names::describe;
use super::spots::{Spot, Spots};
use crate::buf::names::quote;

#[derive(Debug)]
pub(super) struct Mishap {
    pub(super) route: Option<Vec<i32>>,
    pub(super) range: Option<crate::buf::lines::Range>,
    pub(super) commented: Option<usize>,
    pub(super) message: String,
}

impl Mishap {
    pub(super) fn new(spot: Option<&Spot>, message: String) -> Self {
        Self {
            route: spot.map(|spot| spot.route.clone()),
            range: spot.map(|spot| spot.range),
            commented: spot.and_then(|spot| spot.commented),
            message,
        }
    }
}

#[derive(Debug)]
pub(super) struct Report {
    pub(super) mishaps: Vec<Mishap>,
    pub(super) unchecked: bool,
    pub(super) failure: Option<String>,
    pub(super) garbled: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Subject<'s> {
    pub(super) name: &'s str,
    pub(super) shown: &'s str,
    pub(super) spots: &'s Spots,
    pub(super) base: &'s [i32],
}

pub(super) const FIELD_OPTION: i32 = 1159;

impl<'s> Subject<'s> {
    pub(super) fn within<'n>(self, base: &'n [i32]) -> Subject<'n>
    where
        's: 'n,
    {
        Subject { base, ..self }
    }

    pub(super) fn rule(self, path: &[i32]) -> String {
        describe(self.base.iter().chain(path).copied())
    }

    pub(super) fn field(self) -> String {
        quote(self.name)
    }

    pub(super) fn spot(self, path: &[i32]) -> Option<&'s Spot> {
        let mut route = vec![FIELD_OPTION];
        route.extend_from_slice(self.base);
        route.extend_from_slice(path);
        self.spots.find(&route)
    }

    pub(super) fn add(self, report: &mut Report, path: &[i32], rest: &str) {
        let message = format!("Field {} {rest}", self.field());
        report.mishaps.push(Mishap::new(self.spot(path), message));
    }
}
