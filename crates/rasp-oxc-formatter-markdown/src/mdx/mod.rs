mod ahead;
mod ast;
mod block;
mod blocks;
mod chars;
mod entity;
mod html;
mod inline;
mod markers;
mod parser;
mod path;
mod phrasing;
mod preprocess;
mod script;
mod words;

use oxc_formatter_core::{
    Document, FormatSession, FormatState, Formatted, Formatter,
    builders::{hard_line_break, text},
    normalize_newlines_in,
    spec::split_bom,
    write,
};

use crate::{context::MarkdownFormatContext, options::MarkdownFormatOptions};

pub use blocks::{JSX_ROOT, Markup, MdxCode};
pub use markers::{Marker, marker};
pub use script::{Reading, Script, is_balanced, module_end};

#[expect(clippy::missing_errors_doc)]
pub fn format_with_session<'a>(
    session: &FormatSession<'a>,
    source_text: &'a str,
    options: MarkdownFormatOptions,
    markup: Markup,
) -> Result<Formatted<'a, MarkdownFormatContext<'a>>, &'static str> {
    let (has_bom, stripped) = split_bom(source_text);
    let source = normalize_newlines_in(stripped, session.allocator());
    let mut root = parser::Parser::new(source).parse()?;
    preprocess::prepare(&mut root, source, usize::from(options.indent_width.value()))?;

    let context = MarkdownFormatContext::new(options, source, &[], false).with_markup(markup);
    let session = session.with_new_tailwind_scope();
    let mut state = FormatState::new_with_session(context, session.clone());
    let mut buffer = Formatter::with_capacity((source.len() * 2 / 5).max(1024), &mut state);
    if has_bom {
        write!(&mut buffer, text("\u{feff}"));
    }
    blocks::write_root(&root, &mut buffer);
    if !root.children.is_empty() {
        write!(&mut buffer, hard_line_break());
    }
    let elements = buffer.into_vec();
    let context = state.into_context();
    if let Some(reason) = context.failure() {
        return Err(reason);
    }
    let document = Document::new(elements, session.take_sorted_tailwind_classes());
    Ok(Formatted::new(document, context))
}
