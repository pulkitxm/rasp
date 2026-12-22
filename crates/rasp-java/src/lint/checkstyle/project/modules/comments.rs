mod entry;

use super::super::options::Options;
use super::super::{Build, Check};

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("NoCodeInFile", no_code),
    ("TrailingComment", trailing),
    ("UncommentedMain", entry::main_method),
];

fn no_code(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        if source.file.next(0).is_none() {
            found.line(1, "This file has no code");
        }
    })
}

fn trailing(options: &mut Options<'_>) -> Check {
    let format = options.pattern("format", "^[\\s});]*$");
    let legal = options.optional_pattern("legalComment");
    Box::new(move |source, found| {
        let file = source.file;
        for comment in &file.lexed.comments {
            let text = file.text(comment.start, comment.end);
            let has_lines = text.contains(['\n', '\r']);
            let ends_line = text.starts_with("//") || has_lines || source.ends_line(comment.end);
            let start = file.line_start(file.line_index(comment.start));
            let before = &file.source[start..comment.start as usize];
            if !ends_line || format.finds(before) {
                continue;
            }
            let inner = text.strip_prefix("//").unwrap_or_else(|| {
                let inner = text.strip_prefix("/*").unwrap_or(text);
                inner.strip_suffix("*/").unwrap_or(inner)
            });
            if has_lines || !legal.as_ref().is_some_and(|legal| legal.finds(inner)) {
                found.token(comment.start, "Move this comment to its own line");
            }
        }
    })
}
