/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::keyword::Keyword;
use super::super::noun::Place;
use super::super::tree::Path;
use super::Checker;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Limits {
    pub(super) absolute: bool,
    pub(super) slash: bool,
    pub(super) extensions: bool,
    pub(super) max_bytes: usize,
    pub(super) max_components: usize,
}

impl Limits {
    pub(super) const ABSOLUTE: Self = Self {
        absolute: true,
        slash: false,
        extensions: false,
        max_bytes: 0,
        max_components: 0,
    };
}

impl Checker<'_> {
    pub(super) fn path(&mut self, place: Place, path: Path, limits: Limits) -> bool {
        let tokens = self.tokens;
        let mut valid = true;
        let mut slashed = false;
        let mut bytes = 0;
        let mut count = 0;
        let length = |token| {
            let span = tokens.span(token);
            span.end.saturating_sub(span.start)
        };
        for (index, component) in path.components(tokens).enumerate() {
            bytes += component.separator.map_or(0, length) + component.name.map_or(0, length);
            count += 1;
            let separator = component
                .separator
                .and_then(|separator| tokens.keyword(separator));
            if index == 0 && !limits.absolute && separator == Some(Keyword::Dot) {
                let message = format!("unexpected absolute path {place}");
                self.error(path.span(tokens), message);
                valid = false;
                continue;
            }
            if separator == Some(Keyword::Slash) {
                let span = component.separator.map(|separator| tokens.span(separator));
                if !limits.slash {
                    self.error(span, format!("unexpected `/` in path {place}"));
                    valid = false;
                    continue;
                }
                if slashed {
                    self.error(span, "type URL can only contain a single `/`");
                    valid = false;
                    continue;
                }
                slashed = true;
            }
            if let Some(extension) = component.extension(tokens) {
                if limits.extensions {
                    valid = self.path(place, extension, Limits::ABSOLUTE);
                } else {
                    let span = component.name.map(|name| tokens.span(name));
                    self.error(span, format!("unexpected nested extension path {place}"));
                    valid = false;
                }
            }
        }
        let large = (limits.max_bytes > 0 && bytes > limits.max_bytes)
            || (limits.max_components > 0 && count > limits.max_components);
        if valid && large {
            self.other(path.span(tokens), format!("path {place} is too large"));
        }
        valid
    }
}
