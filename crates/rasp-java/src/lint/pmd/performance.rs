mod calls;

use super::Rule;

pub(super) const RULES: &[Rule] = &[calls::array_sizes, calls::known_numbers];
