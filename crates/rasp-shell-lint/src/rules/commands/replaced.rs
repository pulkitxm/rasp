use rasp_shell::ast::WordPart;

use crate::commands::{Arg, Call};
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
        if let Some(name) = call.command() {
            operands(script, call, name, found);
        }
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

fn operands(script: &Script<'_>, call: &Call<'_>, name: &Arg<'_>, found: &mut Found) {
    let args = call.args();
    let is_one = |arg: &Arg<'_>| {
        arg.word.is_some_and(|word| {
            !words::is_glob(word)
                && !word
                    .parts
                    .iter()
                    .any(|part| matches!(part, WordPart::Param(_) | WordPart::Cmd(_)))
        })
    };
    let missing = match args {
        [only] if is_one(only) => Some(script.span(only.id)),
        [one, two] if is_one(one) && is_one(two) => {
            Some((script.span(name.id).0, script.span(call.id).1))
        }
        _ => None,
    };
    let works_on_text = args.len() > 1
        && args.first().is_some_and(|first| {
            ["length", "substr", "index", "match"]
                .iter()
                .any(|word| first.is(word))
        });
    if let Some(first) = args.first().filter(|_| works_on_text) {
        found.add(
            2308,
            script.span(first.id),
            "not every expr knows this word, the shell has its own forms for it, as in ${#a} and ${a:1:2}",
        );
    } else if let Some(span) = missing {
        found.add(
            2307,
            span,
            "expr needs each number and each operator as a word of its own, with spaces between them",
        );
    }
    for (at, arg) in args.iter().enumerate().skip(1) {
        if script.source(arg.id) == "*" && at + 1 < args.len() {
            found.add(
                if args.len() == 3 { 2304 } else { 2306 },
                script.span(arg.id),
                "the shell replaces this * with names of files, write \\* to multiply",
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
    fn expr_needs_separate_words() {
        assert_eq!(
            places(2307, "bash", "expr 1+2; expr \"$a\" b; expr $a; expr 1 + 2"),
            ["1:6-1:9", "1:11-1:22"]
        );
        assert_eq!(
            places(2308, "bash", "expr length a; expr \"$a\" length b"),
            ["1:6-1:12"]
        );
        assert_eq!(
            places(2304, "bash", "expr 1 * 2; expr 1 \\* 2"),
            ["1:8-1:9"]
        );
        assert_eq!(places(2306, "bash", "expr 1 + 2 * 3"), ["1:12-1:13"]);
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
