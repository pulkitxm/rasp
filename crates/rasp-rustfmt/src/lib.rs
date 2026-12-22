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
mod expr;
mod formatting;
mod header;
mod imports;
mod items;
mod lists;
mod macros;
mod matches;
mod missed_spans;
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
mod utils;
mod verify;
mod vertical;
mod visitor;

pub use crate::config::Config;
pub use crate::formatting::{Error, format, format_once};
pub use crate::verify::{changed_token, normalized};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Channel {
    Stable,
    Nightly,
}
