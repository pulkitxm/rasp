use rasp_shell::ast::WordPart;
use rasp_shell::{Lang, ParseError, ast::File};

use crate::found::Found;
use crate::tree::{Node, Role, Tree, offset};
use crate::{Source, sources};

const LOOK_LIKE_SPACES: [char; 11] = [
    '\u{a0}', '\u{2002}', '\u{2003}', '\u{2004}', '\u{2005}', '\u{2006}', '\u{2007}', '\u{2008}',
    '\u{2009}', '\u{200b}', '\u{202f}',
];

pub(crate) struct Plain {
    pub(crate) text: String,
    pub(crate) blanks: Vec<(usize, usize)>,
}

pub(crate) fn plain(text: &str) -> Option<Plain> {
    if text.is_ascii() {
        return None;
    }
    let mut blanks: Vec<(usize, usize)> = text
        .match_indices(LOOK_LIKE_SPACES)
        .map(|(start, blank)| (start, start + blank.len()))
        .collect();
    if blanks.is_empty() {
        return None;
    }
    let all = with_spaces(text, &blanks);
    let kept = rasp_shell::read(&all, Lang::Bats, |parsed| kept_as_text(&all, parsed)).ok()?;
    blanks.retain(|(start, _)| {
        let next = kept.partition_point(|(first, _)| first <= start);
        let before = next.checked_sub(1).and_then(|at| kept.get(at));
        before.is_none_or(|(_, end)| end <= start)
    });
    (!blanks.is_empty()).then(|| Plain {
        text: with_spaces(text, &blanks),
        blanks,
    })
}

fn with_spaces(text: &str, blanks: &[(usize, usize)]) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut from = 0;
    for (start, end) in blanks {
        plain.push_str(text.get(from..*start).unwrap_or_default());
        plain.extend(std::iter::repeat_n(' ', end - start));
        from = *end;
    }
    plain.push_str(text.get(from..).unwrap_or_default());
    plain
}

fn kept_as_text(text: &str, parsed: Result<File, ParseError>) -> Vec<(usize, usize)> {
    let file = match parsed {
        Ok(file) => file,
        Err(error) if error.is_too_deep() => return vec![(0, text.len())],
        Err(_) => {
            sources::parse(text).unwrap_or_else(|_| rasp_shell::read_loosely(text, Lang::Bats).file)
        }
    };
    let tree = Tree::new([&file]);
    let comments = file.comments.iter();
    let mut kept: Vec<(usize, usize)> = comments
        .map(|(start, end)| (offset(*start), offset(*end)))
        .chain(tree.ids().filter_map(|id| {
            let is_text = matches!(
                tree.node(id),
                Some(Node::Part(WordPart::Lit(_) | WordPart::Single(_)))
            );
            let is_inside = matches!(
                tree.role(id),
                Role::Heredoc | Role::Index | Role::ParamWord(_)
            );
            (is_text || is_inside).then(|| tree.span(id))
        }))
        .collect();
    kept.sort_unstable();
    let mut joined: Vec<(usize, usize)> = Vec::with_capacity(kept.len());
    for (start, end) in kept {
        match joined.last_mut() {
            Some((_, last)) if start <= *last => *last = end.max(*last),
            _ => joined.push((start, end)),
        }
    }
    joined
}

pub(crate) fn named(source: &Source<'_>, found: &mut Found) {
    let end = source.stop.map_or(source.text.len(), |stop| stop.at);
    for (start, _) in source.blanks.iter().filter(|(start, _)| *start < end) {
        found.add(
            1018,
            (*start, *start),
            "this looks like a space and is another character, delete it and type a space",
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_character_that_looks_like_a_space_is_named_and_read_as_one() {
        for text in [
            "if\u{a0}a; then b; fi",
            "for\u{2007}a in b; do c \"$a\"; done",
            "[ a\u{200b}= \"$b\" ]",
            "{\u{a0}a; }",
        ] {
            assert_eq!(places(1018, "bash", text).len(), 1, "{text}");
            assert_eq!(places(1073, "bash", text), [""; 0], "{text}");
        }
        for text in [
            "a \"\u{a0}\" '\u{a0}'",
            "a # \u{a0}",
            "a <<E\n\u{a0}\nE",
            "a \"${b:-\u{a0}c}\"",
            "a\u{3000}b",
        ] {
            assert_eq!(places(1018, "bash", text), [""; 0], "{text}");
        }
    }
}
