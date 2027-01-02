use std::collections::BTreeMap;

use rasp_shell::ast::{Word, WordPart};

use crate::events::{Action, Event, Value};
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Node, Role, offset};
use crate::words;

type Span = (usize, usize);

pub(super) fn home(script: &Script<'_>, found: &mut Found) {
    for (id, word) in script.words() {
        if matches!(
            script.tree.role(id),
            Role::Heredoc | Role::Arithm | Role::Name
        ) {
            continue;
        }
        let span = match word.parts.first() {
            Some(WordPart::Single(quoted)) if !quoted.dollar && quoted.value.starts_with("~/") => {
                (offset(quoted.left), offset(quoted.right) + 1)
            }
            Some(WordPart::Double(quoted)) => match quoted.parts.first() {
                Some(WordPart::Lit(lit)) if lit.value.starts_with("~/") => {
                    (offset(lit.pos), offset(lit.end))
                }
                _ => continue,
            },
            _ => continue,
        };
        found.add(
            2088,
            span,
            "a ~ in quotes is plain text: put ~/ outside the quotes, or use $HOME",
        );
    }
}

pub(super) fn quotes(script: &Script<'_>, found: &mut Found) {
    let mut origins: BTreeMap<&str, Span> = BTreeMap::new();
    let mut told = Vec::new();
    for event in &script.events().all {
        let name = event.name.as_ref();
        match event.action {
            Action::Write { value, .. } if is_assigned(script, event) => {
                match origin(script, value, &origins) {
                    Some(span) => _ = origins.insert(name, span),
                    None => _ = origins.remove(name),
                }
            }
            Action::Read => {
                let Some(origin) = origins.get(name) else {
                    continue;
                };
                if script.tree.file_of(event.id) > 0 || !takes_quotes_literally(script, event) {
                    continue;
                }
                if !told.contains(origin) {
                    told.push(*origin);
                    found.add(
                        2089,
                        *origin,
                        "these quotes or backslashes stay in the value as text: use an array",
                    );
                }
                found.add(
                    2090,
                    script.span(event.id),
                    "the quotes or backslashes in this value are used as text",
                );
            }
            _ => {}
        }
    }
}

fn is_assigned(script: &Script<'_>, event: &Event<'_>) -> bool {
    matches!(
        event.action,
        Action::Write {
            value: Value::Items(_),
            ..
        }
    ) || matches!(script.tree.node(event.id), Some(Node::Assign(_)))
}

fn origin(script: &Script<'_>, value: Value, origins: &BTreeMap<&str, Span>) -> Option<Span> {
    let (Value::Word(id) | Value::Items(id)) = value else {
        return None;
    };
    if script.tree.file_of(id) > 0 {
        return None;
    }
    if let Some(word) = script.word_of(id) {
        return quoted_text(&word.parts, origins);
    }
    script
        .tree
        .children(id)
        .filter(|id| script.tree.role(*id) == Role::ForItem)
        .filter_map(|id| script.word_of(id))
        .find_map(|word| quoted_text(&word.parts, origins))
}

fn quoted_text(parts: &[WordPart], origins: &BTreeMap<&str, Span>) -> Option<Span> {
    parts.iter().find_map(|part| match part {
        WordPart::Lit(lit) => holds_quotes(&words::unescaped(&lit.value, true))
            .then(|| (offset(lit.pos), offset(lit.end))),
        WordPart::Single(quoted) if !quoted.dollar => {
            holds_quotes(&quoted.value).then(|| (offset(quoted.left), offset(quoted.right) + 1))
        }
        WordPart::Double(quoted) => quoted_text(&quoted.parts, origins),
        WordPart::Param(param) => origins.get(words::param_name(param)?).copied(),
        _ => None,
    })
}

fn holds_quotes(text: &str) -> bool {
    let opens =
        |before: Option<char>| before.is_none_or(|letter| letter.is_whitespace() || letter == '=');
    let closes = |after: Option<char>| after.is_none_or(char::is_whitespace);
    text.contains('"')
        || text.contains("\\ ")
        || text.match_indices('\'').any(|(at, quote)| {
            opens(text.get(..at).and_then(|text| text.chars().next_back()))
                || closes(
                    text.get(at + quote.len()..)
                        .and_then(|text| text.chars().next()),
                )
        })
}

fn takes_quotes_literally(script: &Script<'_>, event: &Event<'_>) -> bool {
    if !script.is_split(event.id) {
        return false;
    }
    let Some(word) = script.enclosing_word(event.id) else {
        return false;
    };
    match script.tree.role(word) {
        Role::Arg(_) => script
            .tree
            .parent(word)
            .and_then(|command| script.call(command))
            .is_some_and(|call| !call.is(&["eval"])),
        Role::Target => true,
        _ => false,
    }
}

pub(super) fn keys(script: &Script<'_>, found: &mut Found) {
    let tables: Vec<&str> = script
        .events()
        .all
        .iter()
        .filter(|event| event.attributes.table)
        .map(|event| event.name.as_ref())
        .collect();
    for (id, assign) in script.assigns() {
        if !words::assign_name(assign).is_some_and(|name| tables.contains(&name)) {
            continue;
        }
        for elem in script.tree.inside(id) {
            let Some(Node::Elem(node)) = script.tree.node(elem) else {
                continue;
            };
            if node.index.is_some() {
                continue;
            }
            let word = script
                .tree
                .children(elem)
                .find(|id| script.tree.role(*id) == Role::Value);
            if let Some(word) = word.filter(|id| !script.word_of(*id).is_some_and(joins_equals)) {
                found.add(
                    2190,
                    script.span(word),
                    "this array has named keys, and this element has none: write [key]=value",
                );
            }
        }
    }
}

fn joins_equals(word: &Word) -> bool {
    word.parts
        .iter()
        .skip(1)
        .any(|part| matches!(part, WordPart::Lit(lit) if lit.value.starts_with('=')))
}

pub(super) fn commas(script: &Script<'_>, found: &mut Found) {
    for id in script.tree.ids() {
        let Some(Node::Array(_)) = script.tree.node(id) else {
            continue;
        };
        let has_comma = script
            .tree
            .children(id)
            .flat_map(|elem| script.tree.children(elem))
            .filter(|word| script.tree.role(*word) == Role::Value)
            .filter_map(|word| script.word_of(word))
            .any(is_joined_by_comma);
        if has_comma {
            found.add(
                2054,
                script.span(id),
                "a comma belongs to the element it touches: only spaces separate the elements of an array",
            );
        }
    }
}

fn is_joined_by_comma(word: &Word) -> bool {
    let mut depth = 0_i32;
    let mut is_inside = false;
    let is_outside = word.parts.iter().any(|part| {
        let WordPart::Lit(lit) = part else {
            return false;
        };
        let mut is_escaped = false;
        lit.value.chars().any(|letter| {
            match letter {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            let is_comma = letter == ',';
            let is_joined = is_comma && (is_escaped || depth <= 0);
            is_inside |= is_comma;
            is_escaped = letter == '\\' && !is_escaped;
            is_joined
        })
    });
    is_outside || is_inside && depth > 0
}

pub(super) fn separators(script: &Script<'_>, found: &mut Found) {
    for (id, assign) in script.assigns() {
        if words::assign_name(assign) != Some("IFS") {
            continue;
        }
        let Some(value) = script
            .tree
            .children(id)
            .find(|id| script.tree.role(*id) == Role::Value)
        else {
            continue;
        };
        let Some(word) = script.word_of(value) else {
            continue;
        };
        let is_escaped = words::literal(word).is_some() && has_backslash(word);
        if is_escaped {
            found.add(
                2141,
                script.span(value),
                "a backslash is one of the separators here, not an escape: write $'\\t' for a tab",
            );
        }
    }
}

fn has_backslash(word: &Word) -> bool {
    word.parts.iter().any(|part| match part {
        WordPart::Lit(lit) => {
            let mut letters = lit.value.chars();
            let mut is_kept = false;
            while let Some(letter) = letters.next() {
                is_kept |= letter == '\\'
                    && letters
                        .next()
                        .is_some_and(|next| next.is_ascii_alphanumeric() || next == '\\');
            }
            is_kept
        }
        WordPart::Single(quoted) if quoted.dollar => quoted.value.contains("\\\\"),
        WordPart::Single(quoted) => quoted.value.contains('\\'),
        WordPart::Double(quoted) => quoted
            .parts
            .iter()
            .any(|part| matches!(part, WordPart::Lit(lit) if lit.value.contains('\\'))),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_tilde_in_quotes_is_text() {
        assert_eq!(
            places(2088, "bash", "a \"~/b\" '~/c' ~/d \"~\" \"~/$e\""),
            ["1:4-1:7", "1:9-1:14", "1:24-1:26"]
        );
    }

    #[test]
    fn quotes_in_a_value_are_text() {
        let text = "x=\"a 'b c'\"; d $x \"$x\"; y=$x; e $y; x=f; g $x; eval $y";
        assert_eq!(places(2089, "bash", text), ["1:4-1:11"]);
        assert_eq!(places(2090, "bash", text), ["1:16-1:18", "1:33-1:35"]);
        assert_eq!(
            places(2090, "bash", "x=\"it's\"; a $x; x='\\n'; a $x"),
            [""; 0]
        );
    }

    #[test]
    fn a_table_needs_keys() {
        assert_eq!(
            places(2190, "bash", "declare -A a=([b]=c d); a=(e); f=(g)"),
            ["1:21-1:22", "1:28-1:29"]
        );
    }

    #[test]
    fn elements_have_no_commas() {
        assert_eq!(
            places(2054, "bash", "a=(b, c); a=({b,c}); a=(\"b,c\"); a=(b,c)"),
            ["1:3-1:9", "1:35-1:40"]
        );
    }

    #[test]
    fn a_separator_is_no_escape() {
        assert_eq!(
            places(2141, "bash", "IFS='\\t'; IFS=\\|; IFS=$'\\t'; IFS=,"),
            ["1:5-1:9"]
        );
    }
}
