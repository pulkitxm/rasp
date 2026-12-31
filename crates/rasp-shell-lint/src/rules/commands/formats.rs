use crate::commands::Arg;
use crate::found::Found;
use crate::script::Script;
use crate::words;

pub(super) fn printf(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["printf"]).filter(|call| call.at == 0) {
        let format: Option<&Arg<'_>> = match call.args() {
            [option, _, format, ..] if option.is("-v") => Some(format),
            [option, format, ..] if option.is("--") => Some(format),
            [format, ..] => Some(format),
            [] => None,
        };
        let Some(format) = format.filter(|format| format.literal.is_none()) else {
            continue;
        };
        if format
            .word
            .is_some_and(|word| !words::with_holes(word, '\0').contains('%'))
        {
            found.add(
                2059,
                script.span(format.id),
                "printf reads % and \\ in this value as part of its format, '%s' prints it as it is",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_value_is_not_a_format() {
        assert_eq!(
            places(2059, "bash", "printf \"a $b\\n\"; printf -v x \"$y\"; printf -- $z"),
            ["1:8-1:16", "1:30-1:34", "1:46-1:48"]
        );
        assert_eq!(
            places(2059, "bash", "printf '%s' \"$a\"; printf \"%${b}s\" c; command printf $a"),
            [""; 0]
        );
    }
}
