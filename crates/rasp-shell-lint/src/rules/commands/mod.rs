mod reading;
mod replaced;

use super::{Check, info, optional, script};

pub(super) const CHECKS: &[Check] = &[
    script(&[info(2162)], reading::backslashes),
    script(&[optional(info(2230), "deprecate-which")], replaced::which),
];
