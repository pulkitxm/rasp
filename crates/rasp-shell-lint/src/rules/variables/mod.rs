mod ahead;
mod arguments;
mod exits;
mod folders;
mod functions;
mod jumps;
mod masked;
mod names;
mod prefixes;
mod sources;
mod status;
mod streams;
mod subshells;
mod switches;
mod tables;
mod unassigned;
mod unreached;
mod unused;

use super::{Check, error, info, optional, script, style, warning};

pub(super) const CHECKS: &[Check] = &[
    script(&[warning(1090), info(1091), warning(1094)], sources::unread),
    script(&[warning(2034)], unused::never_read),
    script(&[warning(2154), info(2153)], unassigned::never_set),
    script(&[info(2329)], functions::never_run),
    script(&[warning(2155)], masked::by_declaration),
    script(&[error(2168)], functions::local_outside),
    script(&[warning(2164)], folders::unchecked_change),
    script(&[info(2030), info(2031)], subshells::lost_changes),
    script(
        &[warning(2319), warning(2320)],
        status::of_the_wrong_command,
    ),
    script(&[style(2181)], status::compared_later),
    script(&[warning(2337)], status::of_a_stopped_pipe),
    script(&[info(2317)], unreached::after_the_end),
    script(&[info(2119), warning(2120)], arguments::never_given),
    script(&[info(2269)], arguments::same_value),
    script(&[info(2103)], folders::needless_return),
    script(&[error(2218)], functions::called_too_early),
    script(
        &[
            error(2151),
            error(2152),
            error(2241),
            error(2242),
            warning(2340),
        ],
        exits::numbers,
    ),
    script(
        &[error(2104), error(2105), warning(2106)],
        jumps::outside_loops,
    ),
    script(&[warning(2165), warning(2167)], jumps::same_loop_name),
    script(&[warning(2093)], jumps::replaced_shell),
    script(&[info(2251), error(2314)], jumps::ignored_not),
    script(&[warning(2069)], streams::order),
    script(&[warning(2327), error(2328)], streams::empty_output),
    script(&[info(2094)], streams::same_file),
    script(&[warning(2097), warning(2098)], prefixes::too_late),
    script(&[warning(2318)], prefixes::same_declaration),
    script(
        &[warning(2163), warning(2229), error(2316)],
        prefixes::names,
    ),
    script(&[warning(2123)], prefixes::search_path),
    script(&[style(2321)], prefixes::double_arithmetic),
    script(
        &[
            optional(info(2310), "check-set-e-suppressed"),
            optional(info(2311), "check-set-e-suppressed"),
        ],
        masked::without_errexit,
    ),
    script(
        &[optional(info(2312), "check-extra-masked-returns")],
        masked::by_command,
    ),
];
