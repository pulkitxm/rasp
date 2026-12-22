use super::super::super::super::naming::{Limits, distant_uses};
use super::super::super::Check;
use super::super::super::options::Options;

pub(super) fn usage_distance(options: &mut Options<'_>) -> Check {
    let allowed = options.number("allowedDistance", 3).max(1);
    let takes_final = !options.flag("ignoreFinal", true);
    let ignored = options.optional_pattern("ignoreVariablePattern");
    if options.flag("validateBetweenScopes", false) {
        options.refuse("validateBetweenScopes");
    }
    Box::new(move |source, found| {
        let limits = Limits {
            allowed,
            takes_final,
            ignores: &|name| {
                ignored
                    .as_ref()
                    .is_some_and(|pattern| pattern.is_match(name))
            },
        };
        found.append(|all| distant_uses(source.file, &limits, all));
    })
}
