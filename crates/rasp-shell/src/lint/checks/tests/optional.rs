use super::cond::{Cond, NUMERIC_OPS, Op, Operand, Piece, Test, only_braces, pieces, tests};
use super::{Lint, Severity};
use crate::ast::{Command, WordPart};
use crate::lint::checks::wording::Enabled;
use crate::lint::fix::Edit;
use crate::lint::shell::Shell;
use crate::lint::tree::{Id, Tree};
use crate::lint::words::{closes_test, literal};
use crate::token::Token;
use crate::walk::Node;

const EMPTY: &[&str] = &["-n", "-z"];
const OPPOSITE: &str = "Use the opposite test: `-n` in place of `! -z`.";
const DOUBLE: &str = "Use `[[ ]]`, which does not split or expand its words.";
const NULLARY: &str = "avoid-nullary-conditions";
const BRACKETS: &str = "require-double-brackets";
const EQUALS: &str = "require-double-equals";
const NEGATED: &str = "avoid-negated-conditions";

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let enabled = Enabled::of(lint);
    if ![NULLARY, BRACKETS, EQUALS, NEGATED]
        .iter()
        .any(|name| enabled.has(name))
    {
        return;
    }
    let wide = matches!(lint.shell, Shell::Bash | Shell::Ksh);
    let brackets = wide && enabled.has(BRACKETS);
    let equals = wide && enabled.has(EQUALS);
    for test in tests(lint.tree) {
        if brackets && !test.double {
            single(lint, &test);
        }
        test.cond.each(&mut |cond| match cond {
            Cond::Word(x) if enabled.has(NULLARY) => alone(lint, *x),
            Cond::Binary(op, ..) if op.text == "=" && equals => lint.span(
                2338,
                Severity::Style,
                op.span,
                "Write `==` in place of `=`, so it does not look like an assignment.",
            ),
            Cond::Not(start, inner) if enabled.has(NEGATED) => negated(lint, *start, inner),
            _ => {}
        });
        if enabled.has(NEGATED) {
            outside(lint, &test);
        }
    }
    if enabled.has(NEGATED) {
        commands(lint);
    }
    if brackets {
        empty(lint);
    }
}

fn empty(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        if let Node::Command(Command::Call(call)) = tree.node(id)
            && call.assigns.is_empty()
            && let [first, last] = call.args.as_slice()
            && literal(first).as_deref() == Some("[")
            && literal(last).as_deref().is_some_and(closes_test)
        {
            let start = first.pos().offset() as usize;
            let span = (start, last.end().offset() as usize);
            lint.span(2292, Severity::Style, span, DOUBLE);
        }
    }
}

fn commands(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        let Node::Command(Command::Call(call)) = tree.node(id) else {
            continue;
        };
        if call.args.len() > 4
            || call
                .args
                .first()
                .and_then(literal)
                .is_none_or(|name| name.rsplit('/').next() != Some("test"))
        {
            continue;
        }
        let args: Vec<Option<String>> = call.args.iter().skip(1).map(literal).collect();
        match args.as_slice() {
            [Some(not), Some(op), _] if not == "!" && EMPTY.contains(&op.as_str()) => {
                lint.span(2236, Severity::Style, tree.command(id), OPPOSITE);
            }
            [Some(op), _] if EMPTY.contains(&op.as_str()) => {
                if let Some(start) = negation(tree, id) {
                    lint.span(2237, Severity::Style, (start, start + 1), OPPOSITE);
                }
            }
            _ => {}
        }
    }
}

fn negation(tree: &Tree<'_>, id: Id) -> Option<usize> {
    let stmt = tree.parent(id)?;
    let piped = tree.parent(stmt).is_some_and(|above| {
        above + 1 != stmt
            && matches!(tree.node(above), Node::Command(Command::Binary(binary))
                if matches!(binary.op, Token::Or | Token::OrAnd))
    });
    matches!(tree.node(stmt), Node::Stmt(stmt) if stmt.negated && !piped)
        .then_some(tree.span(stmt).0)
}

fn single(lint: &mut Lint<'_, '_>, test: &Test<'_>) {
    let simple = match &test.cond {
        Cond::Group(_) | Cond::And(..) | Cond::Or(..) => false,
        Cond::Binary(op, ..) => !op.text.starts_with(['<', '>']),
        _ => true,
    };
    let (start, stop) = lint.tree.span(test.id);
    let depth = lint.depth(test.id);
    let fix = if simple {
        let mut fix = vec![Edit::head(start, 0, "[", depth)];
        if !lint.tree.text((start, stop)).ends_with("]]") {
            fix.push(Edit::tail(stop, 0, "]", depth));
        }
        fix
    } else {
        Vec::new()
    };
    lint.fixable(2292, Severity::Style, (start, stop), DOUBLE, fix);
}

fn alone(lint: &mut Lint<'_, '_>, x: Operand<'_>) {
    if !only_braces(x.word) && fixed(&x.word.parts) {
        return;
    }
    let parts = match x.word.parts.as_slice() {
        [WordPart::Double(double)] => double.parts.as_slice(),
        parts => parts,
    };
    let (code, message) = if matches!(parts, [WordPart::Cmd(_)]) {
        (
            2243,
            "Use `-n` to test for output, or drop the brackets to test the status.",
        )
    } else {
        (2244, "Use `-n` to test that a value is not empty.")
    };
    let span = lint.tree.span(x.id);
    let fix = vec![Edit::head(span.0, 0, "-n ", lint.depth(x.id))];
    lint.fixable(code, Severity::Style, span, message, fix);
}

fn fixed(parts: &[WordPart]) -> bool {
    parts.iter().any(|part| match part {
        WordPart::Lit(lit) => pieces(&lit.value)
            .iter()
            .any(|piece| matches!(piece, Piece::Text(_))),
        WordPart::Single(single) => !single.value.is_empty(),
        WordPart::Double(double) => fixed(&double.parts),
        _ => false,
    })
}

fn opposite(cond: &Cond<'_>) -> Option<(u16, u16, &'static str)> {
    match cond {
        Cond::Unary(op, _) if EMPTY.contains(&op.text.as_str()) => Some((2236, 2237, OPPOSITE)),
        Cond::Binary(op, ..) if has_opposite(op) => Some((
            2335,
            2335,
            "Use the opposite operator: `a != b` in place of `! a = b`.",
        )),
        _ => None,
    }
}

fn has_opposite(op: &Op) -> bool {
    matches!(op.text.as_str(), "=" | "==" | "!=") || NUMERIC_OPS.contains(&op.text.as_str())
}

fn negated(lint: &mut Lint<'_, '_>, start: usize, inner: &Cond<'_>) {
    if let Some((code, _, message)) = opposite(inner) {
        let (before, rest) = lint.tree.src.split_at_checked(start).unwrap_or_default();
        if before.trim_end().ends_with('!') {
            return;
        }
        let width = if rest.starts_with('!') {
            1
        } else {
            rest.find(|c: char| c.is_whitespace()).unwrap_or(rest.len())
        };
        lint.span(code, Severity::Style, (start, start + width), message);
    }
}

fn outside(lint: &mut Lint<'_, '_>, test: &Test<'_>) {
    if let Some(start) = negation(lint.tree, test.id)
        && let Some((_, code, message)) = opposite(&test.cond)
    {
        lint.span(code, Severity::Style, (start, start + 1), message);
    }
}
