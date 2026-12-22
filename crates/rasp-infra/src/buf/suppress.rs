/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::check::Analysis;
use super::link::{Found, SymbolKind};
use super::locate::Route;

pub(super) const MARK: &str = "buf:lint:ignore";

struct Associated {
    routes: Vec<Route>,
}

impl Associated {
    fn current(&mut self, route: &[i32], length: usize) {
        self.routes
            .extend(route.get(..length).map(<[i32]>::to_vec));
    }

    fn whole(&mut self, route: &[i32]) {
        self.routes.push(route.to_vec());
    }

    fn message(&mut self, route: &[i32], mut at: usize) {
        loop {
            self.current(route, at + 1);
            let Some(tag) = route.get(at + 1) else {
                return;
            };
            match tag {
                2 | 8 => {
                    if *tag == 8 {
                        self.item(route, at + 2, 2);
                    } else {
                        self.item(route, at + 2, 8);
                    }
                    return;
                }
                3 => at += 2,
                4 => {
                    self.enumeration(route, at + 2);
                    return;
                }
                5 | 6 => {
                    self.current(route, at + 2);
                    self.item(route, at + 2, if *tag == 5 { 3 } else { 8 });
                    return;
                }
                9 | 10 => {
                    self.current(route, at + 2);
                    self.current(route, at + 3);
                    return;
                }
                7 => {
                    self.whole(route);
                    return;
                }
                _ => return,
            }
        }
    }

    fn item(&mut self, route: &[i32], at: usize, options: i32) {
        self.current(route, at + 1);
        if route.get(at + 1) == Some(&options) {
            self.whole(route);
        }
    }

    fn enumeration(&mut self, route: &[i32], at: usize) {
        self.current(route, at + 1);
        match route.get(at + 1) {
            Some(2) => self.item(route, at + 2, 3),
            Some(3) => self.whole(route),
            Some(4 | 5) => {
                self.current(route, at + 2);
                self.current(route, at + 3);
            }
            _ => {}
        }
    }

    fn service(&mut self, route: &[i32]) {
        self.current(route, 2);
        match route.get(2) {
            Some(2) => self.item(route, 3, 4),
            Some(3) => self.whole(route),
            _ => {}
        }
    }
}

fn associated(route: &[i32]) -> Vec<Route> {
    let mut found = Associated { routes: Vec::new() };
    match route.first() {
        Some(4) => found.message(route, 1),
        Some(5) => found.enumeration(route, 1),
        Some(6) => found.service(route),
        Some(7) => {
            found.current(route, 1);
            found.item(route, 1, 8);
        }
        Some(_) => found.whole(route),
        None => {}
    }
    found.routes
}

pub(super) fn has_mark(comment: &str, rule: &str) -> bool {
    comment.lines().any(|line| {
        line.trim()
            .strip_prefix(MARK)
            .and_then(|rest| rest.strip_prefix(' '))
            .is_some_and(|rest| rest.starts_with(rule))
    })
}

fn group_message(file: &Analysis<'_, '_>, route: &[i32]) -> Option<Route> {
    let at = file
        .locations
        .members
        .iter()
        .position(|member| member == route)?;
    if !file.features.is_delimited(file.unit, at) {
        return None;
    }
    let Some(Found::Symbol(symbol)) = file.linked.members.get(at) else {
        return None;
    };
    (symbol.kind == SymbolKind::Message && symbol.unit == file.at)
        .then(|| file.locations.types.get(symbol.at).cloned())
        .flatten()
}

pub(super) fn is_ignored(file: &Analysis<'_, '_>, route: &[i32], rule: &str) -> bool {
    let tokens = file.unit.tokens();
    associated(route).iter().any(|route| {
        has_mark(&file.locations.comment(tokens, route), rule)
            || group_message(file, route)
                .is_some_and(|route| has_mark(&file.locations.comment(tokens, &route), rule))
    })
}
