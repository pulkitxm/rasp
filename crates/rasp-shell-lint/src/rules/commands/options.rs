use std::collections::BTreeMap;

use rasp_shell::ast::{Command, Word};

use crate::commands::Call;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Place, Role};
use crate::words;

pub(super) fn cases(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["getopts"]) {
        if let [options, name, ..] = call.args()
            && script.tree.role(call.stmt) == Role::Stmt(Place::LoopCondition)
            && let Some(options) = options.literal.as_deref()
            && let Some(name) = name.literal.as_deref()
            && let Some(case) = case_of(script, call, name)
        {
            compare(script, found, options, case);
        }
    }
}

fn case_of(script: &Script<'_>, call: &Call<'_>, name: &str) -> Option<Id> {
    let around = script.tree.parent(call.stmt)?;
    if matches!(script.tree.node(around), Some(Node::Command(Command::While(clause))) if clause.until)
    {
        return None;
    }
    script.tree.children(around).find_map(|stmt| {
        if script.tree.role(stmt) != Role::Stmt(Place::LoopBody) {
            return None;
        }
        let command = script.tree.children(stmt).next()?;
        match script.tree.node(command) {
            Some(Node::Command(Command::Case(case)))
                if words::only_param(&case.word).and_then(words::param_name) == Some(name) =>
            {
                Some(command)
            }
            _ => None,
        }
    })
}

fn compare(script: &Script<'_>, found: &mut Found, options: &str, id: Id) {
    let Some(Node::Command(Command::Case(case))) = script.tree.node(id) else {
        return;
    };
    let mut handled: BTreeMap<String, &Word> = BTreeMap::new();
    for pattern in case.items.iter().flat_map(|item| &item.patterns) {
        let text = words::literal(pattern).map(std::borrow::Cow::into_owned);
        let is_plain = text
            .as_deref()
            .is_some_and(|text| !words::is_glob(pattern) || matches!(text, "?" | "*"));
        let Some(text) = text.filter(|_| is_plain) else {
            return;
        };
        _ = handled.entry(text).or_insert(pattern);
    }
    let whole = script.span(id);
    let wanted: Vec<String> = options
        .chars()
        .filter(|letter| *letter != ':')
        .map(String::from)
        .collect();
    if !handled.contains_key("*") {
        for option in wanted
            .iter()
            .filter(|option| !handled.contains_key(*option))
        {
            found.add(
                2213,
                whole,
                format!("getopts knows the option -{option}, but no branch here takes it"),
            );
        }
        if !handled.contains_key("?") {
            found.add(
                2220,
                whole,
                "a wrong option is passed over here without a word, a branch for *) can name it",
            );
        }
    }
    for (option, pattern) in handled {
        if !wanted.contains(&option) && !matches!(option.as_str(), "*" | "?" | ":") {
            found.add(
                2214,
                (
                    crate::tree::offset(pattern.pos()),
                    crate::tree::offset(pattern.end()),
                ),
                format!("getopts does not know the option -{option}, so this branch never runs"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn every_option_has_a_branch() {
        let text =
            |branches| format!("while getopts a:b x; do case \"$x\" in {branches} esac; done");
        assert_eq!(places(2213, "sh", &text("a) ;; ?) ;;")), ["1:25-1:54"]);
        assert_eq!(places(2213, "sh", &text("a) ;; *) ;;")), [""; 0]);
        assert_eq!(places(2214, "sh", &text("a|b) ;; c) ;;")), ["1:46-1:47"]);
        assert_eq!(places(2220, "sh", &text("a|b) ;;")), ["1:25-1:50"]);
        assert_eq!(places(2220, "sh", &text("a|b) ;; \\?) ;;")), [""; 0]);
    }
}
