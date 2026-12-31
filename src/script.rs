use std::path::Path;

pub(crate) use rasp_write::Script;

pub(crate) fn of_file(path: &Path) -> Option<Script> {
    if !Script::may_be(path) || crate::engine::is_stream(path) || !path.is_file() {
        return None;
    }
    crate::skipped::named(path, Script::read(path)).ok()?
}

pub(crate) fn of_text(path: &str, text: &str) -> Option<Script> {
    Script::of_text(Path::new(path), text.as_bytes())
}
