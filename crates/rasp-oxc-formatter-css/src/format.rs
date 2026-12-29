use std::ops::Range;

use cow_utils::CowUtils;
use memchr::{memchr_iter, memchr3_iter, memmem};
use oxc_css_parser::{
    ParserBuilder, ParserOptions, TemplatePlaceholder,
    ast::{Statement, Stylesheet},
    error::ErrorKind,
};

use oxc_allocator::{Allocator, ArenaVec};
use oxc_diagnostics::OxcDiagnostic;
use oxc_formatter_core::{
    Document, EmbeddedIr, Format, FormatSession, FormatState, Formatted, Formatter, InputKind,
    Placeholder,
    builders::{empty_line, hard_line_break, soft_block_indent, text},
    spec::{FrontMatter, blank_front_matter, parse_front_matter, split_bom},
    write,
};
use oxc_span::Span;

use crate::{
    comments::CssComment,
    context::CssFormatContext,
    kept::part_keeps_signs,
    mask::{end_nested_properties, mask_unread_words},
    options::{CssFormatOptions, CssVariant},
    print::{self, CssFormatter},
};

/// Parse `source_text` as a stylesheet and build its formatter IR.
///
/// # Errors
/// Returns an [`OxcDiagnostic`] when the parse produces any error, including recoverable ones.
/// `oxc-css-parser` can recover from some syntax errors, but a tree with errors cannot be formatted faithfully,
/// so a single error is enough to bail out.
pub fn format<'a>(
    allocator: &'a Allocator,
    source_text: &'a str,
    options: CssFormatOptions,
) -> Result<Formatted<'a, CssFormatContext<'a>>, OxcDiagnostic> {
    // NOTE: this wrapper labels the run `PhysicalFile` with NO services:
    // front matter is detected but kept verbatim (no dispatcher),
    // and `@apply` Tailwind classes print unsorted.
    // Hosts that want them use `format_with_session` with the services installed.
    format_with_session(
        &FormatSession::new(allocator, InputKind::PhysicalFile),
        source_text,
        options,
    )
}

/// Like [`format()`], but on a caller-supplied [`FormatSession`].
///
/// The session's dispatcher formats this document's front matter body
/// (YAML through oxfmt's native registry;
/// see `write_front_matter` for the routing and every verbatim degradation),
/// and its Tailwind sorter orders the collected `@apply` classes at finalize.
///
/// # Errors
/// Same as [`format()`].
pub fn format_with_session<'a>(
    session: &FormatSession<'a>,
    source_text: &'a str,
    options: CssFormatOptions,
) -> Result<Formatted<'a, CssFormatContext<'a>>, OxcDiagnostic> {
    // The envelope matrix has one decision input, the session's `InputKind`:
    // this entry is the physical-root half (owns BOM + front matter);
    // every embedded kind goes through `format_to_ir`.
    debug_assert!(
        session.input_kind() == InputKind::PhysicalFile,
        "format_with_session is the physical-root entry; embedded inputs go through format_to_ir"
    );
    let ParsedCss { stylesheet, comments, source, has_bom, front_matter } =
        parse_for_format(session.allocator(), source_text, options, CssRoot::Stylesheet)?;

    let context = CssFormatContext::new(options, source, comments, None);
    // A root `Document` owns a fresh Tailwind class scope
    let session = session.with_new_tailwind_scope();
    let mut state = FormatState::new_with_session(context, session.clone());
    // Pre-allocate: measured on 616 real-world files (bootstrap, vscode, saleor; css/scss/less),
    // 0.5x source bytes plus a 1024-element floor for tiny-file spikes avoids reallocation for 98% of the corpus.
    let capacity = (source.len() / 2).max(1024);
    let mut buffer = Formatter::with_capacity(capacity, &mut state);

    write!(&mut buffer, FormatCssRoot { stylesheet: &stylesheet, has_bom, front_matter });

    let elements = buffer.into_vec();
    let context = state.into_context();
    if let Some(at) = context.open_interpolation().get() {
        return Err(unterminated(at, "interpolation"));
    }

    let ir = Document::new(elements, session.take_sorted_tailwind_classes());

    Ok(Formatted::new(ir, context))
}

/// [`parse_for_format`] output: the AST, plus the envelope [`format()`] prints around it.
pub struct ParsedCss<'a> {
    pub stylesheet: Stylesheet<'a>,
    /// Sorted comments; oxc-css-parser keeps them out of the AST.
    pub comments: &'a [CssComment],
    /// Normalized source every span indexes into.
    source: &'a str,
    has_bom: bool,
    front_matter: Option<FrontMatter<'a>>,
}

/// Parse `source_text` the way the formatter does, for callers that inspect the AST
/// (e.g. a harness comparing what the source held against the formatted output).
///
/// [`format()`] goes through this too, so what a caller sees is exactly what gets formatted.
/// Owns the envelope (BOM split, `\r` normalization, front matter blanking).
/// `root` is what the source is: [`format()`] parses a stylesheet, [`format_to_ir`] a fragment.
///
/// # Errors
/// Same as [`format()`].
pub fn parse_for_format<'a>(
    allocator: &'a Allocator,
    source_text: &'a str,
    options: CssFormatOptions,
    root: CssRoot,
) -> Result<ParsedCss<'a>, OxcDiagnostic> {
    let (has_bom, stripped) = split_bom(source_text);

    // A document root owns front matter;
    // the session's dispatcher decides whether its body actually formats (`write_front_matter`).
    let PreparedSource { source, parse_source, front_matter } = prepare_source(allocator, stripped);
    let is_scss = options.variant == CssVariant::Scss;
    let ended = is_scss.then(|| end_nested_properties(parse_source)).flatten();
    let unmasked = ended.map_or(parse_source, |ended| allocator.alloc_str(&ended));
    let masked = mask_interpolated_percentages(unmasked, is_scss);
    let parse_source = masked.map_or(unmasked, |masked| allocator.alloc_str(&masked));
    let (stylesheet, comments) = parse_stylesheet(allocator, parse_source, options, root)
        .or_else(|err| {
            let masked =
                mask_unread_words(parse_source, options.variant).ok_or_else(|| err.clone())?;
            parse_stylesheet(allocator, allocator.alloc_str(&masked), options, root)
                .map_err(|_| err)
        })
        .or_else(|err| {
            if parse_source == unmasked {
                return Err(err);
            }
            parse_stylesheet(allocator, unmasked, options, root).map_err(|_| err)
        })
        .map_err(|mut err| {
            oxc_formatter_core::restore_crlf_labels(&mut err.labels, stripped);
            oxc_formatter_core::rebase_labels(&mut err.labels, source_text, stripped);
            err
        })?;

    if root == CssRoot::Fragment
        && let Some(span) = selector_without_block(&stylesheet, source)
    {
        return Err(OxcDiagnostic::error("selector has no block").with_label(span));
    }

    if let Some(span) = html_comment_mark(source, comments) {
        return Err(OxcDiagnostic::error("the formatter would lose `<!--` and `-->` in this CSS")
            .with_label(span));
    }

    Ok(ParsedCss { stylesheet, comments, source, has_bom, front_matter })
}

fn html_comment_mark(source: &str, comments: &[CssComment]) -> Option<Span> {
    if !source.contains("<!--") && !source.contains("-->") {
        return None;
    }
    let bytes = source.as_bytes();
    let mut comments = comments.iter().map(|comment| comment.span).peekable();
    let mut quote = None;
    let mut in_name = false;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        if quote.is_none()
            && let Some(comment) = comments.next_if(|comment| comment.start as usize <= at)
        {
            at = at.max(comment.end as usize);
            in_name = false;
            continue;
        }
        let rest = &bytes[at..];
        let mark = if rest.starts_with(b"<!--") {
            4
        } else if rest.starts_with(b"-->") && !in_name {
            3
        } else {
            0
        };
        if mark > 0 && quote.is_none() {
            return Some(Span::sized(u32::try_from(at).ok()?, mark));
        }
        match (quote, byte) {
            (_, b'\\') => at += 1,
            (Some(open), _) if open == byte || byte == b'\n' => quote = None,
            (None, b'"' | b'\'') => quote = Some(byte),
            _ => {}
        }
        in_name = byte.is_ascii_alphanumeric() || !byte.is_ascii() || b"-_\\".contains(&byte);
        at += 1;
    }
    None
}

fn mask_interpolated_percentages(source: &str, is_scss: bool) -> Option<String> {
    let mut masked = None;
    for (at, _) in source.match_indices('%') {
        if is_scss && ends_value(source, at) {
            masked.get_or_insert_with(|| source.to_owned()).replace_range(at..=at, "_");
            continue;
        }
        let number = source[..at].trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        if !number.ends_with('}') || !ends_with_block(&source[at + 1..]) {
            continue;
        }
        let line = number.rfind('\n').unwrap_or(0);
        let selector = &number[statement_start(number).max(line)..];
        if selector.contains("#{") && !selector.contains(':') {
            masked
                .get_or_insert_with(|| source.to_owned())
                .replace_range(number.len()..=at, &"_".repeat(at + 1 - number.len()));
        }
    }
    masked
}

fn ends_value(source: &str, percent: usize) -> bool {
    let before = &source[..percent];
    let after = &source[percent + 1..];
    let is_at_end = after.trim_ascii_start().starts_with([',', ')', ';', '}', '!']);
    if before.ends_with(|c: char| c.is_ascii_whitespace()) {
        return is_at_end;
    }
    if is_at_end && (before.ends_with('}') || ends_name(before)) {
        return true;
    }
    let is_word_end = is_at_end || after.starts_with([' ', '\t', '\n', '/', '*', '=']);
    is_word_end
        && before
            .strip_suffix('}')
            .and_then(matching_brace)
            .is_some_and(|open| source[..open].ends_with('#'))
}

pub fn statement_start(source: &str) -> usize {
    let mut end = source.len();
    while let Some(at) = source[..end].rfind(['{', '}', ';']) {
        let interpolation = source[at..]
            .starts_with('}')
            .then(|| matching_brace(&source[..at]))
            .flatten()
            .filter(|&open| source[..open].ends_with('#'));
        let Some(open) = interpolation else {
            return at + 1;
        };
        end = open;
    }
    0
}

fn ends_name(before: &str) -> bool {
    let is_name = |c: char| c.is_alphanumeric() || !c.is_ascii() || "-_$".contains(c);
    let word = &before[before.trim_end_matches(is_name).len()..];
    word.trim_start_matches('-').starts_with(|c: char| !c.is_ascii_digit())
}

const DEEPEST_INTERPOLATION: usize = 200;

fn matching_brace(source: &str) -> Option<usize> {
    let mut depth = 0_usize;
    source.rmatch_indices(['{', '}']).take(DEEPEST_INTERPOLATION).find_map(|(at, brace)| {
        if brace == "}" {
            depth += 1;
            return None;
        }
        let is_match = depth == 0;
        depth = depth.saturating_sub(1);
        is_match.then_some(at)
    })
}

fn ends_with_block(mut selectors: &str) -> bool {
    while let Some(end) = selectors.find(['{', '}', ';']) {
        if !selectors[..end].ends_with('#') {
            return selectors[end..].starts_with('{');
        }
        let Some(close) = selectors[end..].find('}') else { return false };
        selectors = &selectors[end + close + 1..];
    }
    false
}

fn selector_without_block(stylesheet: &Stylesheet<'_>, source: &str) -> Option<Span> {
    stylesheet.statements.iter().find_map(|statement| {
        let Statement::Declaration(declaration) = statement else { return None };
        let start = declaration.span.start as usize;
        let colon = declaration.colon_span;
        let name = &source[start..colon.start as usize];
        let value = source[colon.end as usize..declaration.span.end as usize].trim_start();
        let is_selector_name = name.contains(':') && !name.contains("#{");
        let is_selector_value = declaration.value_is_raw
            && !name.starts_with("--")
            && !value.starts_with("progid:")
            && value.contains(':');
        (is_selector_name || is_selector_value).then(|| to_span(declaration.span))
    })
}

/// Parse `source_text` and build the formatter IR for embedding into another
/// formatter's document (dispatcher path, e.g. css-in-js).
///
/// Unlike [`format()`], this:
/// - allocates from the session's shared arena and `GroupId` space
/// - emits neither a BOM nor the trailing newline
/// - parses a fragment ([`CssRoot::Fragment`]), so root declarations are statements
/// - `embedded_in` is what the part is embedded in, for the parse mode and print rules that depend on it ([`CssEmbeddedIn`]);
///   JSDoc / Markdown code blocks pass `None`
///
/// `@apply` Tailwind classes go into the session's class scope (shared with the parent),
/// the parent document owns the batch sort.
///
/// # Errors
/// Same as [`format()`].
pub fn format_to_ir<'a>(
    session: &FormatSession<'a>,
    source_text: &'a str,
    options: CssFormatOptions,
    embedded_in: Option<CssEmbeddedIn>,
) -> Result<EmbeddedIr<'a>, OxcDiagnostic> {
    // `FormatSession::dispatch` never hands a BOM-headed input to an embedded part,
    // so the BOM split inside `parse_for_format` is a no-op here.
    let root = match embedded_in {
        Some(CssEmbeddedIn::CssInJsTemplate(placeholder)) => CssRoot::CssInJsTemplate(placeholder),
        _ => CssRoot::Fragment,
    };
    let ParsedCss { stylesheet, comments, source, front_matter, .. } =
        parse_for_format(session.allocator(), source_text, options, root)?;
    if front_matter.is_some() && !session.input_kind().owns_front_matter() {
        // A fragment (css-in-js, JSDoc fence) never acquires file envelope semantics:
        // refuse the whole child instead of partially treating its head as front matter.
        return Err(OxcDiagnostic::error(
            "Front matter in a CSS fragment; the part is preserved as-is",
        ));
    }

    let holds_front_matter = front_matter.is_some();
    let context = CssFormatContext::new(options, source, comments, embedded_in);
    let mut state = FormatState::new_with_session(context, session.clone());
    let mut buffer = Formatter::new(&mut state);

    write!(&mut buffer, FormatCssEmbedded { stylesheet: &stylesheet, front_matter });

    let ir = buffer.into_vec();
    if let Some(at) = state.context().open_interpolation().get() {
        return Err(unterminated(at, "interpolation"));
    }
    let keeps_all = !options.sort_tailwindcss
        && !holds_front_matter
        && !matches!(embedded_in, Some(CssEmbeddedIn::CssInJsTemplate(_)));
    if keeps_all {
        part_keeps_signs(source, &ir)?;
    }
    Ok(EmbeddedIr { ir })
}

/// What an embedded CSS part is embedded in (the host translates the parent's request into this).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CssEmbeddedIn {
    /// A css-in-js template: SCSS grammar with the host's marker for each `${}` ([`CssRoot::CssInJsTemplate`]).
    CssInJsTemplate(Placeholder<'static>),
    /// An HTML `style` attribute's value: its declarations print on one line when they fit,
    /// the last `;` only when they do not.
    HtmlStyleAttribute,
}

/// What a CSS source is parsed as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CssRoot {
    /// A file: a root declaration is an error (Css / Scss).
    Stylesheet,
    /// An embedded part (JSDoc / Markdown code block): the root parses as a block's contents,
    /// so a root declaration is a statement (AGENTS.md "Error semantics").
    Fragment,
    /// A [`Self::Fragment`] from a css-in-js template, with the host's markers ([`CssEmbeddedIn::CssInJsTemplate`]).
    CssInJsTemplate(Placeholder<'static>),
}

/// Normalized source, its front matter (when present),
/// and the copy the CSS parser actually sees
/// (front matter blanked byte-preservingly so every span, comment, and source-gap scan aligns with `source`).
struct PreparedSource<'a> {
    source: &'a str,
    parse_source: &'a str,
    front_matter: Option<FrontMatter<'a>>,
}

fn prepare_source<'a>(allocator: &'a Allocator, source_text: &'a str) -> PreparedSource<'a> {
    // NOTE: Normalize line endings BEFORE parsing like Prettier, unlike other `oxc_formatter_xxx`.
    // For CSS formatter, the printer slices verbatim text from the source in many places.
    // (comments, progid, custom properties, ...etc)
    // And a raw `\r` reaching the core `text()` builder panics.
    // Spans stay consistent because parse and print both use the normalized source.
    let source = oxc_formatter_core::normalize_newlines_in(source_text, allocator);

    // Front matter is not CSS:
    // blank it out for the parser and keep the detection for the print side
    // (verbatim or dispatched, `write_front_matter`).
    let front_matter = parse_front_matter(source);
    let parse_source: &'a str = match &front_matter {
        Some(fm) => allocator.alloc_str(&blank_front_matter(source, fm.raw.len())),
        None => source,
    };
    let parse_source = mask_urls(allocator, parse_source);
    let parse_source = match mask_selectors(parse_source) {
        Some(masked) => allocator.alloc_str(&masked),
        None => parse_source,
    };

    PreparedSource { source, parse_source, front_matter }
}

/// The length of the block comment that starts `text`, where `/*/` closes nothing
fn block_comment_length(text: &str) -> Option<usize> {
    text[2..].find("*/").map(|end| end + 4)
}

fn mask_urls<'a>(allocator: &'a Allocator, source: &'a str) -> &'a str {
    let mut addresses =
        memchr::memchr_iter(b'(', source.as_bytes()).filter(|&at| ends_with_url(&source[..at]));
    if memmem::find(source.as_bytes(), b"//").is_none() || addresses.next().is_none() {
        return source;
    }
    let mut masked = String::with_capacity(source.len());
    let mut copied = 0;
    let mut at = 0;
    while let Some(offset) = source.as_bytes()[at..].iter().position(|byte| b"\"'/(".contains(byte))
    {
        at += offset;
        let rest = &source[at..];
        at += match rest.as_bytes()[0] {
            quote @ (b'"' | b'\'') => string_length(rest, quote),
            _ if rest.starts_with("/*") => block_comment_length(rest).unwrap_or(rest.len()),
            _ if rest.starts_with("//") && !source[..at].ends_with(':') => {
                rest.find('\n').unwrap_or(rest.len())
            }
            b'(' if ends_with_url(&source[..at]) => {
                let address = rest[1..].trim_start();
                let start = rest.len() - address.len();
                let mut depth = 0_usize;
                let mut previous = ' ';
                let after = address.trim_start_matches(|c: char| {
                    if previous == '\\' {
                        previous = ' ';
                        return true;
                    }
                    match c {
                        '{' if depth > 0 || previous == '#' => depth += 1,
                        '}' => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    previous = c;
                    depth > 0 || !c.is_whitespace() && !matches!(c, '"' | '\'' | '(' | ')')
                });
                let end = rest.len() - after.len();
                if after.trim_start().starts_with(')') {
                    masked.push_str(&source[copied..at + start]);
                    masked.push_str(&rest[start..end].cow_replace("//", "__"));
                    copied = at + end;
                    end
                } else {
                    1
                }
            }
            _ => 1,
        };
    }
    if copied == 0 {
        return source;
    }
    masked.push_str(&source[copied..]);
    allocator.alloc_str(&masked)
}

fn ends_with_url(before: &str) -> bool {
    let Some((name, function)) = before.as_bytes().split_last_chunk::<3>() else { return false };
    function.eq_ignore_ascii_case(b"url")
        && !name.last().is_some_and(|&byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') || !byte.is_ascii()
        })
}

fn mask_selectors(source: &str) -> Option<String> {
    let bytes = source.as_bytes();
    let holds_empty_list = || {
        memchr::memchr_iter(b'(', bytes)
            .any(|at| is_empty_selector_list(&source[..at], &source[at..]))
    };
    if memmem::find(bytes, b">>>").is_none()
        && memmem::find(bytes, b"/deep/").is_none()
        && !holds_empty_list()
    {
        return None;
    }
    let mut masked = source.to_owned();
    let mut parens = OpenParens::default();
    let mut boundary = 0;
    let mut block_after = |at: usize| {
        if boundary <= at {
            boundary = source[at..].find(['{', '}', ';']).map_or(source.len(), |end| at + end);
        }
        (source.as_bytes().get(boundary) == Some(&b'{')).then_some(boundary)
    };
    let mut at = 0;
    while let Some(offset) = source[at..].find(['"', '\'', '/', '>', '(']) {
        at += offset;
        let rest = &source[at..];
        let length = match rest.as_bytes()[0] {
            quote @ (b'"' | b'\'') => string_length(rest, quote),
            _ if rest.starts_with("/*") => block_comment_length(rest).unwrap_or(rest.len()),
            _ if rest.starts_with("//") => rest.find('\n').unwrap_or(rest.len()),
            _ if rest.starts_with("/deep/")
                && !source[..at].ends_with('(')
                && block_after(at).is_some() =>
            {
                masked.replace_range(at..at + 6, ".xdeep");
                6
            }
            b'>' => {
                let length = rest.len() - rest.trim_start_matches('>').len();
                if length == 3
                    && let Some(block) = block_after(at)
                    && !parens.holds_value(source, at, block)
                {
                    masked.replace_range(at + 1..at + 3, "  ");
                }
                length
            }
            b'(' if is_empty_selector_list(&source[..at], rest) && block_after(at).is_some() => {
                masked.replace_range(at - 1..at, "_");
                1
            }
            _ => 1,
        };
        at += length;
    }
    Some(masked)
}

#[derive(Default)]
struct OpenParens {
    read: usize,
    closed: usize,
    open: Vec<usize>,
}

impl OpenParens {
    fn holds_value(&mut self, source: &str, at: usize, block: usize) -> bool {
        for (offset, byte) in source.as_bytes()[self.read..at].iter().enumerate() {
            match byte {
                b'{' | b'}' | b';' => self.open.clear(),
                b'(' | b'[' => self.open.push(self.read + offset),
                b')' | b']' => drop(self.open.pop()),
                _ => {}
            }
        }
        self.read = at;
        let Some(&paren) = self.open.last() else { return false };
        if self.closed <= at {
            self.closed = source[at..].find(')').map_or(source.len(), |end| at + end);
        }
        source.as_bytes()[paren] == b'['
            || self.closed > block
            || !source[..paren].ends_with(|c: char| c.is_alphanumeric() || "-_".contains(c))
    }
}

fn is_empty_selector_list(before: &str, rest: &str) -> bool {
    let after = rest.as_bytes().get(1);
    after.is_some_and(|&byte| byte == b')' || byte.is_ascii_whitespace())
        && rest[1..].trim_start().starts_with(')')
        && ["deep", "global", "has", "host", "is", "local", "not", "slotted", "where"]
            .iter()
            .any(|name| before.strip_suffix(name).is_some_and(|before| before.ends_with(':')))
}

fn string_length(text: &str, quote: u8) -> usize {
    let mut escaped = false;
    for (index, byte) in text.bytes().enumerate().skip(1) {
        match byte {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            b'\n' => return index,
            _ if byte == quote => return index + 1,
            _ => {}
        }
    }
    text.len()
}

fn end_calls_with_mixins<'a>(
    allocator: &'a Allocator,
    source: &'a str,
    variant: CssVariant,
) -> &'a str {
    if !matches!(variant, CssVariant::Less) || !source.contains(".(") {
        return source;
    }
    let mut ended = None;
    let mut open = Vec::new();
    let mut rest = source;
    while let Some(c) = rest.chars().next() {
        let at = source.len() - rest.len();
        let skipped = match c {
            '\\' => rest[1..].chars().next().map(|escaped| 1 + escaped.len_utf8()),
            '"' | '\'' => Some(string_length(rest, c as u8)),
            '/' if rest.starts_with("/*") => block_comment_length(rest),
            '/' if rest.starts_with("//") && !source[..at].ends_with(':') => rest.find('\n'),
            _ => Some(c.len_utf8()),
        };
        match c {
            '(' | '{' => {
                let is_mixin = source[..at]
                    .strip_suffix('.')
                    .is_some_and(|before| before.trim_end().ends_with(','));
                if let Some(has_mixin) = open.last_mut() {
                    *has_mixin |= is_mixin;
                }
                open.push(false);
            }
            ')' | '}' => {
                let has_mixin = open.pop().unwrap_or(false);
                let after = &source[at + 1..];
                if has_mixin
                    && after.starts_with(|c: char| c.is_ascii_whitespace())
                    && !after.trim_start().starts_with([';', ',', ')', '}'])
                {
                    ended
                        .get_or_insert_with(|| source.to_owned())
                        .replace_range(at + 1..at + 2, ";");
                }
            }
            _ => {}
        }
        rest = &rest[skipped.unwrap_or(rest.len())..];
    }
    ended.map_or(source, |ended| allocator.alloc_str(&ended))
}

fn mask_moz_pref<'a>(allocator: &'a Allocator, source: &'a str) -> &'a str {
    let mut masked = None;
    for call in memmem::find_iter(source.as_bytes(), "-moz-pref(") {
        let before = &source[..call];
        let prelude = &before[before.rfind(['{', '}', ';']).map_or(0, |end| end + 1)..];
        let len = source[call..].find(')').map(|end| end + 1);
        if let Some(len) = len
            && prelude.contains("@media")
            && !before.ends_with('(')
        {
            masked
                .get_or_insert_with(|| source.to_owned())
                .replace_range(call..call + len, &format!("({})", "-".repeat(len - 2)));
        }
    }
    masked.map_or(source, |masked| allocator.alloc_str(&masked))
}

fn mask_nameless_nth_signs<'a>(allocator: &'a Allocator, source: &'a str) -> &'a str {
    if !source.contains("+-") {
        return source;
    }
    let mut masked = None;
    for open in memchr_iter(b'(', source.as_bytes()) {
        if !ends_with_nth_name(&source.as_bytes()[..open]) {
            continue;
        }
        let argument = without_leading_comments(&source[open + 1..]);
        let is_nameless = argument.strip_prefix("+-").is_some_and(|behind| {
            !behind.starts_with(|c: char| {
                c.is_ascii_alphabetic() || matches!(c, '-' | '_' | '\\') || !c.is_ascii()
            })
        });
        if is_nameless {
            let hyphen = source.len() - argument.len() + 1;
            masked.get_or_insert_with(|| source.to_owned()).replace_range(hyphen..=hyphen, "_");
        }
    }
    masked.map_or(source, |masked| allocator.alloc_str(&masked))
}

fn ends_with_nth_name(before: &[u8]) -> bool {
    const NAMES: [&str; 6] = [
        "nth-child",
        "nth-last-child",
        "nth-of-type",
        "nth-last-of-type",
        "nth-col",
        "nth-last-col",
    ];
    const LONGEST_ESCAPED_NAME: usize = 16 * 8;
    let near = &before[before.len().saturating_sub(LONGEST_ESCAPED_NAME + 1)..];
    memchr3_iter(b'n', b'N', b'\\', near).any(|start| {
        // Behind the `:` of a pseudo class, or a comment behind it
        let is_pseudo_class =
            start.checked_sub(1).is_some_and(|before| matches!(near[before], b':' | b'/'));
        is_pseudo_class && {
            let name = unescaped(&near[start..]);
            NAMES.iter().any(|nth| name.eq_ignore_ascii_case(nth.as_bytes()))
        }
    })
}

fn unescaped(name: &[u8]) -> Vec<u8> {
    let mut plain = Vec::new();
    let mut rest = name;
    while let Some((&byte, behind)) = rest.split_first() {
        rest = behind;
        if byte != b'\\' {
            plain.push(byte);
            continue;
        }
        let digits = rest.iter().take(6).take_while(|byte| byte.is_ascii_hexdigit()).count();
        let code = std::str::from_utf8(&rest[..digits])
            .ok()
            .and_then(|digits| u32::from_str_radix(digits, 16).ok());
        if let Some(code) = code {
            plain.push(u8::try_from(code).unwrap_or(b'?'));
            rest = &rest[digits..];
            rest = rest.strip_prefix(b"\r\n").unwrap_or(match rest.split_first() {
                Some((space, behind)) if space.is_ascii_whitespace() => behind,
                _ => rest,
            });
        }
    }
    plain
}

fn without_leading_comments(mut text: &str) -> &str {
    loop {
        text = text.trim_start();
        let end = if text.starts_with("/*") {
            block_comment_length(text)
        } else if text.starts_with("//") {
            text.find('\n')
        } else {
            None
        };
        let Some(end) = end else { return text };
        text = &text[end..];
    }
}

/// Parse the (already normalized, front-matter-blanked) source into an AST
/// and collect comments, bailing out on any error.
///
/// `parse_source` comes from [`prepare_source`]; a leading `\u{feff}` can never
/// arrive here (physical entries split the whole BOM run, `FormatSession::dispatch`
/// preserves BOM-headed embedded inputs), and this parser needs that guarantee:
/// `oxc-css-parser` strips a leading `\u{feff}` from the source itself, which
/// would desync every span from the source the printer slices.
fn parse_stylesheet<'a>(
    allocator: &'a Allocator,
    parse_source: &'a str,
    options: CssFormatOptions,
    root: CssRoot,
) -> Result<(Stylesheet<'a>, &'a [CssComment]), OxcDiagnostic> {
    let parse_source = mask_container_queries(allocator, parse_source);
    debug_assert!(!parse_source.starts_with('\u{feff}'), "callers must never pass a leading BOM");

    let hyphens =
        unreadable_name(parse_source.as_bytes(), options.variant).map_err(|(start, end)| {
            let found = &parse_source[start as usize..end as usize];
            let message = match found.as_bytes() {
                [b'.', b'-', ..] => "a class name cannot start this way".to_owned(),
                [b'@', ..] => format!("a call of `{found}` is no media query"),
                _ => format!("`{found}` starts no name"),
            };
            OxcDiagnostic::error(format!("Syntax error: {message}"))
                .with_label(Span::new(start, end))
        })?;
    let parse_source = if hyphens.is_empty() {
        parse_source
    } else {
        let mut masked = String::with_capacity(parse_source.len());
        let mut copied = 0;
        for hyphen in hyphens {
            masked.push_str(&parse_source[copied..hyphen]);
            masked.push('_');
            copied = hyphen + 1;
        }
        masked.push_str(&parse_source[copied..]);
        allocator.alloc_str(&masked)
    };

    let parse_source = end_calls_with_mixins(allocator, parse_source, options.variant);
    let parse_source = mask_moz_pref(allocator, parse_source);
    let parse_source = mask_nameless_nth_signs(allocator, parse_source);
    if let Some(open) = unclosed_bracket(parse_source, options.variant) {
        return Err(OxcDiagnostic::error("Syntax error: this bracket is never closed")
            .with_label(Span::sized(u32::try_from(open).unwrap_or_default(), 1)));
    }
    let mut parser = ParserBuilder::new(allocator, parse_source)
        .syntax(options.variant.to_css_syntax())
        .options(ParserOptions {
            // The host's marker, minus the leading backtick oxc-css-parser consumes as the placeholder sigil;
            // it closes one at a backtick too. Only valid for SCSS; oxc-css-parser asserts that.
            template_placeholder: match root {
                CssRoot::CssInJsTemplate(placeholder) => Some(TemplatePlaceholder {
                    prefix: placeholder
                        .prefix
                        .strip_prefix('`')
                        .filter(|_| placeholder.suffix == "`")
                        .expect("oxc-css-parser delimits a placeholder with backticks"),
                }),
                _ => None,
            },
            block_contents: root != CssRoot::Stylesheet,
        })
        .comments()
        .build();

    let stylesheet = parser.parse::<Stylesheet>().map_err(|error| to_diagnostic(&error))?;
    // Any recoverable error but a root declaration rejects the file.
    if let Some(error) = parser
        .recoverable_errors()
        .iter()
        .find(|error| !matches!(error.kind, ErrorKind::TopLevelDeclaration))
    {
        return Err(to_diagnostic(error));
    }
    if let Some(at) = parse_source.find(|c: char| !c.is_ascii_whitespace())
        && parse_source[at..].starts_with('\u{feff}')
    {
        let start = u32::try_from(at).unwrap_or_default();
        return Err(OxcDiagnostic::error("Syntax error: a byte order mark after the start")
            .with_label(Span::new(start, start + 3)));
    }
    if let Some(at) = parse_source.find(|c: char| !c.is_ascii_whitespace())
        && ends_front_matter(&parse_source[at..])
    {
        let start = u32::try_from(at).unwrap_or_default();
        return Err(OxcDiagnostic::error("Syntax error: front matter starts on the first line")
            .with_label(Span::new(start, start + 3)));
    }
    let mut comments = ArenaVec::from_iter_in(
        parser.comments().iter().map(|c| CssComment {
            span: to_span(c.span),
            inline: matches!(c.kind, oxc_css_parser::token::CommentKind::Line),
        }),
        &allocator,
    );
    let is_read_once = comments.is_sorted_by(|a, b| a.span.start < b.span.start);
    if !is_read_once {
        comments.sort_unstable_by_key(|c| c.span.start);
        comments.dedup_by_key(|c| c.span.start);
    }
    let comments: &'a [CssComment] = comments.into_arena_slice();

    let open_comment = comments.last().filter(|comment| {
        let text = &parse_source[comment.span.start as usize..comment.span.end as usize];
        !comment.inline && (text.len() < 4 || !text.ends_with("*/"))
    });
    let found = open_comment
        .map(|comment| (comment.span.start as usize, "comment"))
        .or_else(|| unclosed_in_last_statement(&stylesheet, parse_source, options.variant))
        .or_else(|| {
            let is_css = options.variant == CssVariant::Css;
            let at = is_css.then(|| broken_string(parse_source, comments)).flatten()?;
            Some((at, "string"))
        });
    if let Some((at, name)) = found {
        return Err(unterminated(at, name));
    }

    Ok((stylesheet, comments))
}

fn unclosed_bracket(source: &str, variant: CssVariant) -> Option<usize> {
    const MOST_READ_AGAIN: usize = 16;
    let bytes = source.as_bytes();
    let mut open = Vec::new();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        at += match byte {
            b'(' | b'[' | b'{' => {
                open.push(at);
                1
            }
            b')' | b']' | b'}' => {
                open.pop();
                1
            }
            b'\\' | b'"' | b'\'' | b'/' => {
                let (before, rest) = source.split_at(at);
                let is_line_comment =
                    variant != CssVariant::Css && rest.starts_with("//") && !before.ends_with(':');
                match byte {
                    b'\\' => 1 + rest[1..].chars().next().map_or(0, char::len_utf8),
                    b'/' if rest.starts_with("/*") => {
                        block_comment_length(rest).unwrap_or(rest.len())
                    }
                    b'/' if is_line_comment => rest.find('\n').unwrap_or(rest.len()),
                    b'/' => 1,
                    _ => string_length(rest, byte),
                }
            }
            _ => 1,
        };
    }
    open.get(MOST_READ_AGAIN).copied()
}

fn unclosed_in_last_statement(
    stylesheet: &Stylesheet<'_>,
    source: &str,
    variant: CssVariant,
) -> Option<(usize, &'static str)> {
    let start = match stylesheet.statements.last()? {
        Statement::QualifiedRule(_)
        | Statement::SassIfAtRule(_)
        | Statement::SassVariableDeclaration(_) => return None,
        Statement::AtRule(at_rule) if at_rule.block.is_some() => return None,
        statement => statement.span().start as usize,
    };
    unclosed(&source[start..], variant).map(|(at, name)| (start + at, name))
}

fn unterminated(at: usize, name: &str) -> OxcDiagnostic {
    let start = u32::try_from(at).unwrap_or_default();
    OxcDiagnostic::error(format!("Syntax error: unterminated {name}"))
        .with_label(Span::new(start, start + 1))
}

fn broken_string(source: &str, comments: &[CssComment]) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut comments = comments.iter().peekable();
    let mut at = 0;
    while let Some(found) = memchr::memchr2(b'"', b'\'', &bytes[at..]) {
        let start = at + found;
        while comments.next_if(|comment| comment.span.end as usize <= start).is_some() {}
        if let Some(comment) = comments.peek().filter(|c| (c.span.start as usize) < start) {
            at = comment.span.end as usize;
            continue;
        }
        let address = memchr::memrchr2(b'(', b')', &bytes[at..start])
            .map(|paren| at + paren)
            .filter(|&paren| bytes[paren] == b'(' && ends_with_url(&source[..paren]))
            .filter(|&paren| has_plain_address(&bytes[paren..], CssVariant::Css));
        if let Some(paren) = address {
            at = memchr::memchr(b')', &bytes[paren..]).map_or(bytes.len(), |end| paren + end);
            continue;
        }
        let escapes = bytes[at..start].iter().rev().take_while(|&&byte| byte == b'\\').count();
        if escapes % 2 == 1 {
            at = start + 1;
            continue;
        }
        at = start + 1;
        loop {
            let Some(end) = memchr::memchr3(bytes[start], b'\\', b'\n', &bytes[at..]) else {
                return Some(start);
            };
            match bytes[at + end] {
                b'\\' => at = (at + end + 2).min(bytes.len()),
                b'\n' => return Some(start),
                _ => {
                    at += end + 1;
                    break;
                }
            }
        }
    }
    None
}

#[derive(Default)]
pub struct ClosedCalls {
    start: usize,
    end: usize,
    parens: Vec<(usize, usize)>,
}

impl ClosedCalls {
    pub fn unclosed(
        &mut self,
        source: &str,
        call: Range<usize>,
        variant: CssVariant,
    ) -> Option<(usize, &'static str)> {
        if self.closes(source, &call) {
            return None;
        }
        let text = &source[call.clone()];
        if self.start <= call.start && call.end <= self.end {
            return unclosed(text, variant);
        }
        self.parens.clear();
        (self.start, self.end) = (call.start, call.end);
        find_unclosed(text, variant, |open, close| {
            self.parens.push((call.start + close, call.start + open));
        })
    }

    fn closes(&self, source: &str, call: &Range<usize>) -> bool {
        self.parens
            .binary_search_by_key(&(call.end - 1), |&(close, _)| close)
            .ok()
            .map(|index| self.parens[index].1)
            .filter(|&open| open >= call.start)
            .is_some_and(|open| {
                let name = &source.as_bytes()[call.start..open];
                let whole = name_before(&source.as_bytes()[..open]);
                name.len() >= whole.len() && !name.contains(&b'(')
            })
    }
}

pub fn unclosed(source: &str, variant: CssVariant) -> Option<(usize, &'static str)> {
    find_unclosed(source, variant, |_, _| {})
}

fn find_unclosed(
    source: &str,
    variant: CssVariant,
    mut closes: impl FnMut(usize, usize),
) -> Option<(usize, &'static str)> {
    let bytes = source.as_bytes();
    let line_comments = variant != CssVariant::Css;
    let mut open: Vec<(usize, u8)> = Vec::new();
    let mut custom_property = None;
    let mut starts_statement = true;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let rest = &bytes[at..];
        let blanks = rest.iter().take_while(|&&byte| byte == b' ').count();
        let word = rest[blanks..].iter().take_while(|byte| byte.is_ascii_alphanumeric()).count();
        if blanks + word > 0 {
            starts_statement &= word == 0;
            at += blanks + word;
            continue;
        }
        let inner = open.last().map(|&(_, opener)| opener);
        let quote = inner.filter(|&opener| is_quote(opener));
        let is_scss = variant == CssVariant::Scss;
        let interpolates = is_scss && rest.starts_with(b"#{");
        if is_scss && starts_statement && custom_property.is_none() && rest.starts_with(b"--") {
            custom_property = Some(open.len());
        }
        let ends_block = byte == b'}' && inner == Some(b'{');
        if quote.is_none()
            && ((byte == b';' && custom_property == Some(open.len()))
                || (ends_block && custom_property.is_some_and(|depth| depth >= open.len())))
        {
            custom_property = None;
        }
        starts_statement = quote.is_none()
            && (ends_block
                || matches!(byte, b';' | b'{')
                || (starts_statement && (byte.is_ascii_whitespace() || byte == b'/')));
        match byte {
            b'\\' => at += 2,
            b'#' if interpolates => {
                open.push((at, b'#'));
                at += 2;
            }
            b'\n' if quote.is_some() && variant == CssVariant::Css => break,
            b'\n' if quote.is_some() && custom_property.is_some() => {
                open.pop();
                at += 1;
            }
            b'`' if quote.is_none() && variant == CssVariant::Less => {
                open.push((at, byte));
                at += 1;
            }
            _ if inner == Some(b'u') => {
                match byte {
                    b')' => {
                        let start = open.pop().map_or(at, |(start, _)| start);
                        if custom_property.is_none()
                            && open.last().is_none_or(|&(_, opener)| opener != b'u')
                        {
                            closes(start, at);
                        }
                    }
                    b'(' => open.push((at, b'u')),
                    _ => {}
                }
                at += 1;
            }
            _ if quote.is_some() => {
                if quote == Some(byte) {
                    open.pop();
                }
                at += 1;
            }
            b'/' if rest.starts_with(b"/*") => {
                let Some(length) = memmem::find(&rest[2..], b"*/") else {
                    return Some((at, "comment"));
                };
                at += length + 4;
            }
            b'/' if line_comments && rest.starts_with(b"//") && custom_property.is_none() => {
                at += rest.iter().position(|&byte| byte == b'\n').unwrap_or(rest.len());
            }
            b'(' if is_scss && opens_address(&bytes[..at]) && has_open_address(rest) => {
                open.push((at, b'u'));
                at += 1;
            }
            b'(' if opens_address(&bytes[..at])
                && memchr::memchr2(b'(', b')', &rest[1..])
                    .is_none_or(|next| rest[next + 1] == b')')
                && has_plain_address(rest, variant) =>
            {
                let Some(end) = memmem::find(rest, b")") else {
                    return Some((at, "parenthesis"));
                };
                if custom_property.is_none() {
                    closes(at, at + end);
                }
                at += end + 1;
            }
            b'{' if inner == Some(b'#') => break,
            b'(' | b'[' | b'{' | b'"' | b'\'' => {
                open.push((at, byte));
                at += 1;
            }
            b'}' | b')' | b']' => {
                let openers: &[u8] = if byte == b'}' { b"#{" } else { b"([" };
                if inner.is_some_and(|opener| openers.contains(&opener))
                    && let Some((start, b'(')) = open.pop()
                    && byte == b')'
                    && custom_property.is_none()
                {
                    closes(start, at);
                }
                at += 1;
            }
            _ => at += 1,
        }
    }
    open.last().map(|&(at, opener)| match opener {
        b'#' => (at, "interpolation"),
        b'(' | b'u' => (at, "parenthesis"),
        b'[' => (at, "bracket"),
        b'{' => (at, "block"),
        _ => (at, "string"),
    })
}

fn opens_address(before: &[u8]) -> bool {
    const NAMES: [&[u8]; 3] = [b"url", b"url-prefix", b"domain"];
    let name = name_before(before);
    NAMES.iter().any(|known| name.eq_ignore_ascii_case(known))
}

fn has_open_address(call: &[u8]) -> bool {
    let address = call[1..].trim_ascii_start();
    let ends = |&at: &usize| {
        is_quote(address[at])
            || matches!(address[at], b'(' | b')')
            || address[at..].starts_with(b"#{")
    };
    (0..address.len()).find(ends).is_some_and(|at| address[at] == b'#')
}

fn has_plain_address(call: &[u8], variant: CssVariant) -> bool {
    let end = call.iter().position(|&byte| byte == b')' || is_quote(byte));
    if end.is_some_and(|end| is_quote(call[end])) {
        return false;
    }
    let address = &call[..end.unwrap_or(call.len())];
    let interpolates = variant == CssVariant::Scss && memmem::find(address, b"#{").is_some();
    let hides_end = memmem::find(address, b"/*").is_some() && address[1..].contains(&b'(');
    !interpolates && !hides_end
}

fn is_quote(byte: u8) -> bool {
    matches!(byte, b'"' | b'\'' | b'`')
}

fn starts_selector(value: &[u8]) -> bool {
    match value {
        [b'-', next, ..] => next.is_ascii_alphabetic() || matches!(next, b'-' | b'_' | b'\\'),
        [b'/', b'*', ..] | [b':' | b'_' | b'\\', ..] => true,
        [first, ..] => first.is_ascii_alphabetic() || !first.is_ascii(),
        [] => false,
    }
}

fn takes_selectors(name: &[u8]) -> bool {
    const NAMES: [&[u8]; 12] = [
        b"not",
        b"is",
        b"where",
        b"matches",
        b"has",
        b"global",
        b"local",
        b"deep",
        b"slotted",
        b"cue",
        b"cue-region",
        b"host",
    ];
    NAMES.iter().any(|known| name.eq_ignore_ascii_case(known))
}

const QUERY_RULES: [&[u8]; 3] = [b"@media", b"@import", b"@custom-media"];

fn unreadable_name(source: &[u8], variant: CssVariant) -> Result<Vec<usize>, (u32, u32)> {
    let less = variant == CssVariant::Less;
    let scss = variant == CssVariant::Scss;
    let slashes = |at: usize| less && source[at..].starts_with(b".//");
    let lone_hyphen = |at: usize| {
        source.get(at) == Some(&b'-')
            && source.get(at + 1).is_none_or(|&next| {
                !(next.is_ascii_alphabetic()
                    || matches!(next, b'-' | b'_' | b'\\')
                    || !next.is_ascii())
            })
    };
    let has = |mark: &[u8]| memmem::find_iter(source, mark).any(|at| lone_hyphen(at + 1));
    let has_escape = less && memmem::find(source, b"\\").is_some();
    let is_escaped_rule = |rest: &[u8]| {
        let name = &rest[..=name_length(&rest[1..])];
        name.contains(&b'\\') && is_query_rule(name)
    };
    let calls = less
        && memmem::find_iter(source, b"@").any(|at| {
            let rest = &source[at..];
            (QUERY_RULES.iter().any(|rule| {
                rest.get(..rule.len()).is_some_and(|name| name.eq_ignore_ascii_case(rule))
            }) || has_escape && is_escaped_rule(rest))
                && rest[1..].split(|byte| b"{;".contains(byte)).next().is_some_and(|prelude| {
                    let has = |mark: &[u8]| memmem::find(prelude, mark).is_some();
                    has(b"@") || has(b"/*") || has(b"//")
                })
        });
    let page_comments = [&b"<!--"[..], b"-->"];
    let holds_page_comment = memmem::find(source, b"-->").is_some();
    let has_slashes = less && memmem::find(source, b".//").is_some();
    if !(has_slashes
        || has(b"+-")
        || (scss && has(b"!-"))
        || (!scss && has(b".-"))
        || calls
        || holds_page_comment)
    {
        return Ok(Vec::new());
    }
    let starts_with = |at: usize, word: &[u8]| {
        source.get(at..at + word.len()).is_some_and(|found| found.eq_ignore_ascii_case(word))
    };
    let mut candidate = None;
    let mut hyphens = Vec::new();
    let mut in_plain_value = Vec::new();
    let mut in_value = false;
    let mut in_query = false;
    let broken_extend = |within: Range<usize>| {
        let text = if scss { &source[within.clone()] } else { &[] };
        memchr::memchr_iter(b'@', text)
            .map(|at| within.start + at)
            .filter(|&at| starts_with(at, b"@extend"))
            .find_map(|at| lone_hyphen_in_extend(source, at + 7, lone_hyphen))
    };
    let mut statement = 0;
    let mut has_call = false;
    let mut has_address = false;
    let mut reads_as_selector = false;
    let mut arguments = 0_usize;
    let mut parens = 0_usize;
    let mut depth = 0_usize;
    let mut escape_end = usize::MAX;
    let mut at = 0;
    while let Some(&byte) = source.get(at) {
        let end_of = |open: usize, close: &[u8]| {
            memmem::find(&source[at + open..], close)
                .map_or(at + open, |end| at + open + end + close.len())
        };
        match byte {
            b'\\' if starts_with(at + 1, b"url(") => at += 1,
            b'\\' => {
                at += 2;
                escape_end = at;
            }
            b'/' if starts_with(at, b"/*") => at = end_of(2, b"*/"),
            b'/' if variant != CssVariant::Css && starts_with(at, b"//") => at = end_of(2, b"\n"),
            b'"' | b'\'' => {
                has_address = true;
                let start = at + 1;
                at = start;
                while let Some(&inner) = source.get(at)
                    && inner != byte
                    && inner != b'\n'
                {
                    at += if inner == b'\\' { 2 } else { 1 };
                }
                let end = at.min(source.len());
                at = if source.get(at) == Some(&byte) { at + 1 } else { start };
                if memmem::find(&source[start..end], b"#{").is_some()
                    && let Some(mark) = broken_extend(start..end)
                {
                    return Err(offsets((mark, mark + 2)));
                }
            }
            b'u' | b'U' if starts_with(at, b"url(") => {
                let is_written = |&end: &usize| !source[..end].ends_with(b"\\");
                let mut closes = memchr::memchr_iter(b')', &source[at..]).map(|end| at + end);
                let end = closes.find(is_written).map_or(at + 4, |end| end + 1);
                let address = source.get(at + 4..end - 1).unwrap_or_default().trim_ascii();
                let opens_comment = [&b"/*"[..], b"//"]
                    .iter()
                    .any(|opener| memmem::find(address, opener).is_some());
                let is_plain = source[end - 1] == b')'
                    && if less || scss {
                        !address.iter().any(|byte| b"\"'(".contains(byte))
                            && (opens_comment || !address.iter().any(u8::is_ascii_whitespace))
                    } else {
                        !address.starts_with(b"\"") && !address.starts_with(b"'")
                    }
                    && !(less
                        && !in_value
                        && reads_address_as_call(&source[statement..at], has_call, has_address))
                    && escape_end != at
                    && !source[..at].last().is_some_and(|&byte| {
                        byte == b'.'
                            || byte.is_ascii_alphanumeric()
                            || b"-_#$".contains(&byte)
                            || !byte.is_ascii()
                    });
                if less && is_plain {
                    let dots = memmem::find_iter(&source[at..end], b".-").map(|dot| at + dot + 1);
                    hyphens.extend(dots.filter(|&hyphen| lone_hyphen(hyphen)));
                }
                has_call |= is_plain;
                has_address = true;
                if is_plain && let Some(mark) = broken_extend(at..end) {
                    return Err(offsets((mark, mark + 2)));
                }
                at = if is_plain { end } else { at + 3 };
            }
            b'<' | b'-'
                if depth > 0
                    && page_comments.iter().any(|mark| starts_with(at, mark))
                    && after_blanks(source, statement, variant) == at =>
            {
                return Err(offsets((at, at + 3)));
            }
            b'.' if slashes(at) => return Err(offsets((at, at + 3))),
            b'.' if !scss && lone_hyphen(at + 1) => {
                if !(in_value || less && has_call) || (less && reads_as_selector && arguments == 0)
                {
                    return Err(offsets((at, at + 2)));
                }
                if less {
                    hyphens.push(at + 1);
                } else {
                    in_plain_value.extend([at, at + 1]);
                }
                if in_value && (!less || arguments == 0) {
                    candidate = candidate.or(Some(at));
                }
                at += 2;
            }

            b'@' if source.get(at + 1) == Some(&b'{') => {
                has_call = true;
                let end = at + 2 + name_length(&source[at + 2..]);
                at = if source.get(end) == Some(&b'}') { end + 1 } else { at + 1 };
            }
            b'@' => {
                has_call = true;
                if let Some(mark) = broken_extend(at..at + 1) {
                    return Err(offsets((mark, mark + 2)));
                }
                let name = name_length(&source[at + 1..]);
                let end = at + 1 + name;
                if in_query && name > 0 && source.get(end) == Some(&b'(') {
                    return Err(offsets((at, end)));
                }
                in_query |= less && is_query_rule(&source[at..end]);
                at = end;
            }
            b'{' => {
                if let Some(at) = candidate {
                    return Err(offsets((at, at + 2)));
                }
                in_value = false;
                in_query = false;
                depth += 1;
                parens = 0;
                at += 1;
                (statement, has_call, has_address) = (at, false, false);
            }
            b';' if less && depth == 0 && candidate.is_some() => break,
            b';' if less && parens > 0 => at += 1,
            b';' | b'}' => {
                if byte == b'}' {
                    parens = 0;
                    depth = depth.saturating_sub(1);
                }
                candidate = None;
                hyphens.append(&mut in_plain_value);
                in_value = false;
                in_query = false;
                at += 1;
                (statement, has_call, has_address) = (at, false, false);
            }
            b':' => {
                at += 1;
                if !(in_value || less && parens > 0) {
                    in_value = true;
                    arguments = 0;
                    reads_as_selector = starts_selector(&source[at..]);
                }
            }
            b'(' => {
                has_call = true;
                let name = name_before(&source[..at]);
                if arguments > 0 || !takes_selectors(name) {
                    arguments += 1;
                }
                parens += 1;
                at += 1;
            }
            b')' => {
                arguments = arguments.saturating_sub(1);
                parens = parens.saturating_sub(1);
                at += 1;
            }
            _ => at += 1,
        }
    }
    match candidate {
        Some(at) if less => Err(offsets((at, at + 2))),
        _ => {
            hyphens.append(&mut in_plain_value);
            Ok(hyphens)
        }
    }
}

fn reads_address_as_call(statement: &[u8], has_call: bool, has_address: bool) -> bool {
    let statement = &statement[after_blanks(statement, 0, CssVariant::Less)..];
    let written = statement.strip_prefix(b"@").map_or(&[][..], |rest| {
        let length = name_length(rest);
        &statement[..=length]
    });
    let unescaped = written.contains(&b'\\').then(|| without_escapes(written));
    let name = unescaped.as_deref().unwrap_or(written);
    let is_query = |rule: &[u8]| name.eq_ignore_ascii_case(rule);
    is_query(b"@import") && has_address
        || is_query(b"@media")
        || is_query(b"@custom-media")
        || !has_call
}

fn ends_front_matter(source: &str) -> bool {
    source.starts_with("---")
        && memmem::find_iter(&source.as_bytes()[3..], "---").any(|at| {
            let before = &source.as_bytes()[..at + 3];
            before.ends_with(b"\n")
                || before.trim_ascii_end().ends_with(b";")
                || before.trim_ascii_end().ends_with(b",")
                || before.trim_ascii_end().ends_with(b"}")
                || before.ends_with(b"*/")
        })
}

fn is_query_rule(name: &[u8]) -> bool {
    let is_known = |name: &[u8]| QUERY_RULES.iter().any(|rule| name.eq_ignore_ascii_case(rule));
    name.contains(&b'\\') && is_known(&without_escapes(name)) || is_known(name)
}

fn without_escapes(name: &[u8]) -> Vec<u8> {
    let mut found = Vec::with_capacity(name.len());
    let mut rest = name;
    while let Some((&byte, after)) = rest.split_first() {
        let digits = after.iter().take(6).take_while(|byte| byte.is_ascii_hexdigit()).count();
        if byte != b'\\' || digits == 0 {
            found.extend((byte != b'\\').then_some(byte));
            rest = after;
            continue;
        }
        let code = after[..digits].iter().fold(0_u32, |code, &digit| {
            code * 16 + char::from(digit).to_digit(16).unwrap_or_default()
        });
        found.push(u8::try_from(code).unwrap_or(b'?'));
        rest = &after[digits..];
        rest = rest.strip_prefix(b" ").or_else(|| rest.strip_prefix(b"\n")).unwrap_or(rest);
    }
    found
}

fn offsets((start, end): (usize, usize)) -> (u32, u32) {
    (u32::try_from(start).unwrap_or_default(), u32::try_from(end).unwrap_or_default())
}

fn after_blanks(source: &[u8], mut at: usize, variant: CssVariant) -> usize {
    loop {
        let rest = &source[at..];
        let blanks = rest.iter().take_while(|byte| byte.is_ascii_whitespace()).count();
        let closes: &[u8] = match rest.get(blanks..blanks + 2) {
            Some(b"/*") => b"*/",
            Some(b"//") if variant != CssVariant::Css => b"\n",
            _ => return at + blanks,
        };
        let Some(end) = memmem::find(&rest[blanks + 2..], closes) else {
            return source.len();
        };
        at += blanks + 2 + end + closes.len();
    }
}

fn name_length(source: &[u8]) -> usize {
    let mut at = 0;
    while let Some(&byte) = source.get(at) {
        match byte {
            b'\\' => {
                let digits = source[at + 1..]
                    .iter()
                    .take(6)
                    .take_while(|byte| byte.is_ascii_hexdigit())
                    .count();
                at += 1 + digits.max(1);
                if digits > 0 && source.get(at).is_some_and(u8::is_ascii_whitespace) {
                    at += 1;
                }
            }
            _ if byte.is_ascii_alphanumeric() || b"-_".contains(&byte) || !byte.is_ascii() => {
                at += 1;
            }
            _ => break,
        }
    }
    at.min(source.len())
}

fn name_before(before: &[u8]) -> &[u8] {
    before.rsplit(|&byte| !byte.is_ascii_alphanumeric() && byte != b'-').next().unwrap_or_default()
}

fn to_diagnostic(error: &oxc_css_parser::error::Error) -> OxcDiagnostic {
    OxcDiagnostic::error(format!("Syntax error: {}", error.kind)).with_label(to_span(error.span))
}

pub fn to_span(span: oxc_css_parser::Span) -> Span {
    Span::new(span.start, span.end)
}

fn mask_container_queries<'a>(allocator: &'a Allocator, source: &'a str) -> &'a str {
    let mut masked = None;
    for rule in memmem::find_iter(source.as_bytes(), "@container") {
        let end = source[rule..].find('{').map_or(source.len(), |block| rule + block);
        let prelude = &source[rule..end];
        for (at, _) in prelude.match_indices('(') {
            let (name, query) = prelude.split_at(at);
            let general = match name.rsplit([' ', '\n', '(']).next() {
                Some("style") => is_range(&query[1..]),
                Some("scroll-state") => {
                    query[1..].split(':').next().is_some_and(|name| name.contains('('))
                }
                _ => false,
            };
            if general {
                masked
                    .get_or_insert_with(|| source.to_owned())
                    .replace_range(rule + at - 1..rule + at, "_");
            }
        }
    }
    masked.map_or(source, |masked| allocator.alloc_str(&masked))
}

fn is_range(query: &str) -> bool {
    let mut depth = 0u32;
    for c in query.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return false,
            ')' => depth -= 1,
            '<' | '>' | '=' => return true,
            _ => {}
        }
    }
    false
}

fn write_front_matter<'a>(fm: &FrontMatter<'a>, f: &mut CssFormatter<'_, 'a>) {
    oxc_formatter_core::write_front_matter(fm, &["yaml", "toml"], f);
}

/// Emits the stylesheet followed by any trailing comments, and the final newline.
struct FormatCssRoot<'b, 'a> {
    stylesheet: &'b Stylesheet<'a>,
    has_bom: bool,
    front_matter: Option<FrontMatter<'a>>,
}

/// Whether anything (statements or comments) follows the envelope,
/// deciding the front matter/body gap and the final newline.
fn has_content(stylesheet: &Stylesheet, f: &CssFormatter<'_, '_>) -> bool {
    !stylesheet.statements.is_empty() || f.context().comments().peek().is_some()
}

impl<'a> Format<'a, CssFormatContext<'a>> for FormatCssRoot<'_, 'a> {
    fn fmt(&self, f: &mut CssFormatter<'_, 'a>) {
        if self.has_bom {
            write!(f, text("\u{feff}"));
        }

        let has_content = has_content(self.stylesheet, f);
        if let Some(fm) = &self.front_matter {
            write_front_matter(fm, f);
            if has_content {
                // Always exactly one blank line between the block and the body
                // (regardless of the source gap; measured Prettier behavior).
                write!(f, empty_line());
            } else {
                write!(f, hard_line_break());
            }
        }

        print::write_stylesheet(self.stylesheet, f);

        // POSIX convention: every formatted file ends with a newline.
        if has_content {
            write!(f, hard_line_break());
        }
    }
}

/// Emits the stylesheet only; no BOM, no final newline
/// (front matter still prints for a `VirtualDocument`, whose complete-document envelope the host hands over;
/// the surrounding layout stays the host's, but a `style` attribute's, laid out here: the host only quotes it).
struct FormatCssEmbedded<'b, 'a> {
    stylesheet: &'b Stylesheet<'a>,
    front_matter: Option<FrontMatter<'a>>,
}

impl<'a> Format<'a, CssFormatContext<'a>> for FormatCssEmbedded<'_, 'a> {
    fn fmt(&self, f: &mut CssFormatter<'_, 'a>) {
        // A `style` attribute's declarations go on their own indented lines when they break
        if f.context().is_style_attribute() {
            if has_content(self.stylesheet, f) {
                let stylesheet =
                    print::format_with(|f| print::write_stylesheet(self.stylesheet, f));
                write!(f, soft_block_indent(&stylesheet));
            }
            return;
        }
        if let Some(fm) = &self.front_matter {
            let has_content = has_content(self.stylesheet, f);
            write_front_matter(fm, f);
            if has_content {
                write!(f, empty_line());
            }
        }

        print::write_stylesheet(self.stylesheet, f);
    }
}

fn lone_hyphen_in_extend(
    source: &[u8],
    start: usize,
    lone_hyphen: impl Fn(usize) -> bool,
) -> Option<usize> {
    let mut at = start;
    let mut open = 0_usize;
    while let Some(&byte) = source.get(at) {
        let rest = &source[at..];
        at += match byte {
            b'#' if rest.starts_with(b"#{") => {
                open += 1;
                2
            }
            b'}' if open > 0 => {
                open -= 1;
                1
            }
            b';' | b'{' | b'}' => return None,
            b'/' if rest.starts_with(b"/*") => {
                memmem::find(&rest[2..], b"*/").map_or(2, |end| end + 4)
            }
            b'/' if rest.starts_with(b"//") => memchr::memchr(b'\n', rest).unwrap_or(rest.len()),
            b'!' if lone_hyphen(at + 1) => return Some(at),
            _ => 1,
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARTS: [&str; 26] = [
        "url(", "url(", "domain(", "f(", ")", ")", ")", "[", "]", "{", "}", "\"", "'", "`", "#{",
        "\\", "/*", "*/", "//", "\n", " ", ";", "--a:", "a", "$a", "é",
    ];

    #[test]
    fn a_call_in_a_call_is_told_as_when_it_is_read_alone() {
        let mut seed = 1_u64;
        let mut next = |most: usize| {
            seed = seed.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
            usize::try_from(seed >> 33).unwrap() % most
        };
        let (mut remembered, mut read) = (0, 0);
        for _ in 0..60_000 {
            let source: String = (0..4 + next(24)).map(|_| PARTS[next(PARTS.len())]).collect();
            for variant in [CssVariant::Css, CssVariant::Scss, CssVariant::Less] {
                let mut calls = ClosedCalls::default();
                for (start, _) in source.match_indices("url(") {
                    for (end, _) in source[start..].match_indices(')') {
                        let call = start..start + end + 1;
                        let wanted = unclosed(&source[call.clone()], variant);
                        assert_eq!(
                            calls.unclosed(&source, call.clone(), variant),
                            wanted,
                            "{source:?}"
                        );
                        remembered += usize::from(wanted.is_none() && calls.closes(&source, &call));
                        read += 1;
                    }
                }
            }
        }
        assert!(remembered > read / 10, "{remembered} of {read}");
    }
}
