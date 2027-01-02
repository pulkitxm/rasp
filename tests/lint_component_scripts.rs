use std::path::Path;
use std::process::Command;

fn lint(root: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("lint")
        .args(args)
        .current_dir(root)
        .env("NO_COLOR", "1")
        .env("RASP_NO_DAEMON", "1")
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (
        out.status.code(),
        text + &String::from_utf8_lossy(&out.stderr),
    )
}

fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        std::fs::write(dir.path().join(path), text).unwrap();
    }
    dir
}

const RULES: (&str, &str) = (
    ".oxlintrc.json",
    r#"{"rules": {"no-debugger": "error", "no-useless-escape": "error"}}"#,
);

#[test]
fn every_script_of_a_component_is_read() {
    for (name, text) in [
        (
            "attributes on lines of their own",
            "<script\n  setup\n  lang=\"ts\"\n>\ndebugger;\n</script>\n",
        ),
        ("a tab", "<script\tsetup>\ndebugger;\n</script>\n"),
        (
            "a space in the end tag",
            "<script>\ndebugger;\n</script >\n",
        ),
        (
            "a line end in the end tag",
            "<script>\ndebugger;\n</script\n>\n",
        ),
        (
            "the mark of a comment in the script before",
            "<script>\nexport const a = \"<!--\";\n</script>\n<script lang=\"ts\">\ndebugger;\n</script>\n",
        ),
        (
            "a comment before",
            "<!-- <script>a</script> -->\n<script>\ndebugger;\n</script>\n",
        ),
    ] {
        for file in ["a.vue", "a.svelte", "a.astro"] {
            let dir = folder(&[RULES, (file, text)]);
            let (code, said) = lint(dir.path(), &[]);
            assert!(said.contains("no-debugger"), "{file}, {name}: {said}");
            assert_eq!(code, Some(1), "{file}, {name}: {said}");
        }
    }
}

#[test]
fn the_code_between_the_fences_of_astro_is_read() {
    for text in [
        "---\ndebugger;\n---\n<p>a</p>\n",
        "\u{feff}---\ndebugger;\n---\n<p>a</p>\n",
        "<!-- a shop -->\n---\ndebugger;\n---\n<p>a</p>\n",
        "---debugger;\n// a --- b\n---\n<p>a</p>\n",
    ] {
        let dir = folder(&[RULES, ("a.astro", text)]);
        let (code, said) = lint(dir.path(), &[]);
        assert!(said.contains("no-debugger"), "{text:?}: {said}");
        assert_eq!(code, Some(1), "{text:?}: {said}");
    }
    let dir = folder(&[RULES, ("a.astro", "<p>a</p>\n---\ndebugger;\n---\n")]);
    assert_eq!(lint(dir.path(), &[]).0, Some(0));
}

#[test]
fn a_script_inside_a_comment_is_left_out() {
    let text = "<!-- <script>debugger;</script> -->\n<script>\nexport const a = 1;\n</script>\n";
    let dir = folder(&[RULES, ("a.vue", text)]);
    let (code, said) = lint(dir.path(), &[]);
    assert_eq!(code, Some(0), "{said}");
}

#[test]
fn the_escape_that_keeps_a_script_open_stays() {
    let text = "<script>\ndocument.write(\"<script src='a.js'><\\/script>\");\n</script>\n";
    for file in ["a.vue", "a.svelte", "a.astro"] {
        let dir = folder(&[RULES, (file, text)]);
        let (code, said) = lint(dir.path(), &["--fix-suggestions"]);
        assert_eq!(code, Some(0), "{file}: {said}");
        let now = std::fs::read_to_string(dir.path().join(file)).unwrap();
        assert_eq!(now, text, "{file}");
    }
    let dir = folder(&[RULES, ("a.js", "export const a = \"<\\/script>\";\n")]);
    let (code, said) = lint(dir.path(), &[]);
    assert_eq!(code, Some(1), "{said}");
}
