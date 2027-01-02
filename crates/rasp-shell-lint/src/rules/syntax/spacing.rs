use rasp_shell::ast::WordPart;

use crate::found::Found;
use crate::script::Script;
use crate::tree::{Node, Role, offset};
use crate::words;

pub(super) fn after_equals(script: &Script<'_>, found: &mut Found) {
    for (id, assign) in script.assigns() {
        if assign.naked
            || assign.value.is_some()
            || assign.array.is_some()
            || script.tree.role(id) == Role::Elem
            || words::assign_name(assign) == Some("IFS")
        {
            continue;
        }
        let end = script.span(id).1;
        let rest = script.text.get(end..).unwrap_or_default();
        let next = next_on_line(rest);
        let goes_on = rest
            .get(next..)
            .and_then(|rest| rest.chars().next())
            .is_some_and(|letter| {
                !matches!(letter, '\n' | '\r' | ';' | '&' | '|' | '#' | ')' | '`')
            });
        if next > 0 && goes_on {
            found.add(
                1007,
                (end, end + next),
                "remove the space behind =, or write name='' to set an empty value",
            );
        }
    }
}

pub(super) fn doubled_equals(script: &Script<'_>, found: &mut Found) {
    for (id, assign) in script.assigns() {
        let (Some(name), Some(value)) = (&assign.name, &assign.value) else {
            continue;
        };
        let at = offset(value.pos());
        let is_doubled = script
            .text
            .get(at..)
            .is_some_and(|rest| rest.starts_with('='))
            && script.tree.role(id) == Role::Assign
            && script
                .text
                .get(..at)
                .is_some_and(|text| text.ends_with('='));
        if is_doubled && offset(name.end) < at {
            found.add(
                1097,
                (at, at),
                "the second = is part of the value here: write one =, or quote it",
            );
        }
    }
}

fn next_on_line(rest: &str) -> usize {
    let mut at = 0;
    loop {
        let left = rest.get(at..).unwrap_or_default();
        if left.starts_with([' ', '\t']) {
            at += 1;
        } else if left.starts_with("\\\n") {
            at += 2;
        } else {
            return at;
        }
    }
}

pub(super) fn before_equals(script: &Script<'_>, found: &mut Found) {
    for call in script
        .own_calls()
        .filter(|call| call.at == 0 && call.args().last().is_none_or(|last| !last.is("]")))
    {
        let Some(second) = call.args().first() else {
            continue;
        };
        let first_part = script.tree.children(second.id).next();
        let Some((id, Node::Part(WordPart::Lit(lit)))) =
            first_part.and_then(|id| Some((id, script.tree.node(id)?)))
        else {
            continue;
        };
        let signs = lit.value.len() - lit.value.trim_start_matches('=').len();
        if matches!(signs, 2 | 3) {
            found.add(
                2284,
                script.span(call.id),
                "== compares inside [ ] only, write name=value to assign",
            );
        } else if signs == 1 {
            found.add(
                2283,
                (script.span(id).0, offset(lit.end)),
                "write name=value without spaces, or [ a = b ] to compare",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_second_equals_sign_is_part_of_the_value() {
        assert_eq!(
            places(
                1097,
                "bash",
                "a==b; IFS== read -r c; a[1]==; a='='; [ b == c ]"
            ),
            ["1:3-1:3", "1:11-1:11", "1:29-1:29"]
        );
    }

    #[test]
    fn a_space_behind_other_assignments_is_reported() {
        assert_eq!(
            places(1007, "bash", "a[1]= b; a+= b"),
            ["1:6-1:7", "1:13-1:14"]
        );
    }

    #[test]
    fn a_space_behind_the_equals_sign_is_reported() {
        assert_eq!(places(1007, "bash", "a= b"), ["1:3-1:4"]);
        assert_eq!(places(1007, "bash", "a=  $b c"), ["1:3-1:5"]);
        assert_eq!(places(1007, "bash", "local a= b"), ["1:9-1:10"]);
        assert_eq!(places(1007, "bash", "a= >b"), ["1:3-1:4"]);
        for text in [
            "IFS= read a",
            "a=",
            "a= ; b",
            "a= # b",
            "a= && b",
            "a='' b",
            "x=$(a= )",
        ] {
            assert_eq!(places(1007, "bash", text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_space_before_the_equals_sign_is_reported() {
        assert_eq!(places(2283, "bash", "a = b"), ["1:3-1:4"]);
        assert_eq!(places(2283, "bash", "a =$b"), ["1:3-1:4"]);
        assert_eq!(places(2283, "bash", "$a = b"), ["1:4-1:5"]);
        assert_eq!(
            places(2283, "bash", "a '=' b; a b = c; a=b; echo ====="),
            [""; 0]
        );
        assert_eq!(
            places(2284, "bash", "a == b; a ==b"),
            ["1:1-1:7", "1:9-1:14"]
        );
    }
}
