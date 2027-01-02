use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;

use biome_js_syntax::{
    AnyJsTemplateElement, JsImportNamedClause, JsSyntaxNode, JsSyntaxToken, JsTemplateExpression,
};
use biome_rowan::{AstNode as _, AstNodeList as _, AstSeparatedList as _, Language, SyntaxNode};

const SHOWN: usize = 80;
const LONG_COMMENT: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::fmt) struct Lost {
    what: &'static str,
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
            what,
            text: short,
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
        if self != Self::Hash && !from.starts_with("//") && !from.starts_with("/*") {
            return None;
        }
        let is_block = from.starts_with("/*");
        let end = from.char_indices().find_map(|(at, sign)| match sign {
            '\n' | '\r' | '\'' | '"' | '`' | '$' | '<' | ')' | '\\' => Some(at),
            '/' if is_block && at > 2 && from.as_bytes().get(at - 1) == Some(&b'*') => Some(at + 1),
            _ => None,
        });
        from.get(..end.unwrap_or(from.len()))
    }
}

fn ends_a_line(rest: &str) -> bool {
    let rest = rest.trim_start_matches([' ', '\t']);
    rest.is_empty() || rest.starts_with(['\n', '\r'])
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
    let (mut before, mut after) = (before, after);
    while let Some(from) = memchr::memchr(sign, before.as_bytes()).and_then(|at| before.get(at..)) {
        let Some(mark) = signs.mark(from) else {
            before = from.get(1..).unwrap_or_default();
            continue;
        };
        let wanted = mark.trim_end();
        let Some(found) = memchr::memmem::find(after.as_bytes(), wanted.as_bytes()) else {
            return false;
        };
        after = after.get(found + wanted.len()..).unwrap_or_default();
        before = from.get(mark.len()..).unwrap_or_default();
        if !mark.ends_with("*/") && ends_a_line(before) && !ends_a_line(after) {
            return false;
        }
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
    let lost = first_missing(wanted, found)?;
    Some(Lost::new("comment", &lost.text, text, lost.start))
}

fn first_missing(wanted: Vec<Comment>, found: Vec<Comment>) -> Option<Comment> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for comment in &found {
        *counts.entry(comment.text.clone()).or_default() += 1;
    }
    let mut is_new = |comment: &Comment| {
        let count = counts.get_mut(&comment.text).filter(|count| **count > 0);
        count.map(|count| *count -= 1).is_none()
    };
    let missing: Vec<Comment> = wanted.into_iter().filter(&mut is_new).collect();
    if missing.is_empty() {
        return None;
    }
    let mut joined: Vec<String> = found
        .into_iter()
        .filter(|comment| !is_new(comment))
        .map(|comment| comment.text)
        .collect();
    let mut near = 0;
    let mut places = Vec::with_capacity(missing.len());
    for comment in &missing {
        let holds = |at: &usize| {
            let text = joined.get(*at);
            text.is_some_and(|text| text.contains(comment.text.as_str()))
        };
        let Some(at) = (near..joined.len()).chain(0..near).find(holds) else {
            break;
        };
        near = at;
        places.push(at);
        if let Some(text) = joined.get_mut(at) {
            *text = text.replacen(comment.text.as_str(), "", 1);
        }
    }
    let holds_more = |at: &usize| joined.get(*at).is_some_and(|text| !text.trim().is_empty());
    let lost = if places.len() < missing.len() {
        places.len()
    } else {
        places.iter().position(holds_more)?
    };
    missing.into_iter().nth(lost)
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
    tables: [String; 2],
    import: String,
}

impl Guarded {
    pub(super) fn new(text: &str, root: &JsSyntaxNode) -> Option<Self> {
        let name = (0..=text.len())
            .map(|number| format!("k{number}"))
            .find(|name| !text.contains(name.as_str()))?;
        let marks = [format!("${{{name}}}"), format!("${{ {name} }}")];
        let [table, _] = &marks;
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
            tables: marks,
            import,
        })
    }

    pub(super) fn without_marks(&self, formatted: &str) -> Option<String> {
        let [table, spaced] = &self.tables;
        let plain = formatted.replace(table, "").replace(spaced, "");
        let plain = plain.replace(&self.import, "");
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
