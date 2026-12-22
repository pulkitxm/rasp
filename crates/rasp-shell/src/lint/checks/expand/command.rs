use super::super::super::shell::Shell;
use super::super::super::tree::{Id, advance};
use super::super::super::words::{is_name, literal, part_literal, unescape};
use super::array::brace_parts;
use super::flat::continued;
use super::name::command_span;
use super::tool::base;
use super::{Lint, Severity, mark};
use crate::ast::{Command, Word, WordPart};
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        let Node::Command(Command::Call(call)) = tree.node(id) else {
            continue;
        };
        let builtin = call
            .args
            .first()
            .and_then(literal)
            .is_some_and(|name| name == "builtin");
        let skip = usize::from(builtin);
        let args = call.args.get(skip..).unwrap_or_default();
        let Some(name) = args.first().and_then(literal) else {
            continue;
        };
        if !builtin && base(&name) == "echo" && !matches!(lint.shell, Shell::Dash | Shell::Busybox)
        {
            echo(lint, id, args.get(1..).unwrap_or_default());
        }
        if !builtin && base(&name) == "echo" {
            spaced(lint, id);
        }
        if name == "set" {
            set(lint, id, skip + 1, args.get(1..).unwrap_or_default());
        }
    }
}

fn argument(lint: &Lint<'_, '_>, id: Id, at: usize) -> Id {
    lint.tree.words(id).nth(at).map_or(id, |(word, _)| word)
}

fn set(lint: &mut Lint<'_, '_>, id: Id, at: usize, args: &[Word]) {
    let Some(first) = args.first() else {
        return;
    };
    let named = args.len() > 1
        && first
            .lit()
            .is_some_and(|text| is_name(&unescape(&text, false)));
    let assigns = first
        .parts
        .iter()
        .any(|part| matches!(part, WordPart::Lit(lit) if lit.value.contains('=')))
        && brace_parts(first).is_empty();
    if named || assigns {
        let word = argument(lint, id, at);
        mark(
            lint,
            2121,
            Severity::Warning,
            word,
            "`set` sets the positional parameters, not a variable. Write `name=value`.",
        );
    }
}

fn echo(lint: &mut Lint<'_, '_>, id: Id, args: &[Word]) {
    let escapes: Vec<usize> = args
        .iter()
        .enumerate()
        .filter(|(_, word)| has_escape(&visible_text(word)))
        .map(|(at, _)| at)
        .collect();
    if escapes.is_empty() || has_flag(args, 'e') {
        return;
    }
    let words: Vec<Id> = lint.tree.words(id).skip(1).map(|(word, _)| word).collect();
    for at in escapes {
        if let Some(word) = words.get(at) {
            mark(
                lint,
                2028,
                Severity::Info,
                *word,
                "`echo` may print this escape sequence as text. Use `printf`.",
            );
        }
    }
}

fn spaced(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let spans: Vec<(usize, usize)> = tree
        .words(id)
        .skip(1)
        .map(|(word, _)| tree.span(word))
        .collect();
    let mut place = spans.first().map_or(0, |first| tree.line_start(first.0));
    let mut column = 0;
    let mut measure = |until: usize| {
        for c in tree.text((place, until)).chars() {
            column = if c == '\n' { 0 } else { advance(column, c) };
        }
        place = until;
        column
    };
    let wide = spans.windows(2).any(|pair| {
        let [(started, left), (right, stop)] = pair else {
            return false;
        };
        if tree.text((*started, *left)).contains('\n')
            || tree.text((*right, continued(tree, *stop))).contains('\n')
        {
            return false;
        }
        let gap = tree.text((*left, *right));
        let target = gap.trim_start_matches(['<', '>', '&']);
        let blank = gap.chars().all(|c| c == ' ' || c == '\t')
            || target.len() < gap.len() && !target.contains(['\n', '<', '>']);
        if gap.contains('\t') {
            let before = measure(*left);
            blank && measure(*right) >= before + 4
        } else {
            blank && gap.len() >= 4
        }
    });
    if wide {
        lint.span(
            2291,
            Severity::Info,
            command_span(tree, id),
            "`echo` prints one space for these. Quote the text to keep all of them.",
        );
    }
}

fn has_flag(args: &[Word], flag: char) -> bool {
    args.iter()
        .map(leading_text)
        .take_while(|text| text != "--")
        .any(|text| {
            text.strip_prefix('-').is_some_and(|rest| {
                rest.strip_prefix('-').map_or_else(
                    || rest.contains(flag),
                    |long| long.chars().eq(std::iter::once(flag)),
                )
            })
        })
}

pub(super) fn leading_text(word: &Word) -> String {
    let mut out = String::new();
    for part in &word.parts {
        if let Some(text) = part_literal(part, false) {
            out.push_str(&text);
            continue;
        }
        if let WordPart::Double(double) = part {
            out.extend(
                double
                    .parts
                    .iter()
                    .map_while(|part| part_literal(part, true)),
            );
        }
        break;
    }
    out
}

pub(super) fn ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(
                chars
                    .next()
                    .filter(|next| matches!(next, '\\' | '\''))
                    .unwrap_or(' '),
            ),
            _ => out.push(c),
        }
    }
    out
}

fn visible_part(part: &WordPart) -> String {
    match part {
        WordPart::Single(single) if single.dollar => ansi(&single.value),
        WordPart::Double(double) => double
            .parts
            .iter()
            .filter_map(|part| part_literal(part, true))
            .collect(),
        part => part_literal(part, false).unwrap_or_default(),
    }
}

pub(super) fn visible_text(word: &Word) -> String {
    let braces = brace_parts(word);
    word.parts
        .iter()
        .enumerate()
        .filter(|(at, _)| !braces.hold(*at))
        .map(|(_, part)| visible_part(part))
        .collect()
}

fn has_escape(text: &str) -> bool {
    text.split('\\').skip(1).any(|rest| {
        let mut chars = rest.chars();
        match chars.next() {
            None => false,
            Some('x') => chars.next().is_some_and(|c| c.is_ascii_hexdigit()),
            Some(c) => matches!(
                c,
                'a' | 'b' | 'e' | 'f' | 'n' | 'r' | 't' | 'v' | '0'..='7' | '\''
            ),
        }
    }) || text.contains("\\\\")
}
