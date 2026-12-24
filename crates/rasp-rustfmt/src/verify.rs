/*! Written for rasp, not ported. MIT OR Apache-2.0, see `NOTICE`. */

use crate::bug;
use crate::count::Count;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use crate::config::{
    Config, FloatLiteralTrailingZero, HexLiteralCase, ImportGranularity, StyleEdition,
};
use crate::docs::{
    canonical_docs, doc_line_parts, doc_lines, doc_style, spaces, without_blank_edges,
};
use crate::joins::{Exact, Joins, joined_at, reads_tokens, touches};
use crate::marks::Marks;
use crate::syntax::lexer::{
    Cursor, DocStyle, FrontmatterAllowed, LiteralKind, TokenKind, strip_shebang,
};
use crate::syntax::parse::marks;
use crate::syntax::session::{Edition, current_edition};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Node<'a> {
    Leaf(&'a str),
    Group(&'a str, Vec<Self>),
}

use Node::{Group, Leaf};

const MAX_NESTING: usize = 1 << 12;
const WORK_PER_NODE: usize = 1 << 4;

pub(crate) struct Source<'a> {
    pub(crate) nodes: Vec<Node<'a>>,
    comments: Vec<Comment<'a>>,
    exact: Vec<Exact<'a>>,
    is_too_deep: bool,
}

impl<'a> Source<'a> {
    fn comment_texts(&self) -> Vec<&'a str> {
        self.comments.iter().map(|comment| comment.text).collect()
    }
}

struct Comment<'a> {
    text: &'a str,
    at: usize,
    starts_line: bool,
}

#[derive(Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "every option allows one kind of change"
)]
struct Allowed {
    strings: bool,
    floats: bool,
    hex_case: bool,
    comments: bool,
    comment_code: bool,
    doc_attributes: bool,
    wildcards: bool,
    impl_items: bool,
    imports: bool,
    loop_semicolons: bool,
    tries: bool,
    fields: bool,
}

#[derive(Clone, Copy)]
struct Rules<'r> {
    marks: &'r Marks,
    allowed: Allowed,
}

impl Allowed {
    fn new(config: &Config) -> Self {
        Self {
            strings: config.format_strings(),
            floats: config.float_literal_trailing_zero() != FloatLiteralTrailingZero::Preserve,
            hex_case: config.hex_literal_case() != HexLiteralCase::Preserve,
            comments: config.wrap_comments()
                || config.normalize_comments()
                || config.format_code_in_doc_comments(),
            comment_code: config.format_code_in_doc_comments(),
            doc_attributes: config.normalize_doc_attributes(),
            wildcards: config.condense_wildcard_suffixes(),
            impl_items: config.reorder_impl_items(),
            imports: config.imports_granularity() != ImportGranularity::Preserve,
            loop_semicolons: config.style_edition() >= StyleEdition::Edition2027,
            tries: config.use_try_shorthand(),
            fields: config.use_field_init_shorthand(),
        }
    }
}

impl Allowed {
    fn docs(self) -> Option<bool> {
        (self.comments || self.doc_attributes).then_some(self.comment_code)
    }
}

pub(crate) fn changed_token(before: &str, after: &str, config: &Config) -> Option<String> {
    let allowed = Allowed::new(config);
    let before_text = canonical_text(before, allowed);
    let after = after.replace("\r\n", "\n");
    let after_text = canonical_text(&after, allowed);
    difference(&before_text, &after_text, allowed, None)
        .and_then(|_| {
            let marks = [marks(&before_text), marks(&after_text)];
            difference(&before_text, &after_text, allowed, Some(&marks))
        })
        .or_else(|| {
            allowed
                .imports
                .then(|| import_that_lost_a_function(&before_text, &after_text))
                .flatten()
        })
}

fn import_that_lost_a_function(before: &str, after: &str) -> Option<String> {
    let has_no_std = before.contains("no_std");
    let (before, after) = (code_words(before), code_words(after));
    let (known, names) = (Names::of(&before), Names::of(&after));
    let lost: BTreeSet<&str> = names
        .modules
        .iter()
        .filter(|(name, count)| {
            known.modules.get(*name).is_none_or(|known| known < *count)
                && !(name.is_item && names.imports.contains(&(name.module, name.text)))
        })
        .map(|(name, _)| name.text)
        .collect();
    if lost.is_empty() {
        return None;
    }
    let mut calls = before.iter().enumerate();
    let call = calls.find(|(index, token)| {
        lost.contains(*token)
            && Call::of(&before, *index).is_some_and(|call| {
                let is_in_every_crate =
                    call.is_macro && matches!(**token, "env" | "panic" | "vec") && !has_no_std;
                !is_in_every_crate && !known.gives(&names, call.path, *index, token, call.is_macro)
            })
    });
    call.map(|(_, token)| (*token).to_owned())
}

fn code_words(text: &str) -> Vec<&str> {
    let words = tokens(text)
        .filter(|(kind, _)| !is_trivia(*kind))
        .map(|(_, token)| match token.strip_prefix("r#") {
            None | Some("use" | "mod" | "fn" | "extern") => token,
            Some(name) => name,
        });
    without_attributes(words)
}

fn without_attributes<'a>(tokens: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut found = Vec::new();
    let mut depth = 0_usize;
    for token in tokens {
        let is_attribute = matches!(found.as_slice(), [.., "#"] | [.., "#", "!"]);
        match token {
            "[" if depth > 0 || is_attribute => depth = depth.plus(1),
            "]" if depth > 0 => {
                depth = depth.saturating_sub(1);
                while depth == 0 && matches!(found.last(), Some(&("#" | "!"))) {
                    _ = found.pop();
                }
            }
            _ if depth > 0 => {}
            _ => found.push(token),
        }
    }
    found
}

#[derive(Clone, Copy)]
struct Call<'a> {
    path: Option<&'a str>,
    is_macro: bool,
}

impl<'a> Call<'a> {
    fn of(tokens: &[&'a str], index: usize) -> Option<Self> {
        let path = match tokens.get(..index).unwrap_or_default() {
            [.., ".", "."] => None,
            [.., path @ ("self" | "super" | "crate"), ":", ":"] => Some(*path),
            [.., "." | "fn"] | [.., ":", ":"] => return None,
            _ => None,
        };
        let is_macro = match tokens.get(index.plus(1)..).unwrap_or_default() {
            ["(", ..] => false,
            ["!", "(" | "[" | "{", ..] => true,
            [":", ":", "<", rest @ ..] if rest.get(generics_length(rest)?) == Some(&"(") => false,
            _ => return None,
        };
        Some(Self { path, is_macro })
    }
}

fn generics_length(tokens: &[&str]) -> Option<usize> {
    let mut angles = 1_usize;
    let mut braces = 0_usize;
    let mut previous = "";
    let end = tokens.iter().take(1 << 10).position(|token| {
        match *token {
            "{" => braces = braces.plus(1),
            "}" => braces = braces.saturating_sub(1),
            "<" if braces == 0 => angles = angles.plus(1),
            ">" if braces == 0 && previous != "-" => angles = angles.saturating_sub(1),
            _ => {}
        }
        previous = token;
        angles == 0
    });
    end.map(|end| end.plus(1))
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Name<'a> {
    module: usize,
    is_item: bool,
    text: &'a str,
}

#[derive(Default)]
struct Names<'a> {
    modules: BTreeMap<Name<'a>, usize>,
    imports: BTreeSet<(usize, &'a str)>,
    functions: BTreeSet<(usize, &'a str)>,
    macros: BTreeSet<(usize, &'a str)>,
    parents: Vec<usize>,
    places: Vec<usize>,
}

impl<'a> Names<'a> {
    fn gives(
        &self,
        after: &Self,
        path: Option<&str>,
        index: usize,
        text: &'a str,
        is_macro: bool,
    ) -> bool {
        let here = self.places.get(index).copied().unwrap_or_default();
        let module = match path {
            Some("crate") => 0,
            Some("super") => self.parents.get(here).copied().unwrap_or_default(),
            _ => here,
        };
        let items = if is_macro {
            &self.macros
        } else {
            &self.functions
        };
        items.contains(&(module, text)) || after.imports.contains(&(module, text))
    }

    fn of(tokens: &[&'a str]) -> Self {
        let mut names = Self {
            parents: vec![0],
            ..Self::default()
        };
        let mut blocks = vec![(0, true)];
        let mut tree: Option<Vec<Option<&str>>> = None;
        for (index, token) in tokens.iter().enumerate() {
            let before = tokens.get(..index).unwrap_or_default();
            let after = tokens.get(index.plus(1)..).unwrap_or_default();
            let (module, is_item) = blocks.last().copied().unwrap_or_default();
            names.places.push(module);
            if let Some(paths) = &mut tree {
                match *token {
                    ";" => tree = None,
                    "{" => paths.push(match before {
                        [.., name, ":", ":"] => Some(name),
                        _ => None,
                    }),
                    "}" => _ = paths.pop(),
                    text => {
                        let path = paths.last().copied().flatten();
                        if let Some(text) = module_of_self(before, text, after, path) {
                            let name = Name {
                                module,
                                is_item,
                                text,
                            };
                            let count = names.modules.entry(name).or_default();
                            *count = count.plus(1);
                        } else if is_item && ends_import(before, after) {
                            _ = names.imports.insert((module, text));
                        }
                    }
                }
                continue;
            }
            match *token {
                "use" if starts_import(before, after) => tree = Some(Vec::new()),
                "{" => {
                    let is_module = matches!(before, [.., "mod", _]);
                    let is_extern = matches!(before, [.., "extern"] | [.., "extern", _]);
                    if is_module {
                        blocks.push((names.parents.len(), true));
                        names.parents.push(module);
                    } else {
                        blocks.push((module, is_item && is_extern));
                    }
                }
                "}" => _ = blocks.pop(),
                text if is_item && matches!(before, [.., "fn"]) => {
                    _ = names.functions.insert((module, text));
                }
                text if is_item && matches!(before, [.., "macro_rules", "!"]) => {
                    _ = names.macros.insert((module, text));
                }
                _ => {}
            }
        }
        names
    }
}

fn starts_import(before: &[&str], after: &[&str]) -> bool {
    matches!(before.last(), None | Some(&(";" | "{" | "}" | ")" | "pub")))
        && !matches!(after.first(), Some(&("|" | "<")))
}

fn ends_import(before: &[&str], after: &[&str]) -> bool {
    matches!(before, [.., "use" | "{" | "," | ":" | "as"])
        && !matches!(before, [.., "self", "as"])
        && matches!(after, [";" | "," | "}", ..])
}

fn module_of_self<'a>(
    before: &[&'a str],
    text: &'a str,
    after: &[&'a str],
    path: Option<&'a str>,
) -> Option<&'a str> {
    if text != "self" || !matches!(before, [.., "{" | ","]) {
        return None;
    }
    match after {
        ["as", name, ..] => Some(name),
        ["," | "}", ..] => path,
        _ => None,
    }
}

fn difference(
    before_text: &str,
    after_text: &str,
    allowed: Allowed,
    marks: Option<&[Marks; 2]>,
) -> Option<String> {
    let (Some(mut before), Some(mut after)) = (read_whole(before_text), read_whole(after_text))
    else {
        return Some("unbalanced delimiters".to_owned());
    };
    let changed_comment = changed_comment(&before, &after, allowed);
    for source in [&mut before, &mut after] {
        if allowed.wildcards || allowed.impl_items || allowed.loop_semicolons {
            loosen(&mut source.nodes, allowed);
        }
        if allowed.impl_items {
            source.exact.sort_by_cached_key(|exact| exact.tokens());
        }
    }
    let exact = first_difference(&exact_tokens(&before), &exact_tokens(&after));
    let unknown = Marks::default();
    let [before_marks, after_marks] = marks.map_or([&unknown; 2], <[Marks; 2]>::each_ref);
    let rules = |marks| Rules { marks, allowed };
    let before_tokens = normal_tokens(before.nodes, rules(before_marks));
    let after_tokens = normal_tokens(after.nodes, rules(after_marks));
    first_difference(&before_tokens, &after_tokens)
        .or_else(|| {
            let joins = Joins::new(before_text, &before_tokens);
            joins.changed(&Joins::new(after_text, &after_tokens), marks)
        })
        .or(exact)
        .or(changed_comment)
}

fn canonical_text(text: &str, allowed: Allowed) -> Cow<'_, str> {
    let literals = canonical_literals(text, allowed);
    let Some(reads_code) = allowed.docs() else {
        return literals;
    };
    let shebang = strip_shebang(&literals).unwrap_or(0);
    let (first, rest) = literals
        .split_at_checked(shebang)
        .unwrap_or(("", &literals));
    Cow::Owned(format!("{first}{}", canonical_docs(rest, reads_code)))
}

fn exact_tokens<'a>(source: &Source<'a>) -> Vec<&'a str> {
    source
        .exact
        .iter()
        .flat_map(|exact| {
            let mut tokens = exact.tokens();
            tokens.push("end");
            tokens
        })
        .collect()
}

pub(crate) fn digest(code: &str) -> Option<String> {
    let source = read_whole(code)?;
    let mut parts = vec![prose(&[source.comment_texts()])];
    parts.extend(exact_tokens(&source).into_iter().map(str::to_owned));
    let rules = Rules {
        marks: &Marks::default(),
        allowed: Allowed {
            imports: true,
            fields: true,
            ..Allowed::default()
        },
    };
    let tokens = normal_tokens(source.nodes, rules);
    parts.extend(Joins::new(code, &tokens).operators());
    Some(format!("{}\n{}", tokens.join(" "), parts.join(" ")))
}

fn changed_comment(before: &Source<'_>, after: &Source<'_>, allowed: Allowed) -> Option<String> {
    let is_same = |before: Vec<Vec<&str>>, after: Vec<Vec<&str>>| {
        if allowed.comments {
            changed_prose(&prose(&before), &prose(&after))
        } else {
            first_difference(&all_lines(&before), &all_lines(&after))
        }
    };
    is_same(vec![before.comment_texts()], vec![after.comment_texts()])
        .and_then(|_| is_same(movable(before, allowed), movable(after, allowed)))
        .or_else(|| moved_comment(before, after, allowed))
}

fn moved_comment(before: &Source<'_>, after: &Source<'_>, allowed: Allowed) -> Option<String> {
    if allowed.comments {
        return None;
    }
    let mut names = BTreeMap::new();
    let mut places: BTreeMap<(String, usize), usize> = BTreeMap::new();
    for (tie, _) in ties(after, allowed, &mut names) {
        let count = places.entry(tie).or_default();
        *count = count.plus(1);
    }
    ties(before, allowed, &mut names)
        .into_iter()
        .filter(|(_, is_behind_code)| *is_behind_code)
        .find_map(|(tie, _)| match places.get_mut(&tie) {
            Some(count) if *count > 0 => {
                *count = count.minus(1);
                None
            }
            _ => Some(tie.0),
        })
}

fn ties(
    source: &Source<'_>,
    allowed: Allowed,
    names: &mut BTreeMap<String, usize>,
) -> Vec<((String, usize), bool)> {
    let mut number = |name: String| {
        let next = names.len();
        *names.entry(name).or_insert(next)
    };
    let mut tokens = Vec::new();
    flatten(&source.nodes, &mut tokens);
    let mut items = Vec::new();
    sorted_items(&source.nodes, 0, &mut items);
    let mut items = items.into_iter().peekable();
    let mut last_word = number(String::new());
    let mut last_item = (0, 0);
    let mut read = 0;
    let mut found = Vec::with_capacity(source.comments.len());
    for comment in &source.comments {
        let passed = tokens.get(read..comment.at).unwrap_or_default();
        read = read.max(comment.at);
        if let Some(word) = passed.iter().rfind(|word| is_telling(word)) {
            last_word = number((*word).to_owned());
        }
        while items.next_if(|(_, end)| *end < comment.at).is_some() {}
        let item = items.peek().filter(|(start, _)| *start < comment.at);
        let place = if let Some((start, end)) = item {
            if allowed.imports {
                continue;
            }
            if last_item.0 != *end {
                let words: BTreeSet<&str> = tokens
                    .get(*start..*end)
                    .unwrap_or_default()
                    .iter()
                    .copied()
                    .filter(|word| is_telling(word))
                    .collect();
                let words = words.into_iter().collect::<Vec<_>>().join(" ");
                last_item = (*end, number(words));
            }
            last_item.1
        } else {
            last_word
        };
        let is_behind_code = !comment.starts_line
            && comment
                .at
                .checked_sub(1)
                .and_then(|last| tokens.get(last))
                .is_some_and(|token| *token != "}");
        let text = comment_lines(comment.text).collect::<Vec<_>>().join("\n");
        found.push(((text, place), is_behind_code));
    }
    found
}

fn is_telling(word: &str) -> bool {
    is_word(&Leaf(word)) && !matches!(word, "self" | "as" | "in" | "where")
}

fn all_lines(chunks: &[Vec<&str>]) -> Vec<String> {
    chunks
        .iter()
        .flatten()
        .flat_map(|text| comment_lines(text))
        .collect()
}

fn prose(chunks: &[Vec<&str>]) -> String {
    let mut out = String::new();
    for line in chunks.iter().flatten().flat_map(|text| text.lines()) {
        let line = line.trim().trim_end_matches("*/");
        out.push_str(line.trim_start_matches(['/', '*', '!']).trim());
        out.push(' ');
    }
    out
}

fn changed_prose(before: &str, after: &str) -> Option<String> {
    let mut words = after.split_whitespace();
    let mut rest = "";
    for word in before.split_whitespace() {
        let mut wanted = word;
        while !wanted.is_empty() {
            if rest.is_empty() {
                rest = words.next().unwrap_or_default();
            }
            let Some(left) = wanted.strip_prefix(rest).filter(|_| !rest.is_empty()) else {
                return Some(word.to_owned());
            };
            wanted = left;
            rest = "";
        }
    }
    words.next().map(str::to_owned)
}

fn movable<'a>(source: &Source<'a>, allowed: Allowed) -> Vec<Vec<&'a str>> {
    if allowed.impl_items {
        let mut chunks = source
            .comments
            .iter()
            .map(|comment| vec![comment.text])
            .collect::<Vec<_>>();
        sort_from(&mut chunks, Some(0), allowed);
        return chunks;
    }
    let mut ranges = Vec::new();
    sorted_ranges(&source.nodes, 0, &mut ranges);
    let mut ranges = ranges.into_iter().peekable();
    let mut chunks: Vec<Vec<&'a str>> = Vec::new();
    let mut sorted_from = None;
    let mut previous: Option<&Comment<'a>> = None;
    for comment in &source.comments {
        while ranges.next_if(|(_, end)| *end < comment.at).is_some() {
            sort_from(&mut chunks, sorted_from.take(), allowed);
        }
        let is_movable = ranges.peek().is_some_and(|(start, end)| {
            *start < comment.at && (comment.at < *end || !comment.starts_line)
        });
        if !is_movable {
            sort_from(&mut chunks, sorted_from.take(), allowed);
        } else if sorted_from.is_none() {
            sorted_from = Some(chunks.len());
            previous = None;
        }
        let continues = previous.is_some_and(|previous| {
            allowed.comments
                && previous.at == comment.at
                && previous.starts_line == comment.starts_line
        });
        match chunks.last_mut() {
            Some(chunk) if continues => chunk.push(comment.text),
            _ => chunks.push(vec![comment.text]),
        }
        previous = Some(comment);
    }
    sort_from(&mut chunks, sorted_from, allowed);
    chunks
}

fn sort_from(chunks: &mut Vec<Vec<&str>>, from: Option<usize>, allowed: Allowed) {
    let Some(from) = from else {
        return;
    };
    let mut sorted = chunks.split_off(from.min(chunks.len()));
    sorted.sort_by_cached_key(|chunk| all_lines(std::slice::from_ref(chunk)));
    if allowed.imports {
        sorted.dedup_by_key(|chunk| all_lines(std::slice::from_ref(chunk)));
    }
    chunks.append(&mut sorted);
}

fn sorted_ranges(nodes: &[Node<'_>], start: usize, out: &mut Vec<(usize, usize)>) -> usize {
    let mut items = Vec::new();
    let end = sorted_items(nodes, start, &mut items);
    for (start, end) in items {
        match out.last_mut() {
            Some((_, last)) if *last == start => *last = end,
            _ => out.push((start, end)),
        }
    }
    end
}

fn sorted_items(nodes: &[Node<'_>], start: usize, out: &mut Vec<(usize, usize)>) -> usize {
    let mut at = start;
    let mut rest = nodes;
    let mut starts_item = true;
    while let Some(first) = rest.first() {
        if starts_item && let Some(length) = sortable_item(rest) {
            let (item, tail) = rest.split_at(length);
            let end = at.plus(item.iter().map(size).sum::<usize>());
            out.push((at, end));
            at = end;
            rest = tail;
            continue;
        }
        let length = if starts_item {
            prefix_length(rest).max(1)
        } else {
            1
        };
        let (prefix, tail) = rest.split_at(length);
        starts_item = matches!((first, prefix), (Leaf(";") | Group("{" | "[", _), [_]));
        for node in prefix {
            at = match node {
                Leaf(_) => at.plus(1),
                Group(_, inner) => sorted_items(inner, at.plus(1), out).plus(1),
            };
        }
        rest = tail;
    }
    at
}

fn size(node: &Node<'_>) -> usize {
    match node {
        Leaf(_) => 1,
        Group(_, inner) => inner.iter().map(size).sum::<usize>().plus(2),
    }
}

fn canonical_literals(text: &str, allowed: Allowed) -> Cow<'_, str> {
    if !(allowed.strings || allowed.floats || allowed.hex_case) {
        return Cow::Borrowed(text);
    }
    let shebang = strip_shebang(text).unwrap_or(0);
    let (first, rest) = text.split_at_checked(shebang).unwrap_or(("", text));
    let mut out = first.to_owned();
    let mut dots = 0_usize;
    for (kind, literal) in tokens(rest) {
        let is_index = dots == 1;
        if literal == "." {
            dots = dots.plus(1);
        } else if !is_trivia(kind) {
            dots = 0;
        }
        match kind {
            _ if is_index => out.push_str(literal),
            TokenKind::Literal {
                kind:
                    LiteralKind::Str { .. } | LiteralKind::ByteStr { .. } | LiteralKind::CStr { .. },
                ..
            } if allowed.strings => out.extend(string_lines(literal).map(|line| {
                line.strip_suffix("\\\n")
                    .or_else(|| line.strip_suffix('\\'))
                    .unwrap_or(line)
            })),
            TokenKind::Literal {
                kind: LiteralKind::Float { .. } | LiteralKind::Int { .. },
                ..
            } if allowed.floats && is_float(literal) => push_float(literal, &mut out),
            TokenKind::Literal {
                kind: LiteralKind::Int { .. },
                ..
            } if allowed.hex_case && literal.starts_with("0x") => {
                out.push_str(&literal.to_ascii_lowercase());
            }
            _ => out.push_str(literal),
        }
    }
    Cow::Owned(out)
}

pub(crate) fn is_trivia(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Whitespace | TokenKind::LineComment { .. } | TokenKind::BlockComment { .. }
    )
}

fn is_float(literal: &str) -> bool {
    !literal.starts_with("0x")
        && (literal.contains(['.', 'e', 'E'])
            || literal.ends_with("f32")
            || literal.ends_with("f64"))
}

fn push_float(literal: &str, out: &mut String) {
    let end = literal
        .find(|c: char| !c.is_ascii_digit() && c != '_')
        .unwrap_or(literal.len());
    let (whole, rest) = literal.split_at_checked(end).unwrap_or((literal, ""));
    let rest = rest.strip_prefix('.').unwrap_or(rest);
    let suffix = rest.trim_start_matches(['0', '_']);
    let is_zero = !suffix.starts_with(|c: char| c.is_ascii_digit());
    out.push_str(whole);
    out.push('.');
    out.push_str(if is_zero { suffix } else { rest });
    if out.ends_with('.') {
        out.push(' ');
    }
}

fn loosen(nodes: &mut [Node<'_>], allowed: Allowed) {
    let mut holds_items = false;
    let mut is_loop = false;
    let mut nodes = nodes.iter_mut().peekable();
    while let Some(node) = nodes.next() {
        match node {
            Leaf("impl" | "trait") => holds_items = true,
            Leaf(";" | "fn") => holds_items = false,
            Leaf("for" | "while" | "loop") => is_loop = true,
            Leaf(_) => {}
            Group(open, inner) => {
                loosen(inner, allowed);
                let is_argument = is_one_of(nodes.peek().map(|node| &**node), &[">", ","]);
                if *open == "(" && allowed.wildcards {
                    condense_wildcards(inner);
                }
                if *open == "{" && !is_argument {
                    if holds_items && allowed.impl_items {
                        sort_impl_items(inner);
                    }
                    if is_loop && allowed.loop_semicolons && inner.last() == Some(&Leaf(";")) {
                        _ = inner.pop();
                    }
                    holds_items = false;
                    is_loop = false;
                }
            }
        }
    }
}

fn condense_wildcards(nodes: &mut Vec<Node<'_>>) {
    let kept = nodes
        .iter()
        .rposition(|node| !matches!(node, Leaf("_" | "," | ".")))
        .map_or(0, |last| last.plus(1));
    if nodes.iter().skip(kept).any(|node| *node != Leaf(",")) {
        nodes.truncate(kept);
        nodes.push(Leaf(".."));
    }
}

fn sort_impl_items(nodes: &mut Vec<Node<'_>>) {
    let mut items: Vec<Vec<Node<'_>>> = nodes
        .split_inclusive(|node| matches!(node, Leaf(";") | Group("{", _)))
        .map(<[Node<'_>]>::to_vec)
        .collect();
    items.sort_by_cached_key(|item| format!("{item:?}"));
    *nodes = items.concat();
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

fn normal_tokens<'a>(nodes: Vec<Node<'a>>, rules: Rules<'_>) -> Vec<&'a str> {
    let mut tokens = Vec::new();
    flatten(&normalize(nodes, Place::Other, rules), &mut tokens);
    tokens
}

fn flatten<'a>(nodes: &[Node<'a>], out: &mut Vec<&'a str>) {
    for node in nodes {
        match node {
            Leaf(text) => out.push(text),
            Group(open, inner) => {
                out.push(open);
                flatten(inner, out);
                out.push(match *open {
                    "(" => ")",
                    "[" => "]",
                    _ => "}",
                });
            }
        }
    }
}

struct Open<'a> {
    delimiter: &'a str,
    nodes: Vec<Node<'a>>,
    start: usize,
    last_group: &'a str,
    doc_above: (bool, usize),
}

const DOC: [Node<'static>; 2] = [Leaf("doc"), Leaf("=")];

struct Reader<'a> {
    text: &'a str,
    stack: Vec<Open<'a>>,
    comments: Vec<Comment<'a>>,
    exact: Vec<Exact<'a>>,
    count: usize,
    is_too_deep: bool,
}

impl<'a> Reader<'a> {
    fn push(&mut self, node: Node<'a>) -> Option<()> {
        self.count = self.count.plus(size(&node));
        self.stack.last_mut()?.nodes.push(node);
        Some(())
    }

    fn open(&mut self, delimiter: &'a str, start: usize) {
        self.count = self.count.plus(delimiter.len());
        self.stack.push(Open {
            delimiter,
            nodes: Vec::new(),
            start,
            last_group: "",
            doc_above: (false, 0),
        });
    }

    fn close(&mut self, delimiter: &str, at: usize) -> Option<()> {
        let group = self.stack.pop()?;
        if !matches!(
            (group.delimiter, delimiter),
            ("(", ")") | ("[", "]") | ("{", "}")
        ) {
            return None;
        }
        self.count = self.count.plus(1);
        let text = self.text.get(group.start..at)?;
        let mut nodes = if self.stack.len() > MAX_NESTING {
            self.is_too_deep = true;
            Vec::new()
        } else {
            group.nodes
        };
        if group.delimiter == "[" && nodes.starts_with(&DOC) {
            let mut blank = (false, false);
            if let [_, _, Leaf(literal)] = nodes.as_mut_slice() {
                let text = string_text(literal);
                blank = (text.starts_with('\n'), text.ends_with("\n\n"));
                *literal = text.trim_matches('\n');
            }
            let edges = self.edges((blank.1, 0), blank.0);
            self.count = self.count.plus(edges.len());
            nodes.extend(edges);
        }
        let outer = self.stack.last_mut()?;
        outer.last_group = text;
        match outer.nodes.as_slice() {
            [.., Leaf(name), Leaf("!")] if reads_tokens(name) => self.exact.push(Exact {
                text,
                keeps_spaces: *name == "stringify",
            }),
            [.., Leaf("macro"), Leaf(_)] if group.delimiter == "(" => self.exact.push(Exact {
                text,
                keeps_spaces: false,
            }),
            _ => {}
        }
        outer.nodes.push(Group(group.delimiter, nodes));
        Some(())
    }

    fn doc(&mut self, comment: &'a str, style: DocStyle) -> Option<()> {
        self.push(Leaf("#"))?;
        if style == DocStyle::Inner {
            self.push(Leaf("!"))?;
        }
        let (lines, shared) = doc_lines(comment);
        let (blank_above, text, blank_below) = without_blank_edges(&lines);
        let edges = self.edges((blank_below, shared), blank_above);
        let lines = doc_line_parts(text, shared).map(Leaf);
        self.push(Group(
            "[",
            DOC.into_iter().chain(edges).chain(lines).collect(),
        ))
    }

    fn edges(&mut self, doc: (bool, usize), blank_above: bool) -> Vec<Node<'a>> {
        let above = self.doc_above();
        if let Some(open) = self.stack.last_mut() {
            open.doc_above = doc;
        }
        above.map_or_else(Vec::new, |above| {
            let blank = if above.0 || blank_above { "\n" } else { "" };
            vec![Leaf(blank), Leaf(spaces(above.1)), Leaf(spaces(doc.1))]
        })
    }

    fn doc_above(&self) -> Option<(bool, usize)> {
        let (open, outer) = self.stack.split_last()?;
        let (mut nodes, is_inner_doc) = match open.nodes.as_slice() {
            [before @ .., Leaf("#"), Leaf("!")] => (before, true),
            [before @ .., Leaf("#")] => (before, false),
            _ => return None,
        };
        while let Some((before, is_inner, is_doc)) = last_attribute(nodes) {
            if is_inner && !is_inner_doc {
                return None;
            }
            if is_doc {
                return Some(open.doc_above);
            }
            nodes = before;
        }
        let outer = outer
            .last()
            .filter(|_| nodes.is_empty() && is_inner_doc && open.delimiter == "{")?;
        ends_with_documented_item(&outer.nodes).then_some(outer.doc_above)
    }

    fn matcher(&mut self) -> Option<()> {
        let above = self.stack.len().checked_sub(2)?;
        let is_macro = matches!(
            self.stack.get(above)?.nodes.as_slice(),
            [.., Leaf("macro_rules"), Leaf("!"), Leaf(_)]
                | [.., Leaf("macro_rules"), Leaf("!"), Leaf("$"), Leaf(_)]
                | [.., Leaf("macro"), Leaf(_)]
        );
        let open = self.stack.last()?;
        if is_macro && matches!(open.nodes.as_slice(), [.., Group(..), Leaf("=")]) {
            self.exact.push(Exact {
                text: open.last_group,
                keeps_spaces: false,
            });
        }
        Some(())
    }
}

fn string_text(literal: &str) -> &str {
    literal
        .strip_prefix('r')
        .map_or(literal, |raw| raw.trim_matches('#'))
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .unwrap_or(literal)
}

fn last_attribute<'t, 'a>(nodes: &'t [Node<'a>]) -> Option<(&'t [Node<'a>], bool, bool)> {
    let (before, is_inner, inner) = match nodes {
        [before @ .., Leaf("#"), Leaf("!"), Group("[", inner)] => (before, true, inner),
        [before @ .., Leaf("#"), Group("[", inner)] => (before, false, inner),
        _ => return None,
    };
    Some((before, is_inner, inner.starts_with(&DOC)))
}

fn ends_with_documented_item(nodes: &[Node<'_>]) -> bool {
    let mut nodes = nodes;
    let mut is_argument = false;
    while let Some((last, before)) = nodes.split_last() {
        match last_attribute(nodes) {
            Some((_, is_inner, true)) => return !is_inner,
            _ if matches!(last, Leaf(";")) => return false,
            _ if matches!(last, Group("{", _)) && !is_argument => return false,
            _ => nodes = before,
        }
        is_argument = matches!(last, Leaf(text) if text.starts_with(['>', ',']));
    }
    false
}

fn read_whole(text: &str) -> Option<Source<'_>> {
    read(text).filter(|source| !source.is_too_deep)
}

pub(crate) fn read(text: &str) -> Option<Source<'_>> {
    let shebang = strip_shebang(text).unwrap_or(0);
    let (first, rest) = text.split_at_checked(shebang)?;
    let mut reader = Reader {
        text: rest,
        stack: Vec::new(),
        comments: Vec::new(),
        exact: Vec::new(),
        count: 0,
        is_too_deep: false,
    };
    reader.open("", 0);
    if !first.is_empty() {
        reader.push(Leaf(first.trim_start_matches("#!").trim()))?;
    }
    let mut after_colon = false;
    let mut starts_line = true;
    let mut start = 0;
    for (kind, text) in tokens(rest) {
        let at = start;
        start = start.plus(text.len());
        let is_colon = kind == TokenKind::Colon;
        if let Some(style) = doc_style(kind) {
            reader.doc(text, style)?;
            after_colon = false;
            starts_line = true;
            continue;
        }
        match kind {
            TokenKind::Whitespace => {
                starts_line |= text.contains('\n');
                after_colon = false;
                continue;
            }
            TokenKind::LineComment { .. } | TokenKind::BlockComment { .. } => {
                reader.comments.push(Comment {
                    text,
                    at: reader.count,
                    starts_line,
                });
                after_colon = false;
                continue;
            }
            TokenKind::OpenParen | TokenKind::OpenBrace | TokenKind::OpenBracket => {
                reader.open(text, start);
            }
            TokenKind::CloseParen | TokenKind::CloseBrace | TokenKind::CloseBracket => {
                reader.close(text, at)?;
            }
            TokenKind::Colon if after_colon => {
                *reader.stack.last_mut()?.nodes.last_mut()? = Leaf("::");
                after_colon = false;
                continue;
            }
            TokenKind::Literal {
                kind:
                    LiteralKind::Str { .. } | LiteralKind::ByteStr { .. } | LiteralKind::CStr { .. },
                ..
            } => {
                for line in string_lines(text) {
                    reader.push(Leaf(line))?;
                }
            }
            TokenKind::Literal {
                kind: LiteralKind::Float { .. },
                ..
            } => {
                let (first, second) = text
                    .split_once('.')
                    .map_or((text, None), |(first, second)| (first, Some(second)));
                reader.push(Leaf(first))?;
                if let Some(second) = second {
                    reader.push(Leaf("."))?;
                    if !second.is_empty() {
                        reader.push(Leaf(second))?;
                    }
                }
            }
            TokenKind::Literal { .. } | TokenKind::Ident | TokenKind::RawIdent => {
                reader.push(Leaf(text))?;
            }
            _ => {
                if kind == TokenKind::Gt {
                    _ = reader.matcher();
                }
                reader.push(Leaf(text))?;
            }
        }
        after_colon = is_colon;
        starts_line = false;
    }
    let nodes = reader.stack.pop()?.nodes;
    reader.stack.is_empty().then_some(Source {
        nodes,
        comments: reader.comments,
        exact: reader.exact,
        is_too_deep: reader.is_too_deep,
    })
}

fn telling_tokens(text: &str, allowed: Allowed) -> (usize, Vec<Cow<'_, str>>) {
    let mut found = Vec::new();
    let mut closing = 0;
    let mut joined_until = 0;
    let mut start = 0;
    let mut previous = "";
    let mut may_lose_paren = false;
    for (kind, token) in tokens(text) {
        let rest = text.get(start..).unwrap_or_default();
        let at = start;
        start = start.plus(token.len());
        if let TokenKind::LineComment { doc_style: Some(_) }
        | TokenKind::BlockComment {
            doc_style: Some(_), ..
        } = kind
        {
            found.push(doc_text(token));
        }
        if at < joined_until || is_trivia(kind) {
            continue;
        }
        let after_dot = previous == ".";
        let opens_rewritten = may_lose_paren && previous == "!";
        may_lose_paren = token == "vec"
            || allowed.tries && matches!(token, "try" | "r#try")
            || may_lose_paren && token == "!";
        previous = token;
        if let Some(joined) = joined_at(rest) {
            joined_until = at.plus(joined.len());
            if previous == "|" && joined == "||" {
                found.push(Cow::Borrowed("|"));
            }
            previous = joined;
            if matches!(joined, ">>" | ">=" | ">>=") {
                closing = closing.plus(joined.len().minus(1));
            } else {
                found.push(Cow::Borrowed(joined));
            }
        } else if let TokenKind::Literal {
            kind: LiteralKind::Str { .. } | LiteralKind::ByteStr { .. } | LiteralKind::CStr { .. },
            ..
        } = kind
        {
            if !allowed.strings {
                found.push(Cow::Owned(string_value(token)));
            }
        } else if let TokenKind::Literal { kind, .. } = kind {
            let is_number = matches!(kind, LiteralKind::Int { .. } | LiteralKind::Float { .. });
            if is_number && allowed.floats || !is_number && allowed.strings {
                continue;
            }
            if after_dot {
                found.extend(
                    token
                        .split('.')
                        .filter(|part| !part.is_empty())
                        .map(Cow::Borrowed),
                );
            } else {
                found.push(if is_number {
                    Cow::Owned(token.to_ascii_lowercase())
                } else {
                    Cow::Borrowed(token)
                });
            }
        } else if matches!(token, "for" | "in" | "&") || token == "(" && !opens_rewritten {
            found.push(Cow::Borrowed(token));
        }
    }
    (closing, found)
}

fn doc_text(comment: &str) -> Cow<'_, str> {
    if !comment.contains('\n') {
        return Cow::Borrowed(doc_line(comment));
    }
    let lines: Vec<&str> = comment
        .lines()
        .map(|line| doc_line(line.trim_start()))
        .collect();
    Cow::Owned(lines.join("\n"))
}

fn doc_line(line: &str) -> &str {
    let line = line.trim_end_matches('\r');
    let breaks_line = line.ends_with("  ");
    if breaks_line { line } else { line.trim_end() }
}

fn string_value(literal: &str) -> String {
    let mut lines = literal.split("\\\n");
    let mut value = lines.next().unwrap_or_default().to_owned();
    for line in lines {
        let slashes = value.len().minus(value.trim_end_matches('\\').len());
        if slashes & 1 == 1 {
            value.push_str("\\\n");
            value.push_str(line);
        } else {
            value.push_str(line.trim_start_matches([' ', '\t', '\n', '\r']));
        }
    }
    value
}

pub(crate) fn same_macro_tokens(before: &str, after: &str, config: &Config) -> bool {
    let allowed = Allowed::new(config);
    let (before, after) = allowed.docs().map_or(
        (Cow::Borrowed(before), Cow::Borrowed(after)),
        |reads_code| {
            (
                Cow::Owned(canonical_docs(before, reads_code)),
                Cow::Owned(canonical_docs(after, reads_code)),
            )
        },
    );
    let (before, after) = (&before, &after);
    let (before_closing, before) = telling_tokens(before, allowed);
    let (after_closing, after) = telling_tokens(after, allowed);
    after_closing <= before_closing && before == after
}

pub(crate) fn tokens(text: &str) -> impl Iterator<Item = (TokenKind, &str)> {
    let mut rest = text;
    let mut lexer = Cursor::new(text, FrontmatterAllowed::Yes);
    std::iter::from_fn(move || {
        let token = lexer.advance_token();
        if token.kind == TokenKind::Eof {
            return None;
        }
        let is_guard = token.kind == TokenKind::GuardedStrPrefix;
        let (kind, len) = if is_guard {
            (TokenKind::Pound, 1)
        } else {
            (token.kind, token.len as usize)
        };
        let (text, tail) = rest.split_at_checked(len)?;
        rest = tail;
        if is_guard {
            lexer = Cursor::new(rest, FrontmatterAllowed::No);
        }
        Some((kind, text))
    })
}

pub(crate) fn string_lines(text: &str) -> impl Iterator<Item = &str> {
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
            let words: Vec<&str> = line.split_whitespace().collect();
            let words = words.join(" ");
            let words = words.trim_matches(['/', '*', '!', ' ']);
            (!words.is_empty()).then(|| words.to_owned())
        })
        .chain(marker(text))
}

fn marker(text: &str) -> Option<String> {
    let is_doc = text.starts_with("///") && !text.starts_with("////");
    let marker = match text.get(..3) {
        Some("//!") => "//!",
        Some("///") if is_doc => "///",
        Some("/*!") => "/*!",
        Some("/**") if !matches!(text.get(3..4), Some("*" | "/")) => "/**",
        _ if text.starts_with("//") => "//",
        _ if text.trim_matches(['/', '*']).trim().is_empty() => "/*",
        _ => return None,
    };
    Some(marker.to_owned())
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

pub(crate) fn is_word(node: &Node<'_>) -> bool {
    matches!(node, Leaf(text) if text.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Tuple { is_single: Option<bool> },
    MacroArms,
    MacroCall,
    Fields,
    Other,
}

#[expect(
    clippy::too_many_lines,
    reason = "every kind of token is handled in one place"
)]
fn normalize<'a>(nodes: Vec<Node<'a>>, place: Place, rules: Rules<'_>) -> Vec<Node<'a>> {
    let marks = rules.marks;
    let is_call = place == Place::MacroCall;
    let mut nodes = nodes;
    if !is_call {
        nodes.dedup_by(|node, previous| *node == Leaf(";") && previous == node);
    }
    let nodes = sort_items(&nodes, rules);
    let has_arms = !is_call && nodes.windows(2).any(|pair| pair == [Leaf("="), Leaf(">")]);
    let mut out: Vec<Node<'a>> = Vec::with_capacity(nodes.len());
    let mut leaves_block = false;
    let mut opened = 0_usize;
    let mut header = LoopHeader::default();
    let mut after_loop = false;
    let mut nodes = nodes.into_iter().peekable();
    let mut previous: Option<Node<'a>> = None;
    let mut pipes = 0_usize;
    let mut after_operator = false;
    let mut angles = 0_usize;
    let mut has_outer_comma = false;
    while let Some(node) = nodes.next() {
        if matches!(node, Leaf(token @ ("|" | "+")) if marks.is_optional(token)) {
            continue;
        }
        let next = nodes.peek();
        let after_arrow = out.ends_with(&[Leaf("="), Leaf(">")]);
        let raw = match &node {
            Leaf(text) => Leaf(text),
            Group(open, _) => Group(open, Vec::new()),
        };
        if let Leaf(text) = node {
            header.word(text, previous.as_ref(), next, after_arrow);
            angles = angles_after(text, previous.as_ref(), angles, marks);
        }
        match node {
            Leaf(",") => {
                leaves_block = leaves_block && opened > 0;
                let ends_list = is_one_of(next, &[">", "=", ";"])
                    || is_leaf(next, "|") && pipes & 1 == 1
                    || is_group(next, "{") && has_where(&out)
                    || next.is_none() && out == [Leaf("."), Leaf(".")];
                has_outer_comma |= next.is_some() && angles == 0 && pipes & 1 == 0;
                let is_kept = match place {
                    Place::Tuple { is_single } => is_single.unwrap_or(!has_outer_comma),
                    _ => false,
                };
                if !(has_arms || ends_list || next.is_none() && !is_kept) {
                    out.push(node);
                }
            }
            Leaf(";") => {
                let redundant = next.is_none() && (leaves_block || has_arms)
                    || after_loop && matches!(out.last(), Some(Group("{", _)));
                leaves_block = false;
                header = LoopHeader::default();
                if is_call || !(redundant || matches!(previous, None | Some(Leaf(";")))) {
                    out.push(node);
                }
            }
            Leaf("|")
                if (matches!(previous, None | Some(Leaf("," | ":"))) && pipes & 1 == 0
                    || matches!(previous, Some(Leaf("let" | "for"))))
                    && !is_leaf(next, "|")
                    || has_arms
                        && (matches!(previous, Some(Group("{", _)))
                            || matches!(
                                out.as_slice(),
                                [.., Leaf("#"), Group("[", _)]
                                    | [.., Leaf("#"), Leaf("!"), Group("[", _)]
                            )) =>
            {
                pipes = pipes.plus(1);
            }
            Leaf("::") if is_leaf(next, "<") || is_group(next, "(") => {}
            Leaf(plus @ "+")
                if next.is_none()
                    || is_one_of(next, &[",", ">", "=", ";", ":", "where"])
                        && !matches!(next, Some(Leaf(equals @ "=")) if touches(plus, equals))
                    || is_group(next, "{") => {}
            Leaf(":") if is_one_of(next, &[",", ">", "=", "where"]) || is_group(next, "{") => {}
            Leaf("where")
                if next.is_none() || is_one_of(next, &[";", "="]) || is_group(next, "{") => {}
            Leaf(">") if out.last() == Some(&Leaf("<")) => {
                let _ = out.pop();
                opened = opened.saturating_sub(1);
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
                match text {
                    "return" | "break" | "continue" => {
                        leaves_block = matches!(previous, None | Some(Leaf(";") | Group(..)));
                        opened = 0;
                    }
                    "<" => opened = opened.plus(1),
                    "|" => {
                        after_operator = pipes & 1 == 0
                            && match &previous {
                                _ if marks.knows(text) => !marks.opens_closure(text),
                                _ if ends_with_attribute(&out) => false,
                                Some(Leaf(bar @ "|")) => {
                                    after_operator
                                        && touches(bar, text)
                                        && !out.ends_with(&[Leaf("|"), Leaf("|")])
                                }
                                Some(Leaf(word)) if comes_before_a_closure(word) => false,
                                None => false,
                                Some(Leaf("?") | Group(..)) => true,
                                Some(Leaf(".")) => !out.ends_with(&[Leaf("."), Leaf(".")]),
                                Some(Leaf(">")) => !after_arrow,
                                Some(leaf @ Leaf(text)) => {
                                    is_word(leaf) || text.starts_with(['"', '\''])
                                }
                            };
                        pipes = pipes.plus(usize::from(!after_operator));
                    }
                    ">" if is_leaf(previous.as_ref(), "=") => pipes = 0,
                    _ => {}
                }
                out.push(node);
            }
            Group(_, inner) if place == Place::MacroArms && after_arrow => {
                out.push(Group("{", normalize(inner, Place::Other, rules)));
            }
            Group(open, inner) => {
                if open == "{" {
                    after_loop = header.ends_with_block(previous.as_ref())
                        && !(is_leaf(previous.as_ref(), "loop")
                            && is_leaf(next, ";")
                            && may_break_with_value(&inner));
                }
                let around = Around {
                    previous: previous.as_ref(),
                    next,
                    closes_closure: is_leaf(previous.as_ref(), "|")
                        && pipes & 1 == 0
                        && !after_operator,
                };
                push_group(&mut out, open, inner, around, rules);
            }
        }
        if place == Place::Fields && rules.allowed.fields {
            shorten_field(&mut out, next_ends_field(nodes.peek()));
        }
        previous = Some(raw);
    }
    out
}

fn angles_after(text: &str, previous: Option<&Node<'_>>, angles: usize, marks: &Marks) -> usize {
    match text {
        "<" if angles > 0
            || !marks.is_parsed()
            || matches!(previous, None | Some(Leaf("::" | "," | "&"))) =>
        {
            angles.plus(1)
        }
        ">" if !matches!(previous, Some(Leaf("-" | "="))) => angles.saturating_sub(1),
        _ => angles,
    }
}

#[derive(Clone, Copy)]
struct Around<'n, 'a> {
    previous: Option<&'n Node<'a>>,
    next: Option<&'n Node<'a>>,
    closes_closure: bool,
}

fn comes_before_a_closure(word: &str) -> bool {
    matches!(
        word,
        "return"
            | "break"
            | "move"
            | "else"
            | "in"
            | "mut"
            | "static"
            | "const"
            | "async"
            | "yield"
            | "match"
            | "if"
            | "while"
    )
}

fn ends_with_attribute(nodes: &[Node<'_>]) -> bool {
    matches!(nodes, [.., Leaf("#"), Group("[", _)])
}

fn next_ends_field(next: Option<&Node<'_>>) -> bool {
    next.is_none() || is_leaf(next, ",")
}

fn shorten_field(out: &mut Vec<Node<'_>>, ends: bool) {
    if ends
        && let [before @ .., first, Leaf(":"), second] = out.as_slice()
        && first == second
        && is_word(first)
        && matches!(before.last(), None | Some(Leaf(",") | Group("[", _)))
    {
        out.truncate(out.len().minus(2));
    }
}

fn is_call(out: &[Node<'_>], previous: Option<&Node<'_>>) -> bool {
    match previous {
        Some(Leaf(text)) => {
            matches!(*text, "!" | "?" | "fn")
                || *text == ">" && !out.ends_with(&[Leaf("="), Leaf(">")])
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
    }
}

fn place_of(out: &[Node<'_>], open: &str, is_call: bool, marks: &Marks) -> Place {
    if matches!(
        out,
        [.., Leaf("macro_rules"), Leaf("!"), Leaf(_)] | [.., Leaf("macro"), Leaf(_)]
    ) {
        Place::MacroArms
    } else if matches!(out, [.., name, Leaf("!")] if names_macro(name)) {
        Place::MacroCall
    } else if open == "(" && !is_call {
        Place::Tuple {
            is_single: marks.knows(open).then(|| marks.is_single(open)),
        }
    } else if open == "{" {
        Place::Fields
    } else {
        Place::Other
    }
}

fn push_group<'a>(
    out: &mut Vec<Node<'a>>,
    open: &'a str,
    inner: Vec<Node<'a>>,
    around: Around<'_, 'a>,
    rules: Rules<'_>,
) {
    let Around {
        previous,
        next,
        closes_closure,
    } = around;
    let is_call = is_call(out, previous);
    let place = place_of(out, open, is_call, rules.marks);
    let binds_weaker = open == "("
        && matches!(out.as_slice(), [.., Leaf("try" | "r#try"), Leaf("!")])
        && binds_weaker_than_try(&inner);
    let closures = closures_in(&inner);
    let inner = normalize(inner, place, rules);
    match open {
        "(" if inner.is_empty() && out.ends_with(&[Leaf("-"), Leaf(">")]) => {
            out.truncate(out.len().minus(2));
        }
        "(" if matches!(out.as_slice(), [.., Leaf("try" | "r#try"), Leaf("!")])
            && !binds_weaker =>
        {
            out.truncate(out.len().minus(2));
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
        "(" if matches!(inner.as_slice(), [Group("(", inner)]
            if !is_call
                || is_leaf(previous, ">") && !inner.is_empty() && !inner.contains(&Leaf(","))) =>
        {
            out.extend(inner);
        }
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
        "{" if ends_value(out, closes_closure, next) && unwraps(&inner) => {
            let is_arm = out.last() == Some(&Leaf(">"));
            let mut body = inner;
            let mut depth = 0;
            while let [Group("{", inner)] = body.as_slice()
                && unwraps(inner)
            {
                let inner = inner.clone();
                body = inner;
                depth = depth.plus(1);
            }
            let opens_closure = closures.get(depth).is_some_and(|opens| *opens);
            let last = body.len().saturating_sub(1);
            out.extend(opens_closure.then_some(Leaf("|")));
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

fn has_where(out: &[Node<'_>]) -> bool {
    let mut next = None;
    out.iter()
        .rev()
        .take_while(|node| {
            let ends_item = match node {
                Leaf(";") => true,
                Group("{", _) => !is_one_of(next, &[">", ","]),
                _ => false,
            };
            next = Some(*node);
            !ends_item
        })
        .any(|node| *node == Leaf("where"))
}

fn unwraps(block: &[Node<'_>]) -> bool {
    !matches!(block.first(), None | Some(Leaf("#"))) && !block.contains(&Leaf(";"))
}

fn names_macro(name: &Node<'_>) -> bool {
    is_word(name)
        && !matches!(
            name,
            Leaf(
                "return"
                    | "in"
                    | "match"
                    | "if"
                    | "while"
                    | "break"
                    | "else"
                    | "yield"
                    | "cfg_select"
            )
        )
}

fn ends_value(out: &[Node<'_>], closes_closure: bool, next: Option<&Node<'_>>) -> bool {
    if closes_closure {
        next.is_none() || is_one_of(next, &[",", ";"])
    } else {
        out.ends_with(&[Leaf("="), Leaf(">")]) && !is_one_of(next, &[".", "?"])
    }
}

fn is_operator(node: &Node<'_>) -> bool {
    matches!(
        node,
        Leaf("+" | "-" | "*" | "/" | "%" | "&" | "|" | "^" | "<" | ">" | "=" | "as" | "!")
    )
}

#[derive(Default)]
struct LoopHeader {
    blocks: usize,
    in_pattern: bool,
    generics: usize,
    closes_generics: bool,
    label: Label,
    in_cast: bool,
}

#[derive(Default, PartialEq, Eq)]
enum Label {
    #[default]
    None,
    Name,
    Complete,
}

impl LoopHeader {
    fn word(
        &mut self,
        text: &str,
        previous: Option<&Node<'_>>,
        next: Option<&Node<'_>>,
        after_arrow: bool,
    ) {
        let starts_statement = after_arrow
            || match previous {
                None | Some(Leaf(";") | Group("{" | "[", _)) => true,
                Some(Leaf(":")) => self.label == Label::Complete,
                _ => false,
            };
        let is_label = text.starts_with('\'') && !text.ends_with('\'');
        self.label = match self.label {
            Label::Name if text == ":" => Label::Complete,
            _ if is_label && starts_statement => Label::Name,
            _ => Label::None,
        };
        let in_cast = self.in_cast;
        self.in_cast = text == "as" || in_cast && (text == "::" || is_word(&Leaf(text)));
        let closes_generics = text == ">" && self.generics > 0 && !is_leaf(previous, "-");
        self.closes_generics = closes_generics;
        match text {
            "for" | "while" | "loop" if self.blocks > 0 || starts_statement => {
                if !is_leaf(next, "<") {
                    self.blocks = self.blocks.plus(1);
                    self.in_pattern = text == "for";
                }
            }
            _ if self.blocks == 0 => {}
            "if" | "match" => self.blocks = self.blocks.plus(1),
            "let" => self.in_pattern = true,
            "in" => self.in_pattern = false,
            "=" if !is_leaf(previous, ".") => self.in_pattern = false,
            "<" if self.generics > 0
                || in_cast
                || is_leaf(previous, "::")
                || self.expects_operand(previous) && !is_leaf(previous, "<") =>
            {
                self.generics = self.generics.plus(1);
            }
            ">" if closes_generics => self.generics = self.generics.minus(1),
            _ => {}
        }
    }

    fn ends_with_block(&mut self, previous: Option<&Node<'_>>) -> bool {
        if self.blocks == 0
            || self.in_pattern
            || self.generics > 0
            || self.expects_operand(previous)
        {
            return false;
        }
        self.blocks = self.blocks.minus(1);
        self.blocks == 0
    }

    fn expects_operand(&self, previous: Option<&Node<'_>>) -> bool {
        previous.is_some_and(|node| {
            is_operator(node) && !self.closes_generics
                || matches!(
                    node,
                    Leaf(
                        "in" | "while"
                            | "if"
                            | "match"
                            | "else"
                            | "unsafe"
                            | "async"
                            | "const"
                            | "move"
                            | "return"
                            | "break"
                            | ":"
                    )
                )
        })
    }
}

fn may_break_with_value(nodes: &[Node<'_>]) -> bool {
    nodes.iter().enumerate().any(|(at, node)| {
        let rest = nodes.get(at.plus(1)..).unwrap_or_default();
        match node {
            Group(_, inner) => may_break_with_value(inner),
            Leaf("break") => {
                let value = match rest {
                    [Leaf(label), value @ ..]
                        if label.starts_with('\'') && !label.ends_with('\'') =>
                    {
                        value
                    }
                    value => value,
                };
                !matches!(value.first(), None | Some(Leaf(";" | ",")))
            }
            Leaf("if" | "while" | "match" | "return" | "in" | "try" | "r#try") => false,
            Leaf(_) => is_word(node) && matches!(rest, [Leaf("!"), Group(..), ..]),
        }
    })
}

pub(crate) fn is_loop_with_value(text: &str) -> bool {
    read_whole(text).is_none_or(|source| may_break_with_value(&source.nodes))
}

fn binds_weaker_than_try(nodes: &[Node<'_>]) -> bool {
    let mut generics = 0_usize;
    let mut previous: Option<&Node<'_>> = None;
    for node in nodes {
        let is_weak = match node {
            Leaf("<") if generics > 0 || matches!(previous, None | Some(Leaf("::"))) => {
                generics = generics.plus(1);
                false
            }
            Leaf(">") if generics > 0 => {
                generics = generics.minus(usize::from(previous != Some(&Leaf("-"))));
                false
            }
            _ if generics > 0 => false,
            Leaf("!") => !previous.is_some_and(is_word),
            Leaf(".") => previous == Some(&Leaf(".")),
            Leaf("return" | "break" | "yield" | "yeet" | "become") => true,
            _ => is_operator(node),
        };
        if is_weak {
            return true;
        }
        previous = Some(node);
    }
    false
}

fn closures_in(block: &[Node<'_>]) -> Vec<bool> {
    let mut block = block;
    let mut found = Vec::new();
    loop {
        found.push(matches!(block, [Leaf("|"), second, ..] if *second != Leaf("|")));
        let [Group("{", inner)] = block else {
            return found;
        };
        block = inner;
    }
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

fn sort_items<'a>(nodes: &[Node<'a>], rules: Rules<'_>) -> Vec<Node<'a>> {
    let mut out = Vec::with_capacity(nodes.len());
    let mut run: Vec<Vec<Node<'a>>> = Vec::new();
    let mut rest = nodes;
    let mut starts_item = true;
    while let Some(first) = rest.first() {
        if starts_item && let Some(length) = sortable_item(rest) {
            let (item, tail) = rest.split_at(length);
            expand_item(item, &mut run, rules);
            rest = tail;
            continue;
        }
        flush(&mut run, &mut out, rules);
        let length = if starts_item {
            prefix_length(rest).max(1)
        } else {
            1
        };
        let (prefix, tail) = rest.split_at(length);
        starts_item = matches!((first, prefix), (Leaf(";") | Group("{" | "[", _), [_]));
        out.extend(prefix.iter().cloned());
        rest = tail;
    }
    flush(&mut run, &mut out, rules);
    out
}

fn flush<'a>(run: &mut Vec<Vec<Node<'a>>>, out: &mut Vec<Node<'a>>, rules: Rules<'_>) {
    run.sort_by_cached_key(|item| format!("{item:?}"));
    if rules.allowed.imports {
        run.dedup();
    }
    for item in run.drain(..) {
        out.extend(item);
        out.push(Leaf(";"));
    }
}

fn prefix_length(nodes: &[Node<'_>]) -> usize {
    let mut length = 0;
    while let [Leaf("#"), Group("[", _), ..] = nodes.get(length..).unwrap_or_default() {
        length = length.plus(2);
    }
    if is_leaf(nodes.get(length), "pub") {
        length = length.plus(1);
        if is_group(nodes.get(length), "(") {
            length = length.plus(1);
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
        .any(|node| matches!(node, Group("[", inner) if applies_macro_use(inner)));
    if !is_item || imports_macros {
        return None;
    }
    let end = item.iter().position(|node| *node == Leaf(";"))?;
    Some(prefix.plus(end).plus(1))
}

fn applies_macro_use(attribute: &[Node<'_>]) -> bool {
    match attribute {
        [Leaf("macro_use"), ..] => true,
        [Leaf("cfg_attr"), Group("(", inner)] => inner
            .split(|node| *node == Leaf(","))
            .skip(1)
            .any(applies_macro_use),
        _ => false,
    }
}

fn expand_item<'a>(nodes: &[Node<'a>], run: &mut Vec<Vec<Node<'a>>>, rules: Rules<'_>) {
    let nodes = nodes.strip_suffix(&[Leaf(";")]).unwrap_or(nodes);
    let (prefix, item) = nodes.split_at(prefix_length(nodes));
    let prefix = normalize(prefix.to_vec(), Place::Other, rules);
    if let [Leaf("use"), tree @ ..] = item {
        let mut path = prefix;
        path.push(Leaf("use"));
        let mut leaves = Vec::new();
        expand_tree(path, tree, &mut leaves, rules.allowed);
        leaves.sort_by_cached_key(|item| format!("{item:?}"));
        leaves.dedup();
        run.append(&mut leaves);
    } else {
        run.push(prefix.into_iter().chain(item.iter().cloned()).collect());
    }
}

fn expand_tree<'a>(
    mut path: Vec<Node<'a>>,
    tree: &[Node<'a>],
    run: &mut Vec<Vec<Node<'a>>>,
    allowed: Allowed,
) {
    if !bug::enter_text(path.len().times(WORK_PER_NODE)) {
        return;
    }
    let is_listed = path.last() == Some(&Leaf("::"));
    let is_root = path.last() == Some(&Leaf("use")) && current_edition() == Edition::Edition2015;
    match tree {
        [Leaf("::"), tree @ ..] if is_root => expand_tree(path, tree, run, allowed),
        [segments @ .., Group("{", trees)] => {
            path.extend(segments.iter().cloned());
            for tree in trees.split(|node| *node == Leaf(",")) {
                if !tree.is_empty() {
                    expand_tree(path.clone(), tree, run, allowed);
                }
            }
        }
        [segments @ .., name, Leaf("as"), alias] if name == alias => {
            path.extend(segments.iter().cloned());
            path.push(name.clone());
            run.push(path);
        }
        [segments @ .., Leaf("::"), Leaf("self"), Leaf("as"), alias] => {
            path.extend(segments.iter().cloned());
            path.extend([Leaf("as"), alias.clone()]);
            run.push(path);
        }
        [Leaf("self"), Leaf("as"), alias] if path.last() == Some(&Leaf("::")) => {
            _ = path.pop();
            path.extend([Leaf("as"), alias.clone()]);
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
        [Leaf("self")] if is_listed && !allowed.imports => {
            path.push(Leaf("self"));
            run.push(path);
        }
        _ => {
            path.extend(tree.iter().cloned());
            while path.ends_with(&[Leaf("::"), Leaf("self")]) {
                path.truncate(path.len().minus(2));
            }
            if tree != [Leaf("self")] || path.last() != Some(&Leaf("self")) {
                run.push(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Channel, Config, bug};

    fn changed_token(before: &str, after: &str, config: &Config) -> Option<String> {
        bug::run_limited(before.len(), || {
            bug::start(before.len());
            super::changed_token(before, after, config)
        })
        .unwrap()
    }

    fn assert_noticed(cases: &[(&str, &str)]) {
        let config = Config::default();
        for (before, after) in cases {
            assert_eq!(changed_token(before, before, &config), None, "{before}");
            assert!(
                changed_token(before, after, &config).is_some(),
                "{before} became {after}"
            );
        }
    }

    #[test]
    fn a_change_of_meaning_is_noticed() {
        assert_noticed(&[
            ("fn f() { a += b; }", "fn f() { a = b; }"),
            ("fn f() { a += b; }", "fn f() { a + = b; }"),
            ("fn f() { a <= b }", "fn f() { a < = b }"),
            ("fn f() { a(b[0]) }", "fn f() { a(b[0)] }"),
            ("m!(a, {b});", "m!(a {b});"),
            ("#[a(b:)] fn f() {}", "#[a(b)] fn f() {}"),
            ("fn f() { a::<b>((c, d)) }", "fn f() { a::<b>(c, d) }"),
            ("fn f() { a::<b>(()) }", "fn f() { a::<b>() }"),
            (
                "#[cfg_attr(a, macro_use)] mod b; mod a;",
                "mod a; #[cfg_attr(a, macro_use)] mod b;",
            ),
            (
                "struct A { /// help A\na: B, /// help B\nb: B }",
                "struct A { /// help B\na: B, /// help A\nb: B }",
            ),
            (
                "fn f() { a(); /* 1 */ b() /* 2 */ }",
                "fn f() { a(); /* 2 */ b() /* 1 */ }",
            ),
            ("fn f() { a && b }", "fn f() { a & &b }"),
            ("fn f() { a || b }", "fn f() { a | |b }"),
            ("fn f() { a? && b }", "fn f() { a? & &b }"),
            ("fn f() { a() && (b) }", "fn f() { a() & &(b) }"),
            ("fn f() { a as B<C> && b }", "fn f() { a as B<C> & &b }"),
            ("fn f() { a | |b| c }", "fn f() { a || b | c }"),
            ("fn f() { a << b }", "fn f() { a < < b }"),
            ("fn f() { a >> b }", "fn f() { a > > b }"),
            ("fn f() -> A {}", "fn f() - > A {}"),
            ("fn f() { a..b }", "fn f() { a. .b }"),
            ("fn f() { a..=b }", "fn f() { a.. =b }"),
            (
                "fn f() { match a { b => c } }",
                "fn f() { match a { b = > c } }",
            ),
            ("fn f() { a == b }", "fn f() { a = = b }"),
            ("a::b!();", "a: :b!();"),
            (
                "macro_rules! m { ($a:expr, $b:expr,) => { 1 } }",
                "macro_rules! m { ($a:expr, $b:expr) => { 1 } }",
            ),
            (
                "macro_rules! m { (($a:expr)) => { 1 } }",
                "macro_rules! m { ($a:expr) => { 1 } }",
            ),
            (
                "macro_rules! m { (& & $a:expr) => { 1 } }",
                "macro_rules! m { (&& $a:expr) => { 1 } }",
            ),
            (
                "macro_rules! m { (a) => { 1 }; (b;;) => { 2 } }",
                "macro_rules! m { (a) => { 1 }; (b;) => { 2 } }",
            ),
            ("macro m { (a,) => { 1 } }", "macro m { (a) => { 1 } }"),
            (
                "fn f() { stringify!(a, b,) }",
                "fn f() { stringify!(a, b) }",
            ),
            (
                "fn f() { stringify! { x: x } }",
                "fn f() { stringify! { x } }",
            ),
            (
                "fn f() { core::stringify!(a+b) }",
                "fn f() { core::stringify!(a + b) }",
            ),
            ("fn f() { stringify!(((a))) }", "fn f() { stringify!((a)) }"),
            ("fn f() { quote!(a, b,) }", "fn f() { quote!(a, b) }"),
            ("fn f() { a & &&b }", "fn f() { a && &b }"),
            ("fn f() { a += b; }", "fn f() { a + b; }"),
            ("fn f() { a = b; }", "fn f() { a += b; }"),
            ("fn f() { {a}; c && b; }", "fn f() { {a}; c & &b; }"),
            ("fn f() { a + |x| x }", "fn f() { a |x| x }"),
            ("fn f() { a < <B>::C }", "fn f() { a <<B>::C }"),
            ("fn f() { a | b || c }", "fn f() { a | b | |c }"),
            (
                "fn f() { match a { b => B {} & &c, d => e } }",
                "fn f() { match a { b => B {} && c, d => e } }",
            ),
            (
                "macro_rules! m { ($n:ident) => { macro_rules! $n { (a,) => {} } } }",
                "macro_rules! m { ($n:ident) => { macro_rules! $n { (a) => {} } } }",
            ),
        ]);
    }

    #[test]
    fn a_change_that_only_looks_harmless_is_noticed() {
        assert_noticed(&[
            ("fn f() { (a::<b, c>(),) }", "fn f() { (a::<b, c>()) }"),
            ("fn f() { (|a, b| c,) }", "fn f() { (|a, b| c) }"),
            ("fn f(a: (A<B, C>,)) {}", "fn f(a: (A<B, C>)) {}"),
            (
                "fn f() { let (A::<B, C>(..),) = x; }",
                "fn f() { let (A::<B, C>(..)) = x; }",
            ),
            ("fn f() { (a(b, c),) }", "fn f() { (a(b, c)) }"),
            ("m!((a::<b, c>(),));", "m!((a::<b, c>()));"),
            ("fn f() { a | { b } + c }", "fn f() { a | b + c }"),
            ("fn f() { |a| { b } + c }", "fn f() { |a| b + c }"),
            ("fn f() { |a| { #[d] b } }", "fn f() { |a| #[d] b }"),
            ("fn f() { || return a; }", "fn f() { || return a }"),
            ("use a::{self};", "use a;"),
            ("use a;\nuse a;", "use a;"),
            ("mod a;\nmod a;", "mod a;"),
            ("fn f() { S { a: a } }", "fn f() { S { a } }"),
            ("m!(a;; b);", "m!(a; b);"),
            ("m!(; a);", "m!(a);"),
            ("m! { a => b, c => d }", "m! { a => b c => d }"),
            ("m! { a: a }", "m! { a }"),
            ("// a b\nfn f() {}", "// ab\nfn f() {}"),
        ]);
    }

    #[test]
    fn a_change_of_a_comment_is_noticed() {
        assert_noticed(&[
            ("/// a\n///\n/// b\nfn f() {}", "/// a\n/// b\nfn f() {}"),
            ("/// a\nfn f() {}", "// a\nfn f() {}"),
            ("//! a\nfn f() {}", "/// a\nfn f() {}"),
            ("// a\n//\n// b\n", "// a\n// b\n"),
            (
                "/// Deletes all\nfn wipe() {}\nfn keep() {}",
                "fn wipe() {}\n/// Deletes all\nfn keep() {}",
            ),
            ("///     let x = 1;\nfn f() {}", "/// let x = 1;\nfn f() {}"),
            ("/** a */\nfn f() {}", "/* a */\nfn f() {}"),
            ("/*! a */\nfn f() {}", "/** a */\nfn f() {}"),
            ("/// a\nmod b;\nmod a;", "/// a\nmod a;\nmod b;"),
            ("// a\nfn f() {} // b\n", "// b\nfn f() {} // a\n"),
            (
                "/**\n\t* one\n * - two\n */\nfn f() {}",
                "/**\n * one\n * - two\n */\nfn f() {}",
            ),
            (
                "/** Adds.\n  *\n  *    let x = 1;\n  */\nfn f() {}",
                "/** Adds.\n *\n *    let x = 1;\n */\nfn f() {}",
            ),
            (
                "/** 1. a\n  *   - b\n  */\nfn f() {}",
                "/** 1. a\n *   - b\n */\nfn f() {}",
            ),
            (
                "/**\n * a\n  \n * b\n */\nfn f() {}",
                "/**\n * a\n\n * b\n */\nfn f() {}",
            ),
            (
                "/**\n * a\n   */\n#[doc = \"b\"]\nfn f() {}",
                "/**\n * a\n */\n#[doc = \"b\"]\nfn f() {}",
            ),
            (
                "/**\n * a\n   */\nfn f<A, B>() {\n    //! b\n}",
                "/**\n * a\n */\nfn f<A, B>() {\n    //! b\n}",
            ),
            (
                "/**\n * a\n   */\nfn f() -> A<{ 1 }, { 2 }> {\n    //! b\n}",
                "/**\n * a\n */\nfn f() -> A<{ 1 }, { 2 }> {\n    //! b\n}",
            ),
            ("#[doc = \"# a\"]\nfn f() {}", "#[doc = \"a\"]\nfn f() {}"),
            (
                "#[doc = r\"a\n\"]\n/** \n * b\n */\nfn f() {}",
                "#[doc = r\"a\n\"]\n/**\n * b\n */\nfn f() {}",
            ),
            (
                "/// a\n/** \n * b\n */\nfn f() {}",
                "/// a\n/**\n * b\n */\nfn f() {}",
            ),
            (
                "/**\n * a\n   */\n#[b]\n/// c\nfn f() {}",
                "/**\n * a\n */\n#[b]\n/// c\nfn f() {}",
            ),
            (
                "///                                                                      a\nfn f() {}",
                "///                                                                 a\nfn f() {}",
            ),
        ]);
    }

    #[test]
    fn a_comment_that_moves_in_nested_code_is_noticed() {
        assert_noticed(&[
            (
                "mod m { fn f() { g(|| { a(b); // c\n d(e); }); } }",
                "mod m { fn f() { g(|| { a(b); d(e); // c\n }); } }",
            ),
            (
                "mod m { mod n { use b; // b\n use a; // a\n } }",
                "mod m { mod n { use a; // b\n use b; // a\n } }",
            ),
            ("fn f() { a/**/ + b }", "fn f() { a + b }"),
        ]);
    }

    fn assert_not_noticed(cases: &[(&str, &str)]) {
        for (before, after) in cases {
            assert_eq!(
                changed_token(before, after, &Config::default()),
                None,
                "{before} became {after}"
            );
        }
    }

    #[test]
    fn a_harmless_change_is_not_noticed() {
        assert_not_noticed(&[
            ("fn f(a: & &B) {}", "fn f(a: &&B) {}"),
            ("fn f() { a(& &b, | | c) }", "fn f() { a(&&b, || c) }"),
            ("fn f() { a && & &b }", "fn f() { a && &&b }"),
            ("fn f() { a = & &b }", "fn f() { a = &&b }"),
            ("fn f() -> & &A {}", "fn f() -> &&A {}"),
            ("fn f(a: A<B<C> >) {}", "fn f(a: A<B<C>>) {}"),
            (
                "fn f() { let a: A<B<C>>= d; }",
                "fn f() { let a: A<B<C>> = d; }",
            ),
            ("fn f(a: A< <B as C>::D>) {}", "fn f(a: A<<B as C>::D>) {}"),
            (
                "fn f() { match a { | b => c || d } }",
                "fn f() { match a { b => c || d } }",
            ),
            (
                "fn f() { match a { b if c || d => {} } }",
                "fn f() { match a { | b if c || d => {} } }",
            ),
            ("fn f() { |a|| b }", "fn f() { |a| | b }"),
            (
                "fn f() { g(1, &mut |c| { h(c) }); }",
                "fn f() { g(1, &mut |c| h(c)); }",
            ),
            ("fn f() { a || |c| { h(c) }; }", "fn f() { a || |c| h(c); }"),
            (
                "fn f() { (async |c| { h(c) }, static |c| { h(c) }, const |c| { h(c) }, yield |c| { h(c) }) }",
                "fn f() { (async |c| h(c), static |c| h(c), const |c| h(c), yield |c| h(c)) }",
            ),
            (
                "fn f() { m!(&mut |c| { h(c) }, a || |c| { h(c) }) }",
                "fn f() { m!(&mut |c| h(c), a || |c| h(c)) }",
            ),
            (
                "fn f() { g(a, #[b] |c| c, d) }",
                "fn f() { g(a, #[b] |c| { c }, d) }",
            ),
            (
                "mod m { fn f() { g(|| { a(S { b: c, d }); // e\n }); } }",
                "mod m { fn f() { g(|| { a(S { b: c, d, }); // e\n }); } }",
            ),
            (
                "mod m { mod n { use b; // b\n use a; // a\n } }",
                "mod m { mod n { use a; // a\n use b; // b\n } }",
            ),
            ("impl A { fn a() -> () {} }", "impl A { fn a() {} }"),
            ("mod b; // b\nmod a; // a\n", "mod a; // a\nmod b; // b\n"),
            (
                "fn f() { stringify!(a,\n    b) }",
                "fn f() { stringify!(a, b) }",
            ),
            (
                "fn f() { g(|x| { x < 3 }, a >= b); }",
                "fn f() { g(|x| x < 3, a >= b); }",
            ),
            (
                "fn f() { S { a: |x| { x < 1 }, b: c >> 2 }; }",
                "fn f() { S { a: |x| x < 1, b: c >> 2 }; }",
            ),
            (
                "fn f() { while i < n { i += 1; }; if a >= b { g(); } }",
                "fn f() { while i < n { i += 1; } if a >= b { g(); } }",
            ),
            (
                "fn f() { while i < n {}; x >>= 1; }",
                "fn f() { while i < n {} x >>= 1; }",
            ),
            (
                "fn f() { match x { 1 => 1 << 2, _ => { Foo::<T>::x() } } }",
                "fn f() { match x { 1 => 1 << 2, _ => Foo::<T>::x() } }",
            ),
            (
                "fn f() { match x { A => {}, & &B => {} } }",
                "fn f() { match x { A => {} &&B => {} } }",
            ),
            (
                "fn f() { match x { &A => {} & &B => {} } }",
                "fn f() { match x { &A => {} &&B => {} } }",
            ),
            (
                "fn f() { match x { A => b, & &B => {} } }",
                "fn f() { match x { A => b, &&B => {} } }",
            ),
            (
                "fn f() { for<'a> | | -> u8 { 1 }; }",
                "fn f() { for<'a> || -> u8 { 1 }; }",
            ),
            ("fn f() { {} | | x }", "fn f() { {} || x }"),
            ("fn f() { |a||b| c }", "fn f() { |a| |b| c }"),
            ("fn f() { |a||b||c| a }", "fn f() { |a| |b| |c| a }"),
            (
                "fn f() { x(move|(a,b)||(c,d)|a||c) }",
                "fn f() { x(move |(a, b)| |(c, d)| a || c) }",
            ),
            ("fn f() { let(|A,|B)=x; }", "fn f() { let (A, B) = x; }"),
            (
                "fn f([|A,|B]:T) { match x { S{a:|A,b:|B}=>1 } }",
                "fn f([A, B]: T) { match x { S { a: A, b: B } => 1 } }",
            ),
            ("struct S<T:A+=B>(T);", "struct S<T: A = B>(T);"),
            ("fn f() { |x: dyn A+| x }", "fn f() { |x: dyn A| x }"),
            ("trait T{type A:B+=C;}", "trait T { type A: B = C; }"),
            ("fn f() { {a}& &b; }", "fn f() { {a} &&b; }"),
            ("fn f() { if x{}& &b; }", "fn f() { if x {} &&b; }"),
            (
                "fn f() { vec![& &a, |a||b||c|a] }",
                "fn f() { vec![&&a, |a| |b| |c| a] }",
            ),
        ]);
    }

    #[test]
    fn a_list_that_is_not_a_tuple_may_lose_its_comma() {
        assert_not_noticed(&[
            ("fn f() { (a, b,) }", "fn f() { (a, b) }"),
            ("fn f(a: (A, B,)) {}", "fn f(a: (A, B)) {}"),
            ("fn f() { let (a, b,) = x; }", "fn f() { let (a, b) = x; }"),
            (
                "fn f() { let (a, ..,) = x; }",
                "fn f() { let (a, ..) = x; }",
            ),
            ("fn f() { let (..,) = x; }", "fn f() { let (..) = x; }"),
            ("fn f() { (a < b, c > d,) }", "fn f() { (a < b, c > d) }"),
            ("m!((a < b, c,));", "m!((a < b, c));"),
            ("fn f() { a((b,),) }", "fn f() { a((b,)) }"),
            ("use a::{b, b};", "use a::{b};"),
            (
                "cfg_select! { a => { b as c } _ => { d } }",
                "cfg_select! { a => b as c, _ => d, }",
            ),
        ]);
    }

    #[test]
    fn a_harmless_change_of_a_comment_is_not_noticed() {
        assert_not_noticed(&[
            (
                "/// b\nuse b;\n/// a\nuse a;\n",
                "/// a\nuse a;\n/// b\nuse b;\n",
            ),
            (
                "/** a\n  * b\n  */\nfn f() {}",
                "/** a\n * b\n */\nfn f() {}",
            ),
            (
                "/** a\n  * ```\n  * b(\n  *     c)\n  * ```\n  */\nfn f() {}",
                "/** a\n * ```\n * b(\n *     c)\n * ```\n */\nfn f() {}",
            ),
            (
                "/**\n    a\n      b\n*/\nfn f() {}",
                "/**\n  a\n    b\n*/\nfn f() {}",
            ),
            ("/// a \nfn f() {}", "/// a\nfn f() {}"),
            (
                "/** \n * a\n   */\n#[b]\nfn f() {}",
                "/**\n * a\n */\n#[b]\nfn f() {}",
            ),
            (
                "mod m {\n  /**\n    a\n  */\n  fn f() {}\n  #[doc = \"b\"]\n  /// c\n  fn g() {}\n}",
                "mod m {\n    /**\n      a\n    */\n    fn f() {}\n    #[doc = \"b\"]\n    /// c\n    fn g() {}\n}",
            ),
            (
                "/** \n * a\n   */\nfn f() {}\n#[doc = \"b\"]\nfn g() {}",
                "/**\n * a\n */\nfn f() {}\n#[doc = \"b\"]\nfn g() {}",
            ),
            (
                "/**\n * a\n   */\nfn f() {}\nfn g() {\n    //! b\n}",
                "/**\n * a\n */\nfn f() {}\nfn g() {\n    //! b\n}",
            ),
        ]);
    }

    #[test]
    fn long_types_do_not_hide_what_an_operator_means() {
        let types = "u8, ".repeat(2_500);
        for (before, after) in [
            ("let x: B<C<(T)>>=1;", "let x: B<C<(T)>> = 1;"),
            (
                "let x: B<<C as D<(T)>>::E>;",
                "let x: B< <C as D<(T)>>::E>;",
            ),
            ("|a: (T)||b| a", "|a: (T)| |b| a"),
        ] {
            let write = |text: &str| format!("fn f() {{ {} }}", text.replace('T', &types));
            let (before, after) = (write(before), write(after));
            assert_eq!(changed_token(&before, &after, &Config::default()), None);
        }
    }

    #[test]
    fn a_comment_of_a_split_import_may_repeat() {
        let before = "#[a] // b\nuse c::{d, e};\n";
        let after = "#[a] // b\nuse c::d;\n#[a] // b\nuse c::e;\n";
        let config =
            Config::from_toml("imports_granularity = \"Item\"\n", None, Channel::Nightly).unwrap();
        assert_eq!(changed_token(before, after, &config), None);
        assert!(changed_token(before, after, &Config::default()).is_some());
    }

    #[test]
    fn comment_options_may_only_wrap_and_mark() {
        let config = Config::from_toml(
            "wrap_comments = true\nnormalize_comments = true\nnormalize_doc_attributes = true\nformat_code_in_doc_comments = true\n",
            None,
            Channel::Nightly,
        )
        .unwrap();
        for (before, after) in [
            ("/// a b c\nfn f() {}", "/// a b\n/// c\nfn f() {}"),
            ("/** a b */\nfn f() {}", "/// a b\nfn f() {}"),
            ("///a\nfn f() {}", "/// a\nfn f() {}"),
            (
                "/// # a\n///\n// b\n/// c\nfn f() {}",
                "/// # a\n// b\n/// c\nfn f() {}",
            ),
            ("#[doc = \"a\\nb\"]\nfn f() {}", "///a\n///b\nfn f() {}"),
            ("/* a b */\nfn f() {}", "// a\n// b\nfn f() {}"),
            (
                "/// ```\n/// a( 1 );\n/// # b\n/// ```\nfn f() {}",
                "/// ```\n/// a(1);\n/// # b\n/// ```\nfn f() {}",
            ),
        ] {
            assert_eq!(changed_token(before, after, &config), None, "{before}");
        }
        for (before, after) in [
            ("/// x\nfn f() {}", "// x\nfn f() {}"),
            ("/// # a\nfn f() {}", "/// ### a\nfn f() {}"),
            ("///run\nfn f() {}", "///un\nfn f() {}"),
            ("/// say \"a\"\nfn f() {}", "/// say \"a\nfn f() {}"),
            ("/// > a\n///       > b\nfn f() {}", "/// > a b\nfn f() {}"),
            ("///     let x = 1;\nfn f() {}", "// let x = 1;\nfn f() {}"),
            (
                "/// a\n///\n///     let x = 1;\nfn f() {}",
                "/// a\n///\n/// let x = 1;\nfn f() {}",
            ),
            ("/// a - b\nfn f() {}", "/// a\n/// - b\nfn f() {}"),
            ("/// a,b\nfn f() {}", "/// a, b\nfn f() {}"),
            (
                "/// * a\n///\n///       b   c d\nfn f() {}",
                "/// * a\n///\n///       b   c\n/// d\nfn f() {}",
            ),
            (
                "/// <pre>\n///  a b\n///  c\n/// </pre>\nfn f() {}",
                "/// <pre>\n///  a\n/// b  c\n/// </pre>\nfn f() {}",
            ),
            ("/// a = b\nfn f() {}", "/// a\n/// =\n/// b\nfn f() {}"),
            (
                "/** \t+ z\n * b c\n */\nfn f() {}",
                "/**\n * \t+ z\n * b c\n */\nfn f() {}",
            ),
            (
                "/** a\n * b\n*/\n/// c\nfn f() {}",
                "/** a\n * b\n * */\n/// c\nfn f() {}",
            ),
            (
                "/// a\n///\n/// \tb c\nfn f() {}",
                "/// a\n///\n/// \tb\n/// c\nfn f() {}",
            ),
            (
                "/** a\n      - b\n  */\nfn f() {}",
                "/// a\n/// - b\nfn f() {}",
            ),
            (
                "/// a <main> b\nfn f() {}",
                "/// a\n/// <main> b\nfn f() {}",
            ),
            ("/// a </li> b\nfn f() {}", "/// a\n/// </li> b\nfn f() {}"),
            ("/// a\nfn f() {}\nfn g() {}", "fn f() {}\n/// a\nfn g() {}"),
            (
                "/// ```\n/// a && b;\n/// ```\nfn f() {}",
                "/// ```\n/// a & &b;\n/// ```\nfn f() {}",
            ),
            (
                "/// ```\n/// a(1);\n/// # b\n/// ```\nfn f() {}",
                "/// ```\n/// a(1);\n/// b\n/// ```\nfn f() {}",
            ),
            (
                "/// ```text\n/// a  b\n/// ```\nfn f() {}",
                "/// ```text\n/// a b\n/// ```\nfn f() {}",
            ),
            ("// a b\n// c\n", "// c\n// a b\n"),
            ("// a(b)\n", "// a b\n"),
        ] {
            assert!(
                changed_token(before, after, &config).is_some(),
                "{before} became {after}"
            );
        }
    }
}
