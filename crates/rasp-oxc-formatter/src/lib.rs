// NOTE: `inline_always`: Intentional on `FormatWith::fmt` / `FormatOnce::fmt` hot-path dispatch
#![allow(clippy::inline_always)]

mod ambient;
mod ast_nodes;
#[cfg(feature = "detect_code_removal")]
mod detect_code_removal;
mod embed_context;
mod formatter;
mod ir_transform;
mod nesting;
mod options;
mod parentheses;
mod print;
mod source_text;
mod statements;
mod unread;
mod utils;

use oxc_allocator::{Allocator, ArenaVec};
use oxc_ast::ast::*;
use oxc_diagnostics::{LabeledSpan, OxcDiagnostic};
use oxc_formatter_core::{
    Document, EmbeddedError, EmbeddedIr, FormatContext as _, FormatElement, FormatOptions as _,
    FormatSession, Formatted, InputKind, Preformatted, Printed,
};
use oxc_parser::{ParseOptions, ParserReturn};

// Internal only AST-wrapping IR primitives.
// External call-sites use the `Source`-in `format` and `format_with_session`,
// the text-in `format_to_ir`, or the special-purpose AST-in `format_program`.
pub(crate) use crate::ast_nodes::{AstNode, AstNodes};
pub use crate::embed_context::{
    CssInJsTemplate, ExpressionLayout, ExpressionRoot, HtmlInJsTemplate, JsEmbeddedIn, JsRoot,
    JsxMarkup, MarkdownInJsTemplate, ProgramLayout, ProgramSemicolons,
};
// `JsFormatContext` is public solely as the type parameter of the returned `Formatted`;
// its methods are not part of the public contract.
pub use crate::formatter::JsFormatContext;
pub use crate::ir_transform::options::*;
pub use crate::options::*;
pub use crate::statements::StatementCheck;
#[cfg(feature = "detect_code_removal")]
pub use detect_code_removal::detect_code_removal;
// Types in the public API, re-exported so that callers do not need to depend on their crates
pub use oxc_parser::Source;
pub use oxc_span::SourceType;
// Re-export the language-agnostic formatting macros from `oxc_formatter_core` so existing
// `crate::write!` / `crate::format_args!` / `crate::best_fitting!`
// call-sites in `oxc_formatter` continue to work without changes.
pub(crate) use oxc_formatter_core::{best_fitting, format_args, write};
// Internal-only re-exports so crate-local `use crate::Format;` continues to work
// without leaking these IR primitives in the public API.
pub(crate) use oxc_formatter_core::Format;

use self::formatter::prelude::tag::Label;

/// Return value of [`format()`] and [`format_with_session()`].
///
/// Not a plain `Result` like the other formatters return,
/// because these consume the [`Source`] instead of borrowing the source text.
pub struct FormatReturn<'a> {
    /// The source text.
    /// Parsing consumes the [`Source`], so this is how the caller gets it back,
    /// e.g. to render the error against, or to compare with the formatted code.
    ///
    /// Empty if the source could not be parsed at all (not valid UTF-8, or too long).
    pub source_text: &'a str,
    /// The formatted program, or the first parse error.
    /// For now, any parse diagnostic is an error, even when the parser could recover.
    pub result: Result<Formatted<'a, JsFormatContext<'a>>, OxcDiagnostic>,
}

/// Format an entire JS/TS program from a [`Source`], `Source`-in entry point.
///
/// `source` is parsed in place, without copying the source text.
/// Its [`SourceType`] is the source type to parse as, with JSX enabled for JavaScript source types
/// (see [`parse_for_format`]).
///
/// The source text is returned along with the formatted program, or the error.
/// See [`FormatReturn`].
pub fn format(source: Source<'_>, options: JsFormatOptions) -> FormatReturn<'_> {
    // Compatibility wrapper: a service-less `PhysicalFile` session,
    // so embedded languages stay as-is.
    // Hosts that install services (oxfmt) use [`format_with_session`].
    let session = FormatSession::new(source.allocator(), InputKind::PhysicalFile);
    format_with_session(&session, source, options)
}

/// Like [`format()`], but on a caller-supplied [`FormatSession`] -
/// the root whose session carries the host's `SessionServices`
/// (embedded dispatch, string embedding, Tailwind sorting).
pub fn format_with_session<'a>(
    session: &FormatSession<'a>,
    source: Source<'a>,
    options: JsFormatOptions,
) -> FormatReturn<'a> {
    let (source_text, program) = parse(source);
    let result = program.and_then(|program| {
        without_lost_comments(format_program_with_session(session, program, options))
    });
    FormatReturn { source_text, result }
}

/// `formatted`, unless one of the comments did not print, or printed twice, or the source has a syntax error that the parser missed.
///
/// # Errors
/// Names the first such place. The caller must not use the output then.
pub fn without_lost_comments<'a>(
    formatted: Formatted<'a, JsFormatContext<'a>>,
) -> Result<Formatted<'a, JsFormatContext<'a>>, OxcDiagnostic> {
    if let Some(error) = formatted.context().syntax_error() {
        return Err(error);
    }
    match formatted.context().comments().first_lost() {
        Some(comment) => {
            Err(OxcDiagnostic::error("The file stays as it is, or it would lose the comment")
                .with_label(comment))
        }
        None => Ok(formatted),
    }
}

/// Parse `source_text` and build the IR for embedding into another formatter's document
/// (dispatcher path, e.g. a `js` code fence in Markdown, an `onclick` value, Vue's `{{ }}` and directive values).
///
/// Unlike [`format_with_session`], this:
/// - allocates from the session's shared arena and `GroupId` space, so the IR lives as long as the parent's document
/// - leaves the Tailwind classes unsorted (the parent sorts them in its own batch)
/// - emits neither a BOM nor the trailing newline
///
/// `source_text` is the part of the host's document as written; it is wrapped here to parse as `root` says.
/// An expression's may end in the host's own text ([`ExpressionRoot::host_suffix`]), split off first and printed after the root.
/// `embedded_in` is what the host does with the code, for the rules that keep what it reads of it.
/// `preformatted` is the host's syntax the code masks, and the IR of its markup, formatted first, each for the JSX element or attribute starting at its offset
/// (Astro's `{a && <b>…</b>}` as `{a && <x/>}`); `None` for a host with none (see `print/embedded/host_markup.rs`).
///
/// # Errors
/// [`EmbeddedError::Syntax`]: the first parse error.
/// [`EmbeddedError::Unformattable`]: the code is not the one `root` names,
/// a comment would not print (`v-slot="/* c */"` has no params to attach it to), the host's text is not one line at its end or a line comment ends the code before it,
/// or, for a host that inlines the code ([`JsEmbeddedIn::inlines_code`]), it ends in a line comment without a line break after it
/// or is a top-level sequence in no parens, or a part of `preformatted` would be lost (neither written nor printed as written), or a node printed as written would print masked.
pub fn format_to_ir<'a>(
    session: &FormatSession<'a>,
    source_text: &str,
    source_type: SourceType,
    mut options: JsFormatOptions,
    root: JsRoot,
    embedded_in: JsEmbeddedIn,
    preformatted: Option<Preformatted<'a>>,
) -> Result<EmbeddedIr<'a>, EmbeddedError> {
    let allocator = session.allocator();

    // The code, and the host's text it ends in, if any
    let code_text = source_text;
    let (source_text, host_suffix) = print::split_host_suffix(source_text, root)?;
    let host_suffix: &str = allocator.alloc_str(host_suffix);

    // Fast path: a name, about half of a Vue template's values, prints as written with no parse (`FormatName`)
    if let Some(content) = print::FormatName::new(allocator, source_text, root, host_suffix) {
        let js_context = JsFormatContext::new(content.name, source_type, &[], options);
        let (ir, _) = formatter::build_ir(
            js_context,
            session,
            oxc_formatter_core::Arguments::new(&[oxc_formatter_core::Argument::new(&content)]),
        );
        return Ok(EmbeddedIr { ir });
    }

    let (prefix, suffix) = print::root_wrapper(root);
    let wrapped = Source::from_strs([prefix, source_text, suffix], source_type, allocator);
    // Its labels moved into `source_text`, clamped to it (`(a +⏎)` fails at the wrapper's `)`)
    let program = parse(wrapped).1.map_err(|mut err| {
        move_labels_into(&mut err, prefix, source_text);
        EmbeddedError::Syntax(err)
    })?;
    let needs_own_lines = print::check_root(
        program,
        prefix.len()..prefix.len() + source_text.len(),
        root,
        embedded_in,
    )?;

    // A template language's host rejects a trailing comma in a call's arguments and an arrow's params (Angular's `f(a,)`, see `JsEmbeddedIn::template_expressions_only`):
    // `es5` prints them but there
    if embedded_in.template_expressions_only && options.trailing_commas == TrailingCommas::All {
        options.trailing_commas = TrailingCommas::Es5;
    }
    let mut js_context =
        JsFormatContext::new(program.source_text, program.source_type, &program.comments, options);
    js_context.set_embedded_in(embedded_in);
    if let Some(preformatted) = preformatted {
        // Its offsets are the code's: the program's less the wrapper's start
        let shift = u32::try_from(prefix.len()).unwrap_or(0);
        js_context.set_host_text(formatter::HostText::new(preformatted, shift));
    }

    let node = AstNode::new(program, AstNodes::Dummy());
    let content = print::FormatRoot { program: &node, root, needs_own_lines, suffix: host_suffix };
    let (ir, js_context) = formatter::build_ir(
        js_context,
        session,
        oxc_formatter_core::Arguments::new(&[oxc_formatter_core::Argument::new(&content)]),
    );

    let may_end_early = source_text.contains("${")
        && matches!(root, JsRoot::Expression(root) if root.ends_at_double_brace);
    let may_take_in = embedded_in.joins_last_line && !needs_own_lines && source_text.contains("//");
    if may_end_early || may_take_in {
        let printed = print_copy(&ir, js_context.options(), allocator)?;
        if may_end_early && printed.contains("}}") {
            return Err(
                OxcDiagnostic::error("The host would end the code at its first `}}`").into()
            );
        }
        let last = printed.trim_end();
        let is_last = |comment: &&Comment| {
            comment.is_line()
                && last.ends_with(comment.span.source_text(program.source_text).trim_end())
        };
        if may_take_in && program.comments.iter().any(|comment| is_last(&comment)) {
            return Err(OxcDiagnostic::error("A line comment would take in the host's text").into());
        }
    }

    if let Some(comment) = js_context.comments().comment_that_can_split_code() {
        if js_context.host_text().is_some()
            || embedded_in.jsx_markup.is_some_and(|markup| markup.in_markdown)
        {
            // The printed markup is the host's and need not parse: the code with its mask tells the same
            let masked = format_to_ir(
                session,
                code_text,
                source_type,
                js_context.options().clone(),
                root,
                // The host's children element prints its tags here, without which the copy would not parse
                JsEmbeddedIn { jsx_markup: None, ..embedded_in },
                None,
            );
            if let Err(EmbeddedError::Unformattable(error)) = masked
                && StatementCheck::is_refusal(&error)
            {
                return Err(error.into());
            }
        } else {
            let printed = print_copy(&ir, js_context.options(), allocator)?;
            let printed = printed.strip_suffix(host_suffix).unwrap_or(&printed);
            let code = format!("{prefix}{source_text}{suffix}");
            let prefix_len = u32::try_from(prefix.len()).unwrap_or(0);
            let comment = Span::new(
                comment.start.saturating_sub(prefix_len),
                comment.end.saturating_sub(prefix_len),
            );
            let (prefix, suffix) = print::printed_root_wrapper(root, printed);
            StatementCheck::of_embedded(comment, &code, source_type)
                .check(&format!("{prefix}{printed}{suffix}"))?;
        }
    }
    if let Some(mut error) = js_context.syntax_error() {
        move_labels_into(&mut error, prefix, source_text);
        return Err(EmbeddedError::Syntax(error));
    }
    // Losing a comment is worse than leaving the code as written
    if js_context.comments().first_lost().is_some() {
        return Err(OxcDiagnostic::error("Some comments in the code were not printed").into());
    }
    if js_context.host_text().is_some_and(formatter::HostText::lost) {
        return Err(OxcDiagnostic::error("The host's markup would be lost, or print masked").into());
    }
    Ok(EmbeddedIr { ir })
}

/// Moves the labels of an error in the wrapped code into `source_text`, clamped to it.
fn move_labels_into(error: &mut OxcDiagnostic, prefix: &str, source_text: &str) {
    let prefix_len = u32::try_from(prefix.len()).unwrap_or(0);
    let len = u32::try_from(source_text.len()).unwrap_or(u32::MAX);
    let clamp = |offset: u32| offset.saturating_sub(prefix_len).min(len);
    for label in &mut error.labels {
        let span = label.span();
        let span = Span::new(clamp(span.start), clamp(span.end));
        let text = label.label().map(str::to_string);
        *label = if label.primary() {
            LabeledSpan::new_primary_with_span(text, span)
        } else {
            LabeledSpan::new_with_span(text, span)
        };
    }
}

fn print_copy<'a>(
    ir: &[FormatElement<'a>],
    options: &JsFormatOptions,
    allocator: &'a Allocator,
) -> Result<String, OxcDiagnostic> {
    let elements = ArenaVec::from_iter_in(ir.iter().cloned(), &allocator);
    Document::new(elements, Vec::new())
        .print(0, options.as_print_options())
        .map(Printed::into_code)
        .map_err(|error| OxcDiagnostic::error(format!("failed to print: {error}")))
}

/// Format an already-parsed program, special-purpose AST-in entry point.
///
/// Most callers want [`format()`] (`Source`-in).
/// This skips parsing and is meant for cases that already hold a `Program`.
/// e.g. perf/allocation measurement that isolates formatting from parsing, or error-tolerant harnesses.
///
/// The `program` MUST be parsed via [`parse_for_format`] (formatter parse options + JSX enabling),
/// the formatter may panic on the wrong parse options.
/// No parse happens here, so there is no error to return.
pub fn format_program<'a>(
    allocator: &'a Allocator,
    program: &'a Program<'a>,
    options: JsFormatOptions,
) -> Formatted<'a, JsFormatContext<'a>> {
    format_program_with_session(
        &FormatSession::new(allocator, InputKind::PhysicalFile),
        program,
        options,
    )
}

/// Shared AST-in funnel for [`format_with_session`] / [`format_program`].
fn format_program_with_session<'a>(
    session: &FormatSession<'a>,
    program: &'a Program<'a>,
    options: JsFormatOptions,
) -> Formatted<'a, JsFormatContext<'a>> {
    let node = AstNode::new(program, AstNodes::Dummy());
    // The only site that invokes the IR `formatter::format`
    let source_type = if options.flow_types { SourceType::jsx() } else { program.source_type };
    let context =
        JsFormatContext::new(program.source_text, source_type, &program.comments, options);
    formatter::format(
        context,
        session,
        oxc_formatter_core::Arguments::new(&[oxc_formatter_core::Argument::new(&node)]),
    )
}

/// Parse `source` the way the formatter requires, for AST-in callers of [`format_program`].
///
/// Applies the formatter's parse options and JSX enabling, exactly as [`format()`] does internally,
/// so a program fed to [`format_program`] matches the [`format()`] path.
/// Use this when you need to control parse-error handling
/// or isolate parsing from formatting (perf/allocation measurement, error-tolerant harnesses).
/// Inspect the returned `ParserReturn` (`errors` / `fatal_error`) and pass `&ret.program` to [`format_program`].
pub fn parse_for_format(mut source: Source<'_>) -> ParserReturn<'_> {
    // Always enable JSX for JavaScript source types (no syntax conflict)
    let source_type = source.source_type();
    if source_type.is_javascript() {
        source.set_source_type(source_type.with_jsx(true));
    }

    let options = ParseOptions {
        parse_regular_expression: false, // the formatter doesn't need regexes parsed
        allow_return_outside_function: true, // accept all syntax the formatter may be handed
        allow_v8_intrinsics: true,
        preserve_parens: false, // MUST be false: the formatter panics otherwise
        // The formatter does not use `Ident` hashes, but `detect_code_removal` runs semantic
        // analysis on this AST, and semantic requires hashed `Ident`s.
        enable_ident_hashes: cfg!(feature = "detect_code_removal"),
    };
    source.parse_with_options(options)
}

/// Parse `source` and promote the `Program` to the arena lifetime.
///
/// Returns the source text, and the `Program` or the first parse error.
/// The source text is returned in both cases, because parsing consumes the `Source`.
fn parse(mut source: Source<'_>) -> (&str, Result<&Program<'_>, OxcDiagnostic>) {
    let allocator = source.allocator();
    let source_type = source.source_type();
    let module_first = source_type.is_unambiguous()
        && source
            .as_str()
            .is_ok_and(|text| memchr::memmem::find(text.as_bytes(), b"await").is_some());
    if module_first {
        source.set_source_type(source_type.with_module(true));
    }
    let mut ret = parse_for_format(source);
    if module_first && !ret.diagnostics.is_empty() {
        ret = parse_for_format(Source::from_str(ret.program.source_text, source_type, allocator));
    }
    let source_text = ret.program.source_text;
    let accepted = ret.diagnostics.is_empty()
        || (!ret.fatal_error && ambient::prettier_formats(&ret.program, &ret.diagnostics));
    let program = match ret.diagnostics.into_iter().next() {
        Some(err) if !accepted => Err(err),
        _ if let Some(reason) = nesting::too_deep(&ret.program) => {
            Err(OxcDiagnostic::error(reason))
        }
        _ if let Some(reason) = unread::lost_word(&ret.program) => {
            Err(OxcDiagnostic::error(reason))
        }
        _ => Ok(&*allocator.alloc(ret.program)),
    };
    (source_text, program)
}

// ---

#[derive(Copy, Clone, Debug)]
pub(crate) enum JsLabels {
    MemberChain,
    /// For `ir_transform/sort_imports`
    ImportDeclaration,
    /// For `ir_transform/sort_imports`
    /// Wraps a single emitted comment so the transform can identify it without
    /// inspecting element shape (which varies by comment kind / `jsdoc` formatting).
    /// Also suppresses internal line breaks for multi-line block comments.
    Comment,
}

impl Label for JsLabels {
    fn id(&self) -> u32 {
        *self as u32
    }

    fn debug_name(&self) -> &'static str {
        match self {
            Self::MemberChain => "MemberChain",
            Self::ImportDeclaration => "ImportDeclaration",
            Self::Comment => "Comment",
        }
    }
}
