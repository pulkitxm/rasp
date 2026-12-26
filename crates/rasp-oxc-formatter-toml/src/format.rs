use oxc_allocator::Allocator;
use oxc_diagnostics::OxcDiagnostic;
use oxc_formatter_core::{
    Document, EmbeddedIr, FormatSession, FormatState, Formatted, Formatter, builders::text,
    spec::split_bom, write,
};
use oxc_span::Span;
use oxc_toml::{SyntaxElement, SyntaxKind, SyntaxNode};

use crate::{context::TomlFormatContext, options::TomlFormatOptions, print::write_root};

/// Parse `source_text` as TOML and build its formatter IR.
///
/// # Errors
/// Returns an [`OxcDiagnostic`] when the parse produces any error.
pub fn format<'a>(
    allocator: &'a Allocator,
    source_text: &'a str,
    options: TomlFormatOptions,
) -> Result<Formatted<'a, TomlFormatContext<'a>>, OxcDiagnostic> {
    let (has_bom, stripped) = split_bom(source_text);
    let root = parse_for_format(stripped).map_err(|mut err| {
        oxc_formatter_core::rebase_labels(&mut err.labels, source_text, stripped);
        err
    })?;

    let mut state = FormatState::new(TomlFormatContext::new(options, stripped), allocator);
    let mut buffer = Formatter::new(&mut state);
    if has_bom {
        write!(&mut buffer, text("\u{feff}"));
    }
    write_root(&root, true, &mut buffer);
    let elements = buffer.into_vec();

    Ok(Formatted::new(Document::new(elements, Vec::new()), state.into_context()))
}

/// Format `source_text` into IR for embedding into another formatter's document
/// (e.g. TOML front matter, Markdown code blocks).
///
/// Unlike [`format()`], this allocates from the session's shared arena and `GroupId` space,
/// and emits no trailing newline (the parent owns the surrounding layout).
///
/// # Errors
/// Returns an [`OxcDiagnostic`] when the parse produces any error.
pub fn format_to_ir<'a>(
    session: &FormatSession<'a>,
    source_text: &'a str,
    options: TomlFormatOptions,
) -> Result<EmbeddedIr<'a>, OxcDiagnostic> {
    let root = parse_for_format(source_text)?;

    let context = TomlFormatContext::new(options, source_text);
    let mut state = FormatState::new_with_session(context, session.clone());
    let mut buffer = Formatter::new(&mut state);
    write_root(&root, false, &mut buffer);

    Ok(EmbeddedIr { ir: buffer.into_vec() })
}

/// The message of `oxc_toml` for a number that starts with a zero, in a value and, wrongly, in a key like `0.1`.
const ZERO_PADDED: &str = "zero-padded numbers are not allowed";

/// `oxc_toml::parse()` is fault-tolerant, but the IR is built for valid TOML only,
/// so bail out on any parse error.
///
/// The parser rejects a dotted key whose first two parts are digits when it starts with a zero (`[0.1]`), which TOML allows.
/// Such a text is parsed again with a `1` in place of the zero:
/// the tree holds no text, only the places, and those stay the same.
/// After such a key in an inline table the parser takes the value for a key too, so the zeros of values come back at the end.
fn parse_for_format(source_text: &str) -> Result<SyntaxNode, OxcDiagnostic> {
    let root = parse_any_key(source_text)?;
    if source_text.contains('\r')
        && first_lone_return(source_text).is_some()
        && let Some(at) = lone_return(&root, source_text)
    {
        return Err(OxcDiagnostic::error(
            "Syntax error: a carriage return without a line feed in a string",
        )
        .with_label(Span::empty(at)));
    }
    Ok(root)
}

fn parse_any_key(source_text: &str) -> Result<SyntaxNode, OxcDiagnostic> {
    let parse = oxc_toml::parse(source_text);
    if parse.errors.is_empty() {
        return closed(parse.root);
    }
    let mut padded: Vec<u32> = Vec::new();
    let mut errors = parse.errors;
    let mut bytes = source_text.as_bytes().to_vec();
    loop {
        let before = padded.len();
        for error in &errors {
            let start = error.range.start;
            if error.message == ZERO_PADDED && bytes.get(start as usize) == Some(&b'0') {
                bytes[start as usize] = b'1';
                padded.push(start);
            }
        }
        if padded.len() == before {
            break;
        }
        let Ok(text) = std::str::from_utf8(&bytes) else { break };
        let parse = oxc_toml::parse(text);
        if !parse.errors.is_empty() {
            errors = parse.errors;
            continue;
        }
        let mut keys = Vec::new();
        collect_keys(&parse.root, &mut keys);
        padded.retain(|start| !is_in_key(&keys, *start));
        if padded.is_empty() {
            return closed(parse.root);
        }
        for start in padded {
            bytes[start as usize] = b'0';
        }
        let Ok(text) = std::str::from_utf8(&bytes) else { break };
        let parse = oxc_toml::parse(text);
        if !parse.errors.is_empty() {
            errors = parse.errors;
            break;
        }
        return closed(parse.root);
    }
    let error = &errors[0];
    Err(OxcDiagnostic::error(format!("Syntax error: {}", error.message))
        .with_label(Span::new(error.range.start, error.range.end)))
}

fn collect_keys(node: &SyntaxNode, keys: &mut Vec<Span>) {
    for child in node.children().iter().filter_map(SyntaxElement::as_node) {
        if child.kind() == SyntaxKind::KEY {
            keys.push(Span::new(child.span.start, child.span.end));
        } else {
            collect_keys(child, keys);
        }
    }
}

/// `keys` stand in source order.
fn is_in_key(keys: &[Span], offset: u32) -> bool {
    let after = keys.partition_point(|key| key.start <= offset);
    after > 0 && offset < keys[after - 1].end
}

/// The place of a carriage return without a line feed in a text over several lines, where TOML allows none.
/// It would become a line break and change the value.
fn lone_return(node: &SyntaxNode, source_text: &str) -> Option<u32> {
    node.children().iter().find_map(|child| {
        let token = match child {
            SyntaxElement::Node(node) => return lone_return(node, source_text),
            SyntaxElement::Token(token) => token,
        };
        if !matches!(
            token.kind(),
            SyntaxKind::MULTI_LINE_STRING | SyntaxKind::MULTI_LINE_STRING_LITERAL
        ) {
            return None;
        }
        let text = &source_text[token.span.start as usize..token.span.end as usize];
        let at = first_lone_return(text)?;
        u32::try_from(at).ok().map(|at| token.span.start + at)
    })
}

fn first_lone_return(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    (0..bytes.len()).find(|&at| bytes[at] == b'\r' && bytes.get(at + 1) != Some(&b'\n'))
}

fn closed(root: SyntaxNode) -> Result<SyntaxNode, OxcDiagnostic> {
    if let Some(header) =
        root.children().iter().filter_map(SyntaxElement::as_node).find(|node| is_open(node))
    {
        return Err(OxcDiagnostic::error("Syntax error: expected \"]]\"")
            .with_label(Span::new(header.span.start, header.span.end)));
    }
    Ok(root)
}

fn is_open(node: &SyntaxNode) -> bool {
    let closing = node.children().iter().filter(|part| part.kind() == SyntaxKind::BRACKET_END);
    node.kind() == SyntaxKind::TABLE_ARRAY_HEADER && closing.count() < 2
}
