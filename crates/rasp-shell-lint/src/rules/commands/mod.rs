mod portable;
mod reading;
mod replaced;

use super::{Check, error, info, optional, script, warning};

pub(super) const CHECKS: &[Check] = &[
    portable::COMMANDS,
    portable::REDIRECTS,
    portable::VALUES,
    portable::PATTERNS,
    portable::CONDITIONS,
    portable::EXPANSIONS,
    portable::VARIABLES,
    portable::OPTIONS,
    portable::SWITCHES,
    portable::SIGNALS,
    portable::NAMES,
    script(&[info(2162)], reading::backslashes),
    script(&[optional(info(2230), "deprecate-which")], replaced::which),
];
