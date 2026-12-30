mod sources;

use super::{Check, info, script, warning};

pub(super) const CHECKS: &[Check] = &[script(&[warning(1090), info(1091)], sources::unread)];
