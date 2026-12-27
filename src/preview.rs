use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context as _, Result};

pub(crate) const DIFF_FILE: &str = "RASP_PREVIEW_DIFF";

pub(crate) fn or_write(run: impl FnOnce() -> Result<ExitCode>) -> Result<ExitCode> {
    let Some(file) = std::env::var_os(DIFF_FILE) else {
        return run();
    };
    crate::write::preview();
    let code = run()?;
    let here = std::env::current_dir()?;
    let here = here.canonicalize().unwrap_or(here);
    let changes = rasp_write::previewed();
    let diffs = changes.iter().map(|change| {
        let path = crate::engine::relative(&here, &change.path);
        let [before, after] =
            [&change.before, &change.after].map(|text| String::from_utf8_lossy(text));
        crate::fmt::unified_diff(&path, &before, &after)
    });
    let file = Path::new(&file);
    std::fs::write(file, diffs.collect::<String>())
        .with_context(|| format!("cannot write {}", file.display()))?;
    Ok(code)
}
