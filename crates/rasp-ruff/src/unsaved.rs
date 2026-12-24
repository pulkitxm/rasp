use log::error;
use ruff_linter::fs;

use crate::diagnostics::Diagnostics;

const IO_ERROR: &str = "E902";

pub(crate) fn name(diagnostics: &Diagnostics) -> bool {
    let mut found = false;
    for diagnostic in &diagnostics.inner {
        if diagnostic.secondary_code_or_id() == IO_ERROR {
            found = true;
            let span = diagnostic.primary_span();
            let file = span.as_ref().and_then(|span| span.as_ruff_file());
            error!(
                "{}: {}",
                file.map_or_else(String::new, |file| fs::relativize_path(file.name())),
                diagnostic.concise_message()
            );
        }
    }
    found
}
