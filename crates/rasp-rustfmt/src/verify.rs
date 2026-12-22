use crate::syntax::lexer::{FrontmatterAllowed, LiteralKind, TokenKind, strip_shebang, tokenize};
use crate::syntax::session::{Edition, current_edition};

#[derive(Clone, Debug, PartialEq)]
enum Node<'a> {
    Leaf(&'a str),
    Group(&'a str, Vec<Self>),
}

use Node::{Group, Leaf};

struct Source<'a> {
    nodes: Vec<Node<'a>>,
    comments: Vec<String>,
}

pub(crate) fn changed_token(before: &str, after: &str) -> Option<String> {
    let after = &after.replace("\r\n", "\n");
    let (Some(mut before), Some(mut after)) = (read(before), read(after)) else {
        return Some("unbalanced delimiters".to_owned());
    };
    before.comments.sort_unstable();
    after.comments.sort_unstable();
    let mut before_tokens = Vec::new();
    let mut after_tokens = Vec::new();
    flatten(&normalize(before.nodes, Place::Other), &mut before_tokens);
    flatten(&normalize(after.nodes, Place::Other), &mut after_tokens);
    first_difference(&before_tokens, &after_tokens)
        .or_else(|| first_difference(&before.comments, &after.comments))
}

fn first_difference<T: AsRef<str> + PartialEq>(before: &[T], after: &[T]) -> Option<String> {
    let index = before
        .iter()
        .zip(after)
        .position(|(before, after)| before != after)
        .unwrap_or_else(|| before.len().min(after.len()));
    let changed = before.get(index).or_else(|| after.get(index))?;
    Some(changed.as_ref().to_owned())
}

fn flatten<'a>(nodes: &[Node<'a>], out: &mut Vec<&'a str>) {
    for node in nodes {
        match node {
            Leaf(text) => out.push(text),
            Group(open, inner) => {
                out.push(open);
                flatten(inner, out);
                out.push("end");
            }
        }
    }
}

fn read(text: &str) -> Option<Source<'_>> {
    let shebang = strip_shebang(text).unwrap_or(0);
    let (first, mut rest) = text.split_at_checked(shebang)?;
    let mut comments = Vec::new();
    let mut stack: Vec<(&str, Vec<Node<'_>>)> = vec![("", Vec::new())];
    if !first.is_empty() {
        let command = first.trim_start_matches("#!").trim();
        stack.last_mut()?.1.push(Leaf(command));
    }
    let mut after_colon = false;
    for token in tokenize(rest, FrontmatterAllowed::Yes) {
        let (text, tail) = rest.split_at_checked(token.len as usize)?;
        rest = tail;
        let is_colon = token.kind == TokenKind::Colon;
        match token.kind {
            TokenKind::Eof => break,
            TokenKind::Whitespace => {}
            TokenKind::LineComment { .. } | TokenKind::BlockComment { .. } => {
                comments.extend(comment_lines(text));
            }
            TokenKind::OpenParen | TokenKind::OpenBrace | TokenKind::OpenBracket => {
                stack.push((text, Vec::new()));
            }
            TokenKind::CloseParen | TokenKind::CloseBrace | TokenKind::CloseBracket => {
                let (open, nodes) = stack.pop()?;
                stack.last_mut()?.1.push(Group(open, nodes));
            }
            TokenKind::Colon if after_colon => {
                *stack.last_mut()?.1.last_mut()? = Leaf("::");
                after_colon = false;
                continue;
            }
            TokenKind::Literal {
                kind:
                    LiteralKind::Str { .. } | LiteralKind::ByteStr { .. } | LiteralKind::CStr { .. },
                ..
            } => stack.last_mut()?.1.extend(string_lines(text).map(Leaf)),
            TokenKind::Literal {
                kind: LiteralKind::Float { .. },
                ..
            } => {
                let nodes = &mut stack.last_mut()?.1;
                let (first, second) = text
                    .split_once('.')
                    .map_or((text, None), |(first, second)| (first, Some(second)));
                nodes.push(Leaf(first));
                if let Some(second) = second {
                    nodes.push(Leaf("."));
                    nodes.extend((!second.is_empty()).then_some(Leaf(second)));
                }
            }
            _ => stack.last_mut()?.1.push(Leaf(text)),
        }
        after_colon = is_colon;
    }
    let nodes = stack.pop()?.1;
    stack.is_empty().then_some(Source { nodes, comments })
}

fn string_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let mut escaped = false;
        let end = rest.find(|c| {
            let continues = escaped && c == '\n';
            escaped = !escaped && c == '\\';
            continues
        });
        let (line, tail) = rest.split_at_checked(end.unwrap_or(rest.len()))?;
        rest = tail.trim_start_matches([' ', '\t', '\n', '\r']);
        (!line.is_empty()).then_some(line)
    })
}

fn comment_lines(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines()
        .flat_map(|line| line.split("//"))
        .filter_map(|line| {
            let words: String = line.split_whitespace().collect();
            let words = words.trim_matches(['/', '*', '!']);
            (!words.is_empty()).then(|| words.to_owned())
        })
}

fn is_group(node: Option<&Node<'_>>, delimiter: &str) -> bool {
    matches!(node, Some(Group(open, _)) if *open == delimiter)
}

fn is_leaf(node: Option<&Node<'_>>, text: &str) -> bool {
    matches!(node, Some(Leaf(leaf)) if *leaf == text)
}

fn is_one_of(node: Option<&Node<'_>>, texts: &[&str]) -> bool {
    matches!(node, Some(Leaf(leaf)) if texts.contains(leaf))
}

fn is_word(node: &Node<'_>) -> bool {
    matches!(node, Leaf(text) if text.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Tuple,
    MacroArms,
    Other,
}

fn normalize<'a>(nodes: Vec<Node<'a>>, place: Place) -> Vec<Node<'a>> {
    let may_be_tuple = place == Place::Tuple;
    let nodes = sort_items(nodes);
    let has_arms = nodes.windows(2).any(|pair| pair == [Leaf("="), Leaf(">")]);
    let mut out: Vec<Node<'a>> = Vec::with_capacity(nodes.len());
    let mut leaves_block = false;
    let mut nodes = nodes.into_iter().peekable();
    let mut previous: Option<Node<'a>> = None;
    let mut pipes = 0_usize;
    let mut is_operator = false;
    while let Some(node) = nodes.next() {
        let next = nodes.peek();
        let after_arrow = out.ends_with(&[Leaf("="), Leaf(">")]);
        let raw = match &node {
            Leaf(text) => Leaf(text),
            Group(open, _) => Group(open, Vec::new()),
        };
        match node {
            Leaf(",") => {
                leaves_block = false;
                let ends_list = is_one_of(next, &[">", "=", ";"])
                    || is_leaf(next, "|") && pipes & 1 == 1
                    || is_group(next, "{") && !may_be_tuple
                    || next.is_none() && out == [Leaf("."), Leaf(".")];
                if !(has_arms
                    || ends_list
                    || next.is_none() && !(may_be_tuple && !out.contains(&node)))
                {
                    out.push(node);
                }
            }
            Leaf(";") => {
                let redundant = next.is_none() && (leaves_block || has_arms) || ends_loop(&out);
                leaves_block = false;
                if !(redundant || matches!(previous, None | Some(Leaf(";")))) {
                    out.push(node);
                }
            }
            Leaf("|")
                if (matches!(previous, None | Some(Leaf("," | ":"))) && pipes & 1 == 0
                    || matches!(previous, Some(Leaf("let" | "for"))))
                    && !is_leaf(next, "|")
                    || has_arms
                        && (matches!(previous, Some(Group("{", _)))
                            || matches!(out.as_slice(), [.., Leaf("#"), Group("[", _)])) =>
            {
                pipes += 1;
            }
            Leaf("::") if is_leaf(next, "<") || is_group(next, "(") => {}
            Leaf("+")
                if next.is_none()
                    || is_one_of(next, &[",", ">", "=", ";", ":", "where"])
                    || is_group(next, "{") => {}
            Leaf(":")
                if next.is_none()
                    || is_one_of(next, &[",", ">", "=", "where"])
                    || is_group(next, "{") => {}
            Leaf("where")
                if next.is_none() || is_one_of(next, &[";", "="]) || is_group(next, "{") => {}
            Leaf(">") if out.last() == Some(&Leaf("<")) => {
                let _ = out.pop();
                if out.last() == Some(&Leaf("for")) {
                    let _ = out.pop();
                }
            }
            Leaf("extern") if is_leaf(next, "fn") || is_group(next, "{") => {
                out.push(node);
                out.push(Leaf("\"C\""));
            }
            Leaf(text) if text.starts_with(['"', 'r']) && is_leaf(out.last(), "extern") => {
                out.push(Leaf(abi(text)));
            }
            Leaf(text) => {
                leaves_block |= matches!(text, "return" | "break" | "continue");
                match text {
                    "|" => {
                        is_operator = pipes & 1 == 0
                            && match &previous {
                                Some(Leaf("|")) => is_operator,
                                Some(Leaf("return" | "break" | "move" | "else" | "in")) | None => {
                                    false
                                }
                                Some(Leaf("?")) | Some(Group(..)) => true,
                                Some(leaf) => is_word(leaf),
                            };
                        pipes += usize::from(!is_operator);
                    }
                    ">" if is_leaf(previous.as_ref(), "=") => pipes = 0,
                    _ => {}
                }
                out.push(node);
            }
            Group(_, inner) if place == Place::MacroArms && after_arrow => {
                out.push(Group("{", normalize(inner, Place::Other)));
            }
            Group(open, inner) => push_group(&mut out, open, inner, previous.as_ref(), next),
        }
        shorten_field(&mut out, next_ends_field(nodes.peek()));
        previous = Some(raw);
    }
    out
}

fn next_ends_field(next: Option<&Node<'_>>) -> bool {
    next.is_none() || is_leaf(next, ",")
}

fn shorten_field(out: &mut Vec<Node<'_>>, ends: bool) {
    if ends
        && let [.., first, Leaf(":"), second] = out.as_slice()
        && first == second
        && is_word(first)
    {
        out.truncate(out.len() - 2);
    }
}

fn push_group<'a>(
    out: &mut Vec<Node<'a>>,
    open: &'a str,
    inner: Vec<Node<'a>>,
    previous: Option<&Node<'a>>,
    next: Option<&Node<'a>>,
) {
    let is_call = match previous {
        Some(Leaf(text)) => {
            matches!(*text, "!" | "?" | ">" | "fn")
                || previous.is_some_and(is_word)
                    && !matches!(
                        *text,
                        "return"
                            | "in"
                            | "match"
                            | "if"
                            | "while"
                            | "break"
                            | "let"
                            | "mut"
                            | "ref"
                            | "as"
                            | "yield"
                            | "move"
                            | "else"
                            | "box"
                            | "const"
                    )
        }
        Some(Group(open, _)) => *open != "{",
        None => false,
    };
    let place = if matches!(
        out.as_slice(),
        [.., Leaf("macro_rules"), Leaf("!"), Leaf(_)] | [.., Leaf("macro"), Leaf(_)]
    ) {
        Place::MacroArms
    } else if open == "(" && !is_call {
        Place::Tuple
    } else {
        Place::Other
    };
    let inner = normalize(inner, place);
    match open {
        "(" if inner.is_empty() && out.ends_with(&[Leaf("-"), Leaf(">")]) => {
            out.truncate(out.len() - 2);
        }
        "(" if matches!(out.as_slice(), [.., Leaf("try" | "r#try"), Leaf("!")])
            && inner.iter().all(|node| !is_operator(node)) =>
        {
            out.truncate(out.len() - 2);
            out.extend(inner);
            out.push(Leaf("?"));
        }
        "(" if matches!(previous, Some(Leaf("pub" | "impl" | "mut"))) => match inner.as_slice() {
            [Leaf("in"), Leaf("crate" | "self" | "super")] => {
                out.push(Group(open, inner.into_iter().skip(1).collect()));
            }
            [Leaf("in"), Leaf("::"), ..] => {
                let mut inner = inner;
                let _ = inner.remove(1);
                out.push(Group(open, inner));
            }
            _ => out.push(Group(open, inner)),
        },
        "(" if !is_call && matches!(inner.as_slice(), [Group("(", _)]) => out.extend(inner),
        "(" | "{" if matches!(out.as_slice(), [.., Leaf("vec"), Leaf("!")]) => {
            out.push(Group("[", inner));
        }
        "(" if !is_call
            && matches!(inner.as_slice(), [Leaf(number), Leaf(".")] if number.starts_with(|c: char| c.is_ascii_digit())) =>
        {
            out.extend(inner);
        }
        "(" if !is_call && matches!(inner.as_slice(), [Leaf("|"), .., Leaf("."), Leaf(".")]) => {
            out.extend(inner);
        }
        "(" if matches!(previous, Some(Leaf("<" | "+" | ":")))
            && matches!(inner.as_slice(), [Leaf("?" | "for"), ..]) =>
        {
            out.extend(inner);
        }
        "{" if is_short_macro(out, &inner) => {
            out.extend(
                inner
                    .into_iter()
                    .filter(|node| !matches!(node, Leaf("=" | ">"))),
            );
        }
        "{" if is_value_position(out) && !is_one_of(next, &[".", "?"]) && unwraps(&inner) => {
            let is_arm = out.last() == Some(&Leaf(">"));
            let mut body = inner;
            while let [Group("{", inner)] = body.as_slice()
                && unwraps(inner)
            {
                body = inner.clone();
            }
            let last = body.len().saturating_sub(1);
            out.extend(
                body.into_iter()
                    .enumerate()
                    .filter(|(index, node)| !is_arm || *index == last || *node != Leaf(","))
                    .map(|(_, node)| node),
            );
        }
        "[" => push_brackets(out, inner),
        _ => out.push(Group(open, inner)),
    }
}

fn abi(text: &str) -> &str {
    match text.trim_start_matches('r').trim_matches('#') {
        "\"\\x43\"" => "\"C\"",
        plain => plain,
    }
}

fn is_short_macro(out: &[Node<'_>], inner: &[Node<'_>]) -> bool {
    matches!(out, [.., Leaf("macro"), Leaf(_)])
        && matches!(inner, [Group("(", _), Leaf("="), Leaf(">"), Group("{", _)])
}

fn ends_loop(out: &[Node<'_>]) -> bool {
    matches!(out.last(), Some(Group("{", _)))
        && out
            .iter()
            .rev()
            .take_while(|node| **node != Leaf(";"))
            .any(|node| matches!(node, Leaf("for" | "while" | "loop")))
}

fn unwraps(block: &[Node<'_>]) -> bool {
    !block.is_empty() && !block.contains(&Leaf(";"))
}

fn is_value_position(out: &[Node<'_>]) -> bool {
    out.ends_with(&[Leaf("="), Leaf(">")]) || out.ends_with(&[Leaf("|")])
}

fn is_operator(node: &Node<'_>) -> bool {
    matches!(
        node,
        Leaf("+" | "-" | "*" | "/" | "%" | "&" | "|" | "^" | "<" | ">" | "=" | "as" | "!")
    )
}

fn push_brackets<'a>(out: &mut Vec<Node<'a>>, inner: Vec<Node<'a>>) {
    if !out.ends_with(&[Leaf("#")]) {
        out.push(Group("[", inner));
        return;
    }
    let mut inner = inner;
    if let Some(name @ Leaf("r#derive")) = inner.first_mut() {
        *name = Leaf("derive");
    }
    if let [Leaf("derive"), Group("(", traits)] = inner.as_slice()
        && let [.., Group("[", earlier), Leaf("#")] = out.as_mut_slice()
        && let [Leaf("derive"), Group("(", merged)] = earlier.as_mut_slice()
    {
        if !merged.is_empty() && !traits.is_empty() {
            merged.push(Leaf(","));
        }
        merged.extend(traits.iter().cloned());
        let _ = out.pop();
        return;
    }
    out.push(Group("[", inner));
}

fn sort_items(nodes: Vec<Node<'_>>) -> Vec<Node<'_>> {
    let mut out = Vec::with_capacity(nodes.len());
    let mut run: Vec<Vec<Node<'_>>> = Vec::new();
    let mut rest = nodes.as_slice();
    let mut starts_item = true;
    while let Some(first) = rest.first() {
        if starts_item && let Some(length) = sortable_item(rest) {
            let (item, tail) = rest.split_at(length);
            expand_item(item, &mut run);
            rest = tail;
            continue;
        }
        flush(&mut run, &mut out);
        starts_item = matches!(first, Leaf(";") | Group("{" | "[", _));
        out.push(first.clone());
        rest = rest.get(1..).unwrap_or_default();
    }
    flush(&mut run, &mut out);
    out
}

fn flush<'a>(run: &mut Vec<Vec<Node<'a>>>, out: &mut Vec<Node<'a>>) {
    run.sort_by_cached_key(|item| format!("{item:?}"));
    run.dedup();
    for item in run.drain(..) {
        out.extend(item);
        out.push(Leaf(";"));
    }
}

fn prefix_length(nodes: &[Node<'_>]) -> usize {
    let mut length = 0;
    while let [Leaf("#"), Group("[", _), ..] = nodes.get(length..).unwrap_or_default() {
        length += 2;
    }
    if is_leaf(nodes.get(length), "pub") {
        length += 1;
        if is_group(nodes.get(length), "(") {
            length += 1;
        }
    }
    length
}

fn sortable_item(nodes: &[Node<'_>]) -> Option<usize> {
    let prefix = prefix_length(nodes);
    let (attributes, item) = nodes.split_at_checked(prefix)?;
    let is_item = matches!(
        item,
        [Leaf("use"), ..] | [Leaf("extern"), Leaf("crate"), ..] | [Leaf("mod"), _, Leaf(";"), ..]
    );
    let imports_macros = attributes
        .iter()
        .any(|node| matches!(node, Group("[", inner) if is_leaf(inner.first(), "macro_use")));
    if !is_item || imports_macros {
        return None;
    }
    let end = item.iter().position(|node| *node == Leaf(";"))?;
    Some(prefix + end + 1)
}

fn expand_item<'a>(nodes: &[Node<'a>], run: &mut Vec<Vec<Node<'a>>>) {
    let nodes = nodes.strip_suffix(&[Leaf(";")]).unwrap_or(nodes);
    let (prefix, item) = nodes.split_at(prefix_length(nodes));
    let prefix = normalize(prefix.to_vec(), Place::Other);
    if let [Leaf("use"), tree @ ..] = item {
        let mut path = prefix;
        path.push(Leaf("use"));
        let tree = match tree {
            [Leaf("::"), tree @ ..] if current_edition() == Edition::Edition2015 => tree,
            _ => tree,
        };
        expand_tree(path, tree, run);
    } else {
        run.push(prefix.into_iter().chain(item.iter().cloned()).collect());
    }
}

fn expand_tree<'a>(mut path: Vec<Node<'a>>, tree: &[Node<'a>], run: &mut Vec<Vec<Node<'a>>>) {
    match tree {
        [segments @ .., Group("{", trees)] => {
            path.extend(segments.iter().cloned());
            for tree in trees.split(|node| *node == Leaf(",")) {
                if !tree.is_empty() {
                    expand_tree(path.clone(), tree, run);
                }
            }
        }
        [segments @ .., name, Leaf("as"), alias] if name == alias => {
            path.extend(segments.iter().cloned());
            path.push(name.clone());
            run.push(path);
        }
        [
            segments @ ..,
            Leaf("$"),
            Leaf("crate"),
            Leaf("as"),
            Leaf("$"),
            Leaf("crate"),
        ] => {
            path.extend(segments.iter().cloned());
            path.extend([Leaf("$"), Leaf("crate")]);
            run.push(path);
        }
        _ => {
            path.extend(tree.iter().cloned());
            while path.ends_with(&[Leaf("::"), Leaf("self")]) {
                path.truncate(path.len() - 2);
            }
            if tree != [Leaf("self")] || path.last() != Some(&Leaf("self")) {
                run.push(path);
            }
        }
    }
}
