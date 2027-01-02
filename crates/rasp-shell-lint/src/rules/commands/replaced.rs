use crate::found::{Edit, Found};
use crate::script::Script;
use crate::words;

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

pub(super) fn greps(script: &Script<'_>, found: &mut Found) {
    for call in script.utilities(&["egrep", "fgrep"]) {
        let Some(name) = call.command() else {
            continue;
        };
        let (code, message) = if call.name.ends_with("egrep") {
            (
                2196,
                "egrep is outdated and prints a warning, grep -E does the same",
            )
        } else {
            (
                2197,
                "fgrep is outdated and prints a warning, grep -F does the same",
            )
        };
        found.add(code, script.span(name.id), message);
    }
}

pub(super) fn expr(script: &Script<'_>, found: &mut Found) {
    for call in script.utilities(&["expr"]) {
        let works_on_text = call.args().iter().any(|arg| {
            matches!(
                arg.literal.as_deref(),
                Some(":" | "<" | ">" | "<=" | ">=" | "length" | "substr" | "index" | "match")
            )
        });
        if let Some(name) = call.command()
            && !works_on_text
        {
            found.add(
                2003,
                script.span(name.id),
                "expr starts a program for something the shell can do with $((...))",
            );
        }
    }
}

pub(super) fn copies(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["cp"]) {
        let option = call
            .args()
            .iter()
            .take_while(|arg| !arg.is("--"))
            .find(|arg| {
                arg.literal.as_deref().is_some_and(|text| {
                    text.starts_with('-') && !text.starts_with("--") && text.contains('r')
                })
            });
        let Some(option) = option else {
            continue;
        };
        let span = script.span(option.id);
        let fix = if option.word.is_some_and(words::is_plain) {
            vec![Edit::replace(
                span,
                &script.source(option.id).replace('r', "R"),
            )]
        } else {
            Vec::new()
        };
        found.fixed(
            2336,
            span,
            "what cp -r does with links and devices differs between systems, cp -R is defined",
            fix,
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::{fixed, places};

    #[test]
    fn which_has_a_portable_replacement() {
        assert_eq!(places(2230, "sh", "which a; command -v a"), ["1:1-1:6"]);
    }

    #[test]
    fn grep_has_options_for_its_variants() {
        assert_eq!(
            places(2196, "bash", "/bin/egrep a; sudo egrep a; command egrep a"),
            ["1:1-1:11"]
        );
        assert_eq!(places(2197, "bash", "a | fgrep b"), ["1:5-1:10"]);
    }

    #[test]
    fn the_shell_calculates_itself() {
        assert_eq!(places(2003, "sh", "a=$(expr $a + 1)"), ["1:5-1:9"]);
        assert_eq!(
            places(
                2003,
                "sh",
                "expr a : b; expr length a; expr a \\< b; command expr 1"
            ),
            [""; 0]
        );
    }

    #[test]
    fn cp_copies_folders_with_a_capital_r() {
        assert_eq!(
            places(
                2336,
                "bash",
                "cp -v -rf a b; command cp a b -r; sudo cp -r a b"
            ),
            ["1:7-1:10", "1:31-1:33"]
        );
        assert_eq!(
            places(2336, "sh", "cp -R a b; cp --recursive a b; cp -- -r a"),
            [""; 0]
        );
        assert_eq!(fixed(2336, "sh", "cp -rf a b"), "cp -Rf a b");
    }
}
