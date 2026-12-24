#[path = "skip.rs"]
pub(crate) mod skip;

use std::path::PathBuf;

pub(crate) fn official(variable: &str, name: &str) -> Option<PathBuf> {
    let found = std::env::var_os(variable)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    if found.is_none() {
        skip::skip(&format!(
            "{variable} is not set to the official {name}, see .github/actions/parity-tools/action.yml"
        ));
    }
    found
}
