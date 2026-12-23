use std::io::{self, Write};

use rayon::iter::ParallelIterator;
use rayon::slice::ParallelSlice;
use ruff_db::diagnostic::{Diagnostic, DisplayDiagnosticConfig};
use ruff_linter::message::{RenderContext, render_diagnostics};
use ruff_linter::settings::types::OutputFormat;

const IN_MEMORY: usize = 1024;
const PER_TASK: usize = 8;

pub(crate) fn render(
    writer: &mut dyn Write,
    format: OutputFormat,
    config: &DisplayDiagnosticConfig,
    context: &RenderContext<'_>,
    diagnostics: &[Diagnostic],
) -> io::Result<()> {
    if !matches!(format, OutputFormat::Full) || diagnostics.len() <= PER_TASK {
        return render_diagnostics(writer, format, config, context, diagnostics);
    }
    in_order(writer, diagnostics, |few, text| {
        render_diagnostics(text, format, config, context, few)
    })
}

pub(crate) fn in_order<T: Sync>(
    writer: &mut dyn Write,
    items: &[T],
    render: impl Fn(&[T], &mut Vec<u8>) -> io::Result<()> + Sync,
) -> io::Result<()> {
    for some in items.chunks(IN_MEMORY) {
        let rendered: Vec<io::Result<Vec<u8>>> = some
            .par_chunks(PER_TASK)
            .map(|few| {
                let mut text = Vec::new();
                render(few, &mut text)?;
                Ok(text)
            })
            .collect();
        for text in rendered {
            writer.write_all(&text?)?;
        }
    }
    Ok(())
}
