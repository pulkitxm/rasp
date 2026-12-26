use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn fmt(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    fmt_with(root, args, &[])
}

fn fmt_with(root: &Path, args: &[&str], env: &[(&str, &Path)]) -> (Option<i32>, String) {
    let output = command(root, args, env).output().unwrap();
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.code(), printed)
}

fn command(root: &Path, args: &[&str], env: &[(&str, &Path)]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
    _ = command
        .arg("fmt")
        .args(args)
        .current_dir(root)
        .env("PATH", "")
        .env("HOME", root.join("home"))
        .env("USERPROFILE", root.join("home"))
        .env("RASP_CACHE_DIR", root.join("cache"))
        .env("NO_COLOR", "1")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("RUSTUP_HOME")
        .env_remove("RUSTUP_TOOLCHAIN")
        .env_remove("RASP_NO_CACHE")
        .env_remove("GITHUB_ACTIONS")
        .envs(env.iter().copied());
    command
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

#[test]
fn rust_is_formatted_without_a_toolchain() {
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"app\"]\n\n[workspace.package]\nedition = \"2024\"\n",
        ),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\nedition.workspace = true\n",
        ),
        ("rustfmt.toml", "max_width = 40\n"),
        (
            "app/src/lib.rs",
            "use b::{Zed, aim};\nasync fn first(name:&str,other:&str)->usize{name.len()+other.len()}\n",
        ),
    ]);
    let (code, printed) = fmt(&root, &["app/src/lib.rs"]);
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(
        read(&root, "app/src/lib.rs"),
        "use b::{Zed, aim};\nasync fn first(\n    name: &str,\n    other: &str,\n) -> usize {\n    name.len() + other.len()\n}\n"
    );
    let (code, printed) = fmt(&root, &["app/src/lib.rs", "--check"]);
    assert_eq!(code, Some(0), "{printed}");
}

#[test]
fn a_changed_rustfmt_toml_is_not_served_from_the_cache() {
    let (_dir, root) = project(&[("lib.rs", "fn main() {\n    let a = 1;\n}\n")]);
    assert_eq!(fmt(&root, &["--check", "lib.rs"]).0, Some(0));
    std::fs::write(root.join("rustfmt.toml"), "tab_spaces = 2\n").unwrap();
    assert_eq!(fmt(&root, &["lib.rs"]).0, Some(0));
    assert_eq!(read(&root, "lib.rs"), "fn main() {\n  let a = 1;\n}\n");
}

#[test]
fn a_file_that_cannot_be_formatted_is_left_as_it_was() {
    let broken = "fn main() {\n    let = 1;\n}\n";
    let damaged = "unsafe mod  inner;\n";
    let (_dir, root) = project(&[("broken.rs", broken), ("damaged.rs", damaged)]);
    let (code, printed) = fmt(&root, &["broken.rs", "damaged.rs"]);
    assert_eq!(code, Some(2), "{printed}");
    assert!(
        printed.contains("broken.rs  2:9: expected pattern, found `=`"),
        "{printed}"
    );
    assert!(
        printed.contains("damaged.rs  formatting would change the meaning of the code at `unsafe`"),
        "{printed}"
    );
    assert_eq!(read(&root, "broken.rs"), broken);
    assert_eq!(read(&root, "damaged.rs"), damaged);
}

const IMPORTS: &str = "use a::b;\nuse a::c;\n";

#[test]
fn unstable_options_apply_when_the_project_uses_nightly() {
    let config = "imports_granularity = \"Crate\"\n";
    for (name, text, expected) in [
        ("rust-toolchain", "stable\n", IMPORTS),
        ("rust-toolchain", "nightly-2026-09-25\n", "use a::{b, c};\n"),
        (
            "rust-toolchain.toml",
            "[toolchain]\nchannel = \"nightly\"\n",
            "use a::{b, c};\n",
        ),
    ] {
        let (_dir, root) = project(&[
            ("rustfmt.toml", config),
            (name, text),
            ("src/a.rs", IMPORTS),
        ]);
        let (code, printed) = fmt(&root, &["src/a.rs"]);
        assert_eq!(code, Some(0), "{printed}");
        assert_eq!(read(&root, "src/a.rs"), expected, "{name}: {text}");
    }
}

#[test]
fn nightly_projects_can_leave_files_out() {
    let text = "fn  main( ) { }\n";
    let generated = "// @generated\nfn  main( ) { }\n";
    let (_dir, root) = project(&[
        ("rust-toolchain", "nightly\n"),
        (
            "rustfmt.toml",
            "ignore = [\"vendor\", \"/src/table.rs\"]\nformat_generated_files = false\n",
        ),
        ("vendor/lib.rs", text),
        ("src/table.rs", text),
        ("src/generated.rs", generated),
        ("src/lib.rs", text),
    ]);
    let (code, printed) = fmt(
        &root,
        &[
            "vendor/lib.rs",
            "src/table.rs",
            "src/generated.rs",
            "src/lib.rs",
        ],
    );
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(read(&root, "vendor/lib.rs"), text);
    assert_eq!(read(&root, "src/table.rs"), text);
    assert_eq!(read(&root, "src/generated.rs"), generated);
    assert_eq!(read(&root, "src/lib.rs"), "fn main() {}\n");
}

#[test]
fn a_config_that_cannot_be_used_is_named() {
    let (_dir, root) = project(&[
        ("rustfmt.toml", "max_width = \"wide\"\n"),
        ("a.rs", "fn  main( ) { }\n"),
    ]);
    let (code, printed) = fmt(&root, &["a.rs"]);
    assert_eq!(code, Some(2), "{printed}");
    assert!(
        printed.contains("rustfmt.toml") && printed.contains("max_width"),
        "{printed}"
    );
    std::fs::write(root.join("rust-toolchain"), "nightly\n").unwrap();
    std::fs::write(root.join("rustfmt.toml"), "required_version = \"1.4.0\"\n").unwrap();
    let (code, printed) = fmt(&root, &["a.rs"]);
    assert_eq!(code, Some(2), "{printed}");
    assert!(printed.contains("asks for rustfmt 1.4.0"), "{printed}");
    assert_eq!(read(&root, "a.rs"), "fn  main( ) { }\n");
}

#[cfg(unix)]
#[test]
fn files_left_out_stay_out_when_reached_through_a_link() {
    let text = "fn  main( ) { }\n";
    let (_dir, root) = project(&[
        ("real/rustfmt.toml", "ignore = [\"vendor\"]\n"),
        ("real/vendor/lib.rs", text),
    ]);
    let link = root.join("link");
    std::os::unix::fs::symlink(root.join("real"), &link).unwrap();
    let file = link.join("vendor/lib.rs");
    let (code, printed) = fmt(&root, &[file.to_str().unwrap()]);
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(read(&root, "real/vendor/lib.rs"), text);
}

const SPREAD: &str = "fn  main( ) { }\n";
const TIDY: &str = "fn main() {}\n";

#[test]
fn modules_that_cargo_fmt_skips_are_left_alone() {
    let (_dir, root) = project(&[
        (
            "Cargo.toml",
            "[package]\nname = \"app\"\nedition = \"2024\"\n",
        ),
        (
            "src/lib.rs",
            "#[path = \"../gen/proto.rs\"]\n#[rustfmt::skip]\nmod proto;\n#[rustfmt::skip]\nmod table;\nmod used;\n#[cfg_attr(rustfmt, rustfmt_skip)]\nmod wide;\nmod outer {\n    #[rustfmt::skip]\n    mod inner;\n}\nmod opted;\n",
        ),
        ("gen/proto.rs", SPREAD),
        ("src/table.rs", SPREAD),
        ("src/used.rs", SPREAD),
        ("src/used/table.rs", SPREAD),
        ("src/wide/mod.rs", "mod  deep;\n"),
        ("src/wide/deep.rs", "mod  deeper;\n"),
        ("src/wide/deep/deeper.rs", SPREAD),
        ("src/outer/inner.rs", SPREAD),
        ("src/opted.rs", "#![rustfmt::skip]\nmod  below;\n"),
        ("src/opted/below.rs", SPREAD),
        ("tests/it.rs", "#[rustfmt::skip]\nmod data;\nmod help;\n"),
        ("tests/data/mod.rs", SPREAD),
        ("tests/help/mod.rs", SPREAD),
    ]);
    let skipped = [
        "gen/proto.rs",
        "src/table.rs",
        "src/wide/deep/deeper.rs",
        "src/outer/inner.rs",
        "src/opted/below.rs",
        "tests/data/mod.rs",
    ];
    let (code, printed) = fmt(&root, &["src", "tests", "gen"]);
    assert_eq!(code, Some(0), "{printed}");
    for file in skipped {
        assert_eq!(read(&root, file), SPREAD, "{file}");
    }
    assert_eq!(read(&root, "src/wide/mod.rs"), "mod  deep;\n");
    assert_eq!(read(&root, "src/wide/deep.rs"), "mod  deeper;\n");
    for file in ["src/used.rs", "src/used/table.rs", "tests/help/mod.rs"] {
        assert_eq!(read(&root, file), TIDY, "{file}");
    }
    let (code, printed) = fmt(&root, &["--check", "src/table.rs"]);
    assert_eq!(code, Some(0), "{printed}");
    std::fs::write(root.join("src/lib.rs"), "mod table;\n").unwrap();
    assert_eq!(fmt(&root, &["--check", "src/table.rs"]).0, Some(1));
}

#[test]
fn a_module_that_cargo_fmt_reaches_is_never_left_out() {
    let skip = "#[rustfmt::skip]\nmod x;\n";
    let main = "mod x;\nfn main() {}\n";
    for (files, spread) in [
        (
            vec![("src/lib.rs", skip), ("src/main.rs", main)],
            "src/x.rs",
        ),
        (
            vec![("tests/a.rs", skip), ("tests/b.rs", main)],
            "tests/x/mod.rs",
        ),
        (vec![("tests/a.rs", skip)], "tests/x.rs"),
        (
            vec![(
                "src/lib.rs",
                "#[cfg(a)]\n#[rustfmt::skip]\nmod x;\n#[cfg(not(a))]\n#[path = \"x.rs\"]\nmod x;\n",
            )],
            "src/x.rs",
        ),
        (
            vec![
                ("src/lib.rs", "mod foo;\n#[rustfmt::skip]\nmod x;\n"),
                ("src/foo.rs", "#[path = \"x.rs\"]\nmod y;\n"),
            ],
            "src/x.rs",
        ),
        (
            vec![
                ("src/lib.rs", skip),
                ("src/x.rs", "mod z;\n"),
                (
                    "src/bin/t.rs",
                    "#[path = \"../x/z.rs\"]\nmod z;\nfn main() {}\n",
                ),
            ],
            "src/x/z.rs",
        ),
        (
            vec![
                (
                    "src/lib.rs",
                    "#![cfg_attr(rustfmt, rustfmt_skip)]\npub mod x;\n",
                ),
                (
                    "src/bin/b.rs",
                    "#[path = \"../lib.rs\"]\nmod l;\nfn main() {}\n",
                ),
            ],
            "src/x.rs",
        ),
        (
            vec![
                ("tests/t.rs", "mod common;\n"),
                ("tests/common.rs", "#![rustfmt::skip]\nmod x;\n"),
            ],
            "tests/common/x.rs",
        ),
    ] {
        let mut all = vec![
            ("Cargo.toml", "[package]\nname = \"p\"\n"),
            (spread, SPREAD),
        ];
        all.extend(files);
        let (_dir, root) = project(&all);
        let (code, printed) = fmt(&root, &["--check", "."]);
        assert_eq!(code, Some(1), "{all:?} {printed}");
        assert!(printed.replace('\\', "/").contains(spread), "{printed}");
        assert_eq!(fmt(&root, &[spread]).0, Some(0));
        assert_eq!(read(&root, spread), TIDY, "{all:?}");
    }
}

#[test]
fn modules_are_skipped_from_every_crate_root() {
    let nested = "mod a { mod b { mod c { mod d { #[rustfmt::skip] mod x; } } } }\n";
    for (manifest, root_file, text, spread) in [
        ("", "build.rs", "#[rustfmt::skip]\nmod x;\n", "x.rs"),
        (
            "[lib]\npath = \"here/foo.rs\"\n",
            "here/foo.rs",
            "#[rustfmt::skip]\nmod x;\n",
            "here/x.rs",
        ),
        (
            "[[bin]]\nname = \"b\"\npath = \"there.rs\"\n",
            "there.rs",
            "#[rustfmt::skip]\nmod x;\n",
            "x.rs",
        ),
        ("", "src/lib.rs", nested, "src/a/b/c/d/x.rs"),
        (
            "",
            "src/lib.rs",
            "mod a {\n    #![rustfmt::skip]\n    mod x;\n}\n",
            "src/a/x.rs",
        ),
    ] {
        let manifest = format!("[package]\nname = \"p\"\n{manifest}");
        let (_dir, root) = project(&[
            ("Cargo.toml", manifest.as_str()),
            (root_file, text),
            (spread, SPREAD),
        ]);
        let (_, printed) = fmt(&root, &["."]);
        assert_eq!(read(&root, spread), SPREAD, "{root_file} {printed}");
    }
}

#[test]
fn a_manifest_that_does_not_say_the_edition_is_an_error() {
    let text = "use a::{NonZeroU8, x8};\n";
    for manifest in [
        "<<<<<<< HEAD\n[package]\nname = \"p\"\n",
        "[package]\nname = \"p\"\nedition.workspace = true\n",
    ] {
        let (_dir, root) = project(&[("Cargo.toml", manifest), ("src/lib.rs", text)]);
        let (code, printed) = fmt(&root, &["src/lib.rs"]);
        assert_eq!(code, Some(2), "{printed}");
        assert!(
            printed.contains("cannot read the edition from"),
            "{printed}"
        );
        assert_eq!(read(&root, "src/lib.rs"), text);
    }
}

#[test]
fn a_tidy_file_with_windows_line_endings_is_left_alone() {
    let tidy = "fn a() {}\r\nfn b() {}\r\n";
    let (_dir, root) = project(&[("a.rs", tidy), ("marked.rs", "\u{feff}")]);
    let (code, printed) = fmt(&root, &["--check", "a.rs"]);
    assert_eq!(code, Some(0), "{printed}");
    let (code, printed) = fmt(&root, &["."]);
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(read(&root, "a.rs"), tidy);
    std::fs::write(root.join("rustfmt.toml"), "newline_style = \"Unix\"\n").unwrap();
    assert_eq!(fmt(&root, &["a.rs"]).0, Some(0));
    assert_eq!(read(&root, "a.rs"), tidy.replace('\r', ""));
}

fn uses_nightly(root: &Path, dir: &str, env: &[(&str, &Path)]) -> bool {
    let file = format!("{dir}/a.rs");
    std::fs::write(root.join(&file), IMPORTS).unwrap();
    let (code, printed) = fmt_with(root, &[&file], env);
    assert_eq!(code, Some(0), "{printed}");
    let text = read(root, &file);
    assert_eq!(
        text == IMPORTS,
        printed.contains("only nightly rustfmt reads imports_granularity"),
        "{printed}"
    );
    text != IMPORTS
}

#[test]
fn the_toolchain_is_the_one_rustup_picks() {
    let (_dir, root) = project(&[
        ("rustfmt.toml", "imports_granularity = \"Crate\"\n"),
        ("app/a.rs", IMPORTS),
        ("pinned/a.rs", IMPORTS),
        (
            "pinned/rust-toolchain.toml",
            "[toolchain]\nchannel = \"1.90\"\n",
        ),
        ("parts/a.rs", IMPORTS),
        (
            "parts/rust-toolchain.toml",
            "[toolchain]\ncomponents = [\"clippy\"]\n",
        ),
        ("rustup/settings.toml", "version = \"12\"\n"),
    ]);
    let home = root.join("rustup");
    let env = [("RUSTUP_HOME", home.as_path())];
    let settings = |text: &str| std::fs::write(home.join("settings.toml"), text).unwrap();
    assert!(!uses_nightly(&root, "app", &env));
    settings("default_toolchain = \"nightly-x86_64-unknown-linux-gnu\"\n");
    assert!(uses_nightly(&root, "app", &env));
    assert!(!uses_nightly(&root, "pinned", &env));
    assert!(uses_nightly(&root, "parts", &env));
    settings("default_toolchain = \"stable-x86_64-unknown-linux-gnu\"\n");
    assert!(!uses_nightly(&root, "app", &env));
    settings(&format!(
        "default_toolchain = \"stable\"\n\n[overrides]\n{:?} = \"nightly-2026-09-25\"\n",
        root.join("pinned").to_str().unwrap()
    ));
    assert!(!uses_nightly(&root, "app", &env));
    assert!(uses_nightly(&root, "pinned", &env));
    let picked = [env[0], ("RUSTUP_TOOLCHAIN", Path::new("nightly"))];
    assert!(uses_nightly(&root, "app", &picked));
    let picked = [env[0], ("RUSTUP_TOOLCHAIN", Path::new("stable"))];
    assert!(!uses_nightly(&root, "pinned", &picked));
}

#[test]
fn the_note_about_nightly_options_returns_when_nothing_changed() {
    let (_dir, root) = project(&[
        ("rustfmt.toml", "imports_granularity = \"Crate\"\n"),
        ("a.rs", IMPORTS),
    ]);
    for _ in 0..3 {
        let (code, printed) = fmt(&root, &["--check", "a.rs"]);
        assert_eq!(code, Some(0), "{printed}");
        assert!(
            printed.contains("only nightly rustfmt reads imports_granularity"),
            "{printed}"
        );
    }
}

fn utf16(text: &str) -> Vec<u8> {
    std::iter::once(0xfeff)
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[test]
fn a_rust_file_that_is_not_utf8_is_skipped_and_named() {
    let latin = b"fn  main( ) {\n    let a = \"\xe9\";\n}\n".to_vec();
    for bytes in [latin, utf16(SPREAD)] {
        let (_dir, root) = project(&[("ok.rs", SPREAD), ("README.md", "")]);
        std::fs::write(root.join("bad.rs"), &bytes).unwrap();
        std::fs::write(root.join("README.md"), utf16("# a\n")).unwrap();
        for (args, wanted) in [
            (&["--check"][..], 2),
            (&[], 0),
            (&["--check"], 2),
            (&["--check", "--strict"], 2),
            (&["-l"], 2),
        ] {
            let (code, printed) = fmt(&root, args);
            assert_eq!(code, Some(wanted), "{args:?} {printed}");
            let named = printed.lines().any(|line| {
                line.contains("bad.rs")
                    && line.contains("could not be read as UTF-8 text, so it was left unformatted")
            });
            assert!(named, "{args:?} {printed}");
        }
        assert_eq!(std::fs::read(root.join("bad.rs")).unwrap(), bytes);
        assert_eq!(read(&root, "ok.rs"), TIDY);

        let mut child = command(&root, &["--stdin-filepath", "bad.rs"], &[])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(&mut child.stdin.take().unwrap(), &bytes).unwrap();
        let output = child.wait_with_output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{errors}");
        assert_eq!(output.stdout, bytes);
        assert!(
            errors.contains("warning: bad.rs could not be read as UTF-8 text"),
            "{errors}"
        );

        std::fs::remove_file(root.join("bad.rs")).unwrap();
        let (code, printed) = fmt(&root, &["--check"]);
        assert_eq!(code, Some(2), "{printed}");
        assert!(printed.contains("warning: README.md"), "{printed}");
    }
}

#[test]
fn a_byte_order_mark_goes_only_when_the_file_changes() {
    let (_dir, root) = project(&[
        ("spread.rs", "\u{feff}fn  main( ) { }\n"),
        ("script.rs", "\u{feff}#!/usr/bin/env x\nfn  main( ) { }\n"),
        ("tidy.rs", "\u{feff}fn main() {}\n"),
        ("windows.rs", "\u{feff}fn main() {}\r\n"),
    ]);
    let (code, printed) = fmt(&root, &["--check", "tidy.rs", "windows.rs"]);
    assert_eq!(code, Some(0), "{printed}");
    let (code, printed) = fmt(&root, &["."]);
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(read(&root, "spread.rs"), TIDY);
    assert_eq!(read(&root, "script.rs"), "#!/usr/bin/env x\nfn main() {}\n");
    assert_eq!(read(&root, "tidy.rs"), "\u{feff}fn main() {}\n");
    assert_eq!(read(&root, "windows.rs"), "\u{feff}fn main() {}\r\n");
}

#[test]
fn a_rust_file_that_is_not_utf8_may_be_left_out() {
    for config in ["ignore = [\"bad.rs\"]\n", "disable_all_formatting = true\n"] {
        let (_dir, root) = project(&[("rustfmt.toml", config)]);
        std::fs::write(root.join("bad.rs"), utf16(SPREAD)).unwrap();
        let (code, printed) = fmt(&root, &["--check"]);
        assert_eq!(code, Some(0), "{config} {printed}");
    }
}

#[test]
fn a_nul_byte_is_only_an_error_where_rustfmt_says_so() {
    let (_dir, root) = project(&[
        ("text.rs", "fn  main( ) { \"a\0b\" ; }\n"),
        ("code.rs", "fn main() {}\0\n"),
    ]);
    let (code, printed) = fmt(&root, &["text.rs"]);
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(read(&root, "text.rs"), "fn main() {\n    \"a\0b\";\n}\n");
    let (code, printed) = fmt(&root, &["--check", "code.rs"]);
    assert_eq!(code, Some(2), "{printed}");
    assert!(printed.contains("code.rs"), "{printed}");
}

fn notes(root: &Path, env: &[(&str, &Path)]) -> Vec<String> {
    let uncached = [env, &[("RASP_NO_CACHE", Path::new("1"))]].concat();
    let runs = [&uncached, env, env, &uncached].map(|env| {
        let (code, printed) = fmt_with(root, &["--check"], env);
        assert_eq!(code, Some(0), "{printed}");
        printed
            .lines()
            .filter_map(|line| Some(line.strip_prefix("warning: ")?.to_owned()))
            .collect::<Vec<_>>()
    });
    for run in &runs {
        assert_eq!(run, &runs[0]);
    }
    runs[0].clone()
}

#[test]
fn unknown_and_deprecated_options_are_named_once_in_every_run() {
    let config = "license_template_path = \"x\"\nmax_width = 90\nfn_args_layout = \"Tall\"\nchain_width = 200\nversion = \"Two\"\n\n[made_up]\na = 1\n";
    let (_dir, root) = project(&[
        ("rustfmt.toml", config),
        ("a.rs", TIDY),
        ("src/b.rs", TIDY),
        ("other/.rustfmt.toml", "report_todo = \"Never\"\n"),
        ("other/c.rs", TIDY),
    ]);
    let common = [
        "`chain_width` in rustfmt.toml is larger than `max_width`, so it is set to `max_width`",
        "`fn_args_layout` in rustfmt.toml is deprecated, use `fn_params_layout` instead",
        "unknown configuration option `report_todo` in other/.rustfmt.toml",
        "unknown configuration options `license_template_path` and `made_up` in rustfmt.toml",
    ];
    assert_eq!(notes(&root, &[]), common);
    let nightly = [("RUSTUP_TOOLCHAIN", Path::new("nightly"))];
    let mut expected = common.to_vec();
    expected.insert(
        2,
        "`version` in rustfmt.toml is deprecated, use `style_edition = \"2024\"` instead",
    );
    assert_eq!(notes(&root, &nightly), expected);
}

#[test]
fn an_option_with_a_value_that_rustfmt_refuses_is_an_error() {
    for config in [
        "max_width = -1\n",
        "newline_style = \"Nope\"\n",
        "edition = \"2030\"\n",
        "imports_granularity = \"Nope\"\n",
        "use_try_shorthand = \"yes\"\n",
        "verbose = 1\n",
        "ignore = \"x\"\n",
    ] {
        let (_dir, root) = project(&[("rustfmt.toml", config), ("a.rs", TIDY)]);
        let (code, printed) = fmt(&root, &["a.rs"]);
        assert_eq!(code, Some(2), "{config} {printed}");
        let name = config.split(' ').next().unwrap();
        assert!(printed.contains(name), "{config} {printed}");
    }
}

#[test]
fn another_rust_version_is_named_once_in_every_run() {
    let note = |name: &str| {
        format!(
            "the Rust toolchain of this project is {name}, but rasp formats as rustfmt 1.11.0 of Rust 1.100.1, so `cargo fmt` can give another result"
        )
    };
    let (_dir, root) = project(&[("a.rs", TIDY), ("src/b.rs", TIDY)]);
    for (channel, named) in [
        ("1.70.0", Some("1.70.0")),
        ("1.70", Some("1.70")),
        ("1.101.0-x86_64-unknown-linux-gnu", Some("1.101.0")),
        ("1.100.0-beta.3", Some("1.100.0-beta.3")),
        ("nightly-2026-09-25", Some("nightly-2026-09-25")),
        (
            "beta-2026-10-01-aarch64-apple-darwin",
            Some("beta-2026-10-01"),
        ),
        ("1.100", None),
        ("1.100.0", None),
        ("1.100.1", None),
        ("stable", None),
        ("stable-x86_64-pc-windows-msvc", None),
        ("beta", None),
        ("nightly", None),
        ("my-fork", None),
    ] {
        let expected: Vec<String> = named.map(note).into_iter().collect();
        for text in [
            format!("[toolchain]\nchannel = \"{channel}\"\n"),
            format!("{channel}\n"),
        ] {
            std::fs::write(root.join("rust-toolchain"), text).unwrap();
            assert_eq!(notes(&root, &[]), expected, "{channel}");
        }
        std::fs::remove_file(root.join("rust-toolchain")).unwrap();
        let env = [("RUSTUP_TOOLCHAIN", Path::new(channel))];
        assert_eq!(notes(&root, &env), expected, "{channel}");
    }

    let home = root.join("rustup");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("settings.toml"),
        format!(
            "default_toolchain = \"stable\"\n\n[overrides]\n{:?} = \"1.70.0-x86_64-unknown-linux-gnu\"\n",
            root.join("src").to_str().unwrap()
        ),
    )
    .unwrap();
    let env = [("RUSTUP_HOME", home.as_path())];
    assert_eq!(notes(&root, &env), [note("1.70.0")]);
}

#[cfg(unix)]
const WIDE: &str = "fn main() {\n    let a = 1;\n}\n";
#[cfg(unix)]
const NARROW: &str = "fn main() {\n  let a = 1;\n}\n";

#[cfg(target_os = "linux")]
#[test]
fn a_changed_config_in_the_config_folder_of_the_user_is_not_served_from_the_cache() {
    let (_dir, root) = project(&[("a.rs", WIDE), ("settings/rustfmt/rustfmt.toml", "")]);
    let folder = root.join("settings");
    let env = [("XDG_CONFIG_HOME", folder.as_path())];
    assert_eq!(fmt_with(&root, &["a.rs"], &env).0, Some(0));
    assert_eq!(read(&root, "a.rs"), WIDE);
    std::fs::write(folder.join("rustfmt/rustfmt.toml"), "tab_spaces = 2\n").unwrap();
    assert_eq!(fmt_with(&root, &["a.rs"], &env).0, Some(0));
    assert_eq!(read(&root, "a.rs"), NARROW);
}

#[cfg(unix)]
#[test]
fn a_changed_config_behind_a_link_is_not_served_from_the_cache() {
    let outside = tempfile::tempdir().unwrap();
    let outside = outside.path().canonicalize().unwrap();
    std::fs::create_dir_all(outside.join("src")).unwrap();
    std::fs::write(outside.join("src/a.rs"), WIDE).unwrap();
    let (_dir, root) = project(&[]);
    std::os::unix::fs::symlink(outside.join("src"), root.join("src")).unwrap();
    let file = root.join("src/a.rs");
    let file = file.to_str().unwrap();
    assert_eq!(fmt(&root, &[file]).0, Some(0));
    assert_eq!(read(&root, "src/a.rs"), WIDE);
    std::fs::write(outside.join("rustfmt.toml"), "tab_spaces = 2\n").unwrap();
    let (code, printed) = fmt(&root, &[file]);
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(read(&root, "src/a.rs"), NARROW);
}

#[test]
fn a_changed_edition_in_a_workspace_elsewhere_is_not_served_from_the_cache() {
    let workspace = |edition: &str| {
        format!(
            "[workspace]\nmembers = [\"../app\"]\n\n[workspace.package]\nedition = \"{edition}\"\n"
        )
    };
    let sorted = "use b::{aim, Zed};\n";
    let (_dir, root) = project(&[
        ("root/Cargo.toml", &workspace("2021")),
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\nworkspace = \"../root\"\nedition.workspace = true\n",
        ),
        ("app/a.rs", sorted),
    ]);
    assert_eq!(fmt(&root, &["app/a.rs"]).0, Some(0));
    assert_eq!(read(&root, "app/a.rs"), sorted);
    std::fs::write(root.join("root/Cargo.toml"), workspace("2024")).unwrap();
    assert_eq!(fmt(&root, &["app/a.rs"]).0, Some(0));
    assert_eq!(read(&root, "app/a.rs"), "use b::{Zed, aim};\n");
}

#[test]
fn a_package_without_an_edition_is_from_2015() {
    let (_dir, root) = project(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("rustfmt.toml", "edition = \"2024\"\n"),
        ("a.rs", "use b::{aim, Zed};\nfn async() {}\n"),
    ]);
    let (code, printed) = fmt(&root, &["--check", "a.rs"]);
    assert_eq!(code, Some(0), "{printed}");
}

#[test]
fn unusual_files_come_out_as_rustfmt_writes_them() {
    let (_dir, root) = project(&[
        ("with space/marked.rs", "\u{feff}fn  main( ) { }\r\n"),
        ("windows.rs", "fn  main( ) { }\r\nfn  b( ) { }"),
        ("names.rs", "fn  größe( ) { \"日本語\" ; }"),
        ("lines.rs", "\n\n"),
    ]);
    let (code, printed) = fmt(&root, &["."]);
    assert_eq!(code, Some(0), "{printed}");
    let marked = read(&root, "with space/marked.rs");
    assert_eq!(
        marked.trim_start_matches('\u{feff}').replace("\r\n", "\n"),
        TIDY
    );
    let windows = read(&root, "windows.rs").replace("\r\n", "\n");
    assert_eq!(windows, "fn main() {}\nfn b() {}\n");
    assert_eq!(
        read(&root, "names.rs"),
        "fn größe() {\n    \"日本語\";\n}\n"
    );
    assert_eq!(read(&root, "lines.rs"), "\n");
    assert_eq!(fmt(&root, &["--check", "."]).0, Some(0));
}

fn piped(root: &Path, args: &[&str], text: &str) -> (Option<i32>, String, String) {
    use std::io::Write as _;
    let mut child = command(root, args, &[])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn a_range_never_deletes_or_repeats_a_line() {
    for (text, range, sorted) in [
        (
            "mod z;\nmod a;\nmod b;\n",
            "1-1",
            "mod a;\nmod b;\nmod z;\n",
        ),
        ("use z::b;\nuse a::c;\n", "2-2", "use a::c;\nuse z::b;\n"),
        (
            "mod a;\nmod b;\nuse z::c;\nuse a::b;\n",
            "3-3",
            "mod a;\nmod b;\nuse a::b;\nuse z::c;\n",
        ),
    ] {
        let (_dir, root) = project(&[("a.rs", text)]);
        let (code, printed) = fmt(&root, &["--check", "--range", range, "a.rs"]);
        assert_eq!(code, Some(1), "{printed}");
        assert_eq!(read(&root, "a.rs"), text, "{range}");
        let (code, printed) = fmt(&root, &["--range", range, "a.rs"]);
        assert_eq!(read(&root, "a.rs"), sorted, "{range}");
        assert_eq!(code, Some(0), "{printed}");
        let (code, out, err) = piped(&root, &["--stdin-filepath", "a.rs", "--range", range], text);
        assert_eq!((code, out.as_str()), (Some(0), sorted), "{err}");
    }
    let far = "\nfn a() {}\n".repeat(20);
    let text = format!("mod z;\nmod a;\n{far}\nfn  b() {{}}\n");
    let (_dir, root) = project(&[("a.rs", &text)]);
    let (code, printed) = fmt(&root, &["--range", "1-1", "a.rs"]);
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(
        read(&root, "a.rs"),
        format!("mod a;\nmod z;\n{far}\nfn  b() {{}}\n")
    );
}

#[test]
fn a_range_formats_the_chosen_lines_of_a_rust_file() {
    let text = "fn  a() {}\nfn  b() {}\nfn  c() {}\n";
    let (_dir, root) = project(&[("a.rs", text)]);
    let (code, printed) = fmt(&root, &["--range", "2-2", "a.rs"]);
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(read(&root, "a.rs"), "fn  a() {}\nfn b() {}\nfn  c() {}\n");
}

#[test]
fn a_range_keeps_windows_line_endings() {
    let text = "fn  a() {}\r\n\r\nfn  b() { c(); d() }\r\n\r\nfn  e() {}\r\n";
    let (_dir, root) = project(&[("a.rs", text)]);
    let (code, printed) = fmt(&root, &["--range", "3-3", "a.rs"]);
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(
        read(&root, "a.rs"),
        "fn  a() {}\r\n\r\nfn b() {\r\n    c();\r\n    d()\r\n}\r\n\r\nfn  e() {}\r\n"
    );
}

#[cfg(unix)]
#[test]
fn a_parent_of_a_linked_folder_is_the_parent_of_its_target() {
    let package = "[package]\nname = \"a\"\nedition = \"2021\"\n";
    let (_dir, root) = project(&[
        ("app/Cargo.toml", package),
        ("app/src/deep/keep.txt", ""),
        ("old/x.rs", ""),
    ]);
    std::os::unix::fs::symlink(root.join("app/src/deep"), root.join("old/link")).unwrap();
    let text = "async  fn a() {}\n";
    let (code, out, err) = piped(&root, &["--stdin-filepath", "old/link/../x.rs"], text);
    assert_eq!(
        (code, out.as_str()),
        (Some(0), "async fn a() {}\n"),
        "{err}"
    );
    let (code, _, err) = piped(&root, &["--stdin-filepath", "old/x.rs"], text);
    assert_eq!(code, Some(2), "{err}");
}

#[test]
fn a_path_through_a_parent_folder_means_the_same_file() {
    let table = "const T: [u8; 2] = [1,  2];\n";
    let (_dir, root) = project(&[
        (
            "app/Cargo.toml",
            "[package]\nname = \"app\"\nedition = \"2021\"\n",
        ),
        ("app/src/lib.rs", "#[rustfmt::skip]\nmod table;\n"),
        ("app/src/table.rs", table),
        ("app/sub/Cargo.toml", "[package]\nname = \"sub\"\n"),
        ("app/sub/keep.txt", ""),
        ("tools/x.rs", ""),
    ]);
    let inside = root.join("app/sub");
    let (code, out, err) = piped(&inside, &["--stdin-filepath", "../src/table.rs"], table);
    assert_eq!((code, out.as_str()), (Some(0), table), "{err}");
    let (code, out, err) = piped(
        &inside,
        &["--stdin-filepath", "../src/other.rs"],
        "async  fn a() {}\n",
    );
    assert_eq!(
        (code, out.as_str()),
        (Some(0), "async fn a() {}\n"),
        "{err}"
    );
    let (code, _, err) = piped(
        &inside,
        &["--stdin-filepath", "../../tools/x.rs"],
        "async  fn a() {}\n",
    );
    assert_eq!(code, Some(2), "{err}");
    let (code, printed) = fmt(&inside, &["../src/table.rs"]);
    assert_eq!(code, Some(0), "{printed}");
    assert_eq!(read(&root, "app/src/table.rs"), table);
}

#[test]
fn a_rust_file_over_the_size_limit_is_skipped_and_named() {
    let big = format!("fn a() {{}}\n// {}\n", "x".repeat(10 << 20));
    let (_dir, root) = project(&[("big.rs", &big), ("left/big.rs", &big)]);
    std::fs::write(
        root.join("left/rustfmt.toml"),
        "disable_all_formatting = true\n",
    )
    .unwrap();
    std::fs::write(root.join("rust-toolchain"), "nightly\n").unwrap();
    let reason = "11 MiB is over the 10 MiB limit";
    let (code, printed) = fmt(&root, &["--check", "--strict"]);
    assert_eq!(code, Some(2), "{printed}");
    assert_eq!(printed.matches(reason).count(), 2, "{printed}");
    assert!(printed.contains("big.rs"), "{printed}");
    let (code, printed) = fmt(&root, &[]);
    assert_eq!(code, Some(0), "{printed}");
    assert!(printed.contains(reason), "{printed}");
    assert_eq!(
        std::fs::metadata(root.join("big.rs")).unwrap().len(),
        big.len() as u64
    );
}

#[test]
fn a_rust_file_with_an_unusual_name_is_formatted() {
    let (_dir, root) = project(&[("table.min.rs", "fn  a() {}\n")]);
    assert_eq!(fmt(&root, &["--check"]).0, Some(1));
    assert_eq!(fmt(&root, &[]).0, Some(0));
    assert_eq!(read(&root, "table.min.rs"), "fn a() {}\n");
    let mut child = command(&root, &["--check", "--stdin-filepath", "table.min.rs"], &[])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), b"// \xff\n").unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(2));
}
