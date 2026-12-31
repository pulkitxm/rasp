use std::path::Path;

use rasp_shell::ast::Command;

use crate::commands::Call;
use crate::script::Script;

pub(super) fn is_bats(script: &Script<'_>) -> bool {
    Path::new(script.name)
        .extension()
        .is_some_and(|extension| extension == "bats")
        || script
            .commands()
            .any(|(_, command)| matches!(command, Command::TestDecl(_)))
}

pub(super) fn stops_on_errors(script: &Script<'_>) -> bool {
    is_ever_on(script, 'e', "errexit")
}

pub(super) fn is_ever_on(script: &Script<'_>, letter: char, name: &str) -> bool {
    let first = script.text.lines().next().unwrap_or_default();
    let by_first_line = first.strip_prefix("#!").is_some_and(|line| {
        line.split_whitespace()
            .skip(1)
            .filter(|word| word.starts_with('-') && !word.starts_with("--"))
            .any(|word| word.contains(letter))
    });
    by_first_line || script.calls.iter().any(|call| turns_on(call, letter, name))
}

pub(super) fn turns_on(call: &Call<'_>, letter: char, name: &str) -> bool {
    if !call.is(&["set"]) {
        return false;
    }
    let mut args = call.args().iter();
    while let Some(text) = args.next().and_then(|arg| arg.literal.as_deref()) {
        if text == "--" || !text.starts_with(['-', '+']) {
            return false;
        }
        let on = text.starts_with('-');
        if on && text.contains(letter) {
            return true;
        }
        if text.contains('o') && args.next().is_some_and(|arg| on && arg.is(name)) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::is_ever_on;
    use crate::testing::with_script;

    #[test]
    fn a_switch_is_set_by_letter_by_name_or_in_the_first_line() {
        let on =
            |text: &str| with_script("bash", text, |script| is_ever_on(script, 'a', "allexport"));
        for text in [
            "set -a",
            "set -e -a",
            "set -ea",
            "set -eo allexport",
            "set -ox allexport",
            "#!/bin/sh -a\n",
        ] {
            assert!(on(text), "{text}");
        }
        for text in ["set +a", "set -- -a", "set -A x", "set +o allexport", "a"] {
            assert!(!on(text), "{text}");
        }
    }
}
