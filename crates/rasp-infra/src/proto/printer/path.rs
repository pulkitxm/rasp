/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::tree::{GenericType, Path, Type};
use super::{Gap, Printer};

impl Printer<'_, '_> {
    pub(super) fn path(&mut self, path: Option<Path>, gap: Gap) {
        let Some(path) = path else { return };
        let saved = self.context;
        if self.context.path_is_value {
            self.context.path_is_value = false;
        } else {
            self.context.comments.trailing_on_new_line = false;
        }
        self.context.comments.line_to_block = true;
        let mut first = true;
        for component in path.components(self.tokens) {
            let mut own = if first { gap } else { Gap::Preserve };
            if let Some(separator) = component.separator {
                self.token(separator, own);
                own = Gap::Preserve;
            }
            let Some(name) = component.name else {
                continue;
            };
            first = false;
            let Some(extension) = component.extension(self.tokens) else {
                self.token(name, own);
                continue;
            };
            let (open, close) = self.tokens.ends(name);
            let scope = self.trivia.take_scope(Some(open));
            let trailing = self.token_without_trailing(open, own);
            self.hold(trailing);
            self.hold(scope.slot(0));
            self.path(Some(extension), Gap::PreserveTight);
            self.hold(scope.slot(1));
            self.token(close, Gap::Preserve);
        }
        self.context = saved;
    }

    pub(super) fn ty(&mut self, ty: &Type, gap: Gap) {
        let mut gap = gap;
        for prefix in ty.prefixes() {
            self.token(prefix, gap);
            gap = Gap::Space;
        }
        match ty.without_prefixes() {
            Type::Path(path) => self.path(Some(*path), gap),
            Type::Generic(generic) => self.generic(generic, gap),
            Type::Prefixed(_) => {}
        }
    }

    fn generic(&mut self, generic: &GenericType, gap: Gap) {
        self.path(Some(generic.path), gap);
        let Some(brackets) = generic.args.brackets else {
            return;
        };
        let (open, close) = self.tokens.ends(brackets);
        let scope = self.trivia.take_scope(Some(open));
        self.token(open, Gap::Preserve);
        let mut gap = Gap::Preserve;
        let mut comma = None;
        for (index, item) in generic.args.types.iter().enumerate() {
            self.hold(scope.slot(index));
            self.optional(comma, Gap::Inline);
            self.ty(&item.value, gap);
            comma = item.delimiter;
            gap = Gap::Space;
        }
        self.hold_slots(&scope, generic.args.types.len());
        self.token(close, Gap::Preserve);
    }
}
