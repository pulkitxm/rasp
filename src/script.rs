use std::path::Path;

pub(crate) use rasp_write::ScriptKind;

pub(crate) fn of_file(path: &Path) -> Option<ScriptKind> {
    ScriptKind::of_file(path)
}

pub(crate) fn of_target(path: &Path) -> Option<ScriptKind> {
    if !ScriptKind::may_be(path) || !path.is_file() || rasp_write::is_stream(path) {
        return None;
    }
    crate::skipped::named(path, ScriptKind::read(path)).ok()?
}

pub(crate) fn note_closed(path: &Path) {
    _ = of_target(path);
}

pub(crate) fn of_text(path: &str, text: &str) -> Option<ScriptKind> {
    let path = Path::new(path);
    if rasp_write::is_stream(path) {
        return None;
    }
    ScriptKind::of_text(path, text.as_bytes())
}
