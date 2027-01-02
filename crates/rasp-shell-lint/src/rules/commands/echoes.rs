use crate::found::Found;
use crate::script::Script;

pub(super) fn gaps(script: &Script<'_>, found: &mut Found) {
    for call in script.own_calls() {
        let Some(name) = call.command().filter(|name| {
            call.at == 0
                && name
                    .literal
                    .as_deref()
                    .is_some_and(|name| name.rsplit('/').next() == Some("echo"))
        }) else {
            continue;
        };
        let loses_space = call.args().windows(2).any(|pair| {
            let [one, two] = pair else {
                return false;
            };
            script
                .text
                .get(script.span(one.id).1..script.span(two.id).0)
                .is_some_and(|gap| {
                    gap.chars().all(|letter| letter == ' ' || letter == '\t')
                        && (gap.len() > 3 || gap.contains('\t'))
                })
        });
        if loses_space {
            found.add(
                2291,
                (script.span(name.id).0, script.span(call.id).1),
                "echo prints one space between two words, however many stand here: quote the text to keep them",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_wide_gap_is_printed_as_one_space() {
        assert_eq!(
            places(2291, "bash", "echo a    $b; echo 'a'\tb\necho -n    a"),
            ["1:1-1:13", "1:15-1:25", "2:1-2:13"]
        );
        for text in [
            "echo    a b",
            "echo a   b",
            "echo \"a    b\"",
            "echo a \\\n    b",
            "echo a    >b",
            "printf a    b",
        ] {
            assert_eq!(places(2291, "bash", text), [""; 0], "{text}");
        }
    }
}
