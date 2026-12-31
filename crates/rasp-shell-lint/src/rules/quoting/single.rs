use rasp_shell::ast::WordPart;

use crate::commands::{Arg, Call};
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node};
use crate::words;

const PROMPTS: &[&str] = &["PS1", "PS2", "PS3", "PS4", "PROMPT_COMMAND"];

const SHELLS: &[&str] = &["sh", "bash", "dash", "ksh", "zsh"];

const READS_DOLLARS: &[&str] = &[
    "alias",
    "awk",
    "bash",
    "docker",
    "doas",
    "dpkg-query",
    "eval",
    "gawk",
    "jq",
    "ksh",
    "let",
    "mawk",
    "nawk",
    "oc",
    "perl",
    "podman",
    "rename",
    "rg",
    "sh",
    "ssh",
    "sudo",
    "trap",
    "unset",
    "xprop",
    "yq",
    "zsh",
];

pub(super) fn expansions(script: &Script<'_>, found: &mut Found) {
    for (id, part) in script.parts() {
        if let WordPart::Single(quoted) = part
            && !quoted.dollar
            && looks_expanded(&quoted.value)
            && !is_wanted(script, id, &quoted.value)
        {
            found.add(
                2016,
                script.span(id),
                "nothing is expanded in single quotes: use double quotes if the value is wanted",
            );
        }
    }
}

fn looks_expanded(text: &str) -> bool {
    let has_dollar = text.match_indices('$').any(|(at, _)| {
        text.get(at + 1..)
            .and_then(|rest| rest.chars().next())
            .is_some_and(|next| next.is_ascii_alphanumeric() || matches!(next, '_' | '{' | '('))
    });
    let mut quotes = text.match_indices('`').map(|(at, _)| at);
    let has_command = matches!((quotes.next(), quotes.next_back()), (Some(start), Some(end)) if text.get(start..end).is_some_and(|inside| inside.contains(|letter| letter != '`')));
    has_dollar || has_command
}

fn is_wanted(script: &Script<'_>, id: Id, text: &str) -> bool {
    for id in script.tree.ancestors(id) {
        match script.tree.node(id) {
            Some(Node::Assign(assign)) => {
                return assign.index.is_none()
                    && words::assign_name(assign).is_some_and(|name| PROMPTS.contains(&name));
            }
            Some(Node::Redirect(_)) => {
                return script
                    .tree
                    .parent(id)
                    .and_then(|stmt| script.call_of(stmt))
                    .is_some_and(|call| call.is(SHELLS));
            }
            Some(Node::Command(_)) => {
                return script.call(id).is_some_and(|call| reads(call, text));
            }
            _ => {}
        }
    }
    false
}

fn reads(call: &Call<'_>, text: &str) -> bool {
    let named = |at: usize| {
        call.words
            .get(at)
            .and_then(|arg| arg.literal.as_deref())
            .map(|name| name.rsplit('/').next().unwrap_or(name))
    };
    let runs = |at: usize| named(at).is_some_and(|name| READS_DOLLARS.contains(&name));
    match named(call.at) {
        Some("run") => {
            runs(call.at + 1)
                || is_given_to_shell(call)
                || is_sed(named(call.at + 1), text)
        }
        Some("git") => named(call.at + 1) == Some("filter-branch"),
        Some("find") => runs_after_exec(call, text) || is_given_to_shell(call),
        Some("xargs") => is_given_to_shell(call),
        Some("[" | "test") => call
            .words
            .windows(2)
            .any(|pair| matches!(pair, [option, name] if option.is("-v") && name.is(text))),
        name => {
            runs(call.at)
                || is_sed(name, text)
                || name.is_some_and(|name| name.ends_with("awk"))
                || is_given_to_shell(call)
        }
    }
}

fn runs_after_exec(call: &Call<'_>, text: &str) -> bool {
    call.words.windows(2).any(|pair| {
        matches!(pair, [option, name] if ["-exec", "-execdir", "-ok"].iter().any(|exec| option.is(exec))
            && (is_one_of(name, READS_DOLLARS) || is_sed(name.literal.as_deref(), text)))
    })
}

fn is_given_to_shell(call: &Call<'_>) -> bool {
    call.words.windows(2).any(|pair| {
        matches!(pair, [shell, option] if is_script_option(option)
            && is_one_of(shell, SHELLS))
    })
}

fn is_script_option(arg: &Arg<'_>) -> bool {
    arg.literal
        .as_deref()
        .is_some_and(|text| text.starts_with('-') && !text.starts_with("--") && text.ends_with('c'))
}

fn is_one_of(arg: &Arg<'_>, names: &[&str]) -> bool {
    arg.literal
        .as_deref()
        .and_then(|name| name.rsplit('/').next())
        .is_some_and(|name| names.contains(&name))
}

fn is_sed(name: Option<&str>, text: &str) -> bool {
    name == Some("sed") && {
        let kept: String = text
            .split('$')
            .enumerate()
            .map(|(at, piece)| {
                if at == 0 || starts_edit(piece) {
                    piece.to_owned()
                } else {
                    format!("${piece}")
                }
            })
            .collect();
        !looks_expanded(&kept)
    }
}

fn starts_edit(text: &str) -> bool {
    let text = text.strip_prefix('{').unwrap_or(text);
    let mut letters = text.chars();
    letters
        .next()
        .is_some_and(|first| !first.is_alphanumeric() && !matches!(first, '_' | '(' | '\\') || "acdgGilpsxy".contains(first))
        && !letters.next().is_some_and(|next| next.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn single_quotes_keep_a_dollar() {
        assert_eq!(places(2016, "bash", "echo '$a' 'a$' '$?'"), ["1:6-1:10"]);
        assert_eq!(places(2016, "bash", "x='`a`' PS1='$b'"), ["1:3-1:8"]);
        assert_eq!(
            places(2016, "bash", "sed 's/a$/$b/' '$!d' '${p}' 's/[$(]/a/'"),
            ["1:5-1:15", "1:29-1:40"]
        );
    }

    #[test]
    fn some_commands_read_the_dollar_themselves() {
        for text in [
            "awk '{print $1}' b",
            "sudo sh -c 'echo $a'",
            "run jq '$a'",
            "find . -exec sh -c '$1' \\;",
            "find . -exec awk '$1' {} \\;",
            "xargs sh -c '$1'",
            "trap 'rm $a' EXIT",
            "git filter-branch '$a'",
        ] {
            assert_eq!(places(2016, "bash", text), [""; 0], "{text}");
        }
    }
}
