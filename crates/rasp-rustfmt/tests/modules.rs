use std::path::PathBuf;

use rasp_rustfmt::{SkippedModules, skipped_modules};

fn skipped(whole_file: bool, by_name: &[&str], by_path: &[&str]) -> SkippedModules {
    let paths = |paths: &[&str]| paths.iter().map(PathBuf::from).collect();
    SkippedModules {
        whole_file,
        by_name: paths(by_name),
        by_path: paths(by_path),
    }
}

#[test]
fn modules_that_opt_out_are_found() {
    for (text, expected) in [
        ("mod a;\n", skipped(false, &[], &[])),
        (
            "#[rustfmt::skip]\nmod a;\nmod b;\n",
            skipped(false, &["a"], &[]),
        ),
        (
            "mod b;\n#[rustfmt::skip]\n/// Tables.\n#[allow(dead_code)]\npub(crate) mod r#a;\n",
            skipped(false, &["a"], &[]),
        ),
        (
            "#[cfg_attr(rustfmt, rustfmt_skip)] mod a;\n#[cfg_attr(any(x, y), rustfmt::skip,)] pub mod b;\n",
            skipped(false, &["a", "b"], &[]),
        ),
        (
            "#[cfg_attr(rustfmt, allow(x), rustfmt::skip)] mod a;\n",
            skipped(false, &[], &[]),
        ),
        (
            "#[rustfmt::skip]\n#[path = \"gen/a.rs\"]\nmod a;\n",
            skipped(false, &[], &["gen/a.rs"]),
        ),
        (
            "mod outer { #[rustfmt::skip] mod a; mod b; }\n",
            skipped(false, &["outer/a"], &[]),
        ),
        (
            "#[rustfmt::skip] mod outer { mod a; }\nmod b;\n",
            skipped(false, &["outer/a"], &[]),
        ),
        (
            "cfg_if! { if #[cfg(x)] { #[rustfmt::skip] mod a; } else { mod b; } }\n",
            skipped(false, &["a"], &[]),
        ),
        (
            "#[cfg(x)]\n#[rustfmt::skip]\nmod a;\n#[cfg(y)]\nmod a;\n",
            skipped(false, &[], &[]),
        ),
        ("#![rustfmt::skip]\nmod a;\n", skipped(true, &[], &[])),
        (
            "#[rustfmt::skip]\nfn f() {}\nmod a;\n",
            skipped(false, &[], &[]),
        ),
        ("#[rustfmt::skip]\nmod a", skipped(false, &[], &[])),
        ("}{", skipped(false, &[], &[])),
        ("", skipped(false, &[], &[])),
    ] {
        assert_eq!(skipped_modules(text), expected, "{text}");
    }
}

#[test]
fn endless_nesting_never_crashes() {
    let depth = 300_000;
    let text = format!(
        "#[rustfmt::skip]\nmod a;\n{}{}",
        "mod b {".repeat(depth),
        "}".repeat(depth)
    );
    assert_eq!(skipped_modules(&text), skipped(false, &["a"], &[]));
}
