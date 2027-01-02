use std::{error::Error, fmt, path::Path};

use cow_utils::CowUtils;
use oxc_span::{SourceType, UnknownExtension};

mod partial_loader;
mod source;
pub use partial_loader::{
    HTML_EXTENSIONS, LINT_PARTIAL_LOADER_EXTENSIONS, LINTABLE_EXTENSIONS, PartialLoader,
    beside_scripts, holds_template_tags, is_lintable, is_partial, lintable_extensions,
    read_scripts_of_html,
};
pub use source::JavaScriptSource;

pub const SCRIPT_EXTENSION: &str = "js";

pub fn source_type(path: &Path) -> Result<SourceType, UnknownExtension> {
    if path.extension().is_none() {
        return SourceType::from_extension(SCRIPT_EXTENSION);
    }
    let path = path.to_string_lossy();
    SourceType::from_path(&*path)
        .or_else(|_| SourceType::from_path(&*path.cow_to_ascii_lowercase()))
}

// TODO: use oxc_resolver::FileSystem. We can't do so until that crate exposes FileSystemOs
// externally.
#[derive(Default, Clone)]
pub struct Loader;

impl Loader {
    pub fn can_load<P: AsRef<Path>>(path: P) -> bool {
        let path = path.as_ref();
        source_type(path).is_ok()
            || path.extension().and_then(std::ffi::OsStr::to_str).is_some_and(|ext| {
                LINT_PARTIAL_LOADER_EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(ext))
            })
    }
}

#[derive(Debug, Clone)]
pub enum LoadError {
    TooLarge,
    NoExtension,
    UnsupportedFileType(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => f.write_str("file is too large. Only files up to 4GB are supported."),
            Self::NoExtension => f.write_str("no extension"),
            Self::UnsupportedFileType(ext) => write!(f, "unsupported file type: {ext}"),
        }
    }
}

impl Error for LoadError {}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn test_loader_can_handle() {
        let paths = [
            "foo.js",
            "foo.jsx",
            "foo.mjs",
            "foo.cjs",
            "foo.ts",
            "foo.tsx",
            "foo.mts",
            "foo.cts",
            "foo.d.ts",
            "foo.d.tsx",
            "foo.d.mts",
            "foo.d.cts",
            "foo.astro",
            "foo.svelte",
            "foo.vue",
            "FOO.JS",
            "foo.D.TS",
            "foo.Vue",
        ];

        for path in paths {
            assert!(Loader::can_load(path));
        }
    }
}
