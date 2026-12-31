use std::collections::BTreeSet;

use rasp_shell::Token;
use rasp_shell::ast::{ParamExp, TestExpr, WordPart};

use super::{names, switches, tables};
use crate::commands::{Arg, Call};
use crate::events::{Action, Event};
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Role};
use crate::words;

pub(super) fn never_set(script: &Script<'_>, found: &mut Found) {
    let events = script.events();
    let tables = tables::names(script);
    let known: BTreeSet<&str> = events
        .all
        .iter()
        .filter(|event| is_set(event))
        .map(|event| event.name.as_ref())
        .collect();
    let mut settled: BTreeSet<&str> = events
        .all
        .iter()
        .filter(|event| is_set(event) || event.action.reads() && is_tested(script, event))
        .map(|event| event.name.as_ref())
        .collect();
    settled.extend(set_by_tools(script));
    let with_capitals = script
        .settings
        .enabled
        .iter()
        .any(|name| name == "all" || name == "check-unassigned-uppercase");
    for event in &events.all {
        let name = event.name.as_ref();
        if !event.action.reads()
            || !words::is_name(name)
            || names::is_used_by_the_shell(name)
            || tables::is_key(script, &tables, event.id)
            || is_repeated_inside(script, event)
            || is_flag(script, name)
            || !settled.insert(name)
            || is_doubted(script, event)
            || script.tree.file_of(event.id) > 0
        {
            continue;
        }
        let is_mixed = name.contains(|c: char| c.is_ascii_lowercase());
        if is_mixed || with_capitals {
            found.add(
                2154,
                event.span,
                format!("{name} is read here, but nothing in this script gives it a value"),
            );
        }
        if let Some(other) = (!is_mixed).then(|| similar(name, &known)).flatten() {
            found.add(
                2153,
                event.span,
                format!("nothing in this script sets {name}, but it sets {other}; one of the two names may be wrong"),
            );
        }
    }
}

fn similar<'s>(name: &str, known: &BTreeSet<&'s str>) -> Option<&'s str> {
    known
        .iter()
        .filter(|other| other.len() > 3)
        .map(|other| (distance(name, other), *other))
        .filter(|(distance, other)| *distance <= 1 + usize::from(other.len() >= 8))
        .min()
        .map(|(_, other)| other)
}

fn distance(one: &str, two: &str) -> usize {
    if one.eq_ignore_ascii_case(two) {
        return 0;
    }
    let mut row: Vec<usize> = (0..=two.len()).collect();
    for (at, a) in one.bytes().enumerate() {
        let mut diagonal = at;
        let mut left = at + 1;
        for (cell, b) in row.iter_mut().skip(1).zip(two.bytes()) {
            let next = (diagonal + usize::from(a != b))
                .min(*cell + 1)
                .min(left + 1);
            diagonal = *cell;
            *cell = next;
            left = next;
        }
    }
    row.last().copied().unwrap_or_default()
}

fn is_set(event: &Event<'_>) -> bool {
    !event.prefix
        && !event.attributes.function
        && (event.action.writes() || event.action == Action::Declare)
}

pub(super) fn set_by_tools<'s>(script: &'s Script<'_>) -> BTreeSet<&'s str> {
    let mut names = BTreeSet::new();
    let is_bats = switches::is_bats(script);
    if is_bats || script.calls.iter().any(|call| call.starts_with("run")) {
        names.extend(["status", "output", "lines"]);
    }
    if is_bats {
        names.extend(["stderr", "stderr_lines"]);
    }
    names
}

fn is_flag(script: &Script<'_>, name: &str) -> bool {
    name.strip_prefix("FLAGS_").is_some_and(|flag| {
        script.calls.iter().any(|call| {
            call.is(&[
                "DEFINE_boolean",
                "DEFINE_float",
                "DEFINE_integer",
                "DEFINE_string",
            ]) && call.args().first().is_some_and(|arg| arg.is(flag))
        })
    })
}

fn param_of<'a>(script: &Script<'a>, id: Id) -> Option<&'a ParamExp> {
    match script.tree.node(id)? {
        Node::Part(WordPart::Param(param)) if !param.naked_index() => Some(param),
        _ => None,
    }
}

fn is_presence_expansion(param: &ParamExp) -> bool {
    param.exp.as_ref().is_some_and(|expansion| {
        matches!(expansion.op, Token::Plus | Token::ColPlus) && param.index.is_none()
    })
}

fn is_doubted(script: &Script<'_>, event: &Event<'_>) -> bool {
    let own = param_of(script, event.id);
    if event.action == Action::ReadIfSet
        && own.is_none_or(|param| {
            is_presence_expansion(param)
                || param
                    .exp
                    .as_ref()
                    .is_some_and(|expansion| !matches!(expansion.op, Token::Plus | Token::ColPlus))
        })
    {
        return true;
    }
    params_around(script, event.id)
        .any(|param| words::param_name(param) != Some(&event.name) || is_presence_expansion(param))
}

fn params_around<'a>(script: &Script<'a>, id: Id) -> impl Iterator<Item = &'a ParamExp> {
    script
        .tree
        .ancestors(id)
        .filter_map(|id| param_of(script, id))
}

fn is_repeated_inside(script: &Script<'_>, event: &Event<'_>) -> bool {
    param_of(script, event.id).is_some()
        && script.tree.inside(event.id).any(|id| {
            param_of(script, id)
                .and_then(words::param_name)
                .is_some_and(|name| name == event.name)
        })
}

fn is_tested(script: &Script<'_>, event: &Event<'_>) -> bool {
    if event.action == Action::ReadIfSet && param_of(script, event.id).is_none() {
        return event
            .command
            .and_then(|id| script.call(id))
            .is_none_or(|call| !call.is(&["test"]));
    }
    let outer = script
        .tree
        .with_ancestors(event.id)
        .take_while(|id| !matches!(script.tree.node(*id), Some(Node::Stmt(_))))
        .filter(|id| matches!(script.tree.node(*id), Some(Node::Word(_))))
        .last();
    let Some(word) = outer else {
        return false;
    };
    let Some(parent) = script.tree.parent(word) else {
        return false;
    };
    match script.tree.role(word) {
        Role::TestWord => is_presence_test(script, parent),
        Role::Arg(_) => script
            .call(parent)
            .is_some_and(|call| call.is(&["["]) && is_presence_check(call, word)),
        _ => false,
    }
}

fn is_presence_test(script: &Script<'_>, test: Id) -> bool {
    match script.tree.parent(test).and_then(|id| script.tree.node(id)) {
        Some(Node::Test(TestExpr::Unary(test))) => matches!(
            test.op,
            Token::TsNempStr | Token::TsEmpStr | Token::ExclMark
        ),
        Some(Node::Test(TestExpr::Binary(test))) => {
            matches!(test.op, Token::AndAnd | Token::OrOr)
        }
        _ => true,
    }
}

const BETWEEN_TESTS: &[&str] = &["!", "-a", "-o", "(", ")", "]"];

fn is_presence_check(call: &Call<'_>, word: Id) -> bool {
    let args = call.args();
    let Some(at) = args.iter().position(|arg| arg.id == word) else {
        return false;
    };
    let is_edge =
        |arg: Option<&Arg<'_>>| arg.is_none_or(|arg| BETWEEN_TESTS.iter().any(|text| arg.is(text)));
    let before = at.checked_sub(1).and_then(|at| args.get(at));
    before.is_some_and(|arg| arg.is("-n") || arg.is("-z"))
        || is_edge(before) && is_edge(args.get(at + 1))
}

#[cfg(test)]
mod tests {
    use crate::testing::{Folder, places, places_with};
    use crate::{Settings, check};

    #[test]
    fn a_variable_without_a_value_is_named_once() {
        assert_eq!(
            places(2154, "bash", "echo $a $a $B\nc=1; echo $c; echo $((d + 1))"),
            ["1:6-1:8", "1:12-1:14", "2:23-2:24"]
        );
        assert_eq!(places(2154, "bash", "echo $a; f() { a=1; }"), [""; 0]);
        assert_eq!(places(2154, "bash", "unset a; echo $a"), ["1:15-1:17"]);
        assert_eq!(
            places_with(2154, "bash", ". ./x; echo $a $b", &Folder(&[("x", "a=1")])),
            ["1:16-1:18"]
        );
    }

    #[test]
    fn a_name_in_capitals_is_named_when_a_similar_one_is_set() {
        assert_eq!(
            places(2153, "bash", "FOO_BAR=1; echo $FOO_BAZ $FOO_XY"),
            ["1:17-1:25"]
        );
        assert_eq!(
            places(2153, "bash", "rows=1; echo $ROWS $ROW"),
            ["1:14-1:19"]
        );
        assert_eq!(places(2153, "bash", "FOO=1; echo $FOA"), [""; 0]);
        assert_eq!(
            places(2153, "bash", "INST_TMP=1; echo $ISNT_TMP"),
            ["1:18-1:27"]
        );
    }

    #[test]
    fn a_name_in_capitals_needs_the_setting() {
        let named = |setting: &str, text: &str| {
            let settings = Settings {
                enabled: vec![setting.to_owned()],
                ..Settings::default()
            };
            let report = check("main.sh", text, &settings, &Folder(&[])).unwrap();
            let codes = report.findings.iter().map(|finding| finding.code);
            codes
                .filter(|code| [2153, 2154].contains(code))
                .collect::<Vec<_>>()
        };
        let text = "FOO_BAR=1; echo $FOO_BAZ $FOO_XY $HOME";
        assert_eq!(named("", text), [2153]);
        assert_eq!(
            named("check-unassigned-uppercase", text),
            [2153, 2154, 2154]
        );
        let asked = "#\n# shellcheck enable=check-unassigned-uppercase\necho $B $B";
        assert_eq!(named("", asked), [2154]);
        assert_eq!(
            places(
                2154,
                "bash",
                "echo ${B-1} $B; unset C; echo $C $((X + 1)) ${Y[0]}"
            ),
            ["1:31-1:33", "1:37-1:38", "1:45-1:52"]
        );
    }

    #[test]
    fn some_commands_and_tables_set_names_of_their_own() {
        assert_eq!(
            places(
                2154,
                "bash",
                "run x; echo $status $output; DEFINE_string a b; echo $FLAGS_a"
            ),
            [""; 0]
        );
        assert_eq!(
            places(2154, "bash", "declare -A a=([x]=1); a[y]=2; b[z]=1"),
            ["1:33-1:34"]
        );
        assert_eq!(places(2154, "bash", "trap 'echo $x' EXIT"), ["1:6-1:15"]);
        assert_eq!(places(2154, "bash", "declare -p x"), ["1:12-1:13"]);
    }

    #[test]
    fn a_script_that_asks_first_knows_about_it() {
        assert_eq!(
            places(
                2154,
                "bash",
                "echo ${a-1} $a; [ -n \"$b\" ]; echo $b; [[ $c ]]; echo $c"
            ),
            [""; 0]
        );
        assert_eq!(
            places(2154, "bash", "[ \"$a\" = x ]; [[ $b == 1 ]]; [ -f \"$c\" ]"),
            ["1:4-1:6", "1:18-1:20", "1:36-1:38"]
        );
        assert_eq!(
            places(2154, "bash", "echo $a ${a-1}; echo ${b[@]:+1} ${c-$d} $d"),
            ["1:6-1:8", "1:22-1:32"]
        );
    }
}
