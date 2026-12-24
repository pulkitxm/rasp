use oxc_allocator::Allocator;
use oxc_diagnostics::OxcDiagnostic;
use oxc_formatter_core::{
    Document, EmbeddedIr, Format, FormatSession, FormatState, Formatted, Formatter, InputKind,
    builders::{empty_line, hard_line_break, indent, text},
    spec::{FrontMatter, blank_front_matter, parse_page_front_matter, split_bom},
    write, write_front_matter,
};
use oxc_htmlish_parser::{
    Dialect, Parser, ParserOptions, Span,
    ast::{Content, NodeId, NodeKind, Root},
};

use crate::{
    context::HtmlishFormatContext,
    options::HtmlishFormatOptions,
    print::{self, HtmlishFormatter, format_with, is_space_expression},
    tree::Tree,
};

/// Parse `source_text` as `options.variant` and build its formatter IR.
///
/// # Errors
/// Returns an [`OxcDiagnostic`] when the parser reports broken structure.
pub fn format<'a>(
    allocator: &'a Allocator,
    source_text: &'a str,
    options: HtmlishFormatOptions,
) -> Result<Formatted<'a, HtmlishFormatContext<'a>>, OxcDiagnostic> {
    // A service-less session: front matter stays as-is.
    // Hosts that install services (oxfmt) use [`format_with_session`].
    format_with_session(
        &FormatSession::new(allocator, InputKind::PhysicalFile),
        source_text,
        options,
    )
}

/// Like [`format()`], but on a caller-supplied [`FormatSession`]:
/// the root whose session carries the host's `SessionServices` (front matter dispatch, Tailwind sorting).
///
/// # Errors
/// Same as [`format()`].
pub fn format_with_session<'a>(
    session: &FormatSession<'a>,
    source_text: &'a str,
    options: HtmlishFormatOptions,
) -> Result<Formatted<'a, HtmlishFormatContext<'a>>, OxcDiagnostic> {
    debug_assert!(
        session.input_kind() == InputKind::PhysicalFile,
        "format_with_session is the physical-root entry; embedded inputs go through format_to_ir"
    );
    let parsed = parse_for_format(session.allocator(), source_text, &options)?;

    let context = build_context(session.allocator(), &parsed, options, true, None);
    // A root `Document` owns a fresh Tailwind class scope
    let session = session.with_new_tailwind_scope();
    let mut state = FormatState::new_with_session(context, session.clone());
    // Pre-allocate: measured on 771 HTML files (markup_fmt, biome, deno, Prettier tests, large spec / wikipedia pages),
    // 0.75x source bytes plus a 1024-element floor avoids reallocation for 97.8% of the corpus.
    let capacity = (parsed.source.len() * 3 / 4).max(1024);
    let mut buffer = Formatter::with_capacity(capacity, &mut state);

    write!(&mut buffer, FormatHtmlishRoot { parsed: &parsed });

    let elements = buffer.into_vec();
    let mut context = state.into_context();
    if let Some(mut err) = context.take_syntax_error() {
        let stripped = split_bom(source_text).1;
        oxc_formatter_core::restore_crlf_labels(&mut err.labels, stripped);
        oxc_formatter_core::rebase_labels(&mut err.labels, source_text, stripped);
        return Err(err);
    }

    let ir = Document::new(elements, session.take_sorted_tailwind_classes());

    Ok(Formatted::new(ir, context))
}

/// [`parse_for_format`] output: the AST, plus the envelope [`format()`] prints around it.
pub struct ParsedHtmlish<'a> {
    pub root: &'a Root<'a>,
    /// The source every span indexes into, `\r` normalized away and the front matter blanked.
    pub source: &'a str,
    /// The leading `---` / `+++` block (it is not markup), sliced from the unblanked source.
    pub front_matter: Option<FrontMatter<'a>>,
    has_bom: bool,
}

/// Parse `source_text` the way the formatter does, for callers that inspect the AST
/// (e.g. a harness comparing what the source held against the formatted output).
///
/// [`format()`] goes through this too, so what a caller sees is exactly what gets formatted.
/// Owns the BOM split and `\r` normalization.
///
/// # Errors
/// Same as [`format()`].
pub fn parse_for_format<'a>(
    allocator: &'a Allocator,
    source_text: &'a str,
    options: &HtmlishFormatOptions,
) -> Result<ParsedHtmlish<'a>, OxcDiagnostic> {
    let (has_bom, stripped) = split_bom(source_text);
    parse_root(allocator, stripped, has_bom, options.variant.to_dialect(), ParserOptions::default())
        .map_err(|mut err| {
            oxc_formatter_core::rebase_labels(&mut err.labels, source_text, stripped);
            err
        })
}

/// Parse `source_text` and build the formatter IR for embedding into another
/// formatter's document (dispatcher path).
///
/// Unlike [`format()`], this:
/// - allocates from the session's shared arena and `GroupId` space, so the IR lives as long as the parent's document
/// - emits neither a BOM nor the trailing newline
///
/// # Errors
/// Same as [`format()`], and when a fragment starts with front matter.
pub fn format_to_ir<'a>(
    session: &FormatSession<'a>,
    source_text: &'a str,
    options: HtmlishFormatOptions,
    embedded_in: Option<HtmlishEmbeddedIn>,
) -> Result<EmbeddedIr<'a>, OxcDiagnostic> {
    let allocator = session.allocator();
    let template_placeholder = embedded_in.and_then(|e| e.placeholder).map(|(_, is)| is);
    let parser_options = ParserOptions { template_placeholder };
    // `FormatSession::dispatch` never hands a BOM-headed input to an embedded part
    let parsed =
        parse_root(allocator, source_text, false, options.variant.to_dialect(), parser_options)?;
    if parsed.front_matter.is_some() && !session.input_kind().owns_front_matter() {
        // A fragment never acquires file envelope semantics
        return Err(OxcDiagnostic::error(
            "Front matter in an HTML fragment; the part is preserved as-is",
        ));
    }

    let context = build_context(allocator, &parsed, options, false, embedded_in);
    let mut state = FormatState::new_with_session(context, session.clone());
    let mut buffer = Formatter::new(&mut state);

    write!(&mut buffer, FormatHtmlishEmbedded { parsed: &parsed });

    let ir = buffer.into_vec();
    if let Some(mut err) = state.into_context().take_syntax_error() {
        oxc_formatter_core::restore_crlf_labels(&mut err.labels, source_text);
        return Err(err);
    }
    Ok(EmbeddedIr { ir })
}

/// What the HTML is embedded in, for the print rules that depend on it.
///
/// The host translates the parent's request into this, or takes it as is from a `<script type="text/html">` body's parent, whose placeholders it keeps;
/// `None` is a part formatted on its own (e.g. a JSDoc code block).
/// Embedded HTML leaves `style`, `on*`, `class` and `allow` values as written, as Prettier does.
#[derive(Clone, Copy, Debug, Default)]
pub struct HtmlishEmbeddedIn {
    /// Indent the content when more than one node prints at the root
    /// (html-in-js, whose backticks hug the content).
    pub indent_multiple_roots: bool,
    /// The parent's placeholder for an expression (html-in-js's `${}`):
    /// a value that is one stays unquoted (`attr=${value}` passes a value, not a string),
    /// a value holding one is no class list to sort,
    /// and a tag named by one is a component (`<${Tag} />`, `<${Tag}>…</${Tag}>`).
    pub placeholder: Option<ParentPlaceholder>,
}

/// A placeholder's prefix, and the parent's test for a whole one.
pub type ParentPlaceholder = (&'static str, fn(&str) -> bool);

impl HtmlishEmbeddedIn {
    /// `value` is the parent's placeholder as a whole.
    pub(crate) fn is_placeholder(&self, value: &str) -> bool {
        self.placeholder.is_some_and(|(_, is_placeholder)| is_placeholder(value))
    }

    /// `value` holds the parent's placeholder.
    pub(crate) fn has_placeholder(&self, value: &str) -> bool {
        self.placeholder.is_some_and(|(prefix, _)| value.contains(prefix))
    }
}

/// Parse the source into the AST, bailing out on any diagnostic.
///
/// Entries own the BOM strip; this layer assumes BOM-free input (see [`split_bom`]).
fn parse_root<'a>(
    allocator: &'a Allocator,
    source_text: &'a str,
    has_bom: bool,
    dialect: Dialect,
    options: ParserOptions,
) -> Result<ParsedHtmlish<'a>, OxcDiagnostic> {
    // The printer slices verbatim text from the source, and the IR forbids `\r`.
    let unblanked = oxc_formatter_core::normalize_newlines_in(source_text, allocator);
    // Blanked byte for byte, so every span still indexes the same source.
    // Astro's frontmatter is the parser's (`NodeKind::AstroFrontmatter`): code, and not only at the start
    let front_matter =
        if dialect == Dialect::Astro { None } else { parse_page_front_matter(unblanked) };
    let source: &'a str = match &front_matter {
        Some(fm) => allocator.alloc_str(&blank_front_matter(unblanked, fm.raw.len())),
        None => unblanked,
    };
    let parse = |dialect| Parser::new(allocator, source, dialect).with_options(options).parse();
    let root = parse(dialect).or_else(|diagnostic| {
        if dialect == Dialect::Html {
            parse(Dialect::Xhtml).map_err(|_| diagnostic)
        } else {
            Err(diagnostic)
        }
    });
    let root = root.map_err(|diagnostic| {
        let mut err = OxcDiagnostic::error(format!("Syntax error: {diagnostic}"))
            .with_label(oxc_span::Span::new(diagnostic.span.start, diagnostic.span.end));
        oxc_formatter_core::restore_crlf_labels(&mut err.labels, source_text);
        err
    })?;
    let broken = broken_tag(&root, source).or_else(|| {
        if dialect != Dialect::Astro {
            return None;
        }
        if let Some(odd) = odd_bracket(&root, source) {
            return Some(odd);
        }
        let fence = open_fence(source)?;
        let code = root.nodes.iter().find_map(|node| match &node.kind {
            NodeKind::AstroFrontmatter(front_matter) => Some(front_matter.code.slice(source)),
            _ => None,
        });
        code.is_none().then_some(("front matter that does not end", fence))
    });
    if let Some((message, tag)) = broken {
        let mut err = OxcDiagnostic::error(format!("Syntax error: {message}"))
            .with_label(oxc_span::Span::new(tag.start, tag.end));
        oxc_formatter_core::restore_crlf_labels(&mut err.labels, source_text);
        return Err(err);
    }
    Ok(ParsedHtmlish { root: allocator.alloc(root), source, front_matter, has_bom })
}

fn odd_bracket(root: &Root<'_>, source: &str) -> Option<(&'static str, Span)> {
    const COMMENT: &str = "a comment before the name of an end tag";
    const APART: &str = "a space or a comment before the name of a tag that another one touches";
    let mut in_expression = vec![false; root.nodes.len()];
    let mut brackets = Brackets::new(source);
    root.nodes.iter().enumerate().find_map(|(id, node)| {
        let around = node.parent.is_some_and(|parent| in_expression[parent.index()]);
        in_expression[id] = around || matches!(node.kind, NodeKind::AstroChunk);
        if let NodeKind::EndTag(_) = &node.kind {
            let is_end = node.span.slice(source).strip_prefix("</");
            return is_end.filter(|rest| rest.starts_with(['*', '/'])).map(|_| (COMMENT, node.span));
        }
        if let NodeKind::Element(el) = &node.kind {
            let is_sibling = node.parent.is_some_and(|parent| {
                let chunk = &root[parent];
                matches!(chunk.kind, NodeKind::AstroChunk)
                    && chunk.first_child.is_some_and(|first| first.index() != id)
            });
            let name = source[el.start_tag.start as usize + 1..].chars().next();
            let is_apart = name.is_some_and(|c| c == '/' || is_wide_space(c));
            return (is_sibling && is_apart).then_some((APART, el.start_tag));
        }
        if !matches!(node.kind, NodeKind::Text(_)) {
            return None;
        }
        let is_raw = node.parent.is_some_and(
            |parent| matches!(&root[parent].kind, NodeKind::Element(el) if el.content == Content::Raw),
        );
        if is_raw {
            return None;
        }
        let (from, to) = (node.span.start as usize, node.span.end as usize);
        memchr::memchr_iter(b'<', &source.as_bytes()[from..to]).find_map(|at| {
            let at = from + at;
            let message = if brackets.is_slashed(at) {
                COMMENT
            } else if in_expression[id] && brackets.is_loose(at) {
                "a `<` that opens no tag"
            } else {
                return None;
            };
            let start = u32::try_from(at).unwrap_or(u32::MAX);
            Some((message, Span::new(start, start + 1)))
        })
    })
}

struct Brackets<'s> {
    source: &'s str,
    comment_end: Mark,
    line_end: Mark,
    brace: Mark,
}

struct Mark {
    text: &'static str,
    at: usize,
}

impl Mark {
    fn behind(&mut self, source: &str, from: usize) -> usize {
        if self.at < from {
            let found = memchr::memmem::find(&source.as_bytes()[from..], self.text.as_bytes());
            self.at = found.map_or(source.len(), |found| from + found);
        }
        self.at
    }
}

impl<'s> Brackets<'s> {
    fn new(source: &'s str) -> Self {
        let mark = |text| Mark { text, at: 0 };
        Self { source, comment_end: mark("*/"), line_end: mark("\n"), brace: mark("}") }
    }

    fn is_slashed(&self, at: usize) -> bool {
        self.source[at..].strip_prefix("</").is_some_and(|after| {
            after.starts_with(['*', '/']) || after.trim_start().starts_with("//")
        })
    }

    fn is_loose(&mut self, at: usize) -> bool {
        let before = self.source[..at].trim_end();
        let rest = &self.source[at + 1..];
        let next = rest.trim_start_matches(is_wide_space);
        if rest.starts_with('\u{feff}') || next.starts_with('}') {
            return true;
        }
        if next.starts_with('{') {
            let from = self.source.len() - next.len() + 1;
            let end = self.brace.behind(self.source, from);
            if is_space_expression(&self.source[from..end]) {
                return true;
            }
        }
        if !before.ends_with('>') {
            return false;
        }
        let is_apart = next.len() < rest.len();
        if is_apart && next.starts_with('/')
            || before.ends_with("-->") && (is_apart || next.starts_with(['<', '{']))
        {
            return true;
        }
        let from = at + 1;
        let name = self.behind_space(from);
        let after =
            self.source[name..].trim_start_matches(|c: char| c.is_alphanumeric() || c == '-');
        let end = self.source.len() - after.len();
        name > from && end > name && {
            let next = self.behind_space(end);
            self.source[next..].starts_with('<')
        }
    }

    fn behind_space(&mut self, mut at: usize) -> usize {
        loop {
            let rest = self.source[at..].trim_start_matches(is_wide_space);
            at = self.source.len() - rest.len();
            let end = if rest.starts_with("/*") {
                self.comment_end.behind(self.source, at + 2) + 2
            } else if rest.starts_with("//") {
                self.line_end.behind(self.source, at + 2) + 1
            } else {
                return at;
            };
            if end > self.source.len() {
                return at;
            }
            at = end;
        }
    }
}

pub fn is_wide_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

fn open_fence(source: &str) -> Option<Span> {
    let mut at = 0;
    let open = loop {
        let rest = &source[at..];
        let end = rest.find(['<', '{', '}']).unwrap_or(rest.len());
        if let Some(open) = rest[..end].find("---") {
            break at + open;
        }
        let code = rest[end..].strip_prefix('{')?;
        let length = code.find('}').filter(|&length| is_space_expression(&code[..length]))?;
        at += end + length + 2;
        if source[..at].trim_ascii_start().starts_with('{') {
            return None;
        }
    };
    memchr::memmem::find(&source.as_bytes()[open + 3..], b"---").map(|_| {
        let start = u32::try_from(open).unwrap_or(u32::MAX);
        Span::new(start, start + 3)
    })
}

fn broken_tag(root: &Root<'_>, source: &str) -> Option<(&'static str, Span)> {
    let bytes = source.as_bytes();
    let has_two_slashes = |tag: Span| bytes.get(tag.start as usize + 2) == Some(&b'/');
    let mut iframe = 0;
    root.nodes.iter().find_map(|node| match &node.kind {
        NodeKind::Element(el) => {
            let last = (el.start_tag.end as usize).checked_sub(1);
            if last.and_then(|at| bytes.get(at)) != Some(&b'>') {
                return Some(("unterminated start tag", el.start_tag));
            }
            if let Some(tag) = &el.end_tag
                && has_two_slashes(tag.span)
                && let Some(rest) = tag.span.slice(source).strip_prefix("<//")
                && rest.trim_ascii_start() != ">"
            {
                return Some(("unexpected end tag", tag.span));
            }
            if (el.start_tag.start as usize) < iframe && iframe < el.start_tag.end as usize {
                return Some(("an end tag in the text of an iframe", el.start_tag));
            }
            if el.key == "iframe" && iframe < el.start_tag.end as usize {
                iframe = iframe_end(source, el.start_tag.end as usize);
            }
            if !matches!(el.key, "script" | "style") {
                return None;
            }
            std::iter::successors(node.first_child, |&child| root[child].next).find_map(|child| {
                let child = &root[child];
                (matches!(child.kind, NodeKind::Text(_))
                    && ends_with_open_end_tag(child.span.slice(source), el.key))
                .then_some(("unterminated end tag", child.span))
            })
        }
        NodeKind::EndTag(_) if node.span.slice(source).starts_with("<//") => {
            Some(("unexpected end tag", node.span))
        }
        NodeKind::EndTag(_) if node.span.slice(source).starts_with("</*") => {
            Some(("a comment before the name of an end tag", node.span))
        }
        _ => None,
    })
}

fn iframe_end(source: &str, from: usize) -> usize {
    let bytes = &source.as_bytes()[from..];
    let found = memchr::memchr_iter(b'<', bytes).find(|&at| {
        bytes.get(at..at + 8).is_some_and(|name| name.eq_ignore_ascii_case(b"</iframe"))
    });
    found.map_or(source.len(), |at| from + at)
}

fn ends_with_open_end_tag(text: &str, name: &str) -> bool {
    let text = text.trim_ascii_end();
    text.len()
        .checked_sub(name.len() + 2)
        .and_then(|at| text.get(at..))
        .and_then(|end| end.strip_prefix("</"))
        .is_some_and(|end| end.eq_ignore_ascii_case(name))
        || name == "script" && text.contains("<!--") && {
            let start = text.len().saturating_sub("<script".len());
            text.get(start..).is_some_and(|end| end.eq_ignore_ascii_case("<script"))
        }
}

/// The context over the preprocess table [`Tree::build`] computes from the AST.
fn build_context<'a>(
    allocator: &'a Allocator,
    parsed: &ParsedHtmlish<'a>,
    options: HtmlishFormatOptions,
    standalone: bool,
    embedded_in: Option<HtmlishEmbeddedIn>,
) -> HtmlishFormatContext<'a> {
    let tree = allocator.alloc(Tree::build(
        allocator,
        parsed.root,
        parsed.source,
        options.whitespace_sensitivity,
        options.variant,
        standalone,
        options.astro_compress_html,
        options.sort_tailwindcss.as_ref().map(|tw| tw.attributes.as_slice()),
    ));
    HtmlishFormatContext::new(options, tree, embedded_in)
}

/// Emits the front matter and the nodes with the final newline.
struct FormatHtmlishRoot<'b, 'a> {
    parsed: &'b ParsedHtmlish<'a>,
}

impl<'a> Format<'a, HtmlishFormatContext<'a>> for FormatHtmlishRoot<'_, 'a> {
    fn fmt(&self, f: &mut HtmlishFormatter<'_, 'a>) {
        if self.parsed.has_bom {
            write!(f, text("\u{feff}"));
        }

        write_document(self.parsed, f);

        // Prettier prints an empty document as the empty string, not `\n`.
        let has_body = f.context().tree()[NodeId::DOCUMENT].first_child.is_some();
        if self.parsed.front_matter.is_some() || has_body {
            write!(f, hard_line_break());
        }
    }
}

/// Emits the front matter and the nodes only;
/// no BOM, no final newline (the parent document owns the surrounding layout).
struct FormatHtmlishEmbedded<'b, 'a> {
    parsed: &'b ParsedHtmlish<'a>,
}

impl<'a> Format<'a, HtmlishFormatContext<'a>> for FormatHtmlishEmbedded<'_, 'a> {
    fn fmt(&self, f: &mut HtmlishFormatter<'_, 'a>) {
        write_document(self.parsed, f);
    }
}

/// The front matter (a blank line after it when a body follows) and the nodes,
/// indented when the parent asks for it and more than one prints at the root.
fn write_document<'a>(parsed: &ParsedHtmlish<'a>, f: &mut HtmlishFormatter<'_, 'a>) {
    let document = &f.context().tree()[NodeId::DOCUMENT];
    let has_body = document.first_child.is_some();
    if let Some(fm) = &parsed.front_matter {
        write_front_matter(fm, &["yaml", "toml"], f);
        if has_body {
            write!(f, empty_line());
        }
    }
    if !has_body {
        return;
    }
    let indent_body = f.context().embedded_in().is_some_and(|e| e.indent_multiple_roots)
        && document.only_child().is_none();
    if indent_body {
        write!(f, indent(&format_with(print::write_root)));
    } else {
        print::write_root(f);
    }
}
