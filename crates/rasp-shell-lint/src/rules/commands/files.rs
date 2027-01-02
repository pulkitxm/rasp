use rasp_shell::ast::WordPart;

use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node};
use crate::words;

pub(super) fn arguments(script: &Script<'_>, found: &mut Found) {
    for call in script.own_calls().filter(|call| call.at == 0) {
        let Some(name) = call.command() else {
            continue;
        };
        let parsed = call.parsed();
        match call.name.rsplit('/').next().unwrap_or_default() {
            "find" => {
                let start = call.args().iter().find(|arg| {
                    !arg.starts_with("-O")
                        && !arg.literal.as_deref().is_some_and(|text| {
                            matches!(text.as_bytes(), [b'-', letter] if letter.is_ascii_alphabetic())
                        })
                });
                if start.is_none_or(|arg| arg.starts_with("-") && !arg.starts_with("--")) {
                    found.add(
                        2185,
                        script.span(name.id),
                        "find without a folder to start from works only in some systems, name it: find .",
                    );
                }
            }
            program @ ("ln" | "cp" | "mv") => {
                if let ([only], false) = (parsed.operands.as_slice(), parsed.has(&["t"]))
                    && only.word.is_some_and(|word| {
                        !words::is_glob(word) && !words::with_holes(word, '\0').contains('{')
                    })
                    && !only.is_split()
                    && !names_every_argument(script, only.id)
                {
                    let (code, message) = match program {
                        "ln" => (
                            2226,
                            "ln gets one name here, name the place for the link as well",
                        ),
                        "cp" => (
                            2225,
                            "cp gets one name here, name the place for the copy as well",
                        ),
                        _ => (2224, "mv gets one name here, name the new place as well"),
                    };
                    found.add(code, whole_call(script, call.id), message);
                }
            }
            "chmod" => {
                if let Some(flag) = call.args().first().filter(|arg| arg.is("-r")) {
                    found.add(
                        2253,
                        script.span(flag.id),
                        "chmod -r takes away the right to read, -R changes everything below a folder",
                    );
                }
            }
            "mkdir" => {
                let mode = parsed.flag(&["m", "mode"]);
                if parsed.has(&["p", "parents"])
                    && let Some(mode) = mode
                    && parsed.operands.iter().any(|folder| {
                        folder.word.is_some_and(|word| {
                            words::with_holes(word, '\0')
                                .trim_start_matches("../")
                                .trim_start_matches("./")
                                .contains('/')
                                || folder.literal.is_none()
                        })
                    })
                {
                    found.add(
                        2174,
                        script.span(mode.arg.id),
                        "with -p the mode counts only for the last folder, not for the ones above it",
                    );
                }
            }
            _ => {}
        }
    }
}

fn names_every_argument(script: &Script<'_>, word: Id) -> bool {
    script.tree.inside(word).any(|id| {
        matches!(script.tree.node(id), Some(Node::Part(WordPart::Param(param))) if words::is_every_element(param))
    })
}

fn whole_call(script: &Script<'_>, id: Id) -> (usize, usize) {
    script
        .tree
        .parent(id)
        .map_or_else(|| script.span(id), |stmt| super::whole_stmt(script, stmt))
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn programs_need_all_their_names() {
        assert_eq!(
            places(
                2185,
                "bash",
                "find -name a; find . -name a; find $a -name b"
            ),
            ["1:1-1:5"]
        );
        assert_eq!(
            places(2185, "bash", "find; find ! -a; sudo find"),
            ["1:1-1:5"]
        );
        assert_eq!(places(2226, "bash", "ln -s a; ln -s a b"), ["1:1-1:8"]);
        assert_eq!(
            places(2224, "bash", "mv -f a; mv a b; mv -t a b"),
            ["1:1-1:8"]
        );
        assert_eq!(
            places(2225, "bash", "cp a; cp $a; cp a*; cp --help; cp \"$@\""),
            ["1:1-1:5"]
        );
        assert_eq!(places(2253, "bash", "chmod -r a; chmod -R a"), ["1:7-1:9"]);
        assert_eq!(
            places(2174, "bash", "mkdir -p -m 700 a/b; mkdir -p -m 700 ../a"),
            ["1:10-1:12"]
        );
    }
}
