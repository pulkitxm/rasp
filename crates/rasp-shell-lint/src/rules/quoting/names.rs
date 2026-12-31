use rasp_shell::ast::WordPart;

use crate::commands::Arg;
use crate::found::{Edit, Found};
use crate::script::Script;
use crate::words;

pub(super) fn commands(script: &Script<'_>, found: &mut Found) {
    for call in script.own_calls() {
        let Some(name) = call.words.first() else {
            continue;
        };
        let Some(word) = name.word else {
            continue;
        };
        let span = script.span(name.id);
        let raw = script.source(name.id);
        if words::is_glob(word) && !raw.starts_with(['[', '!']) {
            found.add(
                2211,
                span,
                "this pattern names the command: the first file it matches is run",
            );
        }
        if name.is("") {
            found.add(
                2286,
                span,
                "an empty word is no command: use true or : to do nothing",
            );
        } else if is_split_assignment(raw) {
            found.add(
                2276,
                span,
                "this is run as a command, because the part before = is no valid variable name",
            );
        } else if ends_like_text(name) {
            found.add(
                2288,
                span,
                "this is run as a command, but its last character looks like text",
            );
        }
    }
}

fn is_split_assignment(raw: &str) -> bool {
    let Some((name, _)) = raw.split_once('=') else {
        return false;
    };
    let name = name.strip_suffix('+').unwrap_or(name);
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
    name.contains(|letter: char| !is_plain(letter))
        && !name.contains(['+', '`'])
        && !name.contains("$(")
        && !name.starts_with(['-', '!', '{', '['])
        && (!name.contains('$') || name.contains(['[', '"']))
}

fn ends_like_text(name: &Arg<'_>) -> bool {
    let Some(word) = name.word else {
        return false;
    };
    let last = match word.parts.last() {
        Some(WordPart::Lit(lit)) => lit.value.chars().last(),
        Some(WordPart::Single(quoted)) => quoted.value.chars().last(),
        Some(WordPart::Double(quoted)) => match quoted.parts.last() {
            Some(WordPart::Lit(lit)) => lit.value.chars().last(),
            _ => None,
        },
        _ => None,
    };
    matches!(last, Some('.' | ',' | '\'' | '"')) && !name.is(".")
}

pub(super) fn braces(script: &Script<'_>, found: &mut Found) {
    for (id, param) in script.params() {
        if !param.short
            || !script.source(id).starts_with('$')
            || !words::param_name(param).is_some_and(words::is_name)
        {
            continue;
        }
        let (start, end) = script.span(id);
        let name = script.source(id).trim_start_matches('$');
        found.fixed(
            2250,
            (start, end),
            format!("write ${{{name}}}: braces show where the name ends"),
            vec![Edit::replace((start, start + 1), "${"), Edit::insert(end, "}")],
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_command_has_a_usual_name() {
        assert_eq!(
            places(2211, "bash", "./*.sh a; [ b ]; c *; x=1 d?"),
            ["1:1-1:7", "1:27-1:29"]
        );
        assert_eq!(places(2286, "bash", "\"\"; a \"\"; '' b"), ["1:1-1:3", "1:11-1:13"]);
        assert_eq!(places(2276, "bash", "a-b=c; a=b; a@b=c d; --a=b"), ["1:1-1:6", "1:13-1:18"]);
        assert_eq!(places(2288, "bash", "\"a b.\"; . c; a d."), ["1:1-1:7"]);
    }
}
