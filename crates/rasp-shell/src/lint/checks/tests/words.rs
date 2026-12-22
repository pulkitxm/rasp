use std::collections::{HashMap, HashSet};

use super::compare::wrapper;
use super::cond::{
    Operand, Piece, bracket_end, chunk, constant, is_brace, is_glob, pieces, skeleton, source,
};
use super::first::{chunk_end, escaped, nameless};
use super::{Lint, Severity};
use crate::ast::{ArrayExpr, Assign, Command, DeclClause, Lit, SubstForm, Word, WordPart};
use crate::lexer::is_number;
use crate::lint::fix::Edit;
use crate::lint::shell::Shell;
use crate::lint::tree::{Id, Tree};
use crate::lint::words::{assign_name, brace_spans, is_name, literal, param_name, part_literal};
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let integers = integers(tree);
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Command(Command::Call(_)) => call(lint, id),
            Node::Command(Command::Let(_)) => {
                let args: Vec<_> = tree.children(id).collect();
                for arg in &args {
                    sum_equals(lint, *arg);
                }
                trailing_bracket(lint, &args);
            }
            Node::Command(Command::Decl(decl)) => declaration(lint, id, decl),
            Node::Array(array) => elements(lint, id, array),
            Node::Assign(assign) => append(lint, &integers, id, assign),
            Node::Word(word) => braces(lint, id, word),
            _ => {}
        }
    }
}

pub(super) fn arguments<'a>(tree: &Tree<'a>, id: Id) -> (Option<String>, Vec<Operand<'a>>) {
    let mut words = tree.words(id).map(|(id, word)| Operand { id, word });
    let mut name = None;
    for word in words.by_ref() {
        name = constant(word.word);
        if !name.as_deref().is_some_and(wrapper) {
            break;
        }
    }
    (name, words.collect())
}

fn command_name(tree: &Tree<'_>, id: Id) -> Option<String> {
    tree.words(id)
        .map(|(_, word)| constant(word))
        .find(|name| !name.as_deref().is_some_and(wrapper))
        .flatten()
}

fn call(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let all: Vec<Operand<'_>> = tree
        .words(id)
        .map(|(id, word)| Operand { id, word })
        .collect();
    let ids: Vec<_> = all.iter().map(|word| word.id).collect();
    trailing_bracket(lint, &ids);
    let (name, args) = arguments(tree, id);
    match name.as_deref() {
        Some("cp") => copy(lint, &args),
        Some("read") => read(lint, &args),
        Some("alias") => {
            let first = all.first().and_then(|first| constant(first.word));
            if first.is_some_and(|first| first != "command") {
                aliases(lint, &args);
            }
            let spans: Vec<_> = args.iter().map(|arg| lint.tree.span(arg.id)).collect();
            lone_equals(lint, &spans);
        }
        Some(name) if name.rsplit('/').next() == Some("expr") => {
            let first = all.first().and_then(|first| constant(first.word));
            if first.is_some_and(|first| first == name) {
                expr(lint, &args);
            }
        }
        _ => {}
    }
}

fn trailing_bracket(lint: &mut Lint<'_, '_>, args: &[Id]) {
    let Some(last) = args.last() else {
        return;
    };
    let open = match source(lint.tree, *last) {
        "]" | "\\]" => "[",
        "]]" => "[[",
        _ => return,
    };
    let balanced = args.iter().any(|id| {
        let text = match lint.tree.node(*id) {
            Node::Word(word) => constant(word),
            _ => None,
        };
        text.is_some_and(|text| text == open) || source(lint.tree, *id) == open
    });
    let test = args.first().is_some_and(|first| {
        let bare = lint.tree.parent(*first).is_some_and(|id| {
            matches!(lint.tree.node(id), Node::Command(Command::Call(_))) && lint.tree.leads(id)
        });
        let first = source(lint.tree, *first);
        first == "[" || (bare && first.starts_with('['))
    });
    if !balanced && !test {
        lint.at(
            2171,
            Severity::Warning,
            *last,
            "This bracket closes nothing. The opening one is missing.",
        );
    }
}

fn copy(lint: &mut Lint<'_, '_>, args: &[Operand<'_>]) {
    for arg in args {
        let mut text = String::new();
        flag_text(&arg.word.parts, &mut text);
        if text == "--" {
            return;
        }
        if text.starts_with('-') && !text.starts_with("--") && text.contains('r') {
            let span = lint.tree.span(arg.id);
            let plain = matches!(arg.word.parts.as_slice(), [WordPart::Lit(_)]);
            let flag = lint.tree.text(span).find('r').filter(|_| plain);
            let fix = flag.map(|at| Edit::head(span.0 + at, 1, "R", lint.depth(arg.id)));
            let fix = fix.into_iter().collect();
            lint.fixable(
                2336,
                Severity::Warning,
                lint.tree.span(arg.id),
                "`cp -r` handles special files in a way that differs between systems. Use `cp -R`.",
                fix,
            );
            return;
        }
    }
}

pub(super) fn flag_text(parts: &[WordPart], out: &mut String) {
    for part in parts {
        match part {
            WordPart::Double(double) => flag_text(&double.parts, out),
            _ => out.push_str(part_literal(part, false).as_deref().unwrap_or("$")),
        }
    }
}

fn read(lint: &mut Lint<'_, '_>, args: &[Operand<'_>]) {
    for arg in args {
        let indexed = arg.word.parts.iter().any(|part| match part {
            WordPart::Lit(lit) => has_index(&lit.value),
            _ => false,
        });
        if indexed {
            lint.at(
                2313,
                Severity::Warning,
                arg.id,
                "Without quotes, the index is a file name pattern. Quote the whole name.",
            );
        }
    }
}

fn has_index(text: &str) -> bool {
    let mut rest = text;
    while rest.contains(']')
        && let Some(at) = rest.find('[')
    {
        rest = rest.get(at..).unwrap_or_default();
        if bracket_end(rest).is_some() {
            return true;
        }
        rest = rest.get(1..).unwrap_or_default();
    }
    false
}

fn aliases(lint: &mut Lint<'_, '_>, args: &[Operand<'_>]) {
    for arg in args {
        let assigns = arg.word.parts.iter().any(|part| match part {
            WordPart::Lit(lit) => lit.value.contains('='),
            WordPart::Double(double) => double
                .parts
                .iter()
                .any(|part| matches!(part, WordPart::Lit(lit) if lit.value.contains('='))),
            WordPart::Single(single) => single.value.contains('='),
            _ => false,
        });
        if assigns && let Some(span) = first_expansion(arg.word) {
            lint.span(
                2139,
                Severity::Warning,
                span,
                "This expands when the alias is defined, not when it is used. Use single quotes.",
            );
        }
    }
}

fn first_expansion(word: &Word) -> Option<(usize, usize)> {
    let whole = |part: &WordPart| (part.pos().offset() as usize, part.end().offset() as usize);
    let braces = brace_spans(word);
    word.parts.iter().find_map(|part| {
        let span = whole(part);
        let brace = braces
            .iter()
            .find(|(from, to)| *to > span.0 && *from < span.1);
        let found = match part {
            WordPart::Double(double) => double
                .parts
                .iter()
                .find(|part| !matches!(part, WordPart::Lit(_)))
                .map(whole),
            WordPart::Lit(lit) => {
                first_glob(&lit.value).map(|(from, to)| (span.0 + from, span.0 + to))
            }
            WordPart::Single(_) => None,
            _ => Some(span),
        };
        match (brace, found) {
            (Some(brace), Some(found)) => Some(*brace.min(&found)),
            (brace, found) => found.or_else(|| brace.copied()),
        }
    })
}

fn first_glob(text: &str) -> Option<(usize, usize)> {
    let mut at = 0;
    for piece in pieces(text) {
        let rest = text.get(at..)?;
        match piece {
            Piece::Text(text) => at += text.len(),
            Piece::Any => return Some((at, at + 1)),
            Piece::One => {
                let size = if rest.starts_with('[') {
                    bracket_end(rest)?
                } else {
                    1
                };
                return Some((at, at + size));
            }
            Piece::Brace => return None,
        }
    }
    None
}

fn expr(lint: &mut Lint<'_, '_>, args: &[Operand<'_>]) {
    if let [_, op, _] = args {
        if source(lint.tree, op.id) == "*" {
            lint.at(
                2304,
                Severity::Error,
                op.id,
                "The shell replaces this star with file names. Escape it with a backslash.",
            );
        }
        return;
    }
    let length = args.len() == 2
        && args
            .first()
            .and_then(|arg| constant(arg.word))
            .is_some_and(|text| text == "length");
    let args = match args {
        [_, last] if !length => std::slice::from_ref(last),
        _ if args.len() < 4 && !length => return,
        _ => args,
    };
    for arg in args {
        if is_glob(arg.word) {
            lint.at(
                2306,
                Severity::Warning,
                arg.id,
                "The shell replaces this pattern with file names. Quote it.",
            );
        }
    }
}

fn lone_equals(lint: &mut Lint<'_, '_>, spans: &[(usize, usize)]) {
    for (start, stop) in spans.iter().copied() {
        let text = lint.tree.text((start, stop));
        let stop = if text.starts_with('=') || text.starts_with("\\=") || text.starts_with("\\+=") {
            start + chunk_end(text, 0)
        } else if text.starts_with("+=") {
            start + 1
        } else {
            continue;
        };
        spaced(lint, (start, stop));
    }
}

fn sum_equals(lint: &mut Lint<'_, '_>, id: Id) {
    let text = source(lint.tree, id);
    let from = lint.tree.span(id).0;
    let mut at = 0;
    while at <= text.len() {
        let stop = chunk_end(text, at);
        let part = text.get(at..stop).unwrap_or_default();
        let first = at == 0 || stop == text.len() && part == "=";
        let last = stop == text.len();
        if (first && part.starts_with('=')) || (last && part.ends_with('=')) {
            spaced(lint, (from + at, from + stop));
            return;
        }
        at = stop + 1;
    }
}

fn spaced(lint: &mut Lint<'_, '_>, span: (usize, usize)) {
    lint.span(
        2290,
        Severity::Error,
        span,
        "An assignment has no spaces around the equals sign.",
    );
}

fn declaration(lint: &mut Lint<'_, '_>, id: Id, decl: &DeclClause) {
    let tree = lint.tree;
    let children: Vec<Id> = tree
        .children(id)
        .filter(|id| matches!(tree.node(*id), Node::Assign(_)))
        .skip(decl.assigns.len())
        .collect();
    for id in &children {
        if matches!(tree.node(*id), Node::Assign(assign) if nameless(assign)) {
            let start = tree.span(*id).0;
            spaced(lint, (start, start + 1));
        }
        if matches!(tree.node(*id), Node::Assign(assign) if escaped(tree, *id, assign)) {
            lone_equals(lint, &[tree.span(*id)]);
        }
    }
    let words: Vec<Operand<'_>> = children
        .iter()
        .filter(|id| matches!(tree.node(**id), Node::Assign(assign) if assign.name.is_none()))
        .filter_map(|id| tree.words(*id).next())
        .map(|(id, word)| Operand { id, word })
        .collect();
    let spans: Vec<_> = words.iter().map(|word| tree.span(word.id)).collect();
    lone_equals(lint, &spans);
    if let Some(last) = children.last()
        && matches!(tree.node(*last), Node::Assign(assign) if assign.name.is_none())
    {
        let ids: Vec<_> = words.iter().map(|word| word.id).collect();
        trailing_bracket(lint, &ids);
    }
    early_uses(lint, &children);
}

fn early_uses(lint: &mut Lint<'_, '_>, children: &[Id]) {
    let tree = lint.tree;
    let mut set = HashMap::new();
    for id in children {
        let mut used: Vec<&Lit> = tree
            .within(*id)
            .filter_map(|id| mentioned(tree, id))
            .filter_map(|name| set.remove(name))
            .collect();
        used.sort_unstable_by_key(|name| name.pos.offset());
        if let Node::Assign(assign) = tree.node(*id)
            && let Some(name) = assign.name.as_ref().filter(|_| !assign.naked)
        {
            _ = set.insert(name.value.as_str(), name);
        }
        for name in used {
            let start = name.pos.offset() as usize;
            let stop = tree
                .src
                .get(start..)
                .and_then(|text| text.find(['=', '+']))
                .map_or(start, |len| start + len);
            lint.span(
                2318,
                Severity::Warning,
                (start, stop),
                "The same command uses this variable again, before the new value is set. Use two commands.",
            );
        }
    }
}

fn mentioned<'a>(tree: &Tree<'a>, id: Id) -> Option<&'a str> {
    match tree.node(id) {
        Node::Part(WordPart::Param(param)) => param_name(param),
        Node::Word(word) => {
            let index = matches!(tree.node(tree.parent(id)?), Node::Arithm(_));
            crate::lint::flow::arithm_name(word).filter(|_| index)
        }
        _ => None,
    }
}

fn elements(lint: &mut Lint<'_, '_>, id: Id, array: &ArrayExpr) {
    let comma = array
        .elems
        .iter()
        .filter_map(|elem| elem.value.as_ref())
        .any(|word| {
            pieces(&skeleton(word))
                .iter()
                .any(|piece| matches!(piece, Piece::Text(text) if text.contains(',')))
        });
    if comma {
        lint.at(
            2054,
            Severity::Warning,
            id,
            "Spaces separate the elements of an array, not commas.",
        );
    }
    for elem in &array.elems {
        let at = elem
            .index
            .as_ref()
            .map(|index| index.end().offset() as usize);
        let set = at.filter(|at| {
            let rest = lint.tree.src.get(*at..).unwrap_or_default();
            rest.trim_start_matches(|c| c != ']').starts_with("]=")
        });
        if let Some(at) = set {
            empty_element(lint, at);
        } else if let Some(word) = &elem.value {
            literal_equals(lint, word, lint.depth(id) + 2);
        }
    }
}

fn empty_element(lint: &mut Lint<'_, '_>, index: usize) {
    let rest = lint.tree.src.get(index..).unwrap_or_default();
    let Some(at) = rest.find('=') else {
        return;
    };
    let empty = rest
        .get(at + 1..)
        .is_some_and(|rest| rest.starts_with([' ', '\t', '\n', ')']));
    if empty {
        lint.span(
            2192,
            Severity::Warning,
            (index + at + 1, index + at + 1),
            "This element has no value. Remove the space after the equals sign, or write `\"\"`.",
        );
    }
}

fn literal_equals(lint: &mut Lint<'_, '_>, word: &Word, depth: usize) {
    for part in &word.parts {
        let WordPart::Lit(lit) = part else {
            continue;
        };
        if !lit.value.contains('=') {
            continue;
        }
        let start = lit.pos.offset() as usize;
        let stop = lit.end.offset() as usize;
        let text = lint.tree.src.get(start..stop).unwrap_or_default();
        if let Some((from, to)) = chunk(text, |text| {
            text.trim_start_matches(|c: char| c.is_ascii_digit())
                .starts_with('=')
        }) {
            let fix = Edit::quote((start + from, start + to), depth);
            lint.fixable(
                2191,
                Severity::Warning,
                (start + from, start + to),
                "This equals sign is plain text. Write `[index]=value` without spaces to set an element.", fix);
            return;
        }
    }
}

fn enclosing(tree: &Tree<'_>, id: Id) -> Id {
    tree.ancestors(id)
        .find(|id| matches!(tree.node(*id), Node::Command(Command::Func(_))))
        .unwrap_or_default()
}

fn in_subshell(tree: &Tree<'_>, id: Id) -> bool {
    tree.ancestors(id)
        .any(|id| matches!(tree.node(id), Node::Command(Command::Subshell(_))))
}

fn integers<'a>(tree: &Tree<'a>) -> HashSet<(&'a str, Id)> {
    let mut names = HashSet::new();
    for id in 0..tree.len() {
        let Node::Command(Command::Decl(decl)) = tree.node(id) else {
            continue;
        };
        let flagged = decl.args.iter().any(|assign| {
            assign.name.is_none()
                && assign.value.as_ref().and_then(literal).is_some_and(|text| {
                    text.starts_with('-') && !text.starts_with("--") && text.contains('i')
                })
        });
        if !flagged || decl.variant.value == "export" || in_subshell(tree, id) {
            continue;
        }
        let owner = enclosing(tree, id);
        for assign in &decl.args {
            let quoted = assign.value.as_ref().and_then(crate::lint::flow::plain);
            let name = assign_name(assign).or_else(|| quoted.filter(|name| is_name(name)));
            names.extend(name.map(|name| (name, owner)));
        }
    }
    names
}

fn append(lint: &mut Lint<'_, '_>, integers: &HashSet<(&str, Id)>, id: Id, assign: &Assign) {
    let tree = lint.tree;
    let (Some(name), Some(value)) = (&assign.name, &assign.value) else {
        return;
    };
    let number = match value.parts.as_slice() {
        [WordPart::Lit(lit)] => is_number(&crate::lint::words::unescape(&lit.value, false)),
        [WordPart::Param(param)] if param.simple() => {
            param_name(param).is_some_and(|name| matches!(name, "#" | "$" | "!" | "?"))
                || tree.within(id).any(|id| lint.flow.may_count(id))
        }
        _ => false,
    };
    if !assign.append || !number {
        return;
    }
    let declared = tree.parent(id).is_some_and(|id| match tree.node(id) {
        Node::Command(Command::Decl(decl)) => {
            decl.variant.value != "export" && decl.args.iter().any(|arg| std::ptr::eq(arg, assign))
        }
        _ => false,
    });
    let integer = [enclosing(tree, id), 0]
        .iter()
        .any(|owner| integers.contains(&(name.value.as_str(), *owner)));
    if declared || integer {
        return;
    }
    let start = name.pos.offset() as usize;
    let stop = tree
        .src
        .get(start..value.pos().offset() as usize)
        .and_then(|text| text.rfind("+="))
        .map_or(start, |len| start + len);
    lint.span(
        2324,
        Severity::Warning,
        (start, stop),
        "This adds text to the end, not a number. Use `(( x += 1 ))` to add.",
    );
}

struct Open {
    at: usize,
    text: String,
}

fn brace_ranges(tree: &Tree<'_>, word: &Word) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    let add = |open: &mut Vec<Open>, text: &str| {
        if let Some(top) = open.last_mut() {
            top.text.push_str(text);
        }
    };
    for part in &word.parts {
        let (start, stop) = (part.pos().offset() as usize, part.end().offset() as usize);
        if !matches!(part, WordPart::Lit(_)) {
            add(&mut open, &marks(part, false));
            continue;
        }
        let text = tree.src.get(start..stop).unwrap_or_default();
        let mut chars = text.char_indices();
        while let Some((at, c)) = chars.next() {
            match c {
                '\\' => {
                    _ = chars.next();
                    add(&mut open, "\\");
                }
                '{' => open.push(Open {
                    at: start + at,
                    text: String::new(),
                }),
                '}' => {
                    if let Some(top) = open.pop()
                        && (top.text.contains("..$") || top.text.contains("$.."))
                    {
                        found.push((top.at, start + at + 1));
                    }
                }
                _ => add(&mut open, c.encode_utf8(&mut [0; 4])),
            }
        }
    }
    found
}

fn marks(part: &WordPart, quoted: bool) -> String {
    match part {
        WordPart::Lit(lit) if quoted => lit.value.replace("\\$", ""),
        WordPart::Lit(lit) => lit.value.clone(),
        WordPart::Single(single) => single.value.clone(),
        WordPart::Double(double) => double.parts.iter().map(|part| marks(part, true)).collect(),
        WordPart::Param(_) => "$".to_owned(),
        WordPart::Arithm(part) if !part.bracket => "$".to_owned(),
        WordPart::Cmd(part) if part.form == SubstForm::Parens => "$".to_owned(),
        _ => "\\".to_owned(),
    }
}

fn braces(lint: &mut Lint<'_, '_>, id: Id, word: &Word) {
    let tree = lint.tree;
    if lint.shell != Shell::Bash || !is_brace(word) {
        return;
    }
    let mut eval = false;
    for outer in tree.ancestors(id) {
        match tree.node(outer) {
            Node::Part(_) | Node::Heredoc(_) | Node::Arithm(_) => return,
            Node::Command(Command::Call(_)) => {
                let lone = tree
                    .words(outer)
                    .next()
                    .is_some_and(|(first, _)| first == id);
                if lone {
                    return;
                }
                break;
            }
            Node::Stmt(_) | Node::Command(_) => break,
            _ => {}
        }
    }
    if let Some(call) = tree
        .ancestors(id)
        .find(|id| matches!(tree.node(*id), Node::Stmt(_)))
        .and_then(|id| {
            tree.children(id)
                .find(|id| matches!(tree.node(*id), Node::Command(Command::Call(_))))
        })
    {
        eval = command_name(tree, call).as_deref() == Some("eval");
    }
    for span in brace_ranges(tree, word) {
        if eval {
            lint.span(
                2175,
                Severity::Style,
                span,
                "Quote this range, so that `eval` sees the final text.",
            );
        } else {
            lint.span(
                2051,
                Severity::Warning,
                span,
                "Ranges in braces expand before variables do. Use `seq` or a C-style loop.",
            );
        }
    }
}
