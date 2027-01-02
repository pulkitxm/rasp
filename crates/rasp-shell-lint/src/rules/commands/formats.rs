use rasp_shell::ast::WordPart;

use super::direct;
use crate::commands::Arg;
use crate::found::Found;
use crate::script::Script;
use crate::words;

pub(super) fn printf(script: &Script<'_>, found: &mut Found) {
    for call in direct(script, &["printf"]) {
        let args = match call.args() {
            [option, _, args @ ..] if option.is("-v") => args,
            args => args,
        };
        let args = match args {
            [option, args @ ..] if option.is("--") => args,
            args => args,
        };
        let Some((format, values)) = args.split_first() else {
            continue;
        };
        if let Some(text) = format.literal.as_deref() {
            counted(script, found, (format, text), values);
            continue;
        }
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

fn counted(
    script: &Script<'_>,
    found: &mut Found,
    (format, text): (&Arg<'_>, &str),
    values: &[Arg<'_>],
) {
    let Some(places) = places(text) else {
        return;
    };
    let is_open = values.iter().filter_map(|value| value.word).any(|word| {
        words::is_glob(word)
            || words::with_holes(word, '\0').contains('{')
            || word
                .parts
                .iter()
                .any(|part| matches!(part, WordPart::Param(_)) || expands_to_many(part))
    });
    if places == 0 && !values.is_empty() {
        found.add(
            2182,
            script.span(format.id),
            "this format has no place for the values behind it, %s makes one",
        );
    }
    if places > 0 && !is_open && (values.is_empty() || !values.len().is_multiple_of(places)) {
        found.add(
            2183,
            script.span(format.id),
            format!(
                "this format has {places} places for values, but {} follow",
                values.len()
            ),
        );
    }
}

fn expands_to_many(part: &WordPart) -> bool {
    match part {
        WordPart::Double(quoted) => quoted.parts.iter().any(expands_to_many),
        WordPart::Param(param) => words::is_every_element(param),
        _ => false,
    }
}

fn places(format: &str) -> Option<usize> {
    let mut count = 0;
    let mut rest = format;
    while let Some((_, after)) = rest.split_once('%') {
        if let Some(after) = after.strip_prefix('%') {
            rest = after;
            continue;
        }
        let options = after.trim_start_matches(|letter: char| {
            letter.is_ascii_digit() || "-+ #0.*'".contains(letter)
        });
        let length = after.len() - options.len();
        count += after.get(..length)?.matches('*').count();
        let options = match options.strip_prefix('(') {
            Some(named) => {
                named
                    .split_once(')')
                    .filter(|(_, kind)| !kind.starts_with('T'))?
                    .1
            }
            None => options.trim_start_matches(['h', 'l', 'L', 'j', 'z', 't']),
        };
        let mut letters = options.chars();
        if !letters.next()?.is_ascii_alphabetic() {
            return None;
        }
        count += 1;
        rest = letters.as_str();
    }
    Some(count)
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_value_is_not_a_format() {
        assert_eq!(
            places(
                2059,
                "bash",
                "printf \"a $b\\n\"; printf -v x \"$y\"; printf -- $z"
            ),
            ["1:8-1:16", "1:30-1:34", "1:46-1:48"]
        );
        assert_eq!(
            places(
                2059,
                "bash",
                "printf '%s' \"$a\"; printf \"%${b}s\" c; command printf $a"
            ),
            [""; 0]
        );
    }

    #[test]
    fn every_place_in_a_format_gets_a_value() {
        assert_eq!(
            places(
                2183,
                "bash",
                "printf 'a %s\\n'; printf '%s %d' b; printf '%*s' 5"
            ),
            ["1:8-1:16", "1:25-1:32", "1:43-1:48"]
        );
        assert_eq!(
            places(2183, "bash", "printf '%s %s' a b c; printf '%s %s' $(a)"),
            ["1:8-1:15", "1:30-1:37"]
        );
        for text in [
            "printf '%s %s' $a",
            "printf '%s %s' \"$@\"",
            "printf '%s' a b c",
            "printf '%s %s' {a,b}",
            "command printf '%s'",
            "printf '100%%'",
        ] {
            assert_eq!(places(2183, "bash", text), [""; 0], "{text}");
        }
    }
}
