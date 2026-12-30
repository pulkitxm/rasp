mod reading;

use super::{Check, info, script};

pub(super) const CHECKS: &[Check] = &[script(&[info(2162)], reading::backslashes)];
