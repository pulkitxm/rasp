use std::path::Path;

use ruff_linter::source_kind::SourceKind;
use ruff_python_ast::{PySourceType, SourceType};

pub(crate) fn notebook(path: &Path, source_type: SourceType) -> Option<Vec<u8>> {
    matches!(source_type, SourceType::Python(PySourceType::Ipynb))
        .then(|| rasp_write::read(path).ok())
        .flatten()
}

pub(crate) fn text<'a>(source: &'a SourceKind, notebook: Option<&'a [u8]>) -> &'a [u8] {
    notebook.unwrap_or_else(|| source.source_code().as_bytes())
}
