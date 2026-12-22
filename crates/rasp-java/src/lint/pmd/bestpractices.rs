mod addresses;
mod declarations;
mod switches;

use super::Rule;

pub(super) const RULES: &[Rule] = &[
    addresses::hard_coded_ip,
    declarations::constants_in_interface,
    declarations::default_label_not_last,
    declarations::double_brace,
    declarations::one_declaration_per_line,
    declarations::unused_label,
    switches::not_exhaustive,
];
