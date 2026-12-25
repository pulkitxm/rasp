/*! Ported from `src/tools/rustfmt/src/lib.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

#![expect(
    clippy::too_many_arguments,
    clippy::excessive_nesting,
    clippy::enum_variant_names,
    reason = "the port keeps the functions and names of the original"
)]

macro_rules! static_regex {
    ($re:literal) => {{
        static RE: ::std::sync::LazyLock<::regex::Regex> =
            ::std::sync::LazyLock::new(|| ::regex::Regex::new($re).unwrap());
        &*RE
    }};
}

mod attr;
mod bug;
mod chains;
mod closures;
mod comment;
mod config;
mod count;
mod docs;
mod expr;
mod formatting;
mod header;
mod imports;
mod items;
mod joins;
mod lists;
mod macros;
mod marks;
mod matches;
mod memo;
mod missed_spans;
mod modules;
mod overflow;
mod pairs;
mod parse;
mod patterns;
mod range;
mod reorder;
mod rewrite;
mod shape;
mod skip;
mod sort;
mod source_map;
mod spanned;
mod stmt;
mod string;
mod syntax;
mod types;
mod used;
mod utils;
mod verify;
mod vertical;
mod visitor;

pub use crate::config::Config;
pub use crate::formatting::{Error, format, format_without_hidden_failures, keeps_code};
pub use crate::modules::{Module, Modules, declared_modules, may_skip_modules};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Channel {
    Stable,
    Nightly,
}
