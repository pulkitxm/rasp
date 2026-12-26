#![cfg(unix)]

mod clang_tidy;
mod formatters;
mod linters;
#[cfg(feature = "js")]
mod oxlint_config;
#[cfg(all(feature = "spell", debug_assertions))]
mod spelling;
mod stage;
#[cfg(all(feature = "python", debug_assertions))]
mod whole_runs;
