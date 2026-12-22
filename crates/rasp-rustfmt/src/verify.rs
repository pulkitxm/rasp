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

pub fn changed_token(before: &str, after: &str) -> Option<String> {
    let (Some(mut before), Some(mut after)) = (read(before), read(after)) else {
        return Some("unbalanced delimiters".to_owned());
    };
    before.comments.sort_unstable();
    after.comments.sort_unstable();
    let mut before_tokens = Vec::new();
    let mut after_tokens = Vec::new();
    flatten(&normalize(before.nodes, false), &mut before_tokens);
    flatten(&normalize(after.nodes, false), &mut after_tokens);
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
        stack.last_mut()?.1.push(Leaf(first.trim_end()));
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
            TokenKind::Literal { .. } => {
                let nodes = &mut stack.last_mut()?.1;
                match text.split_once('.') {
                    Some((first, second)) if nodes.last() == Some(&Leaf(".")) => {
                        nodes.extend([Leaf(first), Leaf("."), Leaf(second)]);
                    }
                    _ => nodes.push(Leaf(text)),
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
    text.lines().filter_map(|line| {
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

fn normalize<'a>(nodes: Vec<Node<'a>>, may_be_tuple: bool) -> Vec<Node<'a>> {
    let nodes = sort_items(nodes);
    let has_arms = nodes.windows(2).any(|pair| pair == [Leaf("="), Leaf(">")]);
    let commas = nodes.iter().filter(|node| **node == Leaf(",")).count();
    let keeps_comma = may_be_tuple && commas == 1;
    let mut out: Vec<Node<'a>> = Vec::with_capacity(nodes.len());
    let mut leaves_block = false;
    let mut nodes = nodes.into_iter().peekable();
    let mut previous: Option<Node<'a>> = None;
    while let Some(node) = nodes.next() {
        let next = nodes.peek();
        let raw = match &node {
            Leaf(text) => Leaf(text),
            Group(open, _) => Group(open, Vec::new()),
        };
        match node {
            Leaf(",") => {
                leaves_block = false;
                let ends_list =
                    is_one_of(next, &[">", "=", ";", "|"]) || is_group(next, "{") && !may_be_tuple;
                if !(has_arms || ends_list || next.is_none() && !keeps_comma) {
                    out.push(node);
                }
            }
            Leaf(";") => {
                let redundant = next.is_none() && (leaves_block || has_arms);
                leaves_block = false;
                if !(redundant || matches!(previous, None | Some(Leaf(";")))) {
                    out.push(node);
                }
            }
            Leaf("|") if has_arms && matches!(previous, None | Some(Leaf(",") | Group("{", _))) => {
            }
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
            Leaf(text) => {
                leaves_block |= matches!(text, "return" | "break" | "continue");
                out.push(node);
            }
            Group("(" | "[", inner)
                if has_arms
                    && out.ends_with(&[Leaf("="), Leaf(">")])
                    && (next.is_none() || is_one_of(next, &[";", ","])) =>
            {
                push_group(&mut out, "{", inner, previous.as_ref());
            }
            Group(open, inner) => push_group(&mut out, open, inner, previous.as_ref()),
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
    let inner = normalize(inner, open == "(" && !is_call);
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
        "(" if previous == Some(&Leaf("pub")) => match inner.as_slice() {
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
        "(" if !is_call && matches!(inner.as_slice(), [Leaf(text)] if text.ends_with('.')) => {
            out.extend(inner);
        }
        "{" if is_value_position(out) && unwraps(&inner) => {
            let mut body = inner;
            while let [Group("{", inner)] = body.as_slice()
                && unwraps(inner)
            {
                body = inner.clone();
            }
            out.extend(body);
        }
        "[" => push_brackets(out, inner),
        _ => out.push(Group(open, inner)),
    }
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
    let prefix = normalize(prefix.to_vec(), false);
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

pub fn normalized(before: &str, after: &str) -> (Vec<String>, Vec<String>) {
    let all = |text| {
        let source = read(text).unwrap();
        let mut out = Vec::new();
        flatten(&normalize(source.nodes, false), &mut out);
        let mut out: Vec<String> = out.into_iter().map(str::to_owned).collect();
        let mut comments = source.comments;
        comments.sort();
        out.extend(comments);
        out
    };
    (all(before), all(after))
}
