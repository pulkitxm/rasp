#![cfg(test)]

use rasp_rustfmt::{Module, declared_modules};

fn shown(modules: Vec<Module>) -> Vec<String> {
    modules
        .into_iter()
        .map(|module| {
            let path = module.path.to_string_lossy().replace('\\', "/");
            match (module.is_file, module.is_beside) {
                (false, false) => path,
                (false, true) => format!("beside {path}"),
                (true, false) => format!("file {path}"),
                (true, true) => format!("file beside {path}"),
            }
        })
        .collect()
}

#[test]
fn modules_are_found_as_cargo_fmt_finds_them() {
    let none: &[&str] = &[];
    for (text, skipped, formatted) in [
        ("mod a;\n", none, &["a"][..]),
        ("#[rustfmt::skip]\nmod a;\nmod b;\n", &["a"], &["b"]),
        (
            "#[rustfmt::skip]\n/// Tables.\n#[allow(dead_code)]\npub(crate) mod r#a;\n",
            &["a"],
            none,
        ),
        (
            "#[cfg_attr(rustfmt, rustfmt_skip)] mod a;\n#[cfg_attr(any(x, y), rustfmt::skip,)] pub mod b;\n",
            &["a", "b"],
            none,
        ),
        (
            "#[cfg_attr(rustfmt, allow(x), rustfmt::skip)] mod a;\n",
            none,
            &["a"],
        ),
        (
            "#[rustfmt::skip]\n#[path = \"gen/a.rs\"]\nmod a;\n",
            &["file beside gen/a.rs"],
            none,
        ),
        (
            "#[path = r#\"gen/a.rs\"#]\nmod a;\n#[path = \"b\\\\c.rs\"]\nmod b;\n",
            none,
            &["file beside gen/a.rs", "file beside b/c.rs"],
        ),
        (
            "#[cfg_attr(unix, path = \"u.rs\")]\n#[cfg_attr(windows, path = \"w.rs\")]\nmod sys;\n",
            none,
            &["sys", "file beside u.rs", "file beside w.rs"],
        ),
        (
            "mod outer { #[rustfmt::skip] mod a; #[path = \"x.rs\"] mod b; }\n",
            &["outer/a"],
            &["file outer/x.rs"],
        ),
        (
            "#[path = \"there\"] mod outer { mod a; }\n",
            none,
            &["beside there/a"],
        ),
        (
            "#[rustfmt::skip] mod outer { mod a; }\nmod b;\n",
            &["outer/a"],
            &["b"],
        ),
        (
            "mod outer { #![rustfmt::skip] mod a; }\nmod b;\n",
            &["outer/a"],
            &["b"],
        ),
        (
            "cfg_if! { if #[cfg(x)] { #[rustfmt::skip] mod a; } else { mod b; } }\n",
            &["a"],
            &["b"],
        ),
        (
            "std::cfg_select! { unix => { mod a; } _ => { mod b; } }\n",
            none,
            &["a", "b"],
        ),
        (
            "macro_rules! m { () => { #[rustfmt::skip] mod a; } }\nfn f() { mod b; }\n",
            none,
            none,
        ),
        ("#[rustfmt::skip]\nfn f() {}\nmod a;\n", none, &["a"]),
        ("#[rustfmt::skip]\nmod a", none, none),
        ("}{", none, none),
        ("", none, none),
    ] {
        let modules = declared_modules(text).unwrap();
        assert_eq!(shown(modules.skipped), skipped, "{text}");
        assert_eq!(shown(modules.formatted), formatted, "{text}");
        assert!(!modules.opts_out, "{text}");
    }
    assert!(
        declared_modules("//! Text.\n#![rustfmt::skip]\nmod a;\n")
            .unwrap()
            .opts_out
    );
}

#[test]
fn endless_nesting_never_crashes() {
    let depth = 300_000;
    let text = format!(
        "#[rustfmt::skip]\nmod a;\n{}{}",
        "mod b {".repeat(depth),
        "}".repeat(depth)
    );
    assert_eq!(shown(declared_modules(&text).unwrap().skipped), ["a"]);
}
