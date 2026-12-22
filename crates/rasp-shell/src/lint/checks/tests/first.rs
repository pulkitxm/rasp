use super::super::expand::array::every_element;
use super::super::expand::name::name_index;
use super::alias::command_span;
use super::cond::{bracket_end, constant, source};
use super::words::flag_text;
use super::{Lint, Severity};
use crate::ast::{Assign, Command, ParamExp, ParamPrefix, Word, WordPart};
use crate::lint::fix::Edit;
use crate::lint::shell::Shell;
use crate::lint::tree::{Id, Tree};
use crate::lint::words::{compares, is_name, param_name, part_literal, split_name, unescape};
use crate::walk::Node;

const SPECIAL: [char; 8] = ['!', '@', '{', '}', '[', '*', '?', '+'];

const EQUALS: &str = "A command cannot start with `=`. A line break or a name may be wrong.";

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Command(Command::Call(call)) => {
                for id in tree.children(id).take(call.assigns.len()) {
                    if matches!(tree.node(id), Node::Assign(assign) if split_name(assign)) {
                        invalid(lint, tree.span(id));
                    }
                    if let Node::Assign(assign) = tree.node(id)
                        && compares(assign)
                    {
                        compared(lint, tree.span(id));
                        if assign.index.is_some() {
                            lint.span(
                                2211,
                                Severity::Warning,
                                tree.span(id),
                                "The shell expands this pattern and runs the first file that matches.",
                            );
                        }
                    }
                }
                let mut words = tree.words(id).skip(name_index(tree, id, call));
                let Some((first, word)) = words.next() else {
                    continue;
                };
                let second = words.next();
                let test = source(tree, first).starts_with('[');
                if test && tree.leads(id) {
                    continue;
                }
                text(lint, first, word);
                assignment(
                    lint,
                    id,
                    first,
                    word,
                    second.is_none() && call.assigns.is_empty(),
                );
                if let Some((second, _)) = second {
                    operator(lint, id, second);
                }
            }
            Node::Command(Command::Let(_)) => {
                if let Some(first) = tree.children(id).next()
                    && source(tree, first).starts_with('=')
                {
                    operator(lint, id, first);
                }
            }
            Node::Command(Command::Decl(decl)) => {
                let first = tree
                    .children(id)
                    .filter(|id| matches!(tree.node(*id), Node::Assign(_)))
                    .nth(decl.assigns.len())
                    .and_then(|first| match tree.node(first) {
                        Node::Assign(assign) if nameless(assign) => Some(first),
                        Node::Assign(assign) if escaped(tree, first, assign) => Some(first),
                        Node::Assign(assign) if assign.name.is_none() => {
                            tree.words(first).next().map(|(word, _)| word)
                        }
                        _ => None,
                    });
                if let Some(first) = first {
                    operator(lint, id, first);
                }
            }
            _ => {}
        }
    }
}

pub(super) fn nameless(assign: &Assign) -> bool {
    assign.append
        && assign
            .name
            .as_ref()
            .is_some_and(|name| name.value.is_empty())
}

pub(super) fn escaped(tree: &Tree<'_>, id: Id, assign: &Assign) -> bool {
    let text = tree.text(tree.span(id));
    assign.name.is_some() && (text.starts_with("\\=") || text.starts_with("\\+="))
}

fn start(text: &str, start: usize) -> usize {
    let escaped = text
        .strip_prefix('\\')
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'));
    start + usize::from(escaped)
}

fn text(lint: &mut Lint<'_, '_>, id: Id, word: &Word) {
    if !word.parts.is_empty() && constant(word).is_some_and(|text| text.is_empty()) {
        lint.at(
            2286,
            Severity::Error,
            id,
            "This runs a command with an empty name.",
        );
        return;
    }
    let mut parts = word.parts.iter().flat_map(|part| match part {
        WordPart::Double(double) => double.parts.as_slice(),
        _ => std::slice::from_ref(part),
    });
    let blank = parts.any(|part| match part {
        WordPart::Lit(lit) => lit.value.replace("\\\n", "").contains(['\n', '\t']),
        WordPart::Single(single) if single.dollar => ansi_blank(&single.value),
        WordPart::Single(single) => single.value.contains(['\n', '\t']),
        _ => false,
    });
    let mut whole = String::new();
    flag_text(&word.parts, &mut whole);
    if blank && !whole.ends_with(|c| " /.,#%()[]{}<>\"'\\".contains(c)) {
        lint.at(
            2289,
            Severity::Error,
            id,
            "The name of this command contains a tab or a line break. A quote may be wrong.",
        );
    }
}

fn ansi_blank(text: &str) -> bool {
    let mut rest = text;
    while let Some(at) = rest.find(['\\', '\n', '\t']) {
        rest = rest.get(at..).unwrap_or_default();
        let Some(escaped) = rest.strip_prefix('\\') else {
            return true;
        };
        let digits = escaped.trim_start_matches('0');
        let hex = escaped.strip_prefix('x').map(|hex| {
            let len = hex
                .bytes()
                .take(2)
                .take_while(u8::is_ascii_hexdigit)
                .count();
            u8::from_str_radix(hex.get(..len).unwrap_or_default(), 16).unwrap_or_default()
        });
        if escaped.starts_with(['n', 't'])
            || (digits.starts_with("12") || digits.starts_with("11"))
            || matches!(hex, Some(9 | 10))
        {
            return true;
        }
        let skip = escaped.chars().next().map_or(0, char::len_utf8);
        rest = escaped.get(skip..).unwrap_or_default();
    }
    false
}

fn operator(lint: &mut Lint<'_, '_>, call: Id, id: Id) {
    let tree = lint.tree;
    let raw = source(tree, id);
    let end = chunk_end(raw, 0);
    let text = unescape(raw.get(..end).unwrap_or_default(), false);
    if text.starts_with("====") {
        return;
    }
    if text.starts_with("==") {
        lint.span(
            2284,
            Severity::Error,
            command_span(tree, call),
            "This runs a command. Use `[ x = y ]` to compare, or `x=y` to assign.",
        );
    } else if text.starts_with('=') {
        let from = tree.span(id).0;
        lint.span(
            2283,
            Severity::Error,
            (from, lint.tree.joined(from + end)),
            "This runs a command. Remove the spaces to assign, or use `[ ]` to compare.",
        );
    } else if raw.starts_with("+=") || raw.starts_with("\\+=") {
        lint.span(
            2285,
            Severity::Error,
            command_span(tree, call),
            "This runs a command. Remove the spaces around `+=` to assign.",
        );
    }
}

pub(super) fn chunk_end(raw: &str, from: usize) -> usize {
    let rest = raw.get(from..).unwrap_or_default();
    let mut chars = rest.char_indices().map(|(at, c)| (from + at, c));
    while let Some((at, c)) = chars.next() {
        if c == '\\' {
            _ = chars.next();
        } else if SPECIAL.contains(&c) || "$\"'`(<>".contains(c) {
            return at;
        }
    }
    raw.len()
}

struct Target<'w> {
    before: &'w [WordPart],
    text: String,
    append: bool,
    compares: bool,
    stop: usize,
}

fn outer_equals(text: &str) -> Option<usize> {
    let mut at = 0;
    loop {
        let rest = text.get(at..)?;
        let next = rest.find(['=', '['])?;
        let found = rest.get(next..)?;
        if found.starts_with('=') {
            return Some(at + next);
        }
        at += next + bracket_end(found).unwrap_or(1);
    }
}

fn target(word: &Word) -> Option<Target<'_>> {
    let (index, lit, at) = word
        .parts
        .iter()
        .enumerate()
        .find_map(|(index, part)| match part {
            WordPart::Lit(lit) => outer_equals(&lit.value).map(|at| (index, lit, at)),
            _ => None,
        })?;
    let text = unescape(lit.value.get(..at)?.trim_end_matches('\\'), false);
    let escaped = lit.value.get(..at)?.ends_with('\\');
    let append = text.ends_with('+') && !escaped;
    Some(Target {
        before: word.parts.get(..index)?,
        text: text
            .strip_suffix('+')
            .filter(|_| append)
            .unwrap_or(&text)
            .to_owned(),
        append,
        compares: lit.value.get(at..).is_some_and(|text| {
            let piece = text.get(..chunk_end(text, 0)).unwrap_or_default();
            piece.replace('\\', "").contains("==")
        }),
        stop: lit.end.offset() as usize,
    })
}

fn assignment(lint: &mut Lint<'_, '_>, call: Id, id: Id, word: &Word, alone: bool) {
    let Some(target) = target(word) else {
        return;
    };
    let tree = lint.tree;
    let raw = source(tree, id);
    let plain = unescape(raw, false);
    let word_span = (start(raw, tree.span(id).0), tree.joined(tree.span(id).1));
    let bare = tree.leads(call);
    if !bare && plain.starts_with('!') {
        invalid(lint, word_span);
        return;
    }
    if let Some(rest) = plain.strip_prefix('!') {
        if rest.starts_with('=') {
            let span = (word_span.0 + 1, word_span.1);
            lint.span(2275, Severity::Error, span, EQUALS);
        }
        return;
    }
    let signed = raw.starts_with("\\+") && !target.text.is_empty() && !target.append;
    let added = raw.starts_with("\\+=") && !raw.starts_with("\\+==");
    if (raw.starts_with("\\\\") || signed || added) && target.before.is_empty() {
        invalid(lint, word_span);
        return;
    }
    if raw.starts_with("\\+==") {
        compared(lint, word_span);
        return;
    }
    if target.before.is_empty() && (target.text.is_empty() || raw.starts_with("+\\=")) {
        border(lint, call, id, &plain, alone);
        return;
    }
    if plain.starts_with('-')
        && target.before.is_empty()
        && !target.append
        && !target.text.contains(SPECIAL)
    {
        return;
    }
    if target.compares {
        compared(lint, word_span);
        return;
    }
    match target.before {
        [] => literal_target(lint, &target, word_span, lint.depth(id) + 1),
        [part @ WordPart::Param(param)] if target.text.is_empty() => {
            let span = (part.pos().offset() as usize, part.end().offset() as usize);
            param_target(lint, param, span, word_span, lint.depth(id) + 1);
        }
        _ => mixed_target(lint, &target, word_span),
    }
}

fn compared(lint: &mut Lint<'_, '_>, span: (usize, usize)) {
    lint.span(
        2272,
        Severity::Error,
        span,
        "This does not compare anything. Use `[ x = y ]`.",
    );
}

fn border(lint: &mut Lint<'_, '_>, call: Id, id: Id, text: &str, alone: bool) {
    if !text.starts_with("===") {
        lint.at(2275, Severity::Error, id, EQUALS);
    } else if alone && (4..=12).contains(&text.len()) && text.trim_start_matches('=').is_empty() {
        lint.at(
            2273,
            Severity::Error,
            id,
            "This line of `=` runs as a command. It may be left from a merge.",
        );
    } else {
        lint.span(
            2274,
            Severity::Error,
            command_span(lint.tree, call),
            "This line runs as a command. Start it with `#` to make it a comment.",
        );
    }
}

fn zero(lint: &mut Lint<'_, '_>, span: (usize, usize), edit: Edit) {
    let (code, message) = match lint.shell {
        Shell::Bash => (2277, "`$0` cannot change this way. Set `BASH_ARGV0`."),
        Shell::Ksh => (2278, "ksh cannot change `$0`."),
        Shell::Dash | Shell::Busybox => (2279, "This shell cannot change `$0`."),
        Shell::Sh => (2280, "A portable script cannot change `$0`."),
    };
    let fix = if code == 2277 { vec![edit] } else { Vec::new() };
    lint.fixable(code, Severity::Error, span, message, fix);
}

fn positional(lint: &mut Lint<'_, '_>, span: (usize, usize)) {
    lint.span(
        2270,
        Severity::Error,
        span,
        "Positional parameters change with `set -- first second`.",
    );
}

fn invalid(lint: &mut Lint<'_, '_>, span: (usize, usize)) {
    lint.span(
        2276,
        Severity::Error,
        span,
        "This runs a command, because the text before `=` is not a valid name.",
    );
}

fn indirect(lint: &mut Lint<'_, '_>, span: (usize, usize)) {
    lint.span(
        2271,
        Severity::Error,
        span,
        "The name of a variable cannot come from an expansion. Use `declare`, `read` or an array.",
    );
}

fn literal_target(
    lint: &mut Lint<'_, '_>,
    target: &Target<'_>,
    word: (usize, usize),
    depth: usize,
) {
    let text = target.text.as_str();
    let chunk = (word.0, lint.tree.joined(target.stop));
    if text.len() < 3 && text.chars().all(|c| c.is_ascii_digit()) && !target.append {
        if text == "0" {
            zero(lint, chunk, Edit::head(chunk.0, 1, "BASH_ARGV0", depth));
        } else {
            positional(lint, chunk);
        }
    } else if is_name(text.trim_start_matches(|c: char| c.is_ascii_digit()))
        && !is_name(text)
        && !target.append
    {
        lint.span(
            2282,
            Severity::Error,
            word,
            "The name of a variable cannot start with a digit.",
        );
    } else if (joined(text) && !target.append && !is_name(text))
        || (target.append && is_name(text) && !lint.tree.text(word).contains("\\+="))
    {
        indirect(lint, word);
    } else {
        invalid(lint, word);
    }
}

fn param_target(
    lint: &mut Lint<'_, '_>,
    param: &ParamExp,
    span: (usize, usize),
    word: (usize, usize),
    depth: usize,
) {
    let name = param_name(param).unwrap_or_default();
    let changed = param.slice.is_some()
        || param.repl.is_some()
        || param.names.is_some()
        || param.exp.is_some();
    if param.prefix == ParamPrefix::Length || name == "#" {
        invalid(lint, word);
    } else if changed || param.prefix != ParamPrefix::None {
        indirect(lint, span);
    } else if name == "0" {
        zero(
            lint,
            span,
            Edit::tail(span.1, span.1 - span.0, "BASH_ARGV0", depth),
        );
    } else if !name.is_empty() && name.chars().all(|c| c.is_ascii_digit()) {
        positional(lint, span);
    } else if is_name(name) {
        let fix = if lint.tree.text(span).starts_with("${") {
            vec![
                Edit::head(span.0, 2, "", depth),
                Edit::tail(span.1, 1, "", depth),
            ]
        } else {
            vec![Edit::head(span.0, 1, "", depth)]
        };
        lint.fixable(
            2281,
            Severity::Error,
            span,
            "The left side of an assignment has no `$`.",
            fix,
        );
    } else {
        indirect(lint, span);
    }
}

fn joined(text: &str) -> bool {
    let letters = |text: &str| text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let (start, rest) = text.split_once('+').unwrap_or((text, ""));
    !start.is_empty()
        && !start.starts_with(|c: char| c.is_ascii_digit())
        && letters(start)
        && letters(rest)
}

fn mixed_target(lint: &mut Lint<'_, '_>, target: &Target<'_>, word: (usize, usize)) {
    let mut name = String::new();
    for part in target.before {
        match part {
            WordPart::Double(double) if double.dollar => name.push('_'),
            WordPart::Single(single) if single.dollar => name.push('_'),
            WordPart::Double(_) | WordPart::Single(_) | WordPart::Glob(_) => name.push('"'),
            WordPart::Param(param) if every_element(lint.tree, param) => name.push('"'),
            _ => name.push_str(part_literal(part, false).as_deref().unwrap_or("_")),
        }
    }
    let twice = name.contains('+');
    name.push_str(&target.text);
    if target.append {
        name.push('+');
    }
    if !twice && joined(&name) {
        indirect(lint, word);
    } else {
        invalid(lint, word);
    }
}
