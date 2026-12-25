/*! Ported from `src/tools/rustfmt/src/skip.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::syntax::ast;
use crate::syntax::pretty;
use std::collections::HashSet;

#[derive(Default, Clone)]
pub(crate) struct SkipContext {
    pub(crate) macros: SkipNameContext,
    pub(crate) attributes: SkipNameContext,
}

impl SkipContext {
    pub(crate) fn update_with_attrs(&mut self, attrs: &[ast::Attribute]) {
        self.macros.extend(get_skip_names("macros", attrs));
        self.attributes.extend(get_skip_names("attributes", attrs));
    }

    pub(crate) fn size(&self) -> (usize, usize) {
        (self.macros.size(), self.attributes.size())
    }

    pub(crate) fn update(&mut self, other: SkipContext) {
        let SkipContext { macros, attributes } = other;
        self.macros.update(macros);
        self.attributes.update(attributes);
    }
}

#[derive(Clone)]
pub(crate) enum SkipNameContext {
    All,
    Values(HashSet<String>),
}

impl Default for SkipNameContext {
    fn default() -> Self {
        Self::Values(HashSet::default())
    }
}

impl Extend<String> for SkipNameContext {
    fn extend<T: IntoIterator<Item = String>>(&mut self, iter: T) {
        match self {
            Self::All => {}
            Self::Values(values) => values.extend(iter),
        }
    }
}

impl SkipNameContext {
    fn size(&self) -> usize {
        match self {
            Self::All => usize::MAX,
            Self::Values(values) => values.len(),
        }
    }

    pub(crate) fn update(&mut self, other: Self) {
        match (self, other) {
            (Self::All, _) => {}
            (this, Self::All) => {
                *this = Self::All;
            }
            (Self::Values(existing_values), Self::Values(new_values)) => {
                existing_values.extend(new_values);
            }
        }
    }

    pub(crate) fn skip(&self, name: &str) -> bool {
        match self {
            Self::All => true,
            Self::Values(values) => values.contains(name),
        }
    }

    pub(crate) fn skip_all(&mut self) {
        *self = Self::All;
    }
}

static RUSTFMT: &str = "rustfmt";
static SKIP: &str = "skip";

fn get_skip_names(kind: &str, attrs: &[ast::Attribute]) -> Vec<String> {
    let mut skip_names = vec![];
    let path = format!("{RUSTFMT}::{SKIP}::{kind}");
    for attr in attrs {
        if let ast::AttrKind::Normal(normal) = &attr.kind
            && pretty::path_to_string(&normal.path) != path
        {
            continue;
        }

        if let Some(list) = attr.meta_item_list() {
            for meta_item_inner in list {
                if let Some(name) = meta_item_inner.ident() {
                    skip_names.push(name.to_string());
                }
            }
        }
    }
    skip_names
}
