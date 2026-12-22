mod addresses;
mod assertions;
mod declarations;
mod fields;
mod invocations;
mod results;
mod switches;

use super::Rule;

pub(super) const RULES: &[Rule] = &[
    addresses::hard_coded_ip,
    assertions::simplifiable,
    declarations::constants_in_interface,
    declarations::default_label_not_last,
    declarations::double_brace,
    declarations::one_declaration_per_line,
    declarations::unused_label,
    fields::mutable_types,
    invocations::invocations,
    results::unchecked_navigation,
    switches::not_exhaustive,
];
