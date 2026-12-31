use rasp_shell::ast::{SubstForm, Word, WordPart};

use super::behind_blanks;
use super::conditions::{self, Form, Operand, Term};
use super::unreadable;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Place, Role};
use crate::words;

pub(super) fn check(script: &Script<'_>, found: &mut Found) {
    for condition in conditions::all(script) {
        if condition.form == Form::Command || unreadable::is_glued(script, condition.id) {
            continue;
        }
        for term in &condition.terms {
            match term {
                Term::Word(operand) => {
                    alone(script, *operand, found);
                    let (start, end) = script.span(operand.id);
                    let span = (start, behind_blanks(script, end));
                    searched(script, *operand, span, "", found);
                }
                Term::Unary(operator, operand) if operator.is(&["-n", "-z"]) => {
                    let name = operator.text.as_ref();
                    if name == "-n"
                        && condition.form == Form::Single
                        && is_open(script, operand.id, operand.word)
                    {
                        found.add(
                            2070,
                            script.span(operand.id),
                            "without quotes an empty value disappears and -n is always true",
                        );
                    }
                    if let Some(span) = first_text(script, operand.id) {
                        let result = if name == "-n" { "true" } else { "false" };
                        found.add(
                            2157,
                            span,
                            format!("this text is never empty, so {name} is always {result}"),
                        );
                    }
                    searched(script, *operand, operator.span, name, found);
                }
                _ => {}
            }
        }
    }
}

fn alone(script: &Script<'_>, operand: Operand<'_>, found: &mut Found) {
    let span = script.span(operand.id);
    if let Some(text) = words::literal(operand.word).filter(|_| !words::is_glob(operand.word)) {
        match text.as_ref() {
            "0" => found.add(
                2159,
                span,
                "[ 0 ] is true, because 0 is text that is not empty",
            ),
            "1" => found.add(2161, span, "write true in place of [ 1 ]"),
            "true" => found.add(2160, span, "write true in place of [ true ]"),
            "false" => found.add(
                2158,
                span,
                "[ false ] is true, because false is text that is not empty",
            ),
            _ if has_braces(operand.word) => {}
            _ => found.add(
                2078,
                span,
                "this condition is fixed text and always gives the same answer, a $ may be missing",
            ),
        }
        return;
    }
    let glued = script
        .tree
        .children(operand.id)
        .find(|id| match script.tree.node(*id) {
            Some(Node::Part(WordPart::Lit(lit))) => lit.value.contains('='),
            Some(Node::Part(WordPart::Single(quoted))) => quoted.value.contains('='),
            Some(Node::Part(WordPart::Double(quoted))) => {
                matches!(quoted.parts.as_slice(), [WordPart::Lit(lit)] if lit.value.contains('='))
            }
            _ => false,
        });
    if let Some(part) = glued {
        found.add(
            2077,
            script.span(part),
            "without spaces around the operator this is one text and always true",
        );
    } else if let Some(span) = first_text(script, operand.id) {
        found.add(
            2157,
            span,
            "this text is never empty, so the condition is always true",
        );
    }
}

fn has_braces(word: &Word) -> bool {
    word.parts.iter().any(|part| {
        matches!(part, WordPart::Lit(lit)
            if lit.value.split_once('{').is_some_and(|(_, rest)| {
                rest.split_once('}').is_some_and(|(inner, _)| inner.contains(',') || inner.contains(".."))
            }))
    })
}

fn is_open(script: &Script<'_>, id: Id, word: &Word) -> bool {
    let parts = &word.parts;
    has_braces(word)
        || parts.iter().any(|part| match part {
            WordPart::Param(param) => !words::is_every_element(param),
            WordPart::Cmd(_) | WordPart::Glob(_) => true,
            WordPart::Lit(lit) => words::has_glob(&lit.value),
            _ => false,
        }) && !script.tree.children(id).any(|id| {
            matches!(script.tree.node(id), Some(Node::Part(WordPart::Param(param)))
                if words::is_every_element(param))
        })
}

fn first_text(script: &Script<'_>, word: Id) -> Option<(usize, usize)> {
    script.tree.children(word).find_map(|id| {
        let Some(Node::Part(part)) = script.tree.node(id) else {
            return None;
        };
        match part {
            WordPart::Lit(lit) => plain_run(&lit.value).map(|(start, end)| {
                let from = script.span(id).0;
                (from + start, from + end)
            }),
            WordPart::Single(quoted) => (!quoted.value.is_empty()).then(|| script.span(id)),
            WordPart::Double(quoted) if quoted.dollar => {
                (!quoted.parts.is_empty()).then(|| script.span(id))
            }
            WordPart::Double(_) => script.tree.children(id).find_map(|id| {
                matches!(script.tree.node(id), Some(Node::Part(WordPart::Lit(_))))
                    .then(|| script.span(id))
            }),
            _ => None,
        }
    })
}

fn plain_run(raw: &str) -> Option<(usize, usize)> {
    let mut start = None;
    let mut escaped = false;
    for (at, letter) in raw.char_indices() {
        let is_glob = !escaped && matches!(letter, '*' | '?' | '[' | '{' | '}');
        escaped = !escaped && letter == '\\';
        match start {
            None if !is_glob => start = Some(at),
            Some(start) if is_glob => return Some((start, at)),
            _ => {}
        }
    }
    start.map(|start| (start, raw.len()))
}

const SEARCHES: &[&str] = &[
    "grep", "egrep", "fgrep", "zgrep", "bzgrep", "xzgrep", "zstdgrep",
];

fn searched(
    script: &Script<'_>,
    operand: Operand<'_>,
    span: (usize, usize),
    operator: &str,
    found: &mut Found,
) {
    let Some(name) = search_in(script, operand) else {
        return;
    };
    let command = if operator == "-z" { "! " } else { "" };
    found.add(
        2143,
        span,
        format!("use {command}{name} -q as the condition, it stops at the first match and needs no comparison"),
    );
}

fn search_in(script: &Script<'_>, operand: Operand<'_>) -> Option<String> {
    let only = |id: Id| {
        let mut children = script.tree.children(id);
        children.next().filter(|_| children.next().is_none())
    };
    let mut part = only(operand.id)?;
    if matches!(
        script.tree.node(part),
        Some(Node::Part(WordPart::Double(_)))
    ) {
        part = only(part)?;
    }
    let Some(Node::Part(WordPart::Cmd(subst))) = script.tree.node(part) else {
        return None;
    };
    if subst.form != SubstForm::Parens {
        return None;
    }
    let stmt = only(part).filter(|id| script.tree.role(*id) == Role::Stmt(Place::CommandSubst))?;
    let [only_stmt] = subst.stmts.as_slice() else {
        return None;
    };
    if only_stmt.negated || only_stmt.background {
        return None;
    }
    let last = script.pipeline(stmt).pop()?;
    let name = script.call_of(last)?.name.rsplit('/').next()?.to_owned();
    SEARCHES.contains(&name.as_str()).then_some(name)
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn an_open_value_after_n_is_reported() {
        assert_eq!(
            places(2070, "bash", "[ -n $a ]; [ ! -n $(b) ]"),
            ["1:6-1:8", "1:19-1:23"]
        );
        assert_eq!(
            places(
                2070,
                "bash",
                "[ -n \"$a\" ]; [[ -n $a ]]; test -n $a; [ -z $a ]; [ -n $((1)) ]; [ -n ${a[@]} ]"
            ),
            [""; 0]
        );
    }

    #[test]
    fn text_in_a_check_for_nothing_is_reported() {
        assert_eq!(
            places(2157, "bash", "[ -n a ]; [[ -z \"$b:c\" ]]"),
            ["1:6-1:7", "1:20-1:22"]
        );
        assert_eq!(
            places(2157, "bash", "[ a$b ]; [ -z '' ]; [ \"$a$b\" ]"),
            ["1:3-1:4"]
        );
        assert_eq!(places(2157, "bash", "[ -z a*b ]"), ["1:6-1:7"]);
    }

    #[test]
    fn a_condition_of_text_alone_is_reported() {
        assert_eq!(
            places(2078, "bash", "[ a ]; [[ ! 'b' && c ]]; [ {a,b} ]"),
            ["1:3-1:4", "1:13-1:16", "1:20-1:21"]
        );
        assert_eq!(places(2078, "bash", "[ 1 ]; test a; [ $a ]"), [""; 0]);
        assert_eq!(places(2078, "bash", "[ \"a\" =\"b\" ]"), [""; 0]);
        assert_eq!(
            places(2161, "bash", "while [ 1 ]; do a; done"),
            ["1:9-1:10"]
        );
        assert_eq!(places(2159, "bash", "[ 0 ]"), ["1:3-1:4"]);
        assert_eq!(places(2160, "bash", "[ true ]"), ["1:3-1:7"]);
        assert_eq!(places(2158, "bash", "[ false ]"), ["1:3-1:8"]);
    }

    #[test]
    fn an_operator_without_spaces_is_reported() {
        assert_eq!(
            places(2077, "bash", "[ $a=b ]; [[ \"$a\"!=b ]]; [ \"$a=b\" ]"),
            ["1:5-1:7", "1:18-1:21"]
        );
    }

    #[test]
    fn a_search_compared_with_nothing_is_reported() {
        assert_eq!(
            places(2143, "bash", "[ -n \"$(a | grep b)\" ]; [[ ! $(egrep b) ]]"),
            ["1:3-1:5", "1:30-1:41"]
        );
        assert_eq!(
            places(
                2143,
                "bash",
                "[ -n \"$(pgrep b)\" ]; [ \"$(grep b)\" = c ]; [ -z \"$(grep b | wc)\" ]; [ -z `grep b` ]"
            ),
            [""; 0]
        );
    }
}
