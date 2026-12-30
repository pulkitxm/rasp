mod splitting;

use super::{Check, info, script, warning};

pub(super) const CHECKS: &[Check] = &[
    script(&[info(2086)], splitting::params),
    script(&[warning(2046)], splitting::substitutions),
];
