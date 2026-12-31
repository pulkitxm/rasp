use rasp_shell::ast::WordPart;

use crate::found::Found;
use crate::script::Script;
use crate::tree::{Node, Role};

pub(super) fn carriage_returns(script: &Script<'_>, found: &mut Found) {
    if !script.text.contains('\r') {
        return;
    }
    let tree = &script.tree;
    let texts: Vec<(usize, usize)> = tree
        .ids()
        .filter(|id| {
            tree.role(*id) == Role::Heredoc
                || matches!(
                    tree.node(*id),
                    Some(Node::Part(WordPart::Single(_) | WordPart::Double(_)))
                )
        })
        .map(|id| {
            let (start, end) = script.span(id);
            let rest = script.text.get(end..).unwrap_or_default();
            let last_line = rest.find('\n').unwrap_or(rest.len());
            let is_heredoc = tree.role(id) == Role::Heredoc;
            (start, end + if is_heredoc { last_line } else { 0 })
        })
        .collect();
    for (at, _) in script.text.match_indices('\r') {
        let is_escaped = script
            .text
            .get(..at)
            .is_some_and(|before| before.ends_with('\\'));
        let is_text = texts.iter().any(|(start, end)| *start <= at && at < *end);
        if !is_escaped && !is_text {
            found.add(
                1017,
                (at, at),
                "this carriage return is read as part of the script, save the file with \\n line ends",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_bats_test_with_carriage_returns_is_not_read() {
        let text = "@test \"a\" {\r\n  b\r\n}\r\n";
        assert_eq!(places(1017, "bash", text), ["1:12-1:12"]);
        assert_eq!(places(1072, "bash", text), ["1:13-1:13"]);
        assert_eq!(places(1073, "bash", text), ["1:11-1:11"]);
    }

    #[test]
    fn a_carriage_return_outside_of_text_is_reported() {
        assert_eq!(
            places(1017, "bash", "if a; then\r\nb\r\nfi\r"),
            ["1:11-1:11", "2:2-2:2", "3:3-3:3"]
        );
        assert_eq!(places(1017, "bash", "# a\r\nb \\\r\nc"), ["1:4-1:4"]);
        assert_eq!(places(1017, "bash", "a \"b\r\nc\r\n\"\r"), ["3:2-3:2"]);
        assert_eq!(places(1017, "bash", "a <<X\r\nb\r\nX\r\n"), ["1:6-1:6"]);
    }
}
