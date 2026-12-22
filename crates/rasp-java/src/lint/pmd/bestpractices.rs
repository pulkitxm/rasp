mod addresses;
mod assertions;
mod collections;
mod declarations;
mod fields;
mod invocations;
mod logging;
mod loops;
mod overrides;
mod results;
mod switches;
mod traces;
mod unused;

use super::Rule;

pub(super) const RULES: &[Rule] = &[
    addresses::hard_coded_ip,
    assertions::simplifiable,
    collections::implementations,
    declarations::constants_in_interface,
    declarations::default_label_not_last,
    declarations::double_brace,
    declarations::one_declaration_per_line,
    declarations::unused_label,
    fields::mutable_types,
    invocations::invocations,
    logging::unguarded,
    loops::indexed,
    overrides::missing,
    results::unchecked_navigation,
    switches::not_exhaustive,
    traces::lost,
    unused::locals,
    unused::parameters,
    unused::private_fields,
    unused::private_methods,
];
