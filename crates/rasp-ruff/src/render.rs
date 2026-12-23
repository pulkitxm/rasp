use std::io::{self, Write};

use rayon::iter::ParallelIterator;
use rayon::slice::ParallelSlice;
use ruff_db::diagnostic::{Diagnostic, DisplayDiagnosticConfig};
use ruff_linter::message::{RenderContext, render_diagnostics};
use ruff_linter::settings::types::OutputFormat;

const PER_TASK: usize = 8;
const TASKS_PER_THREAD: usize = 4;

pub(crate) fn render(
    writer: &mut dyn Write,
    format: OutputFormat,
    config: &DisplayDiagnosticConfig,
    context: &RenderContext<'_>,
    diagnostics: &[Diagnostic],
) -> io::Result<()> {
    if !matches!(format, OutputFormat::Full) {
        return render_diagnostics(writer, format, config, context, diagnostics);
    }
    in_order(writer, diagnostics, |few, text| {
        render_diagnostics(text, format, config, context, few)
    })
}

pub(crate) fn in_order<T: Sync>(
    writer: &mut dyn Write,
    items: &[T],
    render: impl Fn(&[T], &mut dyn Write) -> io::Result<()> + Sync,
) -> io::Result<()> {
    let threads = rayon::current_num_threads();
    if threads == 1 || items.len() <= PER_TASK {
        return render(items, writer);
    }
    for some in items.chunks(PER_TASK * TASKS_PER_THREAD * threads) {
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
