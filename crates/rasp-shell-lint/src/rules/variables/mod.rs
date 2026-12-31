mod names;
mod sources;
mod switches;
mod unassigned;
mod unused;

use super::{Check, info, script, warning};

pub(super) const CHECKS: &[Check] = &[
    script(&[warning(1090), info(1091)], sources::unread),
    script(&[warning(2034)], unused::never_read),
    script(&[warning(2154)], unassigned::never_set),
];
