use std::path::Path;

pub(crate) use rasp_write::ScriptKind;

pub(crate) fn of_file(path: &Path) -> Option<ScriptKind> {
    if !ScriptKind::may_be(path) || crate::engine::is_stream(path) || !path.is_file() {
        return None;
    }
    crate::skipped::named(path, ScriptKind::read(path)).ok()?
}

pub(crate) fn of_text(path: &str, text: &str) -> Option<ScriptKind> {
    ScriptKind::of_text(Path::new(path), text.as_bytes())
}
