use super::cond::source;
use super::{Lint, Severity};
use crate::ast::{Assign, BinaryTest, Command, Lit, ParamExp, SubstForm, TestExpr, WordPart};
use crate::lint::shell::Shell;
use crate::lint::tree::Id;
use crate::lint::words::{expands, is_name};
use crate::token::Token;
use crate::walk::Node;

type Span = (usize, usize);

const NESTED: &str =
    "The name of a variable cannot come from an expansion. Use `${!name}` or an array.";
const QUOTED: &str = "Remove the quotes. A name must follow `${`.";
const FLAGS: &str = "This is not a name of a variable. Flags after `${` work in other shells only.";

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    negations(lint);
    let tree = lint.tree;
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Part(WordPart::Param(param)) if !param.short => expansion(lint, id, param),
            Node::Part(WordPart::Param(param)) => foreign_name(lint, param),
            Node::Assign(assign) if lint.shell == Shell::Bash => assigned(lint, id, assign),
            Node::Test(TestExpr::Binary(test)) => joined(lint, test),
            Node::Elem(_) if lint.shell == Shell::Bash => element(lint, id),
            _ => {}
        }
    }
}

fn joined(lint: &mut Lint<'_, '_>, test: &BinaryTest) {
    let from = test.x.end().offset() as usize;
    let between = lint.tree.text((from, test.y.pos().offset() as usize));
    let (code, message) = match test.op {
        Token::AndAnd => (2108, "`[[ ]]` has no `-a` between tests. Use `&&`."),
        Token::OrOr => (2110, "`[[ ]]` has no `-o` between tests. Use `||`."),
        _ => return,
    };
    if let Some(at) = between.find(['-', '&', '|'])
        && between.get(at..).is_some_and(|text| text.starts_with('-'))
    {
        error(lint, code, (from + at, from + at + 2), message);
    }
}

fn foreign_name(lint: &mut Lint<'_, '_>, param: &ParamExp) {
    let foreign =
        |name: &&Lit| !name.value.is_empty() && !name.value.starts_with(|c: char| c.is_ascii());
    if let Some(name) = param.param.as_ref().filter(foreign) {
        let span = (name.pos.offset() as usize, name.end.offset() as usize);
        error(lint, 2296, span, FLAGS);
    }
}

const fn is_letter(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn letters(text: &str) -> bool {
    text.chars().all(is_letter)
}

fn error(lint: &mut Lint<'_, '_>, code: u16, span: Span, message: &str) {
    lint.span(code, Severity::Error, span, message);
}

fn expansion(lint: &mut Lint<'_, '_>, id: Id, param: &ParamExp) {
    let whole = lint.tree.span(id);
    let start = whole.0 + "${".len();
    let content = lint.tree.text((start, whole.1 - 1));
    let Some(first) = content.chars().next() else {
        return;
    };
    match first {
        _ if is_letter(first) => {
            let name = content.trim_start_matches(is_letter);
            let joined = name.starts_with(['$', '`']) && simple(nested(param));
            if joined {
                error(lint, 2082, whole, NESTED);
            }
        }
        '@' | '*' | '?' | '!' if content.get(1..).is_some_and(|rest| rest.starts_with('(')) => {
            let stop = start + content.find(')').map_or(content.len(), |at| at + 1);
            error(lint, 2301, (start, stop), QUOTED);
        }
        ' ' | '\t' | '\n' | '|' => return,
        '$' | '`' | '"' | '\'' => head(lint, whole, param, content),
        _ => {}
    }
    if lint.shell == Shell::Bash && two_indexes(content) {
        lint.span(2180, Severity::Warning, whole, INDEXES);
    }
}

fn nested(param: &ParamExp) -> &[WordPart] {
    match &param.nested {
        Some(WordPart::Double(double)) => &double.parts,
        _ => &[],
    }
}

fn simple(parts: &[WordPart]) -> bool {
    !parts.is_empty()
        && parts.iter().all(|part| match part {
            WordPart::Lit(lit) => lit.value.chars().all(|c| c.is_alphanumeric() || c == '_'),
            WordPart::Param(_) | WordPart::Cmd(_) => true,
            WordPart::Arithm(part) => !part.bracket,
            _ => false,
        })
}

fn head(lint: &mut Lint<'_, '_>, whole: Span, param: &ParamExp, content: &str) {
    let start = whole.0 + "${".len();
    let parts = nested(param);
    let Some(first) = parts.first() else {
        marked(lint, whole, content);
        return;
    };
    if simple(parts) {
        error(lint, 2082, whole, NESTED);
        return;
    }
    let span = (first.pos().offset() as usize, first.end().offset() as usize);
    match first {
        WordPart::Param(inner) => {
            let text = lint.tree.text((span.0 + 2, span.1 - 1));
            let named = |c: char| c.is_alphanumeric() || c == '_';
            let quoted = text.starts_with(['"', '`']) && expands(nested(inner));
            let changes = !inner.short
                && text.chars().count() > 1
                && text.starts_with(|c| named(c) || "#!@*?-$".contains(c))
                && !text.chars().all(named)
                || quoted;
            let code = if changes { 2299 } else { 2298 };
            error(
                lint,
                code,
                span,
                "Expansions cannot be nested. Use a variable for each step.",
            );
        }
        WordPart::Cmd(part) if part.form == SubstForm::Parens || content.starts_with('`') => {
            error(
                lint,
                2300,
                span,
                "Save the output in a variable before you change it.",
            );
        }
        WordPart::Double(double) => {
            let named = !double.dollar
                && matches!(double.parts.as_slice(), [WordPart::Lit(lit)] if letters(&lit.value));
            error(lint, if named { 2297 } else { 2301 }, span, QUOTED);
        }
        WordPart::Lit(_) if content.starts_with('\'') => {
            let rest = content.get(1..).unwrap_or_default();
            let stop = rest.find('\'').map_or(content.len(), |at| at + 2);
            error(lint, 2301, (start, start + stop), QUOTED);
        }
        WordPart::Lit(_) => {}
        _ => error(lint, 2301, span, QUOTED),
    }
}

fn marked(lint: &mut Lint<'_, '_>, whole: Span, content: &str) {
    let mut chars = content.chars().skip(1);
    if !chars.next().is_some_and(|c| "-?@*#!".contains(c)) {
        return;
    }
    if chars.all(is_letter) {
        error(lint, 2082, whole, NESTED);
    } else {
        let start = whole.0 + "${".len();
        error(
            lint,
            2298,
            (start, start + 2),
            "Expansions cannot be nested. Use a variable for each step.",
        );
    }
}

const INDEXES: &str = "Arrays have one index only. Use an associative array with a joined key.";

fn two_indexes(content: &str) -> bool {
    if !content.contains("][") {
        return false;
    }
    let body = content.strip_prefix(['#', '!']).unwrap_or(content);
    if body.starts_with('$') {
        return false;
    }
    let name = body.trim_start_matches(is_letter);
    let index = if name.len() == body.len() {
        name.get(1..).unwrap_or_default()
    } else {
        name
    };
    if !index.starts_with('[') {
        return false;
    }
    let mut depth = 0_usize;
    let mut last = '[';
    let mut joined = false;
    for c in index.chars().skip(1).take_while(|c| *c != '\n') {
        match c {
            '{' if last == '$' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            '[' if depth == 0 && last == ']' => joined = true,
            ']' if depth == 0 && joined => return true,
            _ => {}
        }
        last = c;
    }
    false
}

fn index_end(text: &str) -> Option<usize> {
    let mut open = 0_usize;
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => _ = chars.next(),
            '[' => open += 1,
            _ if open == 0 => return None,
            ']' if open == 1 => return Some(at + 1),
            ']' => open -= 1,
            _ => {}
        }
    }
    None
}

fn second_index(lint: &mut Lint<'_, '_>, start: usize, text: &str, append: bool) {
    let Some(first) = index_end(text) else {
        return;
    };
    let rest = text.get(first..).unwrap_or_default();
    let Some(second) = index_end(rest) else {
        return;
    };
    let mut after = rest.get(second..).unwrap_or_default();
    while let Some(end) = index_end(after) {
        after = after.get(end..).unwrap_or_default();
    }
    if after.starts_with('=') || (append && after.starts_with("+=")) {
        let from = start + first;
        let span = (from + 1, from + second - 1);
        lint.span(2180, Severity::Warning, span, INDEXES);
    }
}

fn assigned(lint: &mut Lint<'_, '_>, id: Id, assign: &Assign) {
    if assign.index.is_none() {
        return;
    }
    let Some(name) = assign.name.as_ref().filter(|name| is_name(&name.value)) else {
        return;
    };
    let text = source(lint.tree, id);
    let len = name.value.len();
    let start = lint.tree.span(id).0 + len;
    second_index(lint, start, text.get(len..).unwrap_or_default(), true);
}

fn element(lint: &mut Lint<'_, '_>, id: Id) {
    let (start, stop) = lint.tree.span(id);
    let start = start.saturating_sub(1);
    let text = lint.tree.text((start, stop));
    second_index(lint, start, text, false);
}

fn negations(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    if lint.shell == Shell::Ksh {
        return;
    }
    for id in 0..tree.len() {
        let Node::Stmt(stmt) = tree.node(id) else {
            continue;
        };
        if !stmt.negated {
            continue;
        }
        let start = tree.span(id).0;
        let piped = tree
            .parent(id)
            .is_some_and(|parent| match tree.node(parent) {
                Node::Command(Command::Binary(cmd)) => {
                    matches!(cmd.op, Token::Or | Token::OrAnd) && tree.span(parent).0 != start
                }
                _ => false,
            });
        if piped {
            error(
                lint,
                2326,
                (start, start + 1),
                "`!` negates a whole pipeline. Put it in front, or use a group.",
            );
        }
        if lint.shell != Shell::Bash {
            repeated(lint, start);
        }
    }
}

fn repeated(lint: &mut Lint<'_, '_>, start: usize) {
    let mut at = start;
    let blank = [' ', '\t'];
    while let Some(rest) = lint.tree.src.get(at + 1..) {
        let after = rest.trim_start_matches(blank);
        if !after.starts_with('!') {
            return;
        }
        error(
            lint,
            2325,
            (at, at + 1),
            "More than one `!` is not portable. Keep one or none.",
        );
        at += 1 + rest.len() - after.len();
    }
}
