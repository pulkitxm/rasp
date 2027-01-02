use rasp_shell::Token;

use super::whole_stmt;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Place, Role};

pub(super) fn repeated(script: &Script<'_>, found: &mut Found) {
    let mut run: Vec<Id> = Vec::new();
    let mut before = None;
    for parent in script.tree.ids() {
        for child in script.tree.children(parent) {
            let Role::Stmt(place) = script.tree.role(child) else {
                continue;
            };
            let target = Some(place)
                .filter(|place| !matches!(place, Place::CaseBody | Place::ProcessSubst))
                .and_then(|_| appends_to(script, child))
                .map(|(stage, target)| (stage, (parent, place, target)));
            let Some((stage, key)) = target else {
                report(script, found, &mut run);
                before = None;
                continue;
            };
            if before != Some(key) {
                report(script, found, &mut run);
                before = Some(key);
            }
            run.push(stage);
        }
    }
    report(script, found, &mut run);
}

fn report(script: &Script<'_>, found: &mut Found, run: &mut Vec<Id>) {
    if let [first, _, _, ..] = run.as_slice() {
        found.add(
            2129,
            whole_stmt(script, *first),
            "this file is opened again for each command, { ...; } >> file opens it once",
        );
    }
    run.clear();
}

fn appends_to<'a>(script: &Script<'a>, stmt: Id) -> Option<(Id, &'a str)> {
    let Some(Node::Stmt(node)) = script.tree.node(stmt) else {
        return None;
    };
    if node.background || node.negated {
        return None;
    }
    let last = script.pipeline(stmt).last().copied()?;
    let redirect = script.tree.children(last).find(|child| {
        matches!(script.tree.node(*child), Some(Node::Redirect(redirect))
            if matches!(redirect.op, Token::AppOut | Token::AppAll))
    })?;
    let target = script.tree.children(redirect).next()?;
    Some((last, script.source(target)))
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_file_is_opened_once_for_many_commands() {
        for (text, place) in [
            ("a >> f; b >> f; c >> f; d >> f", "1:1-1:7"),
            ("a > f; b | c >> f 2>&1; d >> f; e >> f", "1:12-1:23"),
            (
                "if a; then b >> \"$x\"; c >> \"$x\"; d >> \"$x\"; fi",
                "1:12-1:21",
            ),
        ] {
            assert_eq!(places(2129, "bash", text), [place], "{text}");
        }
        for text in [
            "a >> f; b >> f",
            "a > f; b > f; c > f",
            "a >> f; b; c >> f; d >> f",
            "a >> f && b >> f && c >> f",
            "a >> f; b >> \"f\"; c >> f",
            "case x in x) a >> f; b >> f; c >> f;; esac",
        ] {
            assert_eq!(places(2129, "bash", text), [""; 0], "{text}");
        }
    }
}
