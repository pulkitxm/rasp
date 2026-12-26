#![cfg(unix)]

mod clang_tidy;
mod formatters;
mod linters;
mod stage;
#[cfg(all(feature = "python", debug_assertions))]
mod whole_runs;
