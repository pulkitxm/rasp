mod backquotes;
mod broken;

use super::{Check, error, script, source, style};

pub(super) const CHECKS: &[Check] = &[
    source(&[error(1072), error(1073)], broken::syntax),
    script(&[style(2006)], backquotes::old),
];
