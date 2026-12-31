use rasp_shell::ast::{SubstForm, WordPart};

use crate::found::{Edit, Found};
use crate::script::Script;
use crate::tree::{Id, Node, Role};

pub(super) fn old(script: &Script<'_>, found: &mut Found) {
    for (id, part) in script.parts() {
        if let WordPart::Cmd(subst) = part
            && subst.form == SubstForm::Backquotes
            && !subst.stmts.is_empty()
        {
            found.fixed(
                2006,
                script.span(id),
                "write $(...) in place of backquotes",
                modern(script, id).unwrap_or_default(),
            );
        }
    }
}

fn modern(script: &Script<'_>, id: Id) -> Option<Vec<Edit>> {
    let (start, end) = script.span(id);
    let inside = script.text.get(start + 1..end.checked_sub(1)?)?;
    let last_line = inside.rsplit('\n').next().unwrap_or(inside);
    let is_nested = script
        .tree
        .ancestors(id)
        .any(|id| matches!(script.tree.node(id), Some(Node::Part(part)) if is_backquoted(part)));
    let ends_in_comment = last_line.starts_with('#') || last_line.contains([' ', '\t', ';']) && has_comment(last_line);
    if is_nested || inside.contains("\\`") || ends_in_comment {
        return None;
    }
    let in_quotes = script
        .tree
        .with_ancestors(id)
        .take_while(|id| !matches!(script.tree.node(*id), Some(Node::Stmt(_))))
        .any(|id| script.tree.role(id) == Role::Quoted);
    let mut edits = vec![Edit::replace((start, start + 1), "$(")];
    let mut letters = inside.char_indices().peekable();
    while let Some((at, letter)) = letters.next() {
        if letter != '\\' {
            continue;
        }
        let Some((_, next)) = letters.next() else {
            break;
        };
        if matches!(next, '$' | '\\') || (next == '"' && in_quotes) {
            edits.push(Edit::replace((start + 1 + at, start + 2 + at), ""));
        }
    }
    edits.push(Edit::replace((end - 1, end), ")"));
    Some(edits)
}

fn is_backquoted(part: &WordPart) -> bool {
    matches!(part, WordPart::Cmd(subst) if subst.form == SubstForm::Backquotes)
}

fn has_comment(line: &str) -> bool {
    [" #", "\t#", ";#"].iter().any(|start| line.contains(start))
}

#[cfg(test)]
mod tests {
    use crate::testing::{fixed, places};

    #[test]
    fn backquotes_become_parentheses() {
        assert_eq!(places(2006, "bash", "x=`a` y=$(b) `# c`"), ["1:3-1:6"]);
        for (text, clean) in [
            ("x=\"`a b`\"", "x=\"$(a b)\""),
            ("x=`a '\\.' \\$b \\\\n`", "x=$(a '\\.' $b \\n)"),
            ("x=\"`a \\\"b\\\"`\"", "x=\"$(a \"b\")\""),
            ("x=`a \\\"b`", "x=$(a \\\"b)"),
            ("x=`a # b`", "x=`a # b`"),
            ("x=`a # b\n`", "x=$(a # b\n)"),
            ("x=`a '#'`", "x=$(a '#')"),
            ("x=`a \\`b\\``", "x=`a \\`b\\``"),
        ] {
            assert_eq!(fixed(2006, "bash", text), clean);
        }
    }
}
