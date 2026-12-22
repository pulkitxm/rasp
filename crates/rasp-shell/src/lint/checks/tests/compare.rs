use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use super::cond::{
    Cond, FILE_OPS, NUMERIC_OPS, Op, Operand, Piece, Test, UNARY_OPS, chunk, constant, is_brace,
    is_glob, is_known_binary, only_part, pieces, source, tests,
};
use super::{Lint, Severity};
use crate::ast::{CmdSubst, Command, ParamPrefix, Stmt, SubstForm, Word, WordPart};
use crate::lexer::is_number;
use crate::lint::fix::Edit;
use crate::lint::shell::Shell;
use crate::lint::tree::{Id, Tree};
use crate::lint::vars::assigned;
use crate::lint::words::{brace_spans, outside, part_literal, unescape};
use crate::token::Token;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let tests = tests(tree);
    if !tests.is_empty() {
        let mut names = assigned(tree);
        for test in &tests {
            test.cond.each(&mut |cond| {
                if let Cond::Unary(op, x) = cond
                    && op.text == "-v"
                {
                    names.extend(constant(x.word).map(Cow::Owned));
                }
            });
        }
        for test in &tests {
            test.cond
                .each(&mut |cond| check(lint, &names, test.double, cond));
        }
        joined_tests(lint, &tests);
    }
    for id in 0..tree.len() {
        if let Node::Command(Command::Call(call)) = tree.node(id)
            && call.args.len() == 4
        {
            prefixed_command(lint, id);
        }
    }
}

fn prefixed_command(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let words: Vec<Operand<'_>> = tree
        .words(id)
        .map(|(id, word)| Operand { id, word })
        .collect();
    if let [name, x, op, y] = words.as_slice()
        && matches!(source(tree, name.id), "test" | "\"test\"" | "'test'")
        && is_equality(&source(tree, op.id).replace(['"', '\'', '\\'], ""))
    {
        prefixed(lint, *x, *y);
    }
}

fn is_equality(op: &str) -> bool {
    matches!(op, "=" | "==" | "!=")
}

fn check(lint: &mut Lint<'_, '_>, names: &HashSet<Cow<'_, str>>, double: bool, cond: &Cond<'_>) {
    match cond {
        Cond::Word(x) => nullary(lint, double, *x),
        Cond::Unary(op, x) => unary(lint, double, op, *x),
        Cond::Binary(op, x, y) => {
            if double && matches!(op.text.as_str(), "<" | ">") && op.raw != op.text {
                lint.span(
                    2075,
                    Severity::Error,
                    op.span,
                    "`[[ ]]` needs no backslash or quotes before `<` and `>`.",
                );
            }
            order(lint, double, op, *x, *y);
            numbers(lint, names, double, op, *x, *y);
            equality(lint, double, op, *x, *y);
            binary_globs(lint, double, op, *x, *y);
        }
        Cond::And(op, x, y) | Cond::Or(op, x, y) => {
            if !double && matches!(op.text.as_str(), "-a" | "-o") {
                lint.span(
                    2166,
                    Severity::Warning,
                    op.span,
                    "`-a` and `-o` inside `[ ]` are not well defined. Use `[ a ] && [ b ]` or `[ a ] || [ b ]`.",
                );
            }
            contradiction(lint, matches!(cond, Cond::Or(..)), op, x, y);
        }
        Cond::Not(start, x) => {
            if !double
                && lint.shell == Shell::Bash
                && let Cond::Unary(op, _) = x.as_ref()
                && matches!(op.text.as_str(), "-a" | "-o")
            {
                lint.span(
                    2332,
                    Severity::Error,
                    (*start, *start + 1),
                    "After `!`, this operator joins two tests, so the result is always true.",
                );
            }
        }
        Cond::Group(_) => {}
    }
}

fn nullary(lint: &mut Lint<'_, '_>, double: bool, x: Operand<'_>) {
    brace(lint, double, x);
    if searches(x.word) {
        let (start, stop) = lint.tree.span(x.id);
        search(lint, (start, blank_end(lint.tree.src, stop)));
    }
    if is_glob(x.word) {
        side_glob(lint, double, x.id);
    }
    if let Some(text) = constant(x.word) {
        let (code, severity, message) = match text.as_str() {
            "true" => (
                2160,
                Severity::Style,
                "The test only checks that `true` is not empty. Use the command `true`.",
            ),
            "false" => (
                2158,
                Severity::Error,
                "`[ false ]` is true, as the text is not empty. Use the command `false`.",
            ),
            "0" => (
                2159,
                Severity::Error,
                "`[ 0 ]` is true, as the text is not empty. Use the command `false`.",
            ),
            "1" => return,
            _ => (
                2078,
                Severity::Error,
                "This text never changes, so the test always gives the same result. A `$` may be missing.",
            ),
        };
        lint.at(code, severity, x.id, message);
    } else if let Some(span) = missing_spaces(lint.tree, x) {
        lint.span(
            2077,
            Severity::Error,
            span,
            "Without spaces around the operator this is one word, and the test is always true.",
        );
    }
}

fn missing_spaces(tree: &Tree<'_>, x: Operand<'_>) -> Option<(usize, usize)> {
    x.word.parts.iter().find_map(|part| {
        let span = (part.pos().offset() as usize, part.end().offset() as usize);
        if !matches!(part, WordPart::Lit(_)) {
            return part_literal(part, false)
                .is_some_and(|text| text.contains('='))
                .then_some(span);
        }
        chunk(tree.src.get(span.0..span.1)?, |text| text.contains('='))
            .map(|(start, stop)| (span.0 + start, span.0 + stop))
    })
}

fn brace(lint: &mut Lint<'_, '_>, double: bool, x: Operand<'_>) {
    if !is_brace(x.word) {
        return;
    }
    let (code, severity) = if double {
        (2201, Severity::Error)
    } else {
        (2200, Severity::Warning)
    };
    lint.at(
        code,
        severity,
        x.id,
        "Braces do not give a list of values inside a test. Use a loop.",
    );
}

fn unary(lint: &mut Lint<'_, '_>, double: bool, op: &Op, x: Operand<'_>) {
    brace(lint, double, x);
    let letter = op.text.strip_prefix('-').unwrap_or_default();
    if letter.len() != 1 || !UNARY_OPS.contains(letter) {
        lint.span(
            2058,
            Severity::Warning,
            op.span,
            "This is not a test operator.",
        );
    }
    if op.text == "-a" {
        let fix = vec![Edit::head(op.span.0, 2, "-e", lint.depth(x.id) - 1)];
        lint.fixable(
            2331,
            Severity::Style,
            op.span,
            "Use `-e`, the standard form, to test that a file exists.",
            fix,
        );
    }
    if op.text == "-v" && !double && is_glob(x.word) {
        lint.at(
            2208,
            Severity::Error,
            x.id,
            "The shell may replace this pattern with file names. Quote it or use `[[ ]]`.",
        );
    }
    if op.text == "-n" && !double && unquoted(lint.tree, x) {
        lint.at(
            2070,
            Severity::Error,
            x.id,
            "Without quotes, an empty value disappears and `-n` is true. Quote the value or use `[[ ]]`.",
        );
    }
    if matches!(op.text.as_str(), "-n" | "-z") && searches(x.word) {
        search(lint, op.span);
    }
    if op.text != "-v" && is_glob(x.word) {
        unary_glob(lint, double, op, x.id);
    }
}

fn unary_glob(lint: &mut Lint<'_, '_>, double: bool, op: &Op, id: Id) {
    if lint.shell == Shell::Ksh && !double {
        if !matches!(op.text.as_str(), "-a" | "-e" | "-n" | "-o" | "-t" | "-z") {
            lint.at(
                2245,
                Severity::Warning,
                id,
                "This operator only looks at the first name that the pattern gives. Use a loop.",
            );
        }
    } else {
        lint.at(
            2144,
            Severity::Error,
            id,
            "This operator takes one name and does not work with a pattern. Use a loop.",
        );
    }
}

fn side_glob(lint: &mut Lint<'_, '_>, double: bool, id: Id) {
    let (code, severity) = if double {
        (2203, Severity::Error)
    } else {
        (2202, Severity::Warning)
    };
    lint.at(
        code,
        severity,
        id,
        "A pattern only works on the right side of `=` or `!=` inside `[[ ]]`. Use a loop to test file names.",
    );
}

fn unquoted(tree: &Tree<'_>, x: Operand<'_>) -> bool {
    let word = x.word;
    let array = word.parts.iter().any(|part| match part {
        WordPart::Param(param) => {
            let (start, stop) = (param.pos().offset() as usize, param.end().offset() as usize);
            let text = tree.src.get(start..stop).unwrap_or_default();
            param.prefix != ParamPrefix::Length
                && (text.contains("[@]") || text.starts_with("${@") || text == "$@")
        }
        _ => false,
    });
    let splits = word
        .parts
        .iter()
        .any(|part| matches!(part, WordPart::Param(_) | WordPart::Cmd(_)));
    !array && (splits || is_glob(word) || is_brace(word))
}

fn searches(word: &Word) -> bool {
    let Some(WordPart::Cmd(subst)) = only_part(word) else {
        return false;
    };
    let CmdSubst { form, stmts, .. } = subst.as_ref();
    let [stmt] = stmts.as_slice() else {
        return false;
    };
    *form == SubstForm::Parens && last_search(stmt)
}

fn last_search(stmt: &Stmt) -> bool {
    if stmt.background || stmt.negated {
        return false;
    }
    match &stmt.cmd {
        Some(Command::Binary(cmd)) if matches!(cmd.op, Token::Or | Token::OrAnd) => {
            last_search(&cmd.y)
        }
        Some(Command::Call(call)) => {
            let mut names = call.args.iter().map(constant);
            names
                .find(|name| !name.as_deref().is_some_and(wrapper))
                .flatten()
                .is_some_and(|name| is_search(&name))
        }
        _ => false,
    }
}

pub(super) fn wrapper(name: &str) -> bool {
    matches!(name, "command" | "builtin" | "exec" | "busybox" | "run")
}

fn is_search(name: &str) -> bool {
    let name = name.rsplit('/').next().unwrap_or_default();
    matches!(
        name,
        "grep" | "egrep" | "fgrep" | "zgrep" | "bzgrep" | "xzgrep"
    )
}

pub(super) fn blank_end(src: &str, from: usize) -> usize {
    let mut at = from;
    while let Some(rest) = src.get(at..) {
        if rest.starts_with("\\\n") {
            at += 2;
        } else if rest.starts_with([' ', '\t']) {
            at += 1;
        } else if rest.starts_with('#') && at > from {
            return at + rest.find('\n').unwrap_or(rest.len());
        } else {
            return at;
        }
    }
    at
}

fn search(lint: &mut Lint<'_, '_>, span: (usize, usize)) {
    lint.span(
        2143,
        Severity::Style,
        span,
        "Use `grep -q` as the condition instead of testing the text that it prints.",
    );
}

fn counts(lint: &Lint<'_, '_>, side: Operand<'_>) -> bool {
    let stored = |id: &usize| {
        matches!(lint.tree.node(*id), Node::Part(WordPart::Param(_))) && lint.flow.may_count(*id)
    };
    count(side.word)
        || (matches!(only_part(side.word), Some(WordPart::Param(_)))
            && lint.tree.within(side.id).any(|id| stored(&id)))
}

fn count(word: &Word) -> bool {
    if let Some(text) = constant(word) {
        return is_number(&text);
    }
    match only_part(word) {
        Some(WordPart::Arithm(_)) => true,
        Some(WordPart::Param(param)) => {
            (param.simple() || param.prefix == ParamPrefix::Length)
                && param
                    .param
                    .as_ref()
                    .is_some_and(|name| matches!(name.value.as_str(), "#" | "!" | "$"))
        }
        _ => false,
    }
}

fn decimal(word: &Word) -> bool {
    constant(word).is_some_and(|text| {
        text.strip_prefix('-')
            .unwrap_or(&text)
            .split_once('.')
            .is_some_and(|(whole, part)| is_number(whole) && is_number(part))
    })
}

fn report_decimals(lint: &mut Lint<'_, '_>, x: Operand<'_>, y: Operand<'_>) {
    if lint.shell == Shell::Ksh {
        return;
    }
    for side in [x, y] {
        if decimal(side.word) {
            lint.at(
                2072,
                Severity::Error,
                side.id,
                "The shell only knows integers. Compare decimal numbers with a program such as `bc` or `awk`.",
            );
        }
    }
}

fn order(lint: &mut Lint<'_, '_>, double: bool, op: &Op, x: Operand<'_>, y: Operand<'_>) {
    if !matches!(op.text.as_str(), "<" | ">" | "<=" | ">=") {
        return;
    }
    let portable = lint.shell == Shell::Sh;
    let known = !portable || matches!(op.text.as_str(), "<" | ">");
    let empty = |side: Operand<'_>| constant(side.word).is_some_and(|text| text.is_empty());
    if known
        && [x, y]
            .iter()
            .any(|side| counts(lint, *side) || empty(*side))
    {
        lint.span(
            2071,
            Severity::Error,
            op.span,
            "This compares text. Use `-lt`, `-gt`, `-le` or `-ge` to compare numbers.",
        );
        return;
    }
    if matches!(op.text.as_str(), "<=" | ">=") && !portable {
        lint.span(
            2122,
            Severity::Error,
            op.span,
            "No test has this operator. Use `!` and the opposite one.",
        );
    }
    report_decimals(lint, x, y);
    if matches!(op.raw.as_str(), "<" | ">") && !double && !portable {
        lint.span(
            2073,
            Severity::Error,
            op.span,
            "Inside `[ ]` this is a redirection. Escape it with a backslash or use `[[ ]]`.",
        );
    }
}

fn number_text(part: &WordPart, out: &mut String) {
    match part {
        WordPart::Lit(lit) => {
            for piece in pieces(&lit.value) {
                if let Piece::Text(text) = piece {
                    out.push_str(&unescape(text, false));
                }
            }
        }
        WordPart::Single(single) => out.push_str(&single.value),
        WordPart::Double(double) => {
            for part in &double.parts {
                if let WordPart::Lit(lit) = part {
                    out.push_str(&unescape(&lit.value, true));
                }
            }
        }
        _ => {}
    }
}

fn numbers(
    lint: &mut Lint<'_, '_>,
    names: &HashSet<Cow<'_, str>>,
    double: bool,
    op: &Op,
    x: Operand<'_>,
    y: Operand<'_>,
) {
    if !NUMERIC_OPS.contains(&op.text.as_str()) {
        return;
    }
    report_decimals(lint, x, y);
    for side in [x, y] {
        let mut text = String::new();
        for part in &side.word.parts {
            number_text(part, &mut text);
        }
        let numeric =
            |c: char| c.is_ascii_digit() || c.is_ascii_whitespace() || matches!(c, '+' | '-' | '.');
        if text.chars().all(numeric) {
            continue;
        }
        if !double {
            lint.at(
                2170,
                Severity::Error,
                side.id,
                "`[ ]` only compares whole numbers here. Use `=` for text, or `$` or `$((..))` for a value.",
            );
        } else if constant(side.word).is_none_or(|name| !names.contains(name.as_str())) {
            lint.at(
                2309,
                Severity::Warning,
                side.id,
                "`[[ ]]` evaluates this side as arithmetic. Use `==` to compare text.",
            );
        }
    }
}

fn first_char(parts: &[WordPart], quoted: bool) -> Option<char> {
    parts.iter().find_map(|part| match part {
        WordPart::Lit(lit) => unescape(&lit.value, quoted).chars().next(),
        WordPart::Single(single) if !single.dollar && !single.value.is_empty() => {
            single.value.chars().next()
        }
        WordPart::Double(double) if !double.dollar => first_char(&double.parts, true),
        _ => Some('\0'),
    })
}

fn first_removed(lint: &Lint<'_, '_>, id: Id) -> Option<Edit> {
    let tree = lint.tree;
    let whole = matches!(tree.node(id), Node::Word(_));
    tree.children(id).find_map(|part| {
        let (start, stop) = tree.span(part);
        let (width, text) = match tree.node(part) {
            Node::Part(WordPart::Lit(lit))
                if whole && lit.value.len() == 1 && tree.children(id).nth(1).is_none() =>
            {
                (1, "\"\"")
            }
            Node::Part(WordPart::Single(_)) => (2, "'"),
            Node::Part(WordPart::Double(_)) => return first_removed(lint, part),
            _ => (tree.text((start, stop)).chars().next()?.len_utf8(), ""),
        };
        Some(Edit::head(start, width, text, lint.depth(part)))
    })
}

fn prefixed(lint: &mut Lint<'_, '_>, x: Operand<'_>, y: Operand<'_>) {
    let marked = |side: Operand<'_>| {
        first_char(&side.word.parts, false).is_some_and(|c| matches!(c, 'x' | 'X'))
    };
    if marked(x) && marked(y) {
        let fix = [x, y]
            .iter()
            .filter_map(|side| first_removed(lint, side.id))
            .collect();
        lint.fixable(
            2268,
            Severity::Style,
            lint.tree.span(x.id),
            "Quotes are enough here. Drop the leading `x` on both sides.",
            fix,
        );
    }
}

fn equality(lint: &mut Lint<'_, '_>, double: bool, op: &Op, x: Operand<'_>, y: Operand<'_>) {
    let text = op.text.as_str();
    if is_equality(text) {
        prefixed(lint, x, y);
    }
    if text == "=~" {
        regex(lint, double, y);
        if !double && matches!(lint.shell, Shell::Bash | Shell::Ksh) {
            lint.span(
                2074,
                Severity::Error,
                op.span,
                "`[ ]` has no `=~`. Use `[[ ]]`.",
            );
        }
    }
    let fixed = |word| constant(word).is_some() || (double && text == "=~" && only_text(word));
    if constant(x.word).is_some() && fixed(y.word) {
        let ignored = FILE_OPS.contains(&text) || (double && NUMERIC_OPS.contains(&text));
        if !ignored {
            lint.span(
                2050,
                Severity::Warning,
                op.span,
                "Both sides never change, so the result is always the same. A `$` may be missing.",
            );
        }
    } else if is_equality(text) && never_equal(x.word, y.word) {
        lint.span(
            2193,
            Severity::Warning,
            op.span,
            "These two sides can never be equal. Check the text around the expansions.",
        );
    }
    if !is_known_binary(text) {
        lint.span(
            2057,
            Severity::Warning,
            op.span,
            "This is not a test operator.",
        );
    }
}

fn only_text(word: &Word) -> bool {
    word.parts
        .iter()
        .all(|part| matches!(part, WordPart::Lit(_)))
}

fn regex(lint: &mut Lint<'_, '_>, double: bool, y: Operand<'_>) {
    if double && starts_like_glob(y.word) {
        lint.at(
            2049,
            Severity::Warning,
            y.id,
            "`=~` takes a regular expression, not a file name pattern. Use `==` for the pattern.",
        );
    }
    let [part @ (WordPart::Double(_) | WordPart::Single(_))] = y.word.parts.as_slice() else {
        return;
    };
    let special = match part {
        WordPart::Single(single) => !single.dollar && is_regex(&single.value),
        WordPart::Double(double) => {
            !double.dollar && part_literal(part, false).is_none_or(|text| is_regex(&text))
        }
        _ => false,
    };
    if special {
        lint.at(
            2076,
            Severity::Warning,
            y.id,
            "The quotes make this plain text. Remove them to match a regular expression.",
        );
    }
}

fn is_regex(text: &str) -> bool {
    text.contains(['.', '+', '*', '[', ']', '(', ')', '|'])
}

fn starts_like_glob(word: &Word) -> bool {
    let mut known: Vec<Option<char>> = Vec::new();
    for part in &word.parts {
        match part {
            WordPart::Lit(lit) => {
                for piece in pieces(&lit.value) {
                    match piece {
                        Piece::Any => known.push(Some('*')),
                        Piece::One | Piece::Brace => known.push(None),
                        Piece::Text(text) => plain_chars(text, &mut known),
                    }
                }
            }
            WordPart::Glob(glob) if glob.op == Token::GlobStar => known.push(Some('*')),
            _ => match part_literal(part, false) {
                Some(text) => known.extend(text.chars().map(Some)),
                None => known.push(None),
            },
        }
    }
    match known.as_slice() {
        [Some('*'), ..] => true,
        [Some(first), Some('*')] => !matches!(first, '.' | '\\'),
        _ => false,
    }
}

fn plain_chars(text: &str, known: &mut Vec<Option<char>>) {
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            _ = chars.next();
            known.extend([None, None]);
        } else {
            known.push(Some(c));
        }
    }
}

fn binary_globs(lint: &mut Lint<'_, '_>, double: bool, op: &Op, x: Operand<'_>, y: Operand<'_>) {
    let text = op.text.as_str();
    if text != "=~" {
        brace(lint, double, x);
        brace(lint, double, y);
    }
    if NUMERIC_OPS.contains(&text) {
        for side in [x, y] {
            if !double && lint.shell != Shell::Ksh && is_glob(side.word) {
                lint.at(
                    2255,
                    Severity::Error,
                    side.id,
                    "`[ ]` does not calculate. Use `$((..))` around the expression.",
                );
            }
        }
        return;
    }
    if is_glob(x.word) {
        side_glob(lint, double, x.id);
    }
    if !is_glob(y.word) || text == "=~" {
        return;
    }
    if !is_equality(text) {
        side_glob(lint, double, y.id);
    } else if !double {
        lint.at(
            2081,
            Severity::Error,
            y.id,
            "`[ ]` does not match patterns. Use `[[ ]]` or `case`.",
        );
    } else if lint.shell == Shell::Busybox {
        lint.at(
            2330,
            Severity::Error,
            y.id,
            "`[[ ]]` in BusyBox does not match patterns. Use `case`.",
        );
    }
}

const fn sides<'c, 'a>(cond: &'c Cond<'a>) -> Option<(&'c Op, Operand<'a>, Operand<'a>)> {
    match cond {
        Cond::Binary(op, x, y) => Some((op, *x, *y)),
        _ => None,
    }
}

fn constants_differ(op: &str, x: &Word, y: &Word) -> bool {
    let (Some(x), Some(y)) = (constant(x), constant(y)) else {
        return false;
    };
    !matches!(op, "-eq") || (is_number(&x) && is_number(&y))
}

fn contradiction(lint: &mut Lint<'_, '_>, either: bool, op: &Op, x: &Cond<'_>, y: &Cond<'_>) {
    let tree = lint.tree;
    let (Some((first, a, a_value)), Some((second, b, b_value))) = (sides(x), sides(y)) else {
        return;
    };
    let same = |x: Operand<'_>, y: Operand<'_>| source(tree, x.id) == source(tree, y.id);
    if first.text != second.text || !same(a, b) || same(a_value, b_value) {
        return;
    }
    let kind = first.text.as_str();
    if either && matches!(kind, "!=" | "-ne") && !is_glob(a_value.word) && !is_glob(b_value.word) {
        lint.span(2055, Severity::Warning, op.span, ALWAYS_TRUE);
    }
    if !either
        && matches!(kind, "=" | "==" | "-eq")
        && constants_differ(kind, a_value.word, b_value.word)
    {
        lint.span(2333, Severity::Warning, op.span, NEVER_TRUE);
    }
}

fn joined_tests(lint: &mut Lint<'_, '_>, tests: &[Test<'_>]) {
    let tree = lint.tree;
    let conds: HashMap<Id, &Cond<'_>> = tests.iter().map(|test| (test.id, &test.cond)).collect();
    for id in 0..tree.len() {
        let Node::Command(Command::Binary(cmd)) = tree.node(id) else {
            continue;
        };
        let kinds: &[&str] = match cmd.op {
            Token::OrOr => &["!=", "-ne"],
            Token::AndAnd => &["=", "==", "-eq"],
            _ => continue,
        };
        let mut children = tree.children(id);
        let (Some(left), Some(right)) = (children.next(), children.next()) else {
            continue;
        };
        let known = |id: Id| plain_test(tree, &conds, id).and_then(|cond| compared(tree, cond));
        let clashes = known(right).is_some_and(|(op, name, value)| {
            kinds.contains(&op)
                && known(first_of(tree, left, cmd.op)).is_some_and(|first| {
                    first.0 == op
                        && first.1 == name
                        && source(tree, first.2.id) != source(tree, value.id)
                        && constants_differ(op, value.word, first.2.word)
                })
        });
        if clashes {
            let start = cmd.op_pos.offset() as usize;
            let (code, message) = if cmd.op == Token::OrOr {
                (2252, ALWAYS_TRUE)
            } else {
                (2333, NEVER_TRUE)
            };
            lint.span(code, Severity::Warning, (start, start + 2), message);
        }
    }
}

const ALWAYS_TRUE: &str =
    "A value always differs from one of two texts, so this is always true. Use `&&` instead.";
const NEVER_TRUE: &str =
    "A value cannot equal two different texts, so this is never true. Use `||` instead.";

fn plain_test<'c, 'a>(
    tree: &Tree<'_>,
    conds: &HashMap<Id, &'c Cond<'a>>,
    id: Id,
) -> Option<&'c Cond<'a>> {
    let Node::Stmt(stmt) = tree.node(id) else {
        return None;
    };
    if stmt.negated {
        return None;
    }
    tree.children(id).find_map(|id| conds.get(&id).copied())
}

fn compared<'c, 'a>(
    tree: &Tree<'a>,
    cond: &'c Cond<'a>,
) -> Option<(&'c str, &'a str, Operand<'a>)> {
    let (op, left, right) = sides(cond)?;
    let (name, value) = match (constant(left.word), constant(right.word)) {
        (None, Some(_)) => (left, right),
        (Some(_), None) => (right, left),
        _ => return None,
    };
    Some((op.text.as_str(), source(tree, name.id), value))
}

fn first_of(tree: &Tree<'_>, mut id: Id, op: Token) -> Id {
    while let Some(left) = tree
        .children(id)
        .find(|id| matches!(tree.node(*id), Node::Command(_)))
        .filter(|id| matches!(tree.node(*id), Node::Command(Command::Binary(cmd)) if cmd.op == op))
        .and_then(|id| tree.children(id).next())
    {
        id = left;
    }
    id
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Char(char),
    One,
    Any,
}

fn shape(word: &Word) -> Vec<Shape> {
    let mut out = Vec::new();
    let braces = brace_spans(word);
    for (at, part) in word.parts.iter().enumerate() {
        let whole = (part.pos().offset() as usize, part.end().offset() as usize);
        let kept = outside(&braces, whole);
        if kept.is_empty() {
            out.push(Shape::Any);
            continue;
        }
        match part {
            WordPart::Lit(lit) => {
                let mut last = whole.0;
                for (from, to) in kept {
                    if from > last {
                        out.push(Shape::Any);
                    }
                    let text = lit.value.get(from - whole.0..).unwrap_or_default();
                    let text = text.get(..to - from).unwrap_or(text);
                    text_shape(text, at == 0 && from == whole.0, &mut out);
                    last = to;
                }
                if last < whole.1 {
                    out.push(Shape::Any);
                }
            }
            WordPart::Single(single) if !single.dollar => {
                out.extend(single.value.chars().map(Shape::Char));
            }
            WordPart::Double(double) if !double.dollar => {
                for part in &double.parts {
                    match part_literal(part, true) {
                        Some(text) => out.extend(text.chars().map(Shape::Char)),
                        None => out.push(Shape::Any),
                    }
                }
            }
            _ => out.push(Shape::Any),
        }
    }
    out.dedup_by(|a, b| *a == Shape::Any && *b == Shape::Any);
    out
}

fn text_shape(text: &str, first: bool, out: &mut Vec<Shape>) {
    let mut text = text;
    if first && text.starts_with('~') {
        out.push(Shape::Any);
        text = text
            .find('/')
            .and_then(|at| text.get(at..))
            .unwrap_or_default();
    }
    for piece in pieces(text) {
        match piece {
            Piece::Text(text) => out.extend(unescape(text, false).chars().map(Shape::Char)),
            Piece::One => out.push(Shape::One),
            Piece::Any | Piece::Brace => out.push(Shape::Any),
        }
    }
}

pub(super) fn never_equal(x: &Word, y: &Word) -> bool {
    !overlap(&shape(x), &shape(y))
}

const MAX_SHAPES: usize = 1 << 20;

fn overlap(x: &[Shape], y: &[Shape]) -> bool {
    if x.len().saturating_mul(y.len()) > MAX_SHAPES {
        return true;
    }
    let mut row: Vec<bool> = Vec::with_capacity(y.len() + 1);
    let mut reached = true;
    row.push(true);
    for shape in y {
        reached = reached && *shape == Shape::Any;
        row.push(reached);
    }
    for a in x {
        let mut before = false;
        let mut left = false;
        for (at, cell) in row.iter_mut().enumerate() {
            let above = *cell;
            let b = at.checked_sub(1).and_then(|at| y.get(at)).copied();
            *cell = match (a, b) {
                (Shape::Any, None) => above,
                (_, None) => false,
                (Shape::Any, Some(_)) | (_, Some(Shape::Any)) => above || left,
                (Shape::Char(a), Some(Shape::Char(b))) => before && *a == b,
                _ => before,
            };
            before = above;
            left = *cell;
        }
    }
    row.last().copied().unwrap_or_default()
}
