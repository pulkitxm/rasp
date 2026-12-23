use std::borrow::Cow;

use super::tree::{Id, Tree};
use crate::ast::{ArithmExpr, Assign, Command, ParamExp, Word, WordPart};
use crate::lexer::MASK;

fn parentheses(text: &str, depth: usize) -> usize {
    text.chars().fold(depth, |depth, c| match c {
        '(' => depth + 1,
        ')' => depth.saturating_sub(1),
        _ => depth,
    })
}

pub(super) fn before_comment(tree: &Tree<'_>, id: Id) -> bool {
    let (start, stop) = tree.span(id);
    let after = stop + gap(tree.src, stop);
    let rest = tree.src.get(after..).unwrap_or_default();
    if !rest.starts_with('#') {
        return false;
    }
    let line = rest.lines().next().unwrap_or_default();
    let word = tree.text((start, stop));
    !['"', '\''].into_iter().any(|quote| {
        let count = line.matches(quote).count();
        word.starts_with(quote) && line.ends_with(quote) && count & 1 == 0
    })
}

pub(super) fn gap(src: &str, start: usize) -> usize {
    let mut at = start;
    while let Some(rest) = src.get(at..) {
        if rest.starts_with([' ', '\t']) {
            at += 1;
        } else if rest.starts_with("\\\n") {
            at += 2;
        } else {
            break;
        }
    }
    at - start
}

pub(super) fn element_depths(tree: &Tree<'_>, array: Id) -> Vec<(Id, usize, usize)> {
    let mut last = tree.span(array).0 + 1;
    let mut depth = 0;
    let mut found = Vec::new();
    for element in tree.children(array) {
        let (start, stop) = tree.span(element);
        let outer = parentheses(tree.src.get(last..start).unwrap_or_default(), depth);
        let value = tree
            .words(element)
            .next()
            .map_or(start, |(word, _)| tree.span(word).0);
        depth = parentheses(tree.src.get(start..value).unwrap_or_default(), outer);
        last = stop;
        found.push((element, outer, depth));
    }
    found
}

pub(super) fn unescape(text: &str, quoted: bool) -> Cow<'_, str> {
    if !text.contains('\\') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\n') => {}
            Some(next) if quoted && !matches!(next, '$' | '`' | '"' | '\\') => {
                out.push('\\');
                out.push(next);
            }
            Some(next) => out.push(next),
            None => out.push('\\'),
        }
    }
    Cow::Owned(out)
}

fn code(text: &str, size: usize, radix: u32) -> Option<(char, &str)> {
    let digits = text.chars().take(size).take_while(|c| c.is_digit(radix));
    let len = digits.count();
    let code = u32::from_str_radix(text.get(..len)?, radix).ok()?;
    Some((char::from_u32(code)?, text.get(len..)?))
}

pub(super) fn decoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('\\') {
        out.push_str(before);
        let mut chars = after.chars();
        let coded = match chars.next() {
            Some('0'..='7') => code(after, 3, 8),
            Some('x') => code(chars.as_str(), 2, 16),
            Some('u') => code(chars.as_str(), 4, 16),
            Some('U') => code(chars.as_str(), 8, 16),
            Some('n') => Some(('\n', chars.as_str())),
            Some('t') => Some(('\t', chars.as_str())),
            _ => None,
        };
        if let Some((c, left)) = coded {
            out.push(c);
            rest = left;
        } else {
            out.push('\\');
            let left = after.strip_prefix('\n').unwrap_or(after);
            rest = left.strip_prefix('\\').unwrap_or(left);
        }
    }
    out.push_str(rest);
    out
}

pub(super) fn part_literal(part: &WordPart, quoted: bool) -> Option<Cow<'_, str>> {
    match part {
        WordPart::Lit(lit) => Some(unescape(&lit.value, quoted)),
        WordPart::Single(single) => Some(Cow::Borrowed(&single.value)),
        WordPart::Double(double) => joined(&double.parts, true),
        _ => None,
    }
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

pub(super) fn literal(word: &Word) -> Option<Cow<'_, str>> {
    joined(&word.parts, false)
}

fn joined(parts: &[WordPart], quoted: bool) -> Option<Cow<'_, str>> {
    match parts {
        [part] => part_literal(part, quoted),
        parts => {
            let mut text = String::new();
            for part in parts {
                text.push_str(&part_literal(part, quoted)?);
            }
            Some(Cow::Owned(text))
        }
    }
}

pub(super) fn param_name(param: &ParamExp) -> Option<&str> {
    let name = param.param.as_ref()?.value.as_str();
    let foreign = |c: char| c == MASK || !c.is_ascii();
    let end = name
        .char_indices()
        .find(|(at, c)| *at > 0 && foreign(*c) || *c == MASK);
    let base = end.map_or(name, |(at, _)| name.get(..at).unwrap_or(name));
    (!base.is_empty()).then_some(base)
}

pub(super) fn indirect(tree: &Tree<'_>, id: Id, param: &ParamExp) -> bool {
    let text = tree.text(tree.span(id));
    let quoted = matches!(&param.nested, Some(WordPart::Double(outer))
        if matches!(outer.parts.first(), Some(WordPart::Double(first)) if expands(&first.parts)));
    text.starts_with("${$") && text != "${$}" || text.starts_with("${`") || quoted
}

pub(super) fn expands(parts: &[WordPart]) -> bool {
    parts.iter().any(|part| match part {
        WordPart::Double(double) => expands(&double.parts),
        WordPart::Param(_) | WordPart::Cmd(_) | WordPart::Arithm(_) => true,
        _ => false,
    })
}

pub(super) fn is_field(param: &ParamExp) -> bool {
    let name = param.param.as_ref();
    name.is_some_and(|name| name.value.contains(MASK))
}

pub(super) fn sole_part(word: &Word) -> Option<&WordPart> {
    let mut parts = word.parts.iter().flat_map(|part| match part {
        WordPart::Double(double) if !double.dollar => double.parts.as_slice(),
        WordPart::Single(single) if !single.dollar && single.value.is_empty() => &[],
        part => std::slice::from_ref(part),
    });
    parts.next().filter(|_| parts.next().is_none())
}

pub(super) fn closes_test(text: &str) -> bool {
    matches!(text, "]" | "]]")
}

fn named_class(rest: &str) -> Option<usize> {
    let name = rest.strip_prefix("[:")?;
    let len = name.find(|c: char| !c.is_alphanumeric())?;
    name.get(len..)?.starts_with(":]").then_some(len + 4)
}

pub(super) fn class_end(text: &str) -> Result<usize, usize> {
    let mut at = 1;
    if text
        .get(at..)
        .is_some_and(|rest| rest.starts_with(['^', '!']))
    {
        at += 1;
    }
    let content = at;
    loop {
        let rest = text.get(at..).unwrap_or_default();
        let c = rest.chars().next().ok_or(at)?;
        if let Some(len) = named_class(rest) {
            at += len;
            continue;
        }
        match c {
            ']' if at > content => return Ok(at + 1),
            '|' | '{' | '}' | '&' | ';' | '<' | '>' | '(' | ')' => return Err(at),
            c if c.is_whitespace() => return Err(at),
            '\\' => at += 1 + rest.chars().nth(1).ok_or(at)?.len_utf8(),
            c => at += c.len_utf8(),
        }
    }
}

pub(super) fn index_stop(src: &str, after: usize) -> usize {
    let rest = src.get(after..).unwrap_or_default();
    let set = ["]=", "]+="]
        .into_iter()
        .filter_map(|end| rest.find(end))
        .min();
    set.or_else(|| rest.find(']'))
        .map_or(after, |at| after + at + 1)
}

pub(super) fn is_name(text: &str) -> bool {
    !text.contains(MASK) && crate::lexer::valid_name(text)
}

pub(super) fn assign_name(assign: &Assign) -> Option<&str> {
    let name = assign.name.as_ref().filter(|_| !split_name(assign))?;
    is_name(&name.value).then_some(name.value.as_str())
}

pub(super) fn compares(assign: &Assign) -> bool {
    let first = assign.value.as_ref().and_then(|word| word.parts.first());
    !assign.append && matches!(first, Some(WordPart::Lit(lit)) if lit.value.starts_with("=="))
}

pub(super) fn split_name(assign: &Assign) -> bool {
    assign.name.as_ref().is_some_and(|name| {
        let len = (name.end.offset() - name.pos.offset()) as usize;
        is_name(&name.value) && len > name.value.len() + 1
    })
}

pub(super) fn command_name(cmd: &Command) -> Option<String> {
    match cmd {
        Command::Call(call) => call.args.first().and_then(literal).map(String::from),
        Command::Decl(decl) => Some(decl.variant.value.clone()),
        Command::Let(_) => Some("let".to_owned()),
        _ => None,
    }
}

pub(super) fn loose_sum(expr: &ArithmExpr) -> bool {
    matches!(expr, ArithmExpr::Word(word) if word.parts.iter().any(|part| {
        matches!(part, WordPart::Lit(lit) if lit.value.contains(MASK))
    }))
}

pub(super) fn plain_command(name: &str) -> bool {
    matches!(name, "exec" | "command" | "builtin" | "run")
}

pub(super) fn brace_spans(word: &Word) -> Vec<(usize, usize)> {
    let mut found: Vec<(usize, usize)> = Vec::new();
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut separators = 0;
    for part in &word.parts {
        let WordPart::Lit(lit) = part else {
            continue;
        };
        let start = lit.pos.offset() as usize;
        let mut last = ' ';
        for (at, c) in lit.value.char_indices() {
            if last == '\\' {
                last = ' ';
                continue;
            }
            match c {
                '{' => open.push((start + at, separators)),
                ',' => separators += 1,
                '.' if last == '.' => separators += 1,
                '}' => {
                    if let Some((from, before)) = open.pop()
                        && separators > before
                    {
                        while found.pop_if(|(start, _)| *start >= from).is_some() {}
                        found.push((from, start + at + 1));
                    }
                }
                _ => {}
            }
            last = c;
        }
    }
    found
}

pub(super) fn outside(spans: &[(usize, usize)], whole: (usize, usize)) -> Vec<(usize, usize)> {
    let mut from = whole.0;
    let mut out = Vec::new();
    let first = spans.partition_point(|(_, stop)| *stop <= whole.0);
    for (start, stop) in spans.iter().skip(first) {
        if *start >= whole.1 {
            break;
        }
        if *start > from {
            out.push((from, *start));
        }
        from = from.max(*stop);
    }
    if from < whole.1 {
        out.push((from, whole.1));
    }
    out
}
