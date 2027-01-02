use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;

use biome_js_syntax::{
    AnyJsTemplateElement, JsImportNamedClause, JsSyntaxNode, JsSyntaxToken, JsTemplateExpression,
    TsInitializedPropertySignatureClassMember, TsPropertySignatureClassMember,
};
use biome_rowan::{AstNode as _, AstNodeList as _, AstSeparatedList as _, Language, SyntaxNode};

const SHOWN: usize = 80;
const LONG_COMMENT: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::fmt) struct Lost {
    what: Option<&'static str>,
    text: String,
    line: usize,
}

impl Lost {
    fn new(what: &'static str, lost: &str, text: &str, start: usize) -> Self {
        let has_words = |line: &&str| line.contains(char::is_alphanumeric);
        let shown = lost.lines().find(has_words).unwrap_or(lost).trim();
        let mut short: String = shown.chars().take(SHOWN).collect();
        if short.len() < shown.len() {
            short.push_str("...");
        }
        let before = text.get(..start).unwrap_or_default();
        Self {
            what: Some(what),
            text: short,
            line: line_ends(before) + 1,
        }
    }

    pub(super) fn time(text: &str, start: usize) -> Self {
        let before = text.get(..start).unwrap_or_default();
        Self {
            what: None,
            text: "a ? (b) : c => d".to_owned(),
            line: line_ends(before) + 1,
        }
    }

    pub(in crate::fmt) fn below(mut self, before: &str) -> Self {
        self.line += line_ends(before);
        self
    }
}

impl fmt::Display for Lost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { what, text, line } = self;
        let Some(what) = what else {
            return write!(
                f,
                "`{text}` is nested too deeply on line {line} for the parser of Biome to read it in time, so the file stays as it is"
            );
        };
        write!(
            f,
            "the style of Biome would lose the {what} `{text}` on line {line}, so the file stays as it is"
        )
    }
}

impl std::error::Error for Lost {}

pub(super) fn with_newlines(text: &str) -> Cow<'_, str> {
    if text.split("\r\n").any(|part| part.contains('\r')) {
        Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

fn line_ends(text: &str) -> usize {
    with_newlines(text).matches('\n').count()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Signs {
    Script,
    Slashes,
    Hash,
}

impl Signs {
    fn mark(self, from: &str) -> Option<&str> {
        let is_block = self != Self::Hash && from.starts_with("/*");
        if self != Self::Hash && !is_block && !from.starts_with("//") {
            return None;
        }
        let bytes = from.as_bytes();
        let start = if self == Self::Hash { 1 } else { 2 };
        let end = (start..bytes.len()).find_map(|at| match bytes.get(at)? {
            b'*' if is_block && bytes.get(at + 1) == Some(&b'/') => Some(at + 2),
            b'\n' | b'\r' | b'\'' | b'"' | b'`' | b'$' | b'<' | b')' | b'\\' => Some(at),
            _ => None,
        });
        from.get(..end.unwrap_or(from.len()))
    }

    fn starts_a_comment(self, text: &str) -> bool {
        match self {
            Self::Script | Self::Slashes => text.starts_with("//") || text.starts_with("/*"),
            Self::Hash => text.starts_with('#'),
        }
    }
}

struct Lines<'a> {
    text: &'a str,
    end: usize,
}

impl<'a> Lines<'a> {
    const fn new(text: &'a str) -> Self {
        Self { text, end: 0 }
    }

    fn rest_of_line(&mut self, at: usize) -> &'a str {
        if self.end < at {
            let rest = self.text.as_bytes().get(at..).unwrap_or_default();
            let length = memchr::memchr2(b'\n', b'\r', rest).unwrap_or(rest.len());
            self.end = at + length;
        }
        self.text.get(at..self.end).unwrap_or_default().trim_end()
    }
}

fn before_templates(text: &str) -> impl Iterator<Item = (&str, &str)> {
    memchr::memchr_iter(b'`', text.as_bytes()).filter_map(|at| {
        let head = text.get(..at)?;
        let code = head.trim_end();
        Some((code, head.get(code.len()..)?))
    })
}

fn is_commented(code: &str, blank: &str) -> bool {
    let last = || code.rsplit('\n').next().unwrap_or_default();
    code.ends_with("*/") || blank.contains('\n') && last().contains("//")
}

fn starts_a_line(code: &str) -> bool {
    let near = code.len().saturating_sub(LONG_COMMENT);
    let bytes = code.as_bytes().get(near..).unwrap_or_default();
    memchr::memmem::rfind(bytes, b"/*").is_none_or(|at| {
        let head = code.get(..near + at).unwrap_or_default();
        let head = head.trim_end_matches([' ', '\t']);
        head.is_empty() || head.ends_with('\n') || head.ends_with("*/")
    })
}

fn is_in_an_attribute_name(text: &str) -> bool {
    let is_name = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '$' | '.');
    let mut behind_colon = None;
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if behind_colon.is_some_and(|behind_colon| {
            let after_name = line.trim_start_matches(is_name).trim_start();
            line.starts_with([':', '=']) || behind_colon && after_name.starts_with('=')
        }) {
            return true;
        }
        let mut signs = memchr::memmem::find_iter(line.as_bytes(), b"//").peekable();
        behind_colon = signs.peek().is_some().then(|| {
            signs.any(|at| {
                let head = line.get(..at).unwrap_or_default();
                head.trim_end().ends_with(':')
            })
        });
    }
    false
}

fn may_become_text(text: &str) -> bool {
    let holds_markup = || memchr::memmem::find(text.as_bytes(), b"</").is_some();
    before_templates(text).any(|(code, blank)| {
        is_commented(code, blank) && (!code.ends_with("*/") || starts_a_line(code))
    }) || holds_markup() && is_in_an_attribute_name(text)
}

fn has_every_mark(signs: Signs, before: &str, after: &str) -> bool {
    let sign = match signs {
        Signs::Script | Signs::Slashes => b'/',
        Signs::Hash => b'#',
    };
    let (mut lines, mut written) = (Lines::new(before), Lines::new(after));
    let (mut at, mut at_after) = (0, 0);
    while let Some(next) = memchr::memchr(sign, before.as_bytes().get(at..).unwrap_or_default()) {
        at += next;
        let text = before.get(at..).unwrap_or_default();
        let Some(mark) = signs.mark(text) else {
            at += 1;
            continue;
        };
        let wanted = mark.trim_end();
        let rest = after.as_bytes().get(at_after..).unwrap_or_default();
        let Some(found) = memchr::memmem::find(rest, wanted.as_bytes()) else {
            return false;
        };
        at_after += found;
        if !mark.starts_with("/*") {
            let line = lines.rest_of_line(at);
            let line_after = written.rest_of_line(at_after);
            if line_after.len() > line.len() && line_after.starts_with(line) {
                return false;
            }
        }
        at += mark.len();
        at_after += wanted.len();
    }
    true
}

struct Comment {
    text: String,
    start: usize,
}

fn comments<L: Language>(root: &SyntaxNode<L>) -> Vec<Comment> {
    std::iter::successors(root.first_token(), biome_rowan::SyntaxToken::next_token)
        .flat_map(|token| [token.leading_trivia(), token.trailing_trivia()])
        .flat_map(|side| side.pieces())
        .filter(biome_rowan::SyntaxTriviaPiece::is_comments)
        .map(|piece| {
            let text = with_newlines(piece.text());
            let lines: Vec<&str> = text.lines().map(str::trim).collect();
            Comment {
                text: lines.join("\n").trim().to_owned(),
                start: piece.text_range().start().into(),
            }
        })
        .collect()
}

pub(super) fn lost_comment<L: Language>(
    signs: Signs,
    text: &str,
    root: &SyntaxNode<L>,
    after: &str,
    parse: impl FnOnce(&str) -> SyntaxNode<L>,
) -> Option<Lost> {
    let may_become_text = signs == Signs::Script && may_become_text(text);
    if !may_become_text && has_every_mark(signs, text, after) {
        return None;
    }
    let wanted = comments(root);
    if wanted.is_empty() {
        return None;
    }
    let found = comments(&parse(&with_newlines(after)));
    let lost = first_missing(signs, wanted, &found)?;
    Some(Lost::new("comment", &lost.text, text, lost.start))
}

fn first_missing(signs: Signs, wanted: Vec<Comment>, found: &[Comment]) -> Option<Comment> {
    let mut counts = counted(found);
    let missing: Vec<Comment> = wanted
        .into_iter()
        .filter(|comment| !take(&mut counts, &comment.text))
        .collect();
    if missing.is_empty() {
        return None;
    }
    let mut joined = counted(&missing);
    for comment in found {
        if take(&mut counts, &comment.text)
            && let Some(parts) = comments_alone(signs, &comment.text, &joined)
        {
            for part in parts {
                _ = take(&mut joined, part);
            }
        }
    }
    missing
        .into_iter()
        .find(|comment| take(&mut joined, &comment.text))
}

fn counted(comments: &[Comment]) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for comment in comments {
        *counts.entry(comment.text.clone()).or_default() += 1;
    }
    counts
}

fn take(counts: &mut HashMap<String, usize>, text: &str) -> bool {
    let count = counts.get_mut(text).filter(|count| **count > 0);
    count.map(|count| *count -= 1).is_some()
}

fn comments_alone<'a>(
    signs: Signs,
    text: &'a str,
    missing: &HashMap<String, usize>,
) -> Option<Vec<&'a str>> {
    let mut parts = Vec::new();
    let mut start = 0;
    let ends = text
        .match_indices(char::is_whitespace)
        .map(|(at, blank)| at + blank.len())
        .filter(|at| signs.starts_a_comment(text.get(*at..).unwrap_or_default()))
        .chain([text.len()]);
    for end in ends {
        let part = text.get(start..end)?.trim_end();
        if missing.get(part).is_some_and(|count| *count > 0) {
            parts.push(part);
            start = end;
        }
    }
    (start == text.len()).then_some(parts)
}

fn types_of_members(root: &JsSyntaxNode) -> Vec<Option<(String, usize)>> {
    root.descendants()
        .filter_map(|node| {
            if let Some(member) = TsPropertySignatureClassMember::cast_ref(&node) {
                return Some(member.property_annotation().map(|annotation| {
                    let node = annotation.syntax();
                    (node.text_trimmed().to_string(), node.text_trimmed_range())
                }));
            }
            let member = TsInitializedPropertySignatureClassMember::cast(node)?;
            Some(
                member
                    .question_mark_token()
                    .map(|token| (token.text_trimmed().to_owned(), token.text_trimmed_range())),
            )
        })
        .map(|found| found.map(|(text, range)| (text, range.start().into())))
        .collect()
}

pub(super) fn lost_type(
    text: &str,
    root: &JsSyntaxNode,
    after: impl FnOnce() -> JsSyntaxNode,
) -> Option<Lost> {
    _ = memchr::memmem::find(text.as_bytes(), b"-ignore")?;
    let wanted = types_of_members(root);
    if wanted.iter().all(Option::is_none) {
        return None;
    }
    let found = types_of_members(&after());
    let (lost, start) = wanted
        .into_iter()
        .enumerate()
        .find_map(|(at, member)| member.filter(|_| !matches!(found.get(at), Some(Some(_)))))?;
    Some(Lost::new("type", &lost, text, start))
}

fn may_hold_a_table(text: &str) -> bool {
    before_templates(text).any(|(code, blank)| {
        let is_tag = ["each", "for", "prop", ")"]
            .iter()
            .any(|end| code.ends_with(end));
        is_tag || code.ends_with('>') && !code.ends_with("=>") || is_commented(code, blank)
    })
}

fn is_table(template: &JsTemplateExpression) -> bool {
    let first = template.elements().iter().next();
    matches!(first, Some(AnyJsTemplateElement::JsTemplateChunkElement(_)))
        && template
            .tag()
            .is_some_and(|tag| tag.omit_parentheses().contains_a_test_each_pattern())
}

fn tables(root: &JsSyntaxNode) -> impl Iterator<Item = JsTemplateExpression> {
    root.descendants()
        .filter_map(JsTemplateExpression::cast)
        .filter(is_table)
}

fn beside_values(table: &JsTemplateExpression) -> impl Iterator<Item = JsSyntaxToken> {
    table
        .elements()
        .iter()
        .skip(1)
        .filter_map(|element| match element {
            AnyJsTemplateElement::JsTemplateChunkElement(chunk) => {
                chunk.template_chunk_token().ok()
            }
            AnyJsTemplateElement::JsTemplateElement(_) => None,
        })
        .filter(|chunk| {
            chunk
                .text()
                .contains(|c: char| !c.is_whitespace() && c != '|')
        })
}

pub(super) fn text_beside_values(text: &str, root: &JsSyntaxNode) -> Option<Lost> {
    if !may_hold_a_table(text) {
        return None;
    }
    let chunk = tables(root).find_map(|table| beside_values(&table).next())?;
    let beside = chunk.text();
    let words = beside.trim_start_matches(|c: char| c.is_whitespace() || c == '|');
    let start = usize::from(chunk.text_range().start()) + beside.len() - words.len();
    let first = words.lines().next().unwrap_or_default();
    Some(Lost::new(
        "text beside the values of a test table",
        first,
        text,
        start,
    ))
}

pub(super) struct Guarded {
    pub(super) text: String,
    name: String,
    table: String,
    import: String,
}

impl Guarded {
    pub(super) fn new(text: &str, root: &JsSyntaxNode) -> Option<Self> {
        let name = (0..=text.len())
            .map(|number| format!("k{number}"))
            .find(|name| !text.contains(name.as_str()))?;
        let table = format!("${{{name}}}");
        let import = format!("/*{name}*/ ");
        let mut places: Vec<(usize, &str)> = tables(root)
            .filter(|table| beside_values(table).next().is_some())
            .filter_map(|found| {
                let tick = found.l_tick_token().ok()?;
                Some((tick.text_trimmed_range().end().into(), table.as_str()))
            })
            .chain(
                root.descendants()
                    .filter_map(JsImportNamedClause::cast)
                    .filter_map(|clause| {
                        let start = name_in_commented_braces(&clause)?;
                        Some((start, import.as_str()))
                    }),
            )
            .collect();
        if places.is_empty() {
            return None;
        }
        places.sort_unstable();
        let mut guarded = String::with_capacity(text.len() + places.len() * import.len());
        let mut done = 0;
        for (place, mark) in places {
            guarded.push_str(text.get(done..place)?);
            guarded.push_str(mark);
            done = place;
        }
        guarded.push_str(text.get(done..)?);
        Some(Self {
            text: guarded,
            name,
            table,
            import,
        })
    }

    pub(super) fn without_marks(&self, formatted: &str) -> Option<String> {
        let spaced = format!("${{ {} }}", self.name);
        let plain = formatted
            .replace(&self.table, "")
            .replace(&spaced, "")
            .replace(&self.import, "");
        (!plain.contains(&self.name)).then_some(plain)
    }
}

fn name_in_commented_braces(clause: &JsImportNamedClause) -> Option<usize> {
    let names = clause.named_specifiers().ok()?;
    let specifiers = names.specifiers();
    if specifiers.len() != 1 {
        return None;
    }
    let only = specifiers.iter().next()?.ok()?;
    let open = names.l_curly_token().ok()?;
    let close = names.r_curly_token().ok()?;
    let is_commented = open.has_leading_comments()
        || open
            .prev_token()
            .is_some_and(|token| token.has_trailing_comments())
        || close.has_trailing_comments()
        || close
            .next_token()
            .is_some_and(|token| token.has_leading_comments());
    is_commented.then(|| only.syntax().text_trimmed_range().start().into())
}

pub(super) fn same_text_beside_values(before: &JsSyntaxNode, after: &JsSyntaxNode) -> bool {
    let of = |root: &JsSyntaxNode| -> Vec<String> {
        tables(root)
            .flat_map(|table| beside_values(&table).collect::<Vec<_>>())
            .map(|chunk| {
                let lines = with_newlines(chunk.text());
                lines.lines().map(str::trim).collect::<Vec<_>>().join("\n")
            })
            .collect()
    };
    of(before) == of(after)
}
