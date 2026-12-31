mod braces;
mod splitting;

use super::{Check, info, script, warning};

pub(super) const CHECKS: &[Check] = &[
    script(&[warning(1083)], braces::literal),
    script(&[info(2086), info(2223)], splitting::params),
    script(&[warning(2046)], splitting::substitutions),
];
