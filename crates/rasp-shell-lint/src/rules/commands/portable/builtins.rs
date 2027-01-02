use rasp_shell::ast::Command;

use super::{Notes, whole, whole_stmt};
use crate::commands::{Arg, Call};
use crate::found::Found;
use crate::script::Script;
use crate::words;

fn text(arg: &Arg<'_>) -> Option<String> {
    arg.word.map(|word| words::with_holes(word, '\0'))
}

fn flags<'c, 'a>(args: &'c [Arg<'a>]) -> impl Iterator<Item = (&'c Arg<'a>, String)> {
    args.iter()
        .map_while(|arg| Some((arg, text(arg)?)))
        .take_while(|(_, text)| text.len() > 1 && text.starts_with('-') && text != "--")
}

pub(super) fn options(script: &Script<'_>, found: &mut Found) {
    let Some(mut notes) = Notes::of(script, found) else {
        return;
    };
    for call in script.own_calls() {
        if let [name, args @ ..] = call.words.as_slice()
            && name.is("exec")
        {
            for (arg, _) in flags(args) {
                notes.add(3038, script.span(arg.id), "an option of exec");
            }
        }
    }
    for call in script.own_calls().filter(|call| call.at == 0) {
        if call.runs(&["echo"]) && !call.is(&["echo"]) {
            echo(&mut notes, call);
        }
        match call.name.as_ref() {
            "echo" => echo(&mut notes, call),
            "printf" => {
                if let Some(format) = call.args().first()
                    && text(format).is_some_and(|text| text.contains("%q"))
                {
                    notes.add(3050, script.span(format.id), "the format %q");
                }
            }
            "read" => {
                if !call
                    .args()
                    .iter()
                    .any(|arg| text(arg).is_none_or(|text| !text.starts_with('-')))
                    && let Some(name) = call.command()
                {
                    notes.add(3061, script.span(name.id), "read without a variable");
                }
            }
            "exit" | "return" if notes.is_sh() => {
                if let [status] = call.args()
                    && status
                        .literal
                        .as_deref()
                        .and_then(|text| text.parse::<i64>().ok())
                        .is_some_and(|number| !(0..=255).contains(&number))
                {
                    notes.found.add(
                        3426,
                        script.span(status.id),
                        "a status is a number from 0 to 255, and sh does not define what happens to others",
                    );
                }
            }
            _ => {}
        }
        for (arg, text) in flags(call.args()) {
            let span = script.span(arg.id);
            if let Some(allowed) = allowed(&notes, &call.name)
                && let Some(letter) = text
                    .chars()
                    .skip(1)
                    .find(|letter| !allowed.contains(*letter))
            {
                let what = if letter == '-' || letter == '\0' {
                    format!("this option of {}", call.name)
                } else {
                    format!("the option -{letter} of {}", call.name)
                };
                notes.add(3045, span, &what);
            }
        }
    }
}

fn echo(notes: &mut Notes<'_, '_, '_>, call: &Call<'_>) {
    let Some(first) = call.args().first() else {
        return;
    };
    let Some(letters) = first
        .literal
        .as_deref()
        .and_then(|text| text.strip_prefix('-'))
        .filter(|letters| !letters.is_empty())
    else {
        return;
    };
    let span = notes.script.span(first.id);
    if !letters.bytes().all(|letter| b"neE".contains(&letter)) {
        return;
    }
    if notes.is_sh() {
        notes.add(3037, span, "an option of echo");
    } else if letters != "n" && (!notes.is_busybox() || letters.contains('E')) {
        notes.add(3036, span, "an option of echo other than -n");
    }
}

fn allowed(notes: &Notes<'_, '_, '_>, name: &str) -> Option<&'static str> {
    let is_sh = notes.is_sh();
    Some(match name {
        "cd" => "LP",
        "export" | "readonly" => "p",
        "hash" | "read" if is_sh => "r",
        "hash" => "rv",
        "jobs" => "lp",
        "read" => "pr",
        "type" if notes.is_busybox() => "p",
        "printf" | "trap" | "type" | "wait" => "",
        "ulimit" if is_sh => "HSacdfnstv",
        "ulimit" => "HSacdflmnprstvw",
        "umask" => "S",
        "unset" => "fv",
        _ => return None,
    })
}

const KNOWN_SWITCHES: &[&str] = &[
    "allexport",
    "errexit",
    "ignoreeof",
    "monitor",
    "noclobber",
    "noexec",
    "noglob",
    "nolog",
    "notify",
    "nounset",
    "pipefail",
    "verbose",
    "vi",
    "xtrace",
];

pub(super) fn switches(script: &Script<'_>, found: &mut Found) {
    let Some(mut notes) = Notes::of(script, found) else {
        return;
    };
    if !notes.is_sh() {
        return;
    }
    for call in script.named(&["set"]).filter(|call| call.at == 0) {
        let mut args = call.args().iter();
        while let Some(arg) = args.next() {
            let Some(text) = arg.literal.as_deref() else {
                break;
            };
            let Some(letters) = text
                .strip_prefix(['-', '+'])
                .filter(|rest| !rest.is_empty())
            else {
                break;
            };
            let span = script.span(arg.id);
            if text == "--" {
                break;
            }
            if text.starts_with("--") {
                notes.add(3042, span, "a long option of set");
                continue;
            }
            for letter in letters.chars() {
                if !"abefhmnouvxC".contains(letter) {
                    notes.add(3041, span, &format!("the option {letter} of set"));
                }
            }
            if letters.ends_with('o')
                && let Some(name) = args.next()
                && let Some(option) = name.literal.as_deref()
                && !KNOWN_SWITCHES.contains(&option)
            {
                let what = format!("the option {option} of set -o");
                notes.add(3040, script.span(name.id), &what);
            }
        }
    }
}

pub(super) fn signals(script: &Script<'_>, found: &mut Found) {
    let Some(mut notes) = Notes::of(script, found) else {
        return;
    };
    for call in script.named(&["trap"]).filter(|call| call.at == 0) {
        for arg in call.args().iter().skip(1) {
            let Some(name) = arg.literal.as_deref() else {
                continue;
            };
            let span = script.span(arg.id);
            let upper = name.to_ascii_uppercase();
            if matches!(upper.as_str(), "ERR" | "DEBUG" | "RETURN") {
                notes.add(3047, span, &format!("trap for {upper}"));
            }
            if upper.starts_with("SIG") {
                notes.unless_busybox(3048, span, "a signal name that starts with SIG");
            }
            if upper != name {
                notes.only_sh(3049, span, "a signal name in small letters");
            }
        }
    }
}

const ONLY_BASH: &[&str] = &[
    "caller",
    "compgen",
    "complete",
    "declare",
    "dirs",
    "disown",
    "enable",
    "mapfile",
    "popd",
    "pushd",
    "readarray",
    "shopt",
    "suspend",
    "typeset",
];

pub(super) fn names(script: &Script<'_>, found: &mut Found) {
    let Some(mut notes) = Notes::of(script, found) else {
        return;
    };
    for (id, command) in script.commands() {
        if matches!(command, Command::Let(_))
            && let Some(stmt) = script.tree.parent(id)
        {
            notes.add(3039, whole_stmt(script, stmt), "the command let");
        }
    }
    for call in script.own_calls() {
        let span = whole(script, call);
        match call.name.as_ref() {
            "let" => notes.add(3039, span, "the command let"),
            "local" => notes.only_sh(3043, span, "the command local"),
            "source" => notes.unless_busybox(3046, span, "source in place of ."),
            name if ONLY_BASH.contains(&name) || (name == "builtin" && call.args().is_empty()) => {
                notes.add(3044, span, &format!("the command {name}"));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn options_of_builtins_differ_between_shells() {
        for (code, shell, text, found) in [
            (
                3037,
                "sh",
                "echo -n a; echo a -e; echo -x",
                &["1:6-1:8"][..],
            ),
            (3036, "dash", "echo -n a; echo -ne a", &["1:17-1:20"]),
            (3036, "busybox", "echo -ne a; echo -E a", &["1:18-1:20"]),
            (3038, "sh", "exec -a b c", &["1:6-1:8"]),
            (3045, "sh", "read -r -p a b; read -r c -p", &["1:9-1:11"]),
            (3045, "dash", "read -r -p a b", &[]),
            (3045, "sh", "read -t1 a; hash -r; type -- a", &["1:6-1:9"]),
            (3050, "sh", "printf '%q' a", &["1:8-1:12"]),
            (3061, "sh", "read -r; read a", &["1:1-1:5"]),
            (
                3426,
                "sh",
                "exit -1; exit 255; exit 256",
                &["1:6-1:8", "1:25-1:28"],
            ),
            (3426, "bash", "exit -1", &[]),
        ] {
            assert_eq!(places(code, shell, text), found, "{shell} {text}");
        }
    }

    #[test]
    fn switches_of_set_are_known_only_in_part() {
        assert_eq!(
            places(3040, "sh", "set -o pipefail; set -eo posix"),
            ["1:26-1:31"]
        );
        assert_eq!(places(3041, "sh", "set -eu; set -eE -- -T"), ["1:14-1:17"]);
        assert_eq!(places(3042, "sh", "set --errexit; set -- a"), ["1:5-1:14"]);
        assert_eq!(places(3041, "dash", "set -E"), [""; 0]);
    }

    #[test]
    fn signals_have_plain_names() {
        assert_eq!(places(3047, "sh", "trap a ERR EXIT"), ["1:8-1:11"]);
        assert_eq!(places(3048, "dash", "trap a SIGINT INT"), ["1:8-1:14"]);
        assert_eq!(places(3049, "sh", "trap a int INT"), ["1:8-1:11"]);
        assert_eq!(places(3049, "dash", "trap a int"), [""; 0]);
    }

    #[test]
    fn commands_of_bash_are_named() {
        assert_eq!(
            places(3043, "sh", "f() { command local a; }; local b >c"),
            ["1:7-1:22", "1:27-1:37"]
        );
        assert_eq!(places(3043, "sh", "f() { local a=1 b=2; }"), ["1:7-1:18"]);
        assert_eq!(places(3043, "dash", "local b"), [""; 0]);
        assert_eq!(places(3039, "sh", "let a=1"), ["1:1-1:8"]);
        assert_eq!(places(3044, "sh", "declare a; builtin cd"), ["1:1-1:10"]);
        assert_eq!(places(3046, "dash", "source a; . a"), ["1:1-1:9"]);
        assert_eq!(places(3046, "busybox", "source a"), [""; 0]);
    }
}
