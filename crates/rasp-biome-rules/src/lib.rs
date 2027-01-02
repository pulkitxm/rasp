#[cfg(feature = "rules")]
pub mod a11y;
#[cfg(feature = "rules")]
mod analysis;
#[cfg(feature = "rules")]
pub mod assist;
#[cfg(feature = "rules")]
pub mod ast_utils;
#[cfg(feature = "rules")]
pub mod css;
#[cfg(feature = "rules")]
pub mod frameworks;
#[cfg(all(test, feature = "rules"))]
#[path = "../../../tests/support/growth.rs"]
mod growth;
#[cfg(feature = "rules")]
pub mod html;
#[cfg(feature = "rules")]
pub mod json;
#[cfg(feature = "rules")]
pub mod lint;
#[cfg(feature = "rules")]
pub mod native;
#[cfg(feature = "rules")]
pub mod react;
#[cfg(feature = "rules")]
mod repairs;
#[cfg(feature = "rules")]
mod rules;
#[cfg(feature = "rules")]
pub mod services;
#[cfg(feature = "rules")]
pub mod shared;
#[cfg(feature = "rules")]
pub mod suppression;
#[cfg(feature = "rules")]
pub mod utils;

#[cfg(feature = "rules")]
pub use analysis::*;

pub const TABLE: &str = include_str!("../rules.txt");
