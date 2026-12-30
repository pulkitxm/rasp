use crate::found::Found;
use crate::script::Script;

pub(super) fn which(script: &Script<'_>, found: &mut Found) {
    for call in script.utilities(&["which"]) {
        if let Some(name) = call.command() {
            found.add(
                2230,
                script.span(name.id),
                "which is not part of every system, command -v is",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn which_has_a_portable_replacement() {
        assert_eq!(places(2230, "sh", "which a; command -v a"), ["1:1-1:6"]);
    }
}
