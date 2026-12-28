use oxc_allocator::{Allocator, ArenaVec};
use oxc_diagnostics::OxcDiagnostic;
use oxc_formatter_core::{
    Document, EmbeddedIr, Format, FormatContext, FormatOptions, FormatSession, FormatState,
    Formatted, Formatter, InputKind,
    builders::{empty_line, hard_line_break, indent, text},
    spec::{FrontMatter, blank_front_matter, parse_page_front_matter, split_bom},
    write, write_front_matter,
};
use oxc_htmlish_parser::{
    Dialect, Parser, ParserOptions, Span,
    ast::{Content, Node, NodeId, NodeKind, Root},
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
    let Some((message, place)) = parsed.doubt else {
        return Ok(Formatted::new(ir, context));
    };
    let printer_options = context.options().as_print_options();
    let printed = ir
        .print(source_text.len(), printer_options)
        .map_err(|error| OxcDiagnostic::error(format!("failed to print: {error}")))?
        .into_code();
    if is_kept(&parsed, &printed, ParserOptions::default()) {
        return Ok(Formatted::printed(printed, context));
    }
    let mut err = syntax_error(message, place);
    let stripped = split_bom(source_text).1;
    oxc_formatter_core::restore_crlf_labels(&mut err.labels, stripped);
    oxc_formatter_core::rebase_labels(&mut err.labels, source_text, stripped);
    Err(err)
}

/// [`parse_for_format`] output: the AST, plus the envelope [`format()`] prints around it.
pub struct ParsedHtmlish<'a> {
    pub root: &'a Root<'a>,
    /// The source every span indexes into, `\r` normalized away and the front matter blanked.
    pub source: &'a str,
    /// The leading `---` / `+++` block (it is not markup), sliced from the unblanked source.
    pub front_matter: Option<FrontMatter<'a>>,
    has_bom: bool,
    dialect: Dialect,
    doubt: Option<(&'static str, Span)>,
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
    let mut context = state.into_context();
    if let Some(mut err) = context.take_syntax_error() {
        oxc_formatter_core::restore_crlf_labels(&mut err.labels, source_text);
        return Err(err);
    }
    if let Some((message, place)) = parsed.doubt {
        let printed =
            Document::new(ArenaVec::from_iter_in(ir.iter().cloned(), &allocator), Vec::new())
                .print(source_text.len(), context.options().as_print_options());
        if !printed.is_ok_and(|printed| is_kept(&parsed, printed.as_code(), parser_options)) {
            return Err(syntax_error(message, place));
        }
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
    /// The names Prettier knows print lowercase, as in a `.html` file (html-in-js).
    pub names_ignore_case: bool,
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
    if let Some((message, tag)) = broken_tag(&root, source) {
        let mut err = syntax_error(message, tag);
        oxc_formatter_core::restore_crlf_labels(&mut err.labels, source_text);
        return Err(err);
    }
    let doubt = if dialect == Dialect::Astro {
        odd_bracket(&root, source).or_else(|| loose_fence(&root, source))
    } else {
        None
    };
    let has_iframe =
        |node: &Node<'_>| matches!(&node.kind, NodeKind::Element(el) if el.key == "iframe");
    let doubt = doubt.or_else(|| {
        if !root.nodes.iter().any(has_iframe) {
            return None;
        }
        let (_, tag) = tags_with_an_iframe_end(&root, source, dialect).next()?;
        Some(("an end tag in the text of an iframe", tag))
    });
    Ok(ParsedHtmlish { root: allocator.alloc(root), source, front_matter, has_bom, dialect, doubt })
}

fn syntax_error(message: &str, place: Span) -> OxcDiagnostic {
    OxcDiagnostic::error(format!("Syntax error: {message}"))
        .with_label(oxc_span::Span::new(place.start, place.end))
}

fn odd_bracket(root: &Root<'_>, source: &str) -> Option<(&'static str, Span)> {
    root.nodes.iter().find_map(|node| match &node.kind {
        NodeKind::Element(el) => {
            let tag = el.start_tag.slice(source).strip_prefix('<')?;
            tag.starts_with(|c: char| c == '/' || is_wide_space(c))
                .then_some(("a space or a comment before the name of a tag", el.start_tag))
        }
        NodeKind::EndTag(_) => {
            let is_commented = node.span.slice(source).starts_with("</*");
            is_commented.then_some(("a comment before the name of an end tag", node.span))
        }
        NodeKind::Text(_) => {
            let text = &source.as_bytes()[node.span.start as usize..node.span.end as usize];
            let at = memchr::memchr(b'<', text)?;
            let start = node.span.start + u32::try_from(at).unwrap_or(0);
            (!is_raw(root, node.parent))
                .then_some(("a `<` that opens no tag", Span::new(start, start + 1)))
        }
        NodeKind::AstroFrontmatter(_) => {
            let at = memchr::memmem::find(node.span.slice(source).as_bytes(), b"-->")?;
            let start = node.span.start + u32::try_from(at).unwrap_or(0);
            Some(("a `-->` in front matter", Span::new(start, start + 3)))
        }
        _ => None,
    })
}

fn is_raw(root: &Root<'_>, parent: Option<NodeId>) -> bool {
    parent.is_some_and(
        |parent| matches!(&root[parent].kind, NodeKind::Element(el) if el.content == Content::Raw),
    )
}

fn loose_fence(root: &Root<'_>, source: &str) -> Option<(&'static str, Span)> {
    let is_fenced = |node: &Node<'_>| matches!(node.kind, NodeKind::AstroFrontmatter(_));
    if root.nodes.iter().any(is_fenced) {
        return None;
    }
    let fence = memchr::memmem::Finder::new("---");
    root.nodes.iter().filter(|node| matches!(node.kind, NodeKind::Text(_))).find_map(|node| {
        let at = fence.find(node.span.slice(source).as_bytes())?;
        let start = node.span.start + u32::try_from(at).unwrap_or(0);
        Some(("front matter that does not end", Span::new(start, start + 3)))
    })
}

pub fn is_wide_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

#[derive(PartialEq, Eq)]
enum Part<'s> {
    Tag(usize, &'s str, &'s str),
    End(&'s str),
    Text(String),
    Comment,
    LooseTag(&'s str),
    Code,
    FrontMatter,
    Iframe(String),
}

fn loose_tag_end(source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let mut at = start;
    while let Some(&byte) = bytes.get(at) {
        let rest = &bytes[at + 1..];
        at += 1 + match byte {
            b'/' if rest.starts_with(b"*") => {
                let end = rest.get(1..).and_then(|rest| memchr::memmem::find(rest, b"*/"));
                end.map_or(rest.len(), |end| end + 3)
            }
            b'"' | b'\'' => memchr::memchr(byte, rest).map_or(rest.len(), |end| end + 1),
            b'>' => return at + 1,
            _ => 0,
        };
    }
    source.len()
}

fn is_kept(parsed: &ParsedHtmlish<'_>, printed: &str, options: ParserOptions) -> bool {
    let allocator = Allocator::default();
    let (has_bom, printed) = split_bom(printed);
    parse_root(&allocator, printed, has_bom, parsed.dialect, options)
        .is_ok_and(|after| kept_parts(&after) == kept_parts(parsed))
}

fn kept_parts<'s>(parsed: &'s ParsedHtmlish<'_>) -> Vec<Part<'s>> {
    let (root, source) = (parsed.root, parsed.source);
    let mut depths = vec![0; root.nodes.len()];
    let mut parts = Vec::with_capacity(root.nodes.len());
    if parsed.front_matter.is_some() {
        parts.push(Part::FrontMatter);
    }
    let mut tag_end = 0;
    for (id, node) in root.nodes.iter().enumerate() {
        let around = node.parent.map_or(0, |parent| depths[parent.index()]);
        depths[id] = around + usize::from(matches!(node.kind, NodeKind::Element(_)));
        let text = node.span.slice(source);
        match &node.kind {
            NodeKind::Element(el) => {
                let comment = text.starts_with("</*").then(|| text.split("*/").next());
                parts.push(Part::Tag(around, el.key, comment.flatten().unwrap_or("")));
            }
            NodeKind::EndTag(_) => parts.push(Part::End(text)),
            NodeKind::Comment(_) => parts.push(Part::Comment),
            NodeKind::AstroFrontmatter(_) => parts.push(Part::FrontMatter),
            NodeKind::AstroExpression(expression) => {
                let is_space = is_space_expression(expression.code.slice(source));
                let is_outside = node
                    .parent
                    .is_some_and(|parent| matches!(root[parent].kind, NodeKind::AstroChunk));
                match parts.last_mut() {
                    Some(Part::Text(last)) if is_space && is_outside && last.ends_with('<') => {
                        last.push(' ');
                    }
                    _ if is_space => {}
                    _ => parts.push(Part::Code),
                }
            }
            NodeKind::Text(_) if !is_raw(root, node.parent) => {
                let start = node.span.start as usize;
                for at in memchr::memmem::find_iter(text.as_bytes(), b"</*").map(|at| start + at) {
                    if at >= tag_end {
                        tag_end = loose_tag_end(source, at + 1);
                        parts.push(Part::LooseTag(&source[at..tag_end]));
                    }
                }
                let words = text.split(is_wide_space).filter(|word| !word.is_empty());
                if let Some(Part::Text(last)) = parts.last_mut() {
                    last.extend(words);
                } else {
                    let words: String = words.collect();
                    parts.extend((!words.is_empty()).then_some(Part::Text(words)));
                }
            }
            _ => {}
        }
    }
    for (from, tag) in tags_with_an_iframe_end(root, source, parsed.dialect) {
        let text = &source[from..tag.end as usize];
        parts.push(Part::Iframe(if text.contains("<!--") {
            text.to_owned()
        } else {
            text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
        }));
    }
    parts
}

fn tags_with_an_iframe_end(
    root: &Root<'_>,
    source: &str,
    dialect: Dialect,
) -> impl Iterator<Item = (usize, Span)> {
    let mut open: Option<(usize, usize)> = None;
    root.nodes.iter().filter_map(move |node| {
        let NodeKind::Element(el) = &node.kind else { return None };
        let (start, end) = (el.start_tag.start as usize, el.start_tag.end as usize);
        let ended = open.take_if(|&mut (_, close)| close < end);
        let is_closed = dialect != Dialect::Html && el.start_tag.slice(source).ends_with("/>");
        if open.is_none() && el.key == "iframe" && !is_closed {
            open = Some((end, iframe_end(source, end)));
        }
        ended.filter(|&(_, close)| start < close).map(|(from, _)| (from, el.start_tag))
    })
}

fn broken_tag(root: &Root<'_>, source: &str) -> Option<(&'static str, Span)> {
    let bytes = source.as_bytes();
    let has_two_slashes = |tag: Span| bytes.get(tag.start as usize + 2) == Some(&b'/');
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
        standalone || embedded_in.is_some_and(|e| e.names_ignore_case),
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
